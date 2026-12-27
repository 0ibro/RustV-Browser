# RustV Browser

RustV Browser is a Windows x64 browser powered by **Servo 0.9.0**, an independent web engine written in Rust. It does not bundle, launch, or depend on Firefox or Gecko.

## Install

Download and run `RustV-Browser-Setup.exe`. The installer places RustV Browser in Program Files, adds Start menu and optional desktop shortcuts, and registers a normal Windows uninstall entry.

To uninstall, use Windows Settings → Apps → Installed apps → RustV Browser, or choose **Удалить RustV Browser** in the Start menu. During uninstall you can choose whether to remove the RustV profile.

## Engine and compatibility

The web engine and browser UI are based on the upstream Servo 0.9.0 project. RustV applies its own branding and profile path, plus a Firefox-inspired desktop layout: tabs above the navigation bar, back/forward/reload/home controls, a rounded address field, and a compact settings menu. A dedicated Firefox-style search field has a provider dropdown (Google, DuckDuckGo, YouTube, or Wikipedia) and saves the selected provider between launches; the address bar remains for direct URLs and also accepts search text. Experimental web-platform features are enabled by default to improve compatibility and can be switched off in Settings. The renderer remains Servo; Firefox/Gecko is not included.

Servo is an actively developed experimental browser engine. It supports many modern web technologies, but it is not yet a drop-in replacement for Chromium or Firefox. Some websites, media features, logins, extensions, and web applications may not work correctly. Servo 0.9.0 specifically notes that Google Docs loads with experimental web-platform features enabled, while Cloudflare's challenge widget still cannot complete verification. The compatibility toggle in RustV exposes this mode; it cannot add browser APIs that Servo does not implement. This build does not promise compatibility with every website.

Servo's own December 2026 performance report describes lower memory use in its Speedometer 3.1 test compared with earlier Servo releases. That is not a promise that RustV will always use less RAM than another browser on every website. RustV starts Servo with two layout threads to limit parallel worker overhead on modest PCs; this can trade some page-rendering speed for a smaller worker footprint.

## User data

RustV keeps its Servo configuration and website data under:

`%LOCALAPPDATA%\RustV-Browser\ServoProfile`

This is separate from any existing Firefox profile. Removing RustV does not modify or uninstall a separate Firefox installation.

## Build

The GitHub Actions workflow:

- Builds the Rust launcher for Windows x64.
- Checks out the pinned Servo `v0.9.0` source code.
- Applies RustV window-title, executable metadata, profile-path, and icon branding.
- Builds Servo's Windows browser shell using the optimized release profile.
- Packages Servo's runtime DLLs and web resources into a normal Windows Setup EXE.
- Uploads the installer, source ZIP, and standalone workflow YAML as separate artifacts.

The Servo source and license are available at https://github.com/servo/servo. Servo is an independent project and RustV is not affiliated with its maintainers.

## Project license

The RustV launcher and installer scripts are MIT-licensed. Servo is distributed under its upstream license; the relevant license notice is included in the installer.
