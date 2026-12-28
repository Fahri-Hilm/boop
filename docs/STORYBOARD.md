# boop Storyboard

This storyboard shows how the boop character reacts to what you do.

<img src="images/storyboard.png" alt="Storyboard overview" width="100%">

```mermaid
stateDiagram-v2
  [*] --> Idle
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

---

[Back to README](../README.md)
