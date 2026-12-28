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
            info.ptMinTrackSize = POINT { x: (780.0 * ppp) as i32, y: (520.0 * ppp) as i32 };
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
                // Coalesce bursts of pointer motion into a single event.
                if let Some(Event::PointerMoved(last)) = h.events.last_mut() {
                    *last = p;
                } else {
                    h.events.push(Event::PointerMoved(p));
                }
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
                egui::CursorIcon::NotAllowed | egui::CursorIcon::NoDrop => IDC_NO,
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
        let r0 = &self.px[y0 * self.w..y0 * self.w + self.w];
        let r1 = &self.px[y1 * self.w..y1 * self.w + self.w];
        let (a, b, c, d) = (r0[x0], r0[x1], r1[x0], r1[x1]);
        if a == b && a == c && a == d {
            return a.map(u32::from);
        }
        let (w00, w10, w01, w11) = ((256 - ax) * (256 - ay), ax * (256 - ay), (256 - ax) * ay, ax * ay);
        let mut out = [0u32; 4];
        for i in 0..4 {
            out[i] = (a[i] as u32 * w00 + b[i] as u32 * w10 + c[i] as u32 * w01 + d[i] as u32 * w11) >> 16;
        }
        out
    }
}

#[inline]
fn mul(a: u32, b: u32) -> u32 {
    let t = a * b + 128;
    (t + (t >> 8)) >> 8
}

#[inline(always)]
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
    // Scale red and blue together in two 16-bit lanes.
    let rb = (d & 0x00FF_00FF) * inv + 0x0080_0080;
    let rb = ((rb + ((rb >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF;
    let rb = rb + ((r << 16) | b);
    let rb = (rb | (((rb >> 8) & 0x0001_0001) * 0xFF)) & 0x00FF_00FF;
    let dg = (g + mul((d >> 8) & 0xFF, inv)).min(255);
    *dst = 0xFF00_0000 | rb | (dg << 8);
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

    let fixed_tex = if flat_uv { tex.sample(va.uv.x, va.uv.y) } else { [0; 4] };
    if (flat_uv && fixed_tex[3] == 0) || (flat_color && va.color.a() == 0) {
        return;
    }
    let white = fixed_tex == [255; 4];
    let fixed_col = va.color.to_array().map(u32::from);
    let solid_px = solid.map_or(0, |s| 0xFF00_0000 | (s[0] << 16) | (s[1] << 8) | s[2]);

    let inv_area = 1.0 / area as f32;
    let (s0, s1, s2) = (-(c.1 - b.1) * 16, -(a.1 - c.1) * 16, -(b.1 - a.1) * 16);
    let start = (minx * 16 + 8, miny * 16 + 8);
    let mut r0 = edge(b, c, start);
    let mut r1 = edge(c, a, start);
    let mut r2 = edge(a, b, start);
    let (t0, t1, t2) = ((c.0 - b.0) * 16, (a.0 - c.0) * 16, (b.0 - a.0) * 16);
    let width = maxx - minx;

    // Narrow [lo, hi] to the pixels of this row that lie inside one edge.
    let clip_span = |v: i64, s: i64, lo: &mut i64, hi: &mut i64| {
        if s > 0 {
            if v < 0 {
                *lo = (*lo).max((-v + s - 1) / s);
            }
        } else if v < 0 {
            *hi = -1;
        } else if s < 0 {
            *hi = (*hi).min(v / -s);
        }
    };

    for y in miny..maxy {
        let (mut lo, mut hi) = (0i64, width - 1);
        clip_span(r0 + b0, s0, &mut lo, &mut hi);
        clip_span(r1 + b1, s1, &mut lo, &mut hi);
        clip_span(r2 + b2, s2, &mut lo, &mut hi);
        if lo <= hi {
            let row = y as usize * stride + minx as usize;
            let span = &mut buf[row + lo as usize..=row + hi as usize];
            if let Some(s) = solid {
                if s[3] >= 255 {
                    span.fill(solid_px);
                } else {
                    for dst in span {
                        blend(dst, s[0], s[1], s[2], s[3]);
                    }
                }
            } else {
                let (mut e0, mut e1, mut e2) = (r0 + s0 * lo, r1 + s1 * lo, r2 + s2 * lo);
                for dst in span {
                    let w0 = e0 as f32 * inv_area;
                    let w1 = e1 as f32 * inv_area;
                    let w2 = e2 as f32 * inv_area;
                    e0 += s0;
                    e1 += s1;
                    e2 += s2;
                    let t = if flat_uv {
                        fixed_tex
                    } else {
                        tex.sample(
                            va.uv.x * w0 + vb.uv.x * w1 + vc.uv.x * w2,
                            va.uv.y * w0 + vb.uv.y * w1 + vc.uv.y * w2,
                        )
                    };
                    if t[3] == 0 {
                        continue;
                    }
                    let col = if flat_color {
                        fixed_col
                    } else {
                        let mut o = [0u32; 4];
                        for i in 0..4 {
                            o[i] = ((ca[i] * w0 + cb[i] * w1 + cc[i] * w2 + 0.5) as u32).min(255);
                        }
                        o
                    };
                    if white {
                        blend(dst, col[0], col[1], col[2], col[3]);
                    } else {
                        blend(dst, mul(col[0], t[0]), mul(col[1], t[1]), mul(col[2], t[2]), mul(col[3], t[3]));
                    }
                }
            }
        }
        r0 += t0;
        r1 += t1;
        r2 += t2;
    }
}

/// Fingerprint of a tessellated frame so identical frames can skip rasterization.
fn frame_hash(prims: &[ClippedPrimitive], w: usize, h: usize, ppp: f32) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |v: u64| hash = (hash ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23);
    let pair = |a: f32, b: f32| ((a.to_bits() as u64) << 32) | b.to_bits() as u64;
    mix(((w as u64) << 32) | h as u64);
    mix(ppp.to_bits() as u64);
    for prim in prims {
        let r = prim.clip_rect;
        mix(pair(r.min.x, r.min.y));
        mix(pair(r.max.x, r.max.y));
        if let Primitive::Mesh(mesh) = &prim.primitive {
            mix(match mesh.texture_id {
                TextureId::Managed(i) => i,
                TextureId::User(i) => !i,
            });
            mix(((mesh.vertices.len() as u64) << 32) | mesh.indices.len() as u64);
            for v in &mesh.vertices {
                mix(pair(v.pos.x, v.pos.y));
                mix(pair(v.uv.x, v.uv.y));
                mix(u32::from_le_bytes(v.color.to_array()) as u64);
            }
            for i in mesh.indices.chunks(2) {
                mix(((i[0] as u64) << 32) | i.get(1).copied().unwrap_or(0) as u64);
            }
        }
    }
    hash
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
        // Windows 11 caption tinting; older versions ignore these attributes.
        let caption: u32 = (clear.r() as u32) | ((clear.g() as u32) << 8) | ((clear.b() as u32) << 16);
        DwmSetWindowAttribute(hwnd, 35, &caption as *const u32 as *const _, 4);
        let border: u32 = 0x0028_3D5A;
        DwmSetWindowAttribute(hwnd, 34, &border as *const u32 as *const _, 4);

        let dpi = GetDpiForWindow(hwnd).max(96) as f32;
        let ppp = dpi / 96.0;
        host(|h| h.ppp = ppp);
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let ww = ((980.0 * ppp) as i32).min(sw - 40);
        let wh = ((720.0 * ppp) as i32).min(sh - 80);
        SetWindowPos(hwnd, null_mut(), (sw - ww) / 2, ((sh - wh) / 2).max(0), ww, wh, SWP_NOZORDER | SWP_NOACTIVATE);

        let ctx = egui::Context::default();
        setup(&ctx);
        let mut raster = Rasterizer::new();
        let start = Instant::now();
        let mut next_paint = Instant::now();
        let mut last_paint = Instant::now();
        let mut last_hash: Option<u64> = None;
        let mut shown = false;
        const FRAME: Duration = Duration::from_millis(16);
        on_created(hwnd as isize);

        loop {
            let mut msg: MSG = zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let (closed, dirty, has_events, motion_only, w, h, ppp) = host(|h| {
                let motion_only = h.captures.is_empty()
                    && h.events.iter().all(|e| matches!(e, Event::PointerMoved(_) | Event::MouseWheel { .. }));
                (h.closed, h.dirty, !h.events.is_empty() || !h.captures.is_empty(), motion_only, h.width, h.height, h.ppp)
            })
            .unwrap_or((true, false, false, false, 0, 0, 1.0));
            if closed {
                break;
            }
            let now = Instant::now();
            // Clicks and keys repaint at once; motion is paced to about 60 fps.
            let input_due = has_events && (!motion_only || now >= last_paint + FRAME);
            if has_events && !input_due {
                next_paint = next_paint.min(last_paint + FRAME);
            }
            if w > 0 && h > 0 && (dirty || input_due || now >= next_paint) {
                last_paint = now;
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
                let hash = frame_hash(&prims, w as usize, h as usize, out.pixels_per_point);
                let changed = last_hash != Some(hash) || !out.textures_delta.set.is_empty();
                if changed {
                    raster.paint(w as usize, h as usize, clear, &prims, out.pixels_per_point);
                    last_hash = Some(hash);
                }
                raster.free_textures(&out.textures_delta);
                if changed || dirty {
                    present(hwnd, &raster);
                }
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
                let refresh = if focused { result.1 } else { result.1.max(Duration::from_millis(1000)) };
                let delay = egui_delay.min(refresh).max(FRAME);
                next_paint = (last_paint + delay).max(Instant::now());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_blend_matches_per_channel() {
        for d in [0xFF00_0000u32, 0xFF14_1315, 0xFFFF_FFFF, 0xFF80_40C0] {
            for a in (1..255).step_by(7) {
                for c in [0, a / 2, a, 255] {
                    let mut out = d;
                    blend(&mut out, c, c, c, a);
                    let ch = |s: u32| (c + mul((d >> s) & 0xFF, 255 - a)).min(255);
                    let want = 0xFF00_0000 | (ch(16) << 16) | (ch(8) << 8) | ch(0);
                    assert_eq!(out, want);
                }
            }
        }
    }

    #[test]
    fn quad_is_filled_exactly_once() {
        let tex = Texture { w: 1, h: 1, px: vec![[255; 4]] };
        let color = Color32::from_rgba_premultiplied(40, 40, 40, 100);
        let v = |x: f32, y: f32| egui::epaint::Vertex { pos: Pos2::new(x, y), uv: Pos2::ZERO, color };
        let q = [v(2.0, 2.0), v(18.0, 2.0), v(18.0, 14.0), v(2.0, 14.0)];
        let mut buf = vec![0xFF00_0000u32; 20 * 16];
        raster_triangle(&mut buf, 20, (0, 0, 20, 16), [&q[0], &q[1], &q[2]], &tex, 1.0);
        raster_triangle(&mut buf, 20, (0, 0, 20, 16), [&q[0], &q[2], &q[3]], &tex, 1.0);
        for y in 0..16 {
            for x in 0..20 {
                let inside = (2..18).contains(&x) && (2..14).contains(&y);
                assert_eq!(buf[y * 20 + x], if inside { 0xFF28_2828 } else { 0xFF00_0000 }, "{x},{y}");
            }
        }
    }
}
