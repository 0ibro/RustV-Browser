# RustV Browser

RustV Browser is a Windows-first Rust project built around Mozilla Firefox.

The first milestone keeps Firefox's original Gecko engine, browser window, logo, and interface. RustV adds a small native Rust launcher and profile-tuning layer instead of embedding a second browser engine. This keeps website compatibility and avoids pretending that a launcher is already a rewritten browser.

## Current milestone

- Discover an installed Firefox on Windows.
- Locate the user's default Firefox profile.
- Inspect the RustV-managed process preference.
- Optionally write a small, clearly marked preference block to the profile's `user.js`, preserving other settings and making a one-time backup.
- Launch Firefox in a new window.
- Build and test the Rust code in GitHub Actions.

The initial memory profile is deliberately conservative: it can set Firefox's content process count to 4. Fewer content processes can reduce memory use, but may reduce isolation and responsiveness when many tabs are busy. This setting is opt-in; the launcher does not silently alter the user's profile.

## Commands

```text
rustv-browser status
rustv-browser tune --processes 4
rustv-browser launch
rustv-browser --help
```

Run `tune` only when you want RustV to write the managed setting. The first edit makes a one-time backup of an existing `user.js` as `user.js.rustv-backup`. Settings outside the RustV marker block are preserved.

## Requirements

- Windows 10 or Windows 11
- Mozilla Firefox installed
- Rust stable toolchain to build from source

## Build

```powershell
cargo test --locked
cargo build --release --locked
```

## Roadmap

1. Establish a reliable Rust launcher/profile layer and automated Windows builds.
2. Add measurement-based diagnostics so memory changes can be compared instead of guessed.
3. Identify isolated Firefox components and interfaces that can realistically be implemented or improved in Rust.
4. Maintain compatibility with upstream Firefox and its security updates.

A Rust wrapper does not make Gecko itself Rust. The long-term goal is incremental Rust integration while retaining Firefox's proven web platform and UI.

## Project status

Early development. Not an official Mozilla product and not affiliated with Mozilla.
