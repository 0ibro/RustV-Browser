# RustV Browser

RustV Browser is a standalone Windows browser package built around the official Mozilla Firefox distribution, with a native Rust desktop launcher.

## What makes this different from the first prototype?

The portable package contains its **own Firefox runtime** in the `runtime` folder. RustV does not search for, launch, or modify the Firefox installation in Program Files. It also uses a separate browser profile:

`%LOCALAPPDATA%\\RustV-Browser\\Profiles\\Default`

This keeps bookmarks, settings, extensions, cookies, and browsing data separate from the user's regular Firefox profile. The original Firefox browser interface, web engine, and Firefox application assets are retained.

## Run

1. Extract the complete `RustV-Browser-Windows-x64.zip` folder.
2. Keep `RustV-Browser.exe` and the `runtime` folder together.
3. Double-click `RustV-Browser.exe`.

Do not copy only the Rust launcher executable. It needs the bundled `runtime\\firefox.exe` and the rest of the runtime files.

The browser profile is stored under Local AppData and is independent of the folder where the portable package is extracted. A second launcher click while RustV is already open will not start a competing process against the same profile.

## Build

The GitHub Actions workflow:

- Tests and compiles the Rust launcher for Windows x64.
- Downloads the current official Firefox Windows x64 MSI from Mozilla.
- Installs Firefox into a temporary package directory with desktop and Start menu shortcuts disabled.
- Bundles the untouched Firefox runtime beside the Rust launcher.
- Publishes a portable ZIP, a source ZIP, and the standalone workflow YAML as separate artifacts.

## Technology and roadmap

The launcher and profile management are written in Rust. The bundled browser engine and the existing Firefox interface remain Mozilla's Gecko and Firefox UI. Firefox contains Rust components such as Stylo and WebRender, but the complete Gecko platform is not rewritten in Rust by this project yet.

The next engineering phase is to profile the standalone build, identify individual Gecko services that can be replaced through Mozilla's Rust/XPCOM interfaces, and validate each change against browser security and web compatibility. A Rust launcher by itself does not make the rendering engine Rust or guarantee lower RAM usage.

## Mozilla notice

This project is independent and is not affiliated with or endorsed by Mozilla. The bundled Firefox application files are downloaded from Mozilla's official Windows x64 MSI distribution and are included unmodified. Firefox and the Firefox logo are trademarks of the Mozilla Foundation. Mozilla source code and licensing information: https://www.mozilla.org/en-US/MPL/2.0/ and https://github.com/mozilla-firefox/firefox
