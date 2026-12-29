use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, DocumentTitleChangedEventHandler,
    NewWindowRequestedEventHandler, SourceChangedEventHandler,
};
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, DrawTextW, FillRect, SetBkColor, SetBkMode,
    SetTextColor, COLORREF, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE,
    DT_VCENTER, HBRUSH, HDC, HGDIOBJ, TRANSPARENT,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Controls::{SetWindowTheme, DRAWITEMSTRUCT};
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS_NAME: PCWSTR = w!("RustVBrowserWindow");

const ID_BACK: i32 = 101;
const ID_FORWARD: i32 = 102;
const ID_RELOAD: i32 = 103;
const ID_GO: i32 = 104;
const ID_NEW_TAB: i32 = 105;
const ID_ADDRESS: i32 = 106;
const ID_SEARCH_ENGINE: i32 = 107;
const ID_TAB_BASE: i32 = 2000;

const CB_ADDSTRING: u32 = 0x0143;
const CB_SETCURSEL: u32 = 0x014E;
const CB_GETCURSEL: u32 = 0x0147;
const CBN_SELCHANGE: u16 = 1;
const BS_OWNERDRAW: u32 = 0x000B;
const EM_SETMARGINS: u32 = 0x00D3;

thread_local! {
    static APP: RefCell<Option<Browser>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy)]
enum SearchProvider {
    Google,
    DuckDuckGo,
    DuckCom,
    YouTube,
    Wikipedia,
}

impl SearchProvider {
    fn from_saved(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "duckduckgo" => Self::DuckDuckGo,
            "duck" | "duck.com" => Self::DuckCom,
            "youtube" => Self::YouTube,
            "wikipedia" => Self::Wikipedia,
            _ => Self::Google,
        }
    }

    fn from_index(index: usize) -> Self {
        match index {
            1 => Self::DuckDuckGo,
            2 => Self::DuckCom,
            3 => Self::YouTube,
            4 => Self::Wikipedia,
            _ => Self::Google,
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Google => 0,
            Self::DuckDuckGo => 1,
            Self::DuckCom => 2,
            Self::YouTube => 3,
            Self::Wikipedia => 4,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::DuckDuckGo => "duckduckgo",
            Self::DuckCom => "duck",
            Self::YouTube => "youtube",
            Self::Wikipedia => "wikipedia",
        }
    }

    fn home(self) -> &'static str {
        match self {
            Self::Google => "https://www.google.com/",
            Self::DuckDuckGo => "https://duckduckgo.com/",
            Self::DuckCom => "https://duck.com/",
            Self::YouTube => "https://www.youtube.com/",
            Self::Wikipedia => "https://www.wikipedia.org/",
        }
    }

    fn search_url(self, query: &str) -> String {
        let encoded = urlencoding::encode(query);
        match self {
            Self::Google => format!("https://www.google.com/search?q={encoded}"),
            Self::DuckDuckGo => format!("https://duckduckgo.com/?q={encoded}"),
            Self::DuckCom => format!("https://duck.com/?q={encoded}"),
            Self::YouTube => format!("https://www.youtube.com/results?search_query={encoded}"),
            Self::Wikipedia => format!("https://www.wikipedia.org/w/index.php?search={encoded}"),
        }
    }
}

thread_local! {
    static CURRENT_PROVIDER: RefCell<SearchProvider> = const { RefCell::new(SearchProvider::Google) };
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
        hbrBackground: unsafe { CreateSolidBrush(rgb(22, 25, 33)) },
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
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
            &HSTRING::from("RustV Browser"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1320,
            860,
            None,
            None,
            Some(instance),
            None,
        )
        .map_err(|error| format!("Could not create the browser window: {error}"))?;

        // Use the Windows dark title bar where the OS supports it.
        let enabled = windows::Win32::Foundation::BOOL(1);
        let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(20),
            &enabled as *const _ as *const core::ffi::c_void,
            std::mem::size_of_val(&enabled) as u32,
        );
        let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(19),
            &enabled as *const _ as *const core::ffi::c_void,
            std::mem::size_of_val(&enabled) as u32,
        );

        Ok(hwnd)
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
        let search_combo;
        let provider = load_search_provider();

        unsafe {
            back = create_control(
                instance, hwnd, w!("BUTTON"), "←", 10, 44, 36, 30, ID_BACK,
                WINDOW_EX_STYLE(0), WINDOW_STYLE(BS_OWNERDRAW),
            );
            forward = create_control(
                instance, hwnd, w!("BUTTON"), "→", 50, 44, 36, 30, ID_FORWARD,
                WINDOW_EX_STYLE(0), WINDOW_STYLE(BS_OWNERDRAW),
            );
            reload = create_control(
                instance, hwnd, w!("BUTTON"), "↻", 90, 44, 36, 30, ID_RELOAD,
                WINDOW_EX_STYLE(0), WINDOW_STYLE(BS_OWNERDRAW),
            );
            address = create_control(
                instance, hwnd, w!("EDIT"), "", 148, 57, 760, 34, ID_ADDRESS,
                WINDOW_EX_STYLE(0), WINDOW_STYLE(0x0080),
            );
            go = create_control(
                instance, hwnd, w!("BUTTON"), "Перейти", 0, 57, 82, 34, ID_GO,
                WINDOW_EX_STYLE(0), WINDOW_STYLE(BS_OWNERDRAW),
            );
            new_tab = create_control(
                instance, hwnd, w!("BUTTON"), "+", 0, 10, 36, 34, ID_NEW_TAB,
                WINDOW_EX_STYLE(0), WINDOW_STYLE(BS_OWNERDRAW),
            );
            search_combo = create_control(
                instance,
                hwnd,
                w!("COMBOBOX"),
                "",
                0,
                57,
                190,
                34,
                ID_SEARCH_ENGINE,
                WINDOW_EX_STYLE(0),
                // Owner-drawn entries match the browser toolbar.
                WINDOW_STYLE(0x0213),
            );

            for label in [
                "Google",
                "DuckDuckGo",
                "Duck.com",
                "YouTube",
                "Wikipedia",
            ] {
                let wide: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
                let _ = SendMessageW(
                    search_combo,
                    CB_ADDSTRING,
                    Some(WPARAM(0)),
                    Some(LPARAM(wide.as_ptr() as isize)),
                );
            }
            let _ = SendMessageW(
                search_combo,
                CB_SETCURSEL,
                Some(WPARAM(provider.index())),
                Some(LPARAM(0)),
            );
            let _ = SendMessageW(
                search_combo,
                0x0153, // CB_SETITEMHEIGHT
                Some(WPARAM(0)),
                Some(LPARAM(28)),
            );
            let _ = SendMessageW(
                address,
                EM_SETMARGINS,
                Some(WPARAM(3)),
                Some(LPARAM((10 | (10 << 16)) as isize)),
            );
            let _ = SetWindowTheme(address, w!("DarkMode_Explorer"), PCWSTR::null());
            let _ = SetWindowTheme(search_combo, w!("DarkMode_Explorer"), PCWSTR::null());
        }

        CURRENT_PROVIDER.with(|slot| *slot.borrow_mut() = provider);
        let input_brush = unsafe { CreateSolidBrush(rgb(38, 43, 54)) };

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
            search_combo,
            input_brush,
            tabs: Vec::new(),
            active: 0,
            search_provider: provider,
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
                "Новая вкладка",
                16 + (index as i32 * 150),
                10,
                142,
                34,
                button_id,
                WINDOW_EX_STYLE(0),
                WINDOW_STYLE(BS_OWNERDRAW),
            )
        };

        let start_url = initial_url.unwrap_or_else(|| self.search_provider.home().to_string());
        self.tabs.push(Tab {
            title: "Новая вкладка".to_string(),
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
                    (Ok(()), Some(controller)) => match unsafe { controller.CoreWebView2() } {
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
        let (controller, webview) = match result {
            Ok(created) => created,
            Err(error) => {
                self.show_error(&error);
                return;
            }
        };

        let Some(tab) = self.tabs.get_mut(index) else {
            return;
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
                "Новая вкладка".to_string()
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
        let url = normalize_address(&text, self.search_provider);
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

    fn change_search_provider(&mut self) {
        let selected = unsafe {
            SendMessageW(self.search_combo, CB_GETCURSEL, Some(WPARAM(0)), Some(LPARAM(0))).0
        };
        if selected < 0 {
            return;
        }
        let provider = SearchProvider::from_index(selected as usize);
        self.search_provider = provider;
        CURRENT_PROVIDER.with(|slot| *slot.borrow_mut() = provider);
        let path = settings_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, provider.key());
    }

    fn on_command(&mut self, command_id: i32, notification: u16) {
        match command_id {
            ID_BACK => self.navigate_back(),
            ID_FORWARD => self.navigate_forward(),
            ID_RELOAD => self.reload(),
            ID_GO => self.navigate_from_address(),
            ID_NEW_TAB => self.add_tab(None),
            ID_SEARCH_ENGINE if notification == CBN_SELCHANGE => {
                self.change_search_provider();
            }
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

        // Two clean rows: tabs first, then navigation and the address field.
        let tab_count = self.tabs.len().max(1) as i32;
        let tab_width = ((width - 100).max(420) / tab_count).clamp(118, 206);
        for (index, tab) in self.tabs.iter().enumerate() {
            let x = 14 + index as i32 * (tab_width + 7);
            unsafe {
                let _ = MoveWindow(tab.button, x, 9, tab_width, 35, true);
            }
        }

        let plus_x = 14 + self.tabs.len() as i32 * (tab_width + 7);
        unsafe {
            let _ = MoveWindow(self.new_tab, plus_x, 9, 36, 35, true);

            let nav_y = 57;
            let nav_size = 36;
            let _ = MoveWindow(self.back, 14, nav_y, nav_size, 34, true);
            let _ = MoveWindow(self.forward, 56, nav_y, nav_size, 34, true);
            let _ = MoveWindow(self.reload, 98, nav_y, nav_size, 34, true);

            let search_width = 190;
            let search_x = (width - search_width - 14).max(360);
            let go_width = 82;
            let go_x = search_x - go_width - 9;
            let address_x = 148;
            let address_width = (go_x - address_x - 9).max(100);

            let _ = MoveWindow(self.address, address_x, nav_y, address_width, 34, true);
            let _ = MoveWindow(self.go, go_x, nav_y, go_width, 34, true);
            let _ = MoveWindow(self.search_combo, search_x, nav_y, search_width, 34, true);
        }

        let bounds = RECT {
            left: 0,
            top: 103,
            right: width,
            bottom: height.max(103),
        };
        for (index, tab) in self.tabs.iter().enumerate() {
            if let Some(controller) = &tab.controller {
                unsafe {
                    let _ = controller.SetBounds(bounds);
                    let _ = controller.SetIsVisible(index == self.active);
                }
            }
        }
    }

    fn draw_item(&self, item: &DRAWITEMSTRUCT) {
        let control_id = item.CtlID as i32;
        let pressed = (item.itemState & 0x0001) != 0;
        let disabled = (item.itemState & 0x0004) != 0;

        let (label, background, foreground, left_align, active_tab) =
            if control_id == ID_BACK {
                ("‹".to_string(), if pressed { rgb(57, 68, 86) } else { rgb(37, 44, 56) }, rgb(237, 241, 248), false, false)
            } else if control_id == ID_FORWARD {
                ("›".to_string(), if pressed { rgb(57, 68, 86) } else { rgb(37, 44, 56) }, rgb(237, 241, 248), false, false)
            } else if control_id == ID_RELOAD {
                ("↻".to_string(), if pressed { rgb(57, 68, 86) } else { rgb(37, 44, 56) }, rgb(237, 241, 248), false, false)
            } else if control_id == ID_GO {
                ("Перейти".to_string(), if pressed { rgb(74, 112, 213) } else { rgb(91, 132, 239) }, rgb(255, 255, 255), false, false)
            } else if control_id == ID_NEW_TAB {
                ("+".to_string(), if pressed { rgb(57, 68, 86) } else { rgb(37, 44, 56) }, rgb(220, 229, 244), false, false)
            } else if control_id == ID_SEARCH_ENGINE {
                let selected = if item.itemID == u32::MAX {
                    self.search_provider.index()
                } else {
                    item.itemID as usize
                };
                let names = ["Google", "DuckDuckGo", "Duck.com", "YouTube", "Wikipedia"];
                (names.get(selected).unwrap_or(&"Google").to_string(), rgb(37, 43, 54), rgb(235, 239, 246), true, false)
            } else if control_id >= ID_TAB_BASE {
                let index = (control_id - ID_TAB_BASE) as usize;
                let Some(tab) = self.tabs.get(index) else {
                    return;
                };
                let active = index == self.active;
                (
                    tab.title.clone(),
                    if active { rgb(47, 56, 70) } else { rgb(29, 35, 45) },
                    if active { rgb(248, 250, 253) } else { rgb(166, 177, 194) },
                    true,
                    active,
                )
            } else {
                return;
            };

        let mut rect = item.rcItem;
        rect.left += 2;
        rect.top += 2;
        rect.right -= 2;
        rect.bottom -= 2;

        unsafe {
            let brush = CreateSolidBrush(background);
            let _ = FillRect(item.hDC, &rect, brush);
            let _ = DeleteObject(HGDIOBJ(brush.0));

            let text_color = if disabled { rgb(119, 127, 140) } else { foreground };
            let _ = SetTextColor(item.hDC, text_color);
            let _ = SetBkMode(item.hDC, TRANSPARENT);

            let mut text_rect = rect;
            if left_align {
                text_rect.left += 12;
                text_rect.right -= 10;
            }
            let wide: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
            let flags = if left_align {
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS
            } else {
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS
            };
            let _ = DrawTextW(item.hDC, PCWSTR(wide.as_ptr()), -1, &mut text_rect, flags);

            if active_tab {
                let underline = RECT {
                    left: rect.left + 12,
                    top: rect.bottom - 3,
                    right: rect.right - 12,
                    bottom: rect.bottom - 1,
                };
                let accent = CreateSolidBrush(rgb(112, 151, 255));
                let _ = FillRect(item.hDC, &underline, accent);
                let _ = DeleteObject(HGDIOBJ(accent.0));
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
    search_combo: HWND,
    input_brush: HBRUSH,
    tabs: Vec<Tab>,
    active: usize,
    search_provider: SearchProvider,
}

fn settings_path() -> PathBuf {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    root.join("RustV").join("Browser").join("search-provider.txt")
}

fn load_search_provider() -> SearchProvider {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let saved = fs::read_to_string(path).unwrap_or_else(|_| "google".to_string());
    SearchProvider::from_saved(&saved)
}

fn normalize_address(input: &str, provider: SearchProvider) -> String {
    let value = input.trim();
    if value.is_empty() {
        return String::new();
    }

    if value.starts_with("https://") || value.starts_with("http://") {
        return value.to_string();
    }

    if value.contains(char::is_whitespace) || !value.contains('.') {
        return provider.search_url(value);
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

fn rgb(red: u8, green: u8, blue: u8) -> COLORREF {
    COLORREF((red as u32) | ((green as u32) << 8) | ((blue as u32) << 16))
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
            let notification = ((wparam.0 >> 16) & 0xFFFF) as u16;
            with_app(|app| app.on_command(command_id, notification));
            LRESULT(0)
        }
        WM_DRAWITEM => {
            if lparam.0 != 0 {
                let item = &*(lparam.0 as *const DRAWITEMSTRUCT);
                with_app(|app| app.draw_item(item));
                LRESULT(1)
            } else {
                LRESULT(0)
            }
        }
        WM_CTLCOLOREDIT => {
            let brush = APP.with(|slot| {
                if let Ok(mut value) = slot.try_borrow_mut() {
                    if let Some(app) = value.as_mut() {
                        let dc = HDC(wparam.0 as *mut core::ffi::c_void);
                        let _ = SetTextColor(dc, rgb(240, 243, 249));
                        let _ = SetBkColor(dc, rgb(38, 43, 54));
                        return app.input_brush;
                    }
                }
                HBRUSH::default()
            });
            LRESULT(brush.0 as isize)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
