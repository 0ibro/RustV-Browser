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

    fonts = """        let font_definitions = configure_fonts();
        context.egui_ctx.set_fonts(font_definitions);
"""
    dark_style = """        let font_definitions = configure_fonts();
        context.egui_ctx.set_fonts(font_definitions);

        // Firefox-inspired dark browser chrome. Page rendering remains Servo;
        // these colors apply only to RustV's native browser controls.
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = egui::Color32::from_rgb(35, 34, 43);
        visuals.window_fill = egui::Color32::from_rgb(35, 34, 43);
        visuals.extreme_bg_color = egui::Color32::from_rgb(27, 26, 33);
        visuals.faint_bg_color = egui::Color32::from_rgb(44, 43, 52);
        visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(35, 34, 43);
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(48, 47, 57);
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(67, 65, 78);
        visuals.widgets.active.bg_fill = egui::Color32::from_rgb(82, 77, 103);
        visuals.selection.bg_fill = egui::Color32::from_rgb(112, 92, 180);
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
    text = text.replace("egui::Frame::NONE.corner_radius(4).begin(ui)", "egui::Frame::NONE.corner_radius(8).begin(ui)", 1)
    text = text.replace('egui::Button::new("X").fill(egui::Color32::TRANSPARENT)', 'egui::Button::new("×").fill(egui::Color32::TRANSPARENT)', 1)
    text = text.replace('Gui::toolbar_button("⏴")', 'Gui::toolbar_button("←")', 1)
    text = text.replace('Gui::toolbar_button("⏵")', 'Gui::toolbar_button("→")', 1)
    text = text.replace('Gui::toolbar_button("↻")', 'Gui::toolbar_button("⟳")', 1)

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
    if text.count(experiment_toggle) != 1:
        raise SystemExit("Could not find the experimental toggle to replace in the toolbar.")
    text = text.replace(experiment_toggle, "", 1)

    home_marker = "                            ui.add_space(2.0);\n\n                            ui.allocate_ui_with_layout("
    home_button = """                            let home_button = ui.add(Gui::toolbar_button("⌂")).on_hover_text("Home");
                            if home_button.clicked() {
                                *location_dirty = false;
                                window.queue_user_interface_command(UserInterfaceCommand::Go(
                                    "https://duckduckgo.com/".into(),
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
    text = text.replace(
        "        state: &RunningAppState,",
        "        _state: &RunningAppState,",
        1,
    )

    # Fail before invoking Cargo if any key Firefox-style UI patch is missing.
    expected_fragments = (
        'let home_button = ui.add(Gui::toolbar_button("⌂")).on_hover_text("Home");',
        'if home_button.clicked()',
        'visuals.selection.bg_fill = egui::Color32::from_rgb(112, 92, 180);',
        'Panel::top("tabs").show_inside(ctx',
        'Panel::top("toolbar").frame(frame).show_inside(ctx',
        '*toolbar_height = Length::new(toolbar_outer.response.rect.max.y);',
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
    print("Applied RustV branding and Firefox-inspired tab/navigation chrome to Servo.")


if __name__ == "__main__":
    main()
