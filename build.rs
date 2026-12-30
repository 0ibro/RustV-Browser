use std::env;

fn main() {
    println!("cargo:rerun-if-env-changed=RUSTV_BROWSER_SHA256");
    println!("cargo:rerun-if-changed=build.rs");

    if let Ok(hash) = env::var("RUSTV_BROWSER_SHA256") {
        println!("cargo:rustc-env=RUSTV_BROWSER_SHA256={hash}");
    }

    // Embed a Windows VERSIONINFO resource into every RustV executable.
    // Explorer reads these fields from File Properties -> Details.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let version = format!("{}.0", env!("CARGO_PKG_VERSION"));
        let mut resource = winres::WindowsResource::new();
        resource
            .set("FileDescription", "RustV Browser")
            .set("ProductName", "RustV Browser")
            .set("CompanyName", "RustV")
            .set("InternalName", "rustv-browser")
            .set("OriginalFilename", "RustV-Browser.exe")
            .set("LegalCopyright", "Copyright (c) 2026 RustV")
            .set("FileVersion", &version)
            .set("ProductVersion", &version)
            .set_language(0x0409);

        resource
            .compile()
            .unwrap_or_else(|error| panic!("Failed to embed RustV Windows version information: {error}"));
    }
}
