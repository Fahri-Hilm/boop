//! Native Win32 layered overlay window with per-pixel alpha.

use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EnumDisplayMonitors, GdiFlush,
    GetMonitorInfoW, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, HMONITOR, MONITORINFO,
    MONITORINFOEXW,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::config::OverlayConfig;
use crate::input::{InputBatch, RawInput};
use crate::win::{wide, WINDOW_TITLE};

pub const WM_APP_WAKE: u32 = WM_APP + 1;
pub const WM_APP_TRAY: u32 = WM_APP + 2;
pub const WM_APP_OPEN_SETTINGS: u32 = WM_APP + 3;
pub const OVERLAY_CLASS: &str = "boop_overlay";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowEvent {
    Hotkey(i32),
    Tray(u32),
    Moved(i32, i32),
    DisplayChanged,
    OpenSettings,
    TaskbarCreated,
    Close,
}

#[derive(Default)]
struct ProcState {
    events: Vec<WindowEvent>,
    input: Option<RawInput>,
    batch: InputBatch,
    draggable: bool,
    drag: Option<(POINT, POINT)>,
    taskbar_msg: u32,
}

thread_local! {
    static STATE: RefCell<ProcState> = RefCell::new(ProcState::default());
}

fn with_state<R>(f: impl FnOnce(&mut ProcState) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().map(|mut s| f(&mut s)))
}

fn push(ev: WindowEvent) {
    with_state(|s| s.events.push(ev));
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_INPUT => {
            with_state(|s| {
                if let Some(i) = s.input.as_mut() {
                    i.handle(lparam, &mut s.batch);
                }
            });
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_HOTKEY => {
            push(WindowEvent::Hotkey(wparam as i32));
            0
        }
        WM_APP_TRAY => {
            push(WindowEvent::Tray((lparam & 0xFFFF) as u32));
            0
        }
        WM_APP_OPEN_SETTINGS => {
            push(WindowEvent::OpenSettings);
            0
        }
        WM_APP_WAKE => 0,
        WM_LBUTTONDOWN => {
            let mut cursor: POINT = zeroed();
            GetCursorPos(&mut cursor);
            let mut rect: RECT = zeroed();
            GetWindowRect(hwnd, &mut rect);
            let start = with_state(|s| {
                if s.draggable {
                    s.drag = Some((cursor, POINT { x: rect.left, y: rect.top }));
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
            if start {
                SetCapture(hwnd);
            }
            0
        }
        WM_LBUTTONDBLCLK => {
            push(WindowEvent::OpenSettings);
            0
        }
        WM_MOUSEMOVE => {
            if let Some((c0, w0)) = with_state(|s| s.drag).flatten() {
                let mut c: POINT = zeroed();
                GetCursorPos(&mut c);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    w0.x + c.x - c0.x,
                    w0.y + c.y - c0.y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            0
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if with_state(|s| s.drag.take()).flatten().is_some() {
                if msg == WM_LBUTTONUP {
                    ReleaseCapture();
                }
                let mut rect: RECT = zeroed();
                GetWindowRect(hwnd, &mut rect);
                push(WindowEvent::Moved(rect.left, rect.top));
            }
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            push(WindowEvent::DisplayChanged);
            0
        }
        WM_SETTINGCHANGE => {
            if wparam as u32 == SPI_SETWORKAREA {
                push(WindowEvent::DisplayChanged);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            push(WindowEvent::Close);
            0
        }
        WM_ENDSESSION => {
            if wparam != 0 {
                push(WindowEvent::Close);
            }
            0
        }
        _ => {
            let tb = with_state(|s| s.taskbar_msg).unwrap_or(0);
            if tb != 0 && msg == tb {
                push(WindowEvent::TaskbarCreated);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    pub name: String,
    pub bounds: Rect,
    pub work: Rect,
    pub primary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    fn from_win(r: RECT) -> Self {
        Self { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
    }

    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    fn overlap(&self, o: &Rect) -> i64 {
        let w = (self.right().min(o.right()) - self.x.max(o.x)).max(0) as i64;
        let h = (self.bottom().min(o.bottom()) - self.y.max(o.y)).max(0) as i64;
        w * h
    }

    fn distance(&self, o: &Rect) -> i64 {
        let dx = (o.x - self.right()).max(self.x - o.right()).max(0) as i64;
        let dy = (o.y - self.bottom()).max(self.y - o.bottom()).max(0) as i64;
        dx * dx + dy * dy
    }
}

unsafe extern "system" fn enum_monitor(hmon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> i32 {
    let list = &mut *(data as *mut Vec<Monitor>);
    let mut info: MONITORINFOEXW = zeroed();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmon, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO) != 0 {
        let len = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
        list.push(Monitor {
            name: String::from_utf16_lossy(&info.szDevice[..len]),
            bounds: Rect::from_win(info.monitorInfo.rcMonitor),
            work: Rect::from_win(info.monitorInfo.rcWork),
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
    }
    1
}

pub fn monitors() -> Vec<Monitor> {
    let mut list: Vec<Monitor> = Vec::new();
    unsafe {
        EnumDisplayMonitors(null_mut(), null(), Some(enum_monitor), &mut list as *mut _ as LPARAM);
    }
    list.sort_by_key(|m| (!m.primary, m.bounds.x, m.bounds.y));
    if list.is_empty() {
        let r = Rect { x: 0, y: 0, w: 1280, h: 720 };
        list.push(Monitor { name: "Default".into(), bounds: r, work: r, primary: true });
    }
    list
}

/// Index of the monitor that best contains the given rectangle.
pub fn monitor_for(mons: &[Monitor], r: Rect) -> usize {
    let best = mons
        .iter()
        .enumerate()
        .max_by_key(|(_, m)| m.bounds.overlap(&r))
        .filter(|(_, m)| m.bounds.overlap(&r) > 0)
        .map(|(i, _)| i);
    best.unwrap_or_else(|| {
        mons.iter()
            .enumerate()
            .min_by_key(|(_, m)| m.bounds.distance(&r))
            .map(|(i, _)| i)
            .unwrap_or(0)
    })
}

/// Clamp a square overlay so it stays fully inside one visible monitor.
pub fn clamp_position(mons: &[Monitor], x: i32, y: i32, size: i32) -> (i32, i32) {
    if mons.is_empty() {
        return (x, y);
    }
    let m = &mons[monitor_for(mons, Rect { x, y, w: size, h: size })];
    let b = m.bounds;
    let cx = x.clamp(b.x, (b.right() - size).max(b.x));
    let cy = y.clamp(b.y, (b.bottom() - size).max(b.y));
    (cx, cy)
}

pub fn default_position(m: &Monitor, size: i32) -> (i32, i32) {
    let w = m.work;
    ((w.right() - size - 16).max(w.x), (w.bottom() - size - 16).max(w.y))
}

struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    size: i32,
}

impl Surface {
    fn new(size: i32) -> Result<Self, String> {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err("CreateCompatibleDC failed".into());
            }
            let mut bmi: BITMAPINFO = zeroed();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            };
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                if !bmp.is_null() {
                    DeleteObject(bmp);
                }
                DeleteDC(dc);
                return Err("CreateDIBSection failed".into());
            }
            let old = SelectObject(dc, bmp);
            Ok(Self { dc, bmp, old, bits: bits as *mut u32, size })
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

pub struct Overlay {
    hwnd: HWND,
    surface: Surface,
    pos: (i32, i32),
    opacity: u8,
    visible: bool,
    topmost: bool,
    click_through: bool,
    capture_friendly: bool,
}

fn ex_style(topmost: bool, click_through: bool, capture_friendly: bool) -> u32 {
    let mut ex = WS_EX_LAYERED;
    if topmost {
        ex |= WS_EX_TOPMOST;
    }
    if click_through {
        ex |= WS_EX_TRANSPARENT;
    }
    if capture_friendly {
        // Listed like a normal application window by capture tools.
        ex |= WS_EX_APPWINDOW;
    } else {
        ex |= WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    }
    ex
}

impl Overlay {
    pub fn create(cfg: &OverlayConfig, icon: HICON) -> Result<Self, String> {
        let size = cfg.pixel_size() as i32;
        let mons = monitors();
        let pos = match (cfg.x, cfg.y) {
            (Some(x), Some(y)) => clamp_position(&mons, x, y, size),
            _ => default_position(&mons[0], size),
        };
        unsafe {
            let hinst = GetModuleHandleW(null());
            let class = wide(OVERLAY_CLASS);
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_DBLCLKS,
                lpfnWndProc: Some(wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: icon,
                hCursor: LoadCursorW(null_mut(), IDC_SIZEALL),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class.as_ptr(),
                hIconSm: icon,
            };
            if RegisterClassExW(&wc) == 0 {
                return Err("RegisterClassExW failed".into());
            }
            let tb = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            with_state(|s| s.taskbar_msg = tb);
            let title = wide(WINDOW_TITLE);
            let hwnd = CreateWindowExW(
                ex_style(cfg.always_on_top, cfg.click_through, cfg.capture_friendly),
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                pos.0,
                pos.1,
                size,
                size,
                null_mut(),
                null_mut(),
                hinst,
                null(),
            );
            if hwnd.is_null() {
                return Err("CreateWindowExW failed".into());
            }
            SetWindowDisplayAffinity(hwnd, WDA_NONE);
            with_state(|s| {
                s.input = Some(RawInput::new(hwnd));
                s.draggable = !cfg.click_through && !cfg.lock_position;
            });
            let surface = match Surface::new(size) {
                Ok(s) => s,
                Err(e) => {
                    with_state(|s| s.input = None);
                    DestroyWindow(hwnd);
                    return Err(e);
                }
            };
            Ok(Self {
                hwnd,
                surface,
                pos,
                opacity: (cfg.opacity * 255.0).round() as u8,
                visible: false,
                topmost: cfg.always_on_top,
                click_through: cfg.click_through,
                capture_friendly: cfg.capture_friendly,
            })
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn position(&self) -> (i32, i32) {
        self.pos
    }

    pub fn size(&self) -> i32 {
        self.surface.size
    }

    pub fn is_dragging(&self) -> bool {
        with_state(|s| s.drag.is_some()).unwrap_or(false)
    }

    pub fn take_events(&self) -> Vec<WindowEvent> {
        with_state(|s| std::mem::take(&mut s.events)).unwrap_or_default()
    }

    pub fn take_input(&self) -> InputBatch {
        with_state(|s| s.batch.take()).unwrap_or_default()
    }

    pub fn has_events(&self) -> bool {
        with_state(|s| !s.events.is_empty()).unwrap_or(true)
    }

    pub fn peek_input(&self) -> InputBatch {
        with_state(|s| s.batch).unwrap_or_default()
    }

    pub fn configure_input(&self, keyboard: bool, mouse: bool) -> (bool, bool) {
        with_state(|s| {
            if !keyboard {
                s.batch.held &= !crate::input::Button::KEY_MASK;
            }
            if !mouse {
                s.batch.held &= !crate::input::Button::MOUSE_MASK;
            }
            s.input
                .as_mut()
                .map(|i| {
                    i.configure(keyboard, mouse);
                    (i.keyboard_enabled(), i.mouse_enabled())
                })
                .unwrap_or((false, false))
        })
        .unwrap_or((false, false))
    }

    /// Apply window-related settings. Returns true if a redraw is required.
    pub fn apply(&mut self, cfg: &OverlayConfig) -> bool {
        let mut redraw = false;
        let size = cfg.pixel_size() as i32;
        if size != self.surface.size {
            match Surface::new(size) {
                Ok(s) => {
                    self.surface = s;
                    redraw = true;
                }
                Err(e) => tracing::error!("resize failed: {}", e),
            }
        }
        let opacity = (cfg.opacity * 255.0).round() as u8;
        if opacity != self.opacity {
            self.opacity = opacity;
            redraw = true;
        }

        let style_changed = self.topmost != cfg.always_on_top
            || self.click_through != cfg.click_through
            || self.capture_friendly != cfg.capture_friendly;
        if style_changed {
            let taskbar_change = self.capture_friendly != cfg.capture_friendly;
            self.topmost = cfg.always_on_top;
            self.click_through = cfg.click_through;
            self.capture_friendly = cfg.capture_friendly;
            unsafe {
                if taskbar_change && self.visible {
                    ShowWindow(self.hwnd, SW_HIDE);
                }
                SetWindowLongPtrW(
                    self.hwnd,
                    GWL_EXSTYLE,
                    ex_style(self.topmost, self.click_through, self.capture_friendly) as isize,
                );
                SetWindowPos(
                    self.hwnd,
                    if self.topmost { HWND_TOPMOST } else { HWND_NOTOPMOST },
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
                if taskbar_change && self.visible {
                    ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
            }
            redraw = true;
        }

        with_state(|s| s.draggable = !cfg.click_through && !cfg.lock_position);

        let mons = monitors();
        let target = match (cfg.x, cfg.y) {
            (Some(x), Some(y)) => (x, y),
            _ => default_position(&mons[0], self.surface.size),
        };
        let clamped = clamp_position(&mons, target.0, target.1, self.surface.size);
        if clamped != self.pos {
            self.pos = clamped;
            redraw = true;
        }
        redraw
    }

    pub fn set_position(&mut self, x: i32, y: i32) -> (i32, i32) {
        self.pos = clamp_position(&monitors(), x, y, self.surface.size);
        unsafe {
            SetWindowPos(self.hwnd, null_mut(), self.pos.0, self.pos.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.pos
    }

    pub fn set_visible(&mut self, visible: bool) {
        if visible == self.visible {
            return;
        }
        self.visible = visible;
        unsafe {
            ShowWindow(self.hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
            if visible && self.topmost {
                SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }

    /// Present premultiplied BGRA pixels.
    pub fn present(&mut self, pixels: &[u32]) {
        let n = (self.surface.size * self.surface.size) as usize;
        if pixels.len() != n {
            return;
        }
        unsafe {
            GdiFlush();
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), self.surface.bits, n);
            let mut dst = POINT { x: self.pos.0, y: self.pos.1 };
            if self.is_dragging() {
                let mut r: RECT = zeroed();
                GetWindowRect(self.hwnd, &mut r);
                dst = POINT { x: r.left, y: r.top };
            }
            let size = SIZE { cx: self.surface.size, cy: self.surface.size };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: self.opacity,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            if UpdateLayeredWindow(self.hwnd, null_mut(), &dst, &size, self.surface.dc, &src, 0, &blend, ULW_ALPHA) == 0 {
                tracing::warn!("UpdateLayeredWindow failed");
            }
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        with_state(|s| s.input = None);
        unsafe { DestroyWindow(self.hwnd) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(x: i32, y: i32, w: i32, h: i32, primary: bool) -> Monitor {
        let r = Rect { x, y, w, h };
        Monitor { name: String::new(), bounds: r, work: r, primary }
    }

    #[test]
    fn clamps_to_nearest_monitor() {
        let mons = vec![mon(0, 0, 1920, 1080, true), mon(-1280, 0, 1280, 1024, false)];
        assert_eq!(clamp_position(&mons, 100, 100, 300), (100, 100));
        assert_eq!(clamp_position(&mons, 5000, 100, 300), (1620, 100));
        assert_eq!(clamp_position(&mons, -3000, -50, 300), (-1280, 0));
        assert_eq!(clamp_position(&mons, -600, 900, 300), (-600, 724));
        assert_eq!(monitor_for(&mons, Rect { x: -500, y: 10, w: 200, h: 200 }), 1);
    }

    #[test]
    fn oversized_overlay_stays_at_origin() {
        let mons = vec![mon(0, 0, 800, 600, true)];
        assert_eq!(clamp_position(&mons, 50, 50, 1000), (0, 0));
    }

    #[test]
    fn capture_friendly_style_is_discoverable() {
        let ex = ex_style(true, true, true);
        assert_eq!(ex & WS_EX_TOOLWINDOW, 0);
        assert_ne!(ex & WS_EX_APPWINDOW, 0);
        assert_ne!(ex & WS_EX_TRANSPARENT, 0);
        assert_ne!(ex & WS_EX_LAYERED, 0);
        assert_eq!(ex_style(false, false, false) & WS_EX_TOPMOST, 0);
    }
}
