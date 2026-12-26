use std::env;
use std::fs;
use std::path::PathBuf;

/// Returns a separate persistent config and website-data directory for Servo.
pub fn ensure_profile() -> Result<PathBuf, String> {
    let local_app_data = env::var_os("LOCALAPPDATA")
        .ok_or_else(|| "Windows не предоставил путь к LOCALAPPDATA.".to_string())?;

    let profile = PathBuf::from(local_app_data)
        .join("RustV-Browser")
        .join("ServoProfile");

    fs::create_dir_all(&profile).map_err(|error| {
        format!(
            "Не удалось создать профиль RustV Browser по пути {}: {error}",
            profile.display()
        )
    })?;

    Ok(profile)
}
