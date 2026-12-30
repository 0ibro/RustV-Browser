#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browser;
mod platform;

use windows::core::HSTRING;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::Graphics::Gdi::UpdateWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MessageBoxW, TranslateMessage, DispatchMessageW, MB_ICONERROR, MB_OK, SW_SHOWNORMAL,
    ShowWindow,
};

fn main() {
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
