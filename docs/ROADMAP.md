# boop Development Roadmap

Planned features for boop now that the overlay, input reactions, microphone, and finger animations are in place. Version 0.4.0 shipped characters and skins, intense and idle reactions, borders and backgrounds, and the installer with in-app updates. The order may change based on real-world use.

## Stage 1 — A livelier character

### 1. Expressions and emotes
- [ ] Focused, surprised, happy, and annoyed faces
- [ ] A hotkey to trigger each expression
- [ ] An automatic expression when the user shouts

### 2. Eyes and head follow the pointer
- [ ] Eyes glance toward the mouse
- [ ] The head tilts slightly while typing or talking

### 3. Extra game keys
- [ ] Ctrl, E, R, F, Q, and keys 1–4
- [ ] Settings to choose which finger presses each key

### 4. Intense gameplay reactions
- [x] Detect rapid bursts of clicks and key presses
- [x] The character looks focused or starts sweating

### 5. Random idle animations
- [x] Yawning
- [x] Stretching
- [x] Looking to the side

## Stage 2 — Streaming

### 6. Automatic game mode
- [ ] Recognize the running game from its window title
- [ ] Switch poses or settings for that game
- [ ] Never touch the game process

### 7. Per-game profiles
- [ ] Overlay position and size per game
- [ ] Key mapping per game

### 8. OBS integration
- [ ] A local browser source for adding the overlay to a scene

### 9. Live event reactions
- [ ] React to gifts
- [ ] React to follows
- [ ] React to specific chat messages

## Stage 3 — Long term

### 10. Characters and skins
- [x] Load character packs from an external folder
- [x] Swap outfits, desks, or keyboards without rebuilding
- [x] Nine built-in characters and outfit skins
- [ ] More characters and skins over time

### 11. Installer and automatic updates
- [x] An icon on the `.exe` file
- [x] An option to start with Windows
- [x] Check for new versions
- [x] A Windows installer and in-app updates

### 12. Frames and backgrounds
- [x] Optional branded borders
- [x] Image, video, and live animated backgrounds
- [ ] More border styles over time

### 13. Driving mode (locked, in development)
- [ ] Replace the keyboard and mouse with a steering wheel in racing games
- [ ] Animated transitions and a hotkey to switch modes

### 14. Gamepad support (locked, in development)
- [ ] The character holds a controller when the user plays with a gamepad
- [ ] Ship the controller artwork and enable gamepad reactions

## Principles that stay

- Keystrokes are never stored or logged.
- Microphone audio is processed locally only.
- boop never reads game memory or injects into other processes.
- The overlay stays lightweight while running alongside games.

---

[Back to README](../README.md)
