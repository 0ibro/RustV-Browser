use std::env;
use std::path::PathBuf;
use std::process::Command;

use crate::profile;

pub fn find_firefox() -> Option<PathBuf> {
    let mut candidates = Vec::new();

    for variable in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(root) = env::var_os(variable) {
            candidates.push(
                PathBuf::from(root)
                    .join("Mozilla Firefox")
                    .join("firefox.exe"),
            );
        }
    }

    if let Some(local_app_data) = env::var_os("LOCALAPPDATA") {
        let local = PathBuf::from(local_app_data);
        candidates.push(
            local
                .join("Mozilla Firefox")
                .join("firefox.exe"),
        );
        candidates.push(
            local
                .join("Programs")
                .join("Mozilla Firefox")
                .join("firefox.exe"),
        );
    }

    if let Some(path) = candidates.into_iter().find(|path| path.is_file()) {
        return Some(path);
    }

    // Also check PATH for portable or custom Firefox installations.
    if let Ok(output) = Command::new("where.exe").arg("firefox.exe").output() {
        if output.status.success() {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                let path = PathBuf::from(line.trim());
                if path.is_file() {
                    return Some(path);
                }
            }
        }
    }

    None
}

pub fn print_status() -> Result<(), String> {
    println!("RustV Browser {}", env!("CARGO_PKG_VERSION"));

    match find_firefox() {
        Some(path) => println!("Firefox executable: {}", path.display()),
        None => println!("Firefox executable: not found"),
    }

    match profile::find_default_profile() {
        Ok(found) => {
            println!("Default profile: {} ({})", found.name, found.path.display());
            match profile::read_content_process_count(&found.path) {
                Some(count) => println!("RustV content process preference: {count}"),
                None => println!("RustV content process preference: not set"),
            }
        }
        Err(error) => println!("Firefox profile: not found ({error})"),
    }

    Ok(())
}

pub fn launch() -> Result<(), String> {
    let executable = find_firefox().ok_or_else(|| {
        "Firefox was not found. Install Mozilla Firefox or add firefox.exe to PATH.".to_string()
    })?;

    // Reuse an existing Firefox window instead of always creating another one.
    // When Firefox is closed, this starts a single normal browser window.
    Command::new(&executable)
        .arg("--new-tab")
        .arg("about:blank")
        .spawn()
        .map_err(|error| format!("Could not start Firefox: {error}"))?;

    println!("Opened Firefox: {}", executable.display());
    Ok(())
}
