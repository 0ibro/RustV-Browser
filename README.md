# RustV Browser

A small browser project with its own Rust application layer and Windows interface.

RustV Browser is an independent project. It does not copy RustChrome source code. The reference project helped identify a useful architectural direction: keep browser chrome and application logic in Rust, and use the operating system's installed web engine to render pages.

## Current implementation

- Native Win32 window and controls, created from Rust.
- Microsoft Edge WebView2 as the page renderer.
- Separate Rust-managed browser tabs, each with its own WebView2 controller.
- Address field with URL and search-query handling.
- Back, forward, reload, new-tab and tab switching controls.
- New-window requests are redirected into a new RustV tab.
- Browser data is stored under the current user's `%LOCALAPPDATA%\RustV\Browser\UserData` directory.
- No analytics, telemetry or account service is included.

## Important engine note

On Windows, WebView2 uses the shared Microsoft Edge WebView2 Runtime, which is based on Chromium. RustV Browser is therefore a Rust browser application, not a new Rust-written rendering engine. The runtime is a Windows component and is not bundled into the executable. This keeps the initial distribution small and avoids shipping a second browser engine.

The WebView2 Runtime is normally already present on Windows 11. On systems where it is missing, install the [Evergreen WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).

## Build

Requirements:

- Windows 10/11 x64
- Rust stable toolchain
- Microsoft Edge WebView2 Runtime

From the repository root:

```powershell
cargo build --release
```

The executable is written to `target\release\rustv-browser.exe`.

## GitHub Actions

Every push to `main` and every manual workflow run builds the Windows x64 release and uploads a ZIP artifact containing the executable and this README.

## Project direction

The first milestone deliberately focuses on a small, real browser foundation rather than pretending to be a complete browser. Planned work includes tab closing and keyboard shortcuts, bookmarks, downloads, settings, privacy controls, custom new-tab page, installer/uninstaller, and automated WebView2 smoke tests.

## License

MIT. See [LICENSE](LICENSE).
