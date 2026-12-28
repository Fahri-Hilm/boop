//! XInput gamepad polling. Disconnected pads are only probed occasionally.

use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::FreeLibrary;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct XGamepad {
    buttons: u16,
    left_trigger: u8,
    right_trigger: u8,
    lx: i16,
    ly: i16,
    rx: i16,
    ry: i16,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct XState {
    packet: u32,
    pad: XGamepad,
}

type GetState = unsafe extern "system" fn(u32, *mut XState) -> u32;

const DEADZONE: f32 = 0.22;
const PROBE_EVERY: Duration = Duration::from_secs(2);

/// Snapshot of gamepad activity for one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PadInput {
    pub connected: bool,
    /// Left stick, -1..1, y pointing down.
    pub x: f32,
    pub y: f32,
    /// Right stick.
    pub rx: f32,
    pub ry: f32,
    pub buttons_held: bool,
    /// Number of buttons newly pressed this frame.
    pub presses: u32,
    pub trigger: f32,
}

impl PadInput {
    pub fn active(&self) -> bool {
        self.connected
            && (self.x != 0.0 || self.y != 0.0 || self.rx != 0.0 || self.ry != 0.0 || self.buttons_held || self.trigger > 0.0)
    }
}

pub struct Gamepad {
    get: Option<GetState>,
    loaded: bool,
    slot: Option<u32>,
    next_probe: Instant,
    prev: u16,
}

fn stick(x: i16, y: i16) -> (f32, f32) {
    let (fx, fy) = ((x as f32 / 32767.0).max(-1.0), (y as f32 / 32767.0).max(-1.0));
    let mag = (fx * fx + fy * fy).sqrt();
    if mag < DEADZONE {
        return (0.0, 0.0);
    }
    // Radial deadzone rescaled so the output ramps smoothly from zero.
    let k = (mag - DEADZONE) / (1.0 - DEADZONE) / mag;
    ((fx * k).clamp(-1.0, 1.0), (-fy * k).clamp(-1.0, 1.0))
}

fn convert(p: XGamepad, prev: &mut u16) -> PadInput {
    let (x, y) = stick(p.lx, p.ly);
    let (rx, ry) = stick(p.rx, p.ry);
    let mut bits = p.buttons;
    // Treat triggers as buttons for press detection.
    if p.left_trigger > 60 {
        bits |= 0x0400;
    }
    if p.right_trigger > 60 {
        bits |= 0x0800;
    }
    let presses = (bits & !*prev).count_ones();
    *prev = bits;
    let t = p.left_trigger.max(p.right_trigger);
    PadInput {
        connected: true,
        x,
        y,
        rx,
        ry,
        buttons_held: bits != 0,
        presses,
        trigger: if t > 30 { t as f32 / 255.0 } else { 0.0 },
    }
}

impl Gamepad {
    pub fn new() -> Self {
        Self { get: None, loaded: false, slot: None, next_probe: Instant::now(), prev: 0 }
    }

    fn load(&mut self) {
        self.loaded = true;
        for dll in ["xinput1_4.dll", "xinput1_3.dll", "xinput9_1_0.dll"] {
            let name = crate::win::wide(dll);
            unsafe {
                let h = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
                if h.is_null() {
                    continue;
                }
                if let Some(f) = GetProcAddress(h, c"XInputGetState".as_ptr() as *const u8) {
                    self.get = Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, GetState>(f));
                    return;
                }
                FreeLibrary(h);
            }
        }
    }

    pub fn connected(&self) -> bool {
        self.slot.is_some()
    }

    pub fn poll(&mut self, enabled: bool) -> PadInput {
        if !enabled {
            self.slot = None;
            self.prev = 0;
            return PadInput::default();
        }
        if !self.loaded {
            self.load();
        }
        let Some(get) = self.get else { return PadInput::default() };
        let mut st = XState::default();
        if let Some(i) = self.slot {
            if unsafe { get(i, &mut st) } == 0 {
                return convert(st.pad, &mut self.prev);
            }
            self.slot = None;
            self.prev = 0;
            self.next_probe = Instant::now() + PROBE_EVERY;
            return PadInput::default();
        }
        let now = Instant::now();
        if now < self.next_probe {
            return PadInput::default();
        }
        self.next_probe = now + PROBE_EVERY;
        for i in 0..4 {
            if unsafe { get(i, &mut st) } == 0 {
                self.slot = Some(i);
                self.prev = st.pad.buttons;
                return convert(st.pad, &mut self.prev);
            }
        }
        PadInput::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadzone_and_presses() {
        let mut prev = 0;
        let p = convert(XGamepad { lx: 1000, ly: -800, ..Default::default() }, &mut prev);
        assert!(p.connected && !p.active());
        let p = convert(XGamepad { lx: 32767, ly: 32767, buttons: 0x1000, ..Default::default() }, &mut prev);
        assert!(p.x > 0.99 && p.y < -0.99);
        assert_eq!(p.presses, 1);
        let p = convert(XGamepad { buttons: 0x1000, ..Default::default() }, &mut prev);
        assert_eq!(p.presses, 0);
        assert!(p.buttons_held);
    }

    #[test]
    fn disabled_pad_is_idle() {
        let mut g = Gamepad::new();
        assert_eq!(g.poll(false), PadInput::default());
    }
}
