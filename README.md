<div align="center">

<a href="https://fahri-hilm.github.io/boop/"><img src="docs/images/banner.png" alt="boop by FJ_Dev" width="100%"></a>

**A desktop character that types, moves the mouse, and talks along with you.**

[![Build](https://github.com/Fahri-Hilm/boop/actions/workflows/build.yml/badge.svg)](https://github.com/Fahri-Hilm/boop/actions/workflows/build.yml)
[![Release](https://img.shields.io/github/v/release/Fahri-Hilm/boop?style=flat-square&color=D4AF37)](https://github.com/Fahri-Hilm/boop/releases/latest)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?style=flat-square&logo=windows&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-stable-CE422B?style=flat-square&logo=rust&logoColor=white)
![License](https://img.shields.io/badge/License-MIT-8FB573?style=flat-square)
![Credit](https://img.shields.io/badge/by-FJ__Dev-D4AF37?style=flat-square)

[**Live demo**](https://fahri-hilm.github.io/boop/) ·
[**Download boop**](https://github.com/Fahri-Hilm/boop/releases/latest) ·
[Storyboard](docs/STORYBOARD.md) ·
[Concept Design](docs/CONCEPT_DESIGN.md) ·
[Roadmap](docs/ROADMAP.md) ·
[PRD](docs/BOOP_PRD_v1.2.txt) ·
[Benchmark](docs/BENCHMARK.md)

<a href="https://fahri-hilm.github.io/boop/"><img src="docs/images/hero.svg" alt="Try boop live in your browser" width="100%"></a>

</div>

---

## What's new in 0.4.0

**boop 0.4.0** is a major update. It brings a full cast of characters, livelier reactions, custom looks for the overlay, and a proper installer.

- 🧑‍🤝‍🧑 **Nine characters and outfit skins** — choose from nine built-in characters and recolor their hoodies with eight outfit skins.
- 🧩 **Custom character packs** — load your own characters from `%APPDATA%\boop\characters`.
- 🔥 **Intense gameplay reactions** — rapid key presses and clicks make the character focus and break a sweat.
- 🥱 **Idle animations** — the character yawns, stretches, and looks around when things are quiet.
- 🖼️ **Borders and backgrounds** — add a branded border and an image, video, or live animated background.
- 📦 **Installer and in-app updates** — install with `boop-setup.exe`, start with Windows, and update from inside the app.
- ✨ **New icon** — a redesigned app icon for the executable, the installer, and the system tray.
- 🔒 **Driving and gamepad** — locked and in development for a future release.

Read the full [release notes](packaging/RELEASE_NOTES.md).

## What is boop?

**boop** is a transparent character overlay for Windows. The character sits at a desk in the corner of your screen and reacts to what you do: typing when you type, moving the mouse when your pointer moves, and opening its mouth when you talk. Leave it alone for a while and it gets drowsy and falls asleep.

boop is built for streamers and gamers who want a living overlay on their desktop or over their games. It is a native Rust app that runs from a single `boop.exe`.

<table>
  <tr>
    <td width="45%" align="center"><img src="docs/images/preview.gif" alt="Animated preview of boop" width="100%"></td>
    <td>
      <h3>At a glance</h3>
      <ul>
        <li><b>0.23%</b> of one CPU core while idle</li>
        <li><b>~15 MB</b> of RAM</li>
        <li><b>9</b> built-in characters with outfit skins</li>
        <li><b>1</b> portable executable or an installer</li>
        <li><b>2</b> interface languages: English and Indonesian</li>
        <li>Driving and gamepad modes are locked and in development</li>
      </ul>
      <p><a href="https://fahri-hilm.github.io/boop/"><b>▶ Open the interactive demo</b></a></p>
    </td>
  </tr>
</table>

## Features

<table>
  <tr>
    <td width="33%" valign="top"><h3>🪟 Transparent overlay</h3>Always on top, click-through, draggable, and lockable, with adjustable size and opacity and multi-monitor support.</td>
    <td width="33%" valign="top"><h3>⌨️ Keyboard reactions</h3>The character's hand presses the keyboard every time you type.</td>
    <td width="33%" valign="top"><h3>🖱️ Mouse reactions</h3>The hand and mouse slide in the direction your pointer moves.</td>
  </tr>
  <tr>
    <td valign="top"><h3>👆 Mouse clicks</h3>The index finger presses on left click and the middle finger on right click, and the pressed mouse button lights up.</td>
    <td valign="top"><h3>🎮 WASD, Space, and Shift</h3>Each key moves its own finger and lights up on the keyboard.</td>
    <td valign="top"><h3>🎙️ Voice-driven mouth</h3>Pick your microphone and the mouth follows your volume, with noise gate, sensitivity, and smoothing.</td>
  </tr>
  <tr>
    <td valign="top"><h3>😴 Lifelike behavior</h3>Breathes, blinks, yawns, stretches, looks around, gets drowsy, sleeps, and wakes up on its own.</td>
    <td valign="top"><h3>⚙️ Full settings</h3>Dashboard, Character, Input &amp; Hotkeys, Audio, Overlay, and Performance, in English or Indonesian.</td>
    <td valign="top"><h3>🎥 Stream ready</h3>Capture the window in streaming software, with an optional chroma-key background and quick tray controls.</td>
  </tr>
  <tr>
    <td valign="top"><h3>🧑‍🤝‍🧑 Characters and skins</h3>Nine characters, outfit skins, and custom character packs loaded from a folder.</td>
    <td valign="top"><h3>🔥 Intense gameplay</h3>Rapid key presses and clicks make the character focus and break a sweat.</td>
    <td valign="top"><h3>🖼️ Frames and backgrounds</h3>Optional branded borders and image, video, or live animated backgrounds.</td>
  </tr>
  <tr>
    <td valign="top"><h3>📦 Installer and updates</h3>A Windows installer, start with Windows, and in-app updates.</td>
    <td valign="top"><h3>⚡ Lightweight</h3>Only the active character is loaded, and frames are drawn only when something changes.</td>
    <td valign="top"><h3>🔒 Driving and gamepad</h3>In development. A steering wheel and a controller mode are planned for a future release.</td>
  </tr>
</table>

<!-- BENCHMARK:START -->
## Performance

While idle, boop 0.4.0 uses **0.23% of one CPU core** (0.015% of the whole processor) and **15.2 MB of RAM**. The busiest scenario measured was *Settings window open* at 9.44% of one core, and memory peaked at 26.4 MB in *Settings window open*. The app itself is a single 8.3 MB executable.

<a href="https://fahri-hilm.github.io/boop/#benchmark"><img src="docs/images/benchmark.png" alt="Bar chart of boop CPU and memory use per scenario. Idle uses 0.23% of one CPU core and 15.2 MB of RAM; the busiest scenario, Settings window open, uses 9.44% of one core." width="100%"></a>

| Scenario | CPU (% of one core) | RAM (working set) |
|---|---:|---:|
| Idle | 0.23% | 15.2 MB |
| Typing | 0.54% | 15.1 MB |
| Talking | 0.50% | 15.3 MB |
| Idle with microphone on | 0.40% | 15.5 MB |
| Power saving idle | 0.10% | 15.2 MB |

<details>
<summary><b>Show all benchmark results</b></summary>

| Scenario | What it does | CPU (% of one core) | CPU (% of total) | Working set | Private memory |
|---|---|---:|---:|---:|---:|
| **Idle** | The character breathes and blinks with nothing else happening. | 0.23% | 0.015% | 15.2 MB | 4.4 MB |
| **Typing** | The fingers keep pressing keys, as if you were typing nonstop. | 0.54% | 0.033% | 15.1 MB | 4.3 MB |
| **Moving the mouse** | The hand follows a pointer that keeps moving back and forth. | 0.93% | 0.058% | 15.2 MB | 4.5 MB |
| **Talking** | The mouth moves along with a simulated voice. | 0.50% | 0.032% | 15.3 MB | 4.5 MB |
| **Sleeping** | The character is asleep, as it would be after you step away. | 0.10% | 0.006% | 15.3 MB | 5.0 MB |
| **Idle with microphone on** | The microphone is listening while the character stays idle. | 0.40% | 0.025% | 15.5 MB | 4.6 MB |
| **Another character with a skin** | Marcus is shown idle with the Gold skin applied. | 0.14% | 0.009% | 15.3 MB | 4.4 MB |
| **Animated background and border** | The Aurora background moves behind the character inside the Classic border. | 1.06% | 0.067% | 16.2 MB | 5.4 MB |
| **Power saving idle** | Idle with power saving turned on, which lowers the frame rate. | 0.10% | 0.007% | 15.2 MB | 4.5 MB |
| **Settings window open** | The settings window is open on its dashboard next to the overlay. | 9.44% | 0.590% | 26.4 MB | 12.8 MB |

</details>

Measured on 12th Gen Intel(R) Core(TM) i5-12500H with 16 threads and a 320 px overlay.
[Open the interactive benchmark](https://fahri-hilm.github.io/boop/#benchmark) · [Read the full benchmark report](docs/BENCHMARK.md)
<!-- BENCHMARK:END -->

## Characters and showcase

<div align="center">
<img src="docs/images/characters.png" alt="The boop character cast" width="100%">
</div>

### Reactions, skins, and backgrounds

<div align="center">
<img src="docs/images/showcase.png" alt="boop showcase of intense and idle reactions, outfit skins, and animated backgrounds" width="100%">
</div>

### Custom character packs

Place a folder inside `%APPDATA%\boop\characters`, for example `characters\my_hero\`, and click **Reload packs** in the Character tab.

- `body.png` is required. Any other layer from [`assets/characters/fj`](assets/characters/fj) can be replaced by a PNG with the same name.
- Layers are 1024×1024 transparent PNGs aligned to the default canvas. Missing layers fall back to the default character.
- `accessory.png` is drawn on top of the face, for glasses or headphones.
- `character.toml` can set `name`, `skin` and `outfit` as hex colors, and `mouse_range`.

```toml
name = "My Hero"
skin = "#c98a5c"
outfit = "#2f4a7a"

[mouse]
mouse_range = 12
```

## Finger mapping

<div align="center">
<img src="docs/images/finger_map.png" alt="Finger mapping for WASD, Space, Shift, and mouse clicks" width="100%">
</div>

The keyboard faces the character, so Space sits closest to the body and WASD appears rotated from your point of view.

## Storyboard

<div align="center">
<img src="docs/images/storyboard.png" alt="boop storyboard" width="100%">
</div>

<details>
<summary><b>Explore each scene</b></summary>

| Scene | What happens |
|---|---|
| <img src="docs/images/story_idle.png" width="220" alt="Idle"> | **Idle** — slow breathing and random blinks. |
| <img src="docs/images/story_typing.png" width="220" alt="Typing"> | **Typing** — fingers press along with your keystrokes. |
| <img src="docs/images/story_mouse.png" width="220" alt="Mouse"> | **Mouse** — the hand follows your pointer and clicks. |
| <img src="docs/images/story_talking.png" width="220" alt="Talking"> | **Talking** — the mouth follows your voice. |
| <img src="docs/images/story_sleep.png" width="220" alt="Sleeping"> | **Sleeping** — dozes off after inactivity. |
| <img src="docs/images/story_wake.png" width="220" alt="Waking"> | **Waking** — wakes up instantly on input or sound. |

</details>

Read the full story in [docs/STORYBOARD.md](docs/STORYBOARD.md).

## Concept design

<div align="center">
<img src="docs/images/concept_character_sheet.png" alt="boop character sheet" width="100%">
<img src="docs/images/concept_palette.png" alt="boop color palette" width="100%">
</div>

The character is drawn in a cartoon illustration style with bold outlines. The whole interface shares the same palette: dark charcoal, off-white, wood brown, and gold accents.

<details>
<summary><b>See the layer stack</b></summary>
<img src="docs/images/concept_layers.png" alt="boop character layers" width="100%">
</details>

More details in [docs/CONCEPT_DESIGN.md](docs/CONCEPT_DESIGN.md).

## Settings

<table>
  <tr>
    <td><img src="docs/images/ui_dashboard.png" alt="Dashboard"><br><sub>Dashboard</sub></td>
    <td><img src="docs/images/ui_character.png" alt="Character"><br><sub>Character</sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/ui_audio.png" alt="Audio"><br><sub>Audio</sub></td>
    <td><img src="docs/images/ui_input.png" alt="Input and hotkeys"><br><sub>Input &amp; Hotkeys</sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/ui_overlay.png" alt="Overlay"><br><sub>Overlay</sub></td>
    <td><img src="docs/images/ui_performance.png" alt="Performance"><br><sub>Performance</sub></td>
  </tr>
</table>

## Getting started

1. Download `boop-setup.exe` or the portable `boop.exe` from the [Releases page](https://github.com/Fahri-Hilm/boop/releases/latest).
2. Install or run boop. The character appears in the bottom-right corner of your screen.
3. Drag the character wherever you like.
4. Click the boop tray icon and open settings to choose your microphone, language, and appearance.
5. Turn on click-through so the overlay doesn't block your game.
6. For streaming, add the `boop — by FJ_Dev` window as a window capture source.

### GitHub Packages

boop is also published as a NuGet package on [GitHub Packages](https://github.com/Fahri-Hilm/boop/packages). The executable is stored at `tools/win-x64/boop.exe` inside the package.

### Default hotkeys

| Hotkey | Action |
|---|---|
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>O</kbd> | Show or hide the overlay |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>C</kbd> | Toggle click-through |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>M</kbd> | Toggle microphone reactions |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>A</kbd> | Cycle animation mode: auto, sleep, talk demo, typing demo |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>D</kbd> | Cycle desk mode (locked, in development) |

Every available hotkey can be changed in the **Input & Hotkeys** tab.

## Architecture

```mermaid
flowchart LR
  subgraph Inputs
    KB[Keyboard]
    MS[Mouse]
    MIC[Microphone]
  end
  KB --> Input[Raw Input]
  MS --> Input
  MIC --> Audio[Audio Processor]
  Input --> Behavior[Behavior Engine]
  Audio --> Behavior
  Behavior --> Anim[Animation Engine]
  Anim --> Render[Renderer]
  Render --> Overlay[Transparent Overlay]
  Tray[System Tray] --> UI[Settings]
  UI --> Config[(config.toml)]
  Config -.-> Input
  Config -.-> Audio
  Config -.-> Overlay
```

<details>
<summary><b>Module overview</b></summary>

| Module | Responsibility |
|---|---|
| [`src/overlay.rs`](src/overlay.rs) | Transparent Win32 window with per-pixel alpha |
| [`src/render.rs`](src/render.rs) | Composites character layers and redraws only on change |
| [`src/input.rs`](src/input.rs) | Detects keyboard and mouse activity |
| [`src/gamepad.rs`](src/gamepad.rs) | XInput gamepad support (locked, in development) |
| [`src/characters.rs`](src/characters.rs) | Character packs and outfit skins |
| [`src/backdrop.rs`](src/backdrop.rs) | Borders and image, video, and live backgrounds |
| [`src/system.rs`](src/system.rs) | Start with Windows and updates |
| [`src/audio.rs`](src/audio.rs) | Captures the microphone and computes mouth opening |
| [`src/behavior.rs`](src/behavior.rs) | Character behavior state machine |
| [`src/animation.rs`](src/animation.rs) | Breathing, blinking, typing, mouse, mouth, and sleep animation |
| [`src/hotkeys.rs`](src/hotkeys.rs) | Global hotkeys and conflict detection |
| [`src/tray.rs`](src/tray.rs) | System tray icon and menu |
| [`src/ui.rs`](src/ui.rs) | Settings window |
| [`src/i18n.rs`](src/i18n.rs) | English and Indonesian interface text |
| [`src/config.rs`](src/config.rs) | Configuration storage and validation |

</details>

## Privacy

- Microphone audio is only used to measure volume. It is never recorded, stored, or sent anywhere.
- The keyboard is read as activity. Only WASD, Space, Shift, and the left and right mouse buttons are distinguished for finger animation, and no keystrokes are stored or logged.
- Keyboard, mouse, and microphone reactions can be turned off at any time.
- boop never reads game memory or injects into other processes.
- The only network request is the optional update check against GitHub Releases, which can be turned off.

## Build from source

Requires [Rust](https://rustup.rs) and 64-bit Windows 10/11.

```powershell
git clone https://github.com/Fahri-Hilm/boop.git
cd boop
cargo test
cargo build --release
```

The binary is written to `target/release/boop.exe`. Settings are stored in `%APPDATA%\boop\config.toml`.

<details>
<summary><b>Regenerate artwork</b></summary>

```powershell
pip install pillow numpy resvg-py
python scripts/build_character_layers.py
python scripts/build_extra_layers.py
python scripts/build_characters.py
python scripts/build_icon.py
python scripts/build_docs_images.py
```

To rebuild only the banner, run `python scripts/build_docs_images.py --banner-only`. The character, showcase, and settings images come from app previews:

```powershell
$env:BOOP_PREVIEW = "target/previews"
cargo test --release dump_previews -- --ignored
cargo test --release dump_ui_previews -- --ignored
python scripts/build_showcase.py target/previews
```

</details>

## Roadmap

```mermaid
timeline
  title boop roadmap
  Done : Transparent overlay : Input and microphone reactions : Finger animations
  0.4.0 : Characters and skins : Idle and intense reactions : Frames and backgrounds : Installer and updates
  Stage 1 : Expressions and emotes : Eyes and head tracking : Extra game keys : Driving and gamepad in development
  Stage 2 : Automatic game mode : Per-game profiles : OBS integration : Live event reactions
```

- [x] Transparent overlay and input reactions
- [x] Microphone reactions, character behavior, and hotkeys
- [x] Per-finger WASD, Space, Shift, and mouse click animations
- [x] Character packs and skins
- [x] Intense gameplay reactions and random idle animations
- [x] Borders and custom backgrounds
- [x] Installer and in-app updates
- [ ] Expressions, emotes, and eye and head tracking
- [ ] Extra game keys and custom finger mapping
- [ ] Automatic game mode and per-game profiles
- [ ] OBS integration and live event reactions
- [ ] Driving mode and gamepad support (locked, in development)

See the full plan in [docs/ROADMAP.md](docs/ROADMAP.md).

## License and credits

Made by **FJ_Dev**. Released under the [MIT](LICENSE) license.
