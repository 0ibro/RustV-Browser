#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use windows::core::{w, HSTRING, Interface, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{HBRUSH, COLOR_WINDOW, UpdateWindow};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::*;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const CLASS_NAME: PCWSTR = w!("RustVSetupWindow");
const ID_INSTALL: i32 = 101;
const ID_UNINSTALL: i32 = 102;
const ID_EXIT: i32 = 103;
const ID_PATH: i32 = 104;
const ID_DESKTOP: i32 = 105;
const ID_START_MENU: i32 = 106;

const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\RustV Browser";

const BROWSER_EXE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rustv-browser.exe"));

thread_local! {
    static SETUP: RefCell<Option<SetupState>> = const { RefCell::new(None) };
}

struct SetupState {
    hwnd: HWND,
    path_edit: HWND,
    desktop_check: HWND,
    start_menu_check: HWND,
    status: HWND,
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();

    if args.first().map(String::as_str) == Some("--remove-folder") {
        let remove_profile = args.iter().any(|arg| arg == "--remove-data");
        finalize_uninstall(args.get(1).map(PathBuf::from), remove_profile);
        return;
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let launched_as_uninstaller = env::current_exe()
        .ok()
        .and_then(|path| path.file_name().map(|name| name.eq_ignore_ascii_case("uninstall.exe")))
        .unwrap_or(false);

    if args.first().map(String::as_str) == Some("--uninstall") || launched_as_uninstaller {
        uninstall();
        return;
    }

    if let Err(error) = run_setup() {
        show_message(None, &error, "RustV Browser — ошибка", MB_OK | MB_ICONERROR);
    }
}

fn run_setup() -> Result<(), String> {
    let instance = unsafe {
        GetModuleHandleW(None)
            .map(|module| HINSTANCE(module.0))
            .map_err(|error| format!("Не удалось получить модуль приложения: {error}"))?
    };

    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        hbrBackground: HBRUSH((COLOR_WINDOW.0 as isize + 1) as *mut _),
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };

    if unsafe { RegisterClassW(&class) } == 0 {
        return Err("Не удалось зарегистрировать окно установщика.".to_string());
    }

    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
            &HSTRING::from("RustV Browser — установка"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            620,
            455,
            None,
            None,
            Some(instance),
            None,
        )
        .map_err(|error| format!("Не удалось создать окно установщика: {error}"))?
    };

    let path_edit;
    let desktop_check;
    let start_menu_check;
    let status;

    unsafe {
        create_control(instance, hwnd, w!("STATIC"), "RustV Browser", 32, 24, 520, 42, 0, WINDOW_EX_STYLE(0), WINDOW_STYLE(0));
        create_control(
            instance,
            hwnd,
            w!("STATIC"),
            "Установка браузера на этом компьютере",
            34,
            69,
            520,
            24,
            0,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(0),
        );
        create_control(
            instance,
            hwnd,
            w!("STATIC"),
            "Папка установки",
            34,
            124,
            520,
            22,
            0,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(0),
        );
        path_edit = create_control(
            instance,
            hwnd,
            w!("EDIT"),
            &default_install_path().to_string_lossy(),
            34,
            151,
            536,
            30,
            ID_PATH,
            WS_EX_CLIENTEDGE,
            WINDOW_STYLE(0x0080),
        );

        desktop_check = create_control(
            instance,
            hwnd,
            w!("BUTTON"),
            "Создать ярлык на рабочем столе",
            34,
            207,
            520,
            28,
            ID_DESKTOP,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(0x0003),
        );
        start_menu_check = create_control(
            instance,
            hwnd,
            w!("BUTTON"),
            "Добавить RustV Browser в меню «Пуск»",
            34,
            244,
            520,
            28,
            ID_START_MENU,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(0x0003),
        );
        let _ = SendMessageW(desktop_check, 0x00F1, Some(WPARAM(1)), Some(LPARAM(0)));
        let _ = SendMessageW(start_menu_check, 0x00F1, Some(WPARAM(1)), Some(LPARAM(0)));

        status = create_control(
            instance,
            hwnd,
            w!("STATIC"),
            "Установка для текущего пользователя. Права администратора не нужны.",
            34,
            295,
            536,
            38,
            0,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(0),
        );

        create_control(
            instance,
            hwnd,
            w!("BUTTON"),
            "Установить",
            270,
            355,
            140,
            38,
            ID_INSTALL,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(0x0001),
        );
        create_control(
            instance,
            hwnd,
            w!("BUTTON"),
            "Удалить",
            420,
            355,
            100,
            38,
            ID_UNINSTALL,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(0),
        );
        create_control(
            instance,
            hwnd,
            w!("BUTTON"),
            "Закрыть",
            34,
            355,
            100,
            38,
            ID_EXIT,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(0),
        );

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = UpdateWindow(hwnd);
    }

    SETUP.with(|state| {
        *state.borrow_mut() = Some(SetupState {
            hwnd,
            path_edit,
            desktop_check,
            start_menu_check,
            status,
        });
    });

    let mut message = MSG::default();
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

unsafe fn create_control(
    instance: HINSTANCE,
    parent: HWND,
    class_name: PCWSTR,
    text: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    control_id: i32,
    extended_style: WINDOW_EX_STYLE,
    style: WINDOW_STYLE,
) -> HWND {
    CreateWindowExW(
        extended_style,
        class_name,
        &HSTRING::from(text),
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
        x,
        y,
        width,
        height,
        Some(parent),
        Some(HMENU(control_id as usize as *mut core::ffi::c_void)),
        Some(instance),
        None,
    )
    .expect("Не удалось создать элемент окна установщика")
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            match id {
                ID_INSTALL => {
                    SETUP.with(|slot| {
                        if let Some(state) = slot.borrow().as_ref() {
                            let path = read_control_text(state.path_edit);
                            let desktop = SendMessageW(state.desktop_check, 0x00F0, Some(WPARAM(0)), Some(LPARAM(0))).0 == 1;
                            let start_menu =
                                SendMessageW(state.start_menu_check, 0x00F0, Some(WPARAM(0)), Some(LPARAM(0))).0 == 1;

                            let result = install_browser(PathBuf::from(path), desktop, start_menu);
                            match result {
                                Ok(browser_path) => {
                                    let _ = SetWindowTextW(
                                        state.status,
                                        &HSTRING::from("Готово! RustV Browser установлен. Ярлыки созданы."),
                                    );
                                    let _ = MessageBoxW(
                                        Some(state.hwnd),
                                        &HSTRING::from(format!(
                                            "Установка завершена.\n\nБраузер находится здесь:\n{}",
                                            browser_path.display()
                                        )),
                                        &HSTRING::from("RustV Browser"),
                                        MB_OK | MB_ICONINFORMATION,
                                    );
                                    let _ = Command::new(browser_path).spawn();
                                }
                                Err(error) => {
                                    let _ = SetWindowTextW(state.status, &HSTRING::from(error.as_str()));
                                    let _ = MessageBoxW(
                                        Some(state.hwnd),
                                        &HSTRING::from(error),
                                        &HSTRING::from("Ошибка установки"),
                                        MB_OK | MB_ICONERROR,
                                    );
                                }
                            }
                        }
                    });
                    LRESULT(0)
                }
                ID_UNINSTALL => {
                    uninstall();
                    LRESULT(0)
                }
                ID_EXIT => {
                    let _ = DestroyWindow(hwnd);
                    LRESULT(0)
                }
                _ => DefWindowProcW(hwnd, message, wparam, lparam),
            }
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn default_install_path() -> PathBuf {
    if let Some(existing) = registered_install_path() {
        return existing;
    }
    let local = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    local.join("Programs").join("RustV Browser")
}

fn install_browser(
    install_dir: PathBuf,
    create_desktop_shortcut: bool,
    create_start_menu_shortcut: bool,
) -> Result<PathBuf, String> {
    if install_dir.as_os_str().is_empty() {
        return Err("Укажи папку для установки.".to_string());
    }

    fs::create_dir_all(&install_dir)
        .map_err(|error| format!("Не удалось создать папку установки: {error}"))?;

    let browser_exe = install_dir.join("rustv-browser.exe");
    let uninstaller_exe = install_dir.join("uninstall.exe");

    fs::write(&browser_exe, BROWSER_EXE)
        .map_err(|error| format!("Не удалось записать файлы браузера: {error}"))?;

    let current_setup = env::current_exe()
        .map_err(|error| format!("Не удалось определить установщик: {error}"))?;
    fs::copy(&current_setup, &uninstaller_exe)
        .map_err(|error| format!("Не удалось создать деинсталлятор: {error}"))?;

    let desktop_link = desktop_directory().join("RustV Browser.lnk");
    if create_desktop_shortcut {
        create_shortcut(&browser_exe, &desktop_link)?;
    } else {
        let _ = fs::remove_file(&desktop_link);
    }

    let start_menu_dir = start_menu_directory();
    let start_link = start_menu_dir.join("RustV Browser.lnk");
    if create_start_menu_shortcut {
        fs::create_dir_all(&start_menu_dir)
            .map_err(|error| format!("Не удалось создать папку меню «Пуск»: {error}"))?;
        create_shortcut(&browser_exe, &start_link)?;
    } else {
        let _ = fs::remove_file(&start_link);
        let _ = fs::remove_dir(&start_menu_dir);
    }

    register_uninstall_entry(&install_dir, &browser_exe, &uninstaller_exe)?;

    Ok(browser_exe)
}

fn create_shortcut(target: &Path, shortcut: &Path) -> Result<(), String> {
    let target_wide = to_wide(&target.to_string_lossy());
    let working_wide = to_wide(
        target
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_string_lossy()
            .as_ref(),
    );
    let shortcut_wide = to_wide(&shortcut.to_string_lossy());
    let description = to_wide("RustV Browser");

    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|error| format!("Не удалось создать ярлык: {error}"))?;
        link.SetPath(PCWSTR::from_raw(target_wide.as_ptr()))
            .map_err(|error| format!("Не удалось задать путь ярлыка: {error}"))?;
        link.SetWorkingDirectory(PCWSTR::from_raw(working_wide.as_ptr()))
            .map_err(|error| format!("Не удалось задать рабочую папку ярлыка: {error}"))?;
        link.SetDescription(PCWSTR::from_raw(description.as_ptr()))
            .map_err(|error| format!("Не удалось задать описание ярлыка: {error}"))?;

        let persist: IPersistFile = link
            .cast()
            .map_err(|error| format!("Не удалось сохранить ярлык: {error}"))?;
        persist
            .Save(PCWSTR::from_raw(shortcut_wide.as_ptr()), true)
            .map_err(|error| format!("Не удалось записать ярлык: {error}"))?;
    }
    Ok(())
}

fn register_uninstall_entry(
    install_dir: &Path,
    browser_exe: &Path,
    uninstaller_exe: &Path,
) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(UNINSTALL_KEY)
        .map_err(|error| format!("Не удалось зарегистрировать приложение в Windows: {error}"))?;

    let uninstall_string = format!("\"{}\" --uninstall", uninstaller_exe.display());
    let install_location = install_dir.to_string_lossy().to_string();
    let display_icon = browser_exe.to_string_lossy().to_string();
    let size_kb = fs::metadata(browser_exe)
        .map(|metadata| (metadata.len() / 1024).min(u32::MAX as u64) as u32)
        .unwrap_or(0);

    key.set_value("DisplayName", &"RustV Browser")
        .map_err(|error| format!("Не удалось записать имя приложения: {error}"))?;
    key.set_value("DisplayVersion", &"0.2.0")
        .map_err(|error| format!("Не удалось записать версию: {error}"))?;
    key.set_value("Publisher", &"RustV")
        .map_err(|error| format!("Не удалось записать издателя: {error}"))?;
    key.set_value("InstallLocation", &install_location)
        .map_err(|error| format!("Не удалось записать папку установки: {error}"))?;
    key.set_value("UninstallString", &uninstall_string)
        .map_err(|error| format!("Не удалось зарегистрировать удаление: {error}"))?;
    key.set_value("DisplayIcon", &display_icon)
        .map_err(|error| format!("Не удалось записать значок приложения: {error}"))?;
    key.set_value("EstimatedSize", &size_kb)
        .map_err(|error| format!("Не удалось записать размер приложения: {error}"))?;
    key.set_value("NoModify", &1u32)
        .map_err(|error| format!("Не удалось записать параметры приложения: {error}"))?;
    key.set_value("NoRepair", &1u32)
        .map_err(|error| format!("Не удалось записать параметры приложения: {error}"))?;
    Ok(())
}

fn uninstall() {
    let Some(install_dir) = registered_install_path() else {
        show_message(
            None,
            "RustV Browser не найден в списке установленных приложений.",
            "Удаление",
            MB_OK | MB_ICONINFORMATION,
        );
        return;
    };

    let answer = show_message(
        None,
        "Удалить RustV Browser с этого компьютера?\n\nЯрлыки и запись в списке приложений Windows будут удалены.",
        "Удаление RustV Browser",
        MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
    );
    if answer != IDYES {
        return;
    }

    let data_answer = show_message(
        None,
        "Также удалить профиль браузера: историю, cookies, кэш и настройки?\n\nВыбери «Нет», чтобы сохранить данные.",
        "Пользовательские данные",
        MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
    );
    remove_shortcuts();
    remove_uninstall_entry();

    let current = match env::current_exe() {
        Ok(path) => path,
        Err(error) => {
            show_message(
                None,
                &format!("Не удалось запустить удаление файлов: {error}"),
                "Ошибка удаления",
                MB_OK | MB_ICONERROR,
            );
            return;
        }
    };

    let helper = env::temp_dir().join(format!("rustv-remove-{}.exe", std::process::id()));
    if let Err(error) = fs::copy(&current, &helper) {
        show_message(
            None,
            &format!("Не удалось подготовить удаление папки приложения: {error}"),
            "Ошибка удаления",
            MB_OK | MB_ICONERROR,
        );
        return;
    }

    let mut helper_command = Command::new(&helper);
    helper_command.arg("--remove-folder").arg(&install_dir);
    if data_answer == IDYES {
        helper_command.arg("--remove-data");
    }

    match helper_command.spawn()
    {
        Ok(_) => {
            show_message(
                None,
                "Удаление запущено. Файлы приложения будут удалены после закрытия этого окна.",
                "RustV Browser",
                MB_OK | MB_ICONINFORMATION,
            );
            std::process::exit(0);
        }
        Err(error) => show_message(
            None,
            &format!("Не удалось запустить помощник удаления: {error}"),
            "Ошибка удаления",
            MB_OK | MB_ICONERROR,
        ),
    };
}

fn finalize_uninstall(install_dir: Option<PathBuf>, remove_profile: bool) {
    let Some(install_dir) = install_dir else {
        return;
    };

    thread::sleep(Duration::from_millis(900));
    let mut removed = false;
    for _ in 0..30 {
        match fs::remove_dir_all(&install_dir) {
            Ok(()) => {
                removed = true;
                break;
            }
            Err(_) => thread::sleep(Duration::from_millis(500)),
        }
    }

    if !removed {
        show_message(
            None,
            "Не удалось полностью удалить папку приложения. Закрой RustV Browser и повтори удаление.",
            "Удаление не завершено",
            MB_OK | MB_ICONERROR,
        );
    }

    if removed && remove_profile {
        let local = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(env::temp_dir);
        let profile = local.join("RustV").join("Browser");
        if let Err(error) = fs::remove_dir_all(&profile) {
            show_message(
                None,
                &format!("Браузер удалён, но профиль не удалось очистить: {error}"),
                "Очистка профиля",
                MB_OK | MB_ICONWARNING,
            );
        }
    }

    if let Ok(helper_path) = env::current_exe() {
        let command = format!(
            "ping 127.0.0.1 -n 2 > nul & del /f /q \"{}\"",
            helper_path.display()
        );
        let _ = Command::new("cmd.exe").args(["/C", &command]).spawn();
    }
}

fn registered_install_path() -> Option<PathBuf> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu.open_subkey(UNINSTALL_KEY).ok()?;
    let value: String = key.get_value("InstallLocation").ok()?;
    Some(PathBuf::from(value))
}

fn remove_uninstall_entry() {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = hkcu.delete_subkey_all(UNINSTALL_KEY);
}

fn remove_shortcuts() {
    let _ = fs::remove_file(desktop_directory().join("RustV Browser.lnk"));
    let start_menu_dir = start_menu_directory();
    let _ = fs::remove_file(start_menu_dir.join("RustV Browser.lnk"));
    let _ = fs::remove_dir(start_menu_dir);
}

fn desktop_directory() -> PathBuf {
    env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join("Desktop")
}

fn start_menu_directory() -> PathBuf {
    env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("RustV Browser")
}

fn read_control_text(hwnd: HWND) -> String {
    unsafe {
        let length = GetWindowTextLengthW(hwnd).max(0) as usize;
        let mut buffer = vec![0u16; length + 1];
        let copied = GetWindowTextW(hwnd, &mut buffer).max(0) as usize;
        String::from_utf16_lossy(&buffer[..copied.min(buffer.len())])
    }
}

fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn show_message(
    parent: Option<HWND>,
    message: &str,
    title: &str,
    flags: MESSAGEBOX_STYLE,
) -> MESSAGEBOX_RESULT {
    unsafe {
        MessageBoxW(
            parent,
            &HSTRING::from(message),
            &HSTRING::from(title),
            flags,
        )
    }
}
