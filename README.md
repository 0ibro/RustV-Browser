# RustV Browser

RustV Browser is an independent Windows browser project. Its application layer, window, toolbar, tabs, installer, uninstaller, settings and Windows integration are written in Rust.

## Included

- Native Windows browser window and toolbar.
- Separate tabs managed by Rust.
- Back, forward, reload, address/search and new-tab controls.
- Default search engine selector in the toolbar. The selection is saved between launches.
- Search providers: Google (default), DuckDuckGo, Duck.com, YouTube and Wikipedia.
- Native graphical setup program with a selectable installation folder.
- Optional Desktop and Start menu shortcuts.
- Per-user installation in %LOCALAPPDATA%\Programs\RustV Browser by default. Administrator rights are not required.
- Registration in Windows Installed apps / Apps & features, with a working uninstaller.
- Uninstall removes the application directory and shortcuts. Browser profile data can be kept or removed during uninstall.
- Browser data and settings are stored under %LOCALAPPDATA%\RustV\Browser.
- No analytics, telemetry or account service is included.

## Browser engine

On Windows, web pages are rendered by the shared Microsoft Edge WebView2 Runtime, based on Chromium. The browser interface, application logic, tabs, settings, installer and uninstaller are written in Rust. RustV Browser is not a new Rust-written rendering engine and does not bundle a second browser engine.

The WebView2 Runtime is normally present on Windows 11. If it is missing, install the [Evergreen WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

## Installation

1. Download and extract RustV-Browser-windows-x64.zip.
2. Run RustV-Browser-Setup.exe.
3. Choose the installation folder and shortcut options.
4. Press **Установить**. RustV Browser is installed for the current Windows user.

After installation, launch it from the Desktop shortcut or Start menu. It is also listed in Windows Settings → Apps → Installed apps.

## Uninstallation

Open Windows Settings → Apps → Installed apps → RustV Browser → Uninstall, or run uninstall.exe from the installation folder.

The uninstaller removes the browser files and shortcuts. It asks separately whether to remove browser data (history, cookies, cache and settings). Choosing **No** keeps the profile for a later reinstall.

## Build from source

Requirements:

- Windows 10/11 x64
- Rust stable toolchain
- Microsoft Edge WebView2 Runtime

Build the browser with:

    cargo build --release --bin rustv-browser

Build the self-contained installer after building the browser:

    $env:RUSTV_BROWSER_EXE = (Resolve-Path "target/release/rustv-browser.exe").Path
    cargo build --release --bin rustv-setup

The browser executable is written to target\release\rustv-browser.exe; the installer is target\release\rustv-setup.exe.

## GitHub Actions

Every push to main and every manual workflow run builds the Windows x64 browser and self-contained installer, then uploads a ZIP artifact containing the setup executable, portable browser executable and README.

## License

MIT. See LICENSE.
