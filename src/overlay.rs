//! Transparent, always-on-top overlay window and monitor geometry.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        }
    }
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
    pub fn overlap_area(&self, o: &Rect) -> i64 {
        let w = (self.right.min(o.right) - self.left.max(o.left)).max(0) as i64;
        let h = (self.bottom.min(o.bottom) - self.top.max(o.top)).max(0) as i64;
        w * h
    }
    pub fn center(&self) -> (i32, i32) {
        ((self.left + self.right) / 2, (self.top + self.bottom) / 2)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    pub name: String,
    pub bounds: Rect,
    pub work: Rect,
    pub primary: bool,
}

impl Monitor {
    pub fn label(&self, index: usize) -> String {
        format!(
            "Monitor {} ({}×{}){}",
            index + 1,
            self.bounds.width(),
            self.bounds.height(),
            if self.primary { " — utama" } else { "" }
        )
    }
}

/// Pick the monitor that overlaps `r` the most, or the nearest one.
pub fn monitor_for(monitors: &[Monitor], r: Rect) -> Option<usize> {
    if monitors.is_empty() {
        return None;
    }
    let best = monitors
        .iter()
        .enumerate()
        .map(|(i, m)| (i, m.bounds.overlap_area(&r)))
        .max_by_key(|&(_, a)| a)?;
    if best.1 > 0 {
        return Some(best.0);
    }
    let (cx, cy) = r.center();
    monitors
        .iter()
        .enumerate()
        .min_by_key(|(_, m)| {
            let nx = cx.clamp(m.bounds.left, m.bounds.right);
            let ny = cy.clamp(m.bounds.top, m.bounds.bottom);
            let (dx, dy) = ((cx - nx) as i64, (cy - ny) as i64);
            dx * dx + dy * dy
        })
        .map(|(i, _)| i)
}

fn clamp_axis(pos: i32, len: i32, lo: i32, hi: i32) -> i32 {
    if len >= hi - lo {
        lo
    } else {
        pos.clamp(lo, hi - len)
    }
}

/// Keep a square window fully inside the monitor it belongs to.
pub fn clamp_to_monitors(monitors: &[Monitor], x: i32, y: i32, size: i32) -> (i32, i32) {
    let Some(i) = monitor_for(monitors, Rect::new(x, y, size, size)) else {
        return (x, y);
    };
    let b = monitors[i].bounds;
    (
        clamp_axis(x, size, b.left, b.right),
        clamp_axis(y, size, b.top, b.bottom),
    )
}

/// Default placement: bottom-right corner of the monitor's work area.
pub fn default_position(m: &Monitor, size: i32) -> (i32, i32) {
    let margin = 24;
    let x = m.work.right - size - margin;
    let y = m.work.bottom - size - margin;
    (
        clamp_axis(x, size, m.bounds.left, m.bounds.right),
        clamp_axis(y, size, m.bounds.top, m.bounds.bottom),
    )
}

pub fn find_monitor<'a>(monitors: &'a [Monitor], name: &str) -> Option<&'a Monitor> {
    monitors
        .iter()
        .find(|m| !name.is_empty() && m.name == name)
        .or_else(|| monitors.iter().find(|m| m.primary))
        .or_else(|| monitors.first())
}

/// Move a position to the same relative spot on another monitor.
pub fn relocate(from: &Monitor, to: &Monitor, x: i32, y: i32, size: i32) -> (i32, i32) {
    let rel = |p: i32, lo: i32, span: i32| {
        let free = (span - size).max(1) as f32;
        ((p - lo) as f32 / free).clamp(0.0, 1.0)
    };
    let fx = rel(x, from.bounds.left, from.bounds.width());
    let fy = rel(y, from.bounds.top, from.bounds.height());
    let nx = to.bounds.left + (fx * (to.bounds.width() - size).max(0) as f32).round() as i32;
    let ny = to.bounds.top + (fy * (to.bounds.height() - size).max(0) as f32).round() as i32;
    (nx, ny)
}

pub fn opacity_to_alpha(opacity: f32) -> u8 {
    (opacity.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(windows)]
pub use platform::{enumerate_monitors, Overlay, OverlayEvent};

#[cfg(windows)]
mod platform {
    use super::*;
    use crate::win::{from_wide, wide};
    use crate::WINDOW_TITLE;
    use std::cell::RefCell;
    use std::mem::{size_of, zeroed};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    pub const OVERLAY_CLASS: &str = "boop_overlay_window";

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum OverlayEvent {
        Moved(i32, i32),
        DragFinished(i32, i32),
        DisplayChanged,
        OpenSettings,
        CloseRequested,
    }

    struct Drag {
        cursor: POINT,
        origin: (i32, i32),
    }

    struct WndState {
        events: Vec<OverlayEvent>,
        drag: Option<Drag>,
        locked: bool,
        click_through: bool,
        pos: (i32, i32),
    }

    thread_local! {
        static STATE: RefCell<WndState> = const { RefCell::new(WndState {
            events: Vec::new(),
            drag: None,
            locked: false,
            click_through: false,
            pos: (0, 0),
        }) };
    }

    fn to_rect(r: RECT) -> Rect {
        Rect {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }

    unsafe extern "system" fn monitor_cb(h: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        let list = &mut *(data as *mut Vec<Monitor>);
        let mut info: MONITORINFOEXW = zeroed();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(h, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO) != 0 {
            list.push(Monitor {
                name: from_wide(&info.szDevice),
                bounds: to_rect(info.monitorInfo.rcMonitor),
                work: to_rect(info.monitorInfo.rcWork),
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
        1
    }

    pub fn enumerate_monitors() -> Vec<Monitor> {
        let mut list: Vec<Monitor> = Vec::new();
        unsafe {
            EnumDisplayMonitors(
                null_mut(),
                null(),
                Some(monitor_cb),
                &mut list as *mut Vec<Monitor> as LPARAM,
            );
        }
        list.sort_by_key(|m| (!m.primary, m.bounds.left, m.bounds.top));
        list
    }

    struct Surface {
        dc: HDC,
        bitmap: HBITMAP,
        old: HGDIOBJ,
        bits: *mut u8,
        size: i32,
    }

    impl Surface {
        fn new(size: i32) -> Result<Surface, String> {
            unsafe {
                let dc = CreateCompatibleDC(null_mut());
                if dc.is_null() {
                    return Err("CreateCompatibleDC failed".into());
                }
                let mut bmi: BITMAPINFO = zeroed();
                bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
                bmi.bmiHeader.biWidth = size;
                bmi.bmiHeader.biHeight = -size;
                bmi.bmiHeader.biPlanes = 1;
                bmi.bmiHeader.biBitCount = 32;
                bmi.bmiHeader.biCompression = BI_RGB;
                let mut bits = null_mut();
                let bitmap = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                if bitmap.is_null() || bits.is_null() {
                    DeleteDC(dc);
                    return Err("CreateDIBSection failed".into());
                }
                let old = SelectObject(dc, bitmap);
                Ok(Surface {
                    dc,
                    bitmap,
                    old,
                    bits: bits as *mut u8,
                    size,
                })
            }
        }
    }

    impl Drop for Surface {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.dc, self.old);
                DeleteObject(self.bitmap);
                DeleteDC(self.dc);
            }
        }
    }

    pub struct Overlay {
        hwnd: HWND,
        surface: Surface,
        x: i32,
        y: i32,
        size: i32,
        alpha: u8,
        visible: bool,
        topmost: bool,
        click_through: bool,
        taskbar: bool,
        monitors: Vec<Monitor>,
    }

    fn ex_style(topmost: bool, click_through: bool, taskbar: bool) -> u32 {
        let mut s = WS_EX_LAYERED | WS_EX_NOACTIVATE;
        if topmost {
            s |= WS_EX_TOPMOST;
        }
        if click_through {
            s |= WS_EX_TRANSPARENT;
        }
        // A regular app window stays listed by window-capture tools.
        s |= if taskbar {
            WS_EX_APPWINDOW
        } else {
            WS_EX_TOOLWINDOW
        };
        s
    }

    impl Overlay {
        pub fn new(x: i32, y: i32, size: i32, icon: HICON) -> Result<Overlay, String> {
            unsafe {
                let hinst = GetModuleHandleW(null());
                let class = wide(OVERLAY_CLASS);
                let title = wide(WINDOW_TITLE);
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
                    return Err("RegisterClassExW failed for overlay".into());
                }
                let hwnd = CreateWindowExW(
                    ex_style(true, false, true),
                    class.as_ptr(),
                    title.as_ptr(),
                    WS_POPUP,
                    x,
                    y,
                    size,
                    size,
                    null_mut(),
                    null_mut(),
                    hinst,
                    null(),
                );
                if hwnd.is_null() {
                    return Err("CreateWindowExW failed for overlay".into());
                }
                STATE.with(|s| s.borrow_mut().pos = (x, y));
                Ok(Overlay {
                    hwnd,
                    surface: Surface::new(size)?,
                    x,
                    y,
                    size,
                    alpha: 255,
                    visible: false,
                    topmost: true,
                    click_through: false,
                    taskbar: true,
                    monitors: enumerate_monitors(),
                })
            }
        }

        pub fn hwnd(&self) -> HWND {
            self.hwnd
        }

        pub fn position(&self) -> (i32, i32) {
            (self.x, self.y)
        }

        pub fn monitors(&self) -> &[Monitor] {
            &self.monitors
        }

        pub fn refresh_monitors(&mut self) {
            self.monitors = enumerate_monitors();
            self.set_position(self.x, self.y);
        }

        pub fn take_events(&mut self) -> Vec<OverlayEvent> {
            let events = STATE.with(|s| std::mem::take(&mut s.borrow_mut().events));
            for e in &events {
                if let OverlayEvent::Moved(x, y) | OverlayEvent::DragFinished(x, y) = *e {
                    self.x = x;
                    self.y = y;
                }
            }
            events
        }

        pub fn is_dragging(&self) -> bool {
            STATE.with(|s| s.borrow().drag.is_some())
        }

        pub fn set_position(&mut self, x: i32, y: i32) {
            let (x, y) = clamp_to_monitors(&self.monitors, x, y, self.size);
            self.x = x;
            self.y = y;
            STATE.with(|s| s.borrow_mut().pos = (x, y));
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }

        pub fn set_size(&mut self, size: i32) -> Result<(), String> {
            if size == self.size {
                return Ok(());
            }
            self.surface = Surface::new(size)?;
            self.size = size;
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    0,
                    0,
                    size,
                    size,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            self.set_position(self.x, self.y);
            Ok(())
        }

        pub fn set_opacity(&mut self, opacity: f32) {
            let a = opacity_to_alpha(opacity);
            if a != self.alpha {
                self.alpha = a;
                self.commit();
            }
        }

        pub fn set_visible(&mut self, visible: bool) {
            if visible == self.visible {
                return;
            }
            self.visible = visible;
            unsafe {
                ShowWindow(self.hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
            if visible && self.topmost {
                self.apply_z();
            }
        }

        pub fn set_locked(&mut self, locked: bool) {
            STATE.with(|s| s.borrow_mut().locked = locked);
        }

        pub fn set_styles(&mut self, topmost: bool, click_through: bool, taskbar: bool) {
            if (topmost, click_through, taskbar) == (self.topmost, self.click_through, self.taskbar)
            {
                return;
            }
            let taskbar_changed = taskbar != self.taskbar;
            self.topmost = topmost;
            self.click_through = click_through;
            self.taskbar = taskbar;
            STATE.with(|s| s.borrow_mut().click_through = click_through);
            unsafe {
                if taskbar_changed && self.visible {
                    ShowWindow(self.hwnd, SW_HIDE);
                }
                SetWindowLongPtrW(
                    self.hwnd,
                    GWL_EXSTYLE,
                    ex_style(topmost, click_through, taskbar) as isize,
                );
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
                if taskbar_changed && self.visible {
                    ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                }
            }
            self.apply_z();
        }

        fn apply_z(&self) {
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    if self.topmost {
                        HWND_TOPMOST
                    } else {
                        HWND_NOTOPMOST
                    },
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }

        /// Re-assert topmost status, which some fullscreen apps displace.
        pub fn keep_on_top(&self) {
            if self.visible && self.topmost {
                self.apply_z();
            }
        }

        /// Upload a premultiplied BGRA frame.
        pub fn present(&mut self, bgra: &[u8]) {
            let len = (self.surface.size * self.surface.size * 4) as usize;
            if bgra.len() != len {
                return;
            }
            unsafe {
                GdiFlush();
                std::ptr::copy_nonoverlapping(bgra.as_ptr(), self.surface.bits, len);
            }
            self.commit();
        }

        fn commit(&self) {
            unsafe {
                let dst = POINT {
                    x: self.x,
                    y: self.y,
                };
                let size = SIZE {
                    cx: self.size,
                    cy: self.size,
                };
                let src = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: self.alpha,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                // While dragging, let the window keep its live position.
                let dst_ptr = if self.is_dragging() {
                    null()
                } else {
                    &dst as *const POINT
                };
                if UpdateLayeredWindow(
                    self.hwnd,
                    null_mut(),
                    dst_ptr,
                    &size,
                    self.surface.dc,
                    &src,
                    0,
                    &blend,
                    ULW_ALPHA,
                ) == 0
                {
                    tracing::warn!("UpdateLayeredWindow failed: {}", GetLastError());
                }
            }
        }
    }

    impl Drop for Overlay {
        fn drop(&mut self) {
            unsafe { DestroyWindow(self.hwnd) };
        }
    }

    fn cursor() -> POINT {
        let mut p = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut p) };
        p
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            WM_LBUTTONDOWN => {
                let start = STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    if s.locked || s.click_through {
                        return false;
                    }
                    s.drag = Some(Drag {
                        cursor: cursor(),
                        origin: s.pos,
                    });
                    true
                });
                if start {
                    SetCapture(hwnd);
                }
                0
            }
            WM_MOUSEMOVE => {
                let moved = STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    let d = s.drag.as_ref()?;
                    let c = cursor();
                    let p = (d.origin.0 + c.x - d.cursor.x, d.origin.1 + c.y - d.cursor.y);
                    s.pos = p;
                    s.events.push(OverlayEvent::Moved(p.0, p.1));
                    Some(p)
                });
                if let Some((x, y)) = moved {
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        x,
                        y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                0
            }
            WM_LBUTTONUP => {
                if STATE.with(|s| s.borrow().drag.is_some()) {
                    ReleaseCapture();
                }
                0
            }
            WM_CAPTURECHANGED => {
                STATE.with(|s| {
                    let mut s = s.borrow_mut();
                    if s.drag.take().is_some() {
                        let (x, y) = s.pos;
                        s.events.push(OverlayEvent::DragFinished(x, y));
                    }
                });
                0
            }
            WM_LBUTTONDBLCLK => {
                STATE.with(|s| s.borrow_mut().events.push(OverlayEvent::OpenSettings));
                0
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                STATE.with(|s| s.borrow_mut().events.push(OverlayEvent::DisplayChanged));
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            // The overlay is sized in physical pixels, so ignore DPI-driven resizing.
            WM_DPICHANGED => 0,
            WM_CLOSE => {
                STATE.with(|s| s.borrow_mut().events.push(OverlayEvent::CloseRequested));
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(name: &str, x: i32, primary: bool) -> Monitor {
        Monitor {
            name: name.into(),
            bounds: Rect::new(x, 0, 1920, 1080),
            work: Rect::new(x, 0, 1920, 1040),
            primary,
        }
    }

    #[test]
    fn clamps_into_visible_monitor() {
        let ms = vec![mon("A", 0, true), mon("B", 1920, false)];
        assert_eq!(clamp_to_monitors(&ms, -500, -500, 300), (0, 0));
        assert_eq!(clamp_to_monitors(&ms, 5000, 2000, 300), (3840 - 300, 780));
        assert_eq!(clamp_to_monitors(&ms, 2000, 100, 300), (2000, 100));
        assert_eq!(clamp_to_monitors(&[], 7, 8, 300), (7, 8));
    }

    #[test]
    fn default_and_relocation() {
        let ms = vec![mon("A", 0, true), mon("B", -1920, false)];
        let (x, y) = default_position(&ms[0], 300);
        assert_eq!((x, y), (1920 - 324, 1040 - 324));
        let (nx, ny) = relocate(&ms[0], &ms[1], x, y, 300);
        assert_eq!((nx, ny), (x - 1920, y));
        assert_eq!(find_monitor(&ms, "B").unwrap().name, "B");
        assert_eq!(find_monitor(&ms, "missing").unwrap().name, "A");
    }

    #[test]
    fn oversized_window_pins_to_origin() {
        let ms = vec![mon("A", 0, true)];
        assert_eq!(clamp_to_monitors(&ms, 100, 100, 2000), (0, 0));
    }
}
