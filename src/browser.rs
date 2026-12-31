use std::cell::{Cell, RefCell};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use base64::Engine as _;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Instant, SystemTime};
use adblock::{Engine, FilterSet, cosmetic_filter_cache::ProceduralOrActionFilter, lists::ParseOptions, request::Request};
use url::Url;
use zeroize::{Zeroize, ZeroizeOnDrop};

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    AddScriptToExecuteOnDocumentCreatedCompletedHandler,
    CreateCoreWebView2ControllerCompletedHandler, ExecuteScriptCompletedHandler,
    DocumentTitleChangedEventHandler, NavigationCompletedEventHandler, NewWindowRequestedEventHandler,
    SourceChangedEventHandler, WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
};
use windows::core::{w, BOOL, HSTRING, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HLOCAL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM, LocalFree,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject,
    DrawTextW, EndPaint, FillRect, GetMonitorInfoW, GetStockObject, InvalidateRect,
    LineTo, MonitorFromPoint, MonitorFromWindow, MoveToEx, PAINTSTRUCT, RoundRect, ScreenToClient,
    UpdateWindow, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, SRCCOPY,
    SelectObject, SetBkColor, SetBkMode, SetTextColor, DEFAULT_CHARSET, DEFAULT_GUI_FONT,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, OUT_DEFAULT_PRECIS,
    DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, HBRUSH, HDC, HFONT,
    HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, PS_SOLID, TRANSPARENT,
};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OPENFILENAMEW, OPEN_FILENAME_FLAGS,
};
use windows::Win32::UI::Controls::SetWindowTheme;
use windows::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass, ShellExecuteW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS_NAME: PCWSTR = w!("RustVBrowserWindow");
const ID_ADDRESS: i32 = 106;
const ADDRESS_SUBCLASS_ID: usize = 1;
const MENU_SEARCH_BASE: usize = 6100;
const MENU_APP_NEW_TAB: usize = 6201;
const MENU_APP_HOME: usize = 6202;
const MENU_APP_DOWNLOADS: usize = 6203;
const MENU_APP_BOOKMARK: usize = 6204;
const MENU_APP_SEARCH: usize = 6205;
const MENU_APP_UNINSTALL: usize = 6206;
const MENU_APP_ABOUT: usize = 6207;
const MENU_APP_HISTORY: usize = 6208;
const MENU_APP_BOOKMARKS: usize = 6209;
const MENU_APP_PASSWORDS: usize = 6210;
const MENU_APP_IMPORT_FIREFOX: usize = 6211;
const APP_MENU_SUBCLASS_ID: usize = 3;
const AI_PANEL_SUBCLASS_ID: usize = 5;
const AI_CLOSE_BUTTON_SUBCLASS_ID: usize = 7;
const AI_PANEL_HEADER_HEIGHT: i32 = 44;
const AI_PANEL_WIDTH: i32 = 384;
const APP_MENU_WIDTH: i32 = 328;
const APP_MENU_HEIGHT: i32 = 578;
const SIDEBAR_WIDTH: i32 = 248;
const SAVED_PAGE_PANEL_WIDTH: i32 = 520;
const SAVED_PAGE_PANEL_HEIGHT: i32 = 590;
const SAVED_PAGE_ROW_HEIGHT: i32 = 48;
const EM_SETSEL: u32 = 0x00B1;
const TAB_TOP: i32 = 2;
const TAB_HEIGHT: i32 = 36;
const TITLEBAR_HEIGHT: i32 = 40;
const TOOLBAR_TOP: i32 = 40;
const TOOLBAR_HEIGHT: i32 = 44;
const WEB_TOP: i32 = 84;
const WINDOW_BUTTON_WIDTH: i32 = 46;
const TIMER_SIDEBAR: usize = 0x5256;
const TIMER_ADBLOCK_READY: usize = 0x5257;
const TIMER_WEATHER_EFFECT: usize = 0x5258;
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const NEW_TAB_HTML: &str = include_str!("../assets/newtab.html");
const SITE_WIDGETS_SCRIPT: &str = include_str!("../assets/site-widgets.js");
static ADBLOCK_ENABLED: AtomicBool = AtomicBool::new(true);
static ADBLOCK_ENGINE: OnceLock<Engine> = OnceLock::new();
static ADBLOCK_ENGINE_INIT_STARTED: AtomicBool = AtomicBool::new(false);
static SITE_WIDGETS_TOOLBAR_BUTTON: AtomicBool = AtomicBool::new(true);

#[derive(Clone, Copy)]
struct WindowResizeState {
    start_x: i32, start_y: i32,
    left: i32, top: i32, right: i32, bottom: i32,
    edges: u8,
}

thread_local! {
    static WINDOW_RESIZE_STATE: RefCell<Option<WindowResizeState>> = const { RefCell::new(None) };
    static APP: RefCell<Option<Browser>> = const { RefCell::new(None) };
    static APP_MENU_HOVER: Cell<i32> = const { Cell::new(-1) };
    static APP_MENU_CLOSE_HOVER: Cell<bool> = const { Cell::new(false) };
    static WINDOW_CONTROL_HOVER: Cell<i32> = const { Cell::new(-1) };
    static CUSTOM_WINDOW_ICON: Cell<isize> = const { Cell::new(0) };
    static APP_MENU_WINDOW: Cell<isize> = const { Cell::new(0) };
    static SAVED_PAGES_WINDOW: Cell<isize> = const { Cell::new(0) };
    static SAVED_PAGE_HOVER: Cell<i32> = const { Cell::new(-1) };
    static SAVED_PAGE_ITEMS: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    static SAVED_PAGE_TITLE: RefCell<String> = const { RefCell::new(String::new()) };
    static SAVED_PAGE_EMPTY_MESSAGE: RefCell<String> = const { RefCell::new(String::new()) };
    static SAVED_PAGE_ACTION: Cell<i32> = const { Cell::new(0) };
    static SAVED_PAGE_SCROLL: Cell<usize> = const { Cell::new(0) };
    static SAVED_PAGE_WIDTH: Cell<i32> = const { Cell::new(APP_MENU_WIDTH) };
    static SAVED_PAGE_HEIGHT: Cell<i32> = const { Cell::new(520) };
    static SAVED_PAGE_CLOSE_HOVER: Cell<bool> = const { Cell::new(false) };
    static SAVED_PAGE_PREVIEW: RefCell<Option<DownloadImagePreview>> = const { RefCell::new(None) };
    static LOGIN_POPUP_LOGINS: RefCell<Vec<LoginEntry>> = const { RefCell::new(Vec::new()) };
    static SIDEBAR_VISIBLE: Cell<bool> = const { Cell::new(false) };
    static SIDEBAR_X: Cell<i32> = const { Cell::new(-SIDEBAR_WIDTH) };
    static SIDEBAR_TARGET: Cell<i32> = const { Cell::new(-SIDEBAR_WIDTH) };
    static SIDEBAR_ANIMATION_FROM: Cell<i32> = const { Cell::new(-SIDEBAR_WIDTH) };
    static SIDEBAR_ANIMATION_STARTED: RefCell<Option<Instant>> = const { RefCell::new(None) };
    static TOOLBAR_HOVER: Cell<i32> = const { Cell::new(-1) };
    static SIDEBAR_HOVER: Cell<i32> = const { Cell::new(-1) };
    static POPUP_DISMISS_CLICK_GUARD: Cell<bool> = const { Cell::new(false) };
    static POPUP_INTERNAL_CLOSE: Cell<bool> = const { Cell::new(false) };
    static PENDING_LOGIN: RefCell<Option<LoginEntry>> = const { RefCell::new(None) };
    static LAST_HISTORY_RECORD: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
    static TAB_DRAG_ID: Cell<Option<usize>> = const { Cell::new(None) };
    static TAB_DRAG_START: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    static TAB_DRAGGING: Cell<bool> = const { Cell::new(false) };
    static WEATHER_EFFECT_MODE: Cell<u8> = const { Cell::new(3) };
    static WEATHER_EFFECT_MENUS: Cell<bool> = const { Cell::new(false) };
    static WEATHER_EFFECT_IS_DAY: Cell<bool> = const { Cell::new(true) };
    static WEATHER_EFFECT_KIND: Cell<u8> = const { Cell::new(0) };
    static WEATHER_EFFECT_FRAME: Cell<u32> = const { Cell::new(0) };
}

struct DownloadImagePreview {
    path: String,
    width: i32,
    height: i32,
    bgra_pixels: Vec<u8>,
}

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
struct LoginEntry {
    origin: String,
    username: String,
    password: String,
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

    fn label(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::DuckCom => "Duck.com",
            Self::YouTube => "YouTube",
            Self::Wikipedia => "Wikipedia",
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

pub fn activate_existing_instance() -> bool {
    unsafe {
        let Ok(existing) = FindWindowW(CLASS_NAME, PCWSTR::null()) else {
            return false;
        };
        if existing.0.is_null() {
            return false;
        }

        // Bring the existing window to the front and make it cover the whole
        // work area. This also hides any older, offset window left behind during
        // an update, instead of leaving two toolbars visible at once.
        let _ = ShowWindow(existing, SW_RESTORE);
        let _ = ShowWindow(existing, SW_MAXIMIZE);
        let _ = SetForegroundWindow(existing);
        let _ = MessageBoxW(
            Some(existing),
            &HSTRING::from("RustV Browser уже работает. Второй экземпляр не открыт, чтобы окна не накладывались друг на друга. Закрой существующий браузер перед запуском обновлённой версии."),
            &HSTRING::from("RustV Browser"),
            MB_OK | MB_ICONINFORMATION,
        );
        true
    }
}

pub fn register_window_class(instance: HINSTANCE) -> Result<(), String> {
    let class = WNDCLASSW {
        // The custom chrome is invalidated explicitly; full-window redraw styles
        // needlessly repaint the WebView host while the window is being resized.
        style: CS_DBLCLKS,
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        hbrBackground: unsafe { CreateSolidBrush(rgb(28, 27, 34)) },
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
        let monitor = MonitorFromPoint(
            POINT { x: 0, y: 0 },
            MONITOR_DEFAULTTOPRIMARY,
        );
        let mut monitor_info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let _ = GetMonitorInfoW(monitor, &mut monitor_info);
        let work = monitor_info.rcWork;
        let work_width = (work.right - work.left).max(800);
        let work_height = (work.bottom - work.top).max(600);
        let window_width = 1180.min(work_width - 96).max(760);
        let window_height = 700.min(work_height - 96).max(520);
        let window_x = work.left + (work_width - window_width) / 2;
        let window_y = work.top + (work_height - window_height) / 2;

        // Keep the custom Firefox-like frame, but size it strictly to the
        // Windows work area. This leaves the taskbar visible and clickable.
        // WS_POPUP is intentional here: WM_NCCALCSIZE/WM_NCHITTEST provide our
        // custom client frame and resize edges.
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            CLASS_NAME,
            &HSTRING::from("RustV Browser"),
            // Caption buttons are painted by RustV. Do not request native
            // system-menu/minimize/maximize buttons as that creates a second set
            // of controls when Windows switches the custom frame to maximized.
            WS_POPUP | WS_CLIPCHILDREN,
            window_x,
            window_y,
            window_width,
            window_height,
            None,
            None,
            Some(instance),
            None,
        )
        .map_err(|error| {
            let code = error.code().0 as u32;
            if code == 0 {
                "CreateWindowExW returned a null window handle without a Win32 error (0x00000000). The window class rejected WM_NCCREATE; restart after updating RustV Browser.".to_string()
            } else {
                format!("Could not create the browser window (Win32 0x{code:08X}): {error}")
            }
        })?;

        // Re-assert a popup-only frame after creation. This prevents Windows/DWM
        // from keeping a native caption-button area beside RustV's own controls.
        // SWP_FRAMECHANGED forces WM_NCCALCSIZE to run with the new style.
        let custom_window_style =
            (WS_POPUP | WS_CLIPCHILDREN).0 as isize;
        let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, custom_window_style);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );

        // Ask Windows 11 to use a fully dark frame as well as the dark caption.
        let enabled: i32 = 1;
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
        let border_color = rgb(24, 25, 31).0;
        let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(34),
            &border_color as *const _ as *const core::ffi::c_void,
            std::mem::size_of_val(&border_color) as u32,
        );
        // Disable DWM non-client rendering as well: RustV owns the whole
        // caption area and draws exactly one set of window controls itself.
        let nc_rendering_policy: i32 = 1;
        let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(2),
            &nc_rendering_policy as *const _ as *const core::ffi::c_void,
            std::mem::size_of_val(&nc_rendering_policy) as u32,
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
    .expect("Creating the RustV address field failed")
}

impl Browser {fn password_manager_document() -> Result<String, String> {
    let stored = load_saved_logins()?;
    // Only site and username metadata is exposed to the page; the passwords
    // remain in the DPAPI-encrypted native database.
    let entries: Vec<(usize, String, String)> = stored.iter().enumerate().map(|(index, entry)| {
        let host = Url::parse(&entry.origin)
            .ok()
            .and_then(|url| url.host_str().map(str::to_string))
            .unwrap_or_else(|| entry.origin.clone());
        (index, host, entry.username.clone())
    }).collect();
    let json = serde_json::to_string(&entries)
        .map_err(|error| format!("Не удалось подготовить список учётных записей: {error}"))?
        .replace("</", "<\\/");
    Ok(include_str!("../assets/passwords.html").replace("__LOGIN_ENTRIES__", &json))
}


    pub fn new(
        hwnd: HWND,
        instance: HINSTANCE,
        environment: ICoreWebView2Environment,
    ) -> Self {
        let provider = load_search_provider();
        ADBLOCK_ENABLED.store(load_adblock_setting(), Ordering::Relaxed);
        if ADBLOCK_ENABLED.load(Ordering::Relaxed) {
            initialize_adblock_engine_async();
            // Navigation can finish before the large filter engine has been
            // assembled. Re-apply cosmetic rules once initialization completes.
            unsafe {
                let _ = SetTimer(Some(hwnd), TIMER_ADBLOCK_READY, 350, None);
            }
        }
        let initial_settings = load_newtab_settings();
        WEATHER_EFFECT_MODE.with(|mode| mode.set(weather_effect_mode(&initial_settings)));
        WEATHER_EFFECT_MENUS.with(|enabled| enabled.set(weather_effect_menus_enabled(&initial_settings)));
        update_site_widgets_toolbar_button(&initial_settings);
        apply_custom_window_icon(hwnd, &initial_settings);
        let address = unsafe {
            create_control(
                instance,
                hwnd,
                w!("EDIT"),
                "",
                184,
                48,
                620,
                28,
                ID_ADDRESS,
                WINDOW_EX_STYLE(0),
                // Borderless single-line edit. Its rounded shell is painted by the parent.
                WINDOW_STYLE(0x0080),
            )
        };

        // A small owned popup sits above WebView2 without resizing the page.
        // This keeps the document layout stable and prevents WebView2 from
        // intercepting clicks intended for the sidebar.
        let sidebar = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                &HSTRING::from("RustV Browser Sidebar"),
                WINDOW_STYLE(WS_POPUP.0 | WS_CLIPSIBLINGS.0 | WS_CLIPCHILDREN.0 | 0x0100),
                0,
                0,
                SIDEBAR_WIDTH,
                1,
                Some(hwnd),
                None,
                Some(instance),
                None,
            )
        }.expect("Creating the RustV sidebar window failed");

        let address_font = unsafe {
            CreateFontW(
                -14, 0, 0, 0, 500, 0, 0, 0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe UI"),
            )
        };

        unsafe {
            let _ = SetWindowSubclass(sidebar, Some(sidebar_window_proc), 6, hwnd.0 as usize);
            let _ = SetWindowTheme(address, w!("DarkMode_Explorer"), PCWSTR::null());
            let _ = SendMessageW(
                address,
                WM_SETFONT,
                Some(WPARAM(address_font.0 as usize)),
                Some(LPARAM(1)),
            );
            let _ = SetWindowSubclass(
                address,
                Some(address_subclass_proc),
                ADDRESS_SUBCLASS_ID,
                0,
            );
        }

        Self {
            hwnd,
            instance,
            environment,
            address,
            address_font,
            sidebar,
            webview_bounds: None,
            input_brush: unsafe { CreateSolidBrush(rgb(43, 43, 51)) },
            tabs: Vec::new(),
            active: 0,
            next_tab_id: 1,
            search_provider: provider,
            ai_panel: None,
            personalization_panel: None,
            window_minimized: false,
        }
    }

    fn add_tab(&mut self, initial_url: Option<String>) {
        self.add_tab_with_customize(initial_url, false);
    }

    fn add_tab_with_customize(&mut self, initial_url: Option<String>, open_customize_on_load: bool) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;

        let is_newtab = initial_url.is_none();
        let start_url = initial_url.unwrap_or_else(|| "rustv://newtab".to_string());
        self.tabs.push(Tab {
            id,
            title: "Новая вкладка".to_string(),
            url: start_url,
            is_newtab,
            open_customize_on_load,
            controller: None,
            webview: None,
            bounds_initialized: false,
            controller_visible: false,
        });
        self.active = self.tabs.len() - 1;
        self.layout();
        self.refresh_address();
        self.invalidate();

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
                with_app(|app| app.on_controller_ready(id, result));
                Ok(())
            },
        ));

        if let Err(error) = unsafe { environment.CreateCoreWebView2Controller(hwnd, &handler) } {
            self.show_error(&format!("Could not start a browser tab: {error}"));
        }
    }

    fn new_tab_document(&self) -> String {
        self.build_new_tab_document(false, false)
    }

    fn build_new_tab_document(&self, open_customize: bool, personalization_overlay: bool) -> String {
        let ai_json = serde_json::to_string(&load_ai_provider())
            .unwrap_or_else(|_| "\"chatgpt\"".to_string());
        let settings_json = serde_json::to_string(&load_newtab_settings())
            .unwrap_or_else(|_| "{}".to_string())
            .replace("</", "<\\/");
        let (clock_text, date_text, greeting_text) = newtab_clock_values();
        NEW_TAB_HTML
            .replace("__SEARCH_PROVIDER__", self.search_provider.key())
            .replace("__AI_PROVIDER_JSON__", &ai_json)
            .replace("__NEW_TAB_SETTINGS_JSON__", &settings_json)
            .replace("__APP_VERSION__", APP_VERSION)
            .replace("__CLOCK_VALUE__", &clock_text)
            .replace("__DATE_VALUE__", &date_text)
            .replace("__GREETING_VALUE__", &greeting_text)
            .replace("__OPEN_CUSTOMIZE__", if open_customize { "true" } else { "false" })
            .replace("__PERSONALIZATION_OVERLAY__", if personalization_overlay { "true" } else { "false" })
    }

    fn personalization_document(&self) -> String {
        const OVERLAY_STYLE: &str = r#"<style>
          html, body { width:100%!important; height:100%!important; min-height:100%!important; margin:0!important; overflow:hidden!important; background:#23252e!important; scrollbar-width:none!important; }
          body { min-height:100%!important; background:#23252e!important; }
          body > .page { display:none!important; }
          #customize-overlay { display:flex!important; position:fixed!important; inset:0!important; padding:8px!important; background:rgba(35,37,46,.88)!important; backdrop-filter:blur(3px)!important; }
          #customize-overlay .customize-dialog { width:100%!important; height:100%!important; max-height:100%!important; overflow:auto!important; scrollbar-width:none!important; border-radius:15px!important; border-color:rgba(255,255,255,.12)!important; background:rgba(37,39,49,.93)!important; }
          #customize-overlay .customize-dialog::-webkit-scrollbar { width:0!important; height:0!important; display:none!important; }
        </style>"#;
        self.build_new_tab_document(true, true)
            .replace("</head>", &format!("{OVERLAY_STYLE}</head>"))
    }

    fn tab_index(&self, id: usize) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    fn on_controller_ready(
        &mut self,
        tab_id: usize,
        result: Result<(ICoreWebView2Controller, ICoreWebView2), String>,
    ) {
        let (controller, webview) = match result {
            Ok(created) => created,
            Err(error) => {
                self.show_error(&error);
                return;
            }
        };

        let Some(index) = self.tab_index(tab_id) else {
            return;
        };
        // Explicitly allow files dragged from Windows Explorer into websites.
        if let Ok(controller4) = controller.cast::<ICoreWebView2Controller4>() {
            unsafe { let _ = controller4.SetAllowExternalDrop(true); }
        }
        // Force an opaque, dark WebView2 backing surface. This prevents the
        // browser window and desktop from showing through between page paints.
        if let Ok(controller2) = controller.cast::<ICoreWebView2Controller2>() {
            let background = COREWEBVIEW2_COLOR {
                A: 255,
                R: 23,
                G: 25,
                B: 31,
            };
            unsafe {
                let _ = controller2.SetDefaultBackgroundColor(background);
            }
        }

        // Apply tracking prevention and reduce passive form-data collection for
        // every tab sharing this persistent WebView2 profile.
        apply_webview_privacy(&webview);

        self.tabs[index].controller = Some(controller);
        self.tabs[index].webview = Some(webview.clone());
        self.install_events(tab_id, &webview);

        let is_newtab = self.tabs[index].is_newtab;
        let open_customize_on_load = self.tabs[index].open_customize_on_load;
        let url = self.tabs[index].url.clone();
        if is_newtab {
            let html = self.build_new_tab_document(open_customize_on_load, false);
            unsafe { let _ = webview.NavigateToString(&HSTRING::from(html)); }
        } else if url == "rustv://passwords" {
            match Self::password_manager_document() {
                Ok(html) => unsafe { let _ = webview.NavigateToString(&HSTRING::from(html)); },
                Err(error) => self.show_error(&format!("Не удалось открыть менеджер паролей:\n{error}")),
            }
        } else {
            unsafe { let _ = webview.Navigate(&HSTRING::from(url)); }
        }
        self.layout();
    }

    fn install_events(&self, tab_id: usize, webview: &ICoreWebView2) {
        unsafe {
            inject_browser_ui_script(webview, scrollbar_hide_delay(), load_adblock_setting());
            let last_valid_source = Arc::new(Mutex::new(String::new()));
            install_ad_request_filter(webview, self.environment.clone(), last_valid_source.clone());

            let title_handler = DocumentTitleChangedEventHandler::create(Box::new(
                move |sender, _args| {
                    if let Some(sender) = sender {
                        let mut title = PWSTR::null();
                        if sender.DocumentTitle(&mut title).is_ok() {
                            let title = take_wide_string(title);
                            with_app(|app| app.update_title(tab_id, title));
                        }
                    }
                    Ok(())
                },
            ));
            let mut token = 0i64;
            let _ = webview.add_DocumentTitleChanged(&title_handler, &mut token);

            // Only the built-in new-tab page may write personalization data.
            let message_handler = WebMessageReceivedEventHandler::create(Box::new(
                move |_sender, args| {
                    if let Some(args) = args {
                        let mut raw = PWSTR::null();
                        if args.WebMessageAsJson(&mut raw).is_ok() {
                            let message = take_wide_string(raw);
                            if message.len() <= 1_250 * 1024 {
                                with_app(|app| {
                                    if let Some(index) = app.tab_index(tab_id) {
                                        let message_type = serde_json::from_str::<serde_json::Value>(&message)
                                            .ok()
                                            .and_then(|value| value.get("type").and_then(|kind| kind.as_str()).map(str::to_string))
                                            .unwrap_or_default();
                                        if message_type == "rustv-weather-effect" {
                                            app.update_weather_effect_from_message(&message);
                                        } else if message_type == "rustv-adblock-dom" {
                                            app.handle_adblock_dom_scan(tab_id, &message);
                                        } else if message_type == "rustv-navigate" {
                                            app.navigate_tab_from_newtab(tab_id, &message);
                                        } else if message_type == "rustv-reset-appearance"
                                            && (app.tabs[index].is_newtab
                                                || app.tabs[index].url.eq_ignore_ascii_case("rustv://newtab")
                                                || app.tabs[index].url.eq_ignore_ascii_case("about:blank")) {
                                            app.reset_appearance();
                                        } else if app.tabs[index].is_newtab {
                                            app.save_newtab_settings(tab_id, &message);
                                        } else if app.tabs[index].url == "rustv://passwords" {
                                            app.handle_password_manager_message(tab_id, &message);
                                        } else if app.tabs[index].url.starts_with("http://")
                                            || app.tabs[index].url.starts_with("https://") {
                                            if serde_json::from_str::<serde_json::Value>(&message)
                                                .ok()
                                                .and_then(|value| value.get("type").and_then(|kind| kind.as_str()).map(str::to_string))
                                                .as_deref() == Some("rustv-site-widget-order") {
                                                app.save_site_widget_order(&message);
                                            } else {
                                                app.save_site_widget_tasks(&message);
                                            }
                                        }
                                    }
                                });
                            }
                        }
                    }
                    Ok(())
                },
            ));
            let mut token = 0i64;
            let _ = webview.add_WebMessageReceived(&message_handler, &mut token);

            let source_url_state = last_valid_source.clone();
            let source_handler = SourceChangedEventHandler::create(Box::new(
                move |sender, _args| {
                    if let Some(sender) = sender {
                        let mut source = PWSTR::null();
                        if sender.Source(&mut source).is_ok() {
                            let source = take_wide_string(source);
                            if source.starts_with("http://") || source.starts_with("https://") {
                                if let Ok(mut last) = source_url_state.lock() {
                                    *last = source.clone();
                                }
                            }
                            with_app(|app| app.update_source(tab_id, source));
                        }
                    }
                    Ok(())
                },
            ));
            let mut token = 0i64;
            let _ = webview.add_SourceChanged(&source_handler, &mut token);

            // Re-apply site widgets after the new document has committed. The
            // source-changed event can arrive before the page DOM exists.
            let navigation_completed = NavigationCompletedEventHandler::create(Box::new(
                move |_sender, _args| {
                    with_app(|app| {
                        app.apply_site_widgets_to_tab(tab_id);
                        app.apply_ad_cosmetics_to_tab(tab_id);
                    });
                    Ok(())
                },
            ));
            let mut token = 0i64;
            let _ = webview.add_NavigationCompleted(&navigation_completed, &mut token);

            let new_window_handler = NewWindowRequestedEventHandler::create(Box::new(
                move |_sender, args| {
                    if let Some(args) = args {
                        let mut target = PWSTR::null();
                        let uri = if args.Uri(&mut target).is_ok() {
                            take_wide_string(target)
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

    fn update_title(&mut self, tab_id: usize, title: String) {
        let Some(index) = self.tab_index(tab_id) else {
            return;
        };
        self.tabs[index].title = if title.trim().is_empty() {
            "Новая вкладка".to_string()
        } else {
            title
        };
        if !self.tabs[index].is_newtab {
            let url = self.tabs[index].url.clone();
            let page_title = self.tabs[index].title.clone();
            self.record_history(&url, &page_title);
        }

        if index == self.active {
            let caption = format!("{} — RustV Browser v{}", self.tabs[index].title, APP_VERSION);
            unsafe {
                let _ = SetWindowTextW(self.hwnd, &HSTRING::from(caption));
            }
        }
        self.invalidate();
    }

    fn update_source(&mut self, tab_id: usize, source: String) {
        let Some(index) = self.tab_index(tab_id) else {
            return;
        };
        if (self.tabs[index].is_newtab || self.tabs[index].url == "rustv://passwords")
            && source.eq_ignore_ascii_case("about:blank")
        {
            return;
        }
        if !source.is_empty() {
            self.tabs[index].url = source.clone();
            self.tabs[index].is_newtab = false;
        }
        let pending_login = PENDING_LOGIN.with(|pending| {
            let mut pending = pending.borrow_mut();
            let matches = pending.as_ref().map(|login| {
                Url::parse(&source)
                    .map(|url| url.origin().ascii_serialization().eq_ignore_ascii_case(&login.origin))
                    .unwrap_or(false)
            }).unwrap_or(false);
            if matches { pending.take() } else { None }
        });
        if index == self.active {
            unsafe {
                let _ = SetWindowTextW(self.address, &HSTRING::from(source));
            }
            self.invalidate();
            if let Some(login) = pending_login {
                self.fill_saved_login(login);
            }
        }
    }

    fn apply_site_widgets_to_tab(&self, tab_id: usize) {
        let Some(tab) = self.tabs.iter().find(|tab| tab.id == tab_id) else { return; };
        let Some(webview) = tab.webview.as_ref() else { return; };
        if !(tab.url.starts_with("http://") || tab.url.starts_with("https://")) { return; }

        // Site widgets are controlled by Personalization and default to the
        // native toolbar launcher. Re-running this script also removes the
        // panel when the feature is switched off.
        let script = site_widgets_script(&load_newtab_settings());
        let handler = ExecuteScriptCompletedHandler::create(Box::new(|_error, _result| Ok(())));
        unsafe { let _ = webview.ExecuteScript(&HSTRING::from(script), &handler); }
    }

    fn toggle_site_widgets(&self) {
        let Some(tab) = self.tabs.get(self.active) else { return; };
        if !(tab.url.starts_with("http://") || tab.url.starts_with("https://")) {
            self.show_info("Открой сайт, чтобы показать панель виджетов.");
            return;
        }
        let Some(webview) = tab.webview.as_ref() else { return; };
        let script = "if (typeof window.__rustvToggleSiteWidgets === 'function') window.__rustvToggleSiteWidgets();";
        let handler = ExecuteScriptCompletedHandler::create(Box::new(|_error, _result| Ok(())));
        if let Err(error) = unsafe { webview.ExecuteScript(&HSTRING::from(script), &handler) } {
            self.show_error(&format!("Не удалось открыть панель виджетов: {error}"));
        }
    }

    fn apply_ad_cosmetics_to_tab(&self, tab_id: usize) {
        if !ADBLOCK_ENABLED.load(Ordering::Relaxed) { return; }
        let Some(engine) = ADBLOCK_ENGINE.get() else { return; };
        let Some(tab) = self.tabs.iter().find(|tab| tab.id == tab_id) else { return; };
        if !(tab.url.starts_with("http://") || tab.url.starts_with("https://")) { return; }
        let Some(webview) = tab.webview.as_ref() else { return; };
        let resources = engine.url_cosmetic_resources(&tab.url);

        let mut css = String::new();
        for selector in resources.hide_selectors.iter() {
            if !selector.trim().is_empty() {
                css.push_str(selector);
                css.push_str("{display:none!important;}\n");
            }
        }
        // Keep pure CSS rules in a stylesheet; complex uBlock operators
        // are processed by a bounded page script below.
        // Parse each procedural action once. CSS-convertible rules stay in a
        // single stylesheet; only a capped set needs the heavier JS runner.
        let mut procedural_filters = Vec::with_capacity(24);
        for encoded in resources.procedural_actions.iter() {
            if let Ok(rule) = serde_json::from_str::<ProceduralOrActionFilter>(encoded) {
                if let Some((selector, style)) = rule.as_css() {
                    if !selector.trim().is_empty() && !style.trim().is_empty() {
                        css.push_str(&selector);
                        css.push('{');
                        css.push_str(&style);
                        css.push_str("}\n");
                    }
                } else if procedural_filters.len() < 24 {
                    procedural_filters.push(encoded.clone());
                }
            }
        }

        let css_json = serde_json::to_string(&css).unwrap_or_else(|_| "\"\"".to_string());
        let script = format!(
            r#"(() => {{
              const css = {css_json};
              const active = window.__rustvInitialAdblock !== false;
              let style = document.getElementById("rustv-easylist-cosmetic-style");
              if (!style) {{
                style = document.createElement("style");
                style.id = "rustv-easylist-cosmetic-style";
                (document.head || document.documentElement).appendChild(style);
              }}
              style.textContent = css;
              style.disabled = !active;
              if (!active || window.__rustvAdblockScannerStarted || !window.chrome || !window.chrome.webview) return;

              // Keep cosmetic scanning bounded on large dynamic pages.
              window.__rustvAdblockScannerStarted = true;
              // Keep generic DOM matching lightweight on low-power laptops.
              // Network rules and ordinary CSS cosmetics remain unaffected.
              // Keep the optional generic-selector scan deliberately small.
              // Network blocking and compiled CSS rules remain fully enabled.
              const MAX_NAMES = 500;
              const MAX_SCANNED_NODES = 600;
              const MAX_MESSAGES = 3;
              const MAX_MUTATION_NODES = 80;
              const seenClasses = new Set();
              const seenIds = new Set();
              const pendingClasses = new Set();
              const pendingIds = new Set();
              let flushTimer = 0;
              let sentMessages = 0;
              let scannedNodes = 0;
              let observedMutationNodes = 0;
              let observer = null;

              const collectElement = element => {{
                if (!element || element.nodeType !== 1 || seenClasses.size + seenIds.size >= MAX_NAMES) return;
                const rawClass = typeof element.className === "string"
                  ? element.className : (element.getAttribute && element.getAttribute("class")) || "";
                const names = rawClass.split(/\s+/);
                for (let i = 0; i < names.length && i < 8; i++) {{
                  const name = names[i];
                  if (name && name.length <= 100 && !seenClasses.has(name) && seenClasses.size + seenIds.size < MAX_NAMES) {{
                    seenClasses.add(name);
                    pendingClasses.add(name);
                  }}
                }}
                const id = element.id || "";
                if (id && id.length <= 120 && !seenIds.has(id) && seenClasses.size + seenIds.size < MAX_NAMES) {{
                  seenIds.add(id);
                  pendingIds.add(id);
                }}
              }};

              const collectTree = (node, limit) => {{
                if (!node || node.nodeType !== 1 || scannedNodes >= MAX_SCANNED_NODES) return 0;
                const walker = document.createTreeWalker(node, NodeFilter.SHOW_ELEMENT);
                let current = node;
                let visited = 0;
                const budget = Math.min(limit, MAX_SCANNED_NODES - scannedNodes);
                while (current && visited < budget && seenClasses.size + seenIds.size < MAX_NAMES) {{
                  collectElement(current);
                  visited++;
                  scannedNodes++;
                  current = walker.nextNode();
                }}
                return visited;
              }};

              const queueFlush = () => {{
                if (!flushTimer && (pendingClasses.size || pendingIds.size)) {{
                  // Yield to page rendering before asking the native filter engine
                  // to resolve generic selectors.
                  flushTimer = window.setTimeout(flush, 650);
                }}
              }};

              const flush = () => {{
                flushTimer = 0;
                if (sentMessages >= MAX_MESSAGES) {{
                  if (observer) observer.disconnect();
                  return;
                }}
                const classes = Array.from(pendingClasses).slice(0, 16);
                const ids = Array.from(pendingIds).slice(0, 16);
                for (const value of classes) pendingClasses.delete(value);
                for (const value of ids) pendingIds.delete(value);
                if (classes.length || ids.length) {{
                  try {{
                    window.chrome.webview.postMessage({{
                      type: "rustv-adblock-dom", classes, ids
                    }});
                    sentMessages++;
                  }} catch (_) {{}}
                }}
                if (pendingClasses.size || pendingIds.size) queueFlush();
              }};

              const root = document.documentElement;
              if (!root) return;
              // Start with a small sample rather than walking a large document
              // synchronously during navigation.
              const startInitialScan = () => {{
                collectTree(root, 120);
                queueFlush();
              }};
              if (typeof window.requestIdleCallback === "function") {{
                window.requestIdleCallback(startInitialScan, {{ timeout: 1200 }});
              }} else {{
                window.setTimeout(startInitialScan, 180);
              }}

              observer = new MutationObserver(records => {{
                let nodeBudget = 8;
                const recordLimit = Math.min(records.length, 4);
                for (let index = 0; index < recordLimit; index++) {{
                  if (nodeBudget <= 0 || scannedNodes >= MAX_SCANNED_NODES
                      || observedMutationNodes >= MAX_MUTATION_NODES) break;
                  const record = records[index];
                  for (const node of record.addedNodes) {{
                    if (nodeBudget <= 0 || observedMutationNodes >= MAX_MUTATION_NODES) break;
                    if (node && node.nodeType === 1) {{
                      const visited = collectTree(node, Math.min(6, nodeBudget));
                      const charged = Math.max(1, visited);
                      nodeBudget -= charged;
                      observedMutationNodes += charged;
                    }}
                  }}
                  if (seenClasses.size + seenIds.size >= MAX_NAMES || sentMessages >= MAX_MESSAGES) break;
                }}
                if (pendingClasses.size || pendingIds.size) queueFlush();
                if (seenClasses.size + seenIds.size >= MAX_NAMES
                    || scannedNodes >= MAX_SCANNED_NODES
                    || sentMessages >= MAX_MESSAGES
                    || observedMutationNodes >= MAX_MUTATION_NODES) {{
                  if (observer) observer.disconnect();
                }}
              }});
              // Avoid observing class/id attribute churn on modern dynamic sites.
              observer.observe(root, {{ childList: true, subtree: true }});
              window.__rustvAdblockObserver = observer;
            }})();"#
        );
        let handler = ExecuteScriptCompletedHandler::create(Box::new(|_error, _result| Ok(())));
        unsafe { let _ = webview.ExecuteScript(&HSTRING::from(script), &handler); }

        if !procedural_filters.is_empty() {
            let procedural_script = procedural_cosmetics_script(&procedural_filters);
            let handler = ExecuteScriptCompletedHandler::create(Box::new(|_error, _result| Ok(())));
            unsafe { let _ = webview.ExecuteScript(&HSTRING::from(procedural_script), &handler); }
        }

        // Resource-backed ##+js(...) filters are injected by adblock-rust here.
        if !resources.injected_script.trim().is_empty() {
            let injected = format!("try {{ {} }} catch (_) {{}}", resources.injected_script);
            let handler = ExecuteScriptCompletedHandler::create(Box::new(|_error, _result| Ok(())));
            unsafe { let _ = webview.ExecuteScript(&HSTRING::from(injected), &handler); }
        }
    }

    fn handle_adblock_dom_scan(&self, tab_id: usize, message: &str) {
        if !ADBLOCK_ENABLED.load(Ordering::Relaxed) { return; }
        let Some(engine) = ADBLOCK_ENGINE.get() else { return; };
        let Some(tab) = self.tabs.iter().find(|tab| tab.id == tab_id) else { return; };
        if !(tab.url.starts_with("http://") || tab.url.starts_with("https://")) { return; }
        let Some(webview) = tab.webview.as_ref() else { return; };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(message) else { return; };
        if value.get("type").and_then(|v| v.as_str()) != Some("rustv-adblock-dom") { return; }

        let read_names = |key: &str, max_len: usize| -> Vec<String> {
            value.get(key).and_then(|v| v.as_array()).map(|items| {
                items.iter().take(40).filter_map(|item| {
                    let name = item.as_str()?.trim();
                    if name.is_empty() || name.len() > max_len { return None; }
                    Some(name.to_string())
                }).collect()
            }).unwrap_or_default()
        };
        let classes = read_names("classes", 100);
        let ids = read_names("ids", 120);
        if classes.is_empty() && ids.is_empty() { return; }

        let resources = engine.url_cosmetic_resources(&tab.url);
        let selectors = engine.hidden_class_id_selectors(
            classes.iter(),
            ids.iter(),
            &resources.exceptions,
        );
        if selectors.is_empty() { return; }

        let selectors_json = serde_json::to_string(&selectors)
            .unwrap_or_else(|_| "[]".to_string());
        let script = format!(
            r#"(() => {{
              const selectors = {selectors_json};
              if (!Array.isArray(selectors) || !selectors.length) return;
              let style = document.getElementById("rustv-generic-cosmetic-style");
              if (!style) {{
                style = document.createElement("style");
                style.id = "rustv-generic-cosmetic-style";
                (document.head || document.documentElement).appendChild(style);
              }}
              const applied = window.__rustvAppliedGenericRules || (window.__rustvAppliedGenericRules = new Set());
              let additions = "";
              for (const selector of selectors) {{
                if (typeof selector !== "string" || !selector || selector.length > 1800 || applied.has(selector)) continue;
                applied.add(selector);
                additions += selector + "{{display:none!important}}\n";
              }}
              if (additions) style.appendChild(document.createTextNode(additions));
            }})();"#
        );
        let handler = ExecuteScriptCompletedHandler::create(Box::new(|_error, _result| Ok(())));
        unsafe { let _ = webview.ExecuteScript(&HSTRING::from(script), &handler); }
    }

    fn save_site_widget_tasks(&mut self, message: &str) {
        let outer: serde_json::Value = match serde_json::from_str(message) {
            Ok(value) => value,
            Err(_) => return,
        };
        if outer.get("type").and_then(|value| value.as_str()) != Some("rustv-site-widget-tasks") {
            return;
        }
        let Some(tasks) = outer.get("payload").and_then(|value| value.get("tasks")).and_then(|value| value.as_array()) else {
            return;
        };
        if tasks.len() > 40 { return; }
        let mut settings = load_newtab_settings();
        settings["tasks"] = serde_json::Value::Array(tasks.iter().take(40).filter_map(|item| {
            let text = item.get("text").and_then(|value| value.as_str())?.trim();
            if text.is_empty() { return None; }
            let text: String = text.chars().take(140).collect();
            Some(serde_json::json!({
                "text": text,
                "done": item.get("done").and_then(|value| value.as_bool()).unwrap_or(false)
            }))
        }).collect());
        let clean = sanitize_newtab_settings(&settings);
        let path = settings_path().with_file_name("newtab-settings.json");
        if let Some(parent) = path.parent() {
            if fs::create_dir_all(parent).is_err() { return; }
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(&clean) {
            let _ = fs::write(path, bytes);
        }
    }

    fn save_site_widget_order(&mut self, message: &str) {
        let outer: serde_json::Value = match serde_json::from_str(message) {
            Ok(value) => value,
            Err(_) => return,
        };
        if outer.get("type").and_then(|value| value.as_str()) != Some("rustv-site-widget-order") {
            return;
        }
        let Some(items) = outer.get("payload").and_then(|value| value.get("order")).and_then(|value| value.as_array()) else {
            return;
        };
        let mut settings = load_newtab_settings();
        let mut order = Vec::new();
        for item in items.iter().take(6) {
            let Some(name) = item.as_str() else { continue; };
            if ["clock", "weather", "photo", "todo", "timer", "links"].contains(&name)
                && !order.iter().any(|saved| saved == name) {
                order.push(name.to_string());
            }
        }
        settings["widgetOrder"] = serde_json::json!(order);
        let clean = sanitize_newtab_settings(&settings);
        let path = settings_path().with_file_name("newtab-settings.json");
        if let Some(parent) = path.parent() {
            if fs::create_dir_all(parent).is_err() { return; }
        }
        if let Ok(bytes) = serde_json::to_vec_pretty(&clean) {
            let _ = fs::write(path, bytes);
        }
    }

    fn reset_appearance(&mut self) {
        // Reset only presentation-related new-tab settings. Keep search, AI,
        // ad blocking, weather preferences, tasks, and personal links intact.
        let defaults = default_newtab_settings();
        let mut settings = load_newtab_settings();
        if let Some(object) = settings.as_object_mut() {
            object.insert("settingsVersion".to_string(), serde_json::json!(9));
            object.insert("widgets".to_string(), defaults["widgets"].clone());
            object.insert("widgetSizes".to_string(), defaults["widgetSizes"].clone());
            object.insert("iconSize".to_string(), defaults["iconSize"].clone());
            object.insert("iconImage".to_string(), serde_json::json!(""));
            object.insert("photoImage".to_string(), serde_json::json!(""));
            object.insert("siteWidgetsEnabled".to_string(), defaults["siteWidgetsEnabled"].clone());
            object.insert("siteWidgetPosition".to_string(), defaults["siteWidgetPosition"].clone());
            // Keep the user's weather-effect choices when resetting visual layout.
            object.insert("widgetOrder".to_string(), serde_json::json!([]));
        }
        let clean = sanitize_newtab_settings(&settings);
        let path = settings_path().with_file_name("newtab-settings.json");
        if let Some(parent) = path.parent() {
            if let Err(error) = fs::create_dir_all(parent) {
                self.show_error(&format!("Не удалось создать папку настроек: {error}"));
                return;
            }
        }
        let bytes = match serde_json::to_vec_pretty(&clean) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.show_error(&format!("Не удалось подготовить оформление к сбросу: {error}"));
                return;
            }
        };
        if let Err(error) = fs::write(&path, bytes) {
            self.show_error(&format!("Не удалось сохранить сброшенное оформление: {error}"));
            return;
        }
        update_site_widgets_toolbar_button(&clean);
        WEATHER_EFFECT_MODE.with(|mode| mode.set(weather_effect_mode(&clean)));
        WEATHER_EFFECT_MENUS.with(|enabled| enabled.set(weather_effect_menus_enabled(&clean)));
        self.refresh_weather_effect_timer();
        self.invalidate_chrome();

        let icon_path = settings_path().with_file_name("custom-window-icon.ico");
        if let Err(error) = fs::remove_file(&icon_path) {
            if error.kind() != std::io::ErrorKind::NotFound {
                self.show_error(&format!("Не удалось удалить пользовательский значок окна: {error}"));
                return;
            }
        }
        apply_custom_window_icon(self.hwnd, &clean);

        let tab_ids: Vec<usize> = self.tabs.iter().map(|tab| tab.id).collect();
        for id in &tab_ids {
            self.apply_site_widgets_to_tab(*id);
        }

        let document = self.new_tab_document();
        for tab in self.tabs.iter().filter(|tab| {
            tab.is_newtab
                || tab.url.eq_ignore_ascii_case("rustv://newtab")
                || tab.url.eq_ignore_ascii_case("about:blank")
        }) {
            if let Some(webview) = tab.webview.as_ref() {
                unsafe { let _ = webview.NavigateToString(&HSTRING::from(document.clone())); }
            }
        }
        self.invalidate();
    }

    fn save_newtab_settings(&mut self, tab_id: usize, message: &str) {
        let Some(index) = self.tab_index(tab_id) else { return; };
        let is_builtin_newtab = self.tabs[index].is_newtab
            || self.tabs[index].url.eq_ignore_ascii_case("rustv://newtab")
            || self.tabs[index].url.to_ascii_lowercase().starts_with("about:blank");
        if !is_builtin_newtab { return; }
        let feedback = self.tabs[index].webview.clone();
        self.persist_newtab_settings(message, feedback);
    }

    fn save_personalization_settings(&mut self, message: &str, feedback: &ICoreWebView2) {
        self.persist_newtab_settings(message, Some(feedback.clone()));
    }

    fn persist_newtab_settings(&mut self, message: &str, feedback: Option<ICoreWebView2>) {
        let outer: serde_json::Value = match serde_json::from_str(message) {
            Ok(value) => value,
            Err(_) => return,
        };
        if outer.get("type").and_then(|value| value.as_str()) != Some("rustv-settings") {
            return;
        }
        let Some(value) = outer.get("payload") else { return; };
        let clean = sanitize_newtab_settings(value);
        let path = settings_path().with_file_name("newtab-settings.json");
        if let Some(parent) = path.parent() {
            if let Err(error) = fs::create_dir_all(parent) {
                self.show_error(&format!("Не удалось создать папку настроек: {error}"));
                return;
            }
        }
        let serialized = match serde_json::to_vec_pretty(&clean) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.show_error(&format!("Не удалось подготовить настройки: {error}"));
                return;
            }
        };
        if let Err(error) = fs::write(&path, serialized) {
            self.show_error(&format!("Не удалось сохранить персонализацию: {error}"));
            return;
        }
        update_site_widgets_toolbar_button(&clean);
        WEATHER_EFFECT_MODE.with(|mode| mode.set(weather_effect_mode(&clean)));
        WEATHER_EFFECT_MENUS.with(|enabled| enabled.set(weather_effect_menus_enabled(&clean)));
        self.refresh_weather_effect_timer();
        self.invalidate_chrome();

        if let Some(ai) = value.get("ai").and_then(|item| item.as_str()).filter(|ai| is_supported_ai_provider(ai)) {
            let ai_path = settings_path().with_file_name("ai-provider.txt");
            if let Err(error) = fs::write(ai_path, ai) {
                self.show_error(&format!("Не удалось сохранить ИИ-помощника: {error}"));
                return;
            }
        }

        let adblock = clean.get("adblockEnabled").and_then(|item| item.as_bool()).unwrap_or(true);
        ADBLOCK_ENABLED.store(adblock, Ordering::Relaxed);
        if adblock {
            let engine_is_ready = ADBLOCK_ENGINE.get().is_some();
            initialize_adblock_engine_async();
            if !engine_is_ready {
                unsafe {
                    let _ = SetTimer(Some(self.hwnd), TIMER_ADBLOCK_READY, 350, None);
                }
            }
        } else {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_ADBLOCK_READY);
            }
        }
        apply_custom_window_icon(self.hwnd, &clean);
        let delay = clean.get("scrollbarDelay").and_then(|item| item.as_u64()).unwrap_or(2).clamp(1, 5) as u32;
        for tab in &self.tabs {
            if let Some(webview) = tab.webview.as_ref() {
                inject_browser_ui_script(webview, delay, adblock);
            }
        }
        let tab_ids: Vec<usize> = self.tabs.iter().map(|tab| tab.id).collect();
        for id in &tab_ids {
            self.apply_ad_cosmetics_to_tab(*id);
        }
        for id in tab_ids { self.apply_site_widgets_to_tab(id); }

        if let Some(webview) = feedback {
            let handler = ExecuteScriptCompletedHandler::create(Box::new(|_error, _result| Ok(())));
            unsafe {
                let _ = webview.ExecuteScript(
                    &HSTRING::from("if(window.__rustvSettingsSaved)window.__rustvSettingsSaved();"),
                    &handler,
                );
            }
        }
    }

    fn record_history(&self, url: &str, title: &str) {
        if url.is_empty() || url == "about:blank" || url.starts_with("rustv://") {
            return;
        }
        let safe_title = title.replace('\r', " ").replace('\n', " ").replace('\t', " ");
        let safe_url = url.replace('\r', "").replace('\n', "").replace('\t', "");
        let timestamp = local_timestamp();
        let minute = timestamp.chars().take(16).collect::<String>();
        let duplicate = LAST_HISTORY_RECORD.with(|last| {
            last.borrow().as_ref()
                .map(|(previous_url, previous_minute)| previous_url == &safe_url && previous_minute == &minute)
                .unwrap_or(false)
        });
        if duplicate { return; }

        let line = format!("{}\t{}\t{}\n", safe_title, safe_url, timestamp);
        let path = settings_path().with_file_name("history.txt");
        if let Some(parent) = path.parent() {
            if fs::create_dir_all(parent).is_err() { return; }
        }
        let written = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut file| std::io::Write::write_all(&mut file, line.as_bytes()))
            .is_ok();
        if written {
            LAST_HISTORY_RECORD.with(|last| {
                *last.borrow_mut() = Some((safe_url, minute));
            });
        }
    }

    fn refresh_address(&self) {
        if let Some(tab) = self.tabs.get(self.active) {
            let value = if tab.is_newtab {
                ""
            } else if tab.url == "rustv://passwords" {
                "Менеджер паролей"
            } else {
                tab.url.as_str()
            };
            unsafe {
                let _ = SetWindowTextW(self.address, &HSTRING::from(value));
            }
        }
    }

    fn activate_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.active = index;
        self.refresh_address();
        let caption = format!("{} — RustV Browser v{}", self.tabs[index].title, APP_VERSION);
        unsafe {
            let _ = SetWindowTextW(self.hwnd, &HSTRING::from(caption));
        }
        self.layout();
        self.invalidate();
    }

    fn reorder_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to { return; }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);

        if self.active == from {
            self.active = to;
        } else if from < self.active && to >= self.active {
            self.active -= 1;
        } else if from > self.active && to <= self.active {
            self.active += 1;
        }
        self.layout();
        self.invalidate();
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }

        if self.tabs.len() == 1 {
            // Closing the final tab closes the browser window, like Firefox.
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
            return;
        }

        let removed = self.tabs.remove(index);
        if let Some(controller) = removed.controller {
            unsafe {
                let _ = controller.Close();
            }
        }

        if self.active > index {
            self.active -= 1;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }

        self.refresh_address();
        if let Some(tab) = self.tabs.get(self.active) {
            let caption = format!("{} — RustV Browser", tab.title);
            unsafe {
                let _ = SetWindowTextW(self.hwnd, &HSTRING::from(caption));
            }
        }
        self.layout();
        self.invalidate();
    }

    fn navigate_from_address(&mut self) {
        let text = read_control_text(self.address);
        let url = normalize_address(&text, self.search_provider);
        if !url.is_empty() {
            self.navigate_to_url(url);
        }
    }

    fn navigate_tab_from_newtab(&mut self, tab_id: usize, message: &str) {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(message) else { return; };
        if value.get("type").and_then(|item| item.as_str()) != Some("rustv-navigate") { return; }
        let Some(raw_url) = value.get("url").and_then(|item| item.as_str()) else { return; };
        let Ok(parsed) = Url::parse(raw_url) else { return; };
        if !matches!(parsed.scheme(), "http" | "https") { return; }
        let url = parsed.to_string();
        let Some(index) = self.tab_index(tab_id) else { return; };
        if !self.tabs[index].is_newtab { return; }
        self.tabs[index].url = url.clone();
        self.tabs[index].is_newtab = false;
        if let Some(webview) = self.tabs[index].webview.clone() {
            unsafe { let _ = webview.Navigate(&HSTRING::from(url)); }
        }
        if index == self.active {
            self.refresh_address();
            self.invalidate();
        }
    }

    fn navigate_to_url(&mut self, url: String) {
        let Some(tab) = self.tabs.get_mut(self.active) else { return; };
        tab.url = url.clone();
        tab.is_newtab = false;
        if let Some(webview) = tab.webview.clone() {
            if url == "rustv://passwords" {
                match Self::password_manager_document() {
                    Ok(html) => unsafe { let _ = webview.NavigateToString(&HSTRING::from(html)); },
                    Err(error) => self.show_error(&format!("Не удалось открыть менеджер паролей:\n{error}")),
                }
            } else {
                unsafe { let _ = webview.Navigate(&HSTRING::from(url)); }
            }
        }
        self.refresh_address();
        self.invalidate();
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

    fn navigate_home(&mut self) {
        let home = self.search_provider.home().to_string();
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.url = home.clone();
            tab.is_newtab = false;
        }
        if let Some(webview) = self.tabs.get(self.active).and_then(|tab| tab.webview.clone()) {
            unsafe {
                let _ = webview.Navigate(&HSTRING::from(home));
            }
        }
    }

    fn change_search_provider(&mut self, _x: i32, _y: i32) {
        let entries = [
            ("Google", "google"),
            ("DuckDuckGo", "duckduckgo"),
            ("Duck.com", "duck"),
            ("YouTube", "youtube"),
            ("Wikipedia", "wikipedia"),
        ].iter().map(|(label, key)| (label.to_string(), key.to_string())).collect();
        self.show_saved_pages_popup("Поисковая система", entries, 9);
    }

    fn select_search_provider(&mut self, key: &str) {
        let provider = SearchProvider::from_saved(key);
        self.search_provider = provider;
        let path = settings_path();
        if let Some(parent) = path.parent() { let _ = fs::create_dir_all(parent); }
        if let Err(error) = fs::write(path, provider.key()) {
            self.show_error(&format!("Не удалось сохранить поисковую систему: {error}"));
            return;
        }
        let document = self.new_tab_document();
        for tab in self.tabs.iter().filter(|tab| tab.is_newtab) {
            if let Some(webview) = tab.webview.as_ref() {
                unsafe { let _ = webview.NavigateToString(&HSTRING::from(document.clone())); }
            }
        }
        self.invalidate();
    }

    fn on_sidebar_item_click(&mut self, local_y: i32) {
        let panel_height = (self.client_height() - WEB_TOP).max(1);
        if (panel_height - 112..=panel_height - 66).contains(&local_y) {
            self.open_personalization_page();
            return;
        }
        if local_y >= panel_height - 58 && local_y <= panel_height - 12 {
            self.open_sidebar_settings();
            return;
        }

        let parent_y = local_y + WEB_TOP;
        let preferences = load_sidebar_preferences();
        for (item, top) in sidebar_item_rows(&preferences) {
            if (top..top + 48).contains(&parent_y) {
                match item {
                    0 => self.open_bookmarks(),
                    1 => self.open_history(),
                    2 => self.open_selected_ai(),
                    3 => self.open_password_manager(),
                    _ => {}
                }
                return;
            }
        }
    }

    fn on_mouse_up(&mut self, x: i32, y: i32) {
        let width = self.client_width();

        let sidebar_left = SIDEBAR_X.with(|value| value.get());
        if SIDEBAR_VISIBLE.with(|value| value.get())
            && y >= WEB_TOP
            && x >= sidebar_left
            && x < sidebar_left + SIDEBAR_WIDTH {
            let panel_height = self.client_height();
            if (panel_height - 112..=panel_height - 66).contains(&y) {
                self.open_personalization_page();
                return;
            }
            if y >= panel_height - 58 && y <= panel_height - 8 {
                self.open_sidebar_settings();
                return;
            }
            let preferences = load_sidebar_preferences();
            for (item, top) in sidebar_item_rows(&preferences) {
                if (top..top + 48).contains(&y) {
                    match item {
                        0 => self.open_bookmarks(),
                        1 => self.open_history(),
                        2 => self.open_selected_ai(),
                        3 => self.open_password_manager(),
                        4 => {},
                        _ => {}
                    }
                    return;
                }
            }
            // The sidebar owns its whole hit area. Empty space must not pass
            // clicks through to the WebView or to another item behind a popup.
            return;
        }

        if (0..TITLEBAR_HEIGHT).contains(&y) {
            // Custom caption controls occupy the last three button widths.
            if x >= width - WINDOW_BUTTON_WIDTH {
                unsafe { let _ = DestroyWindow(self.hwnd); }
                return;
            }
            if x >= width - WINDOW_BUTTON_WIDTH * 2 {
                unsafe {
                    let command = if IsZoomed(self.hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE };
                    let _ = ShowWindow(self.hwnd, command);
                }
                return;
            }
            if x >= width - WINDOW_BUTTON_WIDTH * 3 {
                unsafe { let _ = ShowWindow(self.hwnd, SW_MINIMIZE); }
                return;
            }

            let tab_width = tab_width_for(width, self.tabs.len());
            let step = tab_width + 4;
            let plus_x = 12 + self.tabs.len() as i32 * step;
            if x >= plus_x && x <= plus_x + 34 {
                self.add_tab(None);
                return;
            }

            for index in 0..self.tabs.len() {
                let left = 12 + index as i32 * step;
                let right = left + tab_width;
                if x >= left && x <= right {
                    if x >= right - 30 {
                        self.close_tab(index);
                    } else {
                        self.activate_tab(index);
                    }
                    return;
                }
            }
        }

        if (TOOLBAR_TOP..=TOOLBAR_TOP + TOOLBAR_HEIGHT).contains(&y) {
            if (10..44).contains(&x) {
                self.toggle_sidebar();
            } else if (48..82).contains(&x) {
                self.navigate_back();
            } else if (84..118).contains(&x) {
                self.navigate_forward();
            } else if (120..154).contains(&x) {
                self.reload();
            } else {
                let address_right = width - 300;
                if x >= address_right - 94 && x <= address_right {
                    self.change_search_provider(x, y);
                } else if x >= 170 && x < address_right - 96 {
                    self.focus_address_select_all();
                } else if x >= width - 282 && x < width - 238 {
                    self.open_downloads();
                } else if x >= width - 236 && x < width - 192 {
                    self.translate_current_page();
                } else if x >= width - 192 && x < width - 148 {
                    self.toggle_bookmark();
                } else if x >= width - 148 && x < width - 104
                    && SITE_WIDGETS_TOOLBAR_BUTTON.load(Ordering::Relaxed) {
                    self.toggle_site_widgets();
                } else if (46..=78).contains(&y) && x >= width - 43 && x < width - 11 {
                    self.show_app_menu(x, y);
                }
            }
        }
    }

    fn open_personalization_page(&mut self) {
        self.open_personalization_overlay();
    }

    fn open_sidebar_settings(&self) {
        let labels = [
            (0usize, "Закладки"),
            (1usize, "История"),
            (2usize, "ИИ-помощник"),
            (3usize, "Менеджер паролей"),
        ];
        let items = labels.iter()
            .map(|(index, label)| ((*label).to_string(), index.to_string()))
            .collect();
        self.show_saved_pages_popup("Настройки боковой панели", items, 4);
    }

    fn toggle_sidebar_preference(&mut self, index: usize) {
        if index >= 4 { return; }
        let mut preferences = load_sidebar_preferences();
        preferences[index] = !preferences[index];
        if let Err(error) = save_sidebar_preferences(&preferences) {
            self.show_error(&format!("Не удалось сохранить настройки боковой панели:\n{error}"));
            return;
        }
        self.invalidate_sidebar();
    }

    fn open_personalization(&mut self) {
        let current = load_ai_provider();
        let providers = [
            ("ChatGPT", "chatgpt"),
            ("Claude", "claude"),
            ("Google Gemini", "gemini"),
            ("Microsoft Copilot", "copilot"),
            ("Perplexity", "perplexity"),
            ("DeepSeek", "deepseek"),
        ];
        let items = providers.iter()
            .map(|(label, key)| (label.to_string(), key.to_string()))
            .collect();
        SAVED_PAGE_EMPTY_MESSAGE.with(|value| value.borrow_mut().clear());
        self.show_saved_pages_popup(
            &format!("Персонализация · ИИ по умолчанию ({})", ai_provider_label(&current)),
            items,
            8,
        );
    }

    fn select_ai_provider(&mut self, provider: &str) {
        if !is_supported_ai_provider(provider) {
            return;
        }
        let path = settings_path().with_file_name("ai-provider.txt");
        if let Some(parent) = path.parent() {
            if let Err(error) = fs::create_dir_all(parent) {
                self.show_error(&format!("Не удалось создать папку настроек:\n{error}"));
                return;
            }
        }
        if let Err(error) = fs::write(path, provider) {
            self.show_error(&format!("Не удалось сохранить персонализацию:\n{error}"));
        }
    }

    fn open_selected_ai(&mut self) {
        let existing_is_visible = self.ai_panel.as_ref()
            .map(|panel| unsafe { IsWindowVisible(panel.hwnd).as_bool() })
            .unwrap_or(false);
        if existing_is_visible {
            self.hide_ai_panel();
            self.invalidate();
            return;
        }

        self.hide_personalization_panel();
        self.close_sidebar_animated();
        if let Some(panel) = self.ai_panel.as_ref() {
            unsafe {
                let _ = ShowWindow(panel.hwnd, SW_SHOWNA);
                if let Some(controller) = panel.controller.as_ref() {
                    let _ = controller.SetIsVisible(true);
                }
            }
            self.layout();
            self.invalidate();
            return;
        }

        let provider = load_ai_provider();
        let url = ai_provider_url(&provider).to_string();
        let label = ai_provider_label(&provider);
        let panel_height = (self.client_height() - WEB_TOP).max(1);
        let popup = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                &HSTRING::from("RustV AI Panel"),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                AI_PANEL_WIDTH,
                panel_height,
                Some(self.hwnd),
                None,
                Some(self.instance),
                None,
            )
        };
        let Ok(popup) = popup else {
            self.show_error("Не удалось создать панель ИИ-помощника.");
            return;
        };

        // Use a real child hit target for the close control; drawing an X into
        // the parent window alone was unreliable alongside the hosted WebView.
        let close_button = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                &HSTRING::from(""),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0x0101), // SS_CENTER | SS_NOTIFY
                AI_PANEL_WIDTH - 46,
                5,
                40,
                34,
                Some(popup),
                Some(HMENU(6220usize as *mut core::ffi::c_void)),
                Some(self.instance),
                None,
            )
        };
        let Ok(close_button) = close_button else {
            unsafe { let _ = DestroyWindow(popup); }
            self.show_error("Не удалось создать кнопку закрытия ИИ-помощника.");
            return;
        };
        unsafe {
            let _ = SetWindowSubclass(
                close_button,
                Some(ai_close_button_proc),
                AI_CLOSE_BUTTON_SUBCLASS_ID,
                popup.0 as usize,
            );
        }

        self.ai_panel = Some(AiPanel {
            hwnd: popup,
            close_button,
            controller: None,
            provider_label: label,
        });
        // The owned panel floats above the site. The sidebar is already
        // closing through its normal eased animation.
        unsafe {
            let _ = SetWindowSubclass(
                popup,
                Some(ai_panel_popup_proc),
                AI_PANEL_SUBCLASS_ID,
                self.hwnd.0 as usize,
            );
            let _ = ShowWindow(popup, SW_SHOWNA);
        }
        self.layout();

        let environment = self.environment.clone();
        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |status, controller| {
                let result = match (status, controller) {
                    (Ok(()), Some(controller)) => match unsafe { controller.CoreWebView2() } {
                        Ok(webview) => Ok((controller, webview)),
                        Err(error) => Err(format!("Не удалось получить WebView2 для ИИ-панели: {error}")),
                    },
                    (Err(error), _) => Err(format!("Не удалось создать ИИ-панель: {error}")),
                    _ => Err("WebView2 не вернул контроллер ИИ-панели.".to_string()),
                };
                with_app(|app| app.complete_ai_panel(popup, url, result));
                Ok(())
            },
        ));
        if let Err(error) = unsafe { environment.CreateCoreWebView2Controller(popup, &handler) } {
            let _ = unsafe { DestroyWindow(popup) };
            self.ai_panel = None;
            self.show_error(&format!("Не удалось запустить ИИ-помощника: {error}"));
        }
    }

    fn complete_ai_panel(
        &mut self,
        hwnd: HWND,
        url: String,
        result: Result<(ICoreWebView2Controller, ICoreWebView2), String>,
    ) {
        if self.ai_panel.as_ref().map(|panel| panel.hwnd) != Some(hwnd) {
            return;
        }
        let (controller, webview) = match result {
            Ok(value) => value,
            Err(error) => {
                self.show_error(&error);
                return;
            }
        };
        if let Ok(controller4) = controller.cast::<ICoreWebView2Controller4>() {
            unsafe { let _ = controller4.SetAllowExternalDrop(true); }
        }
        if let Ok(controller2) = controller.cast::<ICoreWebView2Controller2>() {
            unsafe {
                let _ = controller2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                    A: 255, R: 23, G: 25, B: 31,
                });
            }
        }
        apply_webview_privacy(&webview);
        let mut rect = RECT::default();
        unsafe { let _ = GetClientRect(hwnd, &mut rect); }
        unsafe {
            let _ = controller.SetBounds(RECT {
                left: 0,
                top: AI_PANEL_HEADER_HEIGHT,
                right: rect.right,
                bottom: rect.bottom,
            });
            let _ = controller.SetIsVisible(true);
            let _ = webview.Navigate(&HSTRING::from(url));
        }
        if let Some(panel) = self.ai_panel.as_mut() {
            panel.controller = Some(controller);
        }
    }

    fn resize_ai_panel(&self, hwnd: HWND) {
        let Some(panel) = self.ai_panel.as_ref().filter(|panel| panel.hwnd == hwnd) else { return; };
        let Some(controller) = panel.controller.as_ref() else { return; };
        let mut rect = RECT::default();
        unsafe { let _ = GetClientRect(hwnd, &mut rect); }
        unsafe {
            let _ = controller.SetBounds(RECT {
                left: 0,
                top: AI_PANEL_HEADER_HEIGHT,
                right: rect.right,
                bottom: rect.bottom,
            });
            let _ = SetWindowPos(
                panel.close_button,
                None,
                rect.right - 46,
                5,
                40,
                34,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    fn open_personalization_overlay(&mut self) {
        self.hide_ai_panel();
        self.close_sidebar_animated();

        if let Some(panel) = self.personalization_panel.as_ref() {
            unsafe {
                let (x, y, width, height) = self.personalization_panel_bounds();
                let _ = SetWindowPos(
                    panel.hwnd,
                    Some(HWND_TOP),
                    x, y, width, height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                if let Some(controller) = panel.controller.as_ref() {
                    let _ = controller.SetIsVisible(true);
                }
                let _ = ShowWindow(panel.hwnd, SW_SHOWNA);
            }
            return;
        }

        let (x, y, width, height) = self.personalization_panel_bounds();
        let popup = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                &HSTRING::from("RustV Browser — Персонализация"),
                WS_POPUP | WS_CLIPCHILDREN,
                x,
                y,
                width,
                height,
                Some(self.hwnd),
                None,
                Some(self.instance),
                None,
            )
        };
        let Ok(popup) = popup else {
            self.show_error("Не удалось открыть персонализацию поверх сайта.");
            return;
        };
        self.personalization_panel = Some(PersonalizationPanel {
            hwnd: popup,
            controller: None,
        });
        unsafe {
            let _ = ShowWindow(popup, SW_SHOWNA);
            let _ = SetWindowPos(
                popup,
                Some(HWND_TOP),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }

        let environment = self.environment.clone();
        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |status, controller| {
                let result = match (status, controller) {
                    (Ok(()), Some(controller)) => match unsafe { controller.CoreWebView2() } {
                        Ok(webview) => Ok((controller, webview)),
                        Err(error) => Err(format!("Не удалось получить WebView2 персонализации: {error}")),
                    },
                    (Err(error), _) => Err(format!("Не удалось создать окно персонализации: {error}")),
                    _ => Err("WebView2 не вернул контроллер персонализации.".to_string()),
                };
                with_app(|app| app.complete_personalization_panel(popup, result));
                Ok(())
            },
        ));
        if let Err(error) = unsafe { environment.CreateCoreWebView2Controller(popup, &handler) } {
            unsafe { let _ = DestroyWindow(popup); }
            self.personalization_panel = None;
            self.show_error(&format!("Не удалось запустить персонализацию: {error}"));
        }
    }

    fn personalization_panel_bounds(&self) -> (i32, i32, i32, i32) {
        let client_width = self.client_width().max(600);
        let client_height = self.client_height().max(WEB_TOP + 500);
        let width = client_width.min(760).max(600);
        let available_height = (client_height - WEB_TOP - 32).max(500);
        let height = available_height.min(760).max(500);
        let local_x = (client_width - width) / 2;
        let local_y = WEB_TOP + ((client_height - WEB_TOP - height) / 2).max(12);
        let mut origin = POINT { x: 0, y: 0 };
        unsafe { let _ = ClientToScreen(self.hwnd, &mut origin); }
        (origin.x + local_x, origin.y + local_y, width, height)
    }

    fn position_personalization_panel(&self) {
        let Some(panel) = self.personalization_panel.as_ref() else { return; };
        if !unsafe { IsWindowVisible(panel.hwnd).as_bool() } { return; }
        let (x, y, width, height) = self.personalization_panel_bounds();
        let rect = RECT { left: 0, top: 0, right: width, bottom: height };
        unsafe {
            let _ = SetWindowPos(
                panel.hwnd,
                Some(HWND_TOP),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            if let Some(controller) = panel.controller.as_ref() {
                let _ = controller.SetBounds(rect);
                let _ = controller.SetIsVisible(true);
            }
        }
    }

    fn hide_personalization_panel(&mut self) {
        if let Some(panel) = self.personalization_panel.as_ref() {
            unsafe {
                if let Some(controller) = panel.controller.as_ref() {
                    let _ = controller.SetIsVisible(false);
                }
                let _ = ShowWindow(panel.hwnd, SW_HIDE);
            }
        }
    }

    fn complete_personalization_panel(
        &mut self,
        hwnd: HWND,
        result: Result<(ICoreWebView2Controller, ICoreWebView2), String>,
    ) {
        if self.personalization_panel.as_ref().map(|panel| panel.hwnd) != Some(hwnd) {
            return;
        }
        let (controller, webview) = match result {
            Ok(value) => value,
            Err(error) => {
                self.show_error(&error);
                self.hide_personalization_panel();
                return;
            }
        };
        if let Ok(controller2) = controller.cast::<ICoreWebView2Controller2>() {
            unsafe {
                let _ = controller2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                    A: 255, R: 35, G: 37, B: 46,
                });
            }
        }
        apply_webview_privacy(&webview);
        inject_browser_ui_script(&webview, scrollbar_hide_delay(), load_adblock_setting());
        let mut rect = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rect);
            let _ = controller.SetBounds(rect);
            let _ = controller.SetIsVisible(true);
        }

        let feedback_webview = webview.clone();
        let message_handler = WebMessageReceivedEventHandler::create(Box::new(
            move |_sender, args| {
                if let Some(args) = args {
                    let mut raw = PWSTR::null();
                    if unsafe { args.WebMessageAsJson(&mut raw) }.is_ok() {
                        let message = unsafe { take_wide_string(raw) };
                        if message.len() <= 1_250 * 1024 {
                            let message_type = serde_json::from_str::<serde_json::Value>(&message)
                                .ok()
                                .and_then(|value| value.get("type").and_then(|kind| kind.as_str()).map(str::to_string))
                                .unwrap_or_default();
                            with_app(|app| match message_type.as_str() {
                                "rustv-settings" => app.save_personalization_settings(&message, &feedback_webview),
                                "rustv-weather-effect" => app.update_weather_effect_from_message(&message),
                                "rustv-reset-appearance" => {
                                    app.reset_appearance();
                                    unsafe {
                                        let document = app.personalization_document();
                                        let _ = feedback_webview.NavigateToString(&HSTRING::from(document));
                                    }
                                }
                                "rustv-personalization-close" => app.hide_personalization_panel(),
                                _ => {}
                            });
                        }
                    }
                }
                Ok(())
            },
        ));
        let mut token = 0i64;
        unsafe {
            // Register before navigation so the first close/save message from
            // the modal cannot race the WebView event registration.
            let _ = webview.add_WebMessageReceived(&message_handler, &mut token);
            let document = self.personalization_document();
            let _ = webview.NavigateToString(&HSTRING::from(document));
        }

        if let Some(panel) = self.personalization_panel.as_mut() {
            panel.controller = Some(controller);
        }
    }

    fn translate_current_page(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else { return; };
        match Url::parse(&tab.url) {
            Ok(url) if matches!(url.scheme(), "http" | "https") => {}
            _ => {
                self.show_info("Открой страницу сайта, затем нажми кнопку перевода.");
                return;
            }
        }
        self.show_saved_pages_popup(
            "Перевод страницы",
            vec![
                ("Перевести на русский".to_string(), "translate-ru".to_string()),
                ("Показать оригинал".to_string(), "restore".to_string()),
            ],
            5,
        );
    }

    fn translate_page_to_russian(&self) {
        const SCRIPT: &str = r##"(() => {
          const showStatus = (message, done = false) => {
            let panel = document.getElementById("rustv-translate-status");
            if (!panel) {
              panel = document.createElement("div");
              panel.id = "rustv-translate-status";
              Object.assign(panel.style, {
                position:"fixed", zIndex:"2147483647", top:"16px", right:"16px",
                maxWidth:"330px", padding:"11px 15px", borderRadius:"12px",
                background:"#242833", color:"#f1f3f8", border:"1px solid #596579",
                boxShadow:"0 10px 34px #0008", font:"13px Segoe UI,Arial,sans-serif"
              });
              document.documentElement.appendChild(panel);
            }
            panel.textContent = message;
            if (done) setTimeout(() => panel.remove(), 5000);
          };

          if (window.__rustvOriginalTexts) {
            for (const item of window.__rustvOriginalTexts) {
              if (item.node && item.node.isConnected) item.node.nodeValue = item.original;
            }
          }

          const walker = document.createTreeWalker(
            document.body || document.documentElement,
            NodeFilter.SHOW_TEXT
          );
          const nodes = [];
          while (walker.nextNode() && nodes.length < 96) {
            const node = walker.currentNode;
            const parent = node.parentElement;
            const value = node.nodeValue || "";
            if (!parent || value.trim().length < 2) continue;
            if (parent.closest("script,style,noscript,textarea,input,select,option,button,svg,canvas,code,pre,[contenteditable=true],[aria-hidden=true],[role=button]")) continue;
            if (!parent.getClientRects().length) continue;
            nodes.push({node, original:value});
          }
          if (!nodes.length) {
            showStatus("На этой странице нет текста для перевода.", true);
            return "no-text";
          }
          window.__rustvOriginalTexts = nodes;

          const wait = ms => new Promise(resolve => setTimeout(resolve, ms));
          const translate = async (value) => {
            const endpoint = "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=ru&dt=t&q=" + encodeURIComponent(value);
            let lastError = null;
            for (let attempt = 0; attempt < 2; attempt++) {
              const controller = typeof AbortController === "function" ? new AbortController() : null;
              const timeout = controller ? setTimeout(() => controller.abort(), 10000) : null;
              try {
                const response = await fetch(endpoint, {
                  mode:"cors", credentials:"omit", cache:"no-store",
                  signal: controller ? controller.signal : undefined
                });
                if (!response.ok) throw new Error("HTTP " + response.status);
                const data = await response.json();
                const result = Array.isArray(data[0])
                  ? data[0].map(part => part[0] || "").join("")
                  : "";
                if (!result.trim()) throw new Error("Empty translation");
                return result;
              } catch (error) {
                lastError = error;
                if (attempt === 0) await wait(450);
              } finally {
                if (timeout !== null) clearTimeout(timeout);
              }
            }
            throw lastError || new Error("Translation failed");
          };

          (async () => {
            let completed = 0;
            let failures = 0;
            showStatus("Перевод на русский… 0 из " + nodes.length);
            for (let i = 0; i < nodes.length; i += 3) {
              const batch = nodes.slice(i, i + 3);
              const results = await Promise.all(batch.map(item =>
                translate(item.original).catch(() => null)
              ));
              results.forEach((translated, offset) => {
                if (translated !== null && batch[offset].node.isConnected) {
                  batch[offset].node.nodeValue = translated;
                } else if (translated === null) {
                  failures++;
                }
              });
              completed += batch.length;
              showStatus("Перевод на русский… " + completed + " из " + nodes.length);
              if (i + 3 < nodes.length) await wait(120);
            }
            if (failures === nodes.length) {
              showStatus("Перевод не удался. Возможно, Google Translate недоступен или сайт блокирует запросы.", true);
            } else if (failures > 0) {
              showStatus("Перевод завершён частично. Не удалось перевести фрагментов: " + failures, true);
            } else {
              showStatus("Страница переведена на русский.", true);
            }
          })().catch(() => showStatus("Перевод не удался. Проверь интернет-соединение.", true));
          return "translation-started";
        })()"##;
        if let Some(webview) = self.tabs.get(self.active).and_then(|tab| tab.webview.as_ref()) {
            let handler = ExecuteScriptCompletedHandler::create(Box::new(|_error, _result| Ok(())));
            if let Err(error) = unsafe { webview.ExecuteScript(&HSTRING::from(SCRIPT), &handler) } {
                self.show_error(&format!("Не удалось запустить перевод: {error}"));
            }
        }
    }

    fn restore_page_translation(&self) {
        const SCRIPT: &str = r##"(() => {
          if (!window.__rustvOriginalTexts) return "no-translation";
          for (const item of window.__rustvOriginalTexts) {
            if (item.node && item.node.isConnected) item.node.nodeValue = item.original;
          }
          window.__rustvOriginalTexts = null;
          const panel = document.getElementById("rustv-translate-status");
          if (panel) panel.remove();
          return "restored";
        })()"##;
        if let Some(webview) = self.tabs.get(self.active).and_then(|tab| tab.webview.as_ref()) {
            let handler = ExecuteScriptCompletedHandler::create(Box::new(|_error, _result| Ok(())));
            if let Err(error) = unsafe { webview.ExecuteScript(&HSTRING::from(SCRIPT), &handler) } {
                self.show_error(&format!("Не удалось вернуть оригинальный текст: {error}"));
            }
        }
    }

    fn hide_ai_panel(&self) {
        if let Some(panel) = self.ai_panel.as_ref() {
            unsafe {
                if let Some(controller) = panel.controller.as_ref() {
                    let _ = controller.SetIsVisible(false);
                }
                let _ = ShowWindow(panel.hwnd, SW_HIDE);
            }
        }
    }

    fn update_weather_effect_from_message(&self, message: &str) {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(message) else { return; };
        if value.get("type").and_then(|kind| kind.as_str()) != Some("rustv-weather-effect") {
            return;
        }
        let code = value.get("code").and_then(|item| item.as_i64()).unwrap_or(-1);
        let is_day = value.get("isDay").and_then(|item| item.as_bool()).unwrap_or(true);
        WEATHER_EFFECT_IS_DAY.with(|value| value.set(is_day));
        WEATHER_EFFECT_KIND.with(|kind| kind.set(weather_effect_kind(code, is_day)));
        self.refresh_weather_effect_timer();
        self.invalidate_chrome();
    }

    fn refresh_weather_effect_timer(&self) {
        let toolbar_mode = matches!(WEATHER_EFFECT_MODE.with(|mode| mode.get()), 1 | 2);
        let menu_mode = WEATHER_EFFECT_MENUS.with(|enabled| enabled.get());
        let has_effect = WEATHER_EFFECT_KIND.with(|kind| kind.get()) != 0;
        unsafe {
            if (toolbar_mode || menu_mode) && has_effect && !self.window_minimized {
                let _ = SetTimer(Some(self.hwnd), TIMER_WEATHER_EFFECT, 33, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TIMER_WEATHER_EFFECT);
            }
        }
    }

    fn invalidate_weather_menu_surfaces(&self) {
        if !WEATHER_EFFECT_MENUS.with(|enabled| enabled.get()) { return; }
        unsafe {
            if SIDEBAR_VISIBLE.with(|visible| visible.get()) {
                let mut rect = RECT::default();
                let _ = GetClientRect(self.sidebar, &mut rect);
                let strip = RECT { left: (rect.right - 24).max(0), top: 0, right: rect.right, bottom: rect.bottom };
                let _ = InvalidateRect(Some(self.sidebar), Some(&strip), false);
            }
            for raw in [
                APP_MENU_WINDOW.with(|slot| slot.get()),
                SAVED_PAGES_WINDOW.with(|slot| slot.get()),
            ] {
                if raw != 0 {
                    let hwnd = HWND(raw as *mut core::ffi::c_void);
                    let mut rect = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rect);
                    let strip = RECT { left: (rect.right - 24).max(0), top: 0, right: rect.right, bottom: rect.bottom };
                    let _ = InvalidateRect(Some(hwnd), Some(&strip), false);
                }
            }
            if let Some(panel) = self.ai_panel.as_ref() {
                if IsWindowVisible(panel.hwnd).as_bool() {
                    let strip = RECT {
                        left: (AI_PANEL_WIDTH - 24).max(0),
                        top: 0,
                        right: AI_PANEL_WIDTH,
                        bottom: AI_PANEL_HEADER_HEIGHT,
                    };
                    let _ = InvalidateRect(Some(panel.hwnd), Some(&strip), false);
                }
            }
        }
    }

    fn close_sidebar_animated(&mut self) {
        let target_now = SIDEBAR_TARGET.with(|target| target.get());
        if target_now < 0 && !SIDEBAR_VISIBLE.with(|visible| visible.get()) {
            return;
        }
        let current_x = SIDEBAR_X.with(|x| x.get());
        SIDEBAR_TARGET.with(|target| target.set(-SIDEBAR_WIDTH));
        SIDEBAR_ANIMATION_FROM.with(|from| from.set(current_x));
        SIDEBAR_ANIMATION_STARTED.with(|started| {
            *started.borrow_mut() = Some(Instant::now());
        });
        unsafe {
            let _ = SetTimer(Some(self.hwnd), TIMER_SIDEBAR, 16, None);
        }
    }

    fn toggle_sidebar(&mut self) {
        self.hide_ai_panel();
        self.hide_personalization_panel();
        let target_now = SIDEBAR_TARGET.with(|target| target.get());
        let opening = target_now < 0;
        if opening {
            SIDEBAR_VISIBLE.with(|visible| visible.set(true));
            let current = SIDEBAR_X.with(|x| x.get());
            if current <= -SIDEBAR_WIDTH {
                SIDEBAR_X.with(|x| x.set(-SIDEBAR_WIDTH));
            }
            SIDEBAR_TARGET.with(|target| target.set(0));
        } else {
            SIDEBAR_TARGET.with(|target| target.set(-SIDEBAR_WIDTH));
        }
        SIDEBAR_HOVER.with(|hover| hover.set(-1));

        // The sidebar now slides above the page instead of shrinking the WebView.
        // This prevents a sudden page reflow when the panel opens or closes.
        self.update_webview_bounds();
        let height = (self.client_height() - WEB_TOP).max(1);
        let current_x = SIDEBAR_X.with(|x| x.get());
        SIDEBAR_ANIMATION_FROM.with(|from| from.set(current_x));
        SIDEBAR_ANIMATION_STARTED.with(|started| {
            *started.borrow_mut() = Some(Instant::now());
        });
        let mut screen_origin = POINT { x: 0, y: WEB_TOP };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut screen_origin);
            // Position and paint the hidden panel before exposing it. This
            // avoids a single black frame at the window's old (0,0) position.
            let _ = SetWindowPos(
                self.sidebar,
                Some(HWND_TOP),
                screen_origin.x + current_x,
                screen_origin.y,
                SIDEBAR_WIDTH,
                height,
                SWP_NOACTIVATE,
            );
            let _ = ShowWindow(self.sidebar, SW_SHOWNA);
            let _ = InvalidateRect(Some(self.sidebar), None, false);
            let _ = UpdateWindow(self.sidebar);
            let _ = SetTimer(Some(self.hwnd), TIMER_SIDEBAR, 16, None);
        }
    }

    fn focus_address_select_all(&self) {
        unsafe {
            let _ = SetFocus(Some(self.address));
            let _ = SendMessageW(
                self.address,
                EM_SETSEL,
                Some(WPARAM(0)),
                Some(LPARAM(-1)),
            );
        }
    }

    fn caption_drag_area(&self, x: i32, y: i32) -> bool {
        if !(0..TITLEBAR_HEIGHT).contains(&y) { return false; }
        let width = self.client_width();
        if x >= width - WINDOW_BUTTON_WIDTH * 3 { return false; }

        let tab_width = tab_width_for(width, self.tabs.len());
        let step = tab_width + 4;
        for index in 0..self.tabs.len() {
            let left = 12 + index as i32 * step;
            if (left..=left + tab_width).contains(&x) { return false; }
        }
        let plus_x = 12 + self.tabs.len() as i32 * step;
        !(plus_x..=plus_x + 34).contains(&x)
    }

    fn open_downloads(&self) {
        let downloads = downloads_directory();
        let mut files: Vec<(SystemTime, String, String)> = fs::read_dir(&downloads)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let metadata = entry.metadata().ok()?;
                if !metadata.is_file() { return None; }
                let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                let name = entry.file_name().to_string_lossy().into_owned();
                let path = entry.path().to_string_lossy().into_owned();
                let size = format_file_size(metadata.len());
                Some((modified, format!("{name}  ·  {size}"), path))
            })
            .collect();

        files.sort_by(|left, right| right.0.cmp(&left.0));
        let items: Vec<(String, String)> = files
            .into_iter()
            .take(9)
            .map(|(_, name, path)| (name, path))
            .collect();

        if items.is_empty() {
            SAVED_PAGE_EMPTY_MESSAGE.with(|value| {
                *value.borrow_mut() = "Загрузок пока нет. Скачанные файлы появятся здесь.".to_string();
            });
        } else {
            SAVED_PAGE_EMPTY_MESSAGE.with(|value| value.borrow_mut().clear());
        }
        self.show_saved_pages_popup("Загрузки", items, 1);
    }

    fn open_history(&mut self) {
        self.open_saved_pages(
            "history.txt",
            "История пока пуста.",
        );
    }

    fn open_bookmarks(&mut self) {
        self.open_saved_pages(
            "bookmarks.txt",
            "Закладок пока нет. Нажми звёздочку справа от адресной строки, чтобы сохранить страницу.",
        );
    }

    fn import_firefox_logins(&self) {
        let mut file_buffer = vec![0u16; 32_768];
        let filter: Vec<u16> = "Firefox logins (*.csv)\0*.csv\0CSV files (*.csv)\0*.csv\0All files (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let dialog_title: Vec<u16> = "Импорт паролей Firefox".encode_utf16().chain(std::iter::once(0)).collect();

        let mut dialog = OPENFILENAMEW::default();
        dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        dialog.hwndOwner = self.hwnd;
        dialog.lpstrFilter = PCWSTR(filter.as_ptr());
        dialog.lpstrFile = PWSTR(file_buffer.as_mut_ptr());
        dialog.nMaxFile = file_buffer.len() as u32;
        dialog.lpstrTitle = PCWSTR(dialog_title.as_ptr());
        dialog.Flags = OPEN_FILENAME_FLAGS(0x0000_0008 | 0x0000_0800 | 0x0000_1000 | 0x0008_0000);

        if !unsafe { GetOpenFileNameW(&mut dialog).as_bool() } {
            return;
        }
        let end = file_buffer.iter().position(|value| *value == 0).unwrap_or(file_buffer.len());
        let selected_path = PathBuf::from(String::from_utf16_lossy(&file_buffer[..end]));

        let file_size = match fs::metadata(&selected_path) {
            Ok(metadata) => metadata.len(),
            Err(error) => {
                self.show_error(&format!("Не удалось открыть CSV Firefox:\n{error}"));
                return;
            }
        };
        if file_size == 0 || file_size > 10 * 1024 * 1024 {
            self.show_error("CSV должен быть не пустым и не больше 10 МБ.");
            return;
        }

        let mut csv_bytes = match fs::read(&selected_path) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.show_error(&format!("Не удалось прочитать CSV Firefox:\n{error}"));
                return;
            }
        };
        let imported_result = parse_firefox_login_csv(&csv_bytes);
        csv_bytes.zeroize();

        let mut imported = match imported_result {
            Ok(entries) if !entries.is_empty() => entries,
            Ok(_) => {
                self.show_info("В CSV не найдено сохранённых паролей Firefox. Проверь, что файл экспортирован через about:logins.");
                return;
            }
            Err(error) => {
                self.show_error(&format!("Не удалось разобрать экспорт Firefox:\n{error}"));
                return;
            }
        };

        let mut stored = match load_saved_logins() {
            Ok(entries) => entries,
            Err(error) => {
                self.show_error(&format!("Существующая база паролей не открылась. Импорт отменён, чтобы не потерять данные:\n{error}"));
                return;
            }
        };

        let imported_count = imported.len();
        for mut entry in imported.drain(..) {
            if let Some(existing) = stored.iter_mut().find(|saved| {
                saved.origin.eq_ignore_ascii_case(&entry.origin) && saved.username == entry.username
            }) {
                existing.password.zeroize();
                existing.password = std::mem::take(&mut entry.password);
            } else if stored.len() < 10_000 {
                stored.push(entry);
            }
        }

        if let Err(error) = save_login_database(&stored) {
            self.show_error(&format!("Не удалось зашифровать и сохранить пароли:\n{error}"));
            return;
        }

        self.show_info(&format!(
            "Импорт завершён. Обработано записей: {imported_count}.\n\nПароли RustV хранятся в зашифрованной базе Windows для твоей учётной записи.\n\nВажно: CSV-экспорт Firefox остаётся обычным текстовым файлом с паролями. Удали его после проверки импорта."
        ));
    }

    fn open_password_manager(&mut self) {
        let html = match Self::password_manager_document() {
            Ok(document) => document,
            Err(error) => {
                self.show_error(&format!("Не удалось открыть зашифрованную базу паролей:\n{error}"));
                return;
            }
        };
        let Some(tab) = self.tabs.get_mut(self.active) else { return; };
        tab.url = "rustv://passwords".to_string();
        tab.is_newtab = false;
        if let Some(webview) = tab.webview.clone() {
            unsafe { let _ = webview.NavigateToString(&HSTRING::from(html)); }
        }
        self.refresh_address();
        self.invalidate();
    }

    fn handle_password_manager_message(&mut self, tab_id: usize, message: &str) {
        let Some(index) = self.tab_index(tab_id) else { return; };
        if self.tabs[index].url != "rustv://passwords" { return; }
        let outer: serde_json::Value = match serde_json::from_str(message) {
            Ok(value) => value,
            Err(_) => return,
        };
        match outer.get("type").and_then(|value| value.as_str()) {
            Some("rustv-password-open") => {
                let Some(selected) = outer.get("index").and_then(|value| value.as_u64()) else { return; };
                let stored = match load_saved_logins() {
                    Ok(entries) => entries,
                    Err(error) => {
                        self.show_error(&format!("Не удалось прочитать базу паролей:\n{error}"));
                        return;
                    }
                };
                if let Some(login) = stored.get(selected as usize).cloned() {
                    self.open_login_origin(login);
                }
            }
            Some("rustv-password-import") => {
                self.import_firefox_logins();
                self.refresh_password_manager_page();
            }
            _ => {}
        }
    }

    fn refresh_password_manager_page(&self) {
        if let Some(tab) = self.tabs.get(self.active).filter(|tab| tab.url == "rustv://passwords") {
            if let (Some(webview), Ok(html)) = (tab.webview.as_ref(), Self::password_manager_document()) {
                let _ = unsafe { webview.NavigateToString(&HSTRING::from(html)) };
            }
        }
    }

    fn open_login_origin(&mut self, login: LoginEntry) {
        let target = login.origin.clone();
        PENDING_LOGIN.with(|pending| *pending.borrow_mut() = Some(login));
        self.navigate_to_url(target);
    }

    fn open_saved_passwords(&self) {
        let Some(tab) = self.tabs.get(self.active) else { return; };
        let current_url = match Url::parse(&tab.url) {
            Ok(url) if url.scheme() == "https" || url.scheme() == "http" => url,
            _ => {
                self.show_info("Открой сайт, для которого сохранён пароль, затем выбери «Пароли».");
                return;
            }
        };
        let current_origin = current_url.origin().ascii_serialization();

        let stored = match load_saved_logins() {
            Ok(entries) => entries,
            Err(error) => {
                self.show_error(&format!("Не удалось открыть зашифрованную базу паролей:\n{error}"));
                return;
            }
        };

        let matches: Vec<LoginEntry> = stored
            .into_iter()
            .filter(|entry| entry.origin.eq_ignore_ascii_case(&current_origin))
            .collect();
        if matches.is_empty() {
            self.show_info("Для этого сайта сохранённых паролей нет. Импортируй CSV из Firefox через главное меню.");
            return;
        }

        let host = current_url.host_str().unwrap_or("этого сайта");
        let rows = matches.iter().enumerate().map(|(index, entry)| {
            let label = if entry.username.trim().is_empty() {
                format!("Учётная запись {}", index + 1)
            } else {
                entry.username.clone()
            };
            (label, index.to_string())
        }).collect();

        LOGIN_POPUP_LOGINS.with(|value| *value.borrow_mut() = matches);
        self.show_saved_pages_popup(&format!("Пароли · {host}"), rows, 2);
    }

    fn fill_saved_login(&self, login: LoginEntry) {
        let Some(tab) = self.tabs.get(self.active) else { return; };
        let current_url = match Url::parse(&tab.url) {
            Ok(url) => url,
            Err(_) => return,
        };
        let expected_origin = login.origin.clone();
        if !current_url.origin().ascii_serialization().eq_ignore_ascii_case(&expected_origin) {
            self.show_info("Страница изменилась. Выбери пароль ещё раз на нужном сайте.");
            return;
        }

        let Some(webview) = tab.webview.as_ref() else { return; };
        let host_json = serde_json::to_string(&expected_origin).unwrap_or_else(|_| "\"invalid\"".to_string());
        let username_json = serde_json::to_string(&login.username).unwrap_or_else(|_| "\"\"".to_string());
        let password_json = serde_json::to_string(&login.password).unwrap_or_else(|_| "\"\"".to_string());

        let script = format!(r#"(() => {{
            const expectedOrigin = {host_json};
            if (location.origin.toLowerCase() !== expectedOrigin.toLowerCase()) return "wrong-site";
            const savedUser = {username_json};
            const savedPassword = {password_json};
            const setValue = (element, value) => {{
                const prototype = element instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
                const setter = Object.getOwnPropertyDescriptor(prototype, "value")?.set;
                if (setter) setter.call(element, value); else element.value = value;
                element.dispatchEvent(new Event("input", {{ bubbles: true }}));
                element.dispatchEvent(new Event("change", {{ bubbles: true }}));
            }};
            const tryFill = () => {{
                const passwordField = [...document.querySelectorAll('input[type="password"]')]
                    .find(element => !element.disabled && element.offsetParent !== null);
                if (!passwordField) return false;
                const form = passwordField.form || document;
                const usernameField = [...form.querySelectorAll(
                    'input[autocomplete="username"],input[type="email"],input[name*="user" i],input[name*="email" i],input[type="text"]'
                )].find(element => element !== passwordField && !element.disabled && element.offsetParent !== null);
                if (usernameField && savedUser) setValue(usernameField, savedUser);
                setValue(passwordField, savedPassword);
                return true;
            }};
            if (tryFill()) return "filled";
            if (document.documentElement) {{
                const observer = new MutationObserver(() => {{
                    if (tryFill()) observer.disconnect();
                }});
                observer.observe(document.documentElement, {{ childList: true, subtree: true }});
                setTimeout(() => observer.disconnect(), 10000);
                return "waiting-for-login-form";
            }}
            return "no-form";
        }})()"#);

        let handler = ExecuteScriptCompletedHandler::create(Box::new(
            |_error, _result| Ok(()),
        ));
        if let Err(error) = unsafe { webview.ExecuteScript(&HSTRING::from(script), &handler) } {
            self.show_error(&format!("Не удалось заполнить форму входа:\n{error}"));
            return;
        }
        self.show_info("Данные для этого сайта подставляются в поля входа. Проверь их и нажми «Войти» самостоятельно — RustV не отправляет форму.");
    }

    fn open_saved_pages(&mut self, file_name: &str, empty_message: &str) {
        let path = settings_path().with_file_name(file_name);
        let content = fs::read_to_string(path).unwrap_or_default();

        if file_name == "history.txt" {
            let today = local_date_string();
            let yesterday = previous_date_string(&today);
            let mut grouped: Vec<(String, String)> = Vec::new();
            let mut last_group = String::new();

            for line in content.lines().rev().take(1000) {
                let mut parts = line.splitn(3, '\t');
                let title = parts.next().unwrap_or("").trim().to_string();
                let url = parts.next().unwrap_or("").trim().to_string();
                if !(url.starts_with("https://") || url.starts_with("http://")) {
                    continue;
                }
                let timestamp = parts.next().unwrap_or("");
                let date = timestamp.chars().take(10).collect::<String>();
                let date = if is_history_date(&date) { date } else { String::new() };
                let group = history_group_label(&date, &today, &yesterday);
                if group != last_group {
                    grouped.push((group.clone(), String::new()));
                    last_group = group;
                }
                grouped.push((if title.is_empty() { url.clone() } else { title }, url));
            }

            SAVED_PAGE_EMPTY_MESSAGE.with(|value| {
                *value.borrow_mut() = empty_message.to_string();
            });
            self.show_saved_pages_popup("История", grouped, 7);
        } else {
            let entries: Vec<(String, String)> = content
                .lines()
                .filter_map(|line| {
                    let (title, url) = line.split_once('\t')?;
                    let url = url.trim();
                    if !(url.starts_with("https://") || url.starts_with("http://")) {
                        return None;
                    }
                    Some((title.trim().to_string(), url.to_string()))
                })
                .rev()
                .take(1000)
                .collect();

            SAVED_PAGE_EMPTY_MESSAGE.with(|value| {
                *value.borrow_mut() = empty_message.to_string();
            });
            self.show_saved_pages_popup("Закладки", entries, 6);
        }
    }

    fn show_saved_pages_popup(&self, title: &str, entries: Vec<(String, String)>, action: i32) {
        let existing = SAVED_PAGES_WINDOW.with(|slot| slot.get());
        if existing != 0 {
            let same_menu = SAVED_PAGE_TITLE.with(|saved| saved.borrow().as_str() == title);
            let popup = HWND(existing as *mut core::ffi::c_void);
            unsafe { let _ = DestroyWindow(popup); }
            if same_menu { return; }
        }
        if entries.is_empty() && action != 1 && action != 6 && action != 7 {
            return;
        }
        if action != 2 && action != 3 {
            LOGIN_POPUP_LOGINS.with(|value| value.borrow_mut().clear());
        }
        SAVED_PAGE_HOVER.with(|hover| hover.set(-1));
        SAVED_PAGE_CLOSE_HOVER.with(|hover| hover.set(false));
        SAVED_PAGE_PREVIEW.with(|preview| *preview.borrow_mut() = None);
        SAVED_PAGE_SCROLL.with(|scroll| scroll.set(0));
        SAVED_PAGE_ACTION.with(|value| value.set(action));
        SAVED_PAGE_TITLE.with(|value| *value.borrow_mut() = title.to_string());
        SAVED_PAGE_ITEMS.with(|value| *value.borrow_mut() = entries);

        let expanded = matches!(action, 6 | 7 | 8);
        let width = if expanded { SAVED_PAGE_PANEL_WIDTH } else { APP_MENU_WIDTH };
        let count = SAVED_PAGE_ITEMS.with(|value| value.borrow().len());
        let height = match action {
            6 | 7 => SAVED_PAGE_PANEL_HEIGHT,
            8 => (66 + count as i32 * SAVED_PAGE_ROW_HEIGHT + 14).clamp(250, 480),
            _ if count == 0 => 132,
            _ => 66 + count.min(9) as i32 * SAVED_PAGE_ROW_HEIGHT + 12,
        };
        SAVED_PAGE_WIDTH.with(|value| value.set(width));
        SAVED_PAGE_HEIGHT.with(|value| value.set(height));

        let screen_width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let screen_height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let (left, top) = if expanded {
            let mut owner = RECT::default();
            unsafe { let _ = GetWindowRect(self.hwnd, &mut owner); }
            let monitor = unsafe { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) };
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            unsafe { let _ = GetMonitorInfoW(monitor, &mut info); }
            let work = info.rcWork;
            (
                (owner.left + SIDEBAR_WIDTH + 14)
                    .clamp(work.left + 8, (work.right - width - 8).max(work.left + 8)),
                (owner.top + TITLEBAR_HEIGHT + 10)
                    .clamp(work.top + 8, (work.bottom - height - 8).max(work.top + 8)),
            )
        } else {
            let mut point = POINT::default();
            unsafe { let _ = GetCursorPos(&mut point); }
            if action == 4 {
                (
                    (point.x + 12).clamp(8, (screen_width - width - 8).max(8)),
                    (point.y - height - 10).clamp(8, (screen_height - height - 8).max(8)),
                )
            } else {
                (
                    (point.x - width + 24).clamp(8, (screen_width - width - 8).max(8)),
                    (point.y + 10).clamp(8, (screen_height - height - 8).max(8)),
                )
            }
        };

        let popup = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                &HSTRING::from("RustV Browser saved pages"),
                // Static controls ignore mouse input unless SS_NOTIFY is set.
                WINDOW_STYLE(WS_POPUP.0 | 0x0100),
                left,
                top,
                width,
                height,
                Some(self.hwnd),
                None,
                Some(self.instance),
                None,
            )
        };
        let Ok(popup) = popup else { return; };

        unsafe {
            SAVED_PAGES_WINDOW.with(|slot| slot.set(popup.0 as isize));
            let rounded: i32 = 2;
            let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                popup,
                windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(33),
                &rounded as *const _ as *const core::ffi::c_void,
                std::mem::size_of_val(&rounded) as u32,
            );
            set_popup_border_color(popup, rgb(34, 35, 42));
            let _ = SetWindowSubclass(
                popup,
                Some(saved_pages_popup_proc),
                4,
                self.hwnd.0 as usize,
            );
            let _ = ShowWindow(popup, SW_SHOW);
            let _ = InvalidateRect(Some(popup), None, false);
        }
    }

    fn is_bookmarked(&self, url: &str) -> bool {
        if url.is_empty() || url.starts_with("rustv://") { return false; }
        let path = settings_path().with_file_name("bookmarks.txt");
        fs::read_to_string(path)
            .map(|content| content.lines().any(|line| {
                line.split_once('\t').map(|(_, saved)| saved.trim() == url).unwrap_or(false)
            }))
            .unwrap_or(false)
    }

    fn toggle_bookmark(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else { return; };
        let url = tab.url.clone();
        if url.is_empty() || url.starts_with("rustv://") { return; }
        let title = tab.title.clone();
        let path = settings_path().with_file_name("bookmarks.txt");
        if let Some(parent) = path.parent() { let _ = fs::create_dir_all(parent); }

        let existing = fs::read_to_string(&path).unwrap_or_default();
        let was_saved = existing.lines().any(|line| {
            line.split_once('\t').map(|(_, saved)| saved.trim() == url).unwrap_or(false)
        });
        let mut entries: Vec<String> = existing.lines()
            .filter(|line| {
                line.split_once('\t').map(|(_, saved)| saved.trim() != url).unwrap_or(true)
            })
            .map(str::to_string)
            .collect();

        if !was_saved {
            entries.push(format!("{}\t{}", title.replace('\r', " ").replace('\n', " "), url));
        }

        let result = fs::write(&path, entries.join("\n") + if entries.is_empty() { "" } else { "\n" });
        if let Err(error) = result {
            self.show_error(&format!("Не удалось изменить закладку: {error}"));
        }
        self.invalidate();
    }

    fn uninstall_browser(&self) {
        let Ok(current_exe) = std::env::current_exe() else {
            self.show_error("Не удалось определить расположение RustV Browser.");
            return;
        };
        let Some(directory) = current_exe.parent() else {
            self.show_error("Не удалось найти папку установки RustV Browser.");
            return;
        };
        let uninstaller = directory.join("uninstall.exe");
        if !uninstaller.is_file() {
            self.show_info("Это Portable-версия. Чтобы удалить её, закрой браузер и удали файл RustV-Browser-Portable.exe.\n\nВ установленной версии деинсталлятор находится рядом с браузером.");
            return;
        }

        match Command::new(&uninstaller).arg("--uninstall").spawn() {
            Ok(_) => unsafe { let _ = DestroyWindow(self.hwnd); },
            Err(error) => self.show_error(&format!("Не удалось запустить удаление:\n{error}")),
        }
    }

    fn show_app_menu(&mut self, _x: i32, _y: i32) {
        let existing = APP_MENU_WINDOW.with(|slot| slot.get());
        if existing != 0 {
            let popup = HWND(existing as *mut core::ffi::c_void);
            unsafe { let _ = DestroyWindow(popup); }
            return;
        }

        let mut owner = RECT::default();
        unsafe { let _ = GetWindowRect(self.hwnd, &mut owner); }
        let monitor = unsafe { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe { let _ = GetMonitorInfoW(monitor, &mut info); }
        let work = info.rcWork;
        let left = (owner.right - APP_MENU_WIDTH - 8)
            .clamp(work.left + 8, (work.right - APP_MENU_WIDTH - 8).max(work.left + 8));
        let top = (owner.top + TOOLBAR_TOP + TOOLBAR_HEIGHT + 6)
            .clamp(work.top + 8, (work.bottom - APP_MENU_HEIGHT - 8).max(work.top + 8));

        let popup = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                &HSTRING::from("RustV Browser menu"),
                // Static controls ignore mouse input unless SS_NOTIFY is set.
                WINDOW_STYLE(WS_POPUP.0 | 0x0100),
                left,
                top,
                APP_MENU_WIDTH,
                APP_MENU_HEIGHT,
                Some(self.hwnd),
                None,
                Some(self.instance),
                None,
            )
        };
        let Ok(popup) = popup else { return; };

        unsafe {
            APP_MENU_HOVER.with(|hover| hover.set(-1));
            APP_MENU_CLOSE_HOVER.with(|hover| hover.set(false));
            APP_MENU_WINDOW.with(|slot| slot.set(popup.0 as isize));
            let rounded: i32 = 2;
            let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
                popup,
                windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(33),
                &rounded as *const _ as *const core::ffi::c_void,
                std::mem::size_of_val(&rounded) as u32,
            );
            set_popup_border_color(popup, rgb(39, 40, 47));
            let _ = SetWindowSubclass(
                popup,
                Some(app_menu_popup_proc),
                APP_MENU_SUBCLASS_ID,
                self.hwnd.0 as usize,
            );
            let _ = ShowWindow(popup, SW_SHOW);
            let _ = InvalidateRect(Some(popup), None, false);
        }
    }

    fn execute_app_menu_command(&mut self, command: usize) {
        match command {
            MENU_APP_NEW_TAB => self.add_tab(None),
            MENU_APP_HOME => self.navigate_home(),
            MENU_APP_DOWNLOADS => self.open_downloads(),
            MENU_APP_HISTORY => self.open_history(),
            MENU_APP_BOOKMARKS => self.open_bookmarks(),
            MENU_APP_BOOKMARK => self.toggle_bookmark(),
            MENU_APP_PASSWORDS => self.open_saved_passwords(),
            MENU_APP_IMPORT_FIREFOX => self.import_firefox_logins(),
            MENU_APP_SEARCH => {
                let mut point = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut point);
                    let _ = ScreenToClient(self.hwnd, &mut point);
                }
                self.change_search_provider(point.x, point.y);
            }
            MENU_APP_UNINSTALL => self.uninstall_browser(),
            MENU_APP_ABOUT => self.show_info(&format!("RustV Browser v{}\nБраузерная оболочка на Rust с движком WebView2.", APP_VERSION)),
            _ => {}
        }
    }

    fn show_info(&self, message: &str) {
        unsafe {
            let _ = MessageBoxW(
                Some(self.hwnd), &HSTRING::from(message),
                &HSTRING::from("RustV Browser"), MB_OK | MB_ICONINFORMATION,
            );
        }
    }

    fn client_width(&self) -> i32 {
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut client);
        }
        client.right - client.left
    }

    fn client_height(&self) -> i32 {
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut client);
        }
        client.bottom - client.top
    }

    fn layout(&mut self) {
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut client);
        }
        let width = (client.right - client.left).max(0);
        let height = (client.bottom - client.top).max(0);

        let address_left = 184;
        let address_right = (width - 300).max(address_left + 180);
        unsafe {
            let _ = MoveWindow(
                self.address,
                address_left,
                TOOLBAR_TOP + 8,
                address_right - address_left - 100,
                28,
                true,
            );
        }

        self.update_webview_bounds();

        let sidebar_height = (height - WEB_TOP).max(1);
        let mut screen_origin = POINT { x: 0, y: 0 };
        unsafe { let _ = ClientToScreen(self.hwnd, &mut screen_origin); }

        if let Some(panel) = self.ai_panel.as_ref() {
            if unsafe { IsWindowVisible(panel.hwnd).as_bool() } {
                unsafe {
                    let _ = SetWindowPos(
                        panel.hwnd,
                        Some(HWND_TOP),
                        screen_origin.x,
                        screen_origin.y + WEB_TOP,
                        AI_PANEL_WIDTH,
                        sidebar_height,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
                self.resize_ai_panel(panel.hwnd);
            }
        }
        self.position_personalization_panel();
        let sidebar_x = SIDEBAR_X.with(|x| x.get());
        unsafe {
            if SIDEBAR_VISIBLE.with(|value| value.get()) {
                let _ = SetWindowPos(
                    self.sidebar,
                    Some(HWND_TOP),
                    screen_origin.x + sidebar_x,
                    screen_origin.y + WEB_TOP,
                    SIDEBAR_WIDTH,
                    sidebar_height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            } else {
                let _ = ShowWindow(self.sidebar, SW_HIDE);
            }
        }
        self.invalidate();
    }

    fn move_overlay_panels(&self) {
        let mut origin = POINT { x: 0, y: 0 };
        unsafe { let _ = ClientToScreen(self.hwnd, &mut origin); }

        if let Some(panel) = self.ai_panel.as_ref() {
            if unsafe { IsWindowVisible(panel.hwnd).as_bool() } {
                unsafe {
                    let _ = SetWindowPos(
                        panel.hwnd,
                        None,
                        origin.x,
                        origin.y + WEB_TOP,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                }
            }
        }

        self.position_personalization_panel();
        if SIDEBAR_VISIBLE.with(|visible| visible.get()) {
            let x = SIDEBAR_X.with(|value| value.get());
            unsafe {
                let _ = SetWindowPos(
                    self.sidebar,
                    None,
                    origin.x + x,
                    origin.y + WEB_TOP,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }
    }

    fn update_webview_bounds(&mut self) {
        let width = self.client_width().max(0);
        let height = self.client_height().max(WEB_TOP);
        // Sidebar and AI are owned popup windows above the browser page. Keep
        // the WebView at a constant size so opening either panel never reflows
        // the site or produces a horizontal jump.
        let web_bounds = RECT {
            left: 0,
            top: WEB_TOP,
            right: width,
            bottom: height,
        };
        let bounds_changed = self.webview_bounds.map(|old| {
            old.left != web_bounds.left
                || old.top != web_bounds.top
                || old.right != web_bounds.right
                || old.bottom != web_bounds.bottom
        }).unwrap_or(true);
        self.webview_bounds = Some(web_bounds);
        for (index, tab) in self.tabs.iter_mut().enumerate() {
            if let Some(controller) = &tab.controller {
                unsafe {
                    if bounds_changed || !tab.bounds_initialized {
                        let _ = controller.SetBounds(web_bounds);
                        tab.bounds_initialized = true;
                    }
                    // When minimized, pause rendering for every tab. Restoring
                    // the window makes the active tab visible again.
                    let should_be_visible = !self.window_minimized && index == self.active;
                    if tab.controller_visible != should_be_visible {
                        let _ = controller.SetIsVisible(should_be_visible);
                        tab.controller_visible = should_be_visible;
                    }
                }
            }
        }
    }

    fn paint(&self, hdc: HDC) {
        let mut client = RECT::default();
        unsafe { let _ = GetClientRect(self.hwnd, &mut client); }
        let width = client.right - client.left;
        let height = client.bottom - client.top;

        // Paint the entire client area first. WebView2 can be momentarily transparent
        // while a fresh tab is created or its first document is being rendered.
        fill_rect(hdc, RECT { left: 0, top: 0, right: width, bottom: height }, rgb(24, 25, 31));

        // Firefox-inspired neutral dark chrome: quiet tab strip, clear active tab,
        // balanced controls and a single continuous toolbar surface.
        fill_rect(hdc, RECT { left: 0, top: 0, right: width, bottom: TITLEBAR_HEIGHT }, rgb(30, 30, 36));
        fill_rect(hdc, RECT { left: 0, top: TITLEBAR_HEIGHT, right: width, bottom: WEB_TOP }, rgb(36, 36, 43));
        fill_rect(hdc, RECT { left: 0, top: WEB_TOP - 1, right: width, bottom: WEB_TOP }, rgb(55, 56, 65));

        let tab_width = tab_width_for(width, self.tabs.len());
        let step = tab_width + 4;
        for (index, tab) in self.tabs.iter().enumerate() {
            let left = 12 + index as i32 * step;
            let rect = RECT {
                left,
                top: TAB_TOP,
                right: left + tab_width,
                bottom: TAB_TOP + TAB_HEIGHT,
            };

            if index == self.active {
                draw_round_rect(
                    hdc,
                    rect,
                    13,
                    rgb(52, 53, 62),
                    rgb(72, 74, 85),
                );
                fill_rect(
                    hdc,
                    RECT { left: left + 14, top: TAB_TOP + 1, right: left + tab_width - 14, bottom: TAB_TOP + 2 },
                    rgb(92, 158, 224),
                );
            }

            if tab_width >= 64 {
                draw_site_mark(
                    hdc,
                    left + 17,
                    TAB_TOP + 18,
                    if index == self.active { rgb(231, 234, 242) } else { rgb(167, 174, 188) },
                );
                draw_text(
                    hdc,
                    &tab.title,
                    RECT { left: left + 31, top: TAB_TOP + 4, right: left + tab_width - 26, bottom: TAB_TOP + 32 },
                    if index == self.active { rgb(250, 250, 252) } else { rgb(190, 193, 202) },
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
            } else if tab_width >= 44 {
                draw_text(
                    hdc,
                    &tab.title,
                    RECT { left: left + 4, top: TAB_TOP + 4, right: left + tab_width - 18, bottom: TAB_TOP + 32 },
                    if index == self.active { rgb(250, 250, 252) } else { rgb(190, 193, 202) },
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
            }
            draw_vector_icon(
                hdc,
                left + tab_width - 12,
                TAB_TOP + 18,
                "close",
                if index == self.active { rgb(220, 226, 237) } else { rgb(149, 155, 168) },
            );
        }

        draw_weather_effect_chrome(hdc, width);

        let plus_x = 12 + self.tabs.len() as i32 * step + 18;
        draw_vector_icon(hdc, plus_x, 20, "plus", rgb(226, 221, 234));

        // One custom set of window controls. The window uses a popup-only frame,
        // so these are the visible minimize, maximize/restore and close buttons.
        let window_hover = WINDOW_CONTROL_HOVER.with(|hover| hover.get());
        let maximized = unsafe { IsZoomed(self.hwnd).as_bool() };
        draw_window_control(hdc, width - WINDOW_BUTTON_WIDTH * 3, "minimize", rgb(218, 213, 225), window_hover == 0);
        draw_window_control(hdc, width - WINDOW_BUTTON_WIDTH * 2, if maximized { "restore" } else { "maximize" }, rgb(218, 213, 225), window_hover == 1);
        draw_window_control(hdc, width - WINDOW_BUTTON_WIDTH, "close", rgb(226, 219, 229), window_hover == 2);

        let address_right = width - 300;
        let address_rect = RECT {
            left: 168,
            top: 46,
            right: address_right,
            bottom: 78,
        };
        draw_round_rect(hdc, address_rect, 16, rgb(43, 44, 52), rgb(66, 68, 78));

        fill_rect(
            hdc,
            RECT { left: address_right - 91, top: 52, right: address_right - 90, bottom: 71 },
            rgb(91, 87, 101),
        );
        draw_text(
            hdc,
            self.search_provider.label(),
            RECT { left: address_right - 84, top: 47, right: address_right - 23, bottom: 77 },
            rgb(224, 220, 232),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        draw_vector_icon(hdc, address_right - 13, 62, "chevron", rgb(197, 191, 208));

        // One downloads button, one stateful bookmark star, and one application menu.
        let (can_go_back, can_go_forward) = self.tabs.get(self.active)
            .and_then(|tab| tab.webview.as_ref())
            .map(|webview| {
                let mut back = BOOL(0);
                let mut forward = BOOL(0);
                unsafe {
                    let _ = webview.CanGoBack(&mut back);
                    let _ = webview.CanGoForward(&mut forward);
                }
                (back.as_bool(), forward.as_bool())
            })
            .unwrap_or((false, false));
        draw_toolbar_button(hdc, 27, 62, "sidebar", 0, true);
        draw_toolbar_button(hdc, 65, 62, "back", 1, can_go_back);
        draw_toolbar_button(hdc, 101, 62, "forward", 2, can_go_forward);
        draw_toolbar_button(hdc, 137, 62, "reload", 3, true);
        draw_toolbar_button(hdc, width - 260, 62, "download", 4, true);
        draw_toolbar_button(hdc, width - 215, 62, "translate", 5, true);
        let bookmark_kind = if self.tabs.get(self.active).map(|tab| self.is_bookmarked(&tab.url)).unwrap_or(false) {
            "bookmark-filled"
        } else {
            "bookmark"
        };
        draw_toolbar_button(hdc, width - 170, 62, bookmark_kind, 6, true);
        if SITE_WIDGETS_TOOLBAR_BUTTON.load(Ordering::Relaxed) {
            draw_toolbar_button(hdc, width - 125, 62, "widgets", 7, true);
        }
        draw_toolbar_button(hdc, width - 27, 62, "menu", 8, true);

    }

    fn shutdown(&mut self) {
        // Explicitly close controllers before the message loop exits. WebView2
        // commits profile databases (including cookies) during orderly shutdown.
        for tab in &mut self.tabs {
            tab.webview.take();
            if let Some(controller) = tab.controller.take() {
                unsafe { let _ = controller.Close(); }
            }
        }
        if let Some(panel) = self.ai_panel.take() {
            if let Some(controller) = panel.controller {
                unsafe { let _ = controller.Close(); }
            }
            unsafe { let _ = DestroyWindow(panel.hwnd); }
        }
        if let Some(panel) = self.personalization_panel.take() {
            if let Some(controller) = panel.controller {
                unsafe { let _ = controller.Close(); }
            }
            unsafe { let _ = DestroyWindow(panel.hwnd); }
        }
        unsafe { let _ = DestroyWindow(self.sidebar); }
        if !self.address_font.0.is_null() {
            unsafe { let _ = DeleteObject(HGDIOBJ(self.address_font.0)); }
            self.address_font = HFONT::default();
        }
    }

    fn invalidate_sidebar(&self) {
        if !SIDEBAR_VISIBLE.with(|value| value.get()) {
            return;
        }
        let mut rect = RECT::default();
        unsafe {
            let _ = GetClientRect(self.sidebar, &mut rect);
            let _ = InvalidateRect(Some(self.sidebar), Some(&rect), false);
        }
    }

    fn invalidate_toolbar_button(&self, index: i32) {
        let width = self.client_width();
        let center_x = match index {
            0 => 27,
            1 => 65,
            2 => 101,
            3 => 137,
            4 => width - 260,
            5 => width - 215,
            6 => width - 170,
            7 => width - 125,
            8 => width - 27,
            _ => return,
        };
        let dirty = RECT { left: center_x - 19, top: 43, right: center_x + 19, bottom: 81 };
        unsafe { let _ = InvalidateRect(Some(self.hwnd), Some(&dirty), false); }
    }

    fn invalidate_chrome(&self) {
        let width = self.client_width();
        let chrome = RECT { left: 0, top: 0, right: width, bottom: WEB_TOP };
        unsafe { let _ = InvalidateRect(Some(self.hwnd), Some(&chrome), false); }
    }

    fn invalidate(&self) {
        self.invalidate_chrome();
        self.invalidate_sidebar();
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
    id: usize,
    title: String,
    url: String,
    is_newtab: bool,
    open_customize_on_load: bool,
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
    bounds_initialized: bool,
    controller_visible: bool,
}

struct AiPanel {
    hwnd: HWND,
    close_button: HWND,
    controller: Option<ICoreWebView2Controller>,
    provider_label: String,
}

struct PersonalizationPanel {
    hwnd: HWND,
    controller: Option<ICoreWebView2Controller>,
}

pub struct Browser {
    hwnd: HWND,
    instance: HINSTANCE,
    environment: ICoreWebView2Environment,
    address: HWND,
    address_font: HFONT,
    sidebar: HWND,
    webview_bounds: Option<RECT>,
    input_brush: HBRUSH,
    tabs: Vec<Tab>,
    active: usize,
    next_tab_id: usize,
    search_provider: SearchProvider,
    ai_panel: Option<AiPanel>,
    personalization_panel: Option<PersonalizationPanel>,
    window_minimized: bool,
}


fn apply_webview_privacy(webview: &ICoreWebView2) {
    unsafe {
        if let Ok(settings) = webview.Settings() {
            if let Ok(settings4) = settings.cast::<ICoreWebView2Settings4>() {
                // Do not save additional names, addresses, phone numbers or
                // newly entered passwords in the shared WebView2 profile.
                let _ = settings4.SetIsGeneralAutofillEnabled(false);
                let _ = settings4.SetIsPasswordAutosaveEnabled(false);
            }
        }

        // WebView2 tracking prevention is profile-wide and persists between
        // launches. Strict mode provides stronger isolation for known trackers.
        if let Ok(webview13) = webview.cast::<ICoreWebView2_13>() {
            if let Ok(profile) = webview13.Profile() {
                if let Ok(profile3) = profile.cast::<ICoreWebView2Profile3>() {
                    let _ = profile3.SetPreferredTrackingPreventionLevel(
                        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
                    );
                }
            }
        }
    }
}

fn app_client_width(hwnd: HWND) -> i32 {
    let mut rect = RECT::default();
    unsafe { let _ = GetClientRect(hwnd, &mut rect); }
    rect.right - rect.left
}

fn app_client_height(hwnd: HWND) -> i32 {
    let mut rect = RECT::default();
    unsafe { let _ = GetClientRect(hwnd, &mut rect); }
    rect.bottom - rect.top
}

fn tab_width_for(width: i32, count: usize) -> i32 {
    let visible_count = count.max(1) as i32;
    let right_reserved = WINDOW_BUTTON_WIDTH * 3 + 40;
    let usable = (width - 12 - right_reserved).max(0);
    ((usable / visible_count) - 4).clamp(24, 230)
}

fn tab_drop_index_for_x(width: i32, count: usize, x: i32) -> Option<usize> {
    if count == 0 { return None; }
    let tab_width = tab_width_for(width, count);
    let step = tab_width + 4;
    (0..count).min_by_key(|index| {
        let center = 12 + *index as i32 * step + tab_width / 2;
        (center - x).abs()
    })
}

fn window_resize_edges(x: i32, y: i32, width: i32, height: i32) -> u8 {
    let mut edges = 0;
    if x < 8 { edges |= 1; } else if x >= width - 8 { edges |= 2; }
    if y < 8 { edges |= 4; } else if y >= height - 8 { edges |= 8; }
    edges
}

fn resized_window_bounds(state: WindowResizeState, cursor_x: i32, cursor_y: i32) -> (i32, i32, i32, i32) {
    let dx = cursor_x - state.start_x;
    let dy = cursor_y - state.start_y;
    let mut left = state.left;
    let mut top = state.top;
    let mut right = state.right;
    let mut bottom = state.bottom;

    if state.edges & 1 != 0 { left += dx; }
    if state.edges & 2 != 0 { right += dx; }
    if state.edges & 4 != 0 { top += dy; }
    if state.edges & 8 != 0 { bottom += dy; }

    if right - left < 720 {
        if state.edges & 1 != 0 { left = right - 720; } else { right = left + 720; }
    }
    if bottom - top < 520 {
        if state.edges & 4 != 0 { top = bottom - 520; } else { bottom = top + 520; }
    }
    (left, top, right, bottom)
}

fn downloads_directory() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Downloads")
}

fn load_download_image_preview(path: &str) -> Option<DownloadImagePreview> {
    let file_path = PathBuf::from(path);
    let extension = file_path.extension()?.to_string_lossy().to_ascii_lowercase();
    if !matches!(extension.as_str(), "jpg" | "jpeg" | "png") {
        return None;
    }
    let metadata = fs::metadata(&file_path).ok()?;
    if metadata.len() == 0 || metadata.len() > 20 * 1024 * 1024 {
        return None;
    }
    let (original_width, original_height) = image::image_dimensions(&file_path).ok()?;
    if original_width == 0 || original_height == 0
        || (original_width as u64).saturating_mul(original_height as u64) > 16_000_000 {
        return None;
    }
    let image = image::open(&file_path).ok()?;
    let thumbnail = image.thumbnail(78, 38).to_rgba8();
    let (width, height) = thumbnail.dimensions();
    let mut bgra_pixels = thumbnail.into_raw();
    for pixel in bgra_pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    Some(DownloadImagePreview {
        path: path.to_string(),
        width: width as i32,
        height: height as i32,
        bgra_pixels,
    })
}

fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let value = bytes as f64;
    if value >= GB {
        format!("{:.1} GB", value / GB)
    } else if value >= MB {
        format!("{:.1} MB", value / MB)
    } else if value >= KB {
        format!("{:.0} KB", value / KB)
    } else {
        format!("{bytes} B")
    }
}

fn password_database_path() -> PathBuf {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    root.join("RustV").join("Browser").join("logins.dpapi")
}

fn parse_firefox_login_csv(bytes: &[u8]) -> Result<Vec<LoginEntry>, String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "Файл должен быть CSV в кодировке UTF-8.".to_string())?;
    let text = text.trim_start_matches('\u{feff}');
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .trim(csv::Trim::Headers)
        .from_reader(text.as_bytes());

    let headers = reader.headers().map_err(|error| format!("Заголовок CSV не читается: {error}"))?.clone();
    let find_column = |name: &str| {
        headers.iter().position(|header| {
            header.trim_start_matches('\u{feff}').eq_ignore_ascii_case(name)
        })
    };
    let url_column = find_column("url")
        .ok_or_else(|| "В CSV нет колонки url. Выбери файл, экспортированный из Firefox → about:logins.".to_string())?;
    let username_column = find_column("username")
        .ok_or_else(|| "В CSV нет колонки username. Экспорт Firefox должен содержать url, username и password.".to_string())?;
    let password_column = find_column("password")
        .ok_or_else(|| "В CSV нет колонки password. Экспорт Firefox должен содержать url, username и password.".to_string())?;

    let mut entries: Vec<LoginEntry> = Vec::new();
    for row in reader.records() {
        let row = row.map_err(|error| format!("Ошибка строки CSV: {error}"))?;
        let raw_url = row.get(url_column).unwrap_or("").trim();
        let username = row.get(username_column).unwrap_or("").to_string();
        let password = row.get(password_column).unwrap_or("").to_string();
        if raw_url.is_empty() || password.is_empty() {
            continue;
        }

        let parsed = match Url::parse(raw_url) {
            Ok(parsed) if parsed.scheme() == "http" || parsed.scheme() == "https" => parsed,
            _ => continue,
        };
        let origin = parsed.origin().ascii_serialization();
        if origin == "null" || origin.is_empty() {
            continue;
        }

        if let Some(existing) = entries.iter_mut().find(|entry| {
            entry.origin.eq_ignore_ascii_case(&origin) && entry.username == username
        }) {
            existing.password.zeroize();
            existing.password = password;
        } else if entries.len() < 10_000 {
            entries.push(LoginEntry {
                origin,
                username,
                password,
            });
        } else {
            break;
        }
    }

    Ok(entries)
}

fn protect_login_bytes(plaintext: &mut Vec<u8>) -> Result<Vec<u8>, String> {
    if plaintext.is_empty() || plaintext.len() > 20 * 1024 * 1024 {
        plaintext.zeroize();
        return Err("Размер базы паролей недопустим.".to_string());
    }

    let input = CRYPT_INTEGER_BLOB {
        cbData: plaintext.len() as u32,
        pbData: plaintext.as_mut_ptr(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let result = unsafe {
        CryptProtectData(
            &input,
            w!("RustV Browser saved logins"),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    plaintext.zeroize();

    if let Err(error) = result {
        return Err(format!("Windows DPAPI не смог зашифровать пароли: {error}"));
    }
    if output.pbData.is_null() || output.cbData == 0 {
        return Err("Windows DPAPI вернул пустой зашифрованный результат.".to_string());
    }

    let encrypted = unsafe {
        std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec()
    };
    unsafe {
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut core::ffi::c_void)));
    }
    Ok(encrypted)
}

fn unprotect_login_bytes(stored: &[u8]) -> Result<Vec<u8>, String> {
    const HEADER: &[u8] = b"RUSTVLOGIN1";
    if stored.len() <= HEADER.len() || !stored.starts_with(HEADER) {
        return Err("Файл базы паролей повреждён или имеет неизвестный формат.".to_string());
    }
    let ciphertext = &stored[HEADER.len()..];
    let input = CRYPT_INTEGER_BLOB {
        cbData: ciphertext.len() as u32,
        pbData: ciphertext.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let result = unsafe {
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if let Err(error) = result {
        return Err(format!(
            "Windows не смог расшифровать базу. Она привязана к той же учётной записи Windows, в которой была создана: {error}"
        ));
    }
    if output.pbData.is_null() || output.cbData == 0 {
        return Err("Windows DPAPI вернул пустую базу паролей.".to_string());
    }

    let mut plaintext = unsafe {
        std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec()
    };
    unsafe {
        // Clear the DPAPI-owned plaintext buffer before returning it to Windows.
        std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize).zeroize();
        let _ = LocalFree(Some(HLOCAL(output.pbData as *mut core::ffi::c_void)));
    }
    Ok(plaintext)
}

fn load_saved_logins() -> Result<Vec<LoginEntry>, String> {
    let path = password_database_path();
    if !path.exists() {
        return Ok(Vec::new());
    }
    let stored = fs::read(path)
        .map_err(|error| format!("Не удалось прочитать зашифрованную базу паролей: {error}"))?;
    let mut plaintext = unprotect_login_bytes(&stored)?;
    let parsed = parse_firefox_login_csv(&plaintext);
    plaintext.zeroize();
    parsed
}

fn save_login_database(entries: &[LoginEntry]) -> Result<(), String> {
    if entries.is_empty() {
        return Ok(());
    }

    let mut writer = csv::WriterBuilder::new().from_writer(Vec::new());
    writer.write_record(["url", "username", "password"])
        .map_err(|error| format!("Не удалось подготовить базу паролей: {error}"))?;
    for entry in entries {
        writer.write_record([&entry.origin, &entry.username, &entry.password])
            .map_err(|error| format!("Не удалось подготовить запись пароля: {error}"))?;
    }
    let mut plaintext = writer.into_inner()
        .map_err(|error| format!("Не удалось завершить базу паролей: {error}"))?;
    let encrypted = protect_login_bytes(&mut plaintext)?;

    let mut stored = b"RUSTVLOGIN1".to_vec();
    stored.extend_from_slice(&encrypted);
    let path = password_database_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Не удалось создать папку профиля: {error}"))?;
    }
    fs::write(path, stored)
        .map_err(|error| format!("Не удалось записать зашифрованную базу паролей: {error}"))
}


fn update_site_widgets_toolbar_button(settings: &serde_json::Value) {
    let enabled = settings.get("siteWidgetsEnabled")
        .and_then(|value| value.as_bool()).unwrap_or(true);
    let has_widgets = settings.get("widgets")
        .and_then(|value| value.as_object())
        .map(|widgets| widgets.values().any(|value| value.as_bool() == Some(true)))
        .unwrap_or(true);
    let position = settings.get("siteWidgetPosition")
        .and_then(|value| value.as_str()).unwrap_or("toolbar");
    SITE_WIDGETS_TOOLBAR_BUTTON.store(
        enabled && has_widgets && position == "toolbar",
        Ordering::Relaxed,
    );
}

fn mouse_navigation_direction(button: u16) -> Option<bool> {
    match button {
        1 => Some(false), // XBUTTON1: the nearer thumb button, Back.
        2 => Some(true),  // XBUTTON2: the farther thumb button, Forward.
        _ => None,
    }
}

fn weather_effect_mode(settings: &serde_json::Value) -> u8 {
    match settings.get("weatherEffectMode").and_then(|value| value.as_str()).unwrap_or("home") {
        "off" => 0,
        "toolbar" => 1,
        "both" => 2,
        _ => 3,
    }
}

fn weather_effect_kind(code: i64, is_day: bool) -> u8 {
    if code < 0 { return 0; }
    match code {
        95..=99 => 3,                 // Thunderstorm
        71..=77 | 85..=86 => 2,       // Snow
        45 | 48 => 4,                 // Fog
        51..=67 | 80..=82 => 1,       // Rain / drizzle / showers
        1 => 7,                       // Mostly sunny / partly cloudy
        2..=3 => 5,                    // Cloudy
        0 if is_day => 6,              // Sunny
        0 => 8,                        // Clear night
        _ => 0,
    }
}

fn weather_effect_menus_enabled(settings: &serde_json::Value) -> bool {
    settings.get("weatherEffectsMenus").and_then(|value| value.as_bool()).unwrap_or(false)
}

fn weather_effect_frame() -> i32 {
    SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .wrapping_div(33) as i32
}

fn default_newtab_settings() -> serde_json::Value {
    serde_json::json!({
        "settingsVersion": 9,
        "widgets": { "clock": true, "weather": true, "photo": false, "todo": false, "timer": false, "links": false },
        "widgetSizes": { "clock": { "width": 1.0, "height": 1.0 }, "weather": { "width": 1.0, "height": 1.0 }, "photo": { "width": 1.0, "height": 1.0 }, "todo": { "width": 1.0, "height": 1.0 }, "timer": { "width": 1.0, "height": 1.0 }, "links": { "width": 1.0, "height": 1.0 } },
        "iconImage": "", "photoImage": "", "tasks": [], "links": [], "widgetOrder": [], "iconSize": 29,
        "siteWidgetsEnabled": true, "siteWidgetPosition": "toolbar", "weatherEffectMode": "home", "weatherEffectsMenus": false, "scrollbarDelay": 2, "adblockEnabled": true,
        "widgetWidth": 280, "widgetHeight": 210
    })
}

fn load_newtab_settings() -> serde_json::Value {
    let path = settings_path().with_file_name("newtab-settings.json");
    let stored = fs::read_to_string(path)
        .ok()
        .and_then(|content| serde_json::from_str::<serde_json::Value>(&content).ok())
        .unwrap_or_else(default_newtab_settings);
    sanitize_newtab_settings(&stored)
}

fn sanitize_newtab_settings(value: &serde_json::Value) -> serde_json::Value {
    let defaults = default_newtab_settings();
    // Version 6 restores the classic home-page geometry. Older saved widget
    // scales came from the temporary movable board and should migrate to 1x.
    let reset_legacy_widget_layout = value.get("settingsVersion")
        .and_then(|item| item.as_u64()).unwrap_or(0) < 6;
    let widget_value = value.get("widgets").unwrap_or(&defaults["widgets"]);
    let widgets = serde_json::json!({
        "clock": widget_value.get("clock").and_then(|v| v.as_bool()).unwrap_or(true),
        "weather": widget_value.get("weather").and_then(|v| v.as_bool()).unwrap_or(true),
        "photo": widget_value.get("photo").and_then(|v| v.as_bool()).unwrap_or(false),
        "todo": widget_value.get("todo").and_then(|v| v.as_bool()).unwrap_or(false),
        "timer": widget_value.get("timer").and_then(|v| v.as_bool()).unwrap_or(false),
        "links": widget_value.get("links").and_then(|v| v.as_bool()).unwrap_or(false)
    });
    let image = |key: &str| -> String {
        value.get(key).and_then(|v| v.as_str())
            .filter(|data| data.starts_with("data:image/jpeg;base64,") && data.len() <= 520_000)
            .unwrap_or("")
            .to_string()
    };
    let tasks: Vec<serde_json::Value> = value.get("tasks").and_then(|v| v.as_array())
        .map(|items| items.iter().take(40).filter_map(|item| {
            let text = item.get("text").and_then(|v| v.as_str())?.trim();
            if text.is_empty() { return None; }
            let text: String = text.chars().take(140).collect();
            Some(serde_json::json!({
                "text": text,
                "done": item.get("done").and_then(|v| v.as_bool()).unwrap_or(false)
            }))
        }).collect())
        .unwrap_or_default();
    let links: Vec<serde_json::Value> = value.get("links").and_then(|v| v.as_array())
        .map(|items| items.iter().take(24).filter_map(|item| {
            let raw_url = item.get("url").and_then(|v| v.as_str())?.trim();
            let parsed = Url::parse(raw_url).ok()?;
            if !matches!(parsed.scheme(), "http" | "https") { return None; }
            let fallback_title = parsed.host_str().unwrap_or("Ссылка");
            let title = item.get("title").and_then(|v| v.as_str()).unwrap_or(fallback_title);
            let title: String = title.chars().take(40).collect();
            Some(serde_json::json!({ "title": title, "url": parsed.to_string() }))
        }).collect())
        .unwrap_or_default();
    let delay = value.get("scrollbarDelay").and_then(|v| v.as_u64()).unwrap_or(2).clamp(1, 5);
    let site_widget_position = value.get("siteWidgetPosition").and_then(|v| v.as_str())
        .filter(|position| ["toolbar", "right-middle", "top-right"].contains(position))
        .unwrap_or("toolbar");
    let weather_mode = value.get("weatherEffectMode").and_then(|v| v.as_str())
        .filter(|mode| ["home", "toolbar", "both", "off"].contains(mode))
        .unwrap_or("home");
    let weather_menus = value.get("weatherEffectsMenus").and_then(|v| v.as_bool()).unwrap_or(false);
    let widget_width = value.get("widgetWidth").and_then(|v| v.as_u64()).unwrap_or(280).clamp(180, 420);
    let widget_height = value.get("widgetHeight").and_then(|v| v.as_u64()).unwrap_or(210).clamp(140, 360);
    let mut widget_sizes = serde_json::Map::new();
    for name in ["clock", "weather", "photo", "todo", "timer", "links"] {
        let source = value.get("widgetSizes").and_then(|sizes| sizes.get(name));
        let dimension = |key: &str| {
            if reset_legacy_widget_layout {
                1.0
            } else {
                source.and_then(|item| item.get(key)).and_then(|item| item.as_f64())
                    .filter(|number| number.is_finite()).unwrap_or(1.0).clamp(0.5, 5.0)
            }
        };
        widget_sizes.insert(name.to_string(), serde_json::json!({
            "width": dimension("width"),
            "height": dimension("height")
        }));
    }
    let widget_order: Vec<String> = {
        let mut order = Vec::new();
        if let Some(items) = value.get("widgetOrder").and_then(|v| v.as_array()) {
            for item in items {
                let Some(name) = item.as_str() else { continue; };
                if ["clock", "weather", "photo", "todo", "timer", "links"].contains(&name)
                    && !order.iter().any(|saved| saved == name) {
                    order.push(name.to_string());
                }
            }
        }
        order
    };
    serde_json::json!({
        "settingsVersion": 9,
        "widgets": widgets,
        "widgetSizes": serde_json::Value::Object(widget_sizes),
        "iconSize": value.get("iconSize").and_then(|v| v.as_u64()).unwrap_or(29).clamp(16, 64),
        "iconImage": image("iconImage"),
        "photoImage": image("photoImage"),
        "tasks": tasks,
        "links": links,
        "widgetOrder": widget_order,
        "siteWidgetsEnabled": value.get("siteWidgetsEnabled").and_then(|v| v.as_bool()).unwrap_or(true),
        "siteWidgetPosition": site_widget_position,
        "weatherEffectMode": weather_mode,
        "weatherEffectsMenus": weather_menus,
        "scrollbarDelay": delay,
        "adblockEnabled": value.get("adblockEnabled").and_then(|v| v.as_bool()).unwrap_or(true),
        "widgetWidth": widget_width,
        "widgetHeight": widget_height
    })
}

fn load_adblock_setting() -> bool {
    load_newtab_settings().get("adblockEnabled")
        .and_then(|value| value.as_bool()).unwrap_or(true)
}

fn scrollbar_hide_delay() -> u32 {
    load_newtab_settings().get("scrollbarDelay")
        .and_then(|value| value.as_u64()).unwrap_or(2).clamp(1, 5) as u32
}

fn browser_ui_script(delay: u32, adblock_enabled: bool) -> String {
    let script = r#"(function(){
      window.__rustvScrollbarDelay=__RUSTV_SCROLL_DELAY__;
      window.__rustvInitialAdblock=__RUSTV_ADBLOCK_ENABLED__;
      if(window.__rustvScrollReady){
        if(window.__rustvSetScrollbarDelay)window.__rustvSetScrollbarDelay(__RUSTV_SCROLL_DELAY__);
        if(window.__rustvSetAdblockEnabled)window.__rustvSetAdblockEnabled(__RUSTV_ADBLOCK_ENABLED__);
        return;
      }
      window.__rustvScrollReady=true;

      // Send privacy preferences before the page's own scripts run.
      const setPrivacySignal=(name,value)=>{
        try{
          const prototype=Object.getPrototypeOf(navigator);
          const descriptor=Object.getOwnPropertyDescriptor(prototype,name);
          if(!descriptor||descriptor.configurable){
            Object.defineProperty(prototype,name,{
              configurable:false,
              enumerable:true,
              get:()=>value
            });
          }else{
            Object.defineProperty(navigator,name,{
              configurable:false,
              enumerable:true,
              get:()=>value
            });
          }
        }catch(_){}
      };
      setPrivacySignal('doNotTrack','1');
      setPrivacySignal('globalPrivacyControl',true);

      // Hide native scrollbars completely. A separate overlay indicator is
      // painted above the page, so it never reserves layout width or adds a track.
      var scrollStyle=document.createElement('style');
      scrollStyle.id='rustv-auto-scrollbar-style';
      scrollStyle.textContent=
        'html,html *{scrollbar-width:none!important;scrollbar-color:transparent transparent!important}'
        +'html::-webkit-scrollbar,html *::-webkit-scrollbar{width:0!important;height:0!important;display:none!important;background:transparent!important}'
        +'html::-webkit-scrollbar-button,html *::-webkit-scrollbar-button{display:none!important;width:0!important;height:0!important}'
        +'html::-webkit-scrollbar-track,html *::-webkit-scrollbar-track,html::-webkit-scrollbar-track-piece,html *::-webkit-scrollbar-track-piece{background:transparent!important;box-shadow:none!important;border:0!important}'
        +'html::-webkit-scrollbar-corner,html *::-webkit-scrollbar-corner,html::-webkit-resizer,html *::-webkit-resizer{display:none!important;background:transparent!important}';
      var attachScrollStyle=function(){
        var root=document.documentElement;
        if(root&&!document.getElementById('rustv-auto-scrollbar-style'))root.appendChild(scrollStyle);
      };
      if(document.documentElement)attachScrollStyle();
      else document.addEventListener('DOMContentLoaded',attachScrollStyle,{once:true});

      var scrollOverlay=document.createElement('div');
      scrollOverlay.id='rustv-scrollbar-overlay';
      scrollOverlay.style.cssText='position:fixed!important;top:0!important;right:0!important;width:8px!important;height:100vh!important;z-index:2147483647!important;pointer-events:none!important;opacity:0!important;transition:opacity .16s ease!important;contain:strict!important;';
      var scrollShadow=scrollOverlay.attachShadow({mode:'open'});
      var scrollThumb=document.createElement('div');
      scrollThumb.style.cssText='position:absolute;top:0;right:0;width:8px;height:18px;border-radius:8px;background:linear-gradient(to right,transparent 3px,rgba(170,180,199,.78) 3px,rgba(170,180,199,.78) 5px,transparent 5px);pointer-events:auto;touch-action:none;cursor:default;';
      scrollShadow.appendChild(scrollThumb);
      var attachScrollOverlay=function(){
        if(document.documentElement&&!document.getElementById('rustv-scrollbar-overlay')){
          document.documentElement.appendChild(scrollOverlay);
        }
      };
      if(document.documentElement)attachScrollOverlay();
      else document.addEventListener('DOMContentLoaded',attachScrollOverlay,{once:true});

      var scrollTimer=0;
      var activeScroller=null;
      var dragState=null;
      var findScroller=function(target){
        var root=document.scrollingElement||document.documentElement;
        if(!target||target===window||target===document||target===document.documentElement||target===document.body)return root;
        var node=target instanceof Element?target:null;
        while(node&&node!==document.documentElement&&node!==document.body){
          var style=window.getComputedStyle(node);
          if(/auto|scroll|overlay/.test(style.overflowY)&&node.scrollHeight>node.clientHeight+1)return node;
          node=node.parentElement;
        }
        return root;
      };
      var measureScroller=function(scroller){
        if(!scroller)return null;
        var root=document.scrollingElement||document.documentElement;
        var isRoot=scroller===root||scroller===document.documentElement||scroller===document.body;
        var top=0,right=0,height=0,scrollTop=0,scrollHeight=0,clientHeight=0;
        if(isRoot){
          top=0;
          right=0;
          height=Math.max(1,window.innerHeight);
          scrollTop=window.scrollY||root.scrollTop||(document.body&&document.body.scrollTop)||0;
          scrollHeight=Math.max(root.scrollHeight,document.body?document.body.scrollHeight:0);
          clientHeight=height;
        }else{
          var rect=scroller.getBoundingClientRect();
          if(rect.width<=0||rect.height<=0)return null;
          top=rect.top;
          right=Math.max(0,window.innerWidth-rect.right);
          height=rect.height;
          scrollTop=scroller.scrollTop;
          scrollHeight=scroller.scrollHeight;
          clientHeight=scroller.clientHeight;
        }
        var maxScroll=scrollHeight-clientHeight;
        if(maxScroll<=1||height<=1)return null;
        var thumbHeight=Math.min(height,Math.max(18,height*clientHeight/scrollHeight*0.72));
        var travel=Math.max(0,height-thumbHeight);
        var thumbTop=travel*Math.max(0,Math.min(1,scrollTop/maxScroll));
        return {element:isRoot?root:scroller,isRoot:isRoot,top:top,right:right,height:height,scrollTop:scrollTop,maxScroll:maxScroll,thumbHeight:thumbHeight,thumbTop:thumbTop,travel:travel};
      };
      var renderScrollbar=function(scroller){
        var info=measureScroller(scroller);
        if(!info){
          scrollOverlay.style.setProperty('opacity','0','important');
          return null;
        }
        scrollOverlay.style.setProperty('top',info.top+'px','important');
        scrollOverlay.style.setProperty('right',info.right+'px','important');
        scrollOverlay.style.setProperty('height',info.height+'px','important');
        scrollThumb.style.height=info.thumbHeight+'px';
        scrollThumb.style.transform='translateY('+info.thumbTop+'px)';
        return info;
      };
      var showScrollbar=function(event){
        var scroller=findScroller(event&&event.target);
        var info=renderScrollbar(scroller);
        if(!info)return;
        activeScroller=scroller;
        scrollOverlay.style.setProperty('opacity','1','important');
        clearTimeout(scrollTimer);
        scrollTimer=setTimeout(function(){
          scrollOverlay.style.setProperty('opacity','0','important');
        },Math.max(1,Math.min(5,Number(window.__rustvScrollbarDelay)||2))*1000);
      };
      window.__rustvSetScrollbarDelay=function(value){
        window.__rustvScrollbarDelay=Math.max(1,Math.min(5,Number(value)||2));
        clearTimeout(scrollTimer);
        scrollOverlay.style.setProperty('opacity','0','important');
      };
      window.addEventListener('scroll',showScrollbar,{passive:true,capture:true});
      window.addEventListener('resize',function(){
        if(activeScroller)renderScrollbar(activeScroller);
      },{passive:true});

      // Keep the thin overlay usable as a draggable scrollbar without creating
      // a visible rail or intercepting clicks elsewhere on the page.
      scrollThumb.addEventListener('pointerdown',function(event){
        if(event.button!==0||!activeScroller)return;
        var info=measureScroller(activeScroller);
        if(!info||info.travel<=0)return;
        dragState={pointerId:event.pointerId,startY:event.clientY,startScroll:info.scrollTop,maxScroll:info.maxScroll,travel:info.travel,element:info.element,isRoot:info.isRoot};
        try{scrollThumb.setPointerCapture(event.pointerId);}catch(_){}
        event.preventDefault();
      });
      scrollThumb.addEventListener('pointermove',function(event){
        if(!dragState||event.pointerId!==dragState.pointerId)return;
        var next=dragState.startScroll+(event.clientY-dragState.startY)*dragState.maxScroll/dragState.travel;
        if(dragState.isRoot)window.scrollTo(0,next);
        else dragState.element.scrollTop=next;
        renderScrollbar(activeScroller);
        clearTimeout(scrollTimer);
        scrollOverlay.style.setProperty('opacity','1','important');
        scrollTimer=setTimeout(function(){scrollOverlay.style.setProperty('opacity','0','important');},Math.max(1,Math.min(5,Number(window.__rustvScrollbarDelay)||2))*1000);
      });
      var endScrollbarDrag=function(event){
        if(dragState&&event.pointerId===dragState.pointerId)dragState=null;
      };
      scrollThumb.addEventListener('pointerup',endScrollbarDrag);
      scrollThumb.addEventListener('pointercancel',endScrollbarDrag);
      scrollThumb.addEventListener('lostpointercapture',function(){dragState=null;});

      var adStyle=document.createElement('style');
      adStyle.id='rustv-adblock-style';
      adStyle.disabled=!window.__rustvInitialAdblock;
      adStyle.textContent='ytd-display-ad-renderer,ytd-promoted-sparkles-web-renderer,ytd-in-feed-ad-layout-renderer,ytd-promoted-video-renderer,ytd-ad-slot-renderer,ytd-action-companion-ad-renderer,#player-ads,#masthead-ad,.video-ads,.ytp-ad-overlay-container,.ytp-ad-text,.ytp-ad-skip-button-container,ins.adsbygoogle,.adsbygoogle,[data-ad-client],[data-ad-slot],[data-advertisement],[data-ad-unit],[data-ad-container],[data-testid*="ad-slot" i],[data-testid*="sponsored" i],[aria-label*="sponsored" i],[aria-label*="advertisement" i],.advertisement,.advertising,.ad-container,.ad-wrapper,.ad-slot,.ad-banner,.sponsored-content,.sponsored-post,.promoted-content,.paid-content,[class*="ad-container" i],[class*="ad-wrapper" i],[class*="ad-slot" i],[class*="sponsored-content" i],[id^="google_ads_iframe"],[id^="div-gpt-ad"],[id*="ad-container" i],[id*="ad_slot" i],iframe[src*="doubleclick.net"],iframe[src*="googlesyndication.com"],iframe[src*="adservice.google.com"]{display:none!important;visibility:hidden!important}';
      window.__rustvSetAdblockEnabled=function(enabled){
        var active=!!enabled;
        window.__rustvInitialAdblock=active;
        adStyle.disabled=!active;
        if(active&&!adStyle.isConnected&&(document.head||document.documentElement)){
          (document.head||document.documentElement).appendChild(adStyle);
        }
        var easyStyle=document.getElementById('rustv-easylist-cosmetic-style');
        if(easyStyle)easyStyle.disabled=!active;
        var genericStyle=document.getElementById('rustv-generic-cosmetic-style');
        if(genericStyle)genericStyle.disabled=!active;
        if(!active){
          if(window.__rustvAdblockObserver){
            try{window.__rustvAdblockObserver.disconnect();}catch(_){}
            window.__rustvAdblockObserver=null;
          }
          if(window.__rustvProceduralObserver){
            try{window.__rustvProceduralObserver.disconnect();}catch(_){}
            window.__rustvProceduralObserver=null;
          }
          window.__rustvAdblockScannerStarted=false;
          window.__rustvProceduralStarted=false;
        }
      };
      var attachAdStyle=function(){
        if(!adStyle.isConnected&&(document.head||document.documentElement))(document.head||document.documentElement).appendChild(adStyle);
        window.__rustvSetAdblockEnabled(window.__rustvInitialAdblock);
      };
      if(document.head||document.documentElement)attachAdStyle();
      else document.addEventListener('DOMContentLoaded',attachAdStyle,{once:true});
    })();"#;
    script
        .replace("__RUSTV_SCROLL_DELAY__", &delay.to_string())
        .replace("__RUSTV_ADBLOCK_ENABLED__", if adblock_enabled { "true" } else { "false" })
}
fn inject_browser_ui_script(webview: &ICoreWebView2, delay: u32, adblock_enabled: bool) {
    let script = HSTRING::from(browser_ui_script(delay, adblock_enabled));
    let completed = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(
        Box::new(|_error, _script_id| Ok(()))
    );
    unsafe {
        let _ = webview.AddScriptToExecuteOnDocumentCreated(&script, &completed);
        let runtime = format!(
            "if(window.__rustvSetScrollbarDelay)window.__rustvSetScrollbarDelay({delay});if(window.__rustvSetAdblockEnabled)window.__rustvSetAdblockEnabled({adblock_enabled});"
        );
        let handler = ExecuteScriptCompletedHandler::create(Box::new(|_error, _result| Ok(())));
        let _ = webview.ExecuteScript(&HSTRING::from(runtime), &handler);
    }
}

fn procedural_cosmetics_script(filters: &[String]) -> String {
    let json = serde_json::to_string(filters).unwrap_or_else(|_| "[]".to_string());
    const SCRIPT: &str = r#"(() => {
      const encoded = __RUSTV_PROCEDURAL_FILTERS__;
      if (!Array.isArray(encoded) || !encoded.length || window.__rustvProceduralStarted) return;
      window.__rustvProceduralStarted = true;

      const rules = [];
      for (const item of encoded.slice(0, 24)) {
        try {
          const rule = JSON.parse(item);
          if (rule && Array.isArray(rule.selector) && rule.selector.length) rules.push(rule);
        } catch (_) {}
      }
      if (!rules.length) return;

      const parseRegex = raw => {
        if (typeof raw !== "string" || raw.length > 700 || raw[0] !== "/") return null;
        const end = raw.lastIndexOf("/");
        if (end <= 0) return null;
        const flags = raw.slice(end + 1).replace(/[^imsu]/g, "");
        try { return new RegExp(raw.slice(1, end), flags); } catch (_) { return null; }
      };
      const unquote = raw => {
        const value = String(raw || "").trim();
        if (value.length >= 2 &&
            ((value[0] === '"' && value[value.length - 1] === '"') ||
             (value[0] === "'" && value[value.length - 1] === "'"))) {
          return value.slice(1, -1);
        }
        return value;
      };
      const matchesValue = (actual, expected, substring) => {
        const value = String(actual ?? "");
        const pattern = unquote(expected);
        const regex = parseRegex(pattern);
        if (regex) return regex.test(value);
        return substring
          ? value.toLocaleLowerCase().includes(pattern.toLocaleLowerCase())
          : value === pattern;
      };
      const declaration = (raw, separator) => {
        const index = String(raw || "").indexOf(separator);
        if (index <= 0) return null;
        return {
          name: unquote(raw.slice(0, index)),
          value: unquote(raw.slice(index + 1))
        };
      };
      const matchesPath = arg => {
        const path = location.pathname + location.search;
        return matchesValue(path, arg, true);
      };
      const testOperator = (element, operator) => {
        if (!element || !operator || typeof operator.type !== "string") return false;
        const arg = String(operator.arg ?? "");
        switch (operator.type) {
          case "css-selector":
            try { return element.matches(arg); } catch (_) { return false; }
          case "has-text":
            return matchesValue(element.textContent || "", arg, true);
          case "matches-attr": {
            const pair = declaration(arg, "=");
            if (!pair) {
              const name = unquote(arg);
              return !!name && element.hasAttribute(name);
            }
            if (!element.hasAttribute(pair.name)) return false;
            return matchesValue(element.getAttribute(pair.name), pair.value, false);
          }
          case "matches-css":
          case "matches-css-before":
          case "matches-css-after": {
            const pair = declaration(arg, ":");
            if (!pair || !pair.name) return false;
            const pseudo = operator.type === "matches-css-before" ? "::before"
              : operator.type === "matches-css-after" ? "::after" : null;
            try {
              const computed = getComputedStyle(element, pseudo);
              return matchesValue(computed.getPropertyValue(pair.name), pair.value, false);
            } catch (_) { return false; }
          }
          case "matches-path":
            return matchesPath(arg);
          case "min-text-length": {
            const minimum = Number(arg);
            return Number.isFinite(minimum) && minimum >= 0 &&
              String(element.textContent || "").length >= minimum;
          }
          case "upward": {
            if (/^\d+$/.test(arg)) {
              let current = element;
              const count = Math.min(20, Number(arg));
              for (let i = 0; i < count && current; i++) current = current.parentElement;
              return !!current;
            }
            try { return !!element.parentElement?.closest(arg); } catch (_) { return false; }
          }
          case "xpath": {
            try {
              const result = document.evaluate(arg, element, null, XPathResult.BOOLEAN_TYPE, null);
              return !!result.booleanValue;
            } catch (_) { return false; }
          }
          default:
            return false;
        }
      };
      const applyAction = (element, action) => {
        if (!element || !element.isConnected) return;
        if (!action || typeof action.type !== "string") {
          element.style.setProperty("display", "none", "important");
          return;
        }
        const arg = String(action.arg ?? "");
        switch (action.type) {
          case "remove":
            element.remove();
            break;
          case "style":
            if (arg.length <= 1200) element.style.cssText += ";" + arg;
            break;
          case "remove-attr":
            if (/^[a-zA-Z_:][a-zA-Z0-9_.:-]{0,100}$/.test(arg)) element.removeAttribute(arg);
            break;
          case "remove-class":
            if (/^[a-zA-Z_-][a-zA-Z0-9_-]{0,100}$/.test(arg)) element.classList.remove(arg);
            break;
          default:
            element.style.setProperty("display", "none", "important");
            break;
        }
      };

      const processRoot = (root, limit) => {
        if (!root || root.nodeType !== 1 || typeof root.querySelectorAll !== "function") return;
        let budget = limit;
        for (const rule of rules) {
          if (budget <= 0) break;
          const operators = rule.selector;
          const base = operators.find(op => op && op.type === "css-selector" && typeof op.arg === "string");
          if (!base || !base.arg || base.arg.length > 900) continue;
          const pathOperators = operators.filter(op => op && op.type === "matches-path");
          if (pathOperators.some(op => !matchesPath(String(op.arg || "")))) continue;

          let candidates;
          try {
            candidates = [];
            if (root.matches(base.arg)) candidates.push(root);
            const found = root.querySelectorAll(base.arg);
            const remaining = Math.max(0, budget - candidates.length);
            for (let i = 0; i < found.length && i < remaining; i++) candidates.push(found[i]);
          } catch (_) { continue; }

          for (const candidate of candidates) {
            if (budget-- <= 0) break;
            let subject = candidate;
            let matched = true;
            for (const operator of operators) {
              if (!operator || operator.type === "css-selector" || operator.type === "matches-path") continue;
              if (operator.type === "upward") {
                const arg = String(operator.arg || "");
                if (/^\d+$/.test(arg)) {
                  let current = subject;
                  for (let i = 0; i < Math.min(20, Number(arg)) && current; i++) current = current.parentElement;
                  subject = current;
                  if (!subject) matched = false;
                } else {
                  try { subject = subject.parentElement?.closest(arg) || null; }
                  catch (_) { subject = null; }
                  if (!subject) matched = false;
                }
                if (!matched) break;
              } else if (!testOperator(subject, operator)) {
                matched = false;
                break;
              }
            }
            if (matched) applyAction(subject, rule.action);
          }
        }
      };

      const root = document.documentElement;
      if (!root) return;
      // Do the initial procedural pass only when the page is idle. On older
      // runtimes use a delayed task so navigation and first paint get priority.
      const runInitial = () => processRoot(root, 32);
      if (typeof window.requestIdleCallback === "function") {
        window.requestIdleCallback(runInitial, { timeout: 1400 });
      } else {
        window.setTimeout(runInitial, 220);
      }

      // Keep dynamic-page work small and idle-scheduled. These rules are
      // supplementary; network filtering and static CSS cosmetics are immediate.
      let observer = null;
      let timer = 0;
      let cycles = 0;
      let pending = [];
      const flush = () => {
        timer = 0;
        cycles++;
        const batch = pending.splice(0, 2);
        let budget = 8;
        for (const node of batch) {
          if (budget <= 0) break;
          if (!node || node.nodeType !== 1) continue;
          const amount = Math.min(3, budget);
          processRoot(node, amount);
          budget -= amount;
        }
        if (pending.length && cycles < 3) queueFlush();
        if (cycles >= 3 && observer) observer.disconnect();
      };
      const queueFlush = () => {
        if (timer || cycles >= 3 || !pending.length) return;
        timer = window.setTimeout(() => {
          timer = -1;
          const run = () => flush();
          if (typeof window.requestIdleCallback === "function") {
            window.requestIdleCallback(run, { timeout: 1400 });
          } else {
            run();
          }
        }, 720);
      };
      observer = new MutationObserver(records => {
        const recordLimit = Math.min(records.length, 6);
        for (let index = 0; index < recordLimit; index++) {
          const record = records[index];
          for (const node of record.addedNodes) {
            if (pending.length >= 2) break;
            if (node && node.nodeType === 1) pending.push(node);
          }
          if (pending.length >= 2) break;
        }
        queueFlush();
      });
      observer.observe(root, { childList: true, subtree: true });
      window.__rustvProceduralObserver = observer;
    })();"#;
    SCRIPT.replace("__RUSTV_PROCEDURAL_FILTERS__", &json)
}

fn build_adblock_engine() -> Engine {
        let mut filters = FilterSet::new(false);
        filters.add_filter_list(
            include_str!("../assets/easylist.txt").to_string(),
            ParseOptions::default(),
        );
        filters.add_filter_list(
            include_str!("../assets/easyprivacy.txt").to_string(),
            ParseOptions::default(),
        );
        // AdGuard Russian filter adds current site-specific cosmetic and network
        // rules for Russian-language sites, including Mail.ru properties.
        // The engine safely ignores syntax it does not implement.
        filters.add_filter_list(
            include_str!("../assets/adguard-russian-filter.txt").to_string(),
            ParseOptions::default(),
        );
        // uBlock filters complements EasyList with generic first-party ad
        // containers and cosmetic rules used by modern sites.
        filters.add_filter_list(
            include_str!("../assets/ublock-filters.txt").to_string(),
            ParseOptions::default(),
        );
        // RU AdList's upstream advblock.txt is a manifest containing %include
        // directives, which the filter parser intentionally treats as invalid
        // lines. Bundle its component lists flattened in the original upstream
        // order so Russian-site network and cosmetic rules are actually loaded.
        filters.add_filter_list(
            include_str!("../assets/ruadlist.txt").to_string(),
            ParseOptions::default(),
        );
        // Sentry's browser SDK is delivered from a dedicated CDN and was not
        // covered consistently by the bundled general-purpose snapshots.
        // Limit these rules to third-party script and event-upload traffic.
        filters.add_filter_list(
            "||sentry-cdn.com^$third-party,script\n||sentry.io^$third-party,xmlhttprequest,fetch\n".to_string(),
            ParseOptions::default(),
        );
        let mut engine = Engine::new_with_filter_set(filters);
        // Scriptlet rules such as ##+js(aopr, ...) are not CSS selectors.
        // Without their resource implementations, adblock-rust parses the
        // rules but cannot inject the matching page scripts.
        let scriptlet_resources = load_ubo_scriptlet_resources();
        engine.use_resources(scriptlet_resources);
        engine
}

#[allow(deprecated)]
fn load_ubo_scriptlet_resources() -> Vec<adblock::resources::Resource> {
    // The resource assembler currently accepts the legacy uBlock scriptlets
    // source as a file. Materialize the bundled 68 KB asset only for this
    // one-time background initialization, then remove the temporary file.
    let path = std::env::temp_dir().join(format!(
        "rustv-browser-scriptlets-{}.js",
        std::process::id()
    ));
    if fs::write(&path, include_str!("../assets/ubo-scriptlets.js")).is_err() {
        return Vec::new();
    }
    let resources = adblock::resources::resource_assembler::assemble_scriptlet_resources(&path);
    let _ = fs::remove_file(&path);
    resources
}

fn initialize_adblock_engine_async() {
    if ADBLOCK_ENGINE.get().is_some() { return; }
    if ADBLOCK_ENGINE_INIT_STARTED.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_err() {
        return;
    }
    if std::thread::Builder::new()
        .name("RustV adblock initialization".to_string())
        .spawn(|| {
            // Build the large filter engine below normal priority. Parsing filter
            // lists must not compete with WebView2's UI/render threads on low-end CPUs.
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }
            let _ = ADBLOCK_ENGINE.get_or_init(build_adblock_engine);
        })
        .is_err()
    {
        ADBLOCK_ENGINE_INIT_STARTED.store(false, Ordering::Release);
    }
}

fn is_known_ad_request(uri: &str) -> bool {
    let Ok(parsed) = Url::parse(uri) else { return false; };
    let Some(host) = parsed.host_str() else { return false; };
    const AD_HOSTS: &[&str] = &[
        "doubleclick.net", "googlesyndication.com", "googleadservices.com",
        "adservice.google.com", "adnxs.com", "criteo.com", "criteo.net",
        "taboola.com", "outbrain.com", "pubmatic.com", "rubiconproject.com",
        "openx.net", "adsrvr.org", "smartadserver.com", "amazon-adsystem.com",
        "adform.net", "adroll.com", "sharethrough.com", "indexexchange.com",
        "casalemedia.com", "scorecardresearch.com", "advertising.com",
        "adtechus.com", "adzerk.net", "bidswitch.net", "bidr.io",
        "bluekai.com", "demdex.net", "krxd.net", "moatads.com",
        "quantserve.com", "serving-sys.com", "yieldmo.com", "media.net",
        "inmobi.com", "applovin.com", "vungle.com", "tapad.com",
        // Dedicated advertising platforms and recommendation widgets.
        "adfox.ru", "adriver.ru", "smi2.net", "relap.io",
        // Dedicated advertising/recommendation endpoints used by Mail.ru.
        "ad.mail.ru", "media-advcycle.imgsmail.ru", "relap.mail.ru", "smartmedia.mail.ru",
    ];
    AD_HOSTS.iter().any(|domain| {
        if host.eq_ignore_ascii_case(domain) {
            return true;
        }
        let suffix_start = host.len().saturating_sub(domain.len());
        suffix_start > 0
            && host.as_bytes().get(suffix_start - 1) == Some(&b'.')
            && host[suffix_start..].eq_ignore_ascii_case(domain)
    })
}

fn should_block_ad_request(filter_blocked: bool, engine_ready: bool, uri: &str) -> bool {
    filter_blocked || (!engine_ready && is_known_ad_request(uri))
}

fn install_ad_request_filter(
    webview: &ICoreWebView2,
    environment: ICoreWebView2Environment,
    last_valid_source: Arc<Mutex<String>>,
) {
    if ADBLOCK_ENABLED.load(Ordering::Relaxed) {
        initialize_adblock_engine_async();
    }

    unsafe {
        // Prefer the extended source-kind filter, but always install the base filter
        // if the runtime does not expose it or the call itself fails.
        let extended_filter_added = if let Ok(webview22) = webview.cast::<ICoreWebView2_22>() {
            webview22.AddWebResourceRequestedFilterWithRequestSourceKinds(
                w!("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            ).is_ok()
        } else {
            false
        };
        if !extended_filter_added {
            let _ = webview.AddWebResourceRequestedFilter(
                w!("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            );
        }

        let handler = WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
            let (Some(sender), Some(args)) = (sender, args) else {
                return Ok(());
            };
            let Ok(request_args) = args.Request() else {
                return Ok(());
            };

            let mut raw_uri = PWSTR::null();
            if request_args.Uri(&mut raw_uri).is_err() {
                return Ok(());
            }
            let uri = take_wide_string(raw_uri);
            if !(uri.starts_with("http://") || uri.starts_with("https://")) {
                return Ok(());
            }

            // Tell sites that this browser requests no tracking and opts out of
            // sale/sharing where the site or service honors these signals.
            if let Ok(headers) = unsafe { request_args.Headers() } {
                let _ = unsafe { headers.SetHeader(w!("DNT"), w!("1")) };
                let _ = unsafe { headers.SetHeader(w!("Sec-GPC"), w!("1")) };
            }
            // Privacy signals remain active even if the user turns ad blocking off.
            if !ADBLOCK_ENABLED.load(Ordering::Relaxed) {
                return Ok(());
            }

            let mut raw_method = PWSTR::null();
            let method = if request_args.Method(&mut raw_method).is_ok() {
                take_wide_string(raw_method).to_ascii_lowercase()
            } else {
                "get".to_string()
            };

            let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_OTHER;
            let _ = args.ResourceContext(&mut context);

            let mut raw_source = PWSTR::null();
            let reported_source = if sender.Source(&mut raw_source).is_ok() {
                take_wide_string(raw_source)
            } else {
                String::new()
            };
            // Source() normally reports the top-level page. For inherited
            // about:blank frames, keep the last real HTTP(S) page URL from
            // SourceChanged rather than treating every request as first-party.
            let source_url = if reported_source.starts_with("http://")
                || reported_source.starts_with("https://") {
                reported_source
            } else {
                last_valid_source.lock().ok()
                    .map(|source| source.clone())
                    .filter(|source| source.starts_with("http://") || source.starts_with("https://"))
                    .unwrap_or_else(|| uri.clone())
            };

            // WebView2 labels both the main document and iframe navigations as
            // DOCUMENT. Compare against the top-level source so $subdocument
            // rules are evaluated for iframe documents instead of being missed.
            let request_type = match context {
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT if uri.eq_ignore_ascii_case(&source_url) => "document",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "subdocument",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST => "xmlhttprequest",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "fetch",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE => "xmlhttprequest",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
                _ => "other",
            };
            // Give the filter engine priority so site-specific @@ exceptions
            // can override ordinary host matches. Use the small host list only
            // while the full filter engine is still being initialized.
            let filter_blocked = if let Some(engine) = ADBLOCK_ENGINE.get() {
                Request::new(&uri, &source_url, request_type, &method)
                    .map(|request| engine.check_network_request(&request).should_block())
                    .unwrap_or(false)
            } else {
                // Avoid parsing every subresource while the large filter engine
                // is still loading; the cheap known-host fallback handles that phase.
                false
            };
            // Use the coarse host fallback only while the filter engine is
            // initializing. Once loaded, the engine is authoritative so explicit
            // @@ allow rules can override broad host matches.
            let blocked = should_block_ad_request(
                filter_blocked,
                ADBLOCK_ENGINE.get().is_some(),
                &uri,
            );
            if blocked {
                if let Ok(response) = environment.CreateWebResourceResponse(
                    None,
                    204,
                    w!("No Content"),
                    w!(""),
                ) {
                    let _ = args.SetResponse(&response);
                }
            }
            Ok(())
        }));
        let mut token = 0i64;
        let _ = webview.add_WebResourceRequested(&handler, &mut token);
    }
}

fn site_widgets_script(settings: &serde_json::Value) -> String {
    let config = serde_json::to_string(settings)
        .unwrap_or_else(|_| "{}".to_string())
        .replace("</", "<\\/");
    format!("window.__RUSTV_SITE_WIDGET_SETTINGS__={config};\n{}", SITE_WIDGETS_SCRIPT)
}

fn apply_custom_window_icon(hwnd: HWND, settings: &serde_json::Value) {
    let encoded = settings.get("iconImage").and_then(|value| value.as_str())
        .and_then(|value| value.strip_prefix("data:image/jpeg;base64,"));

    let Some(encoded) = encoded else {
        unsafe {
            let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(0)));
            let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(0)));
        }
        let previous = CUSTOM_WINDOW_ICON.with(|slot| slot.replace(0));
        if previous != 0 {
            unsafe { let _ = DestroyIcon(HICON(previous as *mut core::ffi::c_void)); }
        }
        return;
    };

    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded) else { return; };
    let Ok(source) = image::load_from_memory(&bytes) else { return; };
    let resized = source.resize_exact(256, 256, image::imageops::FilterType::Lanczos3);
    let mut png = Cursor::new(Vec::new());
    if resized.write_to(&mut png, image::ImageFormat::Png).is_err() { return; }
    let png_bytes = png.into_inner();
    if png_bytes.is_empty() || png_bytes.len() > 2_000_000 { return; }

    // A 256×256 PNG image is valid as the image payload of an ICO directory entry.
    let mut ico = Vec::with_capacity(22 + png_bytes.len());
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&[0, 0, 0, 0]); // 256×256 is encoded as zero, zero.
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&32u16.to_le_bytes());
    ico.extend_from_slice(&(png_bytes.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&png_bytes);

    let path = settings_path().with_file_name("custom-window-icon.ico");
    if let Some(parent) = path.parent() {
        if fs::create_dir_all(parent).is_err() { return; }
    }
    if fs::write(&path, ico).is_err() { return; }
    let path_string = HSTRING::from(path.to_string_lossy().as_ref());
    let Ok(raw_icon) = (unsafe { LoadImageW(None, &path_string, IMAGE_ICON, 48, 48, LR_LOADFROMFILE) }) else {
        return;
    };
    let icon = HICON(raw_icon.0);
    unsafe {
        let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(icon.0 as isize)));
        let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(icon.0 as isize)));
    }
    let previous = CUSTOM_WINDOW_ICON.with(|slot| slot.replace(icon.0 as isize));
    if previous != 0 {
        unsafe { let _ = DestroyIcon(HICON(previous as *mut core::ffi::c_void)); }
    }
}

fn settings_path() -> PathBuf {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    root.join("RustV").join("Browser").join("search-provider.txt")
}

fn load_sidebar_preferences() -> [bool; 5] {
    let path = settings_path().with_file_name("sidebar-items.json");
    let mut preferences = fs::read_to_string(path)
        .ok()
        .and_then(|content| serde_json::from_str::<[bool; 5]>(&content).ok())
        .unwrap_or([true, true, true, true, false]);
    // Personalization now lives on the new-tab page, not in the sidebar.
    preferences[4] = false;
    preferences
}

fn save_sidebar_preferences(preferences: &[bool; 5]) -> Result<(), String> {
    let mut preferences = *preferences;
    preferences[4] = false;
    let path = settings_path().with_file_name("sidebar-items.json");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Не удалось создать папку настроек: {error}"))?;
    }
    let json = serde_json::to_vec_pretty(&preferences)
        .map_err(|error| format!("Не удалось подготовить настройки: {error}"))?;
    fs::write(path, json)
        .map_err(|error| format!("Не удалось сохранить настройки: {error}"))
}

fn sidebar_item_rows(preferences: &[bool; 5]) -> Vec<(usize, i32)> {
    sidebar_layout(preferences).0
}

fn sidebar_layout(preferences: &[bool; 5]) -> (Vec<(usize, i32)>, Option<i32>, Option<i32>) {
    let mut rows = Vec::new();
    let mut top = 126;
    for index in 0..2 {
        if preferences[index] {
            rows.push((index, top));
            top += 54;
        }
    }

    if !preferences[2..4].iter().any(|enabled| *enabled) {
        return (rows, None, None);
    }

    let (divider, header, first_tool) = if rows.is_empty() {
        (None, 126, 154)
    } else {
        (Some(top + 8), top + 16, top + 44)
    };
    top = first_tool;
    for index in 2..4 {
        if preferences[index] {
            rows.push((index, top));
            top += 54;
        }
    }
    (rows, divider, Some(header))
}

fn local_timestamp() -> String {
    let local = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute
    )
}

fn newtab_clock_values() -> (String, String, String) {
    let local = unsafe { GetLocalTime() };
    const WEEKDAYS: [&str; 7] = [
        "воскресенье", "понедельник", "вторник", "среда",
        "четверг", "пятница", "суббота",
    ];
    const MONTHS: [&str; 12] = [
        "января", "февраля", "марта", "апреля", "мая", "июня",
        "июля", "августа", "сентября", "октября", "ноября", "декабря",
    ];
    let weekday = WEEKDAYS.get(local.wDayOfWeek as usize).copied().unwrap_or("сегодня");
    let month = MONTHS.get(local.wMonth.saturating_sub(1) as usize).copied().unwrap_or("");
    let clock = format!("{:02}:{:02}", local.wHour, local.wMinute);
    let date = format!("{weekday}, {} {month} {} г.", local.wDay, local.wYear);
    let greeting = match local.wHour {
        0..=5 => "Доброй ночи",
        6..=11 => "Доброе утро",
        12..=17 => "Хорошего дня",
        _ => "Добрый вечер",
    };
    (clock, date, greeting.to_string())
}

fn local_date_string() -> String {
    local_timestamp().chars().take(10).collect()
}

fn is_history_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes.iter().enumerate().all(|(index, byte)| {
            index == 4 || index == 7 || byte.is_ascii_digit()
        })
}

fn previous_date_string(value: &str) -> String {
    let parts: Vec<u32> = value.split('-').filter_map(|part| part.parse().ok()).collect();
    if parts.len() != 3 { return String::new(); }
    let (mut year, mut month, mut day) = (parts[0], parts[1], parts[2]);
    if day > 1 {
        day -= 1;
    } else if month > 1 {
        month -= 1;
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        day = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => 30,
        };
    } else {
        year = year.saturating_sub(1);
        month = 12;
        day = 31;
    }
    format!("{year:04}-{month:02}-{day:02}")
}

fn history_group_label(date: &str, today: &str, yesterday: &str) -> String {
    if date == today {
        "Сегодня".to_string()
    } else if date == yesterday {
        "Вчера".to_string()
    } else if is_history_date(date) {
        let parts: Vec<&str> = date.split('-').collect();
        format!("{}.{}.{}", parts[2], parts[1], parts[0])
    } else {
        "Дата неизвестна".to_string()
    }
}

fn is_supported_ai_provider(value: &str) -> bool {
    matches!(value, "chatgpt" | "claude" | "gemini" | "copilot" | "perplexity" | "deepseek")
}

fn load_ai_provider() -> String {
    let path = settings_path().with_file_name("ai-provider.txt");
    let value = fs::read_to_string(path).unwrap_or_else(|_| "chatgpt".to_string());
    let value = value.trim();
    if is_supported_ai_provider(value) { value.to_string() } else { "chatgpt".to_string() }
}

fn ai_provider_label(provider: &str) -> String {
    match provider {
        "claude" => "Claude".to_string(),
        "gemini" => "Google Gemini".to_string(),
        "copilot" => "Microsoft Copilot".to_string(),
        "perplexity" => "Perplexity".to_string(),
        "deepseek" => "DeepSeek".to_string(),
        _ => "ChatGPT".to_string(),
    }
}

fn ai_provider_url(provider: &str) -> &'static str {
    match provider {
        "claude" => "https://claude.ai/",
        "gemini" => "https://gemini.google.com/",
        "copilot" => "https://copilot.microsoft.com/",
        "perplexity" => "https://www.perplexity.ai/",
        "deepseek" => "https://chat.deepseek.com/",
        _ => "https://chatgpt.com/",
    }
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

unsafe fn set_popup_border_color(hwnd: HWND, color: COLORREF) {
    let value = color.0;
    let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
        hwnd,
        windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(34),
        &value as *const _ as *const core::ffi::c_void,
        std::mem::size_of_val(&value) as u32,
    );
}

fn fill_rect(hdc: HDC, rect: RECT, color: COLORREF) {
    unsafe {
        let brush = CreateSolidBrush(color);
        let _ = FillRect(hdc, &rect, brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

fn draw_round_rect(hdc: HDC, rect: RECT, radius: i32, fill: COLORREF, outline: COLORREF) {
    unsafe {
        let brush = CreateSolidBrush(fill);
        let pen = CreatePen(PS_SOLID, 1, outline);
        let old_brush = SelectObject(hdc, HGDIOBJ(brush.0));
        let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
        let _ = RoundRect(
            hdc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            radius,
            radius,
        );
        let _ = SelectObject(hdc, old_pen);
        let _ = SelectObject(hdc, old_brush);
        let _ = DeleteObject(HGDIOBJ(pen.0));
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

fn draw_text(hdc: HDC, value: &str, mut rect: RECT, color: COLORREF, flags: windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT) {
    unsafe {
        let _ = SetTextColor(hdc, color);
        let _ = SetBkMode(hdc, TRANSPARENT);
        let font = GetStockObject(DEFAULT_GUI_FONT);
        let old_font = SelectObject(hdc, font);
        let mut wide: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
        let _ = DrawTextW(hdc, &mut wide, &mut rect, flags);
        let _ = SelectObject(hdc, old_font);
    }
}

fn draw_icon_button(hdc: HDC, rect: RECT, glyph: &str) {
    draw_text(
        hdc,
        glyph,
        rect,
        rgb(202, 200, 211),
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
}

unsafe fn gdi_line(hdc: HDC, x1: i32, y1: i32, x2: i32, y2: i32) {
    let _ = MoveToEx(hdc, x1, y1, None);
    let _ = LineTo(hdc, x2, y2);
}

fn draw_vector_icon(hdc: HDC, cx: i32, cy: i32, kind: &str, color: COLORREF) {
    let glyph = match kind {
        "back" => 0xE72B,
        "forward" => 0xE72A,
        "reload" => 0xE72C,
        "sidebar" => 0xE90C,
        "menu" => 0xE700,
        "shield" => 0xE72E,
        "sliders" => 0xE713,
        "download" => 0xE896,
        "translate" => 0xE8E2,
        "bookmark" => 0xE734,
        "bookmark-filled" => 0xE735,
        "extensions" => 0xE8A5,
        "close" => 0xE711,
        "plus" => 0xE710,
        "chevron" => 0xE70D,
        "minimize" => 0xE738,
        "maximize" => 0xE739,
        _ => 0xE774,
    };
    draw_fluent_glyph(hdc, cx, cy, glyph, color, 18);
}

fn draw_fluent_glyph(hdc: HDC, cx: i32, cy: i32, glyph: u16, color: COLORREF, size: i32) {
    unsafe {
        // Use the Windows 11 Segoe Fluent Icons font for crisp, antialiased browser controls.
        let font = CreateFontW(
            -size, 0, 0, 0, 400, 0, 0, 0,
            DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY, 0u32, w!("Segoe Fluent Icons"),
        );
        let old_font = SelectObject(hdc, HGDIOBJ(font.0));
        let _ = SetTextColor(hdc, color);
        let _ = SetBkMode(hdc, TRANSPARENT);
        let mut text = [glyph, 0];
        let mut rect = RECT { left: cx - size, top: cy - size, right: cx + size, bottom: cy + size };
        let _ = DrawTextW(hdc, &mut text, &mut rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        let _ = SelectObject(hdc, old_font);
        let _ = DeleteObject(HGDIOBJ(font.0));
    }
}

fn draw_centered_close_icon(hdc: HDC, cx: i32, cy: i32, color: COLORREF, half: i32) {
    unsafe {
        let pen = CreatePen(PS_SOLID, 2, color);
        let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
        let _ = MoveToEx(hdc, cx - half, cy - half, None);
        let _ = LineTo(hdc, cx + half + 1, cy + half + 1);
        let _ = MoveToEx(hdc, cx + half, cy - half, None);
        let _ = LineTo(hdc, cx - half - 1, cy + half + 1);
        let _ = SelectObject(hdc, old_pen);
        let _ = DeleteObject(HGDIOBJ(pen.0));
    }
}

fn draw_weather_effect_chrome(hdc: HDC, width: i32) {
    let kind = WEATHER_EFFECT_KIND.with(|value| value.get());
    if kind == 0 || width < 320 || !matches!(WEATHER_EFFECT_MODE.with(|mode| mode.get()), 1 | 2) {
        return;
    }

    // Keep weather inside the 18px gap between the address field and the
    // downloads control. The timer invalidates only this small rectangle,
    // instead of repainting the entire toolbar (the old source of flicker).
    let left = width - 300;
    let right = width - 282;
    let center_x = (left + right) / 2;
    let center_y = TOOLBAR_TOP + TOOLBAR_HEIGHT / 2;
    let frame = weather_effect_frame();
    let angle = (frame as f64 * 0.075) % (std::f64::consts::PI * 2.0);
    let color = match kind {
        1 | 3 => rgb(130, 169, 213),
        2 => rgb(207, 220, 239),
        4 | 5 => rgb(160, 174, 194),
        6 => rgb(232, 190, 104),
        7 => rgb(196, 184, 132),
        8 => rgb(186, 198, 219),
        _ => rgb(145, 167, 197),
    };
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, color);
        let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
        let background_brush = CreateSolidBrush(rgb(36, 36, 43));
        let old_brush = SelectObject(hdc, HGDIOBJ(background_brush.0));

        match kind {
            1 => {
                // Rain plus a little drifting leaf.
                for i in 0..3 {
                    let x = center_x - 6 + i * 5;
                    let y = TOOLBAR_TOP + 7 + (frame * 3 + i * 7).rem_euclid(15);
                    let _ = MoveToEx(hdc, x, y, None);
                    let _ = LineTo(hdc, x - 2, y + 4);
                }
                let leaf_x = center_x + 4 + (frame / 3).rem_euclid(3);
                let leaf_y = TOOLBAR_TOP + 8 + (frame * 2).rem_euclid(13);
                let _ = MoveToEx(hdc, leaf_x - 2, leaf_y, None);
                let _ = LineTo(hdc, leaf_x + 2, leaf_y + 3);
                let _ = LineTo(hdc, leaf_x - 2, leaf_y + 4);
                let _ = LineTo(hdc, leaf_x - 2, leaf_y);
            }
            2 => {
                // Six-arm snowflake, with a shared wall-clock phase.
                for arm in 0..3 {
                    let a = angle + arm as f64 * std::f64::consts::PI / 3.0;
                    let dx = (a.cos() * 6.0).round() as i32;
                    let dy = (a.sin() * 6.0).round() as i32;
                    let _ = MoveToEx(hdc, center_x - dx, center_y - dy, None);
                    let _ = LineTo(hdc, center_x + dx, center_y + dy);
                }
            }
            3 => {
                let x = center_x;
                let y = center_y - 8 + (frame / 3).rem_euclid(5);
                let _ = MoveToEx(hdc, x + 1, y, None);
                let _ = LineTo(hdc, x - 3, y + 7);
                let _ = LineTo(hdc, x + 1, y + 7);
                let _ = LineTo(hdc, x - 2, y + 15);
            }
            4 => {
                for i in 0..3 {
                    let y = TOOLBAR_TOP + 10 + i * 7;
                    let offset = (frame / 2 + i * 3).rem_euclid(5);
                    let _ = MoveToEx(hdc, left + 2 + offset, y, None);
                    let _ = LineTo(hdc, right - 2, y);
                }
            }
            5 => {
                draw_round_rect(
                    hdc,
                    RECT { left: center_x - 7, top: center_y - 2, right: center_x + 7, bottom: center_y + 5 },
                    5, color, color,
                );
                draw_round_rect(
                    hdc,
                    RECT { left: center_x - 4, top: center_y - 6, right: center_x + 4, bottom: center_y + 3 },
                    5, color, color,
                );
            }
            6 | 7 => {
                let pulse = (frame / 4).rem_euclid(3);
                let radius = 3 + pulse;
                draw_round_rect(
                    hdc,
                    RECT { left: center_x - radius, top: center_y - radius, right: center_x + radius + 1, bottom: center_y + radius + 1 },
                    radius + 1, color, color,
                );
                for arm in 0..8 {
                    let a = angle + arm as f64 * std::f64::consts::PI / 4.0;
                    let x1 = center_x + (a.cos() * (radius + 2) as f64).round() as i32;
                    let y1 = center_y + (a.sin() * (radius + 2) as f64).round() as i32;
                    let x2 = center_x + (a.cos() * (radius + 4) as f64).round() as i32;
                    let y2 = center_y + (a.sin() * (radius + 4) as f64).round() as i32;
                    let _ = MoveToEx(hdc, x1, y1, None);
                    let _ = LineTo(hdc, x2, y2);
                }
                if kind == 7 {
                    draw_round_rect(
                        hdc,
                        RECT { left: center_x - 7, top: center_y + 2, right: center_x + 8, bottom: center_y + 7 },
                        4, rgb(105, 125, 151), rgb(105, 125, 151),
                    );
                }
            }
            8 => {
                // Crescent moon.
                draw_round_rect(
                    hdc,
                    RECT { left: center_x - 5, top: center_y - 6, right: center_x + 6, bottom: center_y + 6 },
                    7, color, color,
                );
                draw_round_rect(
                    hdc,
                    RECT { left: center_x, top: center_y - 8, right: center_x + 8, bottom: center_y + 4 },
                    7, rgb(36, 36, 43), rgb(36, 36, 43),
                );
            }
            _ => {}
        }
        let _ = SelectObject(hdc, old_brush);
        let _ = SelectObject(hdc, old_pen);
        let _ = DeleteObject(HGDIOBJ(background_brush.0));
        let _ = DeleteObject(HGDIOBJ(pen.0));
    }
}

fn draw_weather_menu_edge(hdc: HDC, width: i32, height: i32) {
    if !WEATHER_EFFECT_MENUS.with(|enabled| enabled.get()) || width < 30 || height < 40 {
        return;
    }
    let kind = WEATHER_EFFECT_KIND.with(|value| value.get());
    if kind == 0 { return; }
    let frame = weather_effect_frame();
    let color = match kind {
        1 | 3 => rgb(83, 111, 145),
        2 => rgb(117, 137, 166),
        4 | 5 => rgb(91, 102, 119),
        6 | 7 => rgb(139, 117, 76),
        8 => rgb(110, 126, 150),
        _ => rgb(91, 110, 136),
    };
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, color);
        let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
        for i in 0..14 {
            let x = width - 18 + (i * 7 % 12);
            let y = (i * 43 + frame * (if kind == 2 { 1 } else { 3 })).rem_euclid(height);
            match kind {
                2 => {
                    let _ = MoveToEx(hdc, x - 2, y, None);
                    let _ = LineTo(hdc, x + 2, y);
                    let _ = MoveToEx(hdc, x, y - 2, None);
                    let _ = LineTo(hdc, x, y + 2);
                    let _ = MoveToEx(hdc, x - 1, y - 1, None);
                    let _ = LineTo(hdc, x + 1, y + 1);
                }
                4 | 5 => {
                    if i % 3 == 0 {
                        let _ = MoveToEx(hdc, x - 4, y, None);
                        let _ = LineTo(hdc, x + 4, y);
                    }
                }
                6 | 7 | 8 => {
                    if i % 4 == 0 {
                        let _ = MoveToEx(hdc, x - 1, y - 1, None);
                        let _ = LineTo(hdc, x + 1, y + 1);
                    }
                }
                _ => {
                    let _ = MoveToEx(hdc, x, y, None);
                    let _ = LineTo(hdc, x - 2, y + 7);
                    if kind == 1 && i % 4 == 0 {
                        let _ = MoveToEx(hdc, x - 4, y + 4, None);
                        let _ = LineTo(hdc, x + 2, y + 6);
                        let _ = LineTo(hdc, x - 4, y + 8);
                    }
                }
            }
        }
        let _ = SelectObject(hdc, old_pen);
        let _ = DeleteObject(HGDIOBJ(pen.0));
    }
}

fn paint_sidebar_panel(hdc: HDC, height: i32, panel_width: i32) {
    fill_rect(
        hdc,
        RECT { left: 0, top: 0, right: panel_width, bottom: height },
        rgb(29, 30, 37),
    );
    draw_weather_menu_edge(hdc, panel_width, height);
    fill_rect(
        hdc,
        RECT { left: panel_width - 1, top: 0, right: panel_width, bottom: height },
        rgb(59, 61, 71),
    );
    draw_text(
        hdc,
        "БИБЛИОТЕКА",
        RECT { left: 20, top: 17, right: panel_width - 88, bottom: 40 },
        rgb(145, 151, 165),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_text(
        hdc,
        &format!("v{}", APP_VERSION),
        RECT { left: panel_width - 82, top: 17, right: panel_width - 18, bottom: 40 },
        rgb(128, 137, 155),
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
    );

    let preferences = load_sidebar_preferences();
    let rows = [
        (0usize, 0xE734u16, "Закладки"),
        (1usize, 0xE81Cu16, "История"),
        (2usize, 0xE945u16, "ИИ-помощник"),
        (3usize, 0xE8D7u16, "Менеджер паролей"),
    ];
    let (positions, divider_y, tools_header_y) = sidebar_layout(&preferences);
    for (index, parent_top) in positions {
        let top = parent_top - WEB_TOP;
        let (_, glyph, label) = rows[index];
        let hovered = SIDEBAR_HOVER.with(|hover| hover.get() == index as i32);
        draw_round_rect(
            hdc,
            RECT { left: 10, top: top + 1, right: panel_width - 10, bottom: top + 47 },
            11,
            if hovered { rgb(53, 59, 72) } else { rgb(38, 40, 48) },
            if hovered { rgb(86, 104, 133) } else { rgb(48, 50, 60) },
        );
        draw_fluent_glyph(hdc, 34, top + 24, glyph, rgb(190, 198, 213), 18);
        draw_text(
            hdc,
            label,
            RECT { left: 62, top: top + 5, right: panel_width - 18, bottom: top + 43 },
            rgb(232, 233, 239),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }

    if let Some(parent_y) = divider_y {
        let y = parent_y - WEB_TOP;
        fill_rect(
            hdc,
            RECT { left: 18, top: y, right: panel_width - 18, bottom: y + 1 },
            rgb(59, 61, 71),
        );
    }
    if let Some(parent_y) = tools_header_y {
        let y = parent_y - WEB_TOP;
        draw_text(
            hdc,
            "ИНСТРУМЕНТЫ",
            RECT { left: 20, top: y, right: panel_width - 18, bottom: y + 22 },
            rgb(145, 151, 165),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
    }

    let personalize_top = (height - 112).max(8);
    fill_rect(
        hdc,
        RECT { left: 0, top: personalize_top - 8, right: panel_width, bottom: personalize_top - 7 },
        rgb(59, 61, 71),
    );
    let personalize_hovered = SIDEBAR_HOVER.with(|hover| hover.get() == 6);
    draw_round_rect(
        hdc,
        RECT { left: 10, top: personalize_top, right: panel_width - 10, bottom: personalize_top + 46 },
        11,
        if personalize_hovered { rgb(53, 59, 72) } else { rgb(38, 40, 48) },
        if personalize_hovered { rgb(86, 104, 133) } else { rgb(48, 50, 60) },
    );
    draw_fluent_glyph(hdc, 34, personalize_top + 23, 0xE713, rgb(190, 198, 213), 18);
    draw_text(
        hdc,
        "Персонализация",
        RECT { left: 62, top: personalize_top + 4, right: panel_width - 18, bottom: personalize_top + 42 },
        rgb(232, 233, 239),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    let settings_top = (height - 58).max(8);
    fill_rect(
        hdc,
        RECT { left: 0, top: settings_top - 8, right: panel_width, bottom: settings_top - 7 },
        rgb(59, 61, 71),
    );
    let settings_hovered = SIDEBAR_HOVER.with(|hover| hover.get() == 5);
    draw_round_rect(
        hdc,
        RECT { left: 10, top: settings_top, right: panel_width - 10, bottom: settings_top + 46 },
        11,
        if settings_hovered { rgb(53, 59, 72) } else { rgb(38, 40, 48) },
        if settings_hovered { rgb(86, 104, 133) } else { rgb(48, 50, 60) },
    );
    draw_fluent_glyph(hdc, 34, settings_top + 23, 0xE8B7, rgb(190, 198, 213), 18);
    draw_text(
        hdc,
        "Настройки панели",
        RECT { left: 62, top: settings_top + 4, right: panel_width - 18, bottom: settings_top + 42 },
        rgb(232, 233, 239),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
}

unsafe extern "system" fn sidebar_window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass_id: usize,
    reference_data: usize,
) -> LRESULT {
    match message {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut paint);
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            paint_sidebar_panel(hdc, rect.bottom, rect.right);
            let _ = EndPaint(hwnd, &paint);
            LRESULT(0)
        }
        // WM_PAINT draws the complete panel. Skipping the separate erase pass
        // avoids a visible flash on every animation frame.
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let local_y = ((lparam.0 >> 16) as u16 as i16) as i32;
            let parent_y = local_y + WEB_TOP;
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let panel_height = rect.bottom + WEB_TOP;
            let next = if parent_y >= panel_height - 58 && parent_y <= panel_height - 8 {
                5
            } else if parent_y >= panel_height - 112 && parent_y <= panel_height - 66 {
                6
            } else {
                sidebar_item_rows(&load_sidebar_preferences())
                    .into_iter()
                    .find(|(_, top)| (*top..*top + 48).contains(&parent_y))
                    .map(|(index, _)| index as i32)
                    .unwrap_or(-1)
            };
            let previous = SIDEBAR_HOVER.with(|hover| {
                let old = hover.replace(next);
                if old == next { None } else { Some(old) }
            });
            if let Some(previous) = previous {
                let preferences = load_sidebar_preferences();
                let mut client = RECT::default();
                let _ = GetClientRect(hwnd, &mut client);
                for item in [previous, next] {
                    let dirty = if item == 5 {
                        let top = (client.bottom - 58).max(8);
                        Some(RECT { left: 8, top, right: client.right - 8, bottom: top + 46 })
                    } else if item == 6 {
                        let top = (client.bottom - 112).max(8);
                        Some(RECT { left: 8, top, right: client.right - 8, bottom: top + 46 })
                    } else if item >= 0 {
                        sidebar_item_rows(&preferences)
                            .into_iter()
                            .find(|(index, _)| *index as i32 == item)
                            .map(|(_, top)| RECT {
                                left: 8,
                                top: top - WEB_TOP + 1,
                                right: client.right - 8,
                                bottom: top - WEB_TOP + 47,
                            })
                    } else {
                        None
                    };
                    if let Some(dirty) = dirty {
                        let _ = InvalidateRect(Some(hwnd), Some(&dirty), false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let _ = SetCapture(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let local_y = ((lparam.0 >> 16) as u16 as i16) as i32;
            // Handle the sidebar click in its own client coordinates. Converting
            // through screen coordinates here can mis-hit after animated moves.
            with_app(|app| app.on_sidebar_item_click(local_y));
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => LRESULT(1),
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(sidebar_window_proc), subclass_id);
            DefSubclassProc(hwnd, message, wparam, lparam)
        }
        _ => DefSubclassProc(hwnd, message, wparam, lparam),
    }
}

fn draw_site_mark(hdc: HDC, cx: i32, cy: i32, color: COLORREF) {
    draw_vector_icon(hdc, cx, cy, "shield", color);
}

fn draw_toolbar_button(hdc: HDC, cx: i32, cy: i32, kind: &str, index: i32, enabled: bool) {
    if TOOLBAR_HOVER.with(|hover| hover.get() == index) {
        draw_round_rect(
            hdc,
            RECT { left: cx - 16, top: cy - 16, right: cx + 16, bottom: cy + 16 },
            16,
            rgb(57, 61, 73),
            rgb(83, 97, 121),
        );
    }
    if kind == "widgets" {
        let color = if enabled { rgb(216, 213, 226) } else { rgb(103, 106, 117) };
        // Symmetric 2x2 mark: its visual center sits exactly on the
        // center point used by the surrounding 32px hover outline.
        for (dy, dx) in [(-6, -6), (-6, 2), (2, -6), (2, 2)] {
            fill_rect(
                hdc,
                RECT { left: cx + dx, top: cy + dy, right: cx + dx + 5, bottom: cy + dy + 5 },
                color,
            );
        }
        return;
    }
    let glyph = match kind {
        "back" => 0xE72B,
        "forward" => 0xE72A,
        "reload" => 0xE72C,
        "sidebar" => 0xE90C,
        "menu" => 0xE700,
        "download" => 0xE896,
        "translate" => 0xE8E2,
        "bookmark" => 0xE734,
        "bookmark-filled" => 0xE735,
        "widgets" => 0xE80F,
        _ => 0xE774,
    };
    let color = if enabled { rgb(216, 213, 226) } else { rgb(103, 106, 117) };
    draw_fluent_glyph(hdc, cx, cy, glyph, color, 18);
}


fn draw_window_control(hdc: HDC, left: i32, kind: &str, color: COLORREF, hovered: bool) {
    let rect = RECT {
        left,
        top: 0,
        right: left + WINDOW_BUTTON_WIDTH,
        bottom: TITLEBAR_HEIGHT,
    };
    if hovered {
        let (fill, outline) = if kind == "close" {
            (rgb(190, 55, 65), rgb(190, 55, 65))
        } else {
            (rgb(58, 60, 70), rgb(58, 60, 70))
        };
        draw_round_rect(hdc, rect, 7, fill, outline);
    }
    let cx = left + WINDOW_BUTTON_WIDTH / 2;
    let cy = TITLEBAR_HEIGHT / 2;
    let glyph = match kind {
        "minimize" => 0xE738,
        "maximize" => 0xE739,
        "restore" => 0xE923,
        "close" => 0xE711,
        _ => 0xE8BB,
    };
    let icon_color = if kind == "close" && hovered { rgb(255, 255, 255) } else { color };
    draw_fluent_glyph(hdc, cx, cy, glyph, icon_color, 16);
}

unsafe fn take_wide_string(value: PWSTR) -> String {
    if value.is_null() {
        return String::new();
    }
    let text = value.to_string().unwrap_or_default();
    CoTaskMemFree(Some(value.0 as *const core::ffi::c_void));
    text
}

fn app_menu_command_for_y(y: i32) -> usize {
    match y {
        42..82 => MENU_APP_NEW_TAB,
        82..122 => MENU_APP_HOME,
        142..182 => MENU_APP_DOWNLOADS,
        182..222 => MENU_APP_HISTORY,
        222..262 => MENU_APP_BOOKMARKS,
        262..302 => MENU_APP_BOOKMARK,
        322..362 => MENU_APP_PASSWORDS,
        362..402 => MENU_APP_IMPORT_FIREFOX,
        422..462 => MENU_APP_SEARCH,
        482..522 => MENU_APP_UNINSTALL,
        522..562 => MENU_APP_ABOUT,
        _ => 0,
    }
}

fn app_menu_row_rect(command: i32) -> Option<RECT> {
    let (top, bottom) = match command as usize {
        MENU_APP_NEW_TAB => (42, 82),
        MENU_APP_HOME => (82, 122),
        MENU_APP_DOWNLOADS => (142, 182),
        MENU_APP_HISTORY => (182, 222),
        MENU_APP_BOOKMARKS => (222, 262),
        MENU_APP_BOOKMARK => (262, 302),
        MENU_APP_PASSWORDS => (322, 362),
        MENU_APP_IMPORT_FIREFOX => (362, 402),
        MENU_APP_SEARCH => (422, 462),
        MENU_APP_UNINSTALL => (482, 522),
        MENU_APP_ABOUT => (522, 562),
        _ => return None,
    };
    Some(RECT { left: 8, top, right: APP_MENU_WIDTH - 8, bottom })
}

fn saved_page_row_rect(index: i32, scroll: usize, width: i32, height: i32) -> Option<RECT> {
    if index < 0 { return None; }
    let item_index = index as usize;
    if item_index < scroll { return None; }
    let row = item_index - scroll;
    let top = 54 + row as i32 * SAVED_PAGE_ROW_HEIGHT;
    if top >= height - 12 { return None; }
    Some(RECT {
        left: 8,
        top: top + 1,
        right: width - 8,
        bottom: top + SAVED_PAGE_ROW_HEIGHT - 2,
    })
}

fn paint_app_menu(hdc: HDC) {
    fill_rect(
        hdc,
        RECT { left: 0, top: 0, right: APP_MENU_WIDTH, bottom: APP_MENU_HEIGHT },
        rgb(39, 40, 47),
    );
    draw_weather_menu_edge(hdc, APP_MENU_WIDTH, APP_MENU_HEIGHT);
    draw_round_rect(
        hdc,
        RECT { left: 1, top: 1, right: APP_MENU_WIDTH - 1, bottom: APP_MENU_HEIGHT - 1 },
        13,
        rgb(39, 40, 47),
        rgb(75, 77, 88),
    );

    draw_text(
        hdc,
        &format!("RustV Browser · v{}", APP_VERSION),
        RECT { left: 20, top: 9, right: APP_MENU_WIDTH - 18, bottom: 36 },
        rgb(238, 239, 245),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    fill_rect(hdc, RECT { left: 18, top: 38, right: APP_MENU_WIDTH - 18, bottom: 39 }, rgb(63, 65, 75));

    let rows = [
        (MENU_APP_NEW_TAB, 0xE710, "Новая вкладка", 42, 82),
        (MENU_APP_HOME, 0xE80F, "Домашняя страница", 82, 122),
        (MENU_APP_DOWNLOADS, 0xE896, "Загрузки", 142, 182),
        (MENU_APP_HISTORY, 0xE81C, "История", 182, 222),
        (MENU_APP_BOOKMARKS, 0xE734, "Закладки", 222, 262),
        (MENU_APP_BOOKMARK, 0xE734, "Добавить в закладки", 262, 302),
        (MENU_APP_PASSWORDS, 0xE8D7, "Пароли для этого сайта", 322, 362),
        (MENU_APP_IMPORT_FIREFOX, 0xE8B7, "Импорт паролей Firefox…", 362, 402),
        (MENU_APP_SEARCH, 0xE721, "Поисковая система", 422, 462),
        (MENU_APP_UNINSTALL, 0xE74D, "Удалить RustV Browser", 482, 522),
        (MENU_APP_ABOUT, 0xE946, "О RustV Browser", 522, 562),
    ];

    for (command, glyph, label, top, bottom) in rows {
        let hovered = APP_MENU_HOVER.with(|value| value.get() == command as i32);
        if hovered {
            draw_round_rect(
                hdc,
                RECT { left: 10, top: top + 2, right: APP_MENU_WIDTH - 10, bottom: bottom - 2 },
                8,
                rgb(58, 61, 72),
                rgb(58, 61, 72),
            );
        }
        draw_fluent_glyph(hdc, 31, (top + bottom) / 2, glyph, rgb(199, 204, 216), 17);
        draw_text(
            hdc,
            label,
            RECT { left: 56, top: top + 2, right: APP_MENU_WIDTH - 15, bottom: bottom - 2 },
            rgb(232, 233, 239),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
        );
    }

    for y in [128, 308, 408, 468] {
        fill_rect(
            hdc,
            RECT { left: 18, top: y, right: APP_MENU_WIDTH - 18, bottom: y + 1 },
            rgb(63, 65, 75),
        );
    }
}

unsafe extern "system" fn app_menu_popup_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass_id: usize,
    reference_data: usize,
) -> LRESULT {
    match message {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut paint);
            paint_app_menu(hdc);
            let _ = EndPaint(hwnd, &paint);
            LRESULT(0)
        }
        // The paint handler fills the complete dirty region itself. Avoid a
        // separate erase pass which can flash during hover changes.
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let y = ((lparam.0 >> 16) as u16 as i16) as i32;
            let command = app_menu_command_for_y(y) as i32;
            let previous = APP_MENU_HOVER.with(|hover| {
                let old = hover.replace(command);
                if old == command { None } else { Some(old) }
            });
            if let Some(previous) = previous {
                if let Some(rect) = app_menu_row_rect(previous) {
                    let _ = InvalidateRect(Some(hwnd), Some(&rect), false);
                }
                if let Some(rect) = app_menu_row_rect(command) {
                    let _ = InvalidateRect(Some(hwnd), Some(&rect), false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let _ = SetCapture(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let x = (lparam.0 as u16 as i16) as i32;
            let y = ((lparam.0 >> 16) as u16 as i16) as i32;
            let mut bounds = RECT::default();
            let _ = GetClientRect(hwnd, &mut bounds);
            let command = if x >= 0 && x < bounds.right && y >= 0 && y < bounds.bottom {
                app_menu_command_for_y(y)
            } else {
                0
            };
            let parent = HWND(reference_data as *mut core::ffi::c_void);
            POPUP_INTERNAL_CLOSE.with(|closing| closing.set(true));
            let _ = DestroyWindow(hwnd);
            POPUP_INTERNAL_CLOSE.with(|closing| closing.set(false));
            POPUP_DISMISS_CLICK_GUARD.with(|guard| guard.set(false));
            if command != 0 {
                with_app(|app| app.execute_app_menu_command(command));
            }
            let _ = SetForegroundWindow(parent);
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_ACTIVATE as isize),
        WM_NCDESTROY => {
            APP_MENU_CLOSE_HOVER.with(|hover| hover.set(false));
            APP_MENU_WINDOW.with(|slot| {
                if slot.get() == hwnd.0 as isize { slot.set(0); }
            });
            APP_MENU_HOVER.with(|hover| hover.set(-1));
            let _ = RemoveWindowSubclass(hwnd, Some(app_menu_popup_proc), subclass_id);
            DefSubclassProc(hwnd, message, wparam, lparam)
        }
        _ => DefSubclassProc(hwnd, message, wparam, lparam),
    }
}


fn paint_saved_pages_menu(hdc: HDC) {
    let panel_width = SAVED_PAGE_WIDTH.with(|width| width.get()).max(APP_MENU_WIDTH);
    let panel_height = SAVED_PAGE_HEIGHT.with(|height| height.get()).max(120);
    let action = SAVED_PAGE_ACTION.with(|value| value.get());
    let items = SAVED_PAGE_ITEMS.with(|value| value.borrow().clone());
    fill_rect(
        hdc,
        RECT { left: 0, top: 0, right: panel_width, bottom: panel_height },
        rgb(34, 35, 42),
    );
    draw_weather_menu_edge(hdc, panel_width, panel_height);
    draw_round_rect(
        hdc,
        RECT { left: 1, top: 1, right: panel_width - 1, bottom: panel_height - 1 },
        17,
        rgb(34, 35, 42),
        rgb(69, 72, 83),
    );
    let title = SAVED_PAGE_TITLE.with(|value| value.borrow().clone());
    draw_text(
        hdc,
        &title,
        RECT { left: 20, top: 10, right: panel_width - 56, bottom: 39 },
        rgb(244, 245, 249),
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
    let close_hovered = SAVED_PAGE_CLOSE_HOVER.with(|hover| hover.get());
    draw_round_rect(
        hdc,
        RECT { left: panel_width - 48, top: 7, right: panel_width - 8, bottom: 41 },
        9,
        if close_hovered { rgb(93, 54, 62) } else { rgb(49, 52, 62) },
        if close_hovered { rgb(145, 83, 93) } else { rgb(66, 70, 82) },
    );
    draw_centered_close_icon(
        hdc,
        panel_width - 28,
        24,
        if close_hovered { rgb(255, 231, 234) } else { rgb(218, 222, 232) },
        5,
    );
    fill_rect(hdc, RECT { left: 18, top: 43, right: panel_width - 18, bottom: 44 }, rgb(63, 66, 77));

    if items.is_empty() {
        let empty = SAVED_PAGE_EMPTY_MESSAGE.with(|value| value.borrow().clone());
        draw_text(
            hdc,
            &empty,
            RECT { left: 28, top: 64, right: panel_width - 28, bottom: panel_height - 28 },
            rgb(170, 174, 186),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        return;
    }

    let visible_rows = ((panel_height - 66) / SAVED_PAGE_ROW_HEIGHT).max(1) as usize;
    let scroll = SAVED_PAGE_SCROLL.with(|value| value.get())
        .min(items.len().saturating_sub(visible_rows));
    let sidebar_preferences = if action == 4 { Some(load_sidebar_preferences()) } else { None };
    let current_ai = if action == 8 { load_ai_provider() } else { String::new() };
    let current_search = if action == 9 {
        settings_path().parent()
            .and_then(|parent| fs::read_to_string(parent.join("search-provider.txt")).ok())
            .unwrap_or_else(|| "google".to_string())
    } else { String::new() };

    for (visible_index, (title, url)) in items.iter().enumerate().skip(scroll).take(visible_rows) {
        let row_index = visible_index - scroll;
        let top = 54 + row_index as i32 * SAVED_PAGE_ROW_HEIGHT;
        let bottom = top + SAVED_PAGE_ROW_HEIGHT - 2;

        if action == 7 && url.is_empty() {
            draw_text(
                hdc,
                title,
                RECT { left: 22, top: top + 2, right: panel_width - 22, bottom: top + 42 },
                rgb(139, 176, 222),
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            fill_rect(
                hdc,
                RECT { left: 22, top: bottom - 1, right: panel_width - 22, bottom },
                rgb(52, 56, 67),
            );
            continue;
        }

        let hovered = !url.is_empty()
            && SAVED_PAGE_HOVER.with(|hover| hover.get() == visible_index as i32);
        if hovered {
            draw_round_rect(
                hdc,
                RECT { left: 9, top: top + 1, right: panel_width - 9, bottom },
                10,
                rgb(55, 60, 72),
                rgb(73, 86, 108),
            );
        }

        let sidebar_enabled = if action == 4 {
            url.parse::<usize>().ok()
                .and_then(|item| sidebar_preferences.as_ref().and_then(|values| values.get(item)).copied())
                .unwrap_or(false)
        } else {
            false
        };
        let ai_selected = action == 8 && url == &current_ai;
        let search_selected = action == 9 && url == current_search.trim();
        let item_glyph = match action {
            4 => if sidebar_enabled { 0xE73E } else { 0xE711 },
            6 => 0xE734,
            7 => 0xE81C,
            8 => if ai_selected { 0xE73E } else { 0xE711 },
            9 => if search_selected { 0xE73E } else { 0xE711 },
            _ => 0xE8A5,
        };
        let item_color = if action == 4 && sidebar_enabled || ai_selected || search_selected {
            rgb(139, 190, 157)
        } else {
            rgb(185, 196, 215)
        };
        draw_fluent_glyph(hdc, 29, top + 23, item_glyph, item_color, 18);

        let label = if title.trim().is_empty() { url.as_str() } else { title.as_str() };
        let label_left = if action == 6 || action == 7 || action == 8 { 60 } else { 55 };
        let label_right = if action == 1 { panel_width - 104 } else { panel_width - 18 };
        draw_text(
            hdc,
            label,
            RECT { left: label_left, top: top + 3, right: label_right, bottom: top + 25 },
            rgb(235, 237, 243),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        let secondary = if action == 2 || action == 3 {
            url.parse::<usize>().ok()
                .and_then(|saved_index| LOGIN_POPUP_LOGINS.with(|entries| {
                    entries.borrow().get(saved_index).map(|entry| entry.origin.clone())
                }))
                .unwrap_or_default()
        } else if action == 4 {
            if sidebar_enabled {
                "Включено · нажми, чтобы скрыть".to_string()
            } else {
                "Выключено · нажми, чтобы показать".to_string()
            }
        } else if action == 5 && url == "translate-ru" {
            "Определить язык автоматически".to_string()
        } else if action == 5 {
            "Вернуть исходный текст страницы".to_string()
        } else if action == 8 {
            if ai_selected {
                "Используется по умолчанию".to_string()
            } else {
                "Нажми, чтобы выбрать".to_string()
            }
        } else if action == 9 {
            if search_selected { "Используется для поиска".to_string() } else { "Нажми, чтобы выбрать".to_string() }
        } else {
            url.clone()
        };
        draw_text(
            hdc,
            &secondary,
            RECT { left: label_left, top: top + 24, right: label_right, bottom: bottom - 2 },
            rgb(145, 151, 164),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        if action == 1 && hovered {
            SAVED_PAGE_PREVIEW.with(|slot| {
                if let Some(preview) = slot.borrow().as_ref().filter(|preview| preview.path == *url) {
                    let max_width = 78;
                    let max_height = 38;
                    let scale = (max_width as f32 / preview.width as f32)
                        .min(max_height as f32 / preview.height as f32);
                    let draw_width = (preview.width as f32 * scale).round().max(1.0) as i32;
                    let draw_height = (preview.height as f32 * scale).round().max(1.0) as i32;
                    let draw_left = panel_width - 91 + (max_width - draw_width) / 2;
                    let draw_top = top + 4 + (max_height - draw_height) / 2;
                    draw_round_rect(
                        hdc,
                        RECT { left: panel_width - 96, top: top + 2, right: panel_width - 7, bottom: bottom - 1 },
                        7,
                        rgb(25, 27, 33),
                        rgb(66, 70, 82),
                    );
                    let info = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: preview.width,
                            biHeight: -preview.height,
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: 0,
                            biSizeImage: preview.bgra_pixels.len().min(u32::MAX as usize) as u32,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    unsafe {
                        let _ = StretchDIBits(
                            hdc,
                            draw_left,
                            draw_top,
                            draw_width,
                            draw_height,
                            0,
                            0,
                            preview.width,
                            preview.height,
                            Some(preview.bgra_pixels.as_ptr() as *const core::ffi::c_void),
                            &info,
                            DIB_RGB_COLORS,
                            SRCCOPY,
                        );
                    }
                }
            });
        }
    }

    if items.len() > visible_rows {
        let track_top = 55;
        let track_bottom = panel_height - 16;
        let track_height = (track_bottom - track_top).max(1);
        let thumb_height = ((track_height as i64 * visible_rows as i64) / items.len() as i64)
            .max(26) as i32;
        let max_scroll = items.len().saturating_sub(visible_rows).max(1);
        let max_thumb_top = track_bottom - thumb_height;
        let thumb_top = track_top
            + ((max_thumb_top - track_top) as i64 * scroll as i64 / max_scroll as i64) as i32;
        fill_rect(
            hdc,
            RECT { left: panel_width - 7, top: thumb_top, right: panel_width - 4, bottom: thumb_top + thumb_height },
            rgb(100, 112, 135),
        );
    }
}

unsafe extern "system" fn saved_pages_popup_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass_id: usize,
    reference_data: usize,
) -> LRESULT {
    match message {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut paint);
            paint_saved_pages_menu(hdc);
            let _ = EndPaint(hwnd, &paint);
            LRESULT(0)
        }
        // WM_PAINT paints the whole saved-pages surface. Do not erase it first.
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEMOVE => {
            let x = (lparam.0 as u16 as i16) as i32;
            let y = ((lparam.0 >> 16) as u16 as i16) as i32;
            let width = SAVED_PAGE_WIDTH.with(|value| value.get());
            let height = SAVED_PAGE_HEIGHT.with(|value| value.get());
            let close_hover = x >= width - 48 && x < width - 8 && (7..41).contains(&y);
            let close_changed = SAVED_PAGE_CLOSE_HOVER.with(|hover| {
                let changed = hover.get() != close_hover;
                hover.set(close_hover);
                changed
            });
            let visible_rows = ((height - 66) / SAVED_PAGE_ROW_HEIGHT).max(1);
            let row = if x >= 18 && x < width - 18 && y >= 54 && y < height - 12 {
                (y - 54) / SAVED_PAGE_ROW_HEIGHT
            } else {
                -1
            };
            let scroll = SAVED_PAGE_SCROLL.with(|value| value.get());
            let index = if row >= 0 && row < visible_rows {
                scroll + row as usize
            } else {
                usize::MAX
            };
            let valid = SAVED_PAGE_ITEMS.with(|items| {
                items.borrow().get(index).map(|entry| !entry.1.is_empty()).unwrap_or(false)
            });
            let next = if valid { index as i32 } else { -1 };
            let previous = SAVED_PAGE_HOVER.with(|hover| {
                let old = hover.replace(next);
                if old == next { None } else { Some(old) }
            });
            if previous.is_some() && SAVED_PAGE_ACTION.with(|value| value.get()) == 1 {
                let path = if next >= 0 {
                    SAVED_PAGE_ITEMS.with(|items| items.borrow().get(next as usize).map(|item| item.1.clone()))
                } else {
                    None
                };
                let preview = path.as_deref().and_then(load_download_image_preview);
                SAVED_PAGE_PREVIEW.with(|slot| *slot.borrow_mut() = preview);
            }
            if let Some(previous) = previous {
                if let Some(dirty) = saved_page_row_rect(previous, scroll, width, height) {
                    let _ = InvalidateRect(Some(hwnd), Some(&dirty), false);
                }
                if let Some(dirty) = saved_page_row_rect(next, scroll, width, height) {
                    let _ = InvalidateRect(Some(hwnd), Some(&dirty), false);
                }
            }
            if close_changed {
                let dirty = RECT { left: width - 50, top: 5, right: width - 6, bottom: 43 };
                let _ = InvalidateRect(Some(hwnd), Some(&dirty), false);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as u16 as i16) as i32;
            let count = SAVED_PAGE_ITEMS.with(|items| items.borrow().len());
            let height = SAVED_PAGE_HEIGHT.with(|value| value.get());
            let visible = ((height - 66) / SAVED_PAGE_ROW_HEIGHT).max(1) as usize;
            let max_scroll = count.saturating_sub(visible);
            SAVED_PAGE_SCROLL.with(|scroll| {
                let current = scroll.get();
                let next = if delta < 0 {
                    current.saturating_add(3).min(max_scroll)
                } else {
                    current.saturating_sub(3)
                };
                scroll.set(next);
                if next != current {
                    SAVED_PAGE_HOVER.with(|hover| hover.set(-1));
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            });
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if SAVED_PAGE_ACTION.with(|value| value.get()) != 1 {
                return DefSubclassProc(hwnd, message, wparam, lparam);
            }
            let x = (lparam.0 as u16 as i16) as i32;
            let y = ((lparam.0 >> 16) as u16 as i16) as i32;
            let width = SAVED_PAGE_WIDTH.with(|value| value.get());
            let height = SAVED_PAGE_HEIGHT.with(|value| value.get());
            let visible_rows = ((height - 66) / SAVED_PAGE_ROW_HEIGHT).max(1);
            if x < 18 || x >= width - 18 || y < 54 || y >= height - 12 {
                return LRESULT(0);
            }
            let row = (y - 54) / SAVED_PAGE_ROW_HEIGHT;
            if row < 0 || row >= visible_rows {
                return LRESULT(0);
            }
            let scroll = SAVED_PAGE_SCROLL.with(|value| value.get());
            let path = SAVED_PAGE_ITEMS.with(|items| {
                items.borrow().get(scroll + row as usize)
                    .map(|entry| entry.1.clone())
                    .filter(|value| !value.is_empty())
            });
            if let Some(path) = path {
                if let Err(error) = Command::new("explorer.exe")
                    .arg(format!("/select,{path}"))
                    .spawn()
                {
                    with_app(|app| app.show_error(&format!("Не удалось открыть папку загрузок: {error}")));
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let _ = SetCapture(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let x = (lparam.0 as u16 as i16) as i32;
            let y = ((lparam.0 >> 16) as u16 as i16) as i32;
            let width = SAVED_PAGE_WIDTH.with(|value| value.get());
            let parent = HWND(reference_data as *mut core::ffi::c_void);
            if (7..41).contains(&y) && x >= width - 48 && x < width - 8 {
                POPUP_INTERNAL_CLOSE.with(|closing| closing.set(true));
                let _ = DestroyWindow(hwnd);
                POPUP_INTERNAL_CLOSE.with(|closing| closing.set(false));
                return LRESULT(0);
            }

            let panel_height = SAVED_PAGE_HEIGHT.with(|value| value.get());
            if x < 18 || x >= width - 18 || y < 54 || y >= panel_height - 12 {
                return LRESULT(0);
            }
            let visible_rows = ((panel_height - 66) / SAVED_PAGE_ROW_HEIGHT).max(1);
            let row = (y - 54) / SAVED_PAGE_ROW_HEIGHT;
            if row < 0 || row >= visible_rows {
                return LRESULT(0);
            }
            let scroll = SAVED_PAGE_SCROLL.with(|value| value.get());
            let target = SAVED_PAGE_ITEMS.with(|items| {
                items.borrow().get(scroll + row as usize).map(|entry| entry.1.clone())
            });
            let Some(target) = target.filter(|value| !value.is_empty()) else {
                return LRESULT(0);
            };

            let action = SAVED_PAGE_ACTION.with(|value| value.get());
            if action == 4 {
                if let Ok(item) = target.parse::<usize>() {
                    with_app(|app| app.toggle_sidebar_preference(item));
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            let login = if action == 2 || action == 3 {
                target.parse::<usize>().ok()
                    .and_then(|selected| LOGIN_POPUP_LOGINS.with(|entries| entries.borrow().get(selected).cloned()))
            } else {
                None
            };

            POPUP_INTERNAL_CLOSE.with(|closing| closing.set(true));
            let _ = DestroyWindow(hwnd);
            POPUP_INTERNAL_CLOSE.with(|closing| closing.set(false));
            POPUP_DISMISS_CLICK_GUARD.with(|guard| guard.set(false));

            match action {
                1 => {
                    let path = HSTRING::from(target);
                    let result = unsafe {
                        ShellExecuteW(
                            Some(parent),
                            w!("open"),
                            &path,
                            PCWSTR::null(),
                            PCWSTR::null(),
                            SW_SHOWNORMAL,
                        )
                    };
                    if result.0 as isize <= 32 {
                        with_app(|app| app.show_error("Windows не смог открыть выбранный файл загрузки."));
                    }
                }
                2 => {
                    if let Some(login) = login {
                        with_app(|app| app.fill_saved_login(login));
                    }
                }
                3 => {
                    if let Some(login) = login {
                        with_app(|app| app.open_login_origin(login));
                    }
                }
                4 => {
                    if let Some(item) = target.parse::<usize>().ok() {
                        with_app(|app| app.toggle_sidebar_preference(item));
                    }
                }
                5 => {
                    if target == "translate-ru" {
                        with_app(|app| app.translate_page_to_russian());
                    } else if target == "restore" {
                        with_app(|app| app.restore_page_translation());
                    }
                }
                8 => {
                    with_app(|app| app.select_ai_provider(&target));
                }
                9 => {
                    with_app(|app| app.select_search_provider(&target));
                }
                _ => {
                    with_app(|app| app.navigate_to_url(target));
                }
            }
            if action != 4 {
                let _ = SetForegroundWindow(parent);
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_ACTIVATE as isize),
        WM_NCDESTROY => {
            SAVED_PAGE_CLOSE_HOVER.with(|hover| hover.set(false));
            SAVED_PAGES_WINDOW.with(|slot| {
                if slot.get() == hwnd.0 as isize { slot.set(0); }
            });
            SAVED_PAGE_HOVER.with(|hover| hover.set(-1));
            SAVED_PAGE_PREVIEW.with(|preview| *preview.borrow_mut() = None);
            SAVED_PAGE_SCROLL.with(|scroll| scroll.set(0));
            SAVED_PAGE_ITEMS.with(|items| items.borrow_mut().clear());
            SAVED_PAGE_TITLE.with(|title| title.borrow_mut().clear());
            SAVED_PAGE_EMPTY_MESSAGE.with(|message| message.borrow_mut().clear());
            SAVED_PAGE_ACTION.with(|action| action.set(0));
            SAVED_PAGE_WIDTH.with(|width| width.set(APP_MENU_WIDTH));
            LOGIN_POPUP_LOGINS.with(|entries| entries.borrow_mut().clear());
            let _ = RemoveWindowSubclass(hwnd, Some(saved_pages_popup_proc), subclass_id);
            DefSubclassProc(hwnd, message, wparam, lparam)
        }
        _ => DefSubclassProc(hwnd, message, wparam, lparam),
    }
}

unsafe extern "system" fn ai_close_button_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass_id: usize,
    reference_data: usize,
) -> LRESULT {
    match message {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut paint);
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            draw_round_rect(
                hdc,
                RECT { left: 1, top: 1, right: rect.right - 1, bottom: rect.bottom - 1 },
                9,
                rgb(52, 54, 64),
                rgb(72, 75, 87),
            );
            draw_centered_close_icon(
                hdc,
                rect.right / 2,
                rect.bottom / 2,
                rgb(213, 216, 226),
                5,
            );
            let _ = EndPaint(hwnd, &paint);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_LBUTTONDOWN => {
            let _ = SetCapture(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let _ = reference_data;
            with_app(|app| {
                app.hide_ai_panel();
                app.layout();
            });
            LRESULT(0)
        }
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(ai_close_button_proc), subclass_id);
            DefSubclassProc(hwnd, message, wparam, lparam)
        }
        _ => DefSubclassProc(hwnd, message, wparam, lparam),
    }
}

unsafe extern "system" fn ai_panel_popup_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass_id: usize,
    _reference_data: usize,
) -> LRESULT {
    match message {
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut paint);
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            fill_rect(hdc, rect, rgb(30, 31, 38));
            fill_rect(
                hdc,
                RECT { left: 0, top: 0, right: rect.right, bottom: AI_PANEL_HEADER_HEIGHT },
                rgb(39, 40, 47),
            );
            draw_weather_menu_edge(hdc, rect.right, AI_PANEL_HEADER_HEIGHT);
            let label = APP.with(|slot| {
                slot.try_borrow()
                    .ok()
                    .and_then(|value| value.as_ref().and_then(|app| {
                        app.ai_panel.as_ref().map(|panel| panel.provider_label.clone())
                    }))
                    .unwrap_or_else(|| "ИИ-помощник".to_string())
            });
            draw_text(
                hdc,
                &format!("ИИ-помощник · {label}"),
                RECT { left: 18, top: 2, right: rect.right - 56, bottom: AI_PANEL_HEADER_HEIGHT - 2 },
                rgb(237, 239, 245),
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
            let _ = EndPaint(hwnd, &paint);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_NCHITTEST => {
            let mut point = POINT {
                x: (lparam.0 as u16 as i16) as i32,
                y: ((lparam.0 >> 16) as u16 as i16) as i32,
            };
            let _ = ScreenToClient(hwnd, &mut point);
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            if point.y >= 0 && point.y < AI_PANEL_HEADER_HEIGHT {
                // Keep the header client-side so its real child close button
                // receives mouse input. The page's WebView starts below it.
                LRESULT(1)
            } else {
                DefSubclassProc(hwnd, message, wparam, lparam)
            }
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 as u16 as i16) as i32;
            let y = ((lparam.0 >> 16) as u16 as i16) as i32;
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            if y >= 0 && y < AI_PANEL_HEADER_HEIGHT && x >= rect.right - 52 {
                with_app(|app| {
                    app.hide_ai_panel();
                    app.layout();
                });
                LRESULT(0)
            } else {
                // Do not consume clicks intended for links, buttons, inputs or
                // other controls inside the AI provider's WebView.
                DefSubclassProc(hwnd, message, wparam, lparam)
            }
        }
        WM_SIZE => {
            with_app(|app| app.resize_ai_panel(hwnd));
            LRESULT(0)
        }
        WM_CLOSE => {
            with_app(|app| {
                app.hide_ai_panel();
                app.layout();
            });
            LRESULT(0)
        }
        WM_NCDESTROY => {
            let _ = RemoveWindowSubclass(hwnd, Some(ai_panel_popup_proc), subclass_id);
            with_app(|app| {
                if app.ai_panel.as_ref().map(|panel| panel.hwnd) == Some(hwnd) {
                    app.ai_panel = None;
                }
            });
            DefSubclassProc(hwnd, message, wparam, lparam)
        }
        _ => DefSubclassProc(hwnd, message, wparam, lparam),
    }
}

unsafe extern "system" fn address_subclass_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass_id: usize,
    _reference_data: usize,
) -> LRESULT {
    if message == WM_KEYDOWN && wparam.0 == 0x0D {
        with_app(|app| app.navigate_from_address());
        return LRESULT(0);
    }
    if message == WM_SETFOCUS {
        let result = DefSubclassProc(hwnd, message, wparam, lparam);
        let _ = SendMessageW(
            hwnd,
            EM_SETSEL,
            Some(WPARAM(0)),
            Some(LPARAM(-1)),
        );
        return result;
    }
    if message == WM_LBUTTONUP {
        let result = DefSubclassProc(hwnd, message, wparam, lparam);
        let _ = SendMessageW(
            hwnd,
            EM_SETSEL,
            Some(WPARAM(0)),
            Some(LPARAM(-1)),
        );
        return result;
    }
    if message == WM_NCDESTROY {
        let _ = RemoveWindowSubclass(hwnd, Some(address_subclass_proc), subclass_id);
    }
    DefSubclassProc(hwnd, message, wparam, lparam)
}

fn close_transient_popups(owner: HWND) {
    let app_menu = APP_MENU_WINDOW.with(|slot| slot.replace(0));
    let saved_pages = SAVED_PAGES_WINDOW.with(|slot| slot.replace(0));
    APP_MENU_HOVER.with(|hover| hover.set(-1));
    SAVED_PAGE_HOVER.with(|hover| hover.set(-1));
    APP_MENU_CLOSE_HOVER.with(|hover| hover.set(false));
    SAVED_PAGE_CLOSE_HOVER.with(|hover| hover.set(false));
    POPUP_DISMISS_CLICK_GUARD.with(|guard| guard.set(false));

    unsafe {
        let _ = KillTimer(Some(owner), TIMER_SIDEBAR);
        if app_menu != 0 {
            let _ = DestroyWindow(HWND(app_menu as *mut core::ffi::c_void));
        }
        if saved_pages != 0 {
            let _ = DestroyWindow(HWND(saved_pages as *mut core::ffi::c_void));
        }
    }

    let was_open_or_opening = SIDEBAR_TARGET.with(|target| target.get() >= 0);
    SIDEBAR_VISIBLE.with(|visible| visible.set(was_open_or_opening));
    SIDEBAR_X.with(|x| x.set(if was_open_or_opening { 0 } else { -SIDEBAR_WIDTH }));
    SIDEBAR_TARGET.with(|target| target.set(if was_open_or_opening { 0 } else { -SIDEBAR_WIDTH }));
    SIDEBAR_ANIMATION_STARTED.with(|started| *started.borrow_mut() = None);
    with_app(|app| unsafe {
        let _ = ShowWindow(app.sidebar, SW_HIDE);
        if let Some(panel) = app.ai_panel.as_ref() {
            if let Some(controller) = panel.controller.as_ref() {
                let _ = controller.SetIsVisible(false);
            }
            let _ = ShowWindow(panel.hwnd, SW_HIDE);
        }
        if let Some(panel) = app.personalization_panel.as_ref() {
            if let Some(controller) = panel.controller.as_ref() {
                let _ = controller.SetIsVisible(false);
            }
            let _ = ShowWindow(panel.hwnd, SW_HIDE);
        }
    });
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        // Explicitly accept non-client creation. Returning zero here makes
        // CreateWindowExW fail with the misleading ERROR_SUCCESS (0x00000000).
        WM_NCCREATE => LRESULT(1),
        WM_NCCALCSIZE => LRESULT(0),
        WM_NCPAINT => LRESULT(0),
        WM_NCACTIVATE => LRESULT(1),
        WM_GETMINMAXINFO => {
            let limits = &mut *(lparam.0 as *mut MINMAXINFO);
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut monitor_info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut monitor_info).as_bool() {
                // Keep the maximized custom frame inside the work area so the
                // Windows taskbar remains visible and interactive.
                limits.ptMaxPosition.x = monitor_info.rcWork.left - monitor_info.rcMonitor.left;
                limits.ptMaxPosition.y = monitor_info.rcWork.top - monitor_info.rcMonitor.top;
                limits.ptMaxSize.x = monitor_info.rcWork.right - monitor_info.rcWork.left;
                let work_height = monitor_info.rcWork.bottom - monitor_info.rcWork.top;
                let auto_hide_taskbar_area = monitor_info.rcWork.left == monitor_info.rcMonitor.left
                    && monitor_info.rcWork.top == monitor_info.rcMonitor.top
                    && monitor_info.rcWork.right == monitor_info.rcMonitor.right
                    && monitor_info.rcWork.bottom == monitor_info.rcMonitor.bottom;
                // An auto-hidden taskbar can make the work area equal the entire monitor.
                // Keep a tiny bottom edge outside the custom popup frame so Windows can
                // detect the cursor at the screen edge and reveal the taskbar.
                limits.ptMaxSize.y = work_height - if auto_hide_taskbar_area { 2 } else { 0 };
                limits.ptMinTrackSize.x = 720;
                limits.ptMinTrackSize.y = 520;
            }
            LRESULT(0)
        }
        WM_NCHITTEST => {
            // Force resize-border points to HTCLIENT before testing caption drag.
            // Otherwise Windows sends WM_NCLBUTTONDOWN and the custom resize
            // handler never receives the mouse-down message.
            let screen_x = (lparam.0 as u16 as i16) as i32;
            let screen_y = ((lparam.0 >> 16) as u16 as i16) as i32;
            let mut client_point = POINT { x: screen_x, y: screen_y };
            let _ = ScreenToClient(hwnd, &mut client_point);
            if !IsZoomed(hwnd).as_bool()
                && window_resize_edges(
                    client_point.x,
                    client_point.y,
                    app_client_width(hwnd),
                    app_client_height(hwnd),
                ) != 0 {
                return LRESULT(1);
            }
            let drag_area = APP.with(|slot| {
                slot.try_borrow()
                    .ok()
                    .and_then(|value| value.as_ref().map(|app| app.caption_drag_area(client_point.x, client_point.y)))
                    .unwrap_or(false)
            });
            if drag_area { LRESULT(2) } else { LRESULT(1) }
        }
        WM_NCLBUTTONDBLCLK => {
            if wparam.0 as i32 == 2 {
                let command = if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE };
                let _ = ShowWindow(hwnd, command);
                LRESULT(0)
            } else {
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
        }
        WM_TIMER if wparam.0 == TIMER_ADBLOCK_READY => {
            if !ADBLOCK_ENABLED.load(Ordering::Relaxed) {
                let _ = KillTimer(Some(hwnd), TIMER_ADBLOCK_READY);
            } else if ADBLOCK_ENGINE.get().is_some() {
                let _ = KillTimer(Some(hwnd), TIMER_ADBLOCK_READY);
                // Some pages complete navigation while the filter engine is
                // still initializing. Apply their cosmetic rules now that the
                // engine is ready instead of leaving those ads on screen.
                with_app(|app| {
                    let tab_ids: Vec<usize> = app.tabs.iter().map(|tab| tab.id).collect();
                    for tab_id in tab_ids {
                        app.apply_ad_cosmetics_to_tab(tab_id);
                    }
                });
            } else if !ADBLOCK_ENGINE_INIT_STARTED.load(Ordering::Acquire) {
                initialize_adblock_engine_async();
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_WEATHER_EFFECT => {
            with_app(|app| {
                let toolbar_mode = matches!(WEATHER_EFFECT_MODE.with(|mode| mode.get()), 1 | 2);
                let menu_mode = WEATHER_EFFECT_MENUS.with(|enabled| enabled.get());
                let active = !app.window_minimized
                    && (toolbar_mode || menu_mode)
                    && WEATHER_EFFECT_KIND.with(|kind| kind.get()) != 0;
                if active {
                    WEATHER_EFFECT_FRAME.with(|frame| frame.set(weather_effect_frame() as u32));
                    if toolbar_mode {
                        let width = app.client_width();
                        // Only this 18px weather chip is animated. The rest of
                        // the toolbar remains untouched, eliminating full-bar flicker.
                        let dirty = RECT {
                            left: (width - 300).max(0),
                            top: TOOLBAR_TOP,
                            right: (width - 282).max(0),
                            bottom: WEB_TOP,
                        };
                        let _ = InvalidateRect(Some(hwnd), Some(&dirty), false);
                    }
                    if menu_mode {
                        app.invalidate_weather_menu_surfaces();
                    }
                } else {
                    let _ = KillTimer(Some(hwnd), TIMER_WEATHER_EFFECT);
                }
            });
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_SIDEBAR => {
            with_app(|app| {
                let target = SIDEBAR_TARGET.with(|value| value.get());
                let from = SIDEBAR_ANIMATION_FROM.with(|value| value.get());
                let elapsed = SIDEBAR_ANIMATION_STARTED.with(|started| {
                    started.borrow().as_ref().map(|instant| instant.elapsed()).unwrap_or_default()
                });
                let progress = (elapsed.as_secs_f64() / 0.28).clamp(0.0, 1.0);
                // Smoothstep has zero velocity at both ends, so the panel
                // starts and stops gently even when a timer tick is delayed.
                let eased = progress * progress * (3.0 - 2.0 * progress);
                let next = if progress >= 1.0 {
                    target
                } else {
                    (from as f64 + (target - from) as f64 * eased).round() as i32
                };
                SIDEBAR_X.with(|x| x.set(next));
                let height = app.client_height();
                let mut screen_origin = POINT { x: 0, y: WEB_TOP };
                unsafe {
                    let _ = ClientToScreen(hwnd, &mut screen_origin);
                    let _ = SetWindowPos(
                        app.sidebar,
                        None,
                        screen_origin.x + next,
                        screen_origin.y,
                        SIDEBAR_WIDTH,
                        (height - WEB_TOP).max(1),
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                    if progress >= 1.0 {
                        let _ = KillTimer(Some(hwnd), TIMER_SIDEBAR);
                        SIDEBAR_ANIMATION_STARTED.with(|started| *started.borrow_mut() = None);
                        if target < 0 {
                            let _ = ShowWindow(app.sidebar, SW_HIDE);
                            SIDEBAR_VISIBLE.with(|visible| visible.set(false));
                            // WebView keeps its full width throughout the slide.
                            app.update_webview_bounds();
                        } else {
                            let _ = InvalidateRect(Some(app.sidebar), None, false);
                            let _ = UpdateWindow(app.sidebar);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOVE => {
            // Moving the top-level window can generate many WM_MOVE messages
            // per second. Move only the floating panels; never run layout(),
            // invalidate the browser chrome or resize WebView2 during a drag.
            with_app(|app| app.move_overlay_panels());
            LRESULT(0)
        }
        WM_SIZE if wparam.0 == 1 => {
            close_transient_popups(hwnd);
            with_app(|app| {
                app.window_minimized = true;
                // Stop rendering in the main tabs and any floating WebView
                // panels while the browser is minimized.
                app.hide_ai_panel();
                app.hide_personalization_panel();
                app.refresh_weather_effect_timer();
                app.update_webview_bounds();
            });
            LRESULT(0)
        }
        WM_SIZE => {
            with_app(|app| {
                app.window_minimized = false;
                app.layout();
                app.refresh_weather_effect_timer();
            });
            LRESULT(0)
        }
        WM_XBUTTONDOWN => {
            let button = ((wparam.0 >> 16) & 0xffff) as u16;
            match mouse_navigation_direction(button) {
                Some(false) => with_app(|app| app.navigate_back()),
                Some(true) => with_app(|app| app.navigate_forward()),
                None => return DefWindowProcW(hwnd, message, wparam, lparam),
            }
            LRESULT(1)
        }
        WM_APPCOMMAND => {
            let command = ((lparam.0 >> 16) & 0x07ff) as u16;
            match mouse_navigation_direction(command) {
                Some(false) => with_app(|app| app.navigate_back()),
                Some(true) => with_app(|app| app.navigate_forward()),
                None => return DefWindowProcW(hwnd, message, wparam, lparam),
            }
            LRESULT(1)
        }
        WM_MOUSEMOVE => {
            if wparam.0 & 0x0001 != 0 {
                let resize_state = WINDOW_RESIZE_STATE.with(|state| *state.borrow());
                if let Some(state) = resize_state {
                    let mut cursor = POINT::default();
                    let _ = GetCursorPos(&mut cursor);
                    let (left, top, right, bottom) = resized_window_bounds(state, cursor.x, cursor.y);
                    let _ = SetWindowPos(
                        hwnd, None, left, top, right - left, bottom - top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    return LRESULT(0);
                }
            }
            let x = (lparam.0 as u16 as i16) as i32;
            let y = ((lparam.0 >> 16) as u16 as i16) as i32;
            let width_now = app_client_width(hwnd);

            // Dragging begins only after the pointer moves beyond a small
            // threshold, so ordinary clicks still activate tabs and the close
            // button keeps its existing click behavior.
            if wparam.0 & 0x0001 != 0 {
                let drag_id = TAB_DRAG_ID.with(|slot| slot.get());
                if let Some(tab_id) = drag_id {
                    let (start_x, start_y) = TAB_DRAG_START.with(|start| start.get());
                    let crossed_threshold = (x - start_x).abs() >= 6 || (y - start_y).abs() >= 6;
                    if crossed_threshold {
                        TAB_DRAGGING.with(|dragging| dragging.set(true));
                    }
                    if TAB_DRAGGING.with(|dragging| dragging.get()) {
                        with_app(|app| {
                            if let Some(from) = app.tab_index(tab_id) {
                                if let Some(to) = tab_drop_index_for_x(app.client_width(), app.tabs.len(), x) {
                                    if from != to { app.reorder_tab(from, to); }
                                }
                            }
                        });
                    }
                }
            }
            let control_hover = if (0..TITLEBAR_HEIGHT).contains(&y) {
                if x >= width_now - WINDOW_BUTTON_WIDTH { 2 }
                else if x >= width_now - WINDOW_BUTTON_WIDTH * 2 { 1 }
                else if x >= width_now - WINDOW_BUTTON_WIDTH * 3 { 0 }
                else { -1 }
            } else { -1 };
            let control_changed = WINDOW_CONTROL_HOVER.with(|hover| {
                let old = hover.replace(control_hover);
                old != control_hover
            });
            if control_changed {
                let dirty = RECT {
                    left: width_now - WINDOW_BUTTON_WIDTH * 3,
                    top: 0,
                    right: width_now,
                    bottom: TITLEBAR_HEIGHT,
                };
                let _ = InvalidateRect(Some(hwnd), Some(&dirty), false);
            }
            with_app(|app| {
                let width = app.client_width();
                let toolbar_hover = if (TOOLBAR_TOP..TOOLBAR_TOP + TOOLBAR_HEIGHT).contains(&y) {
                    if (10..44).contains(&x) { 0 }
                    else if (48..82).contains(&x) { 1 }
                    else if (84..118).contains(&x) { 2 }
                    else if (120..154).contains(&x) { 3 }
                    else if x >= width - 282 && x < width - 238 { 4 }
                    else if x >= width - 236 && x < width - 192 { 5 }
                    else if x >= width - 192 && x < width - 148 { 6 }
                    else if x >= width - 148 && x < width - 104
                        && SITE_WIDGETS_TOOLBAR_BUTTON.load(Ordering::Relaxed) { 7 }
                    else if (46..78).contains(&y) && x >= width - 43 && x < width - 11 { 8 }
                    else { -1 }
                } else { -1 };
                let previous_hover = TOOLBAR_HOVER.with(|hover| {
                    let previous = hover.get();
                    hover.set(toolbar_hover);
                    previous
                });
                let changed = previous_hover != toolbar_hover;
                let clear_sidebar_hover = if y < WEB_TOP || x >= SIDEBAR_WIDTH {
                    SIDEBAR_HOVER.with(|hover| hover.replace(-1) != -1)
                } else {
                    false
                };
                if changed {
                    if previous_hover >= 0 { app.invalidate_toolbar_button(previous_hover); }
                    if toolbar_hover >= 0 { app.invalidate_toolbar_button(toolbar_hover); }
                }
                if clear_sidebar_hover { app.invalidate_sidebar(); }
            });
            LRESULT(0)
        }
        WM_KILLFOCUS => {
            WINDOW_RESIZE_STATE.with(|state| { state.borrow_mut().take(); });
            let _ = ReleaseCapture();
            let previous_window_hover = WINDOW_CONTROL_HOVER.with(|hover| hover.replace(-1));
            if previous_window_hover >= 0 {
                let width = app_client_width(hwnd);
                let dirty = RECT { left: width - WINDOW_BUTTON_WIDTH * 3, top: 0, right: width, bottom: TITLEBAR_HEIGHT };
                let _ = InvalidateRect(Some(hwnd), Some(&dirty), false);
            }
            let previous_hover = TOOLBAR_HOVER.with(|hover| hover.replace(-1));
            let clear_sidebar_hover = SIDEBAR_HOVER.with(|hover| hover.replace(-1) != -1);
            with_app(|app| {
                if previous_hover >= 0 { app.invalidate_toolbar_button(previous_hover); }
                if clear_sidebar_hover { app.invalidate_sidebar(); }
            });
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut paint);
            with_app(|app| app.paint(hdc));
            let _ = EndPaint(hwnd, &paint);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_LBUTTONDOWN => {
            let local_x = (lparam.0 as u16 as i16) as i32;
            let local_y = ((lparam.0 >> 16) as u16 as i16) as i32;
            let width = app_client_width(hwnd);
            if !IsZoomed(hwnd).as_bool() {
                let edges = window_resize_edges(local_x, local_y, width, app_client_height(hwnd));
                if edges != 0 {
                    let mut rect = RECT::default();
                    let mut cursor = POINT::default();
                    let _ = GetWindowRect(hwnd, &mut rect);
                    let _ = GetCursorPos(&mut cursor);
                    WINDOW_RESIZE_STATE.with(|state| {
                        *state.borrow_mut() = Some(WindowResizeState {
                            start_x: cursor.x, start_y: cursor.y,
                            left: rect.left, top: rect.top, right: rect.right, bottom: rect.bottom,
                            edges,
                        });
                    });
                    let _ = SetCapture(hwnd);
                    return LRESULT(0);
                }
            }
            let mut point = POINT { x: local_x, y: local_y };
            let _ = ClientToScreen(hwnd, &mut point);
            // Remember the tab under the pointer. The actual reorder starts
            // later in WM_MOUSEMOVE after the drag threshold is crossed.
            TAB_DRAG_ID.with(|slot| slot.set(None));
            TAB_DRAGGING.with(|dragging| dragging.set(false));
            TAB_DRAG_START.with(|start| start.set((local_x, local_y)));
            if (TAB_TOP..=TAB_TOP + TAB_HEIGHT).contains(&local_y) {
                with_app(|app| {
                    let tab_width = tab_width_for(app.client_width(), app.tabs.len());
                    let step = tab_width + 4;
                    for index in 0..app.tabs.len() {
                        let left = 12 + index as i32 * step;
                        let right = left + tab_width;
                        if local_x >= left && local_x <= right && local_x < right - 30 {
                            TAB_DRAG_ID.with(|slot| slot.set(Some(app.tabs[index].id)));
                            break;
                        }
                    }
                });
            }
            let address_right = width - 300;
            let saved_action = SAVED_PAGE_ACTION.with(|action| action.get());
            let popup_values = [
                APP_MENU_WINDOW.with(|slot| slot.get()),
                SAVED_PAGES_WINDOW.with(|slot| slot.get()),
            ];
            for (popup_index, value) in popup_values.into_iter().enumerate() {
                if value == 0 { continue; }
                let popup = HWND(value as *mut core::ffi::c_void);
                let mut popup_rect = RECT::default();
                let _ = GetWindowRect(popup, &mut popup_rect);
                let inside = point.x >= popup_rect.left && point.x < popup_rect.right
                    && point.y >= popup_rect.top && point.y < popup_rect.bottom;
                let same_trigger = if popup_index == 0 {
                    (TOOLBAR_TOP..=TOOLBAR_TOP + TOOLBAR_HEIGHT).contains(&local_y)
                        && (46..=78).contains(&local_y)
                        && local_x >= width - 43 && local_x < width - 11
                } else {
                    match saved_action {
                        1 => (TOOLBAR_TOP..=TOOLBAR_TOP + TOOLBAR_HEIGHT).contains(&local_y)
                            && local_x >= width - 282 && local_x < width - 238,
                        4 => {
                            let sidebar_left = SIDEBAR_X.with(|value| value.get());
                            let panel_height = app_client_height(hwnd);
                            SIDEBAR_VISIBLE.with(|visible| visible.get())
                                && local_y >= WEB_TOP
                                && local_x >= sidebar_left
                                && local_x < sidebar_left + SIDEBAR_WIDTH
                                && local_y >= panel_height - 58
                                && local_y <= panel_height - 8
                        }
                        5 => (TOOLBAR_TOP..=TOOLBAR_TOP + TOOLBAR_HEIGHT).contains(&local_y)
                            && local_x >= width - 236 && local_x < width - 192,
                        9 => (TOOLBAR_TOP..=TOOLBAR_TOP + TOOLBAR_HEIGHT).contains(&local_y)
                            && local_x >= address_right - 94 && local_x <= address_right,
                        _ => false,
                    }
                };
                if !inside && !same_trigger {
                    APP_MENU_WINDOW.with(|slot| {
                        if slot.get() == value { slot.set(0); }
                    });
                    SAVED_PAGES_WINDOW.with(|slot| {
                        if slot.get() == value { slot.set(0); }
                    });
                    let _ = DestroyWindow(popup);
                }
            }
            let _ = SetCapture(hwnd);
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_LBUTTONUP => {
            let was_resizing = WINDOW_RESIZE_STATE.with(|state| state.borrow_mut().take().is_some());
            let _ = ReleaseCapture();
            if was_resizing { return LRESULT(0); }
            let was_tab_drag = TAB_DRAGGING.with(|dragging| dragging.replace(false));
            TAB_DRAG_ID.with(|slot| slot.set(None));
            if POPUP_DISMISS_CLICK_GUARD.with(|guard| guard.replace(false)) {
                return LRESULT(0);
            }
            let x = (lparam.0 as u16 as i16) as i32;
            let y = ((lparam.0 >> 16) as u16 as i16) as i32;
            if !was_tab_drag {
                with_app(|app| app.on_mouse_up(x, y));
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let command_id = (wparam.0 & 0xFFFF) as i32;
            if command_id == ID_ADDRESS {
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, message, wparam, lparam)
        }
        WM_CTLCOLOREDIT => {
            let brush = APP.with(|slot| {
                if let Ok(mut value) = slot.try_borrow_mut() {
                    if let Some(app) = value.as_mut() {
                        let dc = HDC(wparam.0 as *mut core::ffi::c_void);
                        let _ = SetTextColor(dc, rgb(239, 237, 245));
                        let _ = SetBkColor(dc, rgb(43, 44, 52));
                        return app.input_brush;
                    }
                }
                HBRUSH::default()
            });
            LRESULT(brush.0 as isize)
        }
        WM_DESTROY => {
            with_app(|app| app.shutdown());
            let icon = CUSTOM_WINDOW_ICON.with(|slot| slot.replace(0));
            if icon != 0 {
                let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(0)));
                let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(0)));
                let _ = DestroyIcon(HICON(icon as *mut core::ffi::c_void));
            }
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}

#[cfg(test)]
mod privacy_and_adblock_tests {
    use super::*;

    #[test]
    fn network_filter_allow_exception_is_not_overridden_by_host_fallback() {
        assert!(!should_block_ad_request(
            false,
            true,
            "https://doubleclick.net/pagead/allowed.js"
        ));
    }

    #[test]
    fn known_ad_host_is_blocked_while_filter_engine_initializes() {
        assert!(should_block_ad_request(
            false,
            false,
            "https://ads.doubleclick.net/pagead/ads"
        ));
    }

    #[test]
    fn explicit_filter_block_is_preserved_when_engine_is_ready() {
        assert!(should_block_ad_request(
            true,
            true,
            "https://example.com/track"
        ));
    }

    #[test]
    fn site_widget_position_accepts_only_supported_layouts() {
        let mut settings = default_newtab_settings();
        settings["siteWidgetPosition"] = serde_json::json!("right-middle");
        assert_eq!(
            sanitize_newtab_settings(&settings)["siteWidgetPosition"],
            serde_json::json!("right-middle")
        );

        settings["siteWidgetPosition"] = serde_json::json!("top-right");
        assert_eq!(
            sanitize_newtab_settings(&settings)["siteWidgetPosition"],
            serde_json::json!("top-right")
        );

        settings["siteWidgetPosition"] = serde_json::json!("unsupported");
        assert_eq!(
            sanitize_newtab_settings(&settings)["siteWidgetPosition"],
            serde_json::json!("toolbar")
        );
    }

    #[test]
    fn resize_edge_selection_covers_sides_and_corners() {
        assert_eq!(window_resize_edges(2, 2, 1200, 800), 5);
        assert_eq!(window_resize_edges(1198, 2, 1200, 800), 6);
        assert_eq!(window_resize_edges(2, 400, 1200, 800), 1);
        assert_eq!(window_resize_edges(600, 400, 1200, 800), 0);
    }

    #[test]
    fn resize_bounds_enforce_minimum_window_size() {
        let state = WindowResizeState {
            start_x: 100,
            start_y: 100,
            left: 0,
            top: 0,
            right: 1000,
            bottom: 800,
            edges: 1 | 4,
        };
        assert_eq!(resized_window_bounds(state, 500, 500), (280, 280, 1000, 800));
    }

    #[test]
    fn tab_drag_targets_nearest_tab_without_changing_tab_count() {
        assert_eq!(tab_drop_index_for_x(1180, 3, 127), Some(0));
        assert_eq!(tab_drop_index_for_x(1180, 3, 361), Some(1));
        assert_eq!(tab_drop_index_for_x(1180, 3, 595), Some(2));
        assert_eq!(tab_drop_index_for_x(1180, 0, 300), None);
    }

    #[test]
    fn sanitized_settings_keep_the_selected_weather_effect_mode() {
        let mut settings = default_newtab_settings();
        settings["weatherEffectMode"] = serde_json::json!("both");
        assert_eq!(
            sanitize_newtab_settings(&settings)["weatherEffectMode"],
            serde_json::json!("both")
        );
        settings["weatherEffectMode"] = serde_json::json!("invalid");
        assert_eq!(
            sanitize_newtab_settings(&settings)["weatherEffectMode"],
            serde_json::json!("home")
        );
    }

    #[test]
    fn weather_effect_mode_accepts_only_supported_values() {
        assert_eq!(weather_effect_mode(&serde_json::json!({"weatherEffectMode":"home"})), 3);
        assert_eq!(weather_effect_mode(&serde_json::json!({"weatherEffectMode":"toolbar"})), 1);
        assert_eq!(weather_effect_mode(&serde_json::json!({"weatherEffectMode":"both"})), 2);
        assert_eq!(weather_effect_mode(&serde_json::json!({"weatherEffectMode":"off"})), 0);
        assert_eq!(weather_effect_mode(&serde_json::json!({"weatherEffectMode":"unexpected"})), 3);
    }

    #[test]
    fn weather_codes_map_to_visual_effect_types() {
        assert_eq!(weather_effect_kind(61, true), 1);
        assert_eq!(weather_effect_kind(95, true), 3);
        assert_eq!(weather_effect_kind(73, true), 2);
        assert_eq!(weather_effect_kind(45, true), 4);
        assert_eq!(weather_effect_kind(3, true), 5);
        assert_eq!(weather_effect_kind(1, true), 7);
        assert_eq!(weather_effect_kind(0, true), 6);
        assert_eq!(weather_effect_kind(0, false), 8);
        assert_eq!(weather_effect_kind(-1, true), 0);
    }

    #[test]
    fn menu_weather_is_opt_in_and_sanitized() {
        assert!(!weather_effect_menus_enabled(&default_newtab_settings()));
        let mut settings = default_newtab_settings();
        settings["weatherEffectsMenus"] = serde_json::json!(true);
        let clean = sanitize_newtab_settings(&settings);
        assert!(weather_effect_menus_enabled(&clean));
        settings["weatherEffectsMenus"] = serde_json::json!("yes");
        assert!(!weather_effect_menus_enabled(&sanitize_newtab_settings(&settings)));
    }

    #[test]
    fn mouse_side_buttons_map_back_and_forward_in_order() {
        assert_eq!(mouse_navigation_direction(1), Some(false));
        assert_eq!(mouse_navigation_direction(2), Some(true));
        assert_eq!(mouse_navigation_direction(3), None);
    }

    #[test]
    fn host_fallback_does_not_match_lookalike_domains() {
        assert!(!should_block_ad_request(
            false,
            false,
            "https://notdoubleclick.net/resource"
        ));
        assert!(!should_block_ad_request(
            false,
            false,
            "https://doubleclick.net.example.org/resource"
        ));
    }
}
