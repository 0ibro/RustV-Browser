# RustV Firefox 0.6.1

RustV Firefox is a Windows x64 package based on Mozilla's signed Firefox installer and original Gecko engine. It adds a native Rust launcher/process manager and a one-time profile export.

## One-time Firefox profile export

On the first RustV launch, RustV copies the correctly selected default profile from:

`%APPDATA%\\Mozilla\\Firefox\\profiles.ini`

into its own profile:

`%APPDATA%\\RustV\\Firefox\\Profiles\\default`

The copy preserves saved passwords (`logins.json` and `key4.db`), cookies and active website sessions (including YouTube when its session is still valid), bookmarks, history, extensions, settings and site storage. Rebuildable caches, crash dumps and transient profile lock files are skipped. The source Firefox profile is never modified.

**For the initial export only**, close every Firefox window and wait for its processes to exit. This prevents copying databases while Firefox is writing to them. After the profile has been copied, RustV uses its own separate copy: regular Firefox and RustV can then run at the same time without locking each other's profile.

This is a one-time copy, not live synchronization. Later changes made in regular Firefox do not automatically appear in RustV, and changes made in RustV do not flow back to regular Firefox. The exported profile remains in your Windows AppData folder even if RustV is uninstalled, and the installer does not delete it.

RustV never uploads your profile. If the source profile cannot be identified or the copy fails, RustV stops instead of silently starting with an empty profile or overwriting existing profile data.

## CPU and YouTube codec profile

The installer disables AV1 and VP9 and leaves Firefox's normal hardware-video-decoding decision enabled. On older Windows laptops without AV1/VP9 hardware decoding, YouTube can fall back to H.264 (avc1), which is widely supported by hardware decoders. Check YouTube Stats for nerds: the video codec should begin with avc1.

Trade-off: YouTube commonly limits H.264 playback to 1080p. 1440p/4K streams may no longer be offered. Do not force hardware decoding; Firefox and the installed GPU driver decide whether DXVA decoding is supported. This codec change can lower CPU usage on older hardware, but it is not guaranteed if the system's H.264 hardware decoder/driver is unavailable.

## Native Rust component

`rust/src/main.rs` implements RustV Core:
- finds the original Firefox default profile and exports it once into a dedicated RustV profile;
- safely refuses the initial copy while Firefox is still running;
- starts RustV's Firefox using the exported profile with `-profile`;
- detects RustV Firefox processes by executable path;
- when RustV Firefox is in the background, changes its process scheduling class to Below Normal and memory priority to Very Low;
- restores Normal CPU and memory priorities when RustV Firefox becomes active again;
- follows newly created Firefox child processes.

The process manager is separate from Gecko; Firefox's core engine and Mozilla binaries are still original. This is not a claim that Gecko has been rewritten in Rust.

## Low-memory profile

The installer applies these editable preferences:
- `dom.ipc.processCount = 2`
- `dom.ipc.processPrelaunch.fission.number = 1`
- `browser.tabs.unloadOnLowMemory = true`
- `network.prefetch-next = false`
- `network.dns.disablePrefetch = true`
- `media.av1.enabled = false`
- `media.mediasource.vp9.enabled = false`

The process-count limit can increase contention with multiple busy tabs. The low-memory tab setting may unload inactive tabs under memory pressure. These values remain user-editable.

## About the 600 MB target

600 MB is a target, not a measured result or a guarantee. Actual memory use depends on Firefox version, profile, extensions, video resolution/codec, GPU decoding, number of tabs, and Windows memory pressure. Codec selection is aimed mainly at reducing CPU decoding load; it does not automatically subtract 200 MB of RAM. Compare the same YouTube video, resolution, tabs, and profile using Task Manager and YouTube Stats for nerds.

## Build

GitHub Actions validates the policies, runs Rust unit tests, builds RustV Core for Windows x64 MSVC, downloads and verifies the official Mozilla Firefox MSI signature, builds the Setup EXE, and publishes the Setup EXE, Rust Core EXE, source ZIP, standalone workflow YAML and checksum separately.

Mozilla's original binaries, Gecko engine, updater and trademarks remain Mozilla's. RustV does not claim Mozilla endorsement.
