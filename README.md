# RustV Browser

RustV Browser is a Windows x64 desktop browser package with a native Rust launcher and its own bundled Firefox runtime.

## Install like a normal Windows application

Download and run **RustV-Browser-Setup.exe**.

The setup wizard installs RustV Browser once into Program Files, creates a Start menu shortcut, and optionally creates a desktop shortcut. It also registers RustV Browser in Windows Installed Apps / Apps & features.

To remove it, use Windows Settings → Apps → Installed apps → RustV Browser, or select **Удалить RustV Browser** in the Start menu. The installer creates the normal Inno Setup uninstaller executable (usually `unins000.exe`) in the installation folder.

The uninstaller asks whether the separate RustV browsing profile should also be removed. Choosing No keeps bookmarks, passwords, history, cookies, and extensions for a future reinstall. Choosing Yes removes that profile too.

## Browser isolation

RustV installs its own Firefox runtime beside the Rust launcher in the application's installation folder. It does not launch or modify the Firefox installation you may already have in Program Files.

Its separate profile is stored at:

`%LOCALAPPDATA%\\RustV-Browser\\Profiles\\Default`

The browser uses the original Firefox interface and Gecko web engine, keeping website compatibility. The app is independent of Mozilla and is not affiliated with or endorsed by Mozilla.

## Build

The GitHub Actions workflow:

- Tests and builds the Rust launcher for Windows x64.
- Downloads the current official Mozilla Firefox Windows x64 MSI.
- Installs that runtime into a temporary build folder.
- Packages the launcher and Firefox runtime into a standard Windows Setup EXE using Inno Setup.
- Creates normal Start menu and optional desktop shortcuts plus an uninstaller and Windows Installed Apps entry.
- Uploads the Setup EXE, source ZIP, and standalone workflow YAML as separate artifacts.

## Technology and roadmap

The launcher and profile management are written in Rust. The bundled web engine and browser interface remain Mozilla's Gecko and Firefox UI. Firefox already contains Rust components, but this project does not yet rewrite the full Gecko platform in Rust.

The next engineering phase is to profile this independent installation, identify isolated Gecko services that can realistically be replaced through Mozilla's Rust interfaces, and validate changes against browser security and web compatibility. A Rust launcher alone does not make the rendering engine Rust or guarantee lower RAM usage.

## Mozilla notice

The bundled Firefox application files are downloaded from Mozilla's official Windows x64 MSI distribution and included unmodified. Firefox and the Firefox logo are trademarks of the Mozilla Foundation. This project is independent and is not affiliated with Mozilla.

Mozilla source and license information: https://github.com/mozilla-firefox/firefox
