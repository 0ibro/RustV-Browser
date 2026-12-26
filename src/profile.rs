use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const START_MARKER: &str = "// >>> RustV Browser managed preferences >>>";
const END_MARKER: &str = "// <<< RustV Browser managed preferences <<<";

#[derive(Debug, Clone)]
pub struct FirefoxProfile {
    pub name: String,
    pub path: PathBuf,
}

pub fn find_default_profile() -> Result<FirefoxProfile, String> {
    let app_data = env::var_os("APPDATA")
        .ok_or_else(|| "The APPDATA environment variable is not set.".to_string())?;
    let firefox_root = PathBuf::from(app_data).join("Mozilla").join("Firefox");
    let profiles_file = firefox_root.join("profiles.ini");
    let contents = fs::read_to_string(&profiles_file)
        .map_err(|error| format!("Could not read {}: {error}", profiles_file.display()))?;

    parse_profiles_ini(&contents, &firefox_root)
        .ok_or_else(|| "No Firefox profile entry was found in profiles.ini.".to_string())
}

fn parse_profiles_ini(contents: &str, root: &Path) -> Option<FirefoxProfile> {
    let mut sections: Vec<(String, HashMap<String, String>)> = Vec::new();
    let mut current_name = String::new();
    let mut current_values = HashMap::new();

    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            if !current_name.is_empty() {
                sections.push((current_name, current_values));
                current_values = HashMap::new();
            }
            current_name = line[1..line.len() - 1].to_string();
        } else if let Some((key, value)) = line.split_once('=') {
            if !current_name.is_empty() {
                current_values.insert(key.trim().to_string(), value.trim().to_string());
            }
        }
    }

    if !current_name.is_empty() {
        sections.push((current_name, current_values));
    }

    // Newer Firefox installations can store the selected profile in an Install section.
    if let Some(default_path) = sections
        .iter()
        .find(|(name, _)| name.starts_with("Install"))
        .and_then(|(_, values)| values.get("Default"))
    {
        let path = PathBuf::from(default_path);
        let resolved = if path.is_absolute() {
            path
        } else {
            root.join(path)
        };

        if let Some((name, _)) = sections.iter().find(|(name, values)| {
            name.starts_with("Profile")
                && resolve_profile_path(root, values).as_deref() == Some(resolved.as_path())
        }) {
            return Some(FirefoxProfile {
                name: name.clone(),
                path: resolved,
            });
        }

        return Some(FirefoxProfile {
            name: "Default installation profile".to_string(),
            path: resolved,
        });
    }

    let selected = sections
        .iter()
        .find(|(name, values)| name.starts_with("Profile") && values.get("Default").map(String::as_str) == Some("1"))
        .or_else(|| sections.iter().find(|(name, _)| name.starts_with("Profile")))?;

    Some(FirefoxProfile {
        name: selected.1.get("Name").cloned().unwrap_or_else(|| selected.0.clone()),
        path: resolve_profile_path(root, &selected.1)?,
    })
}

fn resolve_profile_path(root: &Path, values: &HashMap<String, String>) -> Option<PathBuf> {
    let raw_path = values.get("Path")?;
    let path = PathBuf::from(raw_path);
    let is_relative = values
        .get("IsRelative")
        .map(|value| value == "1")
        .unwrap_or(true);

    Some(if is_relative { root.join(path) } else { path })
}

pub fn set_content_process_count(count: u8) -> Result<(), String> {
    if !(2..=8).contains(&count) {
        return Err("Process count must be between 2 and 8.".to_string());
    }

    let profile = find_default_profile()?;
    fs::create_dir_all(&profile.path)
        .map_err(|error| format!("Could not access profile directory: {error}"))?;

    let user_js = profile.path.join("user.js");
    let backup = profile.path.join("user.js.rustv-backup");
    let existing = match fs::read_to_string(&user_js) {
        Ok(contents) => contents,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("Could not read {}: {error}", user_js.display())),
    };

    if user_js.exists() && !backup.exists() {
        fs::copy(&user_js, &backup)
            .map_err(|error| format!("Could not create backup {}: {error}", backup.display()))?;
    }

    let updated = replace_managed_block(&existing, count);
    fs::write(&user_js, updated)
        .map_err(|error| format!("Could not write {}: {error}", user_js.display()))?;

    println!("Updated Firefox profile: {}", profile.path.display());
    println!("Set dom.ipc.processCount to {count}.");
    if backup.exists() {
        println!("Original user.js backup: {}", backup.display());
    }
    println!("Restart Firefox for the preference to take effect.");
    Ok(())
}

fn replace_managed_block(contents: &str, count: u8) -> String {
    let block = format!(
        "{START_MARKER}\npref(\"dom.ipc.processCount\", {count});\n{END_MARKER}"
    );

    match (contents.find(START_MARKER), contents.find(END_MARKER)) {
        (Some(start), Some(end)) if start <= end => {
            let end = end + END_MARKER.len();
            format!("{}{}{}", &contents[..start], block, &contents[end..])
        }
        _ => {
            let mut result = contents.to_string();
            if !result.is_empty() && !result.ends_with('\n') {
                result.push('\n');
            }
            if !result.is_empty() {
                result.push('\n');
            }
            result.push_str(&block);
            result.push('\n');
            result
        }
    }
}

pub fn read_content_process_count(profile_path: &Path) -> Option<u8> {
    let contents = fs::read_to_string(profile_path.join("user.js")).ok()?;
    contents.lines().find_map(|line| {
        if !line.contains("dom.ipc.processCount") {
            return None;
        }
        let (_, value) = line.split_once(',')?;
        let digits: String = value.chars().filter(char::is_ascii_digit).collect();
        digits.parse::<u8>().ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_profile_marked_as_default() {
        let ini = "[Profile0]\nName=old\nIsRelative=1\nPath=Profiles/old\n\n[Profile1]\nName=main\nIsRelative=1\nPath=Profiles/main\nDefault=1\n";
        let base = Path::new("C:/Users/test/AppData/Roaming/Mozilla/Firefox");
        let profile = parse_profiles_ini(ini, base).expect("profile should be parsed");
        assert_eq!(profile.name, "main");
        assert_eq!(profile.path, base.join("Profiles/main"));
    }

    #[test]
    fn installation_default_takes_precedence() {
        let ini = "[Profile0]\nName=old\nIsRelative=1\nPath=Profiles/old\nDefault=1\n\n[Profile1]\nName=current\nIsRelative=1\nPath=Profiles/current\n\n[InstallABC]\nDefault=Profiles/current\n";
        let base = Path::new("C:/Firefox");
        let profile = parse_profiles_ini(ini, base).expect("profile should be parsed");
        assert_eq!(profile.name, "Profile1");
        assert_eq!(profile.path, base.join("Profiles/current"));
    }

    #[test]
    fn replacing_managed_block_keeps_user_preferences_and_is_idempotent() {
        let original = "pref(\"browser.startup.page\", 1);\n";
        let once = replace_managed_block(original, 4);
        let twice = replace_managed_block(&once, 3);
        assert!(twice.contains("browser.startup.page"));
        assert!(twice.contains("dom.ipc.processCount\", 3"));
        assert_eq!(twice.matches(START_MARKER).count(), 1);
    }
}
