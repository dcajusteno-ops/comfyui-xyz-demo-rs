use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = read.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            walk(&path, base, out);
        } else if let Ok(rel) = path.strip_prefix(base) {
            out.push((rel.to_string_lossy().replace('\\', "/"), path));
        }
    }
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let root = manifest.join("../../assets/noobai");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    walk(&root, &root, &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let mut blob: Vec<u8> = Vec::new();
    let mut table = String::from("pub static FILES: &[(&str, u32, u32)] = &[\n");
    for (name, path) in &files {
        let data = fs::read(path).unwrap_or_default();
        let offset = blob.len() as u32;
        let len = data.len() as u32;
        blob.extend_from_slice(&data);
        table.push_str(&format!("    ({name:?}, {offset}, {len}),\n"));
    }
    table.push_str("];\n");
    fs::write(out_dir.join("noobai_assets.bin"), &blob).expect("write assets blob");
    fs::write(out_dir.join("noobai_assets.rs"), table).expect("write assets table");
}
