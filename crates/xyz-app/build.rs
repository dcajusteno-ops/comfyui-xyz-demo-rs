fn main() {
    println!("cargo:rerun-if-changed=appicon.ico");
    #[cfg(windows)]
    {
        let mut res = tauri_winres::WindowsResource::new();
        res.set_icon("appicon.ico");
        res.compile().expect("compile Windows icon resource");
    }
}
