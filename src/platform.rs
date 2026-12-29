use std::path::PathBuf;
use std::sync::mpsc;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CoreWebView2EnvironmentOptions, CreateCoreWebView2EnvironmentCompletedHandler,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::System::Com::{CoTaskMemFree};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;

pub fn module_instance() -> Result<HINSTANCE, String> {
    unsafe {
        GetModuleHandleW(None)
            .map(|module| HINSTANCE(module.0))
            .map_err(|error| format!("GetModuleHandleW failed: {error}"))
    }
}

pub fn webview2_version() -> Option<String> {
    unsafe {
        let mut version = PWSTR::null();
        GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version).ok()?;
        if version.is_null() {
            return None;
        }
        let value = take_wide_string(version);
        (!value.is_empty()).then_some(value)
    }
}

fn user_data_directory() -> PathBuf {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let path = root.join("RustV").join("Browser").join("UserData");
    let _ = std::fs::create_dir_all(&path);
    path
}

pub fn create_environment() -> Result<ICoreWebView2Environment, String> {
    unsafe {
        let folder = HSTRING::from(user_data_directory().to_string_lossy().to_string());
        let options = CoreWebView2EnvironmentOptions::default();
        let options_interface: ICoreWebView2EnvironmentOptions = options.into();

        let (sender, receiver) = mpsc::channel();
        let handler =
            CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |status, env| {
                let result = match (status, env) {
                    (Ok(()), Some(environment)) => Ok(environment),
                    (Err(error), _) => Err(format!("WebView2 environment creation failed: {error}")),
                    _ => Err("WebView2 did not return an environment.".to_string()),
                };
                let _ = sender.send(result);
                Ok(())
            }));

        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &folder,
            &options_interface,
            &handler,
        )
        .map_err(|error| format!("Could not start WebView2: {error}"))?;

        match webview2_com::wait_with_pump(receiver) {
            Ok(result) => result,
            Err(error) => Err(format!("Waiting for WebView2 failed: {error}")),
        }
    }
}

unsafe fn take_wide_string(value: PWSTR) -> String {
    if value.is_null() {
        return String::new();
    }
    let text = value.to_string().unwrap_or_default();
    CoTaskMemFree(Some(value.0 as *const core::ffi::c_void));
    text
}
