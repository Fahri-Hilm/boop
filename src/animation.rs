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
    Left,
    Right,
    Focus,
}

/// What the character is using on the desk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropMode {
    #[default]
    Keyboard,
    Driving,
    Gamepad,
    /// Switch to the gamepad while one is in use.
    Auto,
}

/// Driving and gamepad modes are still in development and stay locked until this is enabled.
pub const EXTRA_MODES_ENABLED: bool = false;

impl PropMode {
    pub const ALL: [PropMode; 4] = [PropMode::Keyboard, PropMode::Driving, PropMode::Gamepad, PropMode::Auto];

    pub fn is_locked(self) -> bool {
        !EXTRA_MODES_ENABLED && self != PropMode::Keyboard
    }

    pub fn next(self) -> Self {
        if !EXTRA_MODES_ENABLED {
            return PropMode::Keyboard;
        }
        match self {
            PropMode::Keyboard | PropMode::Auto => PropMode::Driving,
            PropMode::Driving => PropMode::Gamepad,
            PropMode::Gamepad => PropMode::Keyboard,
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        let s = lang.strings();
        match self {
            PropMode::Keyboard => s.prop_keyboard,
            PropMode::Driving => s.prop_driving,
            PropMode::Gamepad => s.prop_gamepad,
            PropMode::Auto => s.prop_auto,
        }
    }
}

pub const TRANSITION_STEPS: u8 = 24;
const TRANSITION_TIME: f32 = 0.6;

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
    pub yawn: bool,
    pub sweat: bool,
    /// Horizontal body offset.
    pub sway: i16,
    pub prop: PropMode,
    /// Previous prop while a transition plays.
    pub prev_prop: PropMode,
    /// 0 when idle, otherwise 1..=TRANSITION_STEPS.
    pub transition: u8,
    /// Steering wheel angle in degrees.
    pub steer: i8,
    pub stick_x: i8,
    pub stick_y: i8,
    pub pad_lit: bool,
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
    pub intense: bool,
    pub idle_animations: bool,
    pub prop: PropMode,
    pub transitions: bool,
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
            intense: true,
            idle_animations: true,
            prop: PropMode::Keyboard,
            transitions: true,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct AnimationInput {
    pub key_events: u32,
    /// Portion of `key_events` caused by keyboard auto-repeat.
    pub key_repeats: u32,
    pub mouse_dx: f32,
    pub mouse_dy: f32,
    pub mouth: u8,
    pub woke: bool,
    pub pressed: u8,
    pub held: u8,
    /// Raw key and button state used for steering, independent of finger animation.
    pub steer_keys: u8,
    /// Raw newly pressed buttons, independent of finger animation.
    pub raw_pressed: u8,
    pub pad: crate::gamepad::PadInput,
}

impl AnimationInput {
    fn key_presses(&self) -> u32 {
        self.key_events.saturating_sub(self.key_repeats)
    }

    fn any_pressed(&self) -> u8 {
        self.pressed | self.raw_pressed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Idle {
    Yawn,
    Stretch,
    LookLeft,
    LookRight,
}

impl Idle {
    fn duration(self) -> f32 {
        match self {
            Idle::Yawn => 2.2,
            Idle::Stretch => 1.8,
            Idle::LookLeft | Idle::LookRight => 1.6,
        }
    }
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
    heat: f32,
    focused: bool,
    idle_in: f32,
    idle: Option<(Idle, f32)>,
    prop: PropMode,
    prev_prop: PropMode,
    transition: f32,
    pad_recent: f32,
    steer: f32,
    stick: (f32, f32),
    pad_flash: f32,
    prop_moving: bool,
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
            heat: 0.0,
            focused: false,
            idle_in: 12.0,
            idle: None,
            prop: if settings.prop == PropMode::Auto { PropMode::Keyboard } else { settings.prop },
            prev_prop: PropMode::Keyboard,
            transition: 0.0,
            pad_recent: 0.0,
            steer: 0.0,
            stick: (0.0, 0.0),
            pad_flash: 0.0,
            prop_moving: false,
            pose: Pose {
                prop: if settings.prop == PropMode::Auto { PropMode::Keyboard } else { settings.prop },
                ..Pose::default()
            },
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
            || (self.settings.click_effects && self.glow.iter().any(|&g| g > 0.0 && (g - GLOW_HOLD).abs() > f32::EPSILON))
            || self.mouse_idle < 1.2 && (self.mouse_target != (0.0, 0.0) || self.mouse_pos != (0.0, 0.0))
            || (self.mouse_pos.0 - self.mouse_target.0).abs() > 0.5
            || (self.mouse_pos.1 - self.mouse_target.1).abs() > 0.5
            || self.transition > 0.0
            || matches!(self.idle, Some((Idle::Stretch, _)))
            || self.prop_moving
            || self.pad_flash > 0.0
            || matches!(self.settings.mode, AnimationOverride::TalkDemo | AnimationOverride::TypingDemo)
    }

    fn update_prop(&mut self, dt: f32, input: &AnimationInput, sleeping: bool) {
        let s = self.settings;
        let pad = input.pad;
        if pad.active() {
            self.pad_recent = 8.0;
        } else if input.key_events > 0 || input.any_pressed() != 0 || input.mouse_dx.abs() + input.mouse_dy.abs() > 20.0 {
            self.pad_recent = 0.0;
        } else {
            self.pad_recent = (self.pad_recent - dt).max(0.0);
        }
        let want = match s.prop {
            PropMode::Auto if self.pad_recent > 0.0 && pad.connected => PropMode::Gamepad,
            PropMode::Auto => PropMode::Keyboard,
            p => p,
        };
        if want != self.prop {
            self.prev_prop = self.prop;
            self.prop = want;
            self.transition = if s.transitions { TRANSITION_TIME } else { 0.0 };
        } else if self.transition > 0.0 {
            self.transition = (self.transition - dt * s.speed.max(0.1)).max(0.0);
        }

        if !matches!(self.prop, PropMode::Driving | PropMode::Gamepad) {
            self.prop_moving = false;
            self.steer = 0.0;
            self.stick = (0.0, 0.0);
            self.pad_flash = 0.0;
            return;
        }
        let follow = 1.0 - (-dt * 10.0).exp();
        let mut target = 0.0;
        let mut stick = (0.0, 0.0);
        if !sleeping {
            let keys = input.steer_keys | input.held;
            let k = (keys & Button::D.bit() != 0) as i32 - (keys & Button::A.bit() != 0) as i32;
            let v = (keys & Button::S.bit() != 0) as i32 - (keys & Button::W.bit() != 0) as i32;
            target = if pad.x != 0.0 { pad.x } else { k as f32 };
            stick = if pad.x != 0.0 || pad.y != 0.0 {
                (pad.x, pad.y)
            } else if pad.rx != 0.0 || pad.ry != 0.0 {
                (pad.rx, pad.ry)
            } else {
                (k as f32, v as f32)
            };
        }
        self.prop_moving = false;
        if self.prop == PropMode::Driving {
            // The character faces the viewer, so turning right rotates the wheel counterclockwise on screen.
            let goal = -target * 25.0;
            self.steer += (goal - self.steer) * follow;
            if (goal - self.steer).abs() < 0.4 {
                self.steer = goal;
            }
            self.prop_moving = self.steer != goal;
        } else {
            self.steer = 0.0;
        }
        if self.prop == PropMode::Gamepad {
            self.stick.0 += (stick.0 - self.stick.0) * follow;
            self.stick.1 += (stick.1 - self.stick.1) * follow;
            if (stick.0 - self.stick.0).abs() < 0.05 {
                self.stick.0 = stick.0;
            }
            if (stick.1 - self.stick.1).abs() < 0.05 {
                self.stick.1 = stick.1;
            }
            self.prop_moving = self.stick != stick;
            let pressed = pad.presses > 0 || input.any_pressed() != 0 || input.key_presses() > 0;
            self.pad_flash = if pressed && !sleeping { 0.15 } else { (self.pad_flash - dt).max(0.0) };
        } else {
            self.stick = (0.0, 0.0);
            self.pad_flash = 0.0;
        }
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
        if self.mouse_pos != self.mouse_target {
            let follow = 1.0 - (-dt * 18.0 * speed).exp();
            self.mouse_pos.0 += (self.mouse_target.0 - self.mouse_pos.0) * follow;
            self.mouse_pos.1 += (self.mouse_target.1 - self.mouse_pos.1) * follow;
            if (self.mouse_pos.0 - self.mouse_target.0).abs() < 0.25 {
                self.mouse_pos.0 = self.mouse_target.0;
            }
            if (self.mouse_pos.1 - self.mouse_target.1).abs() < 0.25 {
                self.mouse_pos.1 = self.mouse_target.1;
            }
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

        let mut breath = if s.breathing {
            let (period, amp) = if sleeping { (5.0, 7.0) } else { (3.6, 5.0) };
            let phase = self.time / period * std::f32::consts::TAU;
            (phase.sin() * amp).round() as i16
        } else {
            0
        };

        let auto = mode == AnimationOverride::Auto && !sleeping;
        self.update_prop(dt, &input, sleeping);

        // Intense gameplay: a decaying count of recent presses.
        let clicks = (input.any_pressed() & Button::MOUSE_MASK).count_ones();
        let actions = input.key_presses().min(4) + clicks + input.pad.presses.min(4);
        if self.heat > 0.0 {
            self.heat = (self.heat * (-dt / 1.6).exp() + actions as f32).min(30.0);
        } else {
            self.heat = (actions as f32).min(30.0);
        }
        if !s.intense || !auto {
            self.focused = false;
        } else if self.heat > 11.0 {
            self.focused = true;
        } else if self.heat < 5.0 {
            self.focused = false;
        }
        let mut sweat = false;
        let mut sway = 0i16;
        if self.focused {
            if eyes == Eyes::Open {
                eyes = Eyes::Focus;
            }
            sweat = self.heat > 16.0 || (self.pose.sweat && self.heat > 9.0);
        }

        // Random idle animations.
        let quiet = auto && state == State::Idle && actions == 0 && input.key_events == 0
            && input.held == 0 && input.steer_keys == 0 && input.any_pressed() == 0 && input.mouth == 0
            && input.mouse_dx == 0.0 && input.mouse_dy == 0.0 && !input.pad.active() && !self.focused;
        let mut yawn = false;
        if !s.idle_animations || !quiet {
            if self.idle.take().is_some() || !quiet {
                self.idle_in = self.idle_in.max(8.0);
            }
        } else if let Some((kind, t)) = self.idle {
            let t = t + dt * speed;
            let len = kind.duration();
            if t >= len {
                self.idle = None;
                self.idle_in = 10.0 + self.rand() * 14.0;
            } else {
                self.idle = Some((kind, t));
                let p = t / len;
                match kind {
                    Idle::Yawn => {
                        if (0.12..0.85).contains(&p) {
                            yawn = true;
                            eyes = if (0.25..0.75).contains(&p) { Eyes::Closed } else { Eyes::Half };
                        } else {
                            eyes = Eyes::Half;
                        }
                    }
                    Idle::Stretch => {
                        let lift = (p * std::f32::consts::PI).sin();
                        breath -= (lift * 16.0).round() as i16;
                        sway = ((p * std::f32::consts::TAU).sin() * 6.0 * lift).round() as i16;
                        eyes = if lift > 0.4 { Eyes::Closed } else { Eyes::Half };
                    }
                    Idle::LookLeft => eyes = Eyes::Left,
                    Idle::LookRight => eyes = Eyes::Right,
                }
            }
        } else {
            self.idle_in -= dt;
            if self.idle_in <= 0.0 {
                let kind = match (self.rand() * 4.0) as u32 {
                    0 => Idle::Yawn,
                    1 => Idle::Stretch,
                    2 => Idle::LookLeft,
                    _ => Idle::LookRight,
                };
                self.idle = Some((kind, 0.0));
            }
        }

        if self.prop == PropMode::Driving {
            sway += (self.steer * 0.2).round() as i16;
        }
        let transition = if self.transition > 0.0 {
            (((1.0 - self.transition / TRANSITION_TIME) * TRANSITION_STEPS as f32) as u8 + 1).min(TRANSITION_STEPS)
        } else {
            0
        };
        let extra = Pose {
            yawn,
            sweat,
            sway,
            prop: self.prop,
            prev_prop: self.prev_prop,
            transition,
            steer: self.steer.round() as i8,
            // Sticks are mirrored because the pad faces the character.
            stick_x: (-self.stick.0 * 8.0).round() as i8,
            stick_y: (-self.stick.1 * 8.0).round() as i8,
            pad_lit: self.pad_flash > 0.0 || (self.prop == PropMode::Gamepad && input.pad.buttons_held && !sleeping),
            ..Pose::default()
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
                ..extra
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
                ..extra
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
    fn rapid_input_triggers_focus() {
        let mut a = anim();
        let mut focused = false;
        let mut sweaty = false;
        for i in 0..120 {
            let k = if i % 3 == 0 { 1 } else { 0 };
            let p = a.update(0.016, State::Typing, AnimationInput { key_events: k, ..Default::default() });
            focused |= p.eyes == Eyes::Focus;
            sweaty |= p.sweat;
        }
        assert!(focused && sweaty);
        for _ in 0..400 {
            a.update(0.016, State::Idle, AnimationInput::default());
        }
        assert_ne!(a.pose().eyes, Eyes::Focus);
        assert!(!a.pose().sweat);
    }

    #[test]
    fn idle_animations_play_and_stop_on_input() {
        let mut a = anim();
        let mut seen = false;
        for _ in 0..3000 {
            let p = a.update(0.05, State::Idle, AnimationInput::default());
            if p.yawn || matches!(p.eyes, Eyes::Left | Eyes::Right) || p.sway != 0 {
                seen = true;
                break;
            }
        }
        assert!(seen);
        let p = a.update(0.016, State::Typing, AnimationInput { key_events: 1, ..Default::default() });
        assert!(!p.yawn && p.sway == 0 && !matches!(p.eyes, Eyes::Left | Eyes::Right));
    }

    #[test]
    fn prop_transition_and_steering() {
        let mut a = anim();
        a.set_settings(AnimationSettings { prop: PropMode::Driving, ..Default::default() });
        let p = a.update(0.016, State::Idle, AnimationInput::default());
        assert_eq!(p.prop, PropMode::Driving);
        assert_eq!(p.prev_prop, PropMode::Keyboard);
        assert!(p.transition > 0);
        for _ in 0..120 {
            a.update(0.016, State::Typing, AnimationInput { steer_keys: Button::D.bit(), ..Default::default() });
        }
        assert_eq!(a.pose().transition, 0);
        assert_eq!(a.pose().steer, -25);
        assert!(!a.is_busy());
    }

    #[test]
    fn auto_mode_follows_gamepad() {
        let mut a = Animator::new(AnimationSettings { prop: PropMode::Auto, ..Default::default() }, 3);
        let pad = crate::gamepad::PadInput { connected: true, x: 1.0, presses: 1, buttons_held: true, ..Default::default() };
        let p = a.update(0.016, State::Idle, AnimationInput { pad, ..Default::default() });
        assert_eq!(p.prop, PropMode::Gamepad);
        assert!(p.pad_lit);
        let idle_pad = crate::gamepad::PadInput { connected: true, ..Default::default() };
        let p = a.update(0.016, State::Typing, AnimationInput { key_events: 1, pad: idle_pad, ..Default::default() });
        assert_eq!(p.prop, PropMode::Keyboard);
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
