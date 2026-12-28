//! System tray icon and context menu.

use std::mem::{size_of, zeroed};
use std::ptr::null;

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::i18n::Language;
use crate::overlay::WM_APP_TRAY;
use crate::win::{wide, WINDOW_TITLE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    OpenSettings,
    ToggleOverlay,
    ToggleClickThrough,
    ToggleMicrophone,
    Quit,
}

impl TrayCommand {
    const ALL: [TrayCommand; 5] = [
        TrayCommand::OpenSettings,
        TrayCommand::ToggleOverlay,
        TrayCommand::ToggleClickThrough,
        TrayCommand::ToggleMicrophone,
        TrayCommand::Quit,
    ];

    fn id(self) -> usize {
        Self::ALL.iter().position(|c| *c == self).unwrap_or(0) + 100
    }

    fn from_id(id: usize) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.id() == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TrayState {
    pub overlay_visible: bool,
    pub click_through: bool,
    pub microphone: bool,
    pub mic_active: bool,
    pub language: Language,
}

pub struct Tray {
    hwnd: HWND,
    icon: HICON,
    state: TrayState,
}

impl Tray {
    pub fn new(hwnd: HWND, icon: HICON, state: TrayState) -> Self {
        let t = Self { hwnd, icon, state };
        t.add();
        t
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut d: NOTIFYICONDATAW = unsafe { zeroed() };
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = self.hwnd;
        d.uID = 1;
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        d.uCallbackMessage = WM_APP_TRAY;
        d.hIcon = self.icon;
        let tip = if self.state.mic_active {
            format!("{WINDOW_TITLE}\n{}", self.state.language.strings().mic_on)
        } else {
            WINDOW_TITLE.to_string()
        };
        for (dst, src) in d.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
            *dst = src;
        }
        d
    }

    pub fn add(&self) {
        let d = self.data();
        if unsafe { Shell_NotifyIconW(NIM_ADD, &d) } == 0 {
            tracing::warn!("could not add tray icon");
        }
    }

    pub fn update(&mut self, state: TrayState) {
        if state == self.state {
            return;
        }
        let tip_changed = state.mic_active != self.state.mic_active
            || (state.mic_active && state.language != self.state.language);
        self.state = state;
        if tip_changed {
            let d = self.data();
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
        }
    }

    /// Handle a tray callback message.
    pub fn handle(&self, msg: u32) -> Option<TrayCommand> {
        match msg {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => Some(TrayCommand::OpenSettings),
            WM_RBUTTONUP | WM_CONTEXTMENU => self.menu(),
            _ => None,
        }
    }

    fn menu(&self) -> Option<TrayCommand> {
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return None;
            }
            let item = |cmd: TrayCommand, text: &str, checked: bool| {
                let t = wide(text);
                let flags = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
                AppendMenuW(menu, flags, cmd.id(), t.as_ptr());
            };
            let s = self.state.language.strings();
            item(TrayCommand::OpenSettings, s.open_settings, false);
            // Bold the action that a left click on the tray icon performs.
            SetMenuDefaultItem(menu, TrayCommand::OpenSettings.id() as u32, 0);
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            item(
                TrayCommand::ToggleOverlay,
                if self.state.overlay_visible { s.hide_overlay } else { s.show_overlay },
                false,
            );
            item(TrayCommand::ToggleClickThrough, s.click_through, self.state.click_through);
            item(TrayCommand::ToggleMicrophone, s.mic_reaction, self.state.microphone);
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            item(TrayCommand::Quit, s.quit, false);

            let mut pt: POINT = zeroed();
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.hwnd);
            let id = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                pt.x,
                pt.y,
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
        let d = self.data();
        unsafe { Shell_NotifyIconW(NIM_DELETE, &d) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_ids_roundtrip() {
        for c in TrayCommand::ALL {
            assert_eq!(TrayCommand::from_id(c.id()), Some(c));
        }
        assert_eq!(TrayCommand::from_id(0), None);
    }
}
