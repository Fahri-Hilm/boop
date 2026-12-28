//! Behavior state machine with priorities, debounce and cooldowns.

use crate::i18n::Language;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum State {
    Idle,
    Typing,
    Mouse,
    Talking,
    Drowsy,
    Sleeping,
}

impl State {
    /// Higher priority wins when several activities overlap.
    pub fn priority(self) -> u8 {
        match self {
            State::Talking => 5,
            State::Typing => 4,
            State::Mouse => 3,
            State::Idle => 2,
            State::Drowsy => 1,
            State::Sleeping => 0,
        }
    }

    pub fn label(self, lang: Language) -> &'static str {
        let s = lang.strings();
        match self {
            State::Idle => s.state_idle,
            State::Typing => s.state_typing,
            State::Mouse => s.state_mouse,
            State::Talking => s.state_talking,
            State::Drowsy => s.state_drowsy,
            State::Sleeping => s.state_sleeping,
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, State::Typing | State::Mouse | State::Talking)
    }

    fn index(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BehaviorSettings {
    pub sleep_enabled: bool,
    pub idle_timeout: f32,
    pub drowsy_duration: f32,
    /// How long voice must persist before entering Talking.
    pub voice_debounce: f32,
    /// How long mouse movement must persist before entering Mouse.
    pub mouse_debounce: f32,
    /// Minimum time an active state is held.
    pub min_hold: f32,
    /// Grace period after activity stops before leaving the state.
    pub release: f32,
    /// Cooldown before a lower-priority state may take over from a just-left state.
    pub cooldown: f32,
}

impl Default for BehaviorSettings {
    fn default() -> Self {
        Self {
            sleep_enabled: true,
            idle_timeout: 60.0,
            drowsy_duration: 15.0,
            voice_debounce: 0.08,
            mouse_debounce: 0.06,
            min_hold: 0.35,
            release: 0.6,
            cooldown: 0.25,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Signals {
    pub keyboard: bool,
    pub mouse: bool,
    pub voice: bool,
}

#[derive(Debug, Clone, Copy)]
struct Channel {
    /// Time covered by the current burst of activity.
    sustained: f32,
    in_burst: bool,
    /// Time since last raw activity.
    since: f32,
    active: bool,
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            sustained: 0.0,
            in_burst: false,
            since: f32::INFINITY,
            active: false,
        }
    }
}

impl Channel {
    fn update(&mut self, raw: bool, dt: f32, debounce: f32, release: f32) {
        if raw {
            if self.in_burst {
                self.sustained += dt;
            } else {
                self.in_burst = true;
                self.sustained = 0.0;
            }
            self.since = 0.0;
            if self.sustained >= debounce {
                self.active = true;
            }
        } else {
            self.since += dt;
            // Brief gaps do not reset the debounce accumulator.
            if self.since > 0.05f32.max(dt * 1.5) {
                self.in_burst = false;
                self.sustained = 0.0;
            } else if self.in_burst {
                self.sustained += dt;
            }
            if self.active && self.since >= release {
                self.active = false;
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Behavior {
    settings: BehaviorSettings,
    state: State,
    time_in_state: f32,
    idle_time: f32,
    keyboard: Channel,
    mouse: Channel,
    voice: Channel,
    cooldowns: [f32; 6],
    woke: bool,
}

impl Behavior {
    pub fn new(settings: BehaviorSettings) -> Self {
        Self {
            settings,
            state: State::Idle,
            time_in_state: 0.0,
            idle_time: 0.0,
            keyboard: Channel::default(),
            mouse: Channel::default(),
            voice: Channel::default(),
            cooldowns: [0.0; 6],
            woke: false,
        }
    }

    pub fn set_settings(&mut self, settings: BehaviorSettings) {
        self.settings = settings;
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// Returns true once after waking from sleep or drowsiness.
    pub fn take_woke(&mut self) -> bool {
        std::mem::take(&mut self.woke)
    }

    pub fn keyboard_active(&self) -> bool {
        self.keyboard.active
    }

    pub fn mouse_active(&self) -> bool {
        self.mouse.active
    }

    pub fn voice_active(&self) -> bool {
        self.voice.active
    }

    fn enter(&mut self, next: State) {
        if next == self.state {
            return;
        }
        if matches!(self.state, State::Sleeping | State::Drowsy) && next.priority() >= State::Idle.priority() {
            self.woke = true;
        }
        if self.state.is_active() {
            self.cooldowns[self.state.index()] = self.settings.cooldown;
        }
        tracing::debug!("behavior {:?} -> {:?}", self.state, next);
        self.state = next;
        self.time_in_state = 0.0;
    }

    /// Wake immediately on a discrete action such as a mouse click.
    pub fn wake(&mut self) {
        self.idle_time = 0.0;
        if matches!(self.state, State::Sleeping | State::Drowsy) {
            self.enter(State::Idle);
        }
    }

    pub fn update(&mut self, dt: f32, signals: Signals) -> State {
        let dt = dt.max(0.0);
        let s = self.settings;
        self.time_in_state += dt;
        for c in &mut self.cooldowns {
            *c = (*c - dt).max(0.0);
        }

        // A key press is discrete, so it is accepted immediately.
        self.keyboard.update(signals.keyboard, dt, 0.0, s.release);
        self.mouse.update(signals.mouse, dt, s.mouse_debounce, s.release);
        self.voice.update(signals.voice, dt, s.voice_debounce, s.release);

        let any_raw = signals.keyboard || signals.mouse || signals.voice;
        let any_active = self.keyboard.active || self.mouse.active || self.voice.active;
        if any_active || (any_raw && !matches!(self.state, State::Sleeping)) {
            self.idle_time = 0.0;
        } else {
            self.idle_time += dt;
        }

        let mut desired = State::Idle;
        for (state, on) in [
            (State::Talking, self.voice.active),
            (State::Typing, self.keyboard.active),
            (State::Mouse, self.mouse.active),
        ] {
            if on && state.priority() > desired.priority() {
                desired = state;
            }
        }

        if desired == State::Idle && s.sleep_enabled {
            if self.idle_time >= s.idle_timeout + s.drowsy_duration {
                desired = State::Sleeping;
            } else if self.idle_time >= s.idle_timeout {
                desired = State::Drowsy;
            }
        }

        if desired == self.state {
            return self.state;
        }

        let waking = matches!(self.state, State::Sleeping | State::Drowsy);
        if waking {
            if desired == State::Sleeping || any_active || !s.sleep_enabled || self.idle_time < s.idle_timeout {
                self.enter(desired);
            }
            return self.state;
        }

        if self.state.is_active() {
            let upgrade = desired.priority() > self.state.priority();
            if !upgrade {
                if self.time_in_state < s.min_hold {
                    return self.state;
                }
                // Respect the cooldown of a state we recently left before re-entering it.
                if desired.is_active() && self.cooldowns[desired.index()] > 0.0 {
                    return self.state;
                }
            } else if self.cooldowns[desired.index()] > 0.0 {
                return self.state;
            }
        } else if desired.is_active() && self.cooldowns[desired.index()] > 0.0 {
            return self.state;
        }

        self.enter(desired);
        self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(b: &mut Behavior, secs: f32, sig: Signals) -> State {
        let steps = (secs / 0.01).round() as usize;
        for _ in 0..steps {
            b.update(0.01, sig);
        }
        b.state()
    }

    fn kb() -> Signals {
        Signals { keyboard: true, ..Default::default() }
    }
    fn ms() -> Signals {
        Signals { mouse: true, ..Default::default() }
    }
    fn vc() -> Signals {
        Signals { voice: true, ..Default::default() }
    }

    fn machine() -> Behavior {
        Behavior::new(BehaviorSettings {
            idle_timeout: 5.0,
            drowsy_duration: 2.0,
            ..Default::default()
        })
    }

    #[test]
    fn starts_idle() {
        assert_eq!(machine().state(), State::Idle);
    }

    #[test]
    fn typing_enters_and_releases() {
        let mut b = machine();
        assert_eq!(b.update(0.01, kb()), State::Typing);
        assert_eq!(run(&mut b, 0.3, Signals::default()), State::Typing);
        assert_eq!(run(&mut b, 0.6, Signals::default()), State::Idle);
    }

    #[test]
    fn voice_is_debounced() {
        let mut b = machine();
        assert_eq!(run(&mut b, 0.03, vc()), State::Idle);
        assert_eq!(run(&mut b, 0.2, Signals::default()), State::Idle);
        assert_eq!(run(&mut b, 0.15, vc()), State::Talking);
    }

    #[test]
    fn mouse_is_debounced() {
        let mut b = machine();
        assert_eq!(b.update(0.01, ms()), State::Idle);
        assert_eq!(run(&mut b, 0.1, ms()), State::Mouse);
    }

    #[test]
    fn priorities_are_respected() {
        let mut b = machine();
        run(&mut b, 0.2, ms());
        assert_eq!(b.state(), State::Mouse);
        let both = Signals { keyboard: true, mouse: true, voice: false };
        assert_eq!(run(&mut b, 0.05, both), State::Typing);
        let all = Signals { keyboard: true, mouse: true, voice: true };
        assert_eq!(run(&mut b, 0.2, all), State::Talking);
        // Lower priority activity does not interrupt talking.
        assert_eq!(run(&mut b, 0.3, all), State::Talking);
        assert_eq!(run(&mut b, 1.0, both), State::Typing);
        assert_eq!(run(&mut b, 1.0, ms()), State::Mouse);
    }

    #[test]
    fn min_hold_prevents_flicker() {
        let mut b = Behavior::new(BehaviorSettings {
            min_hold: 1.0,
            release: 0.1,
            ..Default::default()
        });
        b.update(0.01, kb());
        assert_eq!(run(&mut b, 0.5, Signals::default()), State::Typing);
        assert_eq!(run(&mut b, 0.6, Signals::default()), State::Idle);
    }

    #[test]
    fn cooldown_delays_reentry() {
        let mut b = Behavior::new(BehaviorSettings {
            min_hold: 0.0,
            release: 0.1,
            cooldown: 0.5,
            ..Default::default()
        });
        b.update(0.01, kb());
        assert_eq!(run(&mut b, 0.15, Signals::default()), State::Idle);
        assert_eq!(b.update(0.01, kb()), State::Idle);
        assert_eq!(run(&mut b, 0.5, kb()), State::Typing);
    }

    #[test]
    fn idle_leads_to_drowsy_then_sleep() {
        let mut b = machine();
        assert_eq!(run(&mut b, 4.9, Signals::default()), State::Idle);
        assert_eq!(run(&mut b, 0.2, Signals::default()), State::Drowsy);
        assert_eq!(run(&mut b, 2.0, Signals::default()), State::Sleeping);
    }

    #[test]
    fn wakes_on_input_or_voice() {
        for sig in [kb(), ms(), vc()] {
            let mut b = machine();
            assert_eq!(run(&mut b, 7.5, Signals::default()), State::Sleeping);
            assert!(!b.take_woke());
            let st = run(&mut b, 0.2, sig);
            assert!(st.is_active(), "{st:?}");
            assert!(b.take_woke());
            assert!(!b.take_woke());
        }
    }

    #[test]
    fn drowsy_wakes_on_brief_input() {
        let mut b = machine();
        assert_eq!(run(&mut b, 5.5, Signals::default()), State::Drowsy);
        assert_eq!(b.update(0.01, ms()), State::Idle);
    }

    #[test]
    fn sleep_can_be_disabled() {
        let mut b = machine();
        run(&mut b, 8.0, Signals::default());
        b.set_settings(BehaviorSettings { sleep_enabled: false, ..Default::default() });
        assert_eq!(b.update(0.01, Signals::default()), State::Idle);
        assert_eq!(run(&mut b, 10.0, Signals::default()), State::Idle);
    }

    #[test]
    fn activity_resets_idle_timer() {
        let mut b = machine();
        run(&mut b, 4.0, Signals::default());
        b.update(0.01, kb());
        assert_eq!(run(&mut b, 4.0, Signals::default()), State::Idle);
    }
}
