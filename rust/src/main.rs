#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
compile_error!("RustV Core currently targets Windows only.");

use std::{
    collections::{HashMap, HashSet},
    env,
    ffi::c_void,
    fs,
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
const GWL_EXSTYLE: i32 = -20;
const WS_EX_LAYERED: isize = 0x0008_0000;
const LWA_ALPHA: u32 = 0x0000_0002;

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
    fn GetWindowLongPtrW(window: Hwnd, index: i32) -> isize;
    fn SetWindowLongPtrW(window: Hwnd, index: i32, value: isize) -> isize;
    fn SetLayeredWindowAttributes(window: Hwnd, color_key: u32, alpha: u8, flags: u32) -> Bool;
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

fn load_window_opacity() -> u8 {
    let Some(appdata) = env::var_os("APPDATA") else {
        return 100;
    };
    let file = PathBuf::from(appdata)
        .join("RustV")
        .join("Firefox")
        .join("window-opacity.txt");
    fs::read_to_string(file)
        .ok()
        .and_then(|value| value.trim().parse::<u8>().ok())
        .map(|value| value.clamp(70, 100))
        .unwrap_or(100)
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

fn open_profile_manager(install_dir: &Path) -> Result<Option<PathBuf>, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let script = install_dir.join("_RustV").join("ProfileManager.ps1");
    if !script.is_file() {
        return Err(format!("Не найден менеджер профилей RustV:\n{}", script.display()));
    }

    let output = Command::new("powershell.exe")
        .args(["-NoLogo", "-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg("-RustVInstallDir")
        .arg(install_dir)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| format!("Не удалось открыть менеджер профилей: {error}"))?;

    if output.status.code() == Some(2) {
        return Ok(None);
    }
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Ошибка менеджера профилей:\n{}", detail.trim()));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let selected = stdout.lines().rev().find(|line| !line.trim().is_empty())
        .map(str::trim)
        .ok_or("Менеджер профилей не вернул путь выбранного профиля.")?;
    let path = PathBuf::from(selected);
    if !path.is_dir() {
        return Err(format!("Папка профиля RustV не найдена:\n{}", path.display()));
    }
    Ok(Some(path))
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

struct WindowOpacityContext<'a> {
    process_ids: &'a HashSet<u32>,
    alpha: u8,
}

unsafe extern "system" fn apply_window_opacity_callback(window: Hwnd, parameter: LParam) -> Bool {
    if IsWindowVisible(window) == 0 {
        return 1;
    }
    let context = &*(parameter as *const WindowOpacityContext<'_>);
    let mut process_id = 0u32;
    if GetWindowThreadProcessId(window, &mut process_id) == 0
        || !context.process_ids.contains(&process_id)
    {
        return 1;
    }

    let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
    if style & WS_EX_LAYERED == 0 {
        let _ = SetWindowLongPtrW(window, GWL_EXSTYLE, style | WS_EX_LAYERED);
    }
    let _ = SetLayeredWindowAttributes(window, 0, context.alpha, LWA_ALPHA);
    1
}

fn apply_window_opacity(process_ids: &HashSet<u32>, opacity: u8) {
    let context = WindowOpacityContext {
        process_ids,
        alpha: ((opacity.clamp(70, 100) as u16 * 255) / 100) as u8,
    };
    unsafe {
        let _ = EnumWindows(
            Some(apply_window_opacity_callback),
            &context as *const WindowOpacityContext<'_> as LParam,
        );
    }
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

fn supervise_firefox(firefox_exe: &Path, mut child: Child, opacity: u8) -> std::io::Result<()> {
    let mut applied_modes = HashMap::<u32, bool>::new();
    let mut has_seen_browser_window = false;
    let mut child_finished = false;
    let mut no_process_since: Option<Instant> = None;

    loop {
        let process_ids = firefox_process_ids(firefox_exe);
        let visible = visible_window_process_ids();
        apply_window_opacity(&process_ids.iter().copied().collect(), opacity);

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

    let Some(selected_profile) = open_profile_manager(install_dir)? else {
        return Ok(());
    };
    let arguments: Vec<_> = env::args_os().skip(1).collect();

    let child = Command::new(&firefox_exe)
        .arg("-no-remote")
        .arg("-profile")
        .arg(&selected_profile)
        .args(arguments)
        .spawn()
        .map_err(|error| format!("Не удалось запустить Firefox: {error}"))?;

    supervise_firefox(&firefox_exe, child, load_window_opacity())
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
    fn foreground_and_background_priority_levels_are_distinct() {
        assert_ne!(BELOW_NORMAL_PRIORITY_CLASS, NORMAL_PRIORITY_CLASS);
        assert!(MEMORY_PRIORITY_VERY_LOW < MEMORY_PRIORITY_NORMAL);
    }
}
