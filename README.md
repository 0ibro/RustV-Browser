# RustV Firefox

RustV Firefox is a carefully configured Windows x64 distribution of the official Mozilla Firefox browser. It uses Mozilla's signed Firefox MSI and the real Gecko engine. It does not use Servo, Chromium, WebView2, or a replacement rendering engine.

## What this project changes

- Packages the official Firefox 64-bit Russian installer from Mozilla.
- Verifies the installer's Authenticode signature before packaging and again before installation.
- Installs Firefox into C:\Program Files\RustV Firefox.
- Adds an editable performance policy through Firefox's supported distribution\policies.json mechanism.
- Keeps Mozilla's original Firefox executable, Gecko engine, browser interface, icon, updater and security protections intact.

## Performance profile

The default profile is aimed at modest Windows PCs:

- dom.ipc.processCount = 4: limits the shared web-content process pool from Firefox's documented default of 8. This can reduce memory use when many tabs share the pool, at the cost of less parallelism.
- browser.tabs.unloadOnLowMemory = true: lets Firefox unload inactive tabs when Windows reports memory pressure.
- Disables speculative next-page and DNS prefetching to reduce background network activity.
- Leaves site isolation (Fission), sandboxing, hardware acceleration, WebRender, safe browsing, TLS protections and multiprocess architecture under Firefox's own control.

The process count is not a hard cap on all Firefox processes. Firefox can still create separate isolated processes for individual sites, GPU work, extensions and other services. Actual RAM and CPU use depend on sites, extensions, open tabs and hardware; this package does not promise a fixed memory figure.

Users can change non-locked preferences in Firefox's normal settings or about:config. The enterprise policy uses Status: default, not locked.

Telemetry, Firefox Studies and Remote Improvements are disabled through Mozilla's documented enterprise policies. Firefox updates remain enabled.

## Install and uninstall

Run RustV-Firefox-Setup.exe. The installer places the Firefox program files under Program Files and creates a Start menu shortcut. A desktop shortcut is optional.

Uninstall using Windows Settings → Apps → Installed apps → RustV Firefox, or the Start menu uninstaller. The Firefox program directory is removed. User profiles and personal browsing data are intentionally kept; uninstalling this package does not wipe your Firefox profiles.

## Build

GitHub Actions downloads the pinned Firefox MSI from Mozilla's official release archive, checks its digital signature, and packages it with Inno Setup. It uploads three separate artifacts:

1. RustV-Firefox-Setup.exe
2. RustV-Firefox-source.zip
3. RustV-Firefox.yml (the workflow file, separately)

The current pinned upstream version is recorded in .github/workflows/build.yml. A manual workflow run can select another published Firefox version.

## Important distinction

This is a repackaging and configuration project, not a fork or source rebuild of all Mozilla Firefox code. The shipped Firefox binaries are the genuine Mozilla binaries. The RustV project adds the installer and the performance policy without changing Mozilla's executable or claiming Mozilla endorsement.

Firefox trademarks and binaries remain Mozilla's. Firefox is distributed under Mozilla's upstream licenses. The RustV packaging scripts are MIT-licensed.
