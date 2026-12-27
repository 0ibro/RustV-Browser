#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
compile_error!("RustV Core currently targets Windows only.");

use std::{
    collections::{HashMap, HashSet},
    env, fs,
    ffi::c_void,
    path::{Path, PathBuf},
    process::{Child, Command},
    ptr,
    thread,
    time::{Duration, Instant},
};

type Bool = i32;
type Handle = *mut c_void;
type Hwnd = *mut c_void;
type LParam = isize;

const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
const PROCESS_SET_INFORMATION: u32 = 0x0200;
const NORMAL_PRIORITY_CLASS: u32 = 0x0020;
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;
const PROCESS_MEMORY_PRIORITY_CLASS: i32 = 0;
const MEMORY_PRIORITY_VERY_LOW: u32 = 1;
const MEMORY_PRIORITY_NORMAL: u32 = 5;
const MAX_PATH: usize = 260;

#[repr(C)]
struct ProcessEntry32W {
    dw_size: u32,
    cnt_usage: u32,
    process_id: u32,
    default_heap_id: usize,
    module_id: u32,
    thread_count: u32,
    parent_process_id: u32,
    base_priority: i32,
    flags: u32,
    exe_file: [u16; MAX_PATH],
}

#[repr(C)]
struct ProcessMemoryPriorityInformation {
    memory_priority: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, process_id: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry32W) -> Bool;
    fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry32W) -> Bool;
    fn OpenProcess(access: u32, inherit: Bool, process_id: u32) -> Handle;
    fn CloseHandle(handle: Handle) -> Bool;
    fn QueryFullProcessImageNameW(
        process: Handle,
        flags: u32,
        image_name: *mut u16,
        size: *mut u32,
    ) -> Bool;
    fn SetPriorityClass(process: Handle, priority_class: u32) -> Bool;
    fn SetProcessInformation(
        process: Handle,
        information_class: i32,
        information: *const c_void,
        information_size: u32,
    ) -> Bool;
}

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(callback: Option<unsafe extern "system" fn(Hwnd, LParam) -> Bool>, param: LParam) -> Bool;
    fn IsWindowVisible(window: Hwnd) -> Bool;
    fn GetWindowThreadProcessId(window: Hwnd, process_id: *mut u32) -> u32;
    fn GetForegroundWindow() -> Hwnd;
    fn MessageBoxW(window: Hwnd, text: *const u16, caption: *const u16, kind: u32) -> i32;
}

fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn show_error(message: &str) {
    let text = wide_null(message);
    let title = wide_null("RustV Firefox");
    unsafe {
        MessageBoxW(ptr::null_mut(), text.as_ptr(), title.as_ptr(), 0x10);
    }
}

fn normalize_windows_path(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

fn process_image_path(process_id: u32) -> Option<PathBuf> {
    unsafe {
        let process = OpenProcess(0x1000, 0, process_id); // PROCESS_QUERY_LIMITED_INFORMATION
        if process.is_null() {
            return None;
        }

        let mut buffer = vec![0u16; 32_768];
        let mut length = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut length);
        let _ = CloseHandle(process);

        if ok == 0 || length == 0 {
            return None;
        }

        Some(PathBuf::from(String::from_utf16_lossy(&buffer[..length as usize])))
    }
}

fn process_snapshot() -> Option<Handle> {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE {
            None
        } else {
            Some(snapshot)
        }
    }
}

fn firefox_process_ids(expected_exe: &Path) -> Vec<u32> {
    let expected = normalize_windows_path(expected_exe);
    let mut result = Vec::new();

    unsafe {
        let Some(snapshot) = process_snapshot() else {
            return result;
        };

        let mut entry: ProcessEntry32W = std::mem::zeroed();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;

        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                let end = entry.exe_file.iter().position(|&unit| unit == 0).unwrap_or(MAX_PATH);
                let name = String::from_utf16_lossy(&entry.exe_file[..end]);

                if name.eq_ignore_ascii_case("firefox.exe") {
                    if let Some(image_path) = process_image_path(entry.process_id) {
                        if normalize_windows_path(&image_path) == expected {
                            result.push(entry.process_id);
                        }
                    }
                }

                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }

        let _ = CloseHandle(snapshot);
    }

    result
}

fn any_firefox_process_running() -> bool {
    unsafe {
        let Some(snapshot) = process_snapshot() else {
            return false;
        };

        let mut entry: ProcessEntry32W = std::mem::zeroed();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
        let mut found = false;

        if Process32FirstW(snapshot, &mut entry) != 0 {
            loop {
                let end = entry.exe_file.iter().position(|&unit| unit == 0).unwrap_or(MAX_PATH);
                let name = String::from_utf16_lossy(&entry.exe_file[..end]);
                if name.eq_ignore_ascii_case("firefox.exe") {
                    found = true;
                    break;
                }

                if Process32NextW(snapshot, &mut entry) == 0 {
                    break;
                }
            }
        }

        let _ = CloseHandle(snapshot);
        found
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FirefoxProfile {
    name: String,
    path: PathBuf,
    is_default: bool,
    is_install_default: bool,
}

fn parse_profiles_ini(contents: &str, profiles_root: &Path) -> Vec<FirefoxProfile> {
    let mut sections: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut current_section = String::new();

    for raw_line in contents.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') && line.len() > 2 {
            current_section = line[1..line.len() - 1].trim().to_string();
            sections.entry(current_section.clone()).or_default();
            continue;
        }

        if let Some((key, value)) = line.split_once('=') {
            if !current_section.is_empty() {
                sections
                    .entry(current_section.clone())
                    .or_default()
                    .insert(key.trim().to_ascii_lowercase(), value.trim().to_string());
            }
        }
    }

    let install_defaults: HashSet<String> = sections
        .iter()
        .filter(|(section, _)| section.to_ascii_lowercase().starts_with("install"))
        .filter_map(|(_, values)| values.get("default"))
        .map(|raw_path| {
            let path = PathBuf::from(raw_path.replace('/', std::path::MAIN_SEPARATOR_STR));
            let resolved = if path.is_absolute() {
                path
            } else {
                profiles_root.join(path)
            };
            normalize_windows_path(&resolved)
        })
        .collect();

    let mut profiles = Vec::new();
    for (section, values) in sections {
        let section_lower = section.to_ascii_lowercase();
        let suffix = match section_lower.strip_prefix("profile") {
            Some(value) if value.parse::<usize>().is_ok() => value,
            _ => continue,
        };

        let Some(raw_path) = values.get("path") else {
            continue;
        };
        let is_relative = values
            .get("isrelative")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(true);

        let path = if is_relative {
            profiles_root.join(raw_path.replace('/', std::path::MAIN_SEPARATOR_STR))
        } else {
            PathBuf::from(raw_path)
        };
        let is_default = values
            .get("default")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let is_install_default = install_defaults.contains(&normalize_windows_path(&path));

        profiles.push(FirefoxProfile {
            name: values
                .get("name")
                .cloned()
                .unwrap_or_else(|| format!("Profile{suffix}")),
            path,
            is_default,
            is_install_default,
        });
    }

    profiles
}

fn choose_existing_profile(profiles: &[FirefoxProfile]) -> Result<PathBuf, String> {
    // Modern Firefox has a separate default profile per installation.
    // Prefer that over the legacy Default=1 profile, which can be a compatibility profile.
    let mut install_default_paths = HashSet::new();
    let install_defaults: Vec<_> = profiles
        .iter()
        .filter(|profile| profile.is_install_default && profile.path.is_dir())
        .filter(|profile| install_default_paths.insert(normalize_windows_path(&profile.path)))
        .collect();

    if install_defaults.len() == 1 {
        return Ok(install_defaults[0].path.clone());
    }
    if install_defaults.len() > 1 {
        let names = install_defaults
            .iter()
            .map(|profile| format!("{} ({})", profile.name, profile.path.display()))
            .collect::<Vec<_>>()
            .join("\\n");
        return Err(format!(
            "В profiles.ini найдены профили по умолчанию для нескольких установок Firefox, и RustV пока не может понять, какой из них использует обычный Firefox:\\n{}\\n\\nНичего не изменено. Пришлите скриншот этой ошибки или содержимое profiles.ini без личных данных.",
            names
        ));
    }

    // Older Firefox versions use Default=1 directly inside a [ProfileN] section.
    let mut legacy_default_paths = HashSet::new();
    let legacy_defaults: Vec<_> = profiles
        .iter()
        .filter(|profile| profile.is_default && profile.path.is_dir())
        .filter(|profile| legacy_default_paths.insert(normalize_windows_path(&profile.path)))
        .collect();

    if legacy_defaults.len() == 1 {
        return Ok(legacy_defaults[0].path.clone());
    }
    if legacy_defaults.len() > 1 {
        return Err("В profiles.ini отмечено несколько устаревших профилей Default=1. RustV не будет выбирать профиль наугад.".to_string());
    }

    let existing: Vec<_> = profiles
        .iter()
        .filter(|profile| profile.path.is_dir())
        .collect();

    if existing.len() == 1 {
        return Ok(existing[0].path.clone());
    }

    Err(
        "Firefox не указал однозначный профиль по умолчанию. Откройте about:profiles в обычном Firefox и проверьте профиль с пометкой «Профиль по умолчанию». RustV не будет создавать пустой профиль вместо вашего.".to_string()
    )
}

fn find_original_firefox_profile() -> Result<PathBuf, String> {
    let app_data = env::var_os("APPDATA")
        .ok_or("Windows не вернул путь APPDATA для профиля пользователя.")?;
    let profiles_root = PathBuf::from(app_data).join("Mozilla").join("Firefox");
    let ini_path = profiles_root.join("profiles.ini");

    let contents = fs::read_to_string(&ini_path).map_err(|error| {
        format!(
            "Не удалось прочитать список профилей Firefox:\n{}\n\nОшибка: {}",
            ini_path.display(),
            error
        )
    })?;

    let profiles = parse_profiles_ini(&contents, &profiles_root);
    let profile = choose_existing_profile(&profiles)?;

    if !profile.join("prefs.js").is_file() {
        return Err(format!(
            "Найденная папка не похожа на готовый профиль Firefox:\n{}\n\nRustV остановлен, чтобы не создавать отдельный профиль без ваших паролей и cookies.",
            profile.display()
        ));
    }

    let resolved = profile.canonicalize().unwrap_or(profile);
    Ok(resolved)
}


fn should_skip_profile_entry(name: &str, is_directory: bool) -> bool {
    let lower = name.to_ascii_lowercase();
    if is_directory {
        return matches!(
            lower.as_str(),
            "cache2" | "startupcache" | "crashes" | "minidumps" | "shader-cache" | "thumbnails"
        );
    }

    matches!(lower.as_str(), "parent.lock" | ".parentlock" | "lock")
}

fn copy_profile_tree(source: &Path, destination: &Path) -> Result<(), String> {
    fs::create_dir_all(destination).map_err(|error| {
        format!("Не удалось создать папку копии профиля {}: {error}", destination.display())
    })?;

    let entries = fs::read_dir(source).map_err(|error| {
        format!("Не удалось прочитать исходный профиль {}: {error}", source.display())
    })?;

    for entry in entries {
        let entry = entry.map_err(|error| format!("Ошибка чтения содержимого профиля: {error}"))?;
        let entry_type = entry
            .file_type()
            .map_err(|error| format!("Не удалось определить тип элемента профиля: {error}"))?;
        let name = entry.file_name();
        let name_text = name.to_string_lossy();

        if should_skip_profile_entry(&name_text, entry_type.is_dir()) || entry_type.is_symlink() {
            continue;
        }

        let from = entry.path();
        let to = destination.join(&name);

        if entry_type.is_dir() {
            copy_profile_tree(&from, &to)?;
        } else if entry_type.is_file() {
            fs::copy(&from, &to).map_err(|error| {
                format!(
                    "Не удалось скопировать файл профиля {}: {error}",
                    from.display()
                )
            })?;
        }
    }

    Ok(())
}

fn ensure_exported_profile() -> Result<PathBuf, String> {
    let app_data = env::var_os("APPDATA")
        .ok_or("Windows не вернул путь APPDATA для профиля пользователя.")?;
    let profiles_root = PathBuf::from(app_data)
        .join("RustV")
        .join("Firefox")
        .join("Profiles");
    let destination = profiles_root.join("default");

    if destination.join("prefs.js").is_file() {
        return destination.canonicalize().or(Ok(destination));
    }

    if destination.exists() {
        return Err(format!(
            "Папка профиля RustV уже существует, но в ней нет prefs.js:\n{}\n\nЧтобы не затереть данные, RustV не будет перезаписывать её автоматически.",
            destination.display()
        ));
    }

    if any_firefox_process_running() {
        return Err(
            "Перед первым запуском RustV один раз полностью закройте обычный Firefox.\n\nRustV безопасно скопирует ваши пароли, cookies, вход в YouTube, закладки, историю, расширения и настройки в отдельный профиль. После копирования обычный Firefox и RustV смогут запускаться одновременно. Исходный профиль не изменяется.".to_string()
        );
    }

    let source = find_original_firefox_profile()?;

    fs::create_dir_all(&profiles_root).map_err(|error| {
        format!("Не удалось создать папку профилей RustV {}: {error}", profiles_root.display())
    })?;

    let temporary = profiles_root.join(format!(".default-exporting-{}", std::process::id()));
    if temporary.exists() {
        fs::remove_dir_all(&temporary).map_err(|error| {
            format!("Не удалось очистить незавершённую копию профиля {}: {error}", temporary.display())
        })?;
    }

    if let Err(error) = copy_profile_tree(&source, &temporary) {
        let _ = fs::remove_dir_all(&temporary);
        return Err(error);
    }
    if !temporary.join("prefs.js").is_file() {
        let _ = fs::remove_dir_all(&temporary);
        return Err(
            "Копирование профиля завершилось без prefs.js. Исходный профиль не изменён; RustV не будет запускать пустой профиль.".to_string()
        );
    }

    match fs::rename(&temporary, &destination) {
        Ok(()) => {}
        Err(error) if destination.join("prefs.js").is_file() => {
            let _ = fs::remove_dir_all(&temporary);
            let _ = error;
        }
        Err(error) => {
            let _ = fs::remove_dir_all(&temporary);
            return Err(format!(
                "Не удалось завершить экспорт профиля в {}: {error}",
                destination.display()
            ));
        }
    }

    destination.canonicalize().or(Ok(destination))
}

unsafe extern "system" fn collect_visible_window(
    window: Hwnd,
    parameter: LParam,
) -> Bool {
    if IsWindowVisible(window) == 0 {
        return 1;
    }

    let process_ids = &mut *(parameter as *mut Vec<u32>);
    let mut process_id = 0u32;
    if GetWindowThreadProcessId(window, &mut process_id) != 0 && process_id != 0 {
        process_ids.push(process_id);
    }

    1
}

fn visible_window_process_ids() -> HashSet<u32> {
    let mut ids = Vec::<u32>::new();
    unsafe {
        let _ = EnumWindows(Some(collect_visible_window), &mut ids as *mut Vec<u32> as LParam);
    }
    ids.into_iter().collect()
}

fn foreground_process_id() -> Option<u32> {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return None;
        }
        let mut process_id = 0u32;
        if GetWindowThreadProcessId(window, &mut process_id) == 0 || process_id == 0 {
            None
        } else {
            Some(process_id)
        }
    }
}

fn set_process_mode(process_id: u32, background: bool) -> bool {
    unsafe {
        let process = OpenProcess(PROCESS_SET_INFORMATION, 0, process_id);
        if process.is_null() {
            return false;
        }

        let priority = if background {
            BELOW_NORMAL_PRIORITY_CLASS
        } else {
            NORMAL_PRIORITY_CLASS
        };
        let memory = ProcessMemoryPriorityInformation {
            memory_priority: if background {
                MEMORY_PRIORITY_VERY_LOW
            } else {
                MEMORY_PRIORITY_NORMAL
            },
        };

        let cpu_ok = SetPriorityClass(process, priority) != 0;
        let memory_ok = SetProcessInformation(
            process,
            PROCESS_MEMORY_PRIORITY_CLASS,
            &memory as *const ProcessMemoryPriorityInformation as *const c_void,
            std::mem::size_of::<ProcessMemoryPriorityInformation>() as u32,
        ) != 0;

        let _ = CloseHandle(process);
        cpu_ok || memory_ok
    }
}

fn update_process_modes(
    process_ids: &[u32],
    background: bool,
    applied_modes: &mut HashMap<u32, bool>,
) {
    let current: HashSet<u32> = process_ids.iter().copied().collect();
    applied_modes.retain(|pid, _| current.contains(pid));

    for &process_id in process_ids {
        if applied_modes.get(&process_id).copied() == Some(background) {
            continue;
        }

        if set_process_mode(process_id, background) {
            applied_modes.insert(process_id, background);
        }
    }
}

fn supervise_firefox(firefox_exe: &Path, mut child: Child) -> std::io::Result<()> {
    let mut applied_modes = HashMap::<u32, bool>::new();
    let mut has_seen_browser_window = false;
    let mut child_finished = false;
    let mut no_process_since: Option<Instant> = None;

    loop {
        let process_ids = firefox_process_ids(firefox_exe);
        let visible = visible_window_process_ids();

        if process_ids.iter().any(|pid| visible.contains(pid)) {
            has_seen_browser_window = true;
        }

        let foreground_is_firefox = foreground_process_id()
            .map(|pid| process_ids.contains(&pid))
            .unwrap_or(false);

        let background = has_seen_browser_window
            && !process_ids.is_empty()
            && !foreground_is_firefox;

        update_process_modes(&process_ids, background, &mut applied_modes);

        if !child_finished {
            child_finished = child.try_wait()?.is_some();
        }

        if process_ids.is_empty() && child_finished {
            let since = no_process_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= Duration::from_secs(4) {
                break;
            }
        } else {
            no_process_since = None;
        }

        thread::sleep(Duration::from_millis(900));
    }

    Ok(())
}

fn run() -> Result<(), String> {
    let executable = env::current_exe()
        .map_err(|error| format!("Не удалось определить путь RustV: {error}"))?;
    let install_dir = executable
        .parent()
        .ok_or("Не удалось определить папку RustV.")?;
    let firefox_exe = install_dir.join("firefox.exe");

    if !firefox_exe.is_file() {
        return Err(format!(
            "Не найден firefox.exe:\n{}\n\nПереустановите RustV Firefox.",
            firefox_exe.display()
        ));
    }

    let exported_profile = ensure_exported_profile()?;
    let arguments: Vec<_> = env::args_os().skip(1).collect();

    let child = Command::new(&firefox_exe)
        .arg("-profile")
        .arg(&exported_profile)
        .args(arguments)
        .spawn()
        .map_err(|error| format!("Не удалось запустить Firefox: {error}"))?;

    supervise_firefox(&firefox_exe, child)
        .map_err(|error| format!("Ошибка RustV Core: {error}"))?;

    Ok(())
}

fn main() {
    if let Err(error) = run() {
        show_error(&error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_finds_legacy_default_profile() {
        let ini = "[General]\nStartWithLastProfile=1\n[Profile0]\nName=default-release\nIsRelative=1\nPath=Profiles/abc.default-release\nDefault=1\n";
        let profiles = parse_profiles_ini(ini, Path::new(r"C:\Users\Test\AppData\Roaming\Mozilla\Firefox"));
        assert_eq!(profiles.len(), 1);
        assert!(profiles[0].is_install_default);
        assert!(!profiles[0].is_default);
        assert_eq!(profiles[0].name, "default-release");
        assert!(profiles[0].path.ends_with("Profiles/abc.default-release"));
    }

    #[test]
    fn install_section_wins_over_legacy_compatibility_default() {
        let ini = "[Profile0]\\nName=default-release\\nIsRelative=1\\nPath=Profiles/main.default-release\\n[Profile1]\\nName=default\\nIsRelative=1\\nPath=Profiles/old.default\\nDefault=1\\n[InstallABC123]\\nDefault=Profiles/main.default-release\\nLocked=1\\n";
        let root = std::env::temp_dir().join(format!("rustv-profile-test-{}", std::process::id()));
        let release = root.join("Profiles").join("main.default-release");
        let legacy = root.join("Profiles").join("old.default");
        fs::create_dir_all(&release).unwrap();
        fs::create_dir_all(&legacy).unwrap();

        let profiles = parse_profiles_ini(ini, &root);
        let selected = profiles.iter().find(|profile| profile.name == "default-release").unwrap();
        let old = profiles.iter().find(|profile| profile.name == "default").unwrap();

        assert!(selected.is_install_default);
        assert!(!selected.is_default);
        assert!(old.is_default);
        assert!(!old.is_install_default);
        assert_eq!(choose_existing_profile(&profiles).unwrap(), release);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn parser_supports_absolute_profile_paths() {
        let ini = "[Profile2]\nName=work\nIsRelative=0\nPath=D:\\FirefoxData\\work\n";
        let profiles = parse_profiles_ini(ini, Path::new(r"C:\ProfilesRoot"));
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].path, PathBuf::from(r"D:\FirefoxData\work"));
    }

    #[test]
    fn refuses_to_guess_between_multiple_non_default_profiles() {
        let profiles = vec![
            FirefoxProfile { name: "one".into(), path: PathBuf::from(r"C:\one"), is_default: false, is_install_default: false },
            FirefoxProfile { name: "two".into(), path: PathBuf::from(r"C:\two"), is_default: false, is_install_default: false },
        ];
        assert!(choose_existing_profile(&profiles).is_err());
    }

    #[test]
    fn foreground_and_background_levels_are_distinct() {
        assert_ne!(BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS);
        assert!(MEMORY_PRIORITY_VERY_LOW < MEMORY_PRIORITY_NORMAL);
    }

    #[test]
    fn export_skips_profile_locks_and_rebuildable_caches() {
        assert!(should_skip_profile_entry("parent.lock", false));
        assert!(should_skip_profile_entry("cache2", true));
        assert!(should_skip_profile_entry("startupCache", true));
        assert!(!should_skip_profile_entry("key4.db", false));
        assert!(!should_skip_profile_entry("storage", true));
        assert!(!should_skip_profile_entry("cookies.sqlite", false));
    }
}
