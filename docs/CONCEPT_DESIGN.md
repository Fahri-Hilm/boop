# boop Concept Design

## Visual direction

boop uses a cartoon illustration style with bold outlines and soft shading. The overall look feels like a streamer's setup: dark, warm, and accented with gold.

## Character

<img src="images/concept_character_sheet.png" alt="Character sheet" width="100%">

Key character traits:

- Black cap with a gray brim
- Blue eyes
- Off-white hoodie
- Gold chain
- Neck tattoo

The character faces the camera and sits behind a wooden desk, with the left hand on the keyboard and the right hand on the mouse. The keyboard layout follows the character's point of view: Space is closest to the body, D is on the left side of the screen, A is on the right, and W sits below S.

## Color palette

<img src="images/concept_palette.png" alt="Color palette" width="100%">

| Color | Hex | Use |
|---|---|---|
| Charcoal | `#1C1C1E` | Settings window background |
| Panel | `#252528` | Side panel |
| Card | `#2C2C30` | Cards and controls |
| Off-white | `#EEE8DC` | Primary text |
| Muted | `#A8A094` | Secondary text |
| Wood | `#8B5E3C` | Borders and warm accents |
| Gold | `#D4AF37` | Active tabs, primary buttons, and highlights |

## Layer stack

<img src="images/concept_layers.png" alt="Character layers" width="100%">

Each layer is an aligned 1024×1024 transparent PNG. Draw order from back to front:

`body` → `eyes` → `mouth` → `desk` → `keyboard` → `mouse` → `hand_keyboard` → `hand_mouse`

| Layer | Variants | Motion |
|---|---|---|
| `body` | 1 | Moves gently up and down while breathing |
| `eyes` | open, half, closed | Blinking and drowsiness |
| `mouth` | 4 opening levels | Follows microphone volume |
| `sleep` | 1 | Replaces the body, eyes, and mouth |
| `desk`, `keyboard` | 1 | Static |
| `mouse`, `hand_mouse` | 1 | Move together with the pointer |
| `hand_keyboard` | rest, pressed | Presses when typing |
| `finger_left`, `finger_right` | rest, pressed | Index finger for left click, middle finger for right click |
| `finger_a`, `finger_ws`, `finger_d` | rest, pressed | Ring finger for A, middle finger for W/S, and index finger for D |
| `key_w_lit` to `key_d_lit` | 4 | WASD keys that light up when pressed |
| `finger_space`, `key_space_lit` | 3 | Thumb and Space key |
| `finger_shift`, `key_shift_lit` | 3 | Little finger and Shift key |
| `mouse_left_lit`, `mouse_right_lit` | 2 | Mouse buttons that light up when clicked |

The full definition lives in [`character.toml`](../assets/characters/fj/character.toml).

## Interface

The settings window uses a dark theme that matches the character. Navigation sits on the left, and each group of settings is placed in a card. Gold marks whatever is currently active.

<img src="images/ui_dashboard.png" alt="Settings window" width="100%">

---

[Back to README](../README.md)
