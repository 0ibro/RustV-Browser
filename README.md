# RustV Browser 0.10.0

RustV Browser is a Windows x64 browser package powered by the open-source Chromium browser engine. The native launcher, profile manager and tab-discard policy are written in Rust.

## Architecture

- **Chromium** is the upstream Chromium Win_x64 browser build downloaded by GitHub Actions. Its rendering engine, JavaScript engine and built-in browser UI remain upstream Chromium (primarily C++).
- **RustV Core** (`rust/src/main.rs`) is the native Windows application. It opens the profile manager, launches Chromium with a separate user-data directory, tracks only the Chromium process tree started by RustV, and lowers CPU scheduling and Windows memory priority when RustV is in the background.
- **RustV Profile Manager** is a native Rust/egui window. Creating, renaming, deleting, saving and selecting profiles no longer require PowerShell.
- **Rust Memory Policy** (`rust/memory_policy`) is a Rust library compiled to WebAssembly. It makes the eligibility decision for discarding inactive tabs.
- **Memory Saver extension** is a small JavaScript adapter because Chromium exposes tab metadata and the `tabs.discard()` operation through its extension API. The policy itself runs in Rust/WASM.
- **Installer** (`installer/RustV-Chromium.iss`) creates the Windows installer and the normal Windows uninstall entry.

RustV does not claim that Chromium's C++ engine has been rewritten in Rust. Rust owns the native launcher, profile manager, process supervision and memory-saver decision logic.

## Profiles and removal

Profiles are stored under `%APPDATA%\RustV\Chromium\Profiles`. The Rust profile manager can create, rename and delete profiles. Deleting a profile removes that profile's local browser data. The last remaining profile cannot be deleted.

The installer registers RustV Browser with Windows so it can be removed from **Installed apps**. Uninstalling removes application files but intentionally preserves personal profiles under AppData. This prevents an application uninstall from silently deleting browsing data.

## Performance and memory

RustV supervises only the Chromium process tree it launched, rather than searching for and opening every `chrome.exe` process on the computer. Process priority is changed only when the browser switches between foreground and background. The supervisor uses a 1.4-second polling interval to limit unnecessary wake-ups.

When RustV is in the background, Chromium processes receive below-normal CPU scheduling priority and very-low Windows memory priority. When RustV returns to the foreground, normal priority is restored. Windows may reclaim lower-priority memory under pressure; this is not a guarantee of an immediate RAM reduction.

Rust Memory Policy is compiled to `memory_policy.wasm`. It protects active, pinned, audible, already-discarded and browser-internal tabs. The extension checks tabs once per minute and asks Chromium to discard only those approved by the Rust policy. By default, tabs inactive for 10 minutes are eligible. The options page supports 5, 10, 15, 30 and 60 minutes.

Discarding a tab reloads it when opened again. Unsaved form state may be lost, so choose a longer interval for pages with long-running forms. No fixed RAM reduction is promised. Memory use depends on the sites, extensions, video playback, GPU drivers, isolation settings and workload; meaningful claims require equal-condition benchmarks against Chrome.

The release build uses optimization level 3, link-time optimization, one codegen unit and symbol stripping. No security features or site-isolation protections are disabled for performance.

## Build

GitHub Actions tests and builds the Windows Rust application, tests and compiles the Rust memory policy for `wasm32-unknown-unknown`, downloads an official Chromium Win_x64 snapshot, validates the extension, creates the Inno Setup installer, and uploads the installer, source ZIP and standalone workflow YAML as separate artifacts.

## Chromium snapshot note

The upstream Chromium project describes continuous snapshots as best-effort builds rather than stable release packages. A snapshot can occasionally be missing or contain regressions. For regular use, pin a tested Chromium revision in the workflow rather than automatically following the newest snapshot.

## Privacy and data

RustV profiles are separate from installed Chrome, Edge and Firefox profiles. RustV does not upload profile contents. The Chromium build is downloaded by GitHub Actions from Google's public Chromium snapshot storage.

## Licensing

RustV source files are maintained in this repository. Chromium is distributed under its own open-source licenses; see the Chromium package's license and third-party notices.
