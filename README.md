# RustV Firefox 0.4.0

RustV Firefox is a Windows x64 package built on the signed Mozilla Firefox MSI and its original Gecko engine. Version 0.4.0 adds a real native Windows component written in Rust: RustV Core (RustV.exe).

## What is written in Rust

The rust/src/main.rs file implements the RustV Core process controller. The installer places it beside firefox.exe, and the Start Menu / optional desktop shortcuts launch RustV Core instead of launching Firefox directly.

RustV Core:
- starts the installed Firefox executable and forwards command-line arguments;
- detects Firefox processes by their full executable path, so it does not alter unrelated Firefox installations;
- detects whether a Firefox window owns the Windows foreground window;
- while Firefox is in the background, changes its process scheduling class to Below Normal and its Windows memory priority to Very Low;
- when Firefox becomes active again, restores Normal process scheduling and Normal memory priority;
- follows newly created Firefox child processes and restores them as their state changes.

The controller uses Windows process APIs directly from Rust. It has no third-party Rust crate dependencies and is compiled as an optimized x64 release executable with LTO.

## What this optimization can and cannot do

When Firefox is in the background, RustV Core gives the foreground application (for example, a game or editor) higher CPU scheduling priority. The low Windows memory priority also makes inactive Firefox pages more eligible for reclamation when Windows is under memory pressure.

This is a background resource-management optimization, not a rewrite of Gecko. It does not promise a fixed RAM reduction, does not make active-page rendering faster, and does not change Firefox's JavaScript engine, HTML parser, CSS engine, WebRender, networking stack, or UI. Windows decides when to reclaim low-priority pages; memory is not forcibly deleted.

The mode changes are intentionally reversible: foreground Firefox gets normal process and memory priorities again. Firefox remains a separate Mozilla process and keeps its normal security sandbox and site-isolation architecture.

## Firefox low-memory profile

The installer also applies these user-editable Firefox preferences:

| Preference | Value | Trade-off |
| --- | ---: | --- |
| dom.ipc.processCount | 2 | Smaller shared content-process pool; busy multi-tab sessions may contend more. |
| dom.ipc.processPrelaunch.fission.number | 1 | Fewer preallocated Fission processes; a new navigation may wait for process startup. |
| browser.tabs.unloadOnLowMemory | true | Firefox may unload inactive tabs under memory pressure; selecting one reloads it. |
| network.prefetch-next | false | Stops link prefetching; opening a site may lose a warm-up. |
| network.dns.disablePrefetch | true | Stops speculative DNS lookups; the first navigation may perform DNS lookup later. |

The preferences use Status: user and are not locked. Telemetry, Firefox Studies and Remote Improvements remain disabled; Firefox updates remain enabled.

## What is not rewritten

Firefox's Gecko engine and Mozilla binaries remain original. This release does not rewrite Firefox itself in Rust. Firefox already contains Rust components, but RustV 0.4.0 does not patch those Mozilla engine components. RustV Core is a separate native Rust process manager integrated as the browser launcher.

A real Gecko rewrite or engine-level Rust optimization requires changing Mozilla's source tree, rebuilding Firefox, running its regression suite and benchmarking the modified browser against the same release and profile. This package does not claim that work has been completed.

## Performance validation

A useful comparison should use the same Firefox build, profile, tabs, extensions, sites and startup conditions. Measure Firefox working set and private bytes, CPU usage of the Firefox process group, page load and interaction latency while Firefox is foreground, foreground application responsiveness while Firefox is background, and memory reclaimed by Windows under actual memory pressure.

RustV Core's expected benefit is specifically background scheduling and memory reclamation priority. It should not be described as a guaranteed overall RAM reduction.

## Install / uninstall

Run RustV-Firefox-Setup.exe. It installs the signed Mozilla MSI, the RustV Core executable, and the user-editable policy. The Start Menu shortcut launches RustV.exe, which starts and supervises Firefox.

Uninstall through Windows Settings → Apps → Installed apps → RustV Firefox. The Firefox profile and personal browsing data are preserved.

## Build

GitHub Actions validates the low-memory policy, runs Rust tests and builds rust/Cargo.toml for Windows x64 MSVC, downloads and Authenticode-validates the official Mozilla Firefox MSI, packages Firefox and RustV Core into the Setup EXE, and publishes the Setup EXE, Rust source ZIP, standalone workflow YAML and checksum as separate artifacts.

Mozilla's original binaries, Gecko engine, updater and trademarks remain Mozilla's. RustV does not claim Mozilla endorsement. RustV packaging and RustV Core source files are MIT-licensed.
