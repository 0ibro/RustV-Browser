# RustV Firefox 0.3.1

RustV Firefox is a Windows x64 package of the official Mozilla Firefox browser, using its genuine Gecko engine and signed Mozilla MSI. This project does not include Servo or a replacement browser engine.

## Low-memory profile

The 0.3.1 profile is more conservative for PCs with limited RAM:

- \`dom.ipc.processCount = 2\`: limits the shared web-content process pool.
- \`dom.ipc.processPrelaunch.fission.number = 1\`: keeps one preallocated Fission content process instead of the documented default of three, reducing idle prestarted processes at the cost of potentially slower first navigation.
- \`browser.tabs.unloadOnLowMemory = true\`: allows Firefox to unload inactive tabs when the operating system reports memory pressure.

This does not cap the total Firefox process count. With Fission enabled, Firefox still uses isolated processes for individual websites, plus GPU, extension and utility processes. Site isolation, sandboxing, hardware acceleration, WebRender, safe browsing, TLS protections and multiprocess architecture remain enabled.

The process-pool changes are a trade-off: lower idle memory and fewer prestarted processes can mean slower opening of new tabs or less parallelism under heavy workloads. They do not guarantee that RustV will use less memory than another Firefox installation. Actual memory depends on the same Firefox version, user profile, extensions, pages and open tabs.

Telemetry, Firefox Studies and Remote Improvements are disabled through Mozilla enterprise policies. Firefox updates remain enabled. The performance preferences use \`Status: default\`, so existing user-level values can override them.

## Installation

Run \`RustV-Firefox-Setup.exe\`. It installs the official Firefox MSI under Program Files and places the RustV performance policy under the Firefox distribution folder. A desktop shortcut is optional.

Uninstall using Windows Settings → Apps → Installed apps → RustV Firefox, or the Start menu uninstaller. Personal Firefox profiles and browsing data are preserved.

## Build and licensing

GitHub Actions downloads the selected official Mozilla Firefox MSI, checks its Authenticode signature, and packages it using Inno Setup. It publishes the Setup EXE, source ZIP and standalone workflow YAML separately.

This is a repackaging and configuration project, not a fork or source rebuild of Firefox. Mozilla's original Firefox binaries, Gecko engine, updater, interface and trademarks remain Mozilla's. RustV does not claim Mozilla endorsement. The RustV packaging files are MIT-licensed.
