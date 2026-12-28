fn main() {
    // The window is part of the program. Without Node, `cargo build` still works and the window says what to do.
    let page = std::path::Path::new("web/dist/index.html");
    if !page.exists() {
        std::fs::create_dir_all("web/dist").unwrap();
        std::fs::write(
            page,
            "<p>This Nightbook was built without its window: npm --prefix web ci, then npm --prefix web run build",
        )
        .unwrap();
    }
    println!("cargo:rerun-if-changed=web/dist");

    // ONNX Runtime's Objective-C code uses __isPlatformVersionAtLeast, which lives in clang's runtime library.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        let output = std::process::Command::new("xcrun").args(["clang", "--print-runtime-dir"]).output().unwrap();
        println!("cargo:rustc-link-search={}", String::from_utf8(output.stdout).unwrap().trim());
        println!("cargo:rustc-link-lib=static=clang_rt.osx");
    }
}
