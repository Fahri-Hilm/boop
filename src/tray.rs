//! System tray icon and context menu.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    OpenSettings,
    ToggleOverlay,
    ToggleClickThrough,
    ToggleMicrophone,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TrayState {
    pub overlay_visible: bool,
    pub click_through: bool,
    pub microphone: bool,
}

pub struct MenuItem {
    pub command: TrayCommand,
    pub label: &'static str,
    pub checked: bool,
}

impl TrayCommand {
    pub const ALL: [TrayCommand; 5] = [
        TrayCommand::OpenSettings,
        TrayCommand::ToggleOverlay,
        TrayCommand::ToggleClickThrough,
        TrayCommand::ToggleMicrophone,
        TrayCommand::Quit,
    ];

    pub fn id(self) -> usize {
        100 + Self::ALL.iter().position(|c| *c == self).unwrap_or(0)
    }

    pub fn from_id(id: usize) -> Option<Self> {
        id.checked_sub(100).and_then(|i| Self::ALL.get(i).copied())
    }
}

pub fn menu_items(s: TrayState) -> Vec<MenuItem> {
    vec![
        MenuItem {
            command: TrayCommand::OpenSettings,
            label: "Buka pengaturan",
            checked: false,
        },
        MenuItem {
            command: TrayCommand::ToggleOverlay,
            label: if s.overlay_visible {
                "Sembunyikan overlay"
            } else {
                "Tampilkan overlay"
            },
            checked: false,
        },
        MenuItem {
            command: TrayCommand::ToggleClickThrough,
            label: "Tembus klik",
            checked: s.click_through,
        },
        MenuItem {
            command: TrayCommand::ToggleMicrophone,
            label: "Mikrofon",
            checked: s.microphone,
        },
        MenuItem {
            command: TrayCommand::Quit,
            label: "Keluar",
            checked: false,
        },
    ]
}

pub fn tooltip(s: TrayState) -> String {
    format!(
        "{}{}",
        crate::WINDOW_TITLE,
        if s.microphone { "\nMikrofon aktif" } else { "" }
    )
}

#[cfg(windows)]
pub use platform::{Tray, WM_TRAY};

#[cfg(windows)]
mod platform {
    use super::*;
    use crate::win::wide;
    use std::mem::{size_of, zeroed};
    use std::ptr::null;
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::UI::Shell::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    pub const WM_TRAY: u32 = WM_APP + 1;

    pub struct Tray {
        hwnd: HWND,
        icon: HICON,
        state: TrayState,
        added: bool,
    }

    impl Tray {
        pub fn new(hwnd: HWND, icon: HICON, state: TrayState) -> Tray {
            let mut t = Tray {
                hwnd,
                icon,
                state,
                added: false,
            };
            t.add();
            t
        }

        fn data(&self) -> NOTIFYICONDATAW {
            let mut d: NOTIFYICONDATAW = unsafe { zeroed() };
            d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            d.hWnd = self.hwnd;
            d.uID = 1;
            d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            d.uCallbackMessage = WM_TRAY;
            d.hIcon = self.icon;
            let tip: Vec<u16> = tooltip(self.state).encode_utf16().take(127).collect();
            d.szTip[..tip.len()].copy_from_slice(&tip);
            d
        }

        pub fn add(&mut self) {
            let d = self.data();
            self.added = unsafe { Shell_NotifyIconW(NIM_ADD, &d) } != 0;
            if !self.added {
                tracing::warn!("could not add tray icon");
            }
        }

        pub fn is_added(&self) -> bool {
            self.added
        }

        pub fn update(&mut self, state: TrayState) {
            if state == self.state && self.added {
                return;
            }
            self.state = state;
            if !self.added {
                self.add();
                return;
            }
            let d = self.data();
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
        }

        /// Handle a tray callback message.
        pub fn on_message(&self, event: u32) -> Option<TrayCommand> {
            match event {
                WM_LBUTTONDBLCLK | WM_LBUTTONUP => Some(TrayCommand::OpenSettings),
                WM_RBUTTONUP | WM_CONTEXTMENU => self.show_menu(),
                _ => None,
            }
        }

        fn show_menu(&self) -> Option<TrayCommand> {
            unsafe {
                let menu = CreatePopupMenu();
                if menu.is_null() {
                    return None;
                }
                for item in menu_items(self.state) {
                    if item.command == TrayCommand::Quit {
                        AppendMenuW(menu, MF_SEPARATOR, 0, null());
                    }
                    let label = wide(item.label);
                    let flags = MF_STRING
                        | if item.checked {
                            MF_CHECKED
                        } else {
                            MF_UNCHECKED
                        };
                    AppendMenuW(menu, flags, item.command.id(), label.as_ptr());
                }
                let mut p = POINT { x: 0, y: 0 };
                GetCursorPos(&mut p);
                SetForegroundWindow(self.hwnd);
                let id = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                    p.x,
                    p.y,
                    0,
                    self.hwnd,
                    null(),
                );
                PostMessageW(self.hwnd, WM_NULL, 0, 0);
                DestroyMenu(menu);
                TrayCommand::from_id(id as usize)
            }
        }
    }

    impl Drop for Tray {
        fn drop(&mut self) {
            if self.added {
                let d = self.data();
                unsafe { Shell_NotifyIconW(NIM_DELETE, &d) };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_reflects_state() {
        let items = menu_items(TrayState {
            overlay_visible: true,
            click_through: true,
            microphone: false,
        });
        assert_eq!(items.len(), 5);
        assert_eq!(items[1].label, "Sembunyikan overlay");
        assert!(items[2].checked);
        assert!(!items[3].checked);
        for c in TrayCommand::ALL {
            assert_eq!(TrayCommand::from_id(c.id()), Some(c));
        }
        assert_eq!(TrayCommand::from_id(0), None);
    }
}
