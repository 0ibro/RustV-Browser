use std::env;
use std::path::PathBuf;
use std::process::Command;

use crate::profile;

fn bundled_engine() -> Result<PathBuf, String> {
    let launcher = env::current_exe()
        .map_err(|error| format!("Не удалось определить расположение RustV Browser: {error}"))?;
    let app_dir = launcher
        .parent()
        .ok_or_else(|| "Не удалось определить папку RustV Browser.".to_string())?;
    let executable = app_dir.join("runtime").join("RustVEngine.exe");

    if !executable.is_file() {
        return Err(
            "Не найдено браузерное ядро RustV. Переустанови RustV Browser из полного установщика."
                .to_string(),
        );
    }

    Ok(executable)
}

pub fn launch() -> Result<(), String> {
    let executable = bundled_engine()?;
    let profile_dir = profile::ensure_profile()?;

    let mut child = Command::new(&executable)
        .arg("--config-dir")
        .arg(&profile_dir)
        // A small worker count avoids creating more layout workers than a modest
        // dual-core Windows laptop can use efficiently.
        .arg("--layout-threads")
        .arg("2")
        .arg("https://duckduckgo.com/")
        .spawn()
        .map_err(|error| format!("Не удалось запустить движок Servo: {error}"))?;

    let status = child
        .wait()
        .map_err(|error| format!("Не удалось дождаться завершения RustV Browser: {error}"))?;

    if !status.success() {
        return Err(format!(
            "Движок Servo завершился с ошибкой (код: {}).",
            status
                .code()
                .map(|code| code.to_string())
                .unwrap_or_else(|| "неизвестен".to_string())
        ));
    }

    Ok(())
}
