#!/usr/bin/env python3
"""Apply RustV branding and Firefox-inspired browser chrome to Servo."""

from __future__ import annotations

import argparse
from pathlib import Path

from PIL import Image, ImageDraw


def replace_once(path: Path, old: str, new: str) -> None:
    text = path.read_text(encoding="utf-8")
    count = text.count(old)
    if count != 1:
        raise SystemExit(
            f"Expected exactly one patch marker in {path}, found {count}: {old!r}"
        )
    path.write_text(text.replace(old, new, 1), encoding="utf-8", newline="\n")


def patch_firefox_style_gui(gui_path: Path) -> None:
    text = gui_path.read_text(encoding="utf-8")

    def replace_gui_once(old: str, new: str, label: str) -> None:
        nonlocal text
        count = text.count(old)
        if count != 1:
            raise SystemExit(f"Could not apply {label}: expected one match, found {count}.")
        text = text.replace(old, new, 1)

    replace_gui_once(
        "use std::path::Path;\n",
        "use std::path::Path;\nuse std::path::PathBuf;\n",
        "settings path import",
    )

    active_tooltip_marker = """pub struct ActiveTooltip {
    id: EmbedderControlId,
    webview_id: WebViewId,
    text: String,
    shown_at: Instant,
}
"""
    search_helpers = """#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RustVSearchEngine {
    Google,
    DuckDuckGo,
    YouTube,
    Wikipedia,
}

impl Default for RustVSearchEngine {
    fn default() -> Self { Self::DuckDuckGo }
}

impl RustVSearchEngine {
    fn id(self) -> &'static str {
        match self {
            Self::Google => "google",
            Self::DuckDuckGo => "duckduckgo",
            Self::YouTube => "youtube",
            Self::Wikipedia => "wikipedia",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::DuckDuckGo => "DuckDuckGo",
            Self::YouTube => "YouTube",
            Self::Wikipedia => "Wikipedia",
        }
    }

    fn home_url(self) -> &'static str {
        match self {
            Self::Google => "https://www.google.com/",
            Self::DuckDuckGo => "https://duckduckgo.com/",
            Self::YouTube => "https://www.youtube.com/",
            Self::Wikipedia => "https://en.wikipedia.org/",
        }
    }

    fn search_url(self, query: &str) -> String {
        let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
        match self {
            Self::Google => format!("https://www.google.com/search?q={}", encoded),
            Self::DuckDuckGo => format!("https://duckduckgo.com/?q={}", encoded),
            Self::YouTube => format!("https://www.youtube.com/results?search_query={}", encoded),
            Self::Wikipedia => format!("https://en.wikipedia.org/w/index.php?search={}", encoded),
        }
    }
}

fn search_engine_settings_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|root| {
        PathBuf::from(root).join("RustV-Browser").join("search-engine.txt")
    })
}

fn load_search_engine() -> RustVSearchEngine {
    let Some(path) = search_engine_settings_path() else {
        return RustVSearchEngine::default();
    };
    let saved = std::fs::read_to_string(path).unwrap_or_default();
    match saved.trim() {
        "google" => RustVSearchEngine::Google,
        "youtube" => RustVSearchEngine::YouTube,
        "wikipedia" => RustVSearchEngine::Wikipedia,
        "duckduckgo" => RustVSearchEngine::DuckDuckGo,
        _ => RustVSearchEngine::default(),
    }
}

fn save_search_engine(engine: RustVSearchEngine) {
    let Some(path) = search_engine_settings_path() else { return; };
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() { return; }
    }
    let _ = std::fs::write(path, engine.id());
}

fn save_experimental_web_features(enabled: bool) {
    let Some(path) = search_engine_settings_path()
        .map(|path| path.with_file_name("experimental-web-features.txt"))
    else {
        return;
    };
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() { return; }
    }
    let _ = std::fs::write(path, if enabled { "true" } else { "false" });
}

fn resolve_location(input: &str, engine: RustVSearchEngine) -> String {
    let input = input.trim();
    if input.is_empty() { return engine.home_url().to_string(); }

    if input.contains("://")
        || input.starts_with("about:")
        || input.starts_with("data:")
        || input.starts_with("file:")
        || input.starts_with("mailto:")
        || input.starts_with("servo:")
    {
        return input.to_string();
    }

    let looks_like_host = !input.chars().any(char::is_whitespace)
        && (input == "localhost"
            || input.starts_with("localhost:")
            || input.starts_with("127.0.0.1")
            || input.contains('.'));
    if looks_like_host { return format!("https://{}", input); }

    engine.search_url(input)
}

"""
    if text.count(active_tooltip_marker) != 1:
        raise SystemExit("Could not find ActiveTooltip declaration.")
    text = text.replace(active_tooltip_marker, active_tooltip_marker + "\n" + search_helpers, 1)

    replace_gui_once(
        "    location_dirty: bool,\n",
        "    location_dirty: bool,\n    search_engine: RustVSearchEngine,\n    search_query: String,\n",
        "search provider and query state",
    )
    replace_gui_once(
        "            location_dirty: false,\n",
        "            location_dirty: false,\n            search_engine: load_search_engine(),\n            search_query: String::new(),\n",
        "search provider and query initialization",
    )
    replace_gui_once(
        "            location_dirty,\n            favicon_textures,",
        "            location_dirty,\n            search_engine,\n            search_query,\n            favicon_textures,",
        "search provider and query update binding",
    )

    replace_gui_once(
        '.hint_text("Search or enter address"),',
        '.hint_text(format!("Искать в {} или ввести адрес", search_engine.label())),',
        "search-aware address hint",
    )
    old_go = """                                        window.queue_user_interface_command(
                                            UserInterfaceCommand::Go(location.clone()),
                                        );"""
    new_go = """                                        let destination = resolve_location(location, *search_engine);
                                        *location_dirty = false;
                                        window.queue_user_interface_command(
                                            UserInterfaceCommand::Go(destination),
                                        );"""
    replace_gui_once(old_go, new_go, "address bar search routing")

    search_field_marker = '                                    let location_id = egui::Id::new("location_input");'
    search_controls = """                                    let _search_engine_selector = ui.menu_button(
                                        format!("{} ▾", search_engine.label()),
                                        |ui| {
                                            ui.set_min_width(155.0);
                                            ui.label("Искать через");
                                            let mut changed = false;
                                            changed |= ui.radio_value(
                                                search_engine,
                                                RustVSearchEngine::Google,
                                                "Google",
                                            ).changed();
                                            changed |= ui.radio_value(
                                                search_engine,
                                                RustVSearchEngine::DuckDuckGo,
                                                "DuckDuckGo",
                                            ).changed();
                                            changed |= ui.radio_value(
                                                search_engine,
                                                RustVSearchEngine::YouTube,
                                                "YouTube",
                                            ).changed();
                                            changed |= ui.radio_value(
                                                search_engine,
                                                RustVSearchEngine::Wikipedia,
                                                "Wikipedia",
                                            ).changed();
                                            if changed {
                                                save_search_engine(*search_engine);
                                            }
                                        },
                                    );

                                    let search_width = ui.available_width().min(220.0).max(135.0);
                                    let search_id = egui::Id::new("rustv_search_input");
                                    let search_field = ui.add_sized(
                                        Vec2 { x: search_width, y: 32.0 },
                                        egui::TextEdit::singleline(search_query)
                                            .id(search_id)
                                            .hint_text(format!("Поиск в {}", search_engine.label())),
                                    );
                                    if search_field.lost_focus()
                                        && ui.input(|i| i.clone().key_pressed(Key::Enter))
                                    {
                                        let query = search_query.trim().to_string();
                                        if !query.is_empty() {
                                            let destination = search_engine.search_url(&query);
                                            search_query.clear();
                                            *location_dirty = false;
                                            window.queue_user_interface_command(
                                                UserInterfaceCommand::Go(destination),
                                            );
                                        }
                                    }
"""
    replace_gui_once(
        search_field_marker,
        search_controls + search_field_marker,
        "Firefox-like dedicated search box",
    )

    fonts = """        let font_definitions = configure_fonts();
        context.egui_ctx.set_fonts(font_definitions);
"""
    dark_style = """        let font_definitions = configure_fonts();
        context.egui_ctx.set_fonts(font_definitions);

        // Firefox-inspired RustV chrome: graphite surfaces and purple selection.
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = egui::Color32::from_rgb(31, 30, 39);
        visuals.window_fill = egui::Color32::from_rgb(35, 34, 44);
        visuals.extreme_bg_color = egui::Color32::from_rgb(23, 22, 30);
        visuals.faint_bg_color = egui::Color32::from_rgb(43, 42, 53);
        visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(35, 34, 44);
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(47, 46, 58);
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(69, 65, 84);
        visuals.widgets.active.bg_fill = egui::Color32::from_rgb(82, 75, 111);
        visuals.selection.bg_fill = egui::Color32::from_rgb(115, 91, 190);
        context.egui_ctx.set_visuals(visuals);
"""
    if text.count(fonts) != 1:
        raise SystemExit("Could not find the unique Servo GUI font setup.")
    text = text.replace(fonts, dark_style, 1)

    theme_line = "            options.fallback_theme = egui::Theme::Light;"
    if text.count(theme_line) != 1:
        raise SystemExit("Could not find Servo's fallback theme setting.")
    text = text.replace(theme_line, "            options.fallback_theme = egui::Theme::Dark;", 1)

    text = text.replace(
        "        egui::Button::new(text)\n            .frame(false)\n            .min_size(Vec2 { x: 20.0, y: 20.0 })",
        "        egui::Button::new(text)\n            .frame(false)\n            .min_size(Vec2 { x: 34.0, y: 32.0 })",
        1,
    )
    text = text.replace("egui::Frame::NONE.corner_radius(4).begin(ui)", "egui::Frame::NONE.corner_radius(9).begin(ui)", 1)
    text = text.replace(
        'egui::Button::new("X").fill(egui::Color32::TRANSPARENT)',
        'egui::Button::new("×").fill(egui::Color32::TRANSPARENT).min_size(Vec2 { x: 26.0, y: 26.0 })',
        1,
    )
    text = text.replace('Gui::toolbar_button("⏴")', 'Gui::toolbar_button("←")', 1)
    text = text.replace('Gui::toolbar_button("⏵")', 'Gui::toolbar_button("→")', 1)
    text = text.replace('Gui::toolbar_button("↻")', 'Gui::toolbar_button("⟳")', 1)
    for old, new in (
        ('info.label = Some("Back".into());', 'info.label = Some("Назад".into());'),
        ('info.label = Some("Forward".into());', 'info.label = Some("Вперёд".into());'),
        ('info.label = Some("Reload".into());', 'info.label = Some("Обновить".into());'),
        ('info.label = Some("Stop".into());', 'info.label = Some("Остановить".into());'),
        ('info.label = Some("Close".into());', 'info.label = Some("Закрыть вкладку".into());'),
        ('info.label = Some("New tab".into());', 'info.label = Some("Новая вкладка".into());'),
        ('info.label = Some("New window".into());', 'info.label = Some("Новое окно".into());'),
        ('_ => "New Tab".into(),', '_ => "Новая вкладка".into(),'),
        ('Gui::toolbar_button("X")', 'Gui::toolbar_button("✕")'),
    ):
        text = text.replace(old, new, 1)

    experiment_toggle = """                                    let mut experimental_preferences_enabled =
                                        state.experimental_preferences_enabled();
                                    let prefs_toggle = ui
                                        .toggle_value(&mut experimental_preferences_enabled, "☢")
                                        .on_hover_text("Enable experimental prefs");
                                    prefs_toggle.widget_info(|| {
                                        let mut info = WidgetInfo::new(WidgetType::Button);
                                        info.label = Some("Enable experimental preferences".into());
                                        info.selected = Some(experimental_preferences_enabled);
                                        info
                                    });
                                    if prefs_toggle.clicked() {
                                        state.set_experimental_preferences_enabled(
                                            experimental_preferences_enabled,
                                        );
                                        *location_dirty = false;
                                        window.queue_user_interface_command(
                                            UserInterfaceCommand::ReloadAll,
                                        );
                                    }

"""
    settings_menu = """                                    let _settings_menu = ui.menu_button("⚙", |ui| {
                                        ui.set_min_width(270.0);
                                        ui.heading("Настройки");
                                        ui.separator();
                                        ui.label("Совместимость сайтов");
                                        let mut experimental_enabled =
                                            state.experimental_preferences_enabled();
                                        if ui.checkbox(
                                            &mut experimental_enabled,
                                            "Экспериментальные веб-функции",
                                        ).on_hover_text(
                                            "Могут улучшить совместимость современных сайтов, но иногда работают нестабильно."
                                        ).changed() {
                                            state.set_experimental_preferences_enabled(
                                                experimental_enabled,
                                            );
                                            save_experimental_web_features(experimental_enabled);
                                            *location_dirty = false;
                                            window.queue_user_interface_command(
                                                UserInterfaceCommand::ReloadAll,
                                            );
                                        }
                                    });

"""
    if text.count(experiment_toggle) != 1:
        raise SystemExit("Could not find the experimental toggle to replace in the toolbar.")
    text = text.replace(experiment_toggle, settings_menu, 1)

    home_marker = "                            ui.add_space(2.0);\n\n                            ui.allocate_ui_with_layout("
    home_button = """                            let home_button = ui.add(Gui::toolbar_button("⌂")).on_hover_text("Домой");
                            if home_button.clicked() {
                                *location_dirty = false;
                                window.queue_user_interface_command(UserInterfaceCommand::Go(
                                    search_engine.home_url().to_string(),
                                ));
                            }
                            ui.add_space(4.0);

                            ui.allocate_ui_with_layout("""
    if text.count(home_marker) != 1:
        raise SystemExit("Could not find navigation toolbar insertion point.")
    text = text.replace(home_marker, home_button, 1)

    # Firefox places the tab strip above the navigation/address toolbar.
    toolbar_start_marker = "                let frame = egui::Frame::default()\n"
    tabs_start_marker = "                // A simple Tab header strip\n"
    toolbar_height_marker = "                *toolbar_height = Length::new(outer.response.rect.max.y);\n"
    toolbar_start = text.find(toolbar_start_marker)
    tabs_start = text.find(tabs_start_marker, toolbar_start)
    toolbar_height = text.find(toolbar_height_marker, tabs_start)
    if min(toolbar_start, tabs_start, toolbar_height) < 0:
        raise SystemExit("Could not locate Servo toolbar and tab-strip blocks.")
    toolbar_block = text[toolbar_start:tabs_start]
    tabs_block = text[tabs_start:toolbar_height]
    tabs_panel = '                let outer = Panel::top("tabs").show_inside(ctx, |ui| {'
    if tabs_block.count(tabs_panel) != 1:
        raise SystemExit("Could not identify the unique tab-strip panel.")
    tabs_block = tabs_block.replace(
        tabs_panel,
        '                Panel::top("tabs").show_inside(ctx, |ui| {',
        1,
    )

    toolbar_panel = '                Panel::top("toolbar").frame(frame).show_inside(ctx, |ui| {'
    if toolbar_block.count(toolbar_panel) != 1:
        raise SystemExit("Could not identify the unique navigation toolbar panel.")
    toolbar_block = toolbar_block.replace(
        toolbar_panel,
        '                let toolbar_outer = Panel::top("toolbar").frame(frame).show_inside(ctx, |ui| {',
        1,
    )

    text = text[:toolbar_start] + tabs_block + toolbar_block + text[toolbar_height:]
    text = text.replace(
        "*toolbar_height = Length::new(outer.response.rect.max.y);",
        "*toolbar_height = Length::new(toolbar_outer.response.rect.max.y);",
        1,
    )
    # Fail before invoking Cargo if any key Firefox-style UI patch is missing.
    expected_fragments = (
        'let home_button = ui.add(Gui::toolbar_button("⌂")).on_hover_text("Домой");',
        'if home_button.clicked()',
        'visuals.selection.bg_fill = egui::Color32::from_rgb(115, 91, 190);',
        'Panel::top("tabs").show_inside(ctx',
        'Panel::top("toolbar").frame(frame).show_inside(ctx',
        '*toolbar_height = Length::new(toolbar_outer.response.rect.max.y);',
        'enum RustVSearchEngine',
        'search_engine: load_search_engine(),',
        'save_search_engine(*search_engine);',
        'search_query: String::new(),',
        'rustv_search_input',
        'let _search_engine_selector = ui.menu_button(',
        'save_experimental_web_features(experimental_enabled);',
        'Экспериментальные веб-функции',
        'UserInterfaceCommand::Go(destination)',
        'egui::Button::new("×").fill(egui::Color32::TRANSPARENT).min_size(Vec2 { x: 26.0, y: 26.0 })',
    )
    for fragment in expected_fragments:
        if fragment not in text:
            raise SystemExit(f"RustV GUI preflight failed: missing patched code: {fragment}")
    if 'home_button.on_hover_text("Home");' in text:
        raise SystemExit("RustV GUI preflight failed: Home button Response is consumed before click handling.")

    gui_path.write_text(text, encoding="utf-8", newline="\n")


def make_icon(resources: Path) -> None:
    size = 256
    image = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    pixels = image.load()

    for y in range(size):
        t = y / (size - 1)
        color = (int(20 + 22 * t), int(16 + 8 * t), int(48 + 52 * t), 255)
        for x in range(size):
            pixels[x, y] = color

    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).rounded_rectangle((5, 5, 250, 250), radius=54, fill=255)
    image.putalpha(mask)

    draw = ImageDraw.Draw(image)
    draw.polygon(
        [(48, 66), (91, 66), (129, 165), (166, 66), (208, 66), (145, 214), (111, 214)],
        fill=(146, 111, 255, 255),
    )
    draw.polygon(
        [(48, 66), (75, 66), (112, 154), (129, 195), (145, 214), (111, 214)],
        fill=(88, 214, 211, 255),
    )

    resources.mkdir(parents=True, exist_ok=True)
    image.resize((64, 64), Image.Resampling.LANCZOS).save(resources / "servo_64.png")
    image.save(
        resources / "servo.ico",
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--servo-root", required=True, type=Path)
    root = parser.parse_args().servo_root.resolve()

    replace_once(
        root / "ports/servoshell/desktop/headed_window.rs",
        'pub(crate) const INITIAL_WINDOW_TITLE: &str = "Servo";',
        'pub(crate) const INITIAL_WINDOW_TITLE: &str = "RustV Browser";',
    )
    replace_once(
        root / "ports/servoshell/prefs.rs",
        '#[bpaf(argument("~/.config/servo"))]',
        '#[bpaf(long("config-dir"), argument("PATH"))]',
    )

    cargo = root / "ports/servoshell/Cargo.toml"
    replace_once(cargo, 'FileDescription = "ServoShell"', 'FileDescription = "RustV Browser"')
    replace_once(cargo, 'LegalCopyright = "© The Servo Project Developers"', 'LegalCopyright = "© RustV Project"')
    replace_once(cargo, 'OriginalFilename = "servoshell.exe"', 'OriginalFilename = "RustVEngine.exe"')
    replace_once(cargo, 'ProductName = "ServoShell"', 'ProductName = "RustV Browser"')

    manifest = root / "ports/servoshell/platform/windows/servoshell.exe.manifest"
    replace_once(manifest, 'name="servo.ServoShell"', 'name="rustv.RustVBrowser"')
    replace_once(manifest, 'version="0.9.0.0"', 'version="0.2.0.0"')

    patch_firefox_style_gui(root / "ports/servoshell/desktop/gui.rs")
    make_icon(root / "resources")
    print("Applied RustV branding, refined Firefox-inspired chrome, real close-tab control, persistent search settings, and search routing.")


if __name__ == "__main__":
    main()
