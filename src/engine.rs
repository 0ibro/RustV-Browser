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

fn preferred_start_page(preference: &str) -> &'static str {
    match preference.trim() {
        "google" => "https://www.google.com/",
        "youtube" => "https://www.youtube.com/",
        "wikipedia" => "https://en.wikipedia.org/",
        "duckduckgo" => "https://duckduckgo.com/",
        _ => "https://duckduckgo.com/",
    }
}

fn initial_page(profile_dir: &std::path::Path) -> &'static str {
    let settings_dir = profile_dir.parent().unwrap_or(profile_dir);
    let preference = std::fs::read_to_string(settings_dir.join("search-engine.txt"))
        .unwrap_or_default();
    preferred_start_page(&preference)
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
        .arg(initial_page(&profile_dir))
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

#[cfg(test)]
mod search_start_page_tests {
    use super::preferred_start_page;

    #[test]
    fn maps_all_supported_search_providers() {
        assert_eq!(preferred_start_page("google"), "https://www.google.com/");
        assert_eq!(preferred_start_page("duckduckgo"), "https://duckduckgo.com/");
        assert_eq!(preferred_start_page("youtube"), "https://www.youtube.com/");
        assert_eq!(preferred_start_page("wikipedia"), "https://en.wikipedia.org/");
    }

    #[test]
    fn unknown_or_missing_provider_uses_duckduckgo() {
        assert_eq!(preferred_start_page(""), "https://duckduckgo.com/");
        assert_eq!(preferred_start_page("other"), "https://duckduckgo.com/");
    }
}
