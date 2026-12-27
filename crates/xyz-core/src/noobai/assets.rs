//! 内嵌 NoobAI 资源（`assets/noobai/**`，由 `build.rs` 打包成单块二进制 + 文件表）。

include!(concat!(env!("OUT_DIR"), "/noobai_assets.rs"));

static BLOB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/noobai_assets.bin"));

/// 按相对路径（`/` 分隔）读取内嵌资源；不存在返回 `None`。
pub fn get(path: &str) -> Option<&'static [u8]> {
    let index = FILES
        .binary_search_by(|(name, _, _)| (*name).cmp(path))
        .ok()?;
    let (_, offset, len) = FILES[index];
    let start = offset as usize;
    let end = start + len as usize;
    BLOB.get(start..end)
}

/// 全部内嵌资源路径（按字节序排序）。
pub fn names() -> impl Iterator<Item = &'static str> {
    FILES.iter().map(|(name, _, _)| *name)
}

/// 对齐 Go `fs.ReadDir(fsys, dir)` 的文件名列表（不含子目录）。
pub fn list_dir(dir: &str) -> Vec<&'static str> {
    let prefix = format!("{dir}/");
    let mut out = Vec::new();
    for name in names() {
        if let Some(rest) = name.strip_prefix(&prefix) {
            if !rest.contains('/') {
                out.push(rest);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_embedded_assets() {
        assert!(get("index.html").is_some_and(|b| !b.is_empty()));
        assert!(get("presets/pools_appearance.json").is_some());
        assert!(get("presets/artist_thumbs").is_none());
        assert!(list_dir("presets/artist_thumbs").len() > 1000);
    }
}
