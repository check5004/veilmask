// Embed the application icon into veilmask.exe so Explorer, the taskbar and
// shortcuts show it. Other platforms get their icon from the package
// (macOS .icns in the app bundle, Linux .desktop + PNG).
fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon/veilmask.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let dir = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
        let ico = dir.join("../../assets/icon/veilmask.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico.to_str().expect("UTF-8 path"));
        res.set("FileDescription", "veilmask");
        res.set("ProductName", "veilmask");
        res.compile()
            .expect("failed to embed the Windows icon resource");
    }
}
