//! Keyboard activity and mouse movement. Key codes and typed content are
//! never read into application state, stored or logged.

/// The only events the input layer emits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputEvent {
    KeyboardActivity,
    MouseMove { dx: i32, dy: i32 },
}

/// Coalesced input accumulated between frames.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InputBatch {
    pub key_presses: u32,
    pub mouse_dx: i32,
    pub mouse_dy: i32,
    pub mouse_distance: u32,
}

impl InputBatch {
    pub fn is_empty(&self) -> bool {
        self.key_presses == 0 && self.mouse_distance == 0
    }

    pub fn mouse_active(&self, threshold: u32) -> bool {
        self.mouse_distance > 0 && self.mouse_distance >= threshold
    }
}

#[derive(Debug, Clone)]
pub struct InputFilter {
    keyboard: bool,
    mouse: bool,
    batch: InputBatch,
    last_abs: Option<(i32, i32)>,
}

impl InputFilter {
    pub fn new(keyboard: bool, mouse: bool) -> Self {
        Self {
            keyboard,
            mouse,
            batch: InputBatch::default(),
            last_abs: None,
        }
    }

    pub fn set_enabled(&mut self, keyboard: bool, mouse: bool) {
        self.keyboard = keyboard;
        self.mouse = mouse;
        if !keyboard {
            self.batch.key_presses = 0;
        }
        if !mouse {
            self.batch.mouse_dx = 0;
            self.batch.mouse_dy = 0;
            self.batch.mouse_distance = 0;
            self.last_abs = None;
        }
    }

    pub fn keyboard_enabled(&self) -> bool {
        self.keyboard
    }

    pub fn mouse_enabled(&self) -> bool {
        self.mouse
    }

    pub fn push(&mut self, event: InputEvent) {
        match event {
            InputEvent::KeyboardActivity if self.keyboard => {
                self.batch.key_presses = self.batch.key_presses.saturating_add(1);
            }
            InputEvent::MouseMove { dx, dy } if self.mouse && (dx != 0 || dy != 0) => {
                self.batch.mouse_dx = self.batch.mouse_dx.saturating_add(dx);
                self.batch.mouse_dy = self.batch.mouse_dy.saturating_add(dy);
                self.batch.mouse_distance = self
                    .batch
                    .mouse_distance
                    .saturating_add(dx.unsigned_abs().saturating_add(dy.unsigned_abs()));
            }
            _ => {}
        }
    }

    /// Convert an absolute pointer position into a relative delta.
    pub fn push_absolute(&mut self, x: i32, y: i32) {
        if !self.mouse {
            return;
        }
        if let Some((px, py)) = self.last_abs {
            self.push(InputEvent::MouseMove {
                dx: x.saturating_sub(px),
                dy: y.saturating_sub(py),
            });
        }
        self.last_abs = Some((x, y));
    }

    pub fn take(&mut self) -> InputBatch {
        std::mem::take(&mut self.batch)
    }

    pub fn pending(&self) -> bool {
        !self.batch.is_empty()
    }
}

#[cfg(windows)]
pub use platform::RawInput;

#[cfg(windows)]
mod platform {
    use super::*;
    use std::mem::{size_of, zeroed};
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::Input::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, RI_KEY_BREAK, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN,
        SM_CYVIRTUALSCREEN,
    };

    const USAGE_PAGE_GENERIC: u16 = 0x01;
    const USAGE_MOUSE: u16 = 0x02;
    const USAGE_KEYBOARD: u16 = 0x06;
    const MOUSE_VIRTUAL_DESKTOP: u16 = 0x02;

    pub struct RawInput {
        hwnd: HWND,
        keyboard: bool,
        mouse: bool,
    }

    fn device(usage: u16, flags: u32, hwnd: HWND) -> RAWINPUTDEVICE {
        RAWINPUTDEVICE {
            usUsagePage: USAGE_PAGE_GENERIC,
            usUsage: usage,
            dwFlags: flags,
            hwndTarget: hwnd,
        }
    }

    fn register(dev: RAWINPUTDEVICE) -> bool {
        unsafe { RegisterRawInputDevices(&dev, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0 }
    }

    impl RawInput {
        pub fn new(hwnd: HWND) -> Self {
            Self {
                hwnd,
                keyboard: false,
                mouse: false,
            }
        }

        pub fn apply(&mut self, keyboard: bool, mouse: bool) {
            self.keyboard = Self::set(self.hwnd, USAGE_KEYBOARD, keyboard, "keyboard");
            self.mouse = Self::set(self.hwnd, USAGE_MOUSE, mouse, "mouse");
        }

        fn set(hwnd: HWND, usage: u16, on: bool, name: &str) -> bool {
            if on {
                let ok = register(device(usage, RIDEV_INPUTSINK, hwnd));
                if !ok {
                    tracing::warn!("could not register raw {name} input");
                }
                ok
            } else {
                register(device(usage, RIDEV_REMOVE, null_mut()));
                false
            }
        }

        pub fn keyboard_active(&self) -> bool {
            self.keyboard
        }

        pub fn mouse_active(&self) -> bool {
            self.mouse
        }

        /// Re-claim the process-wide registration if another component replaced it.
        pub fn ensure(&mut self, keyboard: bool, mouse: bool) {
            let mut count = 0u32;
            let size = size_of::<RAWINPUTDEVICE>() as u32;
            unsafe { GetRegisteredRawInputDevices(null_mut(), &mut count, size) };
            let mut list: Vec<RAWINPUTDEVICE> = vec![unsafe { zeroed() }; count as usize];
            if count > 0 {
                let got =
                    unsafe { GetRegisteredRawInputDevices(list.as_mut_ptr(), &mut count, size) };
                if got == u32::MAX {
                    return;
                }
                list.truncate(got as usize);
            }
            let owned = |usage: u16| {
                list.iter().any(|d| {
                    d.usUsagePage == USAGE_PAGE_GENERIC
                        && d.usUsage == usage
                        && d.hwndTarget == self.hwnd
                        && d.dwFlags & RIDEV_INPUTSINK != 0
                })
            };
            let present = |usage: u16| {
                list.iter()
                    .any(|d| d.usUsagePage == USAGE_PAGE_GENERIC && d.usUsage == usage)
            };
            let kb_ok = if keyboard {
                owned(USAGE_KEYBOARD)
            } else {
                !present(USAGE_KEYBOARD)
            };
            let ms_ok = if mouse {
                owned(USAGE_MOUSE)
            } else {
                !present(USAGE_MOUSE)
            };
            if !kb_ok || !ms_ok {
                self.apply(keyboard, mouse);
            }
        }

        /// Decode a WM_INPUT message into normalized events.
        pub fn handle(&self, lparam: LPARAM, filter: &mut InputFilter) {
            let header = size_of::<RAWINPUTHEADER>() as u32;
            let handle = lparam as HRAWINPUT;
            let mut raw: RAWINPUT = unsafe { zeroed() };
            let mut size = size_of::<RAWINPUT>() as u32;
            let read = unsafe {
                GetRawInputData(
                    handle,
                    RID_INPUT,
                    &mut raw as *mut RAWINPUT as *mut _,
                    &mut size,
                    header,
                )
            };
            if read == u32::MAX || read == 0 {
                return;
            }
            match raw.header.dwType {
                RIM_TYPEKEYBOARD if self.keyboard => {
                    // Only the make/break flag is inspected.
                    let flags = unsafe { raw.data.keyboard.Flags } as u32;
                    if flags & RI_KEY_BREAK == 0 {
                        filter.push(InputEvent::KeyboardActivity);
                    }
                }
                RIM_TYPEMOUSE if self.mouse => {
                    let m = unsafe { raw.data.mouse };
                    if m.usFlags & MOUSE_MOVE_ABSOLUTE != 0 {
                        let (w, h) = unsafe {
                            if m.usFlags & MOUSE_VIRTUAL_DESKTOP != 0 {
                                (
                                    GetSystemMetrics(SM_CXVIRTUALSCREEN),
                                    GetSystemMetrics(SM_CYVIRTUALSCREEN),
                                )
                            } else {
                                (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN))
                            }
                        };
                        let x = (m.lLastX as i64 * w as i64 / 65535) as i32;
                        let y = (m.lLastY as i64 * h as i64 / 65535) as i32;
                        filter.push_absolute(x, y);
                    } else {
                        filter.push(InputEvent::MouseMove {
                            dx: m.lLastX,
                            dy: m.lLastY,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    impl Drop for RawInput {
        fn drop(&mut self) {
            self.apply(false, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_events() {
        let mut f = InputFilter::new(true, true);
        f.push(InputEvent::KeyboardActivity);
        f.push(InputEvent::KeyboardActivity);
        f.push(InputEvent::MouseMove { dx: 3, dy: -2 });
        f.push(InputEvent::MouseMove { dx: -1, dy: 0 });
        let b = f.take();
        assert_eq!(b.key_presses, 2);
        assert_eq!((b.mouse_dx, b.mouse_dy), (2, -2));
        assert_eq!(b.mouse_distance, 6);
        assert!(b.mouse_active(3));
        assert!(!b.mouse_active(10));
        assert!(f.take().is_empty());
    }

    #[test]
    fn tracking_can_be_disabled_independently() {
        let mut f = InputFilter::new(false, true);
        f.push(InputEvent::KeyboardActivity);
        f.push(InputEvent::MouseMove { dx: 1, dy: 1 });
        let b = f.take();
        assert_eq!(b.key_presses, 0);
        assert_eq!(b.mouse_distance, 2);
        f.set_enabled(true, false);
        f.push(InputEvent::MouseMove { dx: 1, dy: 1 });
        f.push_absolute(10, 10);
        f.push_absolute(20, 20);
        assert!(!f.pending());
    }

    #[test]
    fn absolute_positions_become_deltas() {
        let mut f = InputFilter::new(true, true);
        f.push_absolute(100, 100);
        f.push_absolute(110, 95);
        let b = f.take();
        assert_eq!((b.mouse_dx, b.mouse_dy), (10, -5));
    }
}
