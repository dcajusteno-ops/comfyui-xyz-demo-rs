//! LoRA 元数据领域逻辑（对齐 `internal/media/lora.go` / `server/lora.ts`）：
//! `.safetensors` 路径白名单（`XYZ_LORA_ALLOWED_ROOTS` 可选）与头部 `__metadata__` 解析。

use std::fs::File;
use std::io::Read;

use serde_json::{Map, Value};

use crate::gopath;

pub use crate::lora_manager::*;

/// 对齐 `isAllowedSafetensorsPath`：
/// - 硬约束：解析后的扩展名必须是 `.safetensors`；
/// - 可选约束：`XYZ_LORA_ALLOWED_ROOTS`（Windows 分号分隔）进一步限定根目录。
pub fn is_allowed_safetensors_path(file_path: &str) -> bool {
    if file_path.is_empty() || file_path.contains('\0') {
        return false;
    }
    let Some(resolved) = gopath::abs(file_path) else {
        return false;
    };
    if gopath::ext(&resolved).to_lowercase() != ".safetensors" {
        return false;
    }
    let roots = allowed_roots();
    if roots.is_empty() {
        return true;
    }
    roots.iter().any(|root| gopath::is_inside(root, &resolved))
}

pub fn allowed_roots() -> Vec<String> {
    let env = std::env::var("XYZ_LORA_ALLOWED_ROOTS").unwrap_or_default();
    if env.is_empty() {
        return Vec::new();
    }
    let sep = if cfg!(windows) { ';' } else { ':' };
    let mut roots = Vec::new();
    for root in env.split(sep) {
        let root = root.trim();
        if root.is_empty() {
            continue;
        }
        if let Some(abs) = gopath::abs(root) {
            roots.push(abs);
        }
    }
    roots
}

/// 对齐 Go `io.ReadFull`：0 字节 → `EOF`；部分读取 → `unexpected EOF`；其他错误原样返回。
fn read_full(file: &mut File, buf: &mut [u8]) -> Result<(), String> {
    let mut read = 0usize;
    while read < buf.len() {
        match file.read(&mut buf[read..]) {
            Ok(0) => break,
            Ok(n) => read += n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err.to_string()),
        }
    }
    if read == buf.len() {
        Ok(())
    } else if read == 0 {
        Err("EOF".to_owned())
    } else {
        Err("unexpected EOF".to_owned())
    }
}

/// 对齐 `extractSafetensorsMetadata`：
/// 读 8 字节小端 header 长度（>100MB 拒绝），再读 header JSON 的 `__metadata__`。
pub fn extract_safetensors_metadata(file_path: &str) -> Result<Map<String, Value>, String> {
    let mut file =
        File::open(file_path).map_err(|err| gopath::path_error("open", file_path, &err))?;
    let mut size_buf = [0u8; 8];
    read_full(&mut file, &mut size_buf).map_err(|err| format!("read header size: {err}"))?;
    let header_size = u64::from_le_bytes(size_buf);
    if header_size > 100 * 1024 * 1024 {
        return Err("Safetensors header size is too large".to_owned());
    }
    let mut header_bytes = vec![0u8; header_size as usize];
    read_full(&mut file, &mut header_bytes).map_err(|err| format!("read header: {err}"))?;
    let header: Map<String, Value> =
        serde_json::from_slice(&header_bytes).map_err(|err| err.to_string())?;
    let Some(meta) = header.get("__metadata__") else {
        return Ok(Map::new());
    };
    if meta.is_null() {
        return Ok(Map::new());
    }
    let out: Map<String, Value> =
        serde_json::from_value(meta.clone()).map_err(|err| err.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn tmp_dir(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("target")
            .join("test-tmp")
            .join(format!("lora-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create tmp dir");
        dir
    }

    #[test]
    fn allowed_safetensors_path_rules() {
        let dir = tmp_dir("paths");
        let st = dir.join("model.safetensors");
        fs::write(&st, b"x").unwrap();
        let st_str = st.display().to_string();
        assert!(
            is_allowed_safetensors_path(&st_str),
            "合法 safetensors 路径应放行"
        );
        assert!(
            is_allowed_safetensors_path(&dir.join("nothere.safetensors").display().to_string()),
            "路径校验不应依赖文件存在"
        );
        let denied = [
            String::new(),
            r"C:\anything\secrets.txt".to_owned(),
            "/etc/passwd".to_owned(),
            "model.ckpt".to_owned(),
            "model.safetensors.bak".to_owned(),
            st_str.replace(".safetensors", ".bin"),
            "a\0b.safetensors".to_owned(),
        ];
        for p in &denied {
            assert!(!is_allowed_safetensors_path(p), "{p:?} 应被拒绝");
        }

        // 白名单根约束（测试内串行设置环境变量）
        let dir_str = dir.display().to_string();
        let models2 = dir.join("models2");
        fs::create_dir_all(&models2).unwrap();
        let roots = format!("{};{}", dir_str, models2.display());
        std::env::set_var("XYZ_LORA_ALLOWED_ROOTS", &roots);
        assert!(is_allowed_safetensors_path(&st_str), "根目录内应放行");
        assert!(
            is_allowed_safetensors_path(&models2.join("m.safetensors").display().to_string()),
            "第二个根内应放行"
        );
        let outside = dir
            .parent()
            .unwrap()
            .join("outside-roots")
            .join("m.safetensors");
        assert!(
            !is_allowed_safetensors_path(&outside.display().to_string()),
            "根目录外应拒绝"
        );
        let sibling = format!("{}x", dir_str);
        assert!(
            !is_allowed_safetensors_path(&format!("{sibling}\\m.safetensors")),
            "前缀绕过目录应拒绝"
        );
        std::env::remove_var("XYZ_LORA_ALLOWED_ROOTS");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn extract_metadata_cases() {
        let dir = tmp_dir("meta");
        let write = |name: &str, header: &[u8]| -> String {
            let mut buf = Vec::new();
            buf.extend_from_slice(&(header.len() as u64).to_le_bytes());
            buf.extend_from_slice(header);
            let p = dir.join(name);
            fs::write(&p, buf).unwrap();
            p.display().to_string()
        };

        let p = write(
            "m.safetensors",
            br#"{"__metadata__":{"ss_network_name":"test-lora"},"weight":{}}"#,
        );
        let meta = extract_safetensors_metadata(&p).unwrap();
        assert_eq!(meta["ss_network_name"], "test-lora");

        let p2 = write("n.safetensors", br#"{"weight":{}}"#);
        let meta2 = extract_safetensors_metadata(&p2).unwrap();
        assert!(meta2.is_empty(), "无 __metadata__ 应返回空对象");

        let p3 = dir.join("bad.safetensors");
        fs::write(&p3, [0xFFu8; 8]).unwrap();
        let err = extract_safetensors_metadata(&p3.display().to_string()).unwrap_err();
        assert!(err.contains("too large"), "超大 header 应报错: {err}");

        let p4 = dir.join("short.safetensors");
        fs::write(&p4, [1u8, 2, 3]).unwrap();
        let err = extract_safetensors_metadata(&p4.display().to_string()).unwrap_err();
        assert!(err.contains("read header size: unexpected EOF"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }
}
