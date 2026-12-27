//! Go `path/filepath`（Windows 语义）与 `os` 错误文案的最小复刻：
//! `Clean` / `Abs` / `Dir` / `Base` / `Join` / `VolumeName` / `IsAbs`，
//! 以及 `*PathError` 的英文 errno 文案（Go 的 syscall 错误文案固定英文，不随系统 UI 语言变化）。

use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn is_sep(b: u8) -> bool {
    b == b'\\' || b == b'/'
}

/// 对齐 Go `filepath.volumeNameLen`（Windows）。
pub fn volume_name_len(path: &str) -> usize {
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

pub fn volume_name(path: &str) -> &str {
    &path[..volume_name_len(path)]
}

/// 对齐 Go `filepath.IsAbs`（Windows：有卷名且卷名后紧跟分隔符）。
pub fn is_abs(path: &str) -> bool {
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

/// 对齐 Go `filepath.Clean`（Windows）。
pub fn clean(path: &str) -> String {
    let vol_len = volume_name_len(path);
    let rest = &path[vol_len..];
    if rest.is_empty() {
        if vol_len > 1 && path.as_bytes()[1] != b':' {
            return path.to_owned();
        }
        return format!("{path}.");
    }
    let bytes = rest.as_bytes();
    let n = bytes.len();
    let rooted = is_sep(bytes[0]);
    let mut buf: Vec<u8> = Vec::with_capacity(n);
    let mut w = 0usize;
    let mut r = 0usize;
    let mut dotdot = 0usize;
    fn append(buf: &mut Vec<u8>, w: &mut usize, b: u8) {
        if *w < buf.len() {
            buf[*w] = b;
        } else {
            buf.push(b);
        }
        *w += 1;
    }
    if rooted {
        append(&mut buf, &mut w, b'\\');
        r = 1;
        dotdot = 1;
    }
    while r < n {
        if is_sep(bytes[r]) || (bytes[r] == b'.' && (r + 1 == n || is_sep(bytes[r + 1]))) {
            r += 1;
        } else if bytes[r] == b'.' && bytes[r + 1] == b'.' && (r + 2 == n || is_sep(bytes[r + 2])) {
            r += 2;
            if w > dotdot {
                w -= 1;
                while w > dotdot && !is_sep(buf[w]) {
                    w -= 1;
                }
            } else if !rooted {
                if w > 0 {
                    append(&mut buf, &mut w, b'\\');
                }
                append(&mut buf, &mut w, b'.');
                append(&mut buf, &mut w, b'.');
                dotdot = w;
            }
        } else {
            if (rooted && w != 1) || (!rooted && w != 0) {
                append(&mut buf, &mut w, b'\\');
            }
            while r < n && !is_sep(bytes[r]) {
                append(&mut buf, &mut w, bytes[r]);
                r += 1;
            }
        }
    }
    if w == 0 {
        return ".".to_owned();
    }
    let cleaned = String::from_utf8_lossy(&buf[..w]).into_owned();
    format!("{}{}", &path[..vol_len], cleaned)
}

/// 对齐 Go `filepath.Join`：非空元素用 `\` 连接后 Clean。
pub fn join(elems: &[&str]) -> String {
    match elems.iter().position(|e| !e.is_empty()) {
        Some(i) => clean(&elems[i..].join("\\")),
        None => String::new(),
    }
}

/// 对齐 Go `filepath.Abs`：绝对路径直接 Clean；相对路径拼当前工作目录再 Clean。
pub fn abs(path: &str) -> Option<String> {
    if is_abs(path) {
        return Some(clean(path));
    }
    let wd = std::env::current_dir().ok()?;
    let wd = wd.to_str()?;
    Some(join(&[wd, path]))
}

/// 对齐 Go `filepath.Dir`。
pub fn dir(path: &str) -> String {
    let vol = volume_name_len(path);
    let bytes = path.as_bytes();
    let mut i = bytes.len();
    while i > vol && !is_sep(bytes[i - 1]) {
        i -= 1;
    }
    let cleaned = clean(&path[..i]);
    let rest = &cleaned[vol.min(cleaned.len())..];
    if rest == "." && vol > 2 {
        return path[..vol].to_owned();
    }
    cleaned
}

/// 对齐 Go `filepath.Base`。
pub fn base(path: &str) -> String {
    if path.is_empty() {
        return ".".to_owned();
    }
    let bytes = path.as_bytes();
    let mut end = bytes.len();
    while end > 0 && is_sep(bytes[end - 1]) {
        end -= 1;
    }
    let trimmed = &path[..end];
    let vol = volume_name_len(trimmed);
    let rest = &trimmed[vol..];
    let rbytes = rest.as_bytes();
    let mut i = rbytes.len();
    while i > 0 && !is_sep(rbytes[i - 1]) {
        i -= 1;
    }
    let base = &rest[i..];
    if base.is_empty() {
        "\\".to_owned()
    } else {
        base.to_owned()
    }
}

/// 对齐 Go `filepath.Ext`（Windows：`/` 与 `\` 都是分隔符；`.png` 这种隐藏文件也算扩展名）。
pub fn ext(path: &str) -> String {
    let bytes = path.as_bytes();
    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        let b = bytes[i];
        if is_sep(b) {
            break;
        }
        if b == b'.' {
            return path[i..].to_owned();
        }
    }
    String::new()
}

/// 对齐 Go `filepath.Rel` 的「是否在根内」判定（Windows 大小写不敏感 + 分隔符边界）。
pub fn is_inside(root: &str, target: &str) -> bool {
    let (Some(abs_root), Some(abs_target)) = (abs(root), abs(target)) else {
        return false;
    };
    let root_cmp = abs_root.trim_end_matches(['\\', '/']).to_lowercase();
    let target_cmp = abs_target.trim_end_matches(['\\', '/']).to_lowercase();
    if target_cmp == root_cmp {
        return true;
    }
    target_cmp.starts_with(&format!("{root_cmp}\\"))
}

/// `SystemTime` → Unix 毫秒（对齐 Go `Time.UnixMilli()`；None 记 0）。
pub fn system_time_millis(time: Option<SystemTime>) -> i64 {
    let Some(time) = time else {
        return 0;
    };
    match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(e) => -(e.duration().as_millis() as i64),
    }
}

/// Go `zerrors_windows.go` 的英文 errno 文案（常见错误码）。
pub fn errno_message(code: i32) -> Option<&'static str> {
    match code {
        2 => Some("The system cannot find the file specified."),
        3 => Some("The system cannot find the path specified."),
        5 => Some("Access is denied."),
        32 => Some("The process cannot access the file because it is being used by another process."),
        33 => Some("The process cannot access the file because another process has locked a portion of the file."),
        80 => Some("The file exists."),
        112 => Some("There is not enough space on the disk."),
        123 => Some("The filename, directory name, or volume label syntax is incorrect."),
        145 => Some("The directory is not empty."),
        183 => Some("Cannot create a file when that file already exists."),
        206 => Some("The filename or extension is too long."),
        267 => Some("The directory name is invalid."),
        _ => None,
    }
}

/// 把 `io::Error` 转成 Go 风格英文文案（去掉 Rust 的 ` (os error N)` 后缀）。
pub fn error_message(err: &io::Error) -> String {
    let mut msg = err.to_string();
    if let Some(code) = err.raw_os_error() {
        if let Some(english) = errno_message(code) {
            return english.to_owned();
        }
        let suffix = format!(" (os error {code})");
        if let Some(stripped) = msg.strip_suffix(&suffix) {
            msg = stripped.to_owned();
        }
    }
    msg
}

/// 对齐 Go `*PathError` / `*LinkError` 文案：`<op> <path>: <msg>`。
pub fn path_error(op: &str, path: &str, err: &io::Error) -> String {
    format!("{op} {path}: {}", error_message(err))
}

/// 对齐 Go `os.ReadDir` 的 `*PathError` 文案（含 NotFound 的 file/path 区分）。
pub fn read_dir_error(target: &Path, err: &io::Error) -> String {
    let mut msg = error_message(err);
    if err.kind() == io::ErrorKind::NotFound {
        // Go 用 CreateFileW 打开目录：目标不存在但父目录在 → ERROR_FILE_NOT_FOUND；
        // 父目录也不存在 → ERROR_PATH_NOT_FOUND。Rust 的 read_dir 走 FindFirstFileW，两者都报 3。
        let parent_exists = target
            .parent()
            .map(|p| p.as_os_str().is_empty() || p.exists())
            .unwrap_or(false);
        msg = if parent_exists {
            "The system cannot find the file specified.".to_owned()
        } else {
            "The system cannot find the path specified.".to_owned()
        };
    }
    let op = match err.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied => "open",
        _ => "readdirent",
    };
    format!("{op} {}: {msg}", target.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_matches_go_windows() {
        assert_eq!(clean(r"C:\a\b\..\c"), r"C:\a\c");
        assert_eq!(clean(r"C:\a\.\b\\c"), r"C:\a\b\c");
        assert_eq!(clean(r"C:\a\..\..\b"), r"C:\b");
        assert_eq!(clean(r"C:\a\..\..\.."), r"C:\");
        assert_eq!(clean(r"C:\"), r"C:\");
        assert_eq!(clean(r"C:"), r"C:.");
        assert_eq!(clean(r"C:\a\"), r"C:\a");
        assert_eq!(clean(r"\\server\share\a\..\b"), r"\\server\share\b");
        assert_eq!(clean(r"\\?\C:\a\..\b"), r"\\?\C:\b");
        assert_eq!(clean("a/../b"), r"b");
        assert_eq!(clean(".."), r"..");
        assert_eq!(clean(""), ".");
        assert_eq!(clean("."), ".");
    }

    #[test]
    fn abs_dir_base_join_match_go() {
        assert_eq!(abs(r"C:\a\..\b").as_deref(), Some(r"C:\b"));
        assert_eq!(dir(r"C:\a\b"), r"C:\a");
        assert_eq!(dir(r"C:\a"), r"C:\");
        assert_eq!(dir(r"C:\"), r"C:\");
        assert_eq!(dir(r"C:a"), r"C:.");
        assert_eq!(base(r"C:\a\main.py"), "main.py");
        assert_eq!(base(r"C:\"), r"\");
        assert_eq!(base(""), ".");
        assert_eq!(join(&[r"C:\a", "output"]), r"C:\a\output");
        assert_eq!(join(&[r"C:\a\", "b"]), r"C:\a\b");
        assert_eq!(join(&["", ""]), "");
        assert!(is_abs(r"C:\a"));
        assert!(is_abs(r"\\server\share\a"));
        assert!(is_abs(r"\\?\C:\a"));
        assert!(!is_abs(r"C:a"));
        assert!(!is_abs(r"\a"));
        assert!(!is_abs("a"));
        assert_eq!(volume_name(r"C:\a"), "C:");
        assert_eq!(volume_name(r"\\server\share\a"), r"\\server\share");
        assert_eq!(ext(r"C:\dir.v2\a.PNG"), ".PNG");
        assert_eq!(ext(".png"), ".png");
        assert_eq!(ext("noext"), "");
        assert!(is_inside(r"C:\a", r"C:\a"));
        assert!(is_inside(r"C:\a", r"C:\a\b\c.png"));
        assert!(is_inside(r"C:\a", r"c:\A\B"));
        assert!(!is_inside(r"C:\a", r"C:\a2\b"));
        assert!(!is_inside(r"C:\a", r"D:\a\b"));
        assert!(is_inside(r"C:\", r"C:\x"));
    }
}
