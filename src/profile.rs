use std::env;
use std::fs;
use std::path::PathBuf;

pub fn ensure_profile() -> Result<PathBuf, String> {
    let local_app_data = env::var_os("LOCALAPPDATA")
        .ok_or_else(|| "Windows did not provide the LOCALAPPDATA folder.".to_string())?;

    let profile = PathBuf::from(local_app_data)
        .join("RustV-Browser")
        .join("Profiles")
        .join("Default");

    fs::create_dir_all(&profile).map_err(|error| {
        format!(
            "Could not create the RustV Browser profile at {}: {error}",
            profile.display()
        )
    })?;

    Ok(profile)
}
