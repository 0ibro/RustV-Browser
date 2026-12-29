use std::env;

fn main() {
    println!("cargo:rerun-if-env-changed=RUSTV_BROWSER_SHA256");

    if let Ok(hash) = env::var("RUSTV_BROWSER_SHA256") {
        println!("cargo:rustc-env=RUSTV_BROWSER_SHA256={hash}");
    }
}
