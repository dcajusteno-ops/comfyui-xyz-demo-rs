//! 把图片移入 Windows 回收站（对齐 `internal/api/trash_windows.go`，无 cgo）。
//!
//! 两个必须踩准的点：
//!  1. `SHFILEOPSTRUCTW` 在 amd64 上是 56 字节，字段顺序/对齐错一位就是把垃圾指针当字符串，
//!     进程会直接崩（不是返回错误）。布局由单元测试逐字段断言。
//!  2. `pFrom` 是「每个路径一个 `\0`，末尾再来一个 `\0`」，少补最后一个只会删掉第一个文件。

use std::fs;
use std::ptr;

use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::{
    CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::UI::Shell::{
    SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE,
    SHFILEOPSTRUCTW,
};

const RPC_E_CHANGED_MODE: u32 = 0x8001_0106;
const DRIVE_FIXED: u32 = 3;

/// SHFileOperation 的路径列表总长有 64KB 上限，按 30KB 分块留足余量。
const IMAGE_OP_CHUNK_BYTES: usize = 30 * 1024;

/// 逐条失败清单（对齐 Go `FailedFile`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecycleFailure {
    pub path: String,
    pub error: String,
}

/// 把一批绝对路径移入回收站；返回逐条失败清单。
/// 不返回删除成功清单：调用方用「请求里去掉失败项」得到结果，避免两边口径漂移。
pub fn move_to_recycle_bin(paths: &[String]) -> Vec<RecycleFailure> {
    let mut failed: Vec<RecycleFailure> = Vec::new();
    let mut ready: Vec<String> = Vec::with_capacity(paths.len());
    for path in paths {
        let reason = untrashable_reason(path);
        if !reason.is_empty() {
            failed.push(RecycleFailure {
                path: path.clone(),
                error: reason,
            });
            continue;
        }
        ready.push(path.clone());
    }

    for chunk in chunk_image_paths(&ready) {
        match shell_delete(&chunk) {
            Err(err) => {
                for path in &chunk {
                    failed.push(RecycleFailure {
                        path: path.clone(),
                        error: err.clone(),
                    });
                }
            }
            Ok(()) => {
                // SHFileOperation 只返回「第一个错误码」，不能拿 0 当整批成功：逐条复验。
                for path in &chunk {
                    if fs::symlink_metadata(path).is_ok() {
                        failed.push(RecycleFailure {
                            path: path.clone(),
                            error: "回收站操作未生效（文件仍存在，可能被占用）".to_owned(),
                        });
                    }
                }
            }
        }
    }
    failed
}

/// 拦住「Shell 会静默永久删除」的场景——产品承诺是回收站，不能降级。
pub fn untrashable_reason(path: &str) -> String {
    if !is_abs(path) {
        return "必须是绝对路径".to_owned();
    }
    if path.starts_with(r"\\?\") {
        return r"不支持长路径前缀（\\?\）".to_owned();
    }
    if path.starts_with(r"\\") {
        return "不支持网络路径（回收站不可用）".to_owned();
    }
    if path.len() >= 260 {
        return "路径过长，无法移入回收站".to_owned();
    }
    let volume = volume_name(path);
    if volume.is_empty() {
        return "无法确定所在磁盘".to_owned();
    }
    let root = format!("{volume}\\");
    if root.contains('\0') {
        return "路径无效".to_owned();
    }
    let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
    let kind = unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) };
    if kind != DRIVE_FIXED {
        return "该磁盘不支持回收站（仅本地固定磁盘可用）".to_owned();
    }
    String::new()
}

/// 对齐 Go `chunkImagePaths`：按 UTF-8 字节数 2 倍估算 UTF-16 字节数（只会高估，安全）。
pub fn chunk_image_paths(paths: &[String]) -> Vec<Vec<String>> {
    let mut chunks: Vec<Vec<String>> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut size = 0usize;
    for path in paths {
        let cost = path.len() * 2 + 2;
        if !current.is_empty() && size + cost > IMAGE_OP_CHUNK_BYTES {
            chunks.push(std::mem::take(&mut current));
            size = 0;
        }
        current.push(path.clone());
        size += cost;
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

/// 对齐 Go `shellDelete`：SHFileOperation 要求 STA，在独立线程上初始化 COM 后调用。
fn shell_delete(paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let owned = paths.to_vec();
    std::thread::Builder::new()
        .name("xyz-recycle".to_owned())
        .spawn(move || shell_delete_on_thread(&owned))
        .map_err(|err| format!("回收站线程启动失败（{err}）"))?
        .join()
        .map_err(|_| "回收站线程异常退出".to_owned())?
}

fn shell_delete_on_thread(paths: &[String]) -> Result<(), String> {
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let code = hr.0 as u32;
    let initialized = code == 0 || code == 1; // S_OK / S_FALSE
    if !initialized && code != RPC_E_CHANGED_MODE {
        return Err(format!("COM 初始化失败（0x{code:08X}）"));
    }
    let result = (|| {
        let mut buf: Vec<u16> = Vec::with_capacity(260);
        for path in paths {
            if path.contains('\0') {
                return Err("路径无效".to_owned());
            }
            buf.extend(path.encode_utf16());
            buf.push(0); // 每个路径自带一个 NUL
        }
        buf.push(0); // 列表结束的第二个 NUL

        let flags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16;
        let mut op = SHFILEOPSTRUCTW {
            hwnd: HWND(ptr::null_mut()),
            wFunc: FO_DELETE,
            pFrom: PCWSTR(buf.as_ptr()),
            pTo: PCWSTR::null(),
            fFlags: flags,
            fAnyOperationsAborted: BOOL(0),
            hNameMappings: ptr::null_mut(),
            lpszProgressTitle: PCWSTR::null(),
        };
        let ret = unsafe { SHFileOperationW(&mut op) };
        if ret != 0 {
            return Err(format!("SHFileOperation 失败（code {ret}）"));
        }
        if op.fAnyOperationsAborted.0 != 0 {
            return Err("回收站操作被中止".to_owned());
        }
        Ok(())
    })();
    if initialized {
        unsafe { CoUninitialize() };
    }
    result
}

fn is_sep(b: u8) -> bool {
    b == b'\\' || b == b'/'
}

/// 对齐 Go `filepath.volumeNameLen`（Windows）。
fn volume_name_len(path: &str) -> usize {
    let bytes = path.as_bytes();
    if bytes.len() < 2 {
        return 0;
    }
    let c = bytes[0];
    if bytes[1] == b':' && c.is_ascii_alphabetic() {
        return 2;
    }
    let l = bytes.len();
    if l >= 5 && is_sep(bytes[0]) && is_sep(bytes[1]) && !is_sep(bytes[2]) && bytes[2] != b'.' {
        let mut n = 3;
        while n < l - 1 {
            if is_sep(bytes[n]) {
                n += 1;
                if !is_sep(bytes[n]) {
                    if bytes[n] == b'.' {
                        break;
                    }
                    while n < l {
                        if is_sep(bytes[n]) {
                            break;
                        }
                        n += 1;
                    }
                    return n;
                }
                break;
            }
            n += 1;
        }
    }
    0
}

fn volume_name(path: &str) -> &str {
    &path[..volume_name_len(path)]
}

/// 对齐 Go `filepath.IsAbs`（Windows）。
fn is_abs(path: &str) -> bool {
    let l = volume_name_len(path);
    if l == 0 {
        return false;
    }
    let rest = &path[l..];
    if rest.is_empty() {
        return false;
    }
    is_sep(rest.as_bytes()[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 结构体一旦错位，SHFileOperation 会把垃圾指针当路径，进程直接崩（不是返回错误）。
    /// 这条断言不改业务逻辑，但能挡住「改字段顺序/类型」这种致命手滑。
    #[test]
    fn shfileopstruct_layout() {
        assert_eq!(std::mem::size_of::<SHFILEOPSTRUCTW>(), 56);
        assert_eq!(std::mem::offset_of!(SHFILEOPSTRUCTW, hwnd), 0);
        assert_eq!(std::mem::offset_of!(SHFILEOPSTRUCTW, wFunc), 8);
        assert_eq!(std::mem::offset_of!(SHFILEOPSTRUCTW, pFrom), 16);
        assert_eq!(std::mem::offset_of!(SHFILEOPSTRUCTW, pTo), 24);
        assert_eq!(std::mem::offset_of!(SHFILEOPSTRUCTW, fFlags), 32);
        assert_eq!(
            std::mem::offset_of!(SHFILEOPSTRUCTW, fAnyOperationsAborted),
            36
        );
        assert_eq!(std::mem::offset_of!(SHFILEOPSTRUCTW, hNameMappings), 40);
        assert_eq!(std::mem::offset_of!(SHFILEOPSTRUCTW, lpszProgressTitle), 48);
    }

    #[test]
    fn rejects_unsafe_paths() {
        let failed = move_to_recycle_bin(&[
            r"relative\a.png".to_owned(),
            r"\\server\share\a.png".to_owned(),
            r"\\?\F:\very\long\a.png".to_owned(),
        ]);
        assert_eq!(failed.len(), 3, "{failed:?}");
        for item in &failed {
            assert!(!item.error.is_empty(), "应带拒绝原因: {item:?}");
        }
        assert_eq!(failed[0].error, "必须是绝对路径");
        assert_eq!(failed[1].error, "不支持网络路径（回收站不可用）");
        assert_eq!(failed[2].error, r"不支持长路径前缀（\\?\）");
    }

    #[test]
    fn untrashable_reasons() {
        assert_eq!(untrashable_reason(r"\rooted\a.png"), "必须是绝对路径");
        assert_eq!(untrashable_reason("a.png"), "必须是绝对路径");
        let long = format!(r"C:\{}\a.png", "x".repeat(260));
        assert_eq!(untrashable_reason(&long), "路径过长，无法移入回收站");
        // 本地固定磁盘上的正常路径不拦
        let dir = std::env::current_dir().expect("cwd");
        let sample = dir.join("a.png").display().to_string();
        assert_eq!(untrashable_reason(&sample), "");
    }

    #[test]
    fn chunks_by_utf16_budget() {
        let small = vec![r"C:\a.png".to_owned(), r"C:\b.png".to_owned()];
        assert_eq!(chunk_image_paths(&small).len(), 1);
        // 每条 10 字节 → 22 字节成本；30KB / 22 ≈ 1395 条 → 应分成两块
        let many: Vec<String> = (0..1400).map(|i| format!(r"C:\{i:04}.png")).collect();
        let chunks = chunk_image_paths(&many);
        assert_eq!(chunks.len(), 2, "1400 条应分两块");
        assert_eq!(chunks.iter().map(|c| c.len()).sum::<usize>(), 1400);
        assert!(chunk_image_paths(&[]).is_empty());
    }

    /// 真机会把测试文件丢进用户回收站，默认跳过；手工验收用 `XYZ_TRASH_TEST=1 cargo test -p xyz-platform`。
    #[test]
    fn moves_to_recycle_bin() {
        if std::env::var("XYZ_TRASH_TEST").as_deref() != Ok("1") {
            eprintln!("跳过：设置 XYZ_TRASH_TEST=1 才跑（会往用户回收站放一个临时文件）");
            return;
        }
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("target")
            .join("test-tmp")
            .join(format!("recycle-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create tmp dir");
        let file = dir.join("xyz-trash-test.png");
        fs::write(&file, b"x").expect("write test file");
        let failed = move_to_recycle_bin(&[file.display().to_string()]);
        assert!(failed.is_empty(), "应进回收站: {failed:?}");
        assert!(!file.exists(), "文件仍存在，回收站调用未生效");
        let _ = fs::remove_dir_all(&dir);
    }
}
