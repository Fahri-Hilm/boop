//! Small Win32 helpers.

use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::assets::RgbaImage;
use crate::WINDOW_TITLE;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn enable_dpi_awareness() {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub fn show_error(msg: &str) {
    let text = wide(msg);
    let title = wide(WINDOW_TITLE);
    unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}

/// Named mutex that keeps a single boop instance per user session.
pub struct SingleInstance(HANDLE);

impl SingleInstance {
    pub fn acquire() -> Option<SingleInstance> {
        let name = wide("Local\\boop.FJ_Dev.single_instance");
        unsafe {
            let h = CreateMutexW(null(), 0, name.as_ptr());
            if h.is_null() {
                return Some(SingleInstance(h));
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(h);
                return None;
            }
            Some(SingleInstance(h))
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseHandle(self.0) };
        }
    }
}

pub struct Icon(pub HICON);

impl Icon {
    /// Build an HICON from straight RGBA pixels, downscaled to `size`.
    pub fn from_rgba(img: &RgbaImage, size: u32) -> Option<Icon> {
        let size = size.max(1);
        unsafe {
            let mut bmi: BITMAPINFO = zeroed();
            bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = size as i32;
            bmi.bmiHeader.biHeight = -(size as i32);
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut bits = null_mut();
            let color =
                CreateDIBSection(null_mut(), &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if color.is_null() || bits.is_null() {
                return None;
            }
            let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (size * size * 4) as usize);
            let scaled = downscale_rgba(img, size);
            for (d, s) in dst
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(scaled.chunks_exact(4))
            {
                d.copy_from_slice(&[s[2], s[1], s[0], s[3]]);
            }
            let stride = (size.div_ceil(16) * 2) as usize;
            let mask_bits = vec![0u8; stride * size as usize];
            let mask = CreateBitmap(
                size as i32,
                size as i32,
                1,
                1,
                mask_bits.as_ptr() as *const _,
            );
            let info = ICONINFO {
                fIcon: 1,
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask,
                hbmColor: color,
            };
            let icon = CreateIconIndirect(&info);
            DeleteObject(color);
            DeleteObject(mask);
            (!icon.is_null()).then_some(Icon(icon))
        }
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        unsafe { DestroyIcon(self.0) };
    }
}

fn downscale_rgba(img: &RgbaImage, size: u32) -> Vec<u8> {
    let mut out = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        let y0 = y * img.height / size;
        let y1 = ((y + 1) * img.height / size).max(y0 + 1).min(img.height);
        for x in 0..size {
            let x0 = x * img.width / size;
            let x1 = ((x + 1) * img.width / size).max(x0 + 1).min(img.width);
            let mut acc = [0u64; 4];
            let mut n = 0u64;
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let i = ((yy * img.width + xx) * 4) as usize;
                    let p = &img.pixels[i..i + 4];
                    let a = p[3] as u64;
                    acc[0] += p[0] as u64 * a;
                    acc[1] += p[1] as u64 * a;
                    acc[2] += p[2] as u64 * a;
                    acc[3] += a;
                    n += 1;
                }
            }
            let o = ((y * size + x) * 4) as usize;
            if acc[3] > 0 {
                for c in 0..3 {
                    out[o + c] = (acc[c] / acc[3]) as u8;
                }
                out[o + 3] = (acc[3] / n) as u8;
            }
        }
    }
    out
}
