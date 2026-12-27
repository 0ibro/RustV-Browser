# RustV Firefox 0.8.0

RustV Firefox is a Windows x64 package based on Mozilla's signed Firefox installer and original Gecko engine. It adds a native Rust launcher/process manager and a profile manager.

## Profile manager

After installation, the RustV profile manager opens. It also opens every time RustV starts.

- The installer lets you choose whether to import an original Mozilla Firefox profile.
- If no original Firefox profile is found, RustV creates a clean profile automatically.
- Creates additional RustV profiles by copying a selected original Firefox profile or as clean profiles.
- Adds a toolbar button named «Прозрачность» inside Firefox. Its 30–100% slider affects webpage content only; the title bar, navigation controls and tabs stay opaque.
- Lets you name each copy and keep multiple independent copies.
- Lets you select which RustV profile to launch.
- Remembers the last selected RustV profile.
- Imports the previous single RustV default profile into the manager without overwriting it.

Every RustV copy is stored in %APPDATA%\RustV\Firefox\Profiles. Copies include website cookies and sessions, local storage, IndexedDB, saved passwords, bookmarks, history, extensions and browser settings. The original Firefox profile is never modified.

The standard Firefox installation is optional as an import source; RustV includes its own official Mozilla Firefox runtime. For a consistent copy, close all Firefox windows before creating a new profile copy. This is required only while copying; already-created RustV profiles can run while original Firefox is open. The manager does not delete original Firefox profiles or existing RustV copies.

Profile copies are independent, not live-synchronized. Changes in original Firefox do not automatically transfer to RustV copies, and changes in RustV do not transfer back.

## In-browser transparency\n\nThe «Прозрачность» button is added beside the address bar. Its slider changes the opacity of webpage surfaces across open tabs from 30% to 100%, and the value is saved in Firefox preferences. Browser chrome (window title, back/forward/reload buttons, address bar and tab strip) is not faded. The Rust launcher no longer applies uniform alpha to the whole Firefox window, so it does not dim the toolbar. The implementation uses Firefox AutoConfig and Gecko's transparent-browser support.\n\n## CPU and YouTube codec profile

The installer disables AV1 and VP9 and leaves Firefox's normal hardware-video-decoding decision enabled. On older Windows laptops without AV1/VP9 hardware decoding, YouTube can fall back to H.264 (avc1), which is widely supported by hardware decoders. Check YouTube Stats for nerds: the video codec should begin with avc1.

Trade-off: YouTube commonly limits H.264 playback to 1080p. 1440p/4K streams may no longer be offered. Do not force hardware decoding; Firefox and the installed GPU driver decide whether DXVA decoding is supported. This codec change can lower CPU usage on older hardware, but it is not guaranteed if the system's H.264 hardware decoder/driver is unavailable.

## Native Rust component

rust/src/main.rs implements RustV Core:
- opens the profile manager without opening a console window;
- validates the selected RustV profile before starting Firefox;
- starts Firefox with the selected profile using -profile;
- detects RustV Firefox processes by executable path;
- lowers CPU scheduling and memory priority while RustV is in the background, and restores normal priorities while active;
- follows newly created Firefox child processes.

The in-browser transparency control is loaded through Firefox AutoConfig and changes the Gecko browser element opacity, leaving the toolbar untouched.\n\nThe process manager is separate from Gecko; Firefox's core engine and Mozilla binaries are still original. This is not a claim that Gecko has been rewritten in Rust.

## Low-memory profile

The installer applies these editable preferences:
- dom.ipc.processCount = 2
- dom.ipc.processPrelaunch.fission.number = 1
- browser.tabs.unloadOnLowMemory = true
- network.prefetch-next = false
- network.dns.disablePrefetch = true
- media.av1.enabled = false
- media.mediasource.vp9.enabled = false

The process-count limit can increase contention with multiple busy tabs. The low-memory tab setting may unload inactive tabs under memory pressure. These values remain user-editable.

## About the 600 MB target

600 MB is a target, not a measured result or a guarantee. Actual memory use depends on Firefox version, profile, extensions, video resolution/codec, GPU decoding, number of tabs, and Windows memory pressure. Codec selection is aimed mainly at reducing CPU decoding load; it does not automatically subtract 200 MB of RAM. Compare the same YouTube video, resolution, tabs, and profile using Task Manager and YouTube Stats for nerds.

## Build

GitHub Actions validates the policies, runs Rust unit tests, builds RustV Core for Windows x64 MSVC, downloads and verifies the official Mozilla Firefox MSI signature, builds the Setup EXE, and publishes the Setup EXE, Rust Core EXE, source ZIP, standalone workflow YAML and checksum separately.

Mozilla's original binaries, Gecko engine, updater and trademarks remain Mozilla's. RustV does not claim Mozilla endorsement.
