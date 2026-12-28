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
[**Download boop.exe**](https://github.com/Fahri-Hilm/boop/releases/latest) ·
[Storyboard](docs/STORYBOARD.md) ·
[Concept Design](docs/CONCEPT_DESIGN.md) ·
[Roadmap](docs/ROADMAP.md) ·
[PRD](docs/BOOP_PRD_v1.2.txt) ·
[Benchmark](docs/BENCHMARK.md)

<a href="https://fahri-hilm.github.io/boop/"><img src="docs/images/hero.svg" alt="Try boop live in your browser" width="100%"></a>

</div>

---

## What is boop?

**boop** is a transparent character overlay for Windows. The character sits at a desk in the corner of your screen and reacts to what you do: typing when you type, moving the mouse when your pointer moves, and opening its mouth when you talk. Leave it alone for a while and it gets drowsy and falls asleep.

boop is built for streamers and gamers who want a living overlay on their desktop or over their games. It is a native Rust app that runs from a single `boop.exe`.

<table>
  <tr>
    <td width="45%" align="center"><img src="docs/images/preview.gif" alt="Animated preview of boop" width="100%"></td>
    <td>
      <h3>At a glance</h3>
      <ul>
        <li><b>0.15%</b> of one CPU core while idle</li>
        <li><b>~17 MB</b> of RAM</li>
        <li><b>38</b> hand-tuned character layers</li>
        <li><b>1</b> executable, no installation</li>
        <li><b>2</b> interface languages: English and Indonesian</li>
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
    <td valign="top"><h3>😴 Lifelike behavior</h3>Breathes, blinks, gets drowsy, sleeps, and wakes up on its own.</td>
    <td valign="top"><h3>⚙️ Full settings</h3>Dashboard, Character, Input &amp; Hotkeys, Audio, Overlay, and Performance, in English or Indonesian.</td>
    <td valign="top"><h3>🎥 Stream ready</h3>Capture the window in streaming software, with an optional chroma-key background and quick tray controls.</td>
  </tr>
</table>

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
    <td><img src="docs/images/ui_audio.png" alt="Audio"><br><sub>Audio</sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/ui_overlay.png" alt="Overlay"><br><sub>Overlay</sub></td>
    <td><img src="docs/images/ui_performance.png" alt="Performance"><br><sub>Performance</sub></td>
  </tr>
</table>

## Getting started

1. Download `boop.exe` from the [Releases page](https://github.com/Fahri-Hilm/boop/releases/latest).
2. Run `boop.exe`. The character appears in the bottom-right corner of your screen.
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

Every hotkey can be changed in the **Input & Hotkeys** tab.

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
pip install pillow numpy
python scripts/build_character_layers.py
python scripts/build_docs_images.py
```

</details>

## Roadmap

```mermaid
timeline
  title boop roadmap
  Done : Transparent overlay : Input and microphone reactions : Finger animations
  Stage 1 : Expressions and emotes : Eyes and head tracking : Extra game keys : Idle animations
  Stage 2 : Automatic game mode : Per-game profiles : OBS integration : Live event reactions
  Stage 3 : Characters and skins : Driving mode : Gamepad support : Installer and updates
```

- [x] Transparent overlay and input reactions
- [x] Microphone reactions, character behavior, and hotkeys
- [x] Per-finger WASD, Space, Shift, and mouse click animations
- [ ] Expressions, emotes, and eye and head tracking
- [ ] Extra game keys and custom finger mapping
- [ ] Intense gameplay reactions and random idle animations
- [ ] Automatic game mode and per-game profiles
- [ ] OBS integration and live event reactions
- [ ] Character packs and skins
- [ ] Driving mode and gamepad support
- [ ] Installer and automatic updates

See the full plan in [docs/ROADMAP.md](docs/ROADMAP.md).

## License and credits

Made by **FJ_Dev**. Released under the [MIT](LICENSE) license.
