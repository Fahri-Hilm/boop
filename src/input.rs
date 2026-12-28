//! Raw Input capture. Only activity, the WASD, space and shift keys and the left/right mouse buttons
//! are observed. Nothing is stored or logged.

use std::mem::size_of;

use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, MOUSE_MOVE_ABSOLUTE, RAWINPUT,
    RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_INPUTSINK, RIDEV_REMOVE, RID_INPUT, RIM_TYPEKEYBOARD,
    RIM_TYPEMOUSE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::RI_KEY_BREAK;

const USAGE_PAGE_GENERIC: u16 = 0x01;
const USAGE_MOUSE: u16 = 0x02;
const USAGE_KEYBOARD: u16 = 0x06;

/// Buttons that drive an individual finger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Button {
    MouseLeft,
    MouseRight,
    W,
    A,
    S,
    D,
    Space,
    Shift,
}

pub const BUTTONS: usize = 8;

impl Button {
    pub const ALL: [Button; BUTTONS] = [
        Button::MouseLeft,
        Button::MouseRight,
        Button::W,
        Button::A,
        Button::S,
        Button::D,
        Button::Space,
        Button::Shift,
    ];
    pub const MOUSE_MASK: u8 = 0b0000_0011;
    pub const KEY_MASK: u8 = 0b1111_1100;

    pub const fn bit(self) -> u8 {
        1 << self as u8
    }

    fn from_vkey(vk: u16) -> Option<Button> {
        match vk {
            0x57 => Some(Button::W),
            0x41 => Some(Button::A),
            0x53 => Some(Button::S),
            0x44 => Some(Button::D),
            0x20 => Some(Button::Space),
            // VK_SHIFT, VK_LSHIFT and VK_RSHIFT.
            0x10 | 0xA0 | 0xA1 => Some(Button::Shift),
            _ => None,
        }
    }
}

const RI_LEFT_DOWN: u16 = 0x0001;
const RI_LEFT_UP: u16 = 0x0002;
const RI_RIGHT_DOWN: u16 = 0x0004;
const RI_RIGHT_UP: u16 = 0x0008;

/// The only events this module emits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    KeyboardActivity,
    MouseMove { dx: i32, dy: i32 },
    Button { button: Button, down: bool },
}

/// Accumulated input since the last frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InputBatch {
    pub key_events: u32,
    /// Key presses excluding keyboard auto-repeat.
    pub key_presses: u32,
    pub dx: i32,
    pub dy: i32,
    pub moved: bool,
    /// Buttons pressed during this frame.
    pub pressed: u8,
    /// Buttons currently held down.
    pub held: u8,
    pub buttons_changed: bool,
}

impl InputBatch {
    pub fn push(&mut self, ev: InputEvent) {
        match ev {
            InputEvent::KeyboardActivity => self.key_events = self.key_events.saturating_add(1),
            InputEvent::MouseMove { dx, dy } => {
                self.dx = self.dx.saturating_add(dx);
                self.dy = self.dy.saturating_add(dy);
                self.moved = true;
            }
            InputEvent::Button { button, down } => {
                let bit = button.bit();
                if down {
                    // Ignore keyboard auto-repeat.
                    if self.held & bit == 0 {
                        self.pressed |= bit;
                        self.held |= bit;
                        self.buttons_changed = true;
                    }
                } else if self.held & bit != 0 {
                    self.held &= !bit;
                    self.buttons_changed = true;
                }
            }
        }
    }

    /// Take the frame's input while keeping the held buttons.
    pub fn take(&mut self) -> InputBatch {
        let held = self.held;
        let out = std::mem::take(self);
        self.held = held;
        out
    }

    pub fn is_empty(&self) -> bool {
        self.key_events == 0 && !self.moved && !self.buttons_changed
    }
}

pub struct RawInput {
    hwnd: HWND,
    keyboard: bool,
    mouse: bool,
    last_abs: Option<(i32, i32)>,
    shifts: u8,
    /// Keys currently held, used only to filter auto-repeat.
    down: [u64; 4],
}

fn register(hwnd: HWND, usage: u16, enable: bool) -> bool {
    let dev = RAWINPUTDEVICE {
        usUsagePage: USAGE_PAGE_GENERIC,
        usUsage: usage,
        dwFlags: if enable { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
        hwndTarget: if enable { hwnd } else { std::ptr::null_mut() },
    };
    unsafe { RegisterRawInputDevices(&dev, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0 }
}

impl RawInput {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            keyboard: false,
            mouse: false,
            last_abs: None,
            shifts: 0,
            down: [0; 4],
        }
    }

    pub fn configure(&mut self, keyboard: bool, mouse: bool) {
        if keyboard != self.keyboard {
            if register(self.hwnd, USAGE_KEYBOARD, keyboard) {
                self.keyboard = keyboard;
                self.shifts = 0;
                self.down = [0; 4];
            } else {
                tracing::warn!("keyboard raw input registration failed");
            }
        }
        if mouse != self.mouse {
            if register(self.hwnd, USAGE_MOUSE, mouse) {
                self.mouse = mouse;
                self.last_abs = None;
            } else {
                tracing::warn!("mouse raw input registration failed");
            }
        }
    }

    pub fn keyboard_enabled(&self) -> bool {
        self.keyboard
    }

    pub fn mouse_enabled(&self) -> bool {
        self.mouse
    }

    /// Translate a WM_INPUT message into normalized events.
    pub fn handle(&mut self, lparam: LPARAM, out: &mut InputBatch) {
        let mut raw: RAWINPUT = unsafe { std::mem::zeroed() };
        let mut size = size_of::<RAWINPUT>() as u32;
        let read = unsafe {
            GetRawInputData(
                lparam as HRAWINPUT,
                RID_INPUT,
                &mut raw as *mut RAWINPUT as *mut _,
                &mut size,
                size_of::<RAWINPUTHEADER>() as u32,
            )
        };
        if read == u32::MAX || read == 0 {
            return;
        }
        match raw.header.dwType {
            RIM_TYPEKEYBOARD if self.keyboard => {
                let kb = unsafe { raw.data.keyboard };
                let down = kb.Flags as u32 & RI_KEY_BREAK == 0;
                if let Some(button) = Button::from_vkey(kb.VKey) {
                    if button == Button::Shift {
                        // Both shift keys share one finger; release only when neither is down.
                        let side = if kb.MakeCode == 0x36 || kb.VKey == 0xA1 { 2 } else { 1 };
                        if down {
                            self.shifts |= side;
                        } else {
                            self.shifts &= !side;
                        }
                        out.push(InputEvent::Button { button, down: self.shifts != 0 });
                    } else {
                        out.push(InputEvent::Button { button, down });
                    }
                }
                let vk = (kb.VKey & 0xFF) as usize;
                let (word, bit) = (vk / 64, 1u64 << (vk % 64));
                if down {
                    out.push(InputEvent::KeyboardActivity);
                    if self.down[word] & bit == 0 {
                        self.down[word] |= bit;
                        out.key_presses = out.key_presses.saturating_add(1);
                    }
                } else {
                    self.down[word] &= !bit;
                }
            }
            RIM_TYPEMOUSE if self.mouse => {
                let m = unsafe { raw.data.mouse };
                let (dx, dy) = if m.usFlags & MOUSE_MOVE_ABSOLUTE != 0 {
                    let prev = self.last_abs.replace((m.lLastX, m.lLastY));
                    match prev {
                        // Absolute coordinates are normalized to 0..65535.
                        Some((px, py)) => ((m.lLastX - px) / 32, (m.lLastY - py) / 32),
                        None => (0, 0),
                    }
                } else {
                    (m.lLastX, m.lLastY)
                };
                if dx != 0 || dy != 0 {
                    out.push(InputEvent::MouseMove { dx, dy });
                }
                let flags = unsafe { m.Anonymous.Anonymous.usButtonFlags };
                for (flag, button, down) in [
                    (RI_LEFT_DOWN, Button::MouseLeft, true),
                    (RI_LEFT_UP, Button::MouseLeft, false),
                    (RI_RIGHT_DOWN, Button::MouseRight, true),
                    (RI_RIGHT_UP, Button::MouseRight, false),
                ] {
                    if flags & flag != 0 {
                        out.push(InputEvent::Button { button, down });
                    }
                }
            }
            _ => {}
        }
    }
}

impl Drop for RawInput {
    fn drop(&mut self) {
        self.configure(false, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_accumulates() {
        let mut b = InputBatch::default();
        assert!(b.is_empty());
        b.push(InputEvent::KeyboardActivity);
        b.push(InputEvent::MouseMove { dx: 3, dy: -2 });
        b.push(InputEvent::MouseMove { dx: 1, dy: 1 });
        assert_eq!(b.key_events, 1);
        assert_eq!((b.dx, b.dy), (4, -1));
    }

    #[test]
    fn buttons_track_press_and_hold() {
        let mut b = InputBatch::default();
        b.push(InputEvent::Button { button: Button::W, down: true });
        let f = b.take();
        assert_eq!((f.pressed, f.held), (Button::W.bit(), Button::W.bit()));
        assert!(b.is_empty());
        b.push(InputEvent::Button { button: Button::W, down: true });
        assert!(b.is_empty());
        b.push(InputEvent::Button { button: Button::W, down: false });
        let f = b.take();
        assert_eq!((f.pressed, f.held), (0, 0));
        assert!(f.buttons_changed);
    }

    #[test]
    fn shift_is_a_keyboard_button() {
        for vk in [0x10, 0xA0, 0xA1] {
            assert_eq!(Button::from_vkey(vk), Some(Button::Shift));
        }
        let keys = Button::ALL.iter().skip(2).fold(0, |m, b| m | b.bit());
        assert_eq!(keys, Button::KEY_MASK);
    }
}
