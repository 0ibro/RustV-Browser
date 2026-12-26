#![cfg_attr(windows, windows_subsystem = "windows")]

mod firefox;
mod profile;

#[cfg(windows)]
fn main() {
    let _instance = match single_instance() {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            show_message(
                "RustV Browser is already running.",
                "RustV Browser",
                0x40,
            );
            return;
        }
        Err(error) => {
            show_message(&error, "RustV Browser", 0x10);
            return;
        }
    };

    if let Err(error) = firefox::launch() {
        show_message(&error, "RustV Browser — startup error", 0x10);
    }
}

#[cfg(not(windows))]
fn main() {
    if let Err(error) = firefox::launch() {
        eprintln!("RustV Browser: {error}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
struct InstanceGuard(*mut std::ffi::c_void);

#[cfg(windows)]
impl Drop for InstanceGuard {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn single_instance() -> Result<Option<InstanceGuard>, String> {
    use std::ptr::null_mut;

    const ERROR_ALREADY_EXISTS: u32 = 183;
    let name: Vec<u16> = "Local\\RustVBrowser.Desktop.Instance"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let handle = unsafe { CreateMutexW(null_mut(), 1, name.as_ptr()) };
    if handle.is_null() {
        return Err("Windows could not create the RustV Browser instance lock.".to_string());
    }

    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            CloseHandle(handle);
        }
        return Ok(None);
    }

    Ok(Some(InstanceGuard(handle)))
}

#[cfg(windows)]
fn show_message(message: &str, title: &str, flags: u32) {
    use std::ptr::null_mut;

    let message: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
    let title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        MessageBoxW(null_mut(), message.as_ptr(), title.as_ptr(), flags);
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        mutex_attributes: *mut std::ffi::c_void,
        initial_owner: i32,
        name: *const u16,
    ) -> *mut std::ffi::c_void;
    fn GetLastError() -> u32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(
        window: *mut std::ffi::c_void,
        text: *const u16,
        caption: *const u16,
        kind: u32,
    ) -> i32;
}
