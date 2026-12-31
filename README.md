# RustV Browser

An independent Windows browser project with a Rust application layer, native Windows window, tabs, toolbar, settings and a lightweight online installer.

## Browser features

- Native Windows window and toolbar.
- Separate tabs managed by Rust.
- Back, forward, reload, address/search and new-tab controls.
- Search providers: Google (default), DuckDuckGo, Duck.com, YouTube and Wikipedia.
- Search selection is saved between launches.
- Browser data is stored under %LOCALAPPDATA%\RustV\Browser.
- No analytics, telemetry or account service.

## Installer

RustV Browser uses a small online bootstrap installer:

1. Run RustV-Browser-Setup.exe.
2. Select the installation folder and shortcut options.
3. Press "Установить RustV".
4. The installer downloads the browser EXE from this repository over HTTPS.
5. It checks the downloaded file's SHA-256 against the checksum embedded at build time.
6. Only after the checksum and Windows EXE signature header are checked does it copy and launch the browser.

The browser executable is published to a SHA-256-addressed file in downloads/ by GitHub Actions. The setup program does not embed the browser binary, does not bundle Chromium, and does not need administrator permissions. It uses the Windows 10/11 curl.exe utility for HTTPS download.

Installation defaults to %LOCALAPPDATA%\Programs\RustV Browser. Shortcuts and the Windows Installed Apps registry entry are optional integration steps: if Windows blocks one of them, the browser installation is not rolled back. Error messages include the stage and path.

The installed uninstall.exe removes the application and shortcuts. It asks separately whether to delete the browser profile (history, cookies, cache and settings); choosing "No" keeps user data.

## Browser engine

On Windows, pages are rendered by the shared Microsoft Edge WebView2 Runtime, based on Chromium. The browser interface, application logic, tabs, settings, setup and uninstaller are written in Rust. RustV Browser is not a new Rust-written rendering engine and does not bundle a second browser engine.

The WebView2 Runtime is normally present on Windows 11. If it is missing, install the [Evergreen WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

## Build

Requirements:

- Windows 10/11 x64
- Rust stable toolchain
- Microsoft Edge WebView2 Runtime to run the browser

Build the browser:

    cargo build --release --bin rustv-browser

Build the online setup (the checksum is supplied by the GitHub Actions workflow):

    cargo build --release --bin rustv-setup

## GitHub Actions

Each push to main builds the browser, publishes the Windows browser binary to the repository for the online installer, calculates its SHA-256, builds the small bootstrapper, and uploads a ZIP containing setup, portable browser, README and the checksum.

## License

MIT. See LICENSE.

## Ad blocking and bundled filter lists

RustV Browser 0.5.7 uses the Brave `adblock-rust` engine (MPL-2.0) with bundled snapshots of EasyList, EasyPrivacy, RU AdList, uBlock filters and the AdGuard Russian filter. The lists are maintained by the EasyList project; their source URLs are kept in `assets/easylist.txt` and `assets/easyprivacy.txt`. This release uses embedded snapshots, not an automatic list updater. Some first-party or stitched-in video ads may still be inseparable from the media stream.


## Performance notes for 0.5.5

The adblock rule engine is initialized once in the background and shared safely across WebView2 tabs. Cosmetic page scanning is bounded, site-widget timers are cleaned up when widgets are re-created, and history writes append only new visits rather than rewriting the complete history file.


## Ad blocking and window controls in 0.5.6

- Refresh bundled EasyList and EasyPrivacy snapshots.
- Load compatible uBlock Origin scriptlet resources into adblock-rust so supported `##+js(...)` filters can run.
- Apply a bounded subset of procedural cosmetic filters, including text, attribute, computed-style, path, text-length and ancestor operators.
- Keep the browser's custom caption buttons as the only minimize, restore/maximize and close controls.


## Fixes in 0.5.6

- Re-apply cosmetic ad filters after the asynchronous filter engine becomes ready, including pages that finished loading during initialization.
- Increase bounded DOM and procedural cosmetic scanning budgets for dynamic ad containers without enabling unbounded page scans.
- Re-assert the popup-only native window style and force a frame recalculation so the OS caption controls do not appear alongside RustV's custom controls.


## Ad blocking improvements in 0.5.8

- Add explicit third-party Sentry CDN script and Sentry event-upload blocking, targeting the remaining Error Monitoring check in AdBlock Tester.
- Hide scrollbar tracks and the unused scrollbar gutter completely while idle; show a narrow thumb only during scrolling.
- Keep the existing bundled EasyList, EasyPrivacy, AdGuard Russian, uBlock and RU AdList filters.

## Ad blocking improvements in 0.5.7

- Bundle the official AdGuard Russian filter snapshot (updated December 30, 2026), including site-specific Mail.ru network and cosmetic rules.
- Distinguish WebView2 Fetch requests from XMLHttpRequest requests so `$fetch` and `$xhr` filters are evaluated against the correct request type.
- Expand the bounded cosmetic DOM scan for dynamic advertising containers while keeping fixed scan and message limits.
- Add a small Mail.ru advertising-host fallback for the brief period before the complete filter engine finishes initializing.
