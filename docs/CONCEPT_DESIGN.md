# boop Concept Design

## Visual direction

boop uses a cartoon illustration style with bold outlines and soft shading. The overall look feels like a streamer's setup: dark, warm, and accented with gold. Every character, desk prop, border, and live background follows this direction.

## Characters

<img src="images/characters.png" alt="The boop character cast" width="100%">

boop includes nine built-in characters drawn in the same art style. Each one has its own face, hair, and hoodie color, and they all share the same pose and desk.

| Character | ID | Look |
|---|---|---|
| FJ_Dev | `fj` | Black cap, blue eyes, gold chain, and an off-white hoodie |
| Marcus | `marcus` | High-top fade, full beard, and a mustard hoodie |
| Kenji | `kenji` | Dark hair with bangs and a navy hoodie |
| Lukas | `lukas` | Ginger hair, green eyes, freckles, and a green hoodie |
| Arjun | `arjun` | Wavy dark hair, beard, and a teal hoodie |
| Amara | `amara` | Curly hair, gold hoop earrings, and a coral hoodie |
| Mei | `mei` | Bob haircut, headphones, and a violet hoodie |
| Sofia | `sofia` | Long brown hair and a burgundy hoodie |
| Sari | `sari` | Cream hijab and a sage green hoodie |

### Default character

<img src="images/concept_character_sheet.png" alt="FJ_Dev character sheet" width="100%">

FJ_Dev is the default character. Key traits:

- Black cap with a gray brim
- Blue eyes
- Off-white hoodie
- Gold chain
- Neck tattoo

### Shared pose

Every character faces the camera and sits behind a wooden desk. The left hand rests on the keyboard and the right hand on the mouse. The keyboard layout follows the character's point of view: Space is closest to the body, D is on the left side of the screen, A is on the right, and W sits below S.

### Outfit skins

An outfit skin recolors the character's hoodie. **Original** keeps the character's own color. The other skins are Charcoal, Cream, Gold, Crimson, Ocean, Forest, Violet, and Rose.

### Custom character packs

Custom characters live in `%APPDATA%\boop\characters`, one folder per character. Each pack needs a `body.png` and can replace any other layer with a PNG of the same name. Missing layers fall back to FJ_Dev. In `character.toml`, `skin` tints the shared hands and `outfit` marks the clothing color that outfit skins recolor. See [Custom character packs](../README.md#custom-character-packs) for the format.

## Reactions, skins, and backgrounds

<img src="images/showcase.png" alt="boop showcase of intense and idle reactions, outfit skins, and animated backgrounds" width="100%">

Intense gameplay narrows the eyes into focus and adds a bead of sweat. While idle, the character yawns, stretches, or glances to the side. Outfit skins and backgrounds change the look of the same scene.

## Color palette

<img src="images/concept_palette.png" alt="Color palette" width="100%">

| Color | Hex | Use |
|---|---|---|
| Charcoal | `#1C1C1E` | Settings window background and border rims |
| Panel | `#252528` | Side panel |
| Card | `#2C2C30` | Cards and controls |
| Off-white | `#EEE8DC` | Primary text |
| Muted | `#A8A094` | Secondary text |
| Wood | `#8B5E3C` | Borders and warm accents |
| Gold | `#D4AF37` | Active tabs, primary buttons, highlights, and frames |

## Layer stack

<img src="images/concept_layers.png" alt="Character layers" width="100%">

Each layer is an aligned 1024×1024 transparent PNG. Only the active character is loaded. Draw order from back to front:

`body` → `eyes` → `mouth` → `accessory` → `sweat` → `desk` → `keyboard` → `mouse` → `hand_keyboard` → `hand_mouse`

| Layer | Variants | Motion |
|---|---|---|
| `body` | 1 | Moves gently up and down while breathing, and sways while stretching |
| `eyes` | open, half, closed, left, right, focus | Blinking, drowsiness, looking aside, and intense focus |
| `mouth` | 4 opening levels, yawn | Follows microphone volume, or yawns while idle |
| `accessory` | optional | Drawn over the face for glasses or headphones |
| `sweat` | 1 | Appears during intense gameplay |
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

### Planned layers for locked desk modes

Driving and gamepad modes are locked and in development. Once released, they will replace the keyboard layers with the layers below.

The gamepad layers (`pad*.png`) are not shipped yet. They are absent from `assets/characters/fj` and will be added when gamepad mode is ready.

| Layer | Mode | Planned motion | Status |
|---|---|---|---|
| `desk_clean` | Driving, gamepad | Static clear desk | In development |
| `wrist_cover` | Driving, gamepad | Sleeves that follow the body | In development |
| `drive_arms`, `wheel_base` | Driving | Static arms and wheel stand | In development |
| `wheel`, `drive_hands` | Driving | Rotate together while steering | In development |
| `pad_arms`, `pad`, `pad_hands` | Gamepad | Hold the controller | Not shipped yet |
| `pad_sticks` | Gamepad | Follow stick or WASD input | Not shipped yet |
| `pad_lit` | Gamepad | Lights up on button presses | Not shipped yet |

## Borders and backgrounds

The overlay is transparent by default. An optional border and background can be added in the **Overlay** tab.

| Border | Style |
|---|---|
| Classic | Rounded wood frame with a charcoal rim and a gold inner line |
| Glow | Thin gold line with a soft golden halo |

| Background | Style |
|---|---|
| Image | A chosen image, cropped to fill the overlay |
| Video | A chosen video, looping without sound |
| Aurora | Live drifting curtains of light over distant hills |
| Embers | Live sparks rising from a flickering glow |
| Grid | Live retro grid scrolling toward the viewer beneath a striped sun |

Backgrounds can be darkened so the character stays in focus. With a border on, the background is clipped to the frame's rounded inner area.

## App icon

<img src="../assets/icon.png" alt="boop app icon" width="128">

The redesigned icon frames FJ_Dev in a rounded gold border on a warm charcoal and wood backdrop. It is used for the executable, the installer, and the system tray.

## Interface

The settings window uses a dark theme that matches the characters. Navigation sits on the left, and each group of settings is placed in a card. Gold marks whatever is currently active.

- **Dashboard** includes start with Windows and in-app updates.
- **Character** holds the character picker, outfit skins, custom packs, and the toggles for intense reactions and idle animations. Driving and gamepad appear there as locked desk modes.
- **Input & Hotkeys** shows gamepad reactions and the cycle desk mode hotkey as locked while they are in development.
- **Overlay** holds the border and background settings.

<img src="images/ui_dashboard.png" alt="Settings window" width="100%">

## Desk modes in development

The keyboard and mouse desk is the only mode available in 0.4.0. Driving and gamepad are locked and labeled **In development**.

| Mode | On the desk | Status |
|---|---|---|
| Keyboard | Keyboard and mouse | Available |
| Driving | A steering wheel on a stand | Locked, in development |
| Gamepad | A controller held in both hands | Locked, in development |

The planned design has the wheel and controller face the character, so their movement will be mirrored on screen. Once these modes are released, switching will play a short animated transition and <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>D</kbd> will cycle through them. A planned **Auto** option will show the gamepad while one is in use and return to the keyboard otherwise.

---

[Back to README](../README.md)
