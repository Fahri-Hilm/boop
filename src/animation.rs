//! Animation engine: turns behavior and activity into a visual frame.

use crate::behavior::BehaviorState;
use crate::config::{CharacterConfig, DEFAULT_SIZE};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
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

    pub fn label(self) -> &'static str {
        match self {
            AnimationOverride::Auto => "Otomatis",
            AnimationOverride::Sleep => "Tidur",
            AnimationOverride::TalkDemo => "Demo bicara",
            AnimationOverride::TypingDemo => "Demo mengetik",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Eyes {
    #[default]
    Open,
    Half,
    Closed,
}

/// Everything the renderer needs. Equal frames produce identical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct VisualState {
    pub sleeping: bool,
    pub eyes: Eyes,
    pub mouth: u8,
    pub body_dy: i32,
    pub key_pressed: bool,
    pub mouse_dx: i32,
    pub mouse_dy: i32,
    pub mic_indicator: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct AnimationInput {
    pub behavior: BehaviorState,
    pub key_presses: u32,
    pub mouse_dx: i32,
    pub mouse_dy: i32,
    pub mouth: u8,
    pub mic_indicator: bool,
}

/// Small deterministic PRNG for blink timing.
#[derive(Debug, Clone)]
struct Rng(u64);

impl Rng {
    fn next_f32(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 40) as f32) / ((1u64 << 24) as f32)
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

const BLINK_HALF: f64 = 0.05;
const BLINK_CLOSED: f64 = 0.08;

#[derive(Debug, Clone)]
pub struct Animator {
    cfg: CharacterConfig,
    base_mouse_range: f32,
    mode: AnimationOverride,
    rng: Rng,
    clock: f64,
    breath_phase: f32,
    next_blink: f64,
    blink_start: Option<f64>,
    key_pressed: bool,
    last_key: f64,
    key_flip_at: f64,
    mouse_x: f32,
    mouse_y: f32,
    target_x: f32,
    target_y: f32,
    last_mouse: f64,
    demo_key_at: f64,
    mouth_test_until: f64,
    state: VisualState,
}

impl Animator {
    pub fn new(cfg: CharacterConfig, mouse_range: f32, seed: u64) -> Self {
        let mut rng = Rng(seed | 1);
        let next_blink = rng.range(1.5, 4.0) as f64;
        Self {
            cfg,
            base_mouse_range: mouse_range,
            mode: AnimationOverride::Auto,
            rng,
            clock: 0.0,
            breath_phase: 0.0,
            next_blink,
            blink_start: None,
            key_pressed: false,
            last_key: -10.0,
            key_flip_at: -10.0,
            mouse_x: 0.0,
            mouse_y: 0.0,
            target_x: 0.0,
            target_y: 0.0,
            last_mouse: -10.0,
            demo_key_at: 0.0,
            mouth_test_until: -1.0,
            state: VisualState::default(),
        }
    }

    pub fn set_config(&mut self, cfg: CharacterConfig) {
        self.cfg = cfg;
    }

    pub fn mode(&self) -> AnimationOverride {
        self.mode
    }

    pub fn set_mode(&mut self, mode: AnimationOverride) {
        self.mode = mode;
        self.key_pressed = false;
        self.demo_key_at = self.clock;
    }

    pub fn cycle_mode(&mut self) -> AnimationOverride {
        self.set_mode(self.mode.next());
        self.mode
    }

    /// Run a short mouth preview on the character.
    pub fn start_mouth_test(&mut self, secs: f64) {
        self.mouth_test_until = self.clock + secs;
    }

    pub fn mouth_test_active(&self) -> bool {
        self.clock < self.mouth_test_until
    }

    /// Maximum mouse offset in rendered pixels. `mouse_range` is defined for the
    /// default character size and scales with the rendered size.
    pub fn mouse_range_px(&self) -> f32 {
        let size = self.cfg.rendered_size() as f32;
        let r = self.base_mouse_range * self.cfg.mouse_range_scale * size / DEFAULT_SIZE as f32;
        r.clamp(0.0, size * 0.2)
    }

    pub fn state(&self) -> VisualState {
        self.state
    }

    pub fn update(&mut self, dt: f32, input: AnimationInput) -> VisualState {
        let dt = dt.clamp(0.0, 1.0);
        let speed = self.cfg.animation_speed;
        self.clock += dt as f64;
        let now = self.clock;

        let sleeping = match self.mode {
            AnimationOverride::Sleep => true,
            AnimationOverride::Auto => {
                input.behavior == BehaviorState::Sleeping && !self.mouth_test_active()
            }
            _ => false,
        };
        let drowsy =
            self.mode == AnimationOverride::Auto && input.behavior == BehaviorState::Drowsy;

        // Breathing.
        let period = if sleeping {
            5.0
        } else if drowsy {
            4.5
        } else {
            3.4
        };
        self.breath_phase = (self.breath_phase + dt * speed / period).fract();
        let size = self.cfg.rendered_size() as f32;
        let body_dy = if self.cfg.breathing {
            let amp = (size * 0.008).max(1.0) * if sleeping { 1.3 } else { 1.0 };
            let wave = (self.breath_phase * std::f32::consts::TAU).sin();
            (wave * amp).round() as i32
        } else {
            0
        };

        let eyes = self.update_eyes(drowsy, speed);

        // Keyboard hand.
        let mut presses = input.key_presses;
        if self.mode == AnimationOverride::TypingDemo {
            presses = 0;
            if now >= self.demo_key_at {
                presses = 1;
                self.demo_key_at = now + (self.rng.range(0.07, 0.22) / speed) as f64;
            }
        }
        let press_len = self.cfg.key_press_ms as f64 / 1000.0 / speed as f64;
        if presses > 0 {
            if now - self.key_flip_at >= press_len * 0.35 || !self.key_pressed {
                self.key_pressed = !self.key_pressed;
                self.key_flip_at = now;
            }
            self.last_key = now;
        } else if self.key_pressed && now - self.last_key >= press_len {
            self.key_pressed = false;
        }

        // Mouse hand.
        let range = self.mouse_range_px();
        if input.mouse_dx != 0 || input.mouse_dy != 0 {
            let gain = 0.12 * self.cfg.mouse_sensitivity * (size / DEFAULT_SIZE as f32);
            self.target_x = (self.target_x + input.mouse_dx as f32 * gain).clamp(-range, range);
            self.target_y = (self.target_y + input.mouse_dy as f32 * gain).clamp(-range, range);
            self.last_mouse = now;
        } else if now - self.last_mouse > 0.6 {
            let k = 1.0 - (-dt * 3.0 * speed).exp();
            self.target_x -= self.target_x * k;
            self.target_y -= self.target_y * k;
            if self.target_x.abs() < 0.05 {
                self.target_x = 0.0;
            }
            if self.target_y.abs() < 0.05 {
                self.target_y = 0.0;
            }
        }
        self.target_x = self.target_x.clamp(-range, range);
        self.target_y = self.target_y.clamp(-range, range);
        let follow = 1.0 - (-dt * 18.0 * speed).exp();
        self.mouse_x += (self.target_x - self.mouse_x) * follow;
        self.mouse_y += (self.target_y - self.mouse_y) * follow;

        let mouth = if self.mode == AnimationOverride::TalkDemo || self.mouth_test_active() {
            demo_mouth(now * speed as f64)
        } else {
            input.mouth.min(3)
        };

        self.state = if sleeping {
            VisualState {
                sleeping: true,
                eyes: Eyes::Closed,
                mouth: 0,
                body_dy,
                key_pressed: false,
                mouse_dx: self.mouse_x.round() as i32,
                mouse_dy: self.mouse_y.round() as i32,
                mic_indicator: input.mic_indicator,
            }
        } else {
            VisualState {
                sleeping: false,
                eyes,
                mouth,
                body_dy,
                key_pressed: self.key_pressed,
                mouse_dx: self.mouse_x.round() as i32,
                mouse_dy: self.mouse_y.round() as i32,
                mic_indicator: input.mic_indicator,
            }
        };
        self.state
    }

    fn update_eyes(&mut self, drowsy: bool, speed: f32) -> Eyes {
        let rest = if drowsy { Eyes::Half } else { Eyes::Open };
        if !self.cfg.blinking {
            self.blink_start = None;
            return rest;
        }
        let now = self.clock;
        let scale = (if drowsy { 2.5 } else { 1.0 }) / speed as f64;
        if self.blink_start.is_none() && now >= self.next_blink {
            self.blink_start = Some(now);
        }
        let Some(start) = self.blink_start else {
            return rest;
        };
        let t = (now - start) / scale;
        if t < BLINK_HALF {
            Eyes::Half
        } else if t < BLINK_HALF + BLINK_CLOSED {
            Eyes::Closed
        } else if t < 2.0 * BLINK_HALF + BLINK_CLOSED {
            Eyes::Half
        } else {
            self.blink_start = None;
            // Occasional double blink.
            let gap = if self.rng.next_f32() < 0.15 {
                0.25
            } else {
                self.rng.range(2.5, 6.0)
            };
            self.next_blink = now + (gap / speed) as f64;
            rest
        }
    }

    /// Whether the animation currently needs smooth, high-rate updates.
    pub fn is_busy(&self) -> bool {
        matches!(
            self.mode,
            AnimationOverride::TalkDemo | AnimationOverride::TypingDemo
        ) || self.mouth_test_active()
            || self.blink_start.is_some()
            || self.key_pressed
            || (self.target_x - self.mouse_x).abs() > 0.25
            || (self.target_y - self.mouse_y).abs() > 0.25
            || (self.clock - self.last_mouse > 0.6
                && (self.target_x != 0.0 || self.target_y != 0.0))
    }

    /// Seconds until the next scheduled animation event while idle.
    pub fn next_event(&self) -> f64 {
        let mut t = f64::INFINITY;
        if self.cfg.blinking && self.blink_start.is_none() {
            t = t.min((self.next_blink - self.clock).max(0.0));
        }
        if self.target_x != 0.0 || self.target_y != 0.0 {
            let ret = self.last_mouse + 0.6 - self.clock;
            if ret > 0.0 {
                t = t.min(ret + 0.01);
            }
        }
        t
    }
}

/// Synthetic speech-like mouth pattern used by the talk demo and mouth test.
pub fn demo_mouth(t: f64) -> u8 {
    let phrase = (t * 0.9).sin();
    if phrase < -0.6 {
        return 0;
    }
    let v = ((t * 11.0).sin() * 0.5 + (t * 7.3).sin() * 0.35 + (t * 17.1).sin() * 0.15) * 0.5 + 0.5;
    match v {
        v if v < 0.3 => 0,
        v if v < 0.5 => 1,
        v if v < 0.7 => 2,
        _ => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anim() -> Animator {
        Animator::new(CharacterConfig::default(), 24.0, 42)
    }

    #[test]
    fn override_cycles_in_order() {
        let mut a = anim();
        assert_eq!(a.cycle_mode(), AnimationOverride::Sleep);
        assert_eq!(a.cycle_mode(), AnimationOverride::TalkDemo);
        assert_eq!(a.cycle_mode(), AnimationOverride::TypingDemo);
        assert_eq!(a.cycle_mode(), AnimationOverride::Auto);
    }

    #[test]
    fn keyboard_hand_alternates_and_releases() {
        let mut a = anim();
        let key = AnimationInput {
            key_presses: 1,
            ..Default::default()
        };
        assert!(a.update(0.016, key).key_pressed);
        assert!(!a.update(0.1, key).key_pressed);
        assert!(a.update(0.1, key).key_pressed);
        assert!(!a.update(0.5, AnimationInput::default()).key_pressed);
    }

    #[test]
    fn mouse_follows_direction_within_range() {
        let mut a = anim();
        let mv = AnimationInput {
            mouse_dx: 5000,
            mouse_dy: -5000,
            ..Default::default()
        };
        let mut s = a.update(0.016, mv);
        for _ in 0..20 {
            s = a.update(0.016, AnimationInput::default());
        }
        assert_eq!(s.mouse_dx, 24);
        assert_eq!(s.mouse_dy, -24);
        for _ in 0..300 {
            s = a.update(0.016, AnimationInput::default());
        }
        assert_eq!((s.mouse_dx, s.mouse_dy), (0, 0));
    }

    #[test]
    fn blinks_and_breathes() {
        let mut a = anim();
        let mut closed = false;
        let mut offsets = std::collections::HashSet::new();
        for _ in 0..600 {
            let s = a.update(1.0 / 60.0, AnimationInput::default());
            closed |= s.eyes == Eyes::Closed;
            offsets.insert(s.body_dy);
        }
        assert!(closed);
        assert!(offsets.len() > 1);
    }

    #[test]
    fn sleep_and_demo_modes() {
        let mut a = anim();
        let s = a.update(
            0.016,
            AnimationInput {
                behavior: BehaviorState::Sleeping,
                mouth: 3,
                ..Default::default()
            },
        );
        assert!(s.sleeping);
        assert_eq!(s.mouth, 0);

        a.set_mode(AnimationOverride::TalkDemo);
        let mut opened = false;
        for _ in 0..120 {
            opened |= a.update(0.016, AnimationInput::default()).mouth > 0;
        }
        assert!(opened);

        a.set_mode(AnimationOverride::TypingDemo);
        let mut pressed = false;
        for _ in 0..120 {
            pressed |= a.update(0.016, AnimationInput::default()).key_pressed;
        }
        assert!(pressed);
    }

    #[test]
    fn mouth_follows_input() {
        let mut a = anim();
        let s = a.update(
            0.016,
            AnimationInput {
                mouth: 2,
                ..Default::default()
            },
        );
        assert_eq!(s.mouth, 2);
    }
}
