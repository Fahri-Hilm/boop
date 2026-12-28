//! Character animation. Produces a compact visual state for the renderer.

use serde::{Deserialize, Serialize};

use crate::behavior::State;
use crate::i18n::Language;
use crate::input::{Button, BUTTONS};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimationOverride {
    #[default]
    Auto,
    Sleep,
    TalkDemo,
    TypingDemo,
}

impl AnimationOverride {
    pub const ALL: [AnimationOverride; 4] = [
        AnimationOverride::Auto,
        AnimationOverride::Sleep,
        AnimationOverride::TalkDemo,
        AnimationOverride::TypingDemo,
    ];

    pub fn next(self) -> Self {
        match self {
            AnimationOverride::Auto => AnimationOverride::Sleep,
            AnimationOverride::Sleep => AnimationOverride::TalkDemo,
            AnimationOverride::TalkDemo => AnimationOverride::TypingDemo,
            AnimationOverride::TypingDemo => AnimationOverride::Auto,
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        let s = lang.strings();
        match self {
            AnimationOverride::Auto => s.anim_auto,
            AnimationOverride::Sleep => s.anim_sleep,
            AnimationOverride::TalkDemo => s.anim_talk_demo,
            AnimationOverride::TypingDemo => s.anim_typing_demo,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Eyes {
    #[default]
    Open,
    Half,
    Closed,
}

/// Everything that affects the rendered frame. Offsets are in 1024-canvas pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pose {
    pub sleeping: bool,
    pub eyes: Eyes,
    pub mouth: u8,
    pub key_pressed: bool,
    pub breath: i16,
    pub mouse_x: i16,
    pub mouse_y: i16,
    /// Buttons whose finger is currently pressed.
    pub buttons: u8,
    /// Glow strength per button, 0..=GLOW_STEPS.
    pub glow: [u8; BUTTONS],
}

pub const GLOW_STEPS: u8 = 8;

#[derive(Debug, Clone, Copy)]
pub struct AnimationSettings {
    pub breathing: bool,
    pub blinking: bool,
    pub speed: f32,
    pub mouse_range: f32,
    pub mouse_sensitivity: f32,
    pub mode: AnimationOverride,
    pub click_effects: bool,
}

impl Default for AnimationSettings {
    fn default() -> Self {
        Self {
            breathing: true,
            blinking: true,
            speed: 1.0,
            mouse_range: 24.0,
            mouse_sensitivity: 1.0,
            mode: AnimationOverride::Auto,
            click_effects: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct AnimationInput {
    pub key_events: u32,
    pub mouse_dx: f32,
    pub mouse_dy: f32,
    pub mouth: u8,
    pub woke: bool,
    pub pressed: u8,
    pub held: u8,
}

const BUTTON_MIN_TIME: f32 = 0.12;
const GLOW_FADE: f32 = 0.28;
const GLOW_HOLD: f32 = 0.6;

const PRESS_TIME: f32 = 0.07;
const RELEASE_TIME: f32 = 0.05;
const BLINK_TIME: f32 = 0.16;
const WAKE_TIME: f32 = 0.7;

pub struct Animator {
    settings: AnimationSettings,
    time: f32,
    rng: u32,
    blink_in: f32,
    blink_t: Option<f32>,
    press_left: f32,
    release_left: f32,
    queued_presses: u32,
    mouse_target: (f32, f32),
    mouse_pos: (f32, f32),
    mouse_idle: f32,
    wake_left: f32,
    demo_t: f32,
    demo_next_key: f32,
    button_min: [f32; BUTTONS],
    glow: [f32; BUTTONS],
    pose: Pose,
}

impl Animator {
    pub fn new(settings: AnimationSettings, seed: u32) -> Self {
        Self {
            settings,
            time: 0.0,
            rng: seed | 1,
            blink_in: 2.5,
            blink_t: None,
            press_left: 0.0,
            release_left: 0.0,
            queued_presses: 0,
            mouse_target: (0.0, 0.0),
            mouse_pos: (0.0, 0.0),
            mouse_idle: 0.0,
            wake_left: 0.0,
            demo_t: 0.0,
            demo_next_key: 0.0,
            button_min: [0.0; BUTTONS],
            glow: [0.0; BUTTONS],
            pose: Pose::default(),
        }
    }

    pub fn set_settings(&mut self, settings: AnimationSettings) {
        if settings.mode != self.settings.mode {
            self.demo_t = 0.0;
            self.demo_next_key = 0.0;
        }
        self.settings = settings;
    }

    pub fn pose(&self) -> Pose {
        self.pose
    }

    fn rand(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Whether the animation currently needs a high frame rate.
    pub fn is_busy(&self) -> bool {
        self.press_left > 0.0
            || self.release_left > 0.0
            || self.queued_presses > 0
            || self.blink_t.is_some()
            || self.wake_left > 0.0
            || self.button_min.iter().any(|&t| t > 0.0)
            || self.glow.iter().any(|&g| g > 0.0 && (g - GLOW_HOLD).abs() > f32::EPSILON)
            || self.mouse_idle < 1.2 && (self.mouse_target != (0.0, 0.0) || self.mouse_pos != (0.0, 0.0))
            || (self.mouse_pos.0 - self.mouse_target.0).abs() > 0.5
            || (self.mouse_pos.1 - self.mouse_target.1).abs() > 0.5
            || matches!(self.settings.mode, AnimationOverride::TalkDemo | AnimationOverride::TypingDemo)
    }

    pub fn update(&mut self, dt: f32, state: State, input: AnimationInput) -> Pose {
        let dt = dt.clamp(0.0, 1.0);
        let s = self.settings;
        let speed = s.speed.max(0.1);
        self.time = (self.time + dt * speed) % 3600.0;
        self.demo_t += dt * speed;

        let mode = s.mode;
        let sleeping = match mode {
            AnimationOverride::Auto => state == State::Sleeping,
            AnimationOverride::Sleep => true,
            _ => false,
        };

        let mut key_events = input.key_events;
        let (pressed, held) = if mode == AnimationOverride::Auto && !sleeping {
            (input.pressed, input.held)
        } else {
            (0, 0)
        };
        // WASD keys move their own finger instead of the whole hand.
        if held & Button::KEY_MASK != 0 || pressed & Button::KEY_MASK != 0 {
            key_events = 0;
        }
        let mut buttons = 0u8;
        let mut glow = [0u8; BUTTONS];
        for b in Button::ALL {
            let i = b as usize;
            let bit = b.bit();
            if pressed & bit != 0 {
                self.button_min[i] = BUTTON_MIN_TIME;
                self.glow[i] = 1.0;
            } else {
                self.button_min[i] = (self.button_min[i] - dt).max(0.0);
                let floor = if held & bit != 0 { GLOW_HOLD } else { 0.0 };
                self.glow[i] = (self.glow[i] - dt / GLOW_FADE).max(floor);
            }
            if mode != AnimationOverride::Auto || sleeping {
                self.button_min[i] = 0.0;
                self.glow[i] = 0.0;
            }
            if held & bit != 0 || self.button_min[i] > 0.0 {
                buttons |= bit;
            }
            if s.click_effects {
                glow[i] = (self.glow[i] * GLOW_STEPS as f32).round() as u8;
            }
        }
        let mut mouth = input.mouth.min(3);
        let (mut mdx, mut mdy) = (input.mouse_dx, input.mouse_dy);
        match mode {
            AnimationOverride::Auto => {}
            AnimationOverride::Sleep => {
                key_events = 0;
                mouth = 0;
                mdx = 0.0;
                mdy = 0.0;
            }
            AnimationOverride::TalkDemo => {
                key_events = 0;
                mdx = 0.0;
                mdy = 0.0;
                let t = self.demo_t;
                let phrase = (t % 3.0) < 2.3;
                let v = ((t * 11.0).sin() * 0.5 + (t * 4.3).sin() * 0.35 + 0.45).clamp(0.0, 1.0);
                mouth = if phrase { (v * 3.99) as u8 } else { 0 };
            }
            AnimationOverride::TypingDemo => {
                mouth = 0;
                mdx = 0.0;
                mdy = 0.0;
                key_events = 0;
                self.demo_next_key -= dt * speed;
                if self.demo_next_key <= 0.0 {
                    key_events = 1;
                    let burst = (self.demo_t % 4.0) < 3.2;
                    self.demo_next_key = if burst { 0.12 + self.rand() * 0.12 } else { 0.8 };
                }
            }
        }

        if input.woke && mode == AnimationOverride::Auto {
            self.wake_left = WAKE_TIME;
        }
        self.wake_left = (self.wake_left - dt).max(0.0);

        // Keyboard hand: press, release, repeat for queued key activity.
        if key_events > 0 && !sleeping {
            self.queued_presses = (self.queued_presses + key_events).min(3);
        }
        if self.press_left > 0.0 {
            self.press_left -= dt * speed;
            if self.press_left <= 0.0 {
                self.press_left = 0.0;
                self.release_left = RELEASE_TIME;
            }
        } else if self.release_left > 0.0 {
            self.release_left = (self.release_left - dt * speed).max(0.0);
        }
        if self.press_left <= 0.0 && self.release_left <= 0.0 && self.queued_presses > 0 {
            self.queued_presses -= 1;
            self.press_left = PRESS_TIME;
        }

        // Mouse and hand follow the cursor direction within mouse_range.
        let range = s.mouse_range.max(0.0);
        if (mdx != 0.0 || mdy != 0.0) && !sleeping {
            let k = 0.12 * s.mouse_sensitivity * (range / 24.0).max(0.25);
            self.mouse_target.0 = (self.mouse_target.0 + mdx * k).clamp(-range, range);
            self.mouse_target.1 = (self.mouse_target.1 + mdy * k).clamp(-range, range);
            self.mouse_idle = 0.0;
        } else {
            self.mouse_idle += dt;
            if self.mouse_idle > 0.8 || sleeping {
                self.mouse_target = (0.0, 0.0);
            }
        }
        let follow = 1.0 - (-dt * 18.0 * speed).exp();
        self.mouse_pos.0 += (self.mouse_target.0 - self.mouse_pos.0) * follow;
        self.mouse_pos.1 += (self.mouse_target.1 - self.mouse_pos.1) * follow;
        if (self.mouse_pos.0 - self.mouse_target.0).abs() < 0.25 {
            self.mouse_pos.0 = self.mouse_target.0;
        }
        if (self.mouse_pos.1 - self.mouse_target.1).abs() < 0.25 {
            self.mouse_pos.1 = self.mouse_target.1;
        }

        // Blinking.
        let drowsy = mode == AnimationOverride::Auto && state == State::Drowsy;
        let mut eyes = if drowsy { Eyes::Half } else { Eyes::Open };
        if s.blinking && !sleeping {
            if let Some(t) = self.blink_t {
                let t = t + dt * speed;
                let len = if drowsy { BLINK_TIME * 3.0 } else { BLINK_TIME };
                if t >= len {
                    self.blink_t = None;
                    let r = self.rand();
                    self.blink_in = if drowsy { 1.2 + r * 1.5 } else { 2.0 + r * 4.0 };
                } else {
                    self.blink_t = Some(t);
                    let p = t / len;
                    eyes = if (0.25..0.7).contains(&p) { Eyes::Closed } else { Eyes::Half };
                }
            } else {
                self.blink_in -= dt * speed;
                if self.blink_in <= 0.0 {
                    self.blink_t = Some(0.0);
                    eyes = Eyes::Half;
                }
            }
        } else {
            self.blink_t = None;
        }

        if self.wake_left > 0.0 && !sleeping {
            eyes = Eyes::Half;
            mouth = mouth.max(1);
        }

        let breath = if s.breathing {
            let (period, amp) = if sleeping { (5.0, 7.0) } else { (3.6, 5.0) };
            let phase = self.time / period * std::f32::consts::TAU;
            (phase.sin() * amp).round() as i16
        } else {
            0
        };

        self.pose = if sleeping {
            self.press_left = 0.0;
            self.release_left = 0.0;
            self.queued_presses = 0;
            Pose {
                sleeping: true,
                eyes: Eyes::Closed,
                mouth: 0,
                key_pressed: false,
                breath,
                mouse_x: self.mouse_pos.0.round() as i16,
                mouse_y: self.mouse_pos.1.round() as i16,
                buttons: 0,
                glow: [0; BUTTONS],
            }
        } else {
            Pose {
                sleeping: false,
                eyes,
                mouth,
                key_pressed: self.press_left > 0.0,
                breath,
                mouse_x: self.mouse_pos.0.round() as i16,
                mouse_y: self.mouse_pos.1.round() as i16,
                buttons,
                glow,
            }
        };
        self.pose
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anim() -> Animator {
        Animator::new(AnimationSettings::default(), 42)
    }

    #[test]
    fn override_cycles() {
        let mut m = AnimationOverride::Auto;
        for expected in [
            AnimationOverride::Sleep,
            AnimationOverride::TalkDemo,
            AnimationOverride::TypingDemo,
            AnimationOverride::Auto,
        ] {
            m = m.next();
            assert_eq!(m, expected);
        }
    }

    #[test]
    fn key_press_alternates() {
        let mut a = anim();
        let p = a.update(0.016, State::Typing, AnimationInput { key_events: 2, ..Default::default() });
        assert!(p.key_pressed);
        let mut seen_release = false;
        let mut seen_second = false;
        for _ in 0..30 {
            let p = a.update(0.016, State::Typing, AnimationInput::default());
            if !p.key_pressed {
                seen_release = true;
            } else if seen_release {
                seen_second = true;
            }
        }
        assert!(seen_release && seen_second);
        assert!(!a.pose().key_pressed);
    }

    #[test]
    fn buttons_press_and_glow() {
        let mut a = anim();
        let bit = Button::MouseLeft.bit();
        let p = a.update(0.016, State::Mouse, AnimationInput { pressed: bit, held: bit, ..Default::default() });
        assert_eq!(p.buttons, bit);
        assert_eq!(p.glow[Button::MouseLeft as usize], GLOW_STEPS);
        for _ in 0..60 {
            a.update(0.016, State::Mouse, AnimationInput { held: bit, ..Default::default() });
        }
        assert_eq!(a.pose().buttons, bit);
        assert!(a.pose().glow[0] > 0);
        for _ in 0..60 {
            a.update(0.016, State::Idle, AnimationInput::default());
        }
        assert_eq!(a.pose().buttons, 0);
        assert_eq!(a.pose().glow, [0; BUTTONS]);
    }

    #[test]
    fn quick_click_stays_visible() {
        let mut a = anim();
        let bit = Button::D.bit();
        let p = a.update(0.016, State::Typing, AnimationInput { key_events: 1, pressed: bit, ..Default::default() });
        assert_eq!(p.buttons, bit);
        assert!(!p.key_pressed);
    }

    #[test]
    fn mouse_follows_direction_within_range() {
        let mut a = anim();
        for _ in 0..60 {
            a.update(0.016, State::Mouse, AnimationInput { mouse_dx: 200.0, mouse_dy: -200.0, ..Default::default() });
        }
        assert_eq!(a.pose().mouse_x, 24);
        assert_eq!(a.pose().mouse_y, -24);
        for _ in 0..200 {
            a.update(0.016, State::Idle, AnimationInput::default());
        }
        assert_eq!(a.pose().mouse_x, 0);
    }

    #[test]
    fn sleep_pose_and_wake() {
        let mut a = anim();
        let p = a.update(0.016, State::Sleeping, AnimationInput { mouth: 3, ..Default::default() });
        assert!(p.sleeping);
        assert_eq!(p.mouth, 0);
        let p = a.update(0.016, State::Typing, AnimationInput { woke: true, ..Default::default() });
        assert!(!p.sleeping);
        assert_eq!(p.eyes, Eyes::Half);
        assert_eq!(p.mouth, 1);
    }

    #[test]
    fn blinks_randomly() {
        let mut a = anim();
        let mut closed = false;
        for _ in 0..600 {
            if a.update(0.016, State::Idle, AnimationInput::default()).eyes == Eyes::Closed {
                closed = true;
            }
        }
        assert!(closed);
    }

    #[test]
    fn demos_animate() {
        let mut a = Animator::new(AnimationSettings { mode: AnimationOverride::TalkDemo, ..Default::default() }, 1);
        let mut max_mouth = 0;
        for _ in 0..120 {
            max_mouth = max_mouth.max(a.update(0.016, State::Idle, AnimationInput::default()).mouth);
        }
        assert!(max_mouth >= 2);
        a.set_settings(AnimationSettings { mode: AnimationOverride::TypingDemo, ..Default::default() });
        assert!(a.update(0.016, State::Idle, AnimationInput::default()).key_pressed);
        a.set_settings(AnimationSettings { mode: AnimationOverride::Sleep, ..Default::default() });
        assert!(a.update(0.016, State::Idle, AnimationInput::default()).sleeping);
    }
}
