#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browser;
mod platform;

use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{GetLastError, HWND, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::Graphics::Gdi::UpdateWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MessageBoxW, TranslateMessage, DispatchMessageW, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, SW_SHOWNORMAL,
    ShowWindow,
};

fn main() {
    // Older releases did not use a mutex, so check for their window first.
    // This prevents a fresh update from being layered over an older process.
    if browser::activate_existing_instance() {
        return;
    }

    // Keep a process-wide mutex open for the lifetime of this process. It
    // closes the race where two copies start before either window is created.
    let instance_mutex = unsafe {
        CreateMutexW(None, false, w!("Local\\RustVBrowserSingleton"))
    };
    let already_running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let _keep_instance_mutex_alive = instance_mutex;
    if already_running {
        if !browser::activate_existing_instance() {
            unsafe {
                let _ = MessageBoxW(
                    None,
                    &HSTRING::from("RustV Browser уже запускается. Повторный экземпляр не был открыт."),
                    &HSTRING::from("RustV Browser"),
                    MB_OK | MB_ICONINFORMATION,
                );
            }
        }
        return;
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    if let Err(error) = run() {
        show_error(&error);
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let runtime = platform::webview2_version().ok_or_else(|| {
        "Microsoft Edge WebView2 Runtime was not found.\n\nRustV Browser uses the shared WebView2 Runtime to display websites. Install the Evergreen Runtime from:\nhttps://developer.microsoft.com/microsoft-edge/webview2/".to_string()
    })?;

    let environment = platform::create_environment()?;
    let instance = platform::module_instance()?;
    browser::register_window_class(instance)?;
    let hwnd = browser::create_main_window(instance)?;

    let app = browser::Browser::new(hwnd, instance, environment);
    browser::install(app);
    browser::start();

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = UpdateWindow(hwnd);
    }

    let mut message = windows::Win32::UI::WindowsAndMessaging::MSG::default();
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    let _ = runtime;
    Ok(())
}

fn show_error(message: &str) {
    unsafe {
        let _ = MessageBoxW(
            Some(HWND::default()),
            &HSTRING::from(message),
            &HSTRING::from("RustV Browser"),
            MB_OK | MB_ICONERROR,
        );
    }
}
