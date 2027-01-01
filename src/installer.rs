#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::cell::RefCell;
use std::env;
use std::fs;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use sha2::{Digest, Sha256};
use windows::core::{w, HSTRING, Interface, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, FillRect, RoundRect,
    SelectObject, SetBkMode, SetTextColor, TextOutW, HBRUSH, HGDIOBJ, HDC, COLOR_WINDOW,
    BACKGROUND_MODE, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{InitCommonControls, PBM_SETMARQUEE, PBM_SETPOS};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const CLASS_NAME: PCWSTR = w!("RustVSetupWindow");
const ID_INSTALL: i32 = 101;
const ID_EXIT: i32 = 102;
const ID_PATH: i32 = 103;
const ID_DESKTOP: i32 = 104;
const ID_START_MENU: i32 = 105;
const ID_RESET_PATH: i32 = 106;
const ID_PROGRESS: i32 = 107;
const ID_STATUS: i32 = 108;
const WM_INSTALL_DONE: u32 = WM_APP + 17;
const PBM_SETMARQUEE_LOCAL: u32 = 0x040A;
const PBM_SETPOS_LOCAL: u32 = 0x0402;
const PBS_MARQUEE_LOCAL: u32 = 0x0008;
const BM_GETCHECK_LOCAL: u32 = 0x00F0;
const BST_CHECKED_LOCAL: isize = 1;
const UNINSTALL_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\RustV Browser";
const INSTALL_MARKER_NAME: &str = ".rustv-browser-install";
const INSTALL_MARKER_CONTENT: &str = "RustV Browser installation marker v1";

const EXPECTED_BROWSER_SHA256: &str = match option_env!("RUSTV_BROWSER_SHA256") {
    Some(value) => value,
    None => "",
};
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const CREATE_NO_WINDOW_LOCAL: u32 = 0x08000000;

thread_local! {
    static SETUP: RefCell<Option<SetupState>> = const { RefCell::new(None) };
}

struct SetupState {
    hwnd: HWND,
    path_edit: HWND,
    desktop_check: HWND,
    start_menu_check: HWND,
    install_button: HWND,
    close_button: HWND,
    status: HWND,
    progress: HWND,
    busy: bool,
}

struct InstallOutcome {
    browser_exe: PathBuf,
    warnings: Vec<String>,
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
        InitCommonControls();
    }

    let launched_as_uninstaller = env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.eq_ignore_ascii_case("uninstall.exe"))
        })
        .unwrap_or(false);

    if args.first().map(String::as_str) == Some("--uninstall") || launched_as_uninstaller {
        uninstall();
        return;
    }

    if EXPECTED_BROWSER_SHA256.len() != 64 {
        show_message(
            None,
            "Этот установщик собран без контрольной суммы браузера. Скачай актуальный Setup из GitHub Actions.",
            "RustV Browser — ошибка сборки",
            MB_OK | MB_ICONERROR,
        );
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
            &HSTRING::from("RustV Browser Setup"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            700,
            570,
            None,
            None,
            Some(instance),
            None,
        )
        .map_err(|error| format!("Не удалось создать окно установщика: {error}"))?
    };

    let (path_edit, desktop_check, start_menu_check, install_button, close_button, status, progress);

    unsafe {
        create_control(
            instance, hwnd, w!("STATIC"), "ПАПКА УСТАНОВКИ",
            34, 165, 250, 22, 0, WINDOW_EX_STYLE(0), WINDOW_STYLE(0),
        );
        path_edit = create_control(
            instance,
            hwnd,
            w!("EDIT"),
            &default_install_path().to_string_lossy(),
            34,
            192,
            490,
            34,
            ID_PATH,
            WS_EX_CLIENTEDGE,
            WINDOW_STYLE(0x0080),
        );
        create_control(
            instance, hwnd, w!("BUTTON"), "Сбросить",
            535, 192, 115, 34, ID_RESET_PATH, WINDOW_EX_STYLE(0), WINDOW_STYLE(0),
        );

        desktop_check = create_control(
            instance,
            hwnd,
            w!("BUTTON"),
            "Ярлык на рабочем столе",
            35,
            249,
            260,
            28,
            ID_DESKTOP,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(0x0003),
        );
        start_menu_check = create_control(
            instance,
            hwnd,
            w!("BUTTON"),
            "Ярлык в меню «Пуск»",
            35,
            286,
            260,
            28,
            ID_START_MENU,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(0x0003),
        );
        let _ = SendMessageW(
            desktop_check,
            0x00F1,
            Some(WPARAM(1)),
            Some(LPARAM(0)),
        );
        let _ = SendMessageW(
            start_menu_check,
            0x00F1,
            Some(WPARAM(1)),
            Some(LPARAM(0)),
        );

        progress = create_control(
            instance,
            hwnd,
            w!("msctls_progress32"),
            "",
            35,
            355,
            615,
            13,
            ID_PROGRESS,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(PBS_MARQUEE_LOCAL),
        );
        status = create_control(
            instance,
            hwnd,
            w!("STATIC"),
            "Установка для текущего пользователя. Права администратора не нужны.",
            35,
            378,
            615,
            38,
            ID_STATUS,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(0),
        );

        install_button = create_control(
            instance,
            hwnd,
            w!("BUTTON"),
            "Установить RustV",
            378,
            450,
            160,
            42,
            ID_INSTALL,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(0x0001),
        );
        close_button = create_control(
            instance,
            hwnd,
            w!("BUTTON"),
            "Закрыть",
            548,
            450,
            102,
            42,
            ID_EXIT,
            WINDOW_EX_STYLE(0),
            WINDOW_STYLE(0),
        );

        let _ = ShowWindow(hwnd, SW_SHOW);
    }

    SETUP.with(|slot| {
        *slot.borrow_mut() = Some(SetupState {
            hwnd,
            path_edit,
            desktop_check,
            start_menu_check,
            install_button,
            close_button,
            status,
            progress,
            busy: false,
        });
    });

    let mut message = MSG::default();
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        CoUninitialize();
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
        WM_PAINT => {
            paint_window(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            match id {
                ID_INSTALL => {
                    begin_install();
                    LRESULT(0)
                }
                ID_RESET_PATH => {
                    SETUP.with(|slot| {
                        if let Some(state) = slot.borrow().as_ref() {
                            let _ = SetWindowTextW(
                                state.path_edit,
                                &HSTRING::from(default_install_path().to_string_lossy().to_string()),
                            );
                        }
                    });
                    LRESULT(0)
                }
                ID_EXIT => {
                    let busy = SETUP.with(|slot| {
                        slot.borrow().as_ref().map(|state| state.busy).unwrap_or(false)
                    });
                    if !busy {
                        let _ = DestroyWindow(hwnd);
                    }
                    LRESULT(0)
                }
                _ => DefWindowProcW(hwnd, message, wparam, lparam),
            }
        }
        WM_INSTALL_DONE => {
            let result = Box::from_raw(lparam.0 as *mut Result<InstallOutcome, String>);
            finish_install(*result);
            LRESULT(0)
        }
        WM_CLOSE => {
            let busy = SETUP.with(|slot| {
                slot.borrow().as_ref().map(|state| state.busy).unwrap_or(false)
            });
            if !busy {
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

fn paint_window(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut client = RECT::default();
        let _ = GetClientRect(hwnd, &mut client);

        let background = CreateSolidBrush(COLORREF(0x00F5F6FA));
        let _ = FillRect(hdc, &client, background);
        let _ = DeleteObject(HGDIOBJ(background.0));

        let header = CreateSolidBrush(COLORREF(0x002C1B18));
        let header_rect = RECT {
            left: 0,
            top: 0,
            right: client.right,
            bottom: 142,
        };
        let _ = FillRect(hdc, &header_rect, header);
        let _ = DeleteObject(HGDIOBJ(header.0));

        let accent = CreateSolidBrush(COLORREF(0x00A66B71));
        let accent_rect = RECT {
            left: 0,
            top: 0,
            right: 7,
            bottom: 142,
        };
        let _ = FillRect(hdc, &accent_rect, accent);
        let _ = DeleteObject(HGDIOBJ(accent.0));

        let logo_brush = CreateSolidBrush(COLORREF(0x00806BFA));
        let old_brush = SelectObject(hdc, HGDIOBJ(logo_brush.0));
        let _ = RoundRect(hdc, 34, 31, 82, 79, 10, 10);
        let _ = SelectObject(hdc, old_brush);
        let _ = DeleteObject(HGDIOBJ(logo_brush.0));

        let bold = CreateFontW(
            28, 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY,
            0, w!("Segoe UI"),
        );
        let old_font = SelectObject(hdc, HGDIOBJ(bold.0));
        let _ = SetBkMode(hdc, BACKGROUND_MODE(1));
        let _ = SetTextColor(hdc, COLORREF(0x00FFFFFF));
        let _ = gdi_text(hdc, 96, 28, "RustV Browser");
        let _ = SelectObject(hdc, old_font);
        let _ = DeleteObject(HGDIOBJ(bold.0));

        let normal = CreateFontW(
            16, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY,
            0, w!("Segoe UI"),
        );
        let old_font = SelectObject(hdc, HGDIOBJ(normal.0));
        let _ = SetTextColor(hdc, COLORREF(0x00DCD9E8));
        let _ = gdi_text(hdc, 97, 65, "Установка без лишних компонентов");
        let _ = SetTextColor(hdc, COLORREF(0x00AFA7CA));
        let _ = gdi_text(hdc, 35, 111, "WINDOWS 10 / 11   •   X64");
        let _ = SelectObject(hdc, old_font);
        let _ = DeleteObject(HGDIOBJ(normal.0));

        let card = CreateSolidBrush(COLORREF(0x00FFFFFF));
        let old_brush = SelectObject(hdc, HGDIOBJ(card.0));
        let _ = RoundRect(hdc, 20, 153, client.right - 20, 425, 12, 12);
        let _ = SelectObject(hdc, old_brush);
        let _ = DeleteObject(HGDIOBJ(card.0));

        let small = CreateFontW(
            14, 0, 0, 0, 600, 0, 0, 0, DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY,
            0, w!("Segoe UI"),
        );
        let old_font = SelectObject(hdc, HGDIOBJ(small.0));
        let _ = SetTextColor(hdc, COLORREF(0x00545B70));
        let _ = gdi_text(hdc, 35, 322, "ЗАГРУЗКА И ПРОВЕРКА");
        let _ = SelectObject(hdc, old_font);
        let _ = DeleteObject(HGDIOBJ(small.0));

        let _ = EndPaint(hwnd, &ps);
    }
}


fn gdi_text(hdc: HDC, x: i32, y: i32, text: &str) {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let _ = TextOutW(hdc, x, y, &utf16);
    }
}

fn begin_install() {
    let job = SETUP.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let state = borrow.as_mut()?;
        if state.busy {
            return None;
        }

        let install_dir = PathBuf::from(read_control_text(state.path_edit));
        if install_dir.as_os_str().is_empty() {
            unsafe {
                let _ = SetWindowTextW(state.status, &HSTRING::from("Укажи папку установки."));
            }
            return None;
        }

        let desktop = unsafe {
            SendMessageW(
                state.desktop_check,
                BM_GETCHECK_LOCAL,
                Some(WPARAM(0)),
                Some(LPARAM(0)),
            )
            .0 == BST_CHECKED_LOCAL
        };
        let start_menu = unsafe {
            SendMessageW(
                state.start_menu_check,
                BM_GETCHECK_LOCAL,
                Some(WPARAM(0)),
                Some(LPARAM(0)),
            )
            .0 == BST_CHECKED_LOCAL
        };

        state.busy = true;
        unsafe {
            let _ = EnableWindow(state.install_button, false);
            let _ = EnableWindow(state.close_button, false);
            let _ = SetWindowTextW(state.status, &HSTRING::from("Скачиваю браузер с GitHub и проверяю SHA-256..."));
            let _ = SendMessageW(
                state.progress,
                PBM_SETMARQUEE_LOCAL,
                Some(WPARAM(1)),
                Some(LPARAM(35)),
            );
        }

        Some((
            state.hwnd,
            install_dir,
            desktop,
            start_menu,
        ))
    });

    if let Some((hwnd, install_dir, desktop, start_menu)) = job {
        let hwnd_raw = hwnd.0 as isize;
        thread::spawn(move || {
            let outcome = install_browser(&install_dir, desktop, start_menu);
            let boxed = Box::new(outcome);
            let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
            unsafe {
                let _ = PostMessageW(
                    Some(hwnd),
                    WM_INSTALL_DONE,
                    WPARAM(0),
                    LPARAM(Box::into_raw(boxed) as isize),
                );
            }
        });
    }
}

fn finish_install(result: Result<InstallOutcome, String>) {
    SETUP.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };

        state.busy = false;
        unsafe {
            let _ = EnableWindow(state.install_button, true);
            let _ = EnableWindow(state.close_button, true);
            let _ = SendMessageW(
                state.progress,
                PBM_SETMARQUEE_LOCAL,
                Some(WPARAM(0)),
                Some(LPARAM(0)),
            );
            let _ = SendMessageW(
                state.progress,
                PBM_SETPOS_LOCAL,
                Some(WPARAM(100)),
                Some(LPARAM(0)),
            );
        }

        match result {
            Ok(outcome) => {
                let mut message = format!(
                    "RustV Browser установлен!\n\nПапка: {}\n\n",
                    outcome.browser_exe.parent().unwrap_or_else(|| Path::new(".")).display()
                );
                if outcome.warnings.is_empty() {
                    message.push_str("Ярлыки и запись удаления созданы.");
                } else {
                    message.push_str("Браузер установлен. Дополнительные замечания:\n");
                    for warning in &outcome.warnings {
                        message.push_str("• ");
                        message.push_str(warning);
                        message.push('\n');
                    }
                }

                unsafe {
                    let _ = SetWindowTextW(state.status, &HSTRING::from("Готово! Браузер установлен и проверен."));
                    let _ = MessageBoxW(
                    Some(state.hwnd),
                    &HSTRING::from(message),
                    &HSTRING::from("RustV Browser"),
                    MB_OK | MB_ICONINFORMATION,
                    );
                }
                let _ = Command::new(&outcome.browser_exe).spawn();
            }
            Err(error) => {
                unsafe {
                    let _ = SetWindowTextW(state.status, &HSTRING::from("Установка не завершена. Подробности в сообщении."));
                    let _ = MessageBoxW(
                    Some(state.hwnd),
                    &HSTRING::from(error),
                    &HSTRING::from("Не удалось установить RustV Browser"),
                    MB_OK | MB_ICONERROR,
                    );
                }
            }
        }
    });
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


fn ensure_writable_install_dir(requested: &Path) -> Result<PathBuf, String> {
    let try_directory = |directory: &Path| -> Result<(), std::io::Error> {
        fs::create_dir_all(directory)?;
        let probe = directory.join(format!(".rustv-write-test-{}.tmp", std::process::id()));
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)?;
        drop(file);
        fs::remove_file(&probe)?;
        Ok(())
    };

    match try_directory(requested) {
        Ok(()) => return Ok(requested.to_path_buf()),
        Err(error)
            if error.raw_os_error() == Some(5)
                || error.kind() == std::io::ErrorKind::PermissionDenied => {}
        Err(error) => {
            return Err(describe_io_error(
                "проверить доступ к папке установки",
                requested,
                &error,
            ));
        }
    }

    let local = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir);
    let fallback = local.join("RustV").join("Browser").join("Program");

    try_directory(&fallback).map_err(|error| {
        format!(
            "Windows запретила запись в выбранную папку и в резервную папку установки.\n\nВыбрано: {}\nРезервная папка: {}\n\nОшибка: {}",
            requested.display(),
            fallback.display(),
            error
        )
    })?;

    Ok(fallback)
}

fn install_browser(
    install_dir: &Path,
    create_desktop_shortcut: bool,
    create_start_menu_shortcut: bool,
) -> Result<InstallOutcome, String> {
    let install_dir = ensure_writable_install_dir(install_dir)?;

    let download_path = env::temp_dir().join(format!(
        "rustv-browser-{}-download.exe",
        std::process::id()
    ));
    let _ = fs::remove_file(&download_path);

    download_browser(&download_path)?;

    let browser_exe = install_dir.join("rustv-browser.exe");
    let uninstaller_exe = install_dir.join("uninstall.exe");

    if browser_exe.exists() {
        close_existing_browser();
    }
    copy_browser_executable(&download_path, &browser_exe)?;

    let current_setup = env::current_exe()
        .map_err(|error| format!("Не удалось определить путь установщика: {error}"))?;
    fs::copy(&current_setup, &uninstaller_exe)
        .map_err(|error| describe_io_error("создать деинсталлятор", &uninstaller_exe, &error))?;

    // A verified marker prevents the helper process from ever treating an
    // arbitrary command-line path as a RustV installation during uninstall.
    let marker_path = install_dir.join(INSTALL_MARKER_NAME);
    fs::write(&marker_path, INSTALL_MARKER_CONTENT)
        .map_err(|error| describe_io_error("создать маркер установки", &marker_path, &error))?;

    let _ = fs::remove_file(download_path);

    let mut warnings = Vec::new();
    let desktop_link = desktop_directory().join("RustV Browser.lnk");
    if create_desktop_shortcut {
        if let Err(error) = create_shortcut(&browser_exe, &desktop_link) {
            warnings.push(format!("ярлык рабочего стола не создан: {error}"));
        }
    }

    let start_menu_dir = start_menu_directory();
    if create_start_menu_shortcut {
        if let Err(error) = fs::create_dir_all(&start_menu_dir) {
            warnings.push(format!("папка меню «Пуск» недоступна: {error}"));
        } else {
            let start_link = start_menu_dir.join("RustV Browser.lnk");
            if let Err(error) = create_shortcut(&browser_exe, &start_link) {
                warnings.push(format!("ярлык меню «Пуск» не создан: {error}"));
            }
            let uninstall_link = start_menu_dir.join("Удалить RustV Browser.lnk");
            if let Err(error) = create_shortcut(&uninstaller_exe, &uninstall_link) {
                warnings.push(format!("ярлык удаления не создан: {error}"));
            }
        }
    }

    if let Err(error) = register_uninstall_entry(&install_dir, &browser_exe, &uninstaller_exe) {
        warnings.push(format!("Windows не добавила запись в список приложений: {error}"));
    }

    Ok(InstallOutcome {
        browser_exe,
        warnings,
    })
}

fn close_existing_browser() {
    // Без /F: taskkill сначала отправляет приложению обычный сигнал закрытия.
    // Не завершаем принудительно вкладки или другие процессы пользователя.
    let _ = Command::new("taskkill.exe")
        .args(["/IM", "rustv-browser.exe", "/T"])
        .creation_flags(CREATE_NO_WINDOW_LOCAL)
        .output();

    // Даём окну и WebView2 время завершить работу и освободить EXE.
    thread::sleep(Duration::from_millis(900));
}

fn copy_browser_executable(source: &Path, destination: &Path) -> Result<(), String> {
    let mut sharing_error = None;

    // После закрытия приложения Windows может ещё несколько мгновений держать
    // image-файл занятым. Повторяем только для sharing violation (ошибка 32).
    for _ in 0..20 {
        match fs::copy(source, destination) {
            Ok(_) => return Ok(()),
            Err(error) if error.raw_os_error() == Some(32) => {
                sharing_error = Some(error);
                thread::sleep(Duration::from_millis(350));
            }
            Err(error) => {
                return Err(describe_io_error(
                    "скопировать браузер в папку установки",
                    destination,
                    &error,
                ));
            }
        }
    }

    let error = sharing_error
        .map(|error| error.to_string())
        .unwrap_or_else(|| "Файл остаётся занятым другим процессом.".to_string());

    Err(format!(
        "Не удалось обновить файл браузера:\n{}\n\nRustV Browser всё ещё запущен или файл используется другим процессом. Закрой все окна RustV Browser, проверь Диспетчер задач и повтори установку.\n\nСистемная ошибка: {}",
        destination.display(),
        error
    ))
}

fn download_browser(target: &Path) -> Result<(), String> {
    let browser_url = format!(
        "https://raw.githubusercontent.com/0ibro/RustV-Browser/main/downloads/rustv-browser-{}.exe",
        EXPECTED_BROWSER_SHA256
    );
    let output = Command::new("curl.exe")
        .args([
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--retry",
            "3",
            "--retry-delay",
            "1",
            "--connect-timeout",
            "25",
            "--max-time",
            "180",
            "--output",
        ])
        .arg(target)
        .arg(&browser_url)
        .creation_flags(CREATE_NO_WINDOW_LOCAL)
        .output()
        .map_err(|error| {
            format!(
                "Не удалось запустить системную загрузку Windows (curl.exe): {error}\n\nУстановщик ничего не менял в системе. Проверь, что Windows 10/11 обновлена."
            )
        })?;

    if !output.status.success() {
        let details = String::from_utf8_lossy(&output.stderr);
        let details = details.trim();
        return Err(format!(
            "Не удалось скачать браузер с GitHub.\n\nКод загрузчика: {:?}\n{}\n\nПроверь интернет-соединение и повтори установку.",
            output.status.code(),
            if details.is_empty() { "Сервер не ответил или загрузка была заблокирована." } else { details }
        ));
    }

    let mut file = fs::File::open(target)
        .map_err(|error| describe_io_error("открыть скачанный файл", target, &error))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| describe_io_error("прочитать скачанный файл", target, &error))?;

    if bytes.len() < 50_000 || bytes.len() > 100 * 1024 * 1024 {
        let _ = fs::remove_file(target);
        return Err(format!(
            "Скачанный файл имеет неожиданный размер: {} байт.\nУстановка отменена; файл не будет запущен.",
            bytes.len()
        ));
    }

    if bytes.get(0..2) != Some(b"MZ") {
        let _ = fs::remove_file(target);
        return Err("Скачанный файл не похож на Windows-программу (нет сигнатуры MZ). Установка отменена.".to_string());
    }

    let hash = format!("{:x}", Sha256::digest(&bytes));
    if !hash.eq_ignore_ascii_case(EXPECTED_BROWSER_SHA256) {
        let _ = fs::remove_file(target);
        return Err(format!(
            "Проверка безопасности не пройдена.\n\nОжидаемый SHA-256:\n{}\n\nПолученный SHA-256:\n{}\n\nФайл удалён, установка отменена.",
            EXPECTED_BROWSER_SHA256, hash
        ));
    }

    Ok(())
}

fn describe_io_error(action: &str, path: &Path, error: &std::io::Error) -> String {
    if error.raw_os_error() == Some(5) || error.kind() == std::io::ErrorKind::PermissionDenied {
        format!(
            "Windows отказала в доступе при попытке {action}:\n{}\n\nКод ошибки: 5 (Access denied).\n\nУстановщик не требует прав администратора. Выбери папку внутри своего профиля Windows, например:\n%LOCALAPPDATA%\\Programs\\RustV Browser",
            path.display()
        )
    } else {
        format!(
            "Не удалось {action}:\n{}\n\nСистемная ошибка: {}",
            path.display(),
            error
        )
    }
}

fn create_shortcut(target: &Path, shortcut: &Path) -> Result<(), String> {
    if let Some(parent) = shortcut.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| describe_io_error("создать папку для ярлыка", parent, &error))?;
    }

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
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|error| format!("ShellLink: {error}"))?;
        link.SetPath(PCWSTR::from_raw(target_wide.as_ptr()))
            .map_err(|error| format!("SetPath: {error}"))?;
        link.SetWorkingDirectory(PCWSTR::from_raw(working_wide.as_ptr()))
            .map_err(|error| format!("SetWorkingDirectory: {error}"))?;
        link.SetDescription(PCWSTR::from_raw(description.as_ptr()))
            .map_err(|error| format!("SetDescription: {error}"))?;

        let persist: IPersistFile = link
            .cast()
            .map_err(|error| format!("IPersistFile: {error}"))?;
        persist
            .Save(PCWSTR::from_raw(shortcut_wide.as_ptr()), true)
            .map_err(|error| format!("Save: {error}"))?;
        CoUninitialize();
    }
    if !shortcut.is_file() {
        return Err(format!("Windows не создала файл ярлыка: {}", shortcut.display()));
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
        .map_err(|error| format!("HKCU uninstall key: {error}"))?;

    let uninstall_string = format!("\"{}\" --uninstall", uninstaller_exe.display());
    let install_location = install_dir.to_string_lossy().to_string();
    let display_icon = browser_exe.to_string_lossy().to_string();
    let size_kb = fs::metadata(browser_exe)
        .map(|metadata| (metadata.len() / 1024).min(u32::MAX as u64) as u32)
        .unwrap_or(0);

    key.set_value("DisplayName", &"RustV Browser")
        .map_err(|error| error.to_string())?;
    key.set_value("DisplayVersion", &APP_VERSION)
        .map_err(|error| error.to_string())?;
    key.set_value("Publisher", &"RustV")
        .map_err(|error| error.to_string())?;
    key.set_value("InstallLocation", &install_location)
        .map_err(|error| error.to_string())?;
    key.set_value("UninstallString", &uninstall_string)
        .map_err(|error| error.to_string())?;
    key.set_value("DisplayIcon", &display_icon)
        .map_err(|error| error.to_string())?;
    key.set_value("EstimatedSize", &size_kb)
        .map_err(|error| error.to_string())?;
    key.set_value("NoModify", &1u32)
        .map_err(|error| error.to_string())?;
    key.set_value("NoRepair", &1u32)
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn uninstall() {
    let Some(requested_install_dir) = registered_install_path().or_else(|| {
        env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf))
    }) else {
        show_message(
            None,
            "Не удалось определить папку RustV Browser.",
            "Удаление",
            MB_OK | MB_ICONERROR,
        );
        return;
    };
    let install_dir = match validate_install_directory(&requested_install_dir) {
        Ok(path) => path,
        Err(error) => {
            show_message(None, &error, "Удаление отменено", MB_OK | MB_ICONERROR);
            return;
        }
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
    let current = match env::current_exe() {
        Ok(path) => path,
        Err(error) => {
            show_message(
                None,
                &format!("Не удалось определить деинсталлятор: {error}"),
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
            &format!("Не удалось подготовить помощник удаления:\n{}\n\n{error}", helper.display()),
            "Ошибка удаления",
            MB_OK | MB_ICONERROR,
        );
        return;
    }

    let mut command = Command::new(&helper);
    command.arg("--remove-folder").arg(&install_dir);
    if data_answer == IDYES {
        command.arg("--remove-data");
    }

    match command.creation_flags(CREATE_NO_WINDOW_LOCAL).spawn() {
        Ok(_) => {
            // Remove shell integration only after the self-delete helper has
            // been created and started successfully.
            remove_shortcuts();
            remove_uninstall_entry();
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
    let Some(requested_install_dir) = install_dir else {
        return;
    };
    let install_dir = match validate_install_directory(&requested_install_dir) {
        Ok(path) => path,
        Err(error) => {
            show_message(None, &error, "Удаление отменено", MB_OK | MB_ICONERROR);
            return;
        }
    };

    thread::sleep(Duration::from_millis(900));
    let mut removed = false;
    let mut last_error = None;
    for _ in 0..30 {
        match fs::remove_dir_all(&install_dir) {
            Ok(()) => {
                removed = true;
                break;
            }
            Err(error) => {
                last_error = Some(error);
                thread::sleep(Duration::from_millis(500));
            }
        }
    }

    if !removed {
        show_message(
            None,
            &format!(
                "Не удалось удалить папку приложения:\n{}\n\n{}",
                install_dir.display(),
                last_error.map(|error| error.to_string()).unwrap_or_else(|| "Неизвестная ошибка".to_string())
            ),
            "Удаление не завершено",
            MB_OK | MB_ICONERROR,
        );
        return;
    }

    if remove_profile {
        let local = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(env::temp_dir);
        let profile = local.join("RustV").join("Browser");
        if let Err(error) = fs::remove_dir_all(&profile) {
            show_message(
                None,
                &format!("Приложение удалено, но профиль не удалось очистить:\n{}\n\n{error}", profile.display()),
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
        let _ = Command::new("cmd.exe")
            .args(["/C", &command])
            .creation_flags(CREATE_NO_WINDOW_LOCAL)
            .spawn();
    }
}

fn validate_install_directory(requested: &Path) -> Result<PathBuf, String> {
    if !requested.is_absolute() {
        return Err("Удаление отменено: путь установки не является абсолютным.".to_string());
    }
    let install_dir = fs::canonicalize(requested).map_err(|error| {
        format!("Не удалось проверить папку установки:\n{}\n\n{error}", requested.display())
    })?;
    let metadata = fs::metadata(&install_dir).map_err(|error| {
        format!("Не удалось проверить папку установки:\n{}\n\n{error}", install_dir.display())
    })?;
    if !metadata.is_dir() || install_dir.components().count() < 3 {
        return Err("Удаление отменено: выбранный путь не похож на папку установленного приложения.".to_string());
    }

    let marker = install_dir.join(INSTALL_MARKER_NAME);
    let marker_value = fs::read_to_string(&marker).map_err(|_| {
        format!(
            "Удаление отменено: в папке нет проверочного маркера RustV Browser.\n\n{}",
            install_dir.display()
        )
    })?;
    if marker_value.trim() != INSTALL_MARKER_CONTENT {
        return Err("Удаление отменено: маркер папки не совпадает с RustV Browser.".to_string());
    }

    let browser = install_dir.join("rustv-browser.exe");
    let uninstaller = install_dir.join("uninstall.exe");
    if !browser.is_file() || !uninstaller.is_file() {
        return Err("Удаление отменено: в папке отсутствуют исполняемые файлы RustV Browser.".to_string());
    }

    Ok(install_dir)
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
    let _ = fs::remove_file(start_menu_dir.join("Удалить RustV Browser.lnk"));
    let _ = fs::remove_dir(start_menu_dir);
}

fn desktop_directory() -> PathBuf {
    // Desktop may be redirected to OneDrive or another folder. Resolve the
    // actual Windows Known Folder location from Explorer's per-user shell
    // folder registry, rather than assuming %USERPROFILE%\\Desktop.
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    for key_path in [
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders",
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders",
    ] {
        if let Ok(key) = hkcu.open_subkey(key_path) {
            if let Ok(value) = key.get_value::<String, _>("Desktop") {
                let expanded = expand_windows_environment_variables(&value);
                let path = PathBuf::from(expanded);
                if path.is_absolute() {
                    return path;
                }
            }
        }
    }
    env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join("Desktop")
}

fn expand_windows_environment_variables(value: &str) -> String {
    expand_windows_environment_variables_with(value, |name| {
        env::var_os(name).map(|expanded| expanded.to_string_lossy().into_owned())
    })
}

fn expand_windows_environment_variables_with(
    value: &str,
    mut lookup: impl FnMut(&str) -> Option<String>,
) -> String {
    let mut result = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find('%') {
        result.push_str(&rest[..start]);
        let after_start = &rest[start + 1..];
        let Some(end) = after_start.find('%') else {
            result.push_str(&rest[start..]);
            return result;
        };
        let name = &after_start[..end];
        if name.is_empty() {
            result.push('%');
            rest = &after_start[1..];
            continue;
        }
        if let Some(expanded) = lookup(name) {
            result.push_str(&expanded);
        } else {
            result.push('%');
            result.push_str(name);
            result.push('%');
        }
        rest = &after_start[end + 1..];
    }
    result.push_str(rest);
    result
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

#[cfg(test)]
mod uninstall_path_tests {
    use super::*;

    fn make_test_install() -> PathBuf {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = env::temp_dir().join(format!(
            "RustV-Browser-uninstall-test-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("create test install directory");
        fs::write(path.join("rustv-browser.exe"), b"MZtest").expect("write browser marker");
        fs::write(path.join("uninstall.exe"), b"MZtest").expect("write uninstaller marker");
        path
    }

    #[test]
    fn accepts_only_a_marked_rustv_install_directory() {
        let path = make_test_install();
        fs::write(path.join(INSTALL_MARKER_NAME), INSTALL_MARKER_CONTENT)
            .expect("write install marker");
        let checked = validate_install_directory(&path);
        assert!(checked.is_ok());
        let _ = fs::remove_dir_all(path);
    }

    #[test]
    fn refuses_to_remove_a_directory_without_the_install_marker() {
        let path = make_test_install();
        assert!(validate_install_directory(&path).is_err());
        let _ = fs::remove_dir_all(path);
    }

    #[test]
    fn expands_redirected_desktop_environment_variables() {
        let expanded = expand_windows_environment_variables_with(
            r"%USERPROFILE%\OneDrive\Desktop",
            |name| (name == "USERPROFILE").then(|| r"C:\Users\Tester".to_string()),
        );
        assert_eq!(expanded, r"C:\Users\Tester\OneDrive\Desktop");
    }

    #[test]
    fn leaves_unknown_environment_variables_unchanged() {
        let expanded = expand_windows_environment_variables_with(
            r"%RUSTV_MISSING%\Desktop",
            |_| None,
        );
        assert_eq!(expanded, r"%RUSTV_MISSING%\\Desktop");
    }

    #[test]
    fn refuses_a_directory_with_a_wrong_marker() {
        let path = make_test_install();
        fs::write(path.join(INSTALL_MARKER_NAME), "not RustV")
            .expect("write wrong marker");
        assert!(validate_install_directory(&path).is_err());
        let _ = fs::remove_dir_all(path);
    }
}
