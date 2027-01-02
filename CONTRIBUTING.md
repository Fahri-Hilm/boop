# Contributing to boop

Thanks for helping boop grow. boop is a lightweight Windows desktop character
overlay written in Rust. Small, focused pull requests are the easiest to review
and merge.

## Before you start

- For a bug fix, describe how to reproduce the bug in the pull request.
- For a new feature, check [docs/ROADMAP.md](docs/ROADMAP.md) first and keep
  the change to one feature per pull request.
- Character packs, skins, and artwork improvements are welcome too.

## Build and test

Requires [Rust](https://rustup.rs) and 64-bit Windows 10/11.

Fork this repository on GitHub first, then clone your fork (outside
contributors cannot push branches to the upstream repository):

```powershell
git clone https://github.com/<your-username>/boop.git
cd boop
git checkout -b my-change
cargo test
cargo build --release
```

Push the branch to your fork and open the pull request against
`Fahri-Hilm/boop` `main`.

The binary is written to `target/release/boop.exe`. Settings are stored in
`%APPDATA%\boop\config.toml`.

Please run `cargo test` before opening a pull request and mention the result
in the pull request description. If you changed anything visual, include a
screenshot or a short clip of the overlay.

## Principles that stay

These are not negotiable, including in contributions:

- Keystrokes are never stored or logged. The keyboard is read as activity.
  Today only WASD, Space, Shift, and the mouse buttons are distinguished for
  finger animation; the roadmap's planned extra game keys (Ctrl, E, R, F, Q,
  1-4) may be distinguished the same way, but still never stored or logged.
- Microphone audio is processed locally only to measure volume. It is never
  recorded, stored, or sent anywhere.
- boop never reads game memory or injects into other processes.
- The only network use is GitHub Releases: the optional automatic update
  check and the update download the user starts. Turning the setting off
  disables automatic checks only; it does not disable manual update actions.
- The overlay stays lightweight while running alongside games.

## Pull request checklist

- [ ] One focused change, with a clear title
- [ ] `cargo test` passes (or the failure is explained)
- [ ] Screenshot or clip included for visual changes
- [ ] No new network requests, telemetry, or stored input/audio
- [ ] README or roadmap updated if behavior changed
