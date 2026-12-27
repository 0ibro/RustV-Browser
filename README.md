# RustV Firefox 0.5.0

RustV Firefox is a Windows x64 package based on Mozilla's signed Firefox MSI and original Gecko engine. It adds a native Rust launcher/process manager and an explicit shared-profile mode.

## One Firefox profile for Mozilla Firefox and RustV

RustV Core reads the default legacy profile marked Default=1 in %APPDATA%\\Mozilla\\Firefox\\profiles.ini (or the only registered profile if there is exactly one). It launches Firefox with the explicit -profile path. This uses the same local Firefox profile rather than copying credentials.

The same profile contains cookies and active website sessions (including a YouTube login), saved passwords, bookmarks, history, extensions, and browser settings. Nothing is uploaded by RustV Core. The browser must be fully closed before switching between the original Firefox and RustV; two Firefox processes must not open the same profile simultaneously. RustV refuses to start while any firefox.exe process is running.

If multiple profiles exist and Firefox has no unique default profile, RustV stops rather than silently creating a blank profile. Open about:profiles in the original Firefox, set the profile containing your data as the default profile, close Firefox, and start RustV again.

Using the same profile is safest when both installations run the same Firefox release version. A profile opened by a newer Firefox may not be compatible with an older build. The build workflow defaults to Firefox 162.0.2; change the workflow input to the same release installed in the original Firefox if needed.

## CPU and YouTube codec profile

The policy disables AV1 and VP9 and leaves Firefox's normal hardware-video-decoding decision enabled. On older Windows laptops without AV1/VP9 hardware decoding, YouTube can fall back to H.264 (avc1), which is widely supported by hardware decoders. Check YouTube Stats for nerds: the video codec should begin with avc1.

Trade-off: YouTube commonly limits H.264 playback to 1080p. 1440p/4K streams may no longer be offered. Do not force hardware decoding; Firefox and the installed GPU driver decide whether DXVA decoding is supported. This codec change can lower CPU usage on older hardware, but it is not guaranteed if the system's H.264 hardware decoder/driver is unavailable.

## Native Rust component

rust/src/main.rs implements RustV Core:
- starts Firefox and explicitly selects the original Firefox profile;
- refuses to launch if any Firefox process is already running, preventing simultaneous profile access;
- detects Firefox processes by executable path;
- when Firefox is in the background, changes its process scheduling class to Below Normal and memory priority to Very Low;
- restores Normal CPU and memory priorities when Firefox becomes active again;
- follows newly created Firefox child processes.

The process manager is separate from Gecko; Firefox's core engine and Mozilla binaries are still original. This is not a claim that Gecko has been rewritten in Rust.

## Low-memory profile

The installer also applies these editable preferences:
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
