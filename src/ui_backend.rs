//! Minimal Win32 host and software rasterizer for egui.
//!
//! Owning the window directly lets the settings UI be created and fully released
//! any number of times without touching the overlay's Raw Input registration.

use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use egui::epaint::{ClippedPrimitive, ImageData, Primitive};
use egui::{Color32, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, TextureId, Vec2};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetDC, ReleaseDC, SetDIBitsToDevice, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, PAINTSTRUCT,
};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL,
    VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::win::{wide, WINDOW_TITLE};

const WM_MOUSELEAVE: u32 = 0x02A3;
pub const WM_UI_FOCUS: u32 = WM_APP + 10;
pub const WM_UI_CLOSE: u32 = WM_APP + 11;

/// A raw key press observed by the settings window, used only for hotkey rebinding.
#[derive(Debug, Clone, Copy)]
pub struct KeyCapture {
    pub vk: u32,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

#[derive(Default)]
struct HostState {
    events: Vec<Event>,
    captures: Vec<KeyCapture>,
    capturing: bool,
    ppp: f32,
    closed: bool,
    dirty: bool,
    focused: bool,
    tracking: bool,
    surrogate: Option<u16>,
    cursor: egui::CursorIcon,
    width: i32,
    height: i32,
}

thread_local! {
    static HOST: RefCell<HostState> = RefCell::new(HostState::default());
}

fn host<R>(f: impl FnOnce(&mut HostState) -> R) -> Option<R> {
    HOST.with(|h| h.try_borrow_mut().ok().map(|mut h| f(&mut h)))
}

fn down(vk: u16) -> bool {
    unsafe { GetKeyState(vk as i32) < 0 }
}

fn modifiers() -> Modifiers {
    let ctrl = down(VK_CONTROL);
    Modifiers {
        alt: down(VK_MENU),
        ctrl,
        shift: down(VK_SHIFT),
        mac_cmd: false,
        command: ctrl,
    }
}

fn map_key(vk: u32) -> Option<Key> {
    Some(match vk {
        0x08 => Key::Backspace,
        0x09 => Key::Tab,
        0x0D => Key::Enter,
        0x1B => Key::Escape,
        0x20 => Key::Space,
        0x21 => Key::PageUp,
        0x22 => Key::PageDown,
        0x23 => Key::End,
        0x24 => Key::Home,
        0x25 => Key::ArrowLeft,
        0x26 => Key::ArrowUp,
        0x27 => Key::ArrowRight,
        0x28 => Key::ArrowDown,
        0x2D => Key::Insert,
        0x2E => Key::Delete,
        0x30..=0x39 | 0x41..=0x5A => return Key::from_name(&(vk as u8 as char).to_string()),
        0x70..=0x7B => return Key::from_name(&format!("F{}", vk - 0x70 + 1)),
        _ => return None,
    })
}

fn clipboard_get(hwnd: HWND) -> Option<String> {
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return None;
        }
        let mut out = None;
        let h = GetClipboardData(CF_UNICODETEXT as u32);
        if !h.is_null() {
            let p = GlobalLock(h) as *const u16;
            if !p.is_null() {
                let mut len = 0;
                while *p.add(len) != 0 && len < 1 << 20 {
                    len += 1;
                }
                out = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, len)));
                GlobalUnlock(h);
            }
        }
        CloseClipboard();
        out
    }
}

fn clipboard_set(hwnd: HWND, text: &str) {
    let w = wide(text);
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return;
        }
        EmptyClipboard();
        let h = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
        if !h.is_null() {
            let p = GlobalLock(h) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
                GlobalUnlock(h);
                SetClipboardData(CF_UNICODETEXT as u32, h);
            }
        }
        CloseClipboard();
    }
}

fn mouse_pos(lparam: LPARAM, ppp: f32) -> Pos2 {
    let x = (lparam & 0xFFFF) as i16 as f32;
    let y = ((lparam >> 16) & 0xFFFF) as i16 as f32;
    Pos2::new(x / ppp, y / ppp)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CLOSE | WM_UI_CLOSE => {
            host(|h| h.closed = true);
            0
        }
        WM_UI_FOCUS => {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
            0
        }
        WM_SIZE => {
            host(|h| {
                h.width = (lparam & 0xFFFF) as i32;
                h.height = ((lparam >> 16) & 0xFFFF) as i32;
                h.dirty = true;
            });
            0
        }
        WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut MINMAXINFO);
            let ppp = host(|h| h.ppp).unwrap_or(1.0).max(1.0);
            info.ptMinTrackSize = POINT { x: (640.0 * ppp) as i32, y: (460.0 * ppp) as i32 };
            0
        }
        WM_DPICHANGED => {
            let dpi = (wparam & 0xFFFF) as f32;
            host(|h| {
                h.ppp = dpi / 96.0;
                h.dirty = true;
            });
            let r = &*(lparam as *const RECT);
            SetWindowPos(hwnd, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            BeginPaint(hwnd, &mut ps);
            EndPaint(hwnd, &ps);
            host(|h| h.dirty = true);
            0
        }
        WM_ERASEBKGND => 1,
        WM_SETFOCUS | WM_KILLFOCUS => {
            let f = msg == WM_SETFOCUS;
            host(|h| {
                h.focused = f;
                h.events.push(Event::WindowFocused(f));
            });
            0
        }
        WM_MOUSEMOVE => {
            let need_track = host(|h| {
                let p = mouse_pos(lparam, h.ppp);
                h.events.push(Event::PointerMoved(p));
                !std::mem::replace(&mut h.tracking, true)
            })
            .unwrap_or(false);
            if need_track {
                let mut t = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut t);
            }
            0
        }
        WM_MOUSELEAVE => {
            host(|h| {
                h.tracking = false;
                h.events.push(Event::PointerGone);
            });
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP => {
            let (button, pressed) = match msg {
                WM_LBUTTONDOWN => (PointerButton::Primary, true),
                WM_LBUTTONUP => (PointerButton::Primary, false),
                WM_RBUTTONDOWN => (PointerButton::Secondary, true),
                WM_RBUTTONUP => (PointerButton::Secondary, false),
                WM_MBUTTONDOWN => (PointerButton::Middle, true),
                _ => (PointerButton::Middle, false),
            };
            if pressed {
                SetCapture(hwnd);
            } else {
                ReleaseCapture();
            }
            let m = modifiers();
            host(|h| {
                let pos = mouse_pos(lparam, h.ppp);
                h.events.push(Event::PointerButton { pos, button, pressed, modifiers: m });
            });
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as f32 / 120.0;
            let m = modifiers();
            host(|h| {
                h.events.push(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: Vec2::new(0.0, delta),
                    modifiers: m,
                })
            });
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
            let pressed = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let vk = wparam as u32;
            let m = modifiers();
            let capturing = host(|h| h.capturing).unwrap_or(false);
            if capturing {
                let is_mod = matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5);
                if pressed && !is_mod {
                    let cap = KeyCapture {
                        vk,
                        ctrl: m.ctrl,
                        alt: m.alt,
                        shift: m.shift,
                        win: down(VK_LWIN) || down(VK_RWIN),
                    };
                    host(|h| h.captures.push(cap));
                }
                return 0;
            }
            if let Some(key) = map_key(vk) {
                let mut evs = Vec::new();
                if pressed && m.ctrl && !m.alt {
                    match key {
                        Key::C => evs.push(Event::Copy),
                        Key::X => evs.push(Event::Cut),
                        Key::V => {
                            if let Some(t) = clipboard_get(hwnd) {
                                evs.push(Event::Paste(t.replace("\r\n", "\n")));
                            }
                        }
                        _ => {}
                    }
                }
                evs.push(Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: pressed && (lparam & (1 << 30)) != 0,
                    modifiers: m,
                });
                host(|h| h.events.extend(evs));
            }
            if msg == WM_SYSKEYDOWN && vk == 0x73 {
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            if msg == WM_SYSKEYDOWN || msg == WM_SYSKEYUP {
                return 0;
            }
            0
        }
        WM_CHAR => {
            let c = wparam as u16;
            host(|h| {
                if h.capturing {
                    return;
                }
                let ch = if (0xD800..0xDC00).contains(&c) {
                    h.surrogate = Some(c);
                    None
                } else if (0xDC00..0xE000).contains(&c) {
                    h.surrogate
                        .take()
                        .and_then(|hi| char::decode_utf16([hi, c]).next().and_then(|r| r.ok()))
                } else {
                    char::from_u32(c as u32)
                };
                if let Some(ch) = ch {
                    if !ch.is_control() {
                        h.events.push(Event::Text(ch.to_string()));
                    }
                }
            });
            0
        }
        WM_SYSCHAR => 0,
        WM_SETCURSOR if (lparam & 0xFFFF) as u32 == HTCLIENT => {
            let c = host(|h| h.cursor).unwrap_or_default();
            let id = match c {
                egui::CursorIcon::PointingHand => IDC_HAND,
                egui::CursorIcon::Text => IDC_IBEAM,
                egui::CursorIcon::ResizeHorizontal => IDC_SIZEWE,
                egui::CursorIcon::ResizeVertical => IDC_SIZENS,
                egui::CursorIcon::Grab | egui::CursorIcon::Grabbing | egui::CursorIcon::Move => IDC_SIZEALL,
                _ => IDC_ARROW,
            };
            SetCursor(LoadCursorW(null_mut(), id));
            1
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

struct Texture {
    w: usize,
    h: usize,
    px: Vec<[u8; 4]>,
}

impl Texture {
    fn apply(&mut self, delta: &egui::epaint::ImageDelta) {
        let [w, h] = delta.image.size();
        let pixels: Vec<[u8; 4]> = match &delta.image {
            ImageData::Color(c) => c.pixels.iter().map(|p| p.to_array()).collect(),
            ImageData::Font(f) => f.srgba_pixels(None).map(|p| p.to_array()).collect(),
        };
        match delta.pos {
            None => {
                self.w = w;
                self.h = h;
                self.px = pixels;
            }
            Some([x0, y0]) => {
                for y in 0..h {
                    if y0 + y >= self.h || x0 + w > self.w {
                        break;
                    }
                    let d = (y0 + y) * self.w + x0;
                    self.px[d..d + w].copy_from_slice(&pixels[y * w..y * w + w]);
                }
            }
        }
    }

    #[inline]
    fn sample(&self, u: f32, v: f32) -> [u32; 4] {
        let fx = (u * self.w as f32 - 0.5).clamp(0.0, (self.w - 1) as f32);
        let fy = (v * self.h as f32 - 0.5).clamp(0.0, (self.h - 1) as f32);
        let x0 = fx as usize;
        let y0 = fy as usize;
        let x1 = (x0 + 1).min(self.w - 1);
        let y1 = (y0 + 1).min(self.h - 1);
        let ax = ((fx - x0 as f32) * 256.0) as u32;
        let ay = ((fy - y0 as f32) * 256.0) as u32;
        let a = self.px[y0 * self.w + x0];
        let b = self.px[y0 * self.w + x1];
        let c = self.px[y1 * self.w + x0];
        let d = self.px[y1 * self.w + x1];
        let mut out = [0u32; 4];
        for i in 0..4 {
            let top = a[i] as u32 * (256 - ax) + b[i] as u32 * ax;
            let bot = c[i] as u32 * (256 - ax) + d[i] as u32 * ax;
            out[i] = (top * (256 - ay) + bot * ay) >> 16;
        }
        out
    }
}

#[inline]
fn mul(a: u32, b: u32) -> u32 {
    let t = a * b + 128;
    (t + (t >> 8)) >> 8
}

#[inline]
fn blend(dst: &mut u32, r: u32, g: u32, b: u32, a: u32) {
    if a == 0 {
        return;
    }
    if a >= 255 {
        *dst = 0xFF00_0000 | (r << 16) | (g << 8) | b;
        return;
    }
    let inv = 255 - a;
    let d = *dst;
    let dr = (r + mul((d >> 16) & 0xFF, inv)).min(255);
    let dg = (g + mul((d >> 8) & 0xFF, inv)).min(255);
    let db = (b + mul(d & 0xFF, inv)).min(255);
    *dst = 0xFF00_0000 | (dr << 16) | (dg << 8) | db;
}

pub struct Rasterizer {
    textures: HashMap<TextureId, Texture>,
    pub w: usize,
    pub h: usize,
    pub buf: Vec<u32>,
}

impl Rasterizer {
    pub fn new() -> Self {
        Self { textures: HashMap::new(), w: 0, h: 0, buf: Vec::new() }
    }

    pub fn update_textures(&mut self, delta: &egui::TexturesDelta) {
        for (id, d) in &delta.set {
            self.textures
                .entry(*id)
                .or_insert_with(|| Texture { w: 0, h: 0, px: Vec::new() })
                .apply(d);
        }
    }

    pub fn free_textures(&mut self, delta: &egui::TexturesDelta) {
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    pub fn paint(&mut self, w: usize, h: usize, clear: Color32, prims: &[ClippedPrimitive], ppp: f32) {
        self.w = w;
        self.h = h;
        self.buf.resize(w * h, 0);
        let c = 0xFF00_0000 | ((clear.r() as u32) << 16) | ((clear.g() as u32) << 8) | clear.b() as u32;
        self.buf.fill(c);
        for prim in prims {
            let Primitive::Mesh(mesh) = &prim.primitive else { continue };
            let Some(tex) = self.textures.get(&mesh.texture_id) else { continue };
            if tex.w == 0 || tex.h == 0 {
                continue;
            }
            let clip = prim.clip_rect;
            let cx0 = ((clip.min.x * ppp).round().max(0.0) as usize).min(w);
            let cy0 = ((clip.min.y * ppp).round().max(0.0) as usize).min(h);
            let cx1 = ((clip.max.x * ppp).round().max(0.0) as usize).min(w);
            let cy1 = ((clip.max.y * ppp).round().max(0.0) as usize).min(h);
            if cx0 >= cx1 || cy0 >= cy1 {
                continue;
            }
            for tri in mesh.indices.chunks_exact(3) {
                let v = [&mesh.vertices[tri[0] as usize], &mesh.vertices[tri[1] as usize], &mesh.vertices[tri[2] as usize]];
                raster_triangle(&mut self.buf, w, (cx0, cy0, cx1, cy1), v, tex, ppp);
            }
        }
    }
}

fn raster_triangle(
    buf: &mut [u32],
    stride: usize,
    clip: (usize, usize, usize, usize),
    v: [&egui::epaint::Vertex; 3],
    tex: &Texture,
    ppp: f32,
) {
    // Fixed-point coordinates with a top-left fill rule to avoid double blending.
    const SUB: f32 = 16.0;
    let mut idx = [0usize, 1, 2];
    let p = v.map(|v| ((v.pos.x * ppp * SUB).round() as i64, (v.pos.y * ppp * SUB).round() as i64));
    let edge = |a: (i64, i64), b: (i64, i64), c: (i64, i64)| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let mut area = edge(p[0], p[1], p[2]);
    if area == 0 {
        return;
    }
    if area < 0 {
        idx.swap(1, 2);
        area = -area;
    }
    let (a, b, c) = (p[idx[0]], p[idx[1]], p[idx[2]]);
    let (va, vb, vc) = (v[idx[0]], v[idx[1]], v[idx[2]]);

    let minx = (a.0.min(b.0).min(c.0) / 16).max(clip.0 as i64);
    let miny = (a.1.min(b.1).min(c.1) / 16).max(clip.1 as i64);
    let maxx = ((a.0.max(b.0).max(c.0) + 15) / 16).min(clip.2 as i64);
    let maxy = ((a.1.max(b.1).max(c.1) + 15) / 16).min(clip.3 as i64);
    if minx >= maxx || miny >= maxy {
        return;
    }

    let bias = |s: (i64, i64), e: (i64, i64)| -> i64 {
        let (dx, dy) = (e.0 - s.0, e.1 - s.1);
        let top_left = (dy == 0 && dx > 0) || dy < 0;
        if top_left { 0 } else { -1 }
    };
    let (b0, b1, b2) = (bias(b, c), bias(c, a), bias(a, b));

    let flat_color = va.color == vb.color && va.color == vc.color;
    let flat_uv = va.uv == vb.uv && va.uv == vc.uv;
    let ca = va.color.to_array().map(|x| x as f32);
    let cb = vb.color.to_array().map(|x| x as f32);
    let cc = vc.color.to_array().map(|x| x as f32);

    let solid = if flat_color && flat_uv {
        let t = tex.sample(va.uv.x, va.uv.y);
        let col = va.color.to_array();
        let s = [mul(col[0] as u32, t[0]), mul(col[1] as u32, t[1]), mul(col[2] as u32, t[2]), mul(col[3] as u32, t[3])];
        if s[3] == 0 {
            return;
        }
        Some(s)
    } else {
        None
    };

    let inv_area = 1.0 / area as f32;
    let (s0, s1, s2) = (-(c.1 - b.1) * 16, -(a.1 - c.1) * 16, -(b.1 - a.1) * 16);
    let start = (minx * 16 + 8, miny * 16 + 8);
    let mut r0 = edge(b, c, start);
    let mut r1 = edge(c, a, start);
    let mut r2 = edge(a, b, start);
    let (t0, t1, t2) = ((c.0 - b.0) * 16, (a.0 - c.0) * 16, (b.0 - a.0) * 16);

    for y in miny..maxy {
        let (mut e0, mut e1, mut e2) = (r0, r1, r2);
        let row = y as usize * stride;
        let mut entered = false;
        for x in minx..maxx {
            if (e0 + b0) | (e1 + b1) | (e2 + b2) >= 0 {
                entered = true;
                let dst = &mut buf[row + x as usize];
                if let Some(s) = solid {
                    blend(dst, s[0], s[1], s[2], s[3]);
                } else {
                    let w0 = e0 as f32 * inv_area;
                    let w1 = e1 as f32 * inv_area;
                    let w2 = e2 as f32 * inv_area;
                    let t = if flat_uv {
                        tex.sample(va.uv.x, va.uv.y)
                    } else {
                        tex.sample(
                            va.uv.x * w0 + vb.uv.x * w1 + vc.uv.x * w2,
                            va.uv.y * w0 + vb.uv.y * w1 + vc.uv.y * w2,
                        )
                    };
                    if t[3] != 0 {
                        let mut o = [0u32; 4];
                        for i in 0..4 {
                            let col = if flat_color { ca[i] } else { ca[i] * w0 + cb[i] * w1 + cc[i] * w2 };
                            o[i] = mul((col + 0.5).clamp(0.0, 255.0) as u32, t[i]);
                        }
                        blend(dst, o[0], o[1], o[2], o[3]);
                    }
                }
            } else if entered {
                break;
            }
            e0 += s0;
            e1 += s1;
            e2 += s2;
        }
        r0 += t0;
        r1 += t1;
        r2 += t2;
    }
}

pub struct FrameInput {
    pub captures: Vec<KeyCapture>,
}

/// Run a settings window on the current thread until it is closed.
pub fn run_window(
    icon: isize,
    clear: Color32,
    on_created: impl FnOnce(isize),
    setup: impl FnOnce(&egui::Context),
    mut frame: impl FnMut(&egui::Context, FrameInput) -> (bool, Duration),
) -> Result<(), String> {
    unsafe {
        let hinst = GetModuleHandleW(null());
        let class = wide("boop_settings");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: icon as HICON,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
            hIconSm: icon as HICON,
        };
        RegisterClassExW(&wc);

        host(|h| {
            *h = HostState { ppp: 1.0, focused: true, dirty: true, ..Default::default() };
        });
        let title = wide(WINDOW_TITLE);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            900,
            680,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            return Err("could not create settings window".into());
        }
        let dark: i32 = 1;
        DwmSetWindowAttribute(hwnd, 20, &dark as *const i32 as *const _, 4);

        let dpi = GetDpiForWindow(hwnd).max(96) as f32;
        let ppp = dpi / 96.0;
        host(|h| h.ppp = ppp);
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let ww = ((920.0 * ppp) as i32).min(sw - 40);
        let wh = ((700.0 * ppp) as i32).min(sh - 80);
        SetWindowPos(hwnd, null_mut(), (sw - ww) / 2, ((sh - wh) / 2).max(0), ww, wh, SWP_NOZORDER | SWP_NOACTIVATE);

        let ctx = egui::Context::default();
        setup(&ctx);
        let mut raster = Rasterizer::new();
        let start = Instant::now();
        let mut next_paint = Instant::now();
        let mut shown = false;
        on_created(hwnd as isize);

        loop {
            let mut msg: MSG = zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let (closed, dirty, has_events, w, h, ppp) = host(|h| {
                (h.closed, h.dirty, !h.events.is_empty() || !h.captures.is_empty(), h.width, h.height, h.ppp)
            })
            .unwrap_or((true, false, false, 0, 0, 1.0));
            if closed {
                break;
            }
            let now = Instant::now();
            if w > 0 && h > 0 && (dirty || has_events || now >= next_paint) {
                let (events, captures, focused) =
                    host(|h| (std::mem::take(&mut h.events), std::mem::take(&mut h.captures), h.focused)).unwrap();
                host(|h| h.dirty = false);
                let mut raw = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w as f32 / ppp, h as f32 / ppp))),
                    max_texture_side: Some(4096),
                    time: Some(start.elapsed().as_secs_f64()),
                    modifiers: modifiers(),
                    events,
                    focused,
                    ..Default::default()
                };
                if let Some(vp) = raw.viewports.get_mut(&egui::ViewportId::ROOT) {
                    vp.native_pixels_per_point = Some(ppp);
                    vp.focused = Some(focused);
                }
                let mut input = Some(FrameInput { captures });
                let mut result = (false, Duration::from_millis(250));
                let out = ctx.run(raw, |ctx| {
                    let fi = input.take().unwrap_or(FrameInput { captures: Vec::new() });
                    result = frame(ctx, fi);
                });
                for cmd in &out.platform_output.commands {
                    if let egui::OutputCommand::CopyText(t) = cmd {
                        clipboard_set(hwnd, t);
                    }
                }
                host(|h| {
                    h.cursor = out.platform_output.cursor_icon;
                    h.capturing = result.0;
                });
                raster.update_textures(&out.textures_delta);
                let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
                raster.paint(w as usize, h as usize, clear, &prims, out.pixels_per_point);
                raster.free_textures(&out.textures_delta);
                present(hwnd, &raster);
                if !shown {
                    shown = true;
                    ShowWindow(hwnd, SW_SHOWNORMAL);
                    SetForegroundWindow(hwnd);
                    present(hwnd, &raster);
                }
                let egui_delay = out
                    .viewport_output
                    .get(&egui::ViewportId::ROOT)
                    .map(|v| v.repaint_delay)
                    .unwrap_or(Duration::MAX);
                let delay = egui_delay.min(result.1).max(Duration::from_millis(16));
                next_paint = Instant::now() + delay;
            }
            if w <= 0 || h <= 0 {
                host(|h| {
                    h.events.clear();
                    h.captures.clear();
                });
                next_paint = Instant::now() + Duration::from_millis(500);
            }
            let wait = next_paint.saturating_duration_since(Instant::now()).as_millis().min(1000) as u32;
            MsgWaitForMultipleObjects(0, null(), 0, wait.max(1), QS_ALLINPUT);
        }
        DestroyWindow(hwnd);
        host(|h| *h = HostState::default());
        Ok(())
    }
}

unsafe fn present(hwnd: HWND, r: &Rasterizer) {
    let mut bmi: BITMAPINFO = zeroed();
    bmi.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: r.w as i32,
        biHeight: -(r.h as i32),
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..zeroed()
    };
    let dc = GetDC(hwnd);
    SetDIBitsToDevice(dc, 0, 0, r.w as u32, r.h as u32, 0, 0, 0, r.h as u32, r.buf.as_ptr() as *const _, &bmi, DIB_RGB_COLORS);
    ReleaseDC(hwnd, dc);
}
