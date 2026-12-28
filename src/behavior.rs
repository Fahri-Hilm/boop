//! Behavior state machine with priorities, debounce and cooldowns.

use crate::config::BehaviorConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BehaviorState {
    #[default]
    Idle,
    Typing,
    Mouse,
    Talking,
    Drowsy,
    Sleeping,
}

impl BehaviorState {
    /// Higher values win when several activities overlap.
    pub fn priority(self) -> u8 {
        match self {
            BehaviorState::Sleeping => 0,
            BehaviorState::Drowsy => 1,
            BehaviorState::Idle => 2,
            BehaviorState::Mouse => 3,
            BehaviorState::Typing => 4,
            BehaviorState::Talking => 5,
        }
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            BehaviorState::Typing | BehaviorState::Mouse | BehaviorState::Talking
        )
    }

    pub fn is_resting(self) -> bool {
        matches!(self, BehaviorState::Drowsy | BehaviorState::Sleeping)
    }

    pub fn label(self) -> &'static str {
        match self {
            BehaviorState::Idle => "Santai",
            BehaviorState::Typing => "Aktif / Mengetik",
            BehaviorState::Mouse => "Mouse",
            BehaviorState::Talking => "Berbicara",
            BehaviorState::Drowsy => "Mengantuk",
            BehaviorState::Sleeping => "Tidur",
        }
    }
}

/// Normalized activity observed since the previous update.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Activity {
    pub keyboard: bool,
    pub mouse: bool,
    pub voice: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct Channel {
    /// Start of the current burst of raw activity.
    burst_start: Option<f64>,
    last_seen: Option<f64>,
    active: bool,
    cooldown_until: f64,
}

impl Channel {
    fn update(&mut self, now: f64, seen: bool, debounce: f64, hold: f64, cooldown: f64) {
        if seen {
            if self.burst_start.is_none() {
                self.burst_start = Some(now);
            }
            self.last_seen = Some(now);
        }
        let Some(last) = self.last_seen else {
            return;
        };
        let since = now - last;

        if self.active {
            if since > hold {
                self.active = false;
                self.burst_start = None;
                self.last_seen = None;
                self.cooldown_until = now + cooldown;
            }
            return;
        }

        let Some(start) = self.burst_start else {
            return;
        };
        // Activity must persist across the debounce window before it counts.
        let confirmed = last - start >= debounce;
        let grace = (debounce * 2.0).max(0.08);
        if now < self.cooldown_until {
            if !confirmed && since > grace {
                self.burst_start = None;
                self.last_seen = None;
            }
            return;
        }
        if confirmed {
            self.active = true;
            if last < self.cooldown_until {
                self.last_seen = Some(now);
            }
        } else if since > grace {
            self.burst_start = None;
            self.last_seen = None;
        }
    }
}

#[derive(Debug, Clone)]
pub struct Behavior {
    cfg: BehaviorConfig,
    state: BehaviorState,
    entered_at: f64,
    last_activity: f64,
    typing: Channel,
    mouse: Channel,
    voice: Channel,
}

impl Behavior {
    pub fn new(cfg: BehaviorConfig, now: f64) -> Self {
        Self {
            cfg,
            state: BehaviorState::Idle,
            entered_at: now,
            last_activity: now,
            typing: Channel::default(),
            mouse: Channel::default(),
            voice: Channel::default(),
        }
    }

    pub fn set_config(&mut self, cfg: BehaviorConfig) {
        self.cfg = cfg;
    }

    pub fn state(&self) -> BehaviorState {
        self.state
    }

    pub fn time_in_state(&self, now: f64) -> f64 {
        (now - self.entered_at).max(0.0)
    }

    pub fn typing_active(&self) -> bool {
        self.typing.active
    }

    pub fn mouse_active(&self) -> bool {
        self.mouse.active
    }

    pub fn voice_active(&self) -> bool {
        self.voice.active
    }

    /// Advance the state machine. `now` is a monotonic time in seconds.
    pub fn update(&mut self, now: f64, activity: Activity) -> BehaviorState {
        let debounce = self.cfg.debounce_ms as f64 / 1000.0;
        let hold = self.cfg.hold_ms as f64 / 1000.0;
        let cooldown = self.cfg.cooldown_ms as f64 / 1000.0;

        // Keyboard presses are discrete, so they are accepted immediately.
        self.typing
            .update(now, activity.keyboard, 0.0, hold, cooldown);
        self.mouse
            .update(now, activity.mouse, debounce, hold, cooldown);
        self.voice
            .update(now, activity.voice, debounce, hold, cooldown);

        let raw = activity.keyboard || activity.mouse || activity.voice;
        if self.typing.active
            || self.mouse.active
            || self.voice.active
            || (raw && self.state.is_resting())
        {
            self.last_activity = now;
        }

        let next = self.decide(now);
        if next != self.state {
            let waking = self.state.is_resting() && !next.is_resting();
            let rising = next.priority() > self.state.priority();
            let settled = now - self.entered_at >= cooldown.min(hold);
            if waking || rising || settled {
                tracing::debug!("behavior {:?} -> {:?}", self.state, next);
                self.state = next;
                self.entered_at = now;
            }
        }
        self.state
    }

    fn decide(&self, now: f64) -> BehaviorState {
        let candidates = [
            (self.voice.active, BehaviorState::Talking),
            (self.typing.active, BehaviorState::Typing),
            (self.mouse.active, BehaviorState::Mouse),
        ];
        if let Some(best) = candidates
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, s)| *s)
            .max_by_key(|s| s.priority())
        {
            return best;
        }
        if self.cfg.sleep_enabled {
            let idle = now - self.last_activity;
            let timeout = self.cfg.idle_timeout_secs as f64;
            if idle >= timeout + self.cfg.drowsy_secs as f64 {
                return BehaviorState::Sleeping;
            }
            if idle >= timeout {
                return BehaviorState::Drowsy;
            }
        }
        BehaviorState::Idle
    }

    /// Seconds until the next time-driven transition, if one is pending.
    pub fn next_deadline(&self, now: f64) -> Option<f64> {
        let debounce = self.cfg.debounce_ms as f64 / 1000.0;
        let hold = self.cfg.hold_ms as f64 / 1000.0;
        let mut best: Option<f64> = None;
        let mut consider = |t: f64| {
            if t > now {
                best = Some(best.map_or(t, |b| b.min(t)));
            }
        };
        for ch in [&self.typing, &self.mouse, &self.voice] {
            if ch.active {
                if let Some(l) = ch.last_seen {
                    consider(l + hold + 0.001);
                }
            } else if let Some(s) = ch.burst_start {
                consider((s + debounce + 0.002).max(ch.cooldown_until));
            }
        }
        if self.cfg.sleep_enabled {
            let drowsy = self.last_activity + self.cfg.idle_timeout_secs as f64;
            consider(drowsy);
            consider(drowsy + self.cfg.drowsy_secs as f64);
        }
        best.map(|t| t - now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> BehaviorConfig {
        BehaviorConfig {
            idle_timeout_secs: 10.0,
            drowsy_secs: 5.0,
            debounce_ms: 50,
            hold_ms: 500,
            cooldown_ms: 200,
            sleep_enabled: true,
        }
    }

    fn kb() -> Activity {
        Activity {
            keyboard: true,
            ..Default::default()
        }
    }
    fn ms() -> Activity {
        Activity {
            mouse: true,
            ..Default::default()
        }
    }
    fn vc() -> Activity {
        Activity {
            voice: true,
            ..Default::default()
        }
    }

    fn run(b: &mut Behavior, from: f64, to: f64, a: Activity) -> BehaviorState {
        let mut t = from;
        while t < to {
            b.update(t, a);
            t += 0.01;
        }
        b.update(to, a)
    }

    #[test]
    fn starts_idle_and_types() {
        let mut b = Behavior::new(cfg(), 0.0);
        assert_eq!(b.update(0.1, Activity::default()), BehaviorState::Idle);
        assert_eq!(b.update(0.2, kb()), BehaviorState::Typing);
        assert_eq!(b.update(0.5, Activity::default()), BehaviorState::Typing);
        assert_eq!(
            run(&mut b, 0.5, 1.0, Activity::default()),
            BehaviorState::Idle
        );
    }

    #[test]
    fn debounce_filters_brief_mouse_blips() {
        let mut b = Behavior::new(cfg(), 0.0);
        assert_eq!(b.update(1.0, ms()), BehaviorState::Idle);
        assert_eq!(b.update(1.2, Activity::default()), BehaviorState::Idle);
        assert_eq!(run(&mut b, 2.0, 2.1, ms()), BehaviorState::Mouse);
    }

    #[test]
    fn priority_prefers_talking_then_typing() {
        let mut b = Behavior::new(cfg(), 0.0);
        let both = Activity {
            keyboard: true,
            mouse: true,
            voice: false,
        };
        assert_eq!(run(&mut b, 0.0, 0.2, both), BehaviorState::Typing);
        let all = Activity {
            voice: true,
            ..both
        };
        assert_eq!(run(&mut b, 0.2, 0.4, all), BehaviorState::Talking);
        assert!(BehaviorState::Talking.priority() > BehaviorState::Typing.priority());
        assert!(BehaviorState::Typing.priority() > BehaviorState::Mouse.priority());
    }

    #[test]
    fn cooldown_delays_reentry() {
        let mut b = Behavior::new(cfg(), 0.0);
        b.update(0.0, kb());
        b.update(0.6, Activity::default());
        assert_eq!(b.state(), BehaviorState::Idle);
        assert_eq!(b.update(0.65, kb()), BehaviorState::Idle);
        assert_eq!(run(&mut b, 0.65, 0.9, kb()), BehaviorState::Typing);
    }

    #[test]
    fn drowsy_then_sleep_then_wake_on_input() {
        let mut b = Behavior::new(cfg(), 0.0);
        assert_eq!(b.update(9.9, Activity::default()), BehaviorState::Idle);
        assert_eq!(b.update(10.0, Activity::default()), BehaviorState::Drowsy);
        assert_eq!(b.update(15.0, Activity::default()), BehaviorState::Sleeping);
        assert_eq!(b.update(20.0, kb()), BehaviorState::Typing);
    }

    #[test]
    fn voice_wakes_from_sleep() {
        let mut b = Behavior::new(cfg(), 0.0);
        assert_eq!(b.update(30.0, Activity::default()), BehaviorState::Sleeping);
        assert_eq!(run(&mut b, 30.0, 30.2, vc()), BehaviorState::Talking);
    }

    #[test]
    fn sleep_can_be_disabled() {
        let mut c = cfg();
        c.sleep_enabled = false;
        let mut b = Behavior::new(c, 0.0);
        assert_eq!(b.update(1000.0, Activity::default()), BehaviorState::Idle);
    }

    #[test]
    fn deadline_points_to_drowsy() {
        let b = Behavior::new(cfg(), 0.0);
        assert!((b.next_deadline(4.0).unwrap() - 6.0).abs() < 1e-9);
    }
}
