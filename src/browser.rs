use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, DocumentTitleChangedEventHandler,
    NewWindowRequestedEventHandler, SourceChangedEventHandler,
};
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, Ellipse,
    EndPaint, FillRect, GetStockObject, InvalidateRect, PAINTSTRUCT, RoundRect, SelectObject,
    SetBkColor, SetBkMode, SetTextColor, DEFAULT_GUI_FONT,
    DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, HBRUSH, HDC,
    HGDIOBJ, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Controls::SetWindowTheme;
use windows::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass,
};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS_NAME: PCWSTR = w!("RustVBrowserWindow");
const ID_ADDRESS: i32 = 106;
const ADDRESS_SUBCLASS_ID: usize = 1;
const MENU_SEARCH_BASE: usize = 6100;
const TAB_TOP: i32 = 6;
const TAB_HEIGHT: i32 = 38;
const TOOLBAR_TOP: i32 = 53;
const TOOLBAR_HEIGHT: i32 = 47;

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

pub fn register_window_class(instance: HINSTANCE) -> Result<(), String> {
    let class = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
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

        // Ask Windows 11 to use its dark caption when the OS supports it.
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

impl Browser {
    pub fn new(
        hwnd: HWND,
        instance: HINSTANCE,
        environment: ICoreWebView2Environment,
    ) -> Self {
        let provider = load_search_provider();
        let address = unsafe {
            create_control(
                instance,
                hwnd,
                w!("EDIT"),
                "",
                204,
                60,
                700,
                32,
                ID_ADDRESS,
                WINDOW_EX_STYLE(0),
                // Borderless single-line edit. Its rounded shell is painted by the parent.
                WINDOW_STYLE(0x0080),
            )
        };

        unsafe {
            let _ = SetWindowTheme(address, w!("DarkMode_Explorer"), PCWSTR::null());
            let brush = GetStockObject(DEFAULT_GUI_FONT);
            let _ = SendMessageW(
                address,
                WM_SETFONT,
                Some(WPARAM(brush.0 as usize)),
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
            input_brush: unsafe { CreateSolidBrush(rgb(43, 42, 51)) },
            tabs: Vec::new(),
            active: 0,
            next_tab_id: 1,
            search_provider: provider,
        }
    }

    fn add_tab(&mut self, initial_url: Option<String>) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;

        let start_url = initial_url.unwrap_or_else(|| self.search_provider.home().to_string());
        self.tabs.push(Tab {
            id,
            title: "Новая вкладка".to_string(),
            url: start_url,
            controller: None,
            webview: None,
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
        self.tabs[index].controller = Some(controller);
        self.tabs[index].webview = Some(webview.clone());
        self.install_events(tab_id, &webview);

        let url = self.tabs[index].url.clone();
        unsafe {
            let _ = webview.Navigate(&HSTRING::from(url));
        }
        self.layout();
    }

    fn install_events(&self, tab_id: usize, webview: &ICoreWebView2) {
        unsafe {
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

            let source_handler = SourceChangedEventHandler::create(Box::new(
                move |sender, _args| {
                    if let Some(sender) = sender {
                        let mut source = PWSTR::null();
                        if sender.Source(&mut source).is_ok() {
                            let source = take_wide_string(source);
                            with_app(|app| app.update_source(tab_id, source));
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

        if index == self.active {
            let caption = format!("{} — RustV Browser", self.tabs[index].title);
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
        if !source.is_empty() {
            self.tabs[index].url = source.clone();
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
        let caption = format!("{} — RustV Browser", self.tabs[index].title);
        unsafe {
            let _ = SetWindowTextW(self.hwnd, &HSTRING::from(caption));
        }
        self.layout();
        self.invalidate();
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }

        if self.tabs.len() == 1 {
            let home = self.search_provider.home().to_string();
            self.tabs[0].url = home.clone();
            self.tabs[0].title = "Новая вкладка".to_string();
            if let Some(webview) = self.tabs[0].webview.as_ref() {
                unsafe {
                    let _ = webview.Navigate(&HSTRING::from(home));
                }
            }
            self.refresh_address();
            self.invalidate();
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

    fn navigate_home(&mut self) {
        let home = self.search_provider.home().to_string();
        if let Some(tab) = self.tabs.get_mut(self.active) {
            tab.url = home.clone();
        }
        if let Some(webview) = self.tabs.get(self.active).and_then(|tab| tab.webview.clone()) {
            unsafe {
                let _ = webview.Navigate(&HSTRING::from(home));
            }
        }
    }

    fn change_search_provider(&mut self, x: i32, y: i32) {
        let menu = match unsafe { CreatePopupMenu() } {
            Ok(menu) => menu,
            Err(_) => return,
        };

        unsafe {
            let entries = [
                (MENU_SEARCH_BASE, w!("Google")),
                (MENU_SEARCH_BASE + 1, w!("DuckDuckGo")),
                (MENU_SEARCH_BASE + 2, w!("Duck.com")),
                (MENU_SEARCH_BASE + 3, w!("YouTube")),
                (MENU_SEARCH_BASE + 4, w!("Wikipedia")),
            ];
            for (id, label) in entries {
                let mut flags = MF_STRING;
                if id - MENU_SEARCH_BASE == self.search_provider.index() {
                    flags |= MF_CHECKED;
                }
                let _ = AppendMenuW(menu, flags, id, label);
            }

            let mut point = POINT { x, y };
            let _ = ClientToScreen(self.hwnd, &mut point);
            let selected = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                Some(0),
                self.hwnd,
                None,
            );
            let selected_id = selected.0 as usize;
            let _ = DestroyMenu(menu);

            if selected_id >= MENU_SEARCH_BASE
                && selected_id < MENU_SEARCH_BASE + 5
            {
                let provider = SearchProvider::from_index(selected_id - MENU_SEARCH_BASE);
                self.search_provider = provider;
                let path = settings_path();
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(path, provider.key());
                self.invalidate();
            }
        }
    }

    fn on_mouse_up(&mut self, x: i32, y: i32) {
        let width = self.client_width();

        if y >= TAB_TOP && y <= TAB_TOP + TAB_HEIGHT + 4 {
            let tab_width = tab_width_for(width, self.tabs.len());
            let step = tab_width + 7;
            let plus_x = 14 + self.tabs.len() as i32 * step;
            if x >= plus_x && x <= plus_x + 36 {
                self.add_tab(None);
                return;
            }

            for index in 0..self.tabs.len() {
                let left = 14 + index as i32 * step;
                let right = left + tab_width;
                if x >= left && x <= right {
                    if x >= right - 31 {
                        self.close_tab(index);
                    } else {
                        self.activate_tab(index);
                    }
                    return;
                }
            }
        }

        if (TOOLBAR_TOP..=TOOLBAR_TOP + TOOLBAR_HEIGHT).contains(&y) {
            if (12..48).contains(&x) {
                self.navigate_back();
            } else if (52..88).contains(&x) {
                self.navigate_forward();
            } else if (92..128).contains(&x) {
                self.reload();
            } else if (132..166).contains(&x) {
                self.navigate_home();
            } else if x >= width - 145 {
                self.change_search_provider(x, y);
            } else if x >= 170 {
                unsafe {
                    let _ = SetFocus(Some(self.address));
                }
            }
        }
    }

    fn client_width(&self) -> i32 {
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut client);
        }
        client.right - client.left
    }

    fn layout(&self) {
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut client);
        }
        let width = (client.right - client.left).max(0);
        let height = (client.bottom - client.top).max(0);

        let address_left = 204;
        let address_right = (width - 164).max(address_left + 120);
        unsafe {
            let _ = MoveWindow(
                self.address,
                address_left,
                TOOLBAR_TOP + 8,
                address_right - address_left - 4,
                31,
                true,
            );
        }

        let web_bounds = RECT {
            left: 0,
            top: 103,
            right: width,
            bottom: height.max(103),
        };
        for (index, tab) in self.tabs.iter().enumerate() {
            if let Some(controller) = &tab.controller {
                unsafe {
                    let _ = controller.SetBounds(web_bounds);
                    let _ = controller.SetIsVisible(index == self.active);
                }
            }
        }
        self.invalidate();
    }

    fn paint(&self, hdc: HDC) {
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut client);
        }
        let width = client.right - client.left;
        let height = client.bottom - client.top;

        // Firefox-inspired chrome: charcoal tab strip, softer active tab,
        // a single rounded URL field, and quiet monochrome navigation glyphs.
        fill_rect(hdc, RECT { left: 0, top: 0, right: width, bottom: 103 }, rgb(28, 27, 34));
        fill_rect(hdc, RECT { left: 0, top: 48, right: width, bottom: 49 }, rgb(47, 45, 55));
        fill_rect(hdc, RECT { left: 0, top: 102, right: width, bottom: 103 }, rgb(47, 45, 55));

        let tab_width = tab_width_for(width, self.tabs.len());
        let step = tab_width + 7;
        for (index, tab) in self.tabs.iter().enumerate() {
            let left = 14 + index as i32 * step;
            let rect = RECT {
                left,
                top: TAB_TOP,
                right: left + tab_width,
                bottom: TAB_TOP + TAB_HEIGHT,
            };
            if index == self.active {
                draw_round_rect(hdc, rect, 11, rgb(55, 53, 64), rgb(55, 53, 64));
                // A fine top highlight gives the active tab a separate surface.
                fill_rect(
                    hdc,
                    RECT { left: left + 14, top: TAB_TOP + 1, right: left + tab_width - 14, bottom: TAB_TOP + 3 },
                    rgb(111, 145, 224),
                );
            }

            unsafe {
                let favicon_brush = CreateSolidBrush(if index == self.active {
                    rgb(123, 151, 223)
                } else {
                    rgb(72, 78, 96)
                });
                let old = SelectObject(hdc, HGDIOBJ(favicon_brush.0));
                let _ = Ellipse(hdc, left + 13, TAB_TOP + 12, left + 27, TAB_TOP + 26);
                let _ = SelectObject(hdc, old);
                let _ = DeleteObject(HGDIOBJ(favicon_brush.0));
            }

            draw_text(
                hdc,
                "R",
                RECT { left: left + 13, top: TAB_TOP + 9, right: left + 27, bottom: TAB_TOP + 28 },
                rgb(255, 255, 255),
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );

            draw_text(
                hdc,
                &tab.title,
                RECT { left: left + 37, top: TAB_TOP + 6, right: left + tab_width - 43, bottom: TAB_TOP + 32 },
                if index == self.active { rgb(245, 244, 249) } else { rgb(176, 173, 187) },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );

            draw_text(
                hdc,
                "×",
                RECT { left: left + tab_width - 32, top: TAB_TOP + 6, right: left + tab_width - 7, bottom: TAB_TOP + 31 },
                if index == self.active { rgb(204, 202, 213) } else { rgb(130, 127, 141) },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }

        let plus_x = 14 + self.tabs.len() as i32 * step;
        let plus_rect = RECT {
            left: plus_x,
            top: TAB_TOP + 2,
            right: plus_x + 34,
            bottom: TAB_TOP + TAB_HEIGHT - 2,
        };
        draw_round_rect(hdc, plus_rect, 9, rgb(42, 40, 49), rgb(42, 40, 49));
        draw_text(
            hdc,
            "+",
            plus_rect,
            rgb(213, 211, 220),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        // Navigation controls.
        draw_icon_button(hdc, RECT { left: 12, top: 60, right: 47, bottom: 93 }, "‹");
        draw_icon_button(hdc, RECT { left: 52, top: 60, right: 87, bottom: 93 }, "›");
        draw_icon_button(hdc, RECT { left: 92, top: 60, right: 127, bottom: 93 }, "↻");
        draw_icon_button(hdc, RECT { left: 132, top: 60, right: 166, bottom: 93 }, "⌂");

        let address_rect = RECT {
            left: 172,
            top: 58,
            right: width - 14,
            bottom: 95,
        };
        draw_round_rect(hdc, address_rect, 17, rgb(43, 42, 51), rgb(68, 66, 78));

        // Subtle site/security indicator.
        draw_text(
            hdc,
            "◈",
            RECT { left: 183, top: 62, right: 202, bottom: 91 },
            rgb(169, 178, 199),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        let provider_left = width - 145;
        fill_rect(
            hdc,
            RECT { left: provider_left, top: 66, right: provider_left + 1, bottom: 87 },
            rgb(73, 71, 83),
        );
        draw_text(
            hdc,
            self.search_provider.label(),
            RECT { left: provider_left + 10, top: 62, right: width - 42, bottom: 91 },
            rgb(216, 214, 224),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        draw_text(
            hdc,
            "⌄",
            RECT { left: width - 43, top: 61, right: width - 20, bottom: 92 },
            rgb(183, 181, 192),
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        // Keep the page viewport below the browser chrome.
        let _ = height;
    }

    fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, true);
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
    id: usize,
    title: String,
    url: String,
    controller: Option<ICoreWebView2Controller>,
    webview: Option<ICoreWebView2>,
}

pub struct Browser {
    hwnd: HWND,
    instance: HINSTANCE,
    environment: ICoreWebView2Environment,
    address: HWND,
    input_brush: HBRUSH,
    tabs: Vec<Tab>,
    active: usize,
    next_tab_id: usize,
    search_provider: SearchProvider,
}

fn tab_width_for(width: i32, count: usize) -> i32 {
    if count == 0 {
        return 180;
    }
    ((width - 100).max(360) / count as i32).clamp(150, 238)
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

unsafe fn take_wide_string(value: PWSTR) -> String {
    if value.is_null() {
        return String::new();
    }
    let text = value.to_string().unwrap_or_default();
    CoTaskMemFree(Some(value.0 as *const core::ffi::c_void));
    text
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
    if message == WM_NCDESTROY {
        let _ = RemoveWindowSubclass(hwnd, Some(address_subclass_proc), subclass_id);
    }
    DefSubclassProc(hwnd, message, wparam, lparam)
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
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut paint);
            with_app(|app| app.paint(hdc));
            let _ = EndPaint(hwnd, &paint);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_LBUTTONUP => {
            let x = (lparam.0 as u16 as i16) as i32;
            let y = ((lparam.0 >> 16) as u16 as i16) as i32;
            with_app(|app| app.on_mouse_up(x, y));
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
                        let _ = SetBkColor(dc, rgb(43, 42, 51));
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
