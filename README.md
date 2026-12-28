# RustV Browser 0.9.0

RustV Browser is a Windows x64 browser package powered by the open-source Chromium browser engine. Its native launcher and process supervisor are written in Rust.

## Architecture

- Chromium contains the upstream Chromium Win_x64 browser build downloaded by GitHub Actions from the public Chromium snapshot archive.
- rust/src/main.rs is RustV Core. It opens the profile manager, starts Chromium with an isolated user-data directory, tracks Chromium processes by executable path, and lowers CPU scheduling and Windows memory priority while the browser is in the background.
- scripts/ProfileManager.ps1 is a small Windows profile manager. It creates, renames and removes independent browser profiles.
- extension contains RustV Memory Saver, a Manifest V3 extension that discards old background tabs.
- installer/RustV-Chromium.iss creates the Windows installer.

Chromium itself is the upstream C++ browser engine and application. RustV does not claim that Chromium has been rewritten in Rust. Rust is used for the native launcher and process management.

## Memory management

RustV Memory Saver checks tabs once per minute. By default, it discards tabs that have been inactive for 10 minutes. The threshold can be changed to 5, 10, 15, 30 or 60 minutes from the extension options page.

It does not discard the active tab, pinned tabs, tabs playing audio, already-discarded tabs, or browser-internal pages. A discarded tab is reloaded when opened again. Unsaved form state may be lost, so use a longer threshold for pages with long-running forms.

RustV also lowers the scheduling priority and Windows memory priority of Chromium processes while the browser has no foreground window. This tells Windows which process memory is less important under memory pressure; it does not forcibly free RAM while the system has plenty available.

No fixed RAM reduction is promised. Page content, extensions, video playback, GPU drivers, site isolation and the number of active tabs determine actual memory use. The project must be benchmarked against Chrome with the same sites, tabs, profile state and video settings before claiming a percentage improvement.

## Build

GitHub Actions builds RustV Core for x86_64-pc-windows-msvc, downloads an official Chromium Win_x64 snapshot, validates the RustV extension and PowerShell profile manager, creates the Inno Setup installer, and uploads the installer, source ZIP and workflow YAML as separate artifacts.

Run Actions manually and optionally provide a Chromium snapshot revision. Leave the revision blank to use the latest revision from the upstream LAST_CHANGE file.

## Chromium snapshot note

The upstream Chromium project describes continuous snapshots as best-effort builds rather than stable daily-release packages. A snapshot can occasionally be missing or contain regressions. For a regular-use release, pin a tested revision in the workflow input instead of automatically following the newest snapshot.

## Data and privacy

Profiles are stored under %APPDATA%\RustV\Chromium\Profiles. They remain separate from the user's installed Chrome, Edge and Firefox profiles. Uninstalling RustV removes program files but intentionally leaves profile data in AppData.

RustV does not upload profile contents. The Chromium build is downloaded by the GitHub Actions workflow from Google's public Chromium snapshot storage.

## License

RustV source files are maintained in this repository. Chromium is distributed under its own open-source licenses; see the LICENSE file included in the Chromium package and the upstream Chromium project for third-party notices.
