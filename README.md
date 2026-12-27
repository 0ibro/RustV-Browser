# RustV Firefox 0.3.2

RustV Firefox is a Windows x64 packaging project for the official Mozilla Firefox browser. It uses Mozilla's signed Firefox MSI and the original Gecko engine. It does not replace Firefox with Servo, Chromium, WebView2, or a new rendering engine.

## Browser quality and performance

RustV deliberately preserves Firefox's own process architecture and performance defaults. It does not force a smaller content-process pool, disable Fission/site isolation, reduce prelaunched processes, or switch off hardware acceleration.

Why: reducing process counts may lower idle memory in some situations, but can also slow navigation, increase contention between tabs, and reduce isolation. It is not a universal optimization. Firefox's own defaults are retained until a benchmark identifies a specific bottleneck and a change is shown to improve it without harming site compatibility or responsiveness.

The package disables telemetry, Firefox Studies and Remote Improvements using Mozilla's enterprise policy system. These privacy switches are not advertised as memory optimizations. Firefox updates remain enabled.

## What this project currently is

- A branded installer that packages Mozilla's official Firefox MSI.
- A signature check that verifies the MSI is signed by Mozilla before packaging and installation.
- A neutral policy file that does not override Firefox's process, rendering, cache, sandbox, or hardware-acceleration defaults.
- A standalone source ZIP and GitHub Actions workflow.

This is **not** a custom Gecko build and **not** a Firefox rewrite in Rust. Firefox already contains important components written in Rust, but most of Gecko and the browser platform are not written in Rust. The current RustV package does not change those Mozilla source components.

## How real optimization should be done

Any future performance work must start with reproducible measurements against the same Firefox version and an equivalent profile: same tabs, websites, extensions, startup state and hardware. Compare memory working set/private bytes, CPU usage, page-load/interaction time, and browser responsiveness. Use Firefox Profiler and \`about:memory\` to locate the real cost before changing source code or preferences.

Mozilla's official Firefox binaries already use production compiler optimizations. Simply rebuilding the same source or lowering process counts does not prove lower RAM use. Real changes to Gecko or Rust components require source patches and regression/performance tests.

## Install and uninstall

Run \`RustV-Firefox-Setup.exe\`. It installs Firefox into Program Files and creates a Start menu shortcut. A desktop shortcut is optional.

Uninstall through Windows Settings → Apps → Installed apps → RustV Firefox, or the Start menu uninstaller. User profiles and personal browsing data are preserved.

## Build and licensing

GitHub Actions downloads the selected official Mozilla Firefox MSI, validates its Authenticode signature, and packages it using Inno Setup. It publishes the Setup EXE, source ZIP and standalone workflow YAML separately.

This is repackaging, not a fork or source rebuild of all Mozilla Firefox code. Mozilla's original binaries, Gecko engine, updater, interface and trademarks remain Mozilla's. RustV does not claim Mozilla endorsement. RustV packaging files are MIT-licensed.
