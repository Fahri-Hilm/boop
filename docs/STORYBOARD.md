# boop Storyboard

This storyboard shows how the boop character reacts to what you do. All nine characters and any custom character packs share these behaviors.

<img src="images/storyboard.png" alt="Storyboard overview" width="100%">

```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> IdleAnimation: quiet for a while
  IdleAnimation --> Idle: finishes or input
  Idle --> Typing: key press
  Idle --> Mouse: pointer moves
  Idle --> Talking: microphone input
  Typing --> Idle: stops
  Mouse --> Idle: stops
  Talking --> Idle: silence
  Idle --> Drowsy: long inactivity
  Drowsy --> Sleeping: still inactive
  Drowsy --> Idle: input or sound
  Sleeping --> Waking: input or sound
  Waking --> Idle
```

## 01 · Idle

<img src="images/story_idle.png" alt="Idle" width="420">

The character sits at the desk, breathes slowly, and blinks at random. This is the default state when nothing is happening.

## 02 · Typing

<img src="images/story_typing.png" alt="Typing" width="420">

Every keystroke makes the character's hand press the keyboard, and a run of keystrokes produces repeated presses. The ring finger presses A, the middle finger presses W and S, and the index finger presses D. The thumb presses Space and the little finger presses Shift. Each finger moves on its own and lights up its key.

## 03 · Mouse

<img src="images/story_mouse.png" alt="Mouse" width="420">

The hand and mouse slide in the direction the pointer moves, then drift back to the center when the mouse rests. A left click presses the index finger and lights the left mouse button, while a right click presses the middle finger and lights the right mouse button.

## 04 · Talking

<img src="images/story_talking.png" alt="Talking" width="420">

The mouth has four opening levels that follow the microphone volume. A noise gate filters out quiet background noise.

## 05 · Sleeping

<img src="images/story_sleep.png" alt="Sleeping" width="420">

After a long stretch of inactivity, the character's eyes grow heavy, then the head droops and the character falls asleep. The timeout is adjustable.

## 06 · Waking

<img src="images/story_wake.png" alt="Waking" width="420">

As soon as there is a keystroke, mouse movement, or sound, the character wakes up and returns to idle.

## 07 · Random idle animations

<img src="images/showcase.png" alt="boop showcase of intense and idle reactions, outfit skins, and animated backgrounds" width="100%">

When things stay quiet, the character occasionally plays one of these animations:

- **Yawn** — the eyes close and the mouth opens wide.
- **Stretch** — the body rises and sways with the eyes closed.
- **Look aside** — the eyes glance to the left or right.

Any input interrupts the animation. Idle animations can be turned off in the **Character** tab.

## 08 · Intense gameplay

Rapid key presses or clicks make the character's eyes narrow into focus. If the pace keeps rising, the character breaks a sweat. Both fade once the input calms down. This reaction can be turned off in the **Character** tab.

## 09 · Driving (locked, in development)

This scene is planned and not available in 0.4.0. The keyboard and mouse will give way to a steering wheel. A and D, or the left stick of a gamepad, will turn the wheel and the character's hands, and the body will lean slightly into the turn.

## 10 · Gamepad (locked, in development)

This scene is planned and not available in 0.4.0. The character will hold a controller in both hands. The sticks will follow gamepad stick input or WASD, and button presses will light up the controller. With a planned **Auto** desk mode, the controller will appear while a gamepad is in use and the keyboard will return afterward.

## 11 · Switching desk modes (locked, in development)

Mode switching is locked until driving and gamepad are released. The planned cycle is:

```mermaid
flowchart LR
  Keyboard -->|"Ctrl+Alt+D"| Driving
  Driving -->|"Ctrl+Alt+D"| Gamepad
  Gamepad -->|"Ctrl+Alt+D"| Keyboard
```

<kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>D</kbd> will cycle through the desk modes. During the animated transition, the old props will sink away and the new ones will rise into place while a gold light sweeps across the desk. The hotkey will be changeable and the transition optional.

Talking, idle animations, intense reactions, and sleep are planned to work in every desk mode.

---

[Back to README](../README.md)
