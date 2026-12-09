use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=assets/luma.ico");
    println!("cargo:rerun-if-changed=assets/luma.manifest");

    if std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() == "windows" {
        let mut res = winresource::WindowsResource::new();
        res.set_manifest_file("assets/luma.manifest");
        if Path::new("assets/luma.ico").exists() {
            res.set_icon("assets/luma.ico");
        }
        res.set("ProductName", "Luma");
        res.set("FileDescription", "Luma — Native Windows 11 Display Brightness Control");
        res.set("LegalCopyright", "Copyright (c) 2026 alexticker");
        res.compile().expect("Failed to compile Windows resources");
    }
}
