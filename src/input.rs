//! Raw Input capture. Only activity is observed; key codes are never read or stored.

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

/// The only events this module emits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    KeyboardActivity,
    MouseMove { dx: i32, dy: i32 },
}

/// Accumulated input since the last frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InputBatch {
    pub key_events: u32,
    pub dx: i32,
    pub dy: i32,
    pub moved: bool,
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
        }
    }

    pub fn is_empty(&self) -> bool {
        self.key_events == 0 && !self.moved
    }
}

pub struct RawInput {
    hwnd: HWND,
    keyboard: bool,
    mouse: bool,
    last_abs: Option<(i32, i32)>,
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
        }
    }

    pub fn configure(&mut self, keyboard: bool, mouse: bool) {
        if keyboard != self.keyboard {
            if register(self.hwnd, USAGE_KEYBOARD, keyboard) {
                self.keyboard = keyboard;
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

    /// Translate a WM_INPUT message into a normalized event.
    pub fn handle(&mut self, lparam: LPARAM) -> Option<InputEvent> {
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
            return None;
        }
        match raw.header.dwType {
            RIM_TYPEKEYBOARD if self.keyboard => {
                // Only the make/break flag is inspected.
                let flags = unsafe { raw.data.keyboard.Flags } as u32;
                (flags & RI_KEY_BREAK == 0).then_some(InputEvent::KeyboardActivity)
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
                (dx != 0 || dy != 0).then_some(InputEvent::MouseMove { dx, dy })
            }
            _ => None,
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
}
