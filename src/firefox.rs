use std::env;
use std::path::PathBuf;
use std::process::Command;

use crate::profile;

fn bundled_firefox() -> Result<PathBuf, String> {
    let launcher = env::current_exe()
        .map_err(|error| format!("Could not locate RustV Browser: {error}"))?;
    let app_dir = launcher
        .parent()
        .ok_or_else(|| "Could not locate the RustV Browser application folder.".to_string())?;
    let executable = app_dir.join("runtime").join("firefox.exe");

    if !executable.is_file() {
        return Err(
            "The Firefox runtime is missing. Extract the complete RustV-Browser portable ZIP,              keeping the runtime folder beside RustV-Browser.exe."
                .to_string(),
        );
    }

    Ok(executable)
}

pub fn launch() -> Result<(), String> {
    let executable = bundled_firefox()?;
    let profile_dir = profile::ensure_profile()?;

    let mut child = Command::new(&executable)
        .arg("-no-remote")
        .arg("-profile")
        .arg(&profile_dir)
        .arg("-new-window")
        .arg("about:home")
        .spawn()
        .map_err(|error| format!("Could not start the bundled browser: {error}"))?;

    // Keep the launcher alive while Firefox is running. This holds the
    // single-instance mutex so a second double-click cannot lock the profile.
    child
        .wait()
        .map_err(|error| format!("Could not monitor the browser process: {error}"))?;

    Ok(())
}
