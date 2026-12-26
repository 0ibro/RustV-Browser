#!/usr/bin/env python3
"""Apply RustV branding to the pinned upstream Servo browser shell."""

from __future__ import annotations

import argparse
from pathlib import Path

from PIL import Image, ImageDraw


def replace_once(path: Path, old: str, new: str) -> None:
    text = path.read_text(encoding="utf-8")
    count = text.count(old)
    if count != 1:
        raise SystemExit(
            f"Expected exactly one branding marker in {path}, found {count}: {old!r}"
        )
    path.write_text(text.replace(old, new, 1), encoding="utf-8", newline="\n")


def make_icon(resources: Path) -> None:
    size = 256
    image = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    pixels = image.load()

    for y in range(size):
        t = y / (size - 1)
        color = (
            int(20 + 22 * t),
            int(16 + 8 * t),
            int(48 + 52 * t),
            255,
        )
        for x in range(size):
            pixels[x, y] = color

    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).rounded_rectangle((5, 5, 250, 250), radius=54, fill=255)
    image.putalpha(mask)

    draw = ImageDraw.Draw(image)
    # A simple sharp V mark, visible at both taskbar and title-bar sizes.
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

    make_icon(root / "resources")
    print("Applied RustV title, profile option, Windows metadata, and application icon.")


if __name__ == "__main__":
    main()
