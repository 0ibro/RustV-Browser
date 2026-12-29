use std::cell::RefCell;
use std::rc::Rc;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, DocumentTitleChangedEventHandler,
    NewWindowRequestedEventHandler, SourceChangedEventHandler,
};
use windows::core::{w, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HINSTANCE, HMENU, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{HBRUSH, COLOR_WINDOW};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Controls::ES_AUTOHSCROLL;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS_NAME: PCWSTR = w!("RustVBrowserWindow");

const ID_BACK: i32 = 101;
const ID_FORWARD: i32 = 102;
const ID_RELOAD: i32 = 103;
const ID_GO: i32 = 104;
const ID_NEW_TAB: i32 = 105;
const ID_ADDRESS: i32 = 106;
const ID_TAB_BASE: i32 = 2000;

thread_local! {
    static APP: RefCell<Option<Browser>> = const { RefCell::new(None) };
}

struct Tab {
    title: String,
    url: String,
    button: HWND,
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
}

pub struct Browser {
    hwnd: HWND,
    instance: HINSTANCE,
    environment: ICoreWebView2Environment,
    back: HWND,
    forward: HWND,
    reload: HWND,
    go: HWND,
    new_tab: HWND,
    address: HWND,
    tabs: Vec<Tab>,
    active: usize,
}

pub fn install(app: Browser) {
    APP.with(|slot| *slot.borrow_mut() = Some(app));
}

fn with_app(action: impl FnOnce(&mut Browser)) {
    APP.with(|slot| {
        if let Ok(mut value) = slot.try_borrow_mut() {
            if let Some(app) = value.as_mut() {
                action(app);
            }
        }
    });
}

pub fn start() {
    with_app(|app| app.add_tab(None));
}

pub fn register_window_class(instance: HINSTANCE) -> Result<(), String> {
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        hbrBackground: HBRUSH((COLOR_WINDOW.0 as isize + 1) as *mut _),
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };

    let atom = unsafe { RegisterClassW(&class) };
    if atom == 0 {
        return Err("Could not register the RustV Browser window class.".to_string());
    }
    Ok(())
}

pub fn create_main_window(instance: HINSTANCE) -> Result<HWND, String> {
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
            &HSTRING::from("RustV Browser"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1280,
            820,
            None,
            None,
            Some(instance),
            None,
        )
        .map_err(|error| format!("Could not create the browser window: {error}"))
    }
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
    .expect("Creating a RustV Browser control failed")
}

impl Browser {
    pub fn new(
        hwnd: HWND,
        instance: HINSTANCE,
        environment: ICoreWebView2Environment,
    ) -> Self {
        let back;
        let forward;
        let reload;
        let go;
        let new_tab;
        let address;

        unsafe {
            back = create_control(
                instance, hwnd, w!("BUTTON"), "←", 10, 44, 36, 30, ID_BACK,
                WINDOW_EX_STYLE(0), WINDOW_STYLE(0),
            );
            forward = create_control(
                instance, hwnd, w!("BUTTON"), "→", 50, 44, 36, 30, ID_FORWARD,
                WINDOW_EX_STYLE(0), WINDOW_STYLE(0),
            );
            reload = create_control(
                instance, hwnd, w!("BUTTON"), "↻", 90, 44, 36, 30, ID_RELOAD,
                WINDOW_EX_STYLE(0), WINDOW_STYLE(0),
            );
            address = create_control(
                instance, hwnd, w!("EDIT"), "", 136, 44, 980, 30, ID_ADDRESS,
                WS_EX_CLIENTEDGE, ES_AUTOHSCROLL,
            );
            go = create_control(
                instance, hwnd, w!("BUTTON"), "Open", 1124, 44, 72, 30, ID_GO,
                WINDOW_EX_STYLE(0), WINDOW_STYLE(0),
            );
            new_tab = create_control(
                instance, hwnd, w!("BUTTON"), "+", 10, 8, 34, 28, ID_NEW_TAB,
                WINDOW_EX_STYLE(0), WINDOW_STYLE(0),
            );
        }

        Self {
            hwnd,
            instance,
            environment,
            back,
            forward,
            reload,
            go,
            new_tab,
            address,
            tabs: Vec::new(),
            active: 0,
        }
    }

    fn add_tab(&mut self, initial_url: Option<String>) {
        let index = self.tabs.len();
        let button_id = ID_TAB_BASE + index as i32;
        let tab_button = unsafe {
            create_control(
                self.instance,
                self.hwnd,
                w!("BUTTON"),
                "New tab",
                50 + (index as i32 * 142),
                8,
                136,
                28,
                button_id,
                WINDOW_EX_STYLE(0),
                WINDOW_STYLE(0),
            )
        };

        let start_url = initial_url.unwrap_or_else(|| "https://duckduckgo.com/".to_string());
        self.tabs.push(Tab {
            title: "New tab".to_string(),
            url: start_url,
            button: tab_button,
            controller: None,
            webview: None,
        });
        self.active = index;
        self.layout();
        self.refresh_address();

        let environment = self.environment.clone();
        let hwnd = self.hwnd;
        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |status, controller| {
                let result = match (status, controller) {
                    (Ok(()), Some(controller)) => match controller.CoreWebView2() {
                        Ok(webview) => Ok((controller, webview)),
                        Err(error) => Err(format!("Could not obtain the WebView2 view: {error}")),
                    },
                    (Err(error), _) => Err(format!("Could not create a browser tab: {error}")),
                    _ => Err("WebView2 returned an empty controller.".to_string()),
                };
                with_app(|app| app.on_controller_ready(index, result));
                Ok(())
            },
        ));

        if let Err(error) = unsafe { environment.CreateCoreWebView2Controller(hwnd, &handler) } {
            self.show_error(&format!("Could not start a browser tab: {error}"));
        }
    }

    fn on_controller_ready(
        &mut self,
        index: usize,
        result: Result<(ICoreWebView2Controller, ICoreWebView2), String>,
    ) {
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };

        let (controller, webview) = match result {
            Ok(created) => created,
            Err(error) => {
                self.show_error(&error);
                return;
            }
        };

        tab.controller = Some(controller);
        tab.webview = Some(webview.clone());
        self.install_events(index, &webview);

        let url = self.tabs[index].url.clone();
        unsafe {
            let _ = webview.Navigate(&HSTRING::from(url));
        }
        self.layout();
    }

    fn install_events(&self, index: usize, webview: &ICoreWebView2) {
        unsafe {
            let title_handler = DocumentTitleChangedEventHandler::create(Box::new(
                move |sender, _args| {
                    if let Some(sender) = sender {
                        let mut title = PWSTR::null();
                        if unsafe { sender.DocumentTitle(&mut title) }.is_ok() {
                            let title = unsafe { take_wide_string(title) };
                            with_app(|app| app.update_title(index, title));
                        }
                    }
                    Ok(())
                },
            ));
            let mut token = 0i64;
            let _ = webview.add_DocumentTitleChanged(&title_handler, &mut token);

            let source_handler = SourceChangedEventHandler::create(Box::new(
                move |sender, _args| {
                    if let Some(sender) = sender {
                        let mut source = PWSTR::null();
                        if unsafe { sender.Source(&mut source) }.is_ok() {
                            let source = unsafe { take_wide_string(source) };
                            with_app(|app| app.update_source(index, source));
                        }
                    }
                    Ok(())
                },
            ));
            let mut token = 0i64;
            let _ = webview.add_SourceChanged(&source_handler, &mut token);

            let new_window_handler = NewWindowRequestedEventHandler::create(Box::new(
                move |_sender, args| {
                    if let Some(args) = args {
                        let mut target = PWSTR::null();
                        let uri = if unsafe { args.Uri(&mut target) }.is_ok() {
                            unsafe { take_wide_string(target) }
                        } else {
                            String::new()
                        };
                        let _ = args.SetHandled(true);
                        if !uri.is_empty() {
                            with_app(|app| app.add_tab(Some(uri)));
                        }
                    }
                    Ok(())
                },
            ));
            let mut token = 0i64;
            let _ = webview.add_NewWindowRequested(&new_window_handler, &mut token);
        }
    }

    fn update_title(&mut self, index: usize, title: String) {
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.title = if title.trim().is_empty() {
                "New tab".to_string()
            } else {
                title
            };
            unsafe {
                let _ = SetWindowTextW(tab.button, &HSTRING::from(tab.title.as_str()));
            }
            if index == self.active {
                let caption = format!("{} — RustV Browser", tab.title);
                unsafe {
                    let _ = SetWindowTextW(self.hwnd, &HSTRING::from(caption));
                }
            }
        }
    }

    fn update_source(&mut self, index: usize, source: String) {
        if let Some(tab) = self.tabs.get_mut(index) {
            if !source.is_empty() {
                tab.url = source.clone();
            }
        }
        if index == self.active {
            unsafe {
                let _ = SetWindowTextW(self.address, &HSTRING::from(source));
            }
        }
    }

    fn refresh_address(&self) {
        if let Some(tab) = self.tabs.get(self.active) {
            unsafe {
                let _ = SetWindowTextW(self.address, &HSTRING::from(tab.url.as_str()));
            }
        }
    }

    fn activate_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.active = index;
        self.refresh_address();
        self.layout();
        if let Some(tab) = self.tabs.get(index) {
            let caption = format!("{} — RustV Browser", tab.title);
            unsafe {
                let _ = SetWindowTextW(self.hwnd, &HSTRING::from(caption));
            }
        }
    }

    fn navigate_from_address(&mut self) {
        let text = read_control_text(self.address);
        let url = normalize_address(&text);
        if url.is_empty() {
            return;
        }
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.url = url.clone();
        }
        if let Some(webview) = self.tabs.get(self.active).and_then(|tab| tab.webview.clone()) {
            unsafe {
                let _ = webview.Navigate(&HSTRING::from(url));
            }
        }
    }

    fn navigate_back(&self) {
        if let Some(webview) = self.tabs.get(self.active).and_then(|tab| tab.webview.as_ref()) {
            unsafe {
                let _ = webview.GoBack();
            }
        }
    }

    fn navigate_forward(&self) {
        if let Some(webview) = self.tabs.get(self.active).and_then(|tab| tab.webview.as_ref()) {
            unsafe {
                let _ = webview.GoForward();
            }
        }
    }

    fn reload(&self) {
        if let Some(webview) = self.tabs.get(self.active).and_then(|tab| tab.webview.as_ref()) {
            unsafe {
                let _ = webview.Reload();
            }
        }
    }

    fn on_command(&mut self, command_id: i32) {
        match command_id {
            ID_BACK => self.navigate_back(),
            ID_FORWARD => self.navigate_forward(),
            ID_RELOAD => self.reload(),
            ID_GO => self.navigate_from_address(),
            ID_NEW_TAB => self.add_tab(None),
            _ if command_id >= ID_TAB_BASE => {
                self.activate_tab((command_id - ID_TAB_BASE) as usize);
            }
            _ => {}
        }
    }

    fn layout(&self) {
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut client);
        }
        let width = (client.right - client.left).max(0);
        let height = (client.bottom - client.top).max(0);

        let tab_count = self.tabs.len().max(1) as i32;
        let tab_width = ((width - 76).max(90) / tab_count).clamp(90, 142);
        for (index, tab) in self.tabs.iter().enumerate() {
            let x = 10 + index as i32 * (tab_width + 6);
            unsafe {
                let _ = MoveWindow(tab.button, x, 8, tab_width, 28, BOOL(1));
            }
        }
        unsafe {
            let plus_x = 16 + self.tabs.len() as i32 * (tab_width + 6);
            let _ = MoveWindow(self.new_tab, plus_x, 8, 30, 28, BOOL(1));

            let _ = MoveWindow(self.back, 10, 44, 36, 30, BOOL(1));
            let _ = MoveWindow(self.forward, 50, 44, 36, 30, BOOL(1));
            let _ = MoveWindow(self.reload, 90, 44, 36, 30, BOOL(1));

            let go_width = 72;
            let address_x = 136;
            let address_width = (width - address_x - go_width - 24).max(120);
            let _ = MoveWindow(self.address, address_x, 44, address_width, 30, BOOL(1));
            let _ = MoveWindow(
                self.go,
                address_x + address_width + 8,
                44,
                go_width,
                30,
                BOOL(1),
            );
        }

        let bounds = RECT {
            left: 0,
            top: 84,
            right: width,
            bottom: height.max(84),
        };
        for (index, tab) in self.tabs.iter().enumerate() {
            if let Some(controller) = &tab.controller {
                unsafe {
                    let _ = controller.SetBounds(bounds);
                    let _ = controller.SetIsVisible(BOOL((index == self.active) as i32));
                }
            }
        }
    }

    fn show_error(&self, message: &str) {
        unsafe {
            let _ = MessageBoxW(
                Some(self.hwnd),
                &HSTRING::from(message),
                &HSTRING::from("RustV Browser"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

fn normalize_address(input: &str) -> String {
    let value = input.trim();
    if value.is_empty() {
        return String::new();
    }

    if value.starts_with("https://") || value.starts_with("http://") {
        return value.to_string();
    }

    if value.contains(char::is_whitespace) || !value.contains('.') {
        return format!(
            "https://duckduckgo.com/?q={}",
            urlencoding::encode(value)
        );
    }

    format!("https://{value}")
}

fn read_control_text(hwnd: HWND) -> String {
    unsafe {
        let length = GetWindowTextLengthW(hwnd).max(0) as usize;
        let mut buffer = vec![0u16; length + 1];
        let copied = GetWindowTextW(hwnd, &mut buffer).max(0) as usize;
        String::from_utf16_lossy(&buffer[..copied.min(buffer.len())])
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

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_SIZE => {
            with_app(|app| app.layout());
            LRESULT(0)
        }
        WM_COMMAND => {
            let command_id = (wparam.0 & 0xFFFF) as i32;
            with_app(|app| app.on_command(command_id));
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
