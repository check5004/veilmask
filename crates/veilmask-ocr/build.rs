//! The prebuilt ONNX Runtime for macOS calls `__isPlatformVersionAtLeast`
//! (from `@available` checks in its CoreML code). That symbol lives in
//! clang's compiler-rt, which rustc does not link (`-nodefaultlibs`), so link
//! it explicitly.
use std::process::Command;

fn main() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os != "macos" {
        return;
    }
    let out = Command::new("clang").arg("--print-resource-dir").output();
    if let Ok(out) = out
        && out.status.success()
    {
        let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let lib = std::path::Path::new(&dir).join("lib").join("darwin");
        if lib.join("libclang_rt.osx.a").exists() {
            println!("cargo:rustc-link-search=native={}", lib.display());
            println!("cargo:rustc-link-lib=static=clang_rt.osx");
        } else {
            println!(
                "cargo:warning=libclang_rt.osx.a not found in {}",
                lib.display()
            );
        }
    }
}
