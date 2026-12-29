use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=RUSTV_BROWSER_EXE");

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is not set"));
    let embedded = out_dir.join("rustv-browser.exe");

    if let Some(source) = env::var_os("RUSTV_BROWSER_EXE") {
        fs::copy(source, &embedded).expect("Could not embed rustv-browser.exe");
    } else if !embedded.exists() {
        fs::write(&embedded, []).expect("Could not create empty browser placeholder");
    }
}
