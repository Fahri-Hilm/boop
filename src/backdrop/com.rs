//! Minimal raw COM helpers shared by the media loaders.

use std::ffi::c_void;
use std::ptr::null_mut;

use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize};

pub type Raw = *mut c_void;

pub const fn guid(v: u128) -> GUID {
    GUID::from_u128(v)
}

pub fn check(hr: HRESULT, what: &str) -> Result<(), String> {
    if hr < 0 {
        Err(format!("{what} failed (0x{:08X})", hr as u32))
    } else {
        Ok(())
    }
}

/// Owned COM interface pointer. Releases on drop.
pub struct Com(Raw);

impl Com {
    /// Wrap a pointer produced by a COM out-parameter.
    pub unsafe fn from_raw(p: Raw, what: &str) -> Result<Com, String> {
        if p.is_null() {
            Err(format!("{what} returned no object"))
        } else {
            Ok(Com(p))
        }
    }

    /// Call a COM function that fills an out-pointer.
    pub unsafe fn create(what: &str, f: impl FnOnce(*mut Raw) -> HRESULT) -> Result<Com, String> {
        let mut p = null_mut();
        let hr = f(&mut p);
        if hr < 0 {
            if !p.is_null() {
                drop(Com(p));
            }
            check(hr, what)?;
        }
        Com::from_raw(p, what)
    }

    pub fn raw(&self) -> Raw {
        self.0
    }

    /// Fetch vtable entry `index` as function pointer type `F`.
    ///
    /// # Safety
    /// `F` must be an `extern "system" fn` matching the method at `index`.
    pub unsafe fn method<F: Copy>(&self, index: usize) -> F {
        debug_assert_eq!(std::mem::size_of::<F>(), std::mem::size_of::<usize>());
        let vtbl = *(self.0 as *const *const usize);
        let entry = *vtbl.add(index);
        std::mem::transmute_copy::<usize, F>(&entry)
    }

    pub unsafe fn query(&self, iid: &GUID) -> Option<Com> {
        let qi: unsafe extern "system" fn(Raw, *const GUID, *mut Raw) -> HRESULT = self.method(0);
        // Probed per video frame, so a miss must not allocate an error string.
        let mut p = null_mut();
        let hr = qi(self.0, iid, &mut p);
        let found = (!p.is_null()).then(|| Com(p));
        if hr < 0 {
            None
        } else {
            found
        }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            let release: unsafe extern "system" fn(Raw) -> u32 = self.method(2);
            release(self.0);
        }
    }
}

/// Invoke a COM method by vtable index.
macro_rules! com_call {
    ($obj:expr, $idx:expr, fn($($t:ty),*) $(, $arg:expr)* $(,)?) => {{
        let obj = $obj;
        let f: unsafe extern "system" fn(*mut ::core::ffi::c_void $(, $t)*) -> i32 = obj.method($idx);
        f(obj.raw() $(, $arg)*)
    }};
}
pub(crate) use com_call;

/// Per-thread COM initialization guard.
pub struct ComInit {
    owned: bool,
}

impl ComInit {
    pub fn new(mode: u32) -> Result<ComInit, String> {
        let hr = unsafe { CoInitializeEx(std::ptr::null(), mode) };
        if hr == RPC_E_CHANGED_MODE {
            return Ok(ComInit { owned: false });
        }
        check(hr, "CoInitializeEx")?;
        Ok(ComInit { owned: true })
    }
}

impl Drop for ComInit {
    fn drop(&mut self) {
        if self.owned {
            unsafe { CoUninitialize() };
        }
    }
}

/// Layout-compatible PROPVARIANT for simple integer values.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PropVariant {
    pub vt: u16,
    pub reserved: [u16; 3],
    pub value: u64,
    #[cfg(target_pointer_width = "64")]
    pub _pad: u64,
}

impl PropVariant {
    pub fn zeroed() -> Self {
        unsafe { std::mem::zeroed() }
    }

    pub fn i64(v: i64) -> Self {
        let mut p = Self::zeroed();
        p.vt = 20; // VT_I8
        p.value = v as u64;
        p
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
