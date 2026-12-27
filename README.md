# RustV Firefox 0.3.3

RustV Firefox is currently a Windows x64 distribution package based on Mozilla's signed Firefox MSI and the original Gecko engine. It is not yet a custom Gecko source build, and it does not claim that Firefox has been rewritten in Rust.

## Low-memory profile

RustV restores the low-memory preferences used in the earlier package:

| Preference | RustV value | Purpose / trade-off |
| --- | ---: | --- |
| `dom.ipc.processCount` | `2` | Limits the shared web-content process pool. Can reduce process memory, but can increase contention and slow busy multi-tab sessions. |
| `dom.ipc.processPrelaunch.fission.number` | `1` | Keeps one preallocated Fission content process instead of several, reducing idle overhead but potentially making some new navigations wait for process startup. |
| `browser.tabs.unloadOnLowMemory` | `true` | Allows Firefox to unload inactive tabs when available system memory is low. Unloaded tabs reload when selected. |
| `network.prefetch-next` | `false` | Disables link prefetching, reducing background work but sometimes removing a navigation warm-up. |
| `network.dns.disablePrefetch` | `true` | Disables speculative DNS lookups; this can save background lookups but may add a DNS lookup when opening a site. |

These preferences use Firefox's enterprise Preferences policy with `Status: user`, so they are not locked and can be changed by the user. They are a low-memory profile, not a guaranteed speed boost. Firefox's other process types, site isolation, sandboxing, GPU process and hardware acceleration are not disabled by this profile.

Telemetry, Firefox Studies and Remote Improvements remain disabled. Firefox updates remain enabled.

## What this project currently is

- A branded installer for the signed Mozilla Firefox MSI.
- A low-memory policy profile and an installation-time validation step.
- A source ZIP and standalone GitHub Actions workflow, published separately.

**Important:** This package still contains Mozilla's Firefox/Gecko binaries. It does not rebuild Gecko from source and it does not replace Gecko with Rust. Firefox already uses Rust for important components such as Stylo (CSS style system) and WebRender (graphics renderer), but most of the browser engine remains outside Rust. RustV currently does not patch those Mozilla components.

## Roadmap toward a genuine Rust-based Firefox fork

A real Firefox-based Rust project must work in Mozilla's `mozilla-central` source tree, preserve Gecko's interfaces and web compatibility, and port or replace subsystems incrementally. Firefox's source already includes Rust components; a genuine RustV fork would need its own Rust source changes, optimized Firefox source builds, tests and comparable benchmarks. A Rust launcher or installer alone is not a Rust browser.

The first engineering milestone should be a reproducible source build of Firefox with its existing Rust components, followed by an isolated, testable Rust change in a component with a well-defined interface. The build must pass Mozilla's regression tests and performance tests before the change can be considered an optimization.

## Performance validation

Compare the same Firefox release and equivalent profile, tabs, websites, extensions and startup state. Measure memory working set/private bytes, CPU usage, page-load and interaction time, and responsiveness. Use Firefox Profiler and `about:memory` to locate the real cost. A lower process count alone is not proof of better overall performance.

## Install and uninstall

Run `RustV-Firefox-Setup.exe`. It installs Firefox into Program Files and creates a Start menu shortcut. A desktop shortcut is optional.

Uninstall through Windows Settings → Apps → Installed apps → RustV Firefox, or the Start menu uninstaller. User profiles and personal browsing data are preserved.

## Build and licensing

GitHub Actions downloads the selected official Mozilla Firefox MSI, validates its Authenticode signature, and packages it using Inno Setup. It publishes the Setup EXE, source ZIP and standalone workflow YAML separately.

Mozilla's original binaries, Gecko engine, updater, interface and trademarks remain Mozilla's. RustV does not claim Mozilla endorsement. RustV packaging files are MIT-licensed.
