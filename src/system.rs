//! Windows integration: run at startup, self-updates and Explorer helpers.

use std::cmp::Ordering;
use std::ffi::{c_void, OsStr, OsString};
use std::fs;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS};
use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts, INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
    WINHTTP_QUERY_STATUS_CODE,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "boop";

const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const API_HOST: &str = "api.github.com";
const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/Fahri-Hilm/boop/releases/latest";
const RELEASE_PATH_PREFIX: &str = "/fahri-hilm/boop/releases/download/";

const STAGED_NAME: &str = "boop.exe.new";
const OLD_NAME: &str = "boop.exe.old";

const MAX_API_BYTES: usize = 2 * 1024 * 1024;
const MIN_EXE_BYTES: usize = 256 * 1024;
const MAX_EXE_BYTES: usize = 256 * 1024 * 1024;
const MAX_REDIRECTS: usize = 5;

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

fn os_error(code: u32) -> std::io::Error {
    std::io::Error::from_raw_os_error(code as i32)
}

// ---------------------------------------------------------------------------
// Run at startup
// ---------------------------------------------------------------------------

struct RegKey(HKEY);

impl Drop for RegKey {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

impl RegKey {
    fn open(subkey: &str, access: u32) -> Result<Self, u32> {
        let subkey = wide(subkey);
        let mut key: HKEY = null_mut();
        let status =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, access, &mut key) };
        if status == ERROR_SUCCESS {
            Ok(Self(key))
        } else {
            Err(status)
        }
    }

    fn create(subkey: &str, access: u32) -> Result<Self, u32> {
        let subkey = wide(subkey);
        let mut key: HKEY = null_mut();
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                access,
                null(),
                &mut key,
                null_mut(),
            )
        };
        if status == ERROR_SUCCESS {
            Ok(Self(key))
        } else {
            Err(status)
        }
    }
}

fn run_value_present(subkey: &str) -> bool {
    let Ok(key) = RegKey::open(subkey, KEY_QUERY_VALUE) else {
        return false;
    };
    let name = wide(RUN_VALUE);
    let mut kind = 0;
    let mut len = 0u32;
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name.as_ptr(),
            null(),
            &mut kind,
            null_mut(),
            &mut len,
        )
    };
    (status == ERROR_SUCCESS || status == ERROR_MORE_DATA) && len > 2
}

fn set_run_value(subkey: &str, enabled: bool) -> Result<(), String> {
    let name = wide(RUN_VALUE);
    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Could not locate the boop executable: {e}"))?;
        let mut command = OsString::from("\"");
        command.push(exe.as_os_str());
        command.push("\"");
        let data = wide(&command);
        let key = RegKey::create(subkey, KEY_SET_VALUE)
            .map_err(|e| format!("Could not open the startup registry key: {}", os_error(e)))?;
        let status = unsafe {
            RegSetValueExW(
                key.0,
                name.as_ptr(),
                0,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(format!("Could not enable startup: {}", os_error(status)));
        }
    } else {
        let key = match RegKey::open(subkey, KEY_SET_VALUE) {
            Ok(key) => key,
            Err(ERROR_FILE_NOT_FOUND) => return Ok(()),
            Err(e) => {
                return Err(format!(
                    "Could not open the startup registry key: {}",
                    os_error(e)
                ))
            }
        };
        let status = unsafe { RegDeleteValueW(key.0, name.as_ptr()) };
        if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
            return Err(format!("Could not disable startup: {}", os_error(status)));
        }
    }
    Ok(())
}

/// Whether boop is registered to start with Windows for the current user.
pub fn startup_enabled() -> bool {
    run_value_present(RUN_KEY)
}

/// Adds or removes the "boop" value under HKCU\...\CurrentVersion\Run.
pub fn set_startup(enabled: bool) -> Result<(), String> {
    let result = set_run_value(RUN_KEY, enabled);
    if let Err(e) = &result {
        tracing::warn!("{e}");
    }
    result
}

// ---------------------------------------------------------------------------
// Updater
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(String),
    Downloading,
    Ready,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Release {
    version: String,
    url: String,
}

#[derive(Default)]
struct Inner {
    state: UpdateState,
    release: Option<Release>,
    staged: Option<PathBuf>,
}

/// Checks GitHub for a newer release and installs it in place.
pub struct Updater {
    inner: Arc<Mutex<Inner>>,
}

fn lock(inner: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    inner.lock().unwrap_or_else(|e| e.into_inner())
}

impl Default for Updater {
    fn default() -> Self {
        Self::new()
    }
}

impl Updater {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner::default())),
        }
    }

    pub fn state(&self) -> UpdateState {
        lock(&self.inner).state.clone()
    }

    /// Check GitHub latest release in a background thread. Calls wake when state changes.
    pub fn check(&self, wake: impl Fn() + Send + Sync + 'static) {
        {
            let mut inner = lock(&self.inner);
            if matches!(
                inner.state,
                UpdateState::Checking | UpdateState::Downloading | UpdateState::Ready
            ) {
                return;
            }
            inner.state = UpdateState::Checking;
            inner.release = None;
        }
        wake();
        self.spawn(wake, || match fetch_latest_release() {
            Ok(Some(release)) => {
                tracing::info!("update available: {}", release.version);
                (
                    UpdateState::Available(release.version.clone()),
                    Some(release),
                    None,
                )
            }
            Ok(None) => (UpdateState::UpToDate, None, None),
            Err(e) => {
                tracing::warn!("update check failed: {e}");
                (UpdateState::Failed(e), None, None)
            }
        });
    }

    /// Download the available boop.exe asset in background and stage it.
    pub fn download(&self, wake: impl Fn() + Send + Sync + 'static) {
        let release = {
            let mut inner = lock(&self.inner);
            if !matches!(
                inner.state,
                UpdateState::Available(_) | UpdateState::Failed(_)
            ) {
                return;
            }
            let Some(release) = inner.release.clone() else {
                return;
            };
            inner.state = UpdateState::Downloading;
            release
        };
        wake();
        self.spawn(wake, move || match download_release(&release) {
            Ok(path) => {
                tracing::info!("update {} staged at {}", release.version, path.display());
                (UpdateState::Ready, Some(release), Some(path))
            }
            Err(e) => {
                tracing::warn!("update download failed: {e}");
                (UpdateState::Failed(e), Some(release), None)
            }
        });
    }

    fn spawn(
        &self,
        wake: impl Fn() + Send + Sync + 'static,
        job: impl FnOnce() -> (UpdateState, Option<Release>, Option<PathBuf>) + Send + 'static,
    ) {
        let inner = Arc::clone(&self.inner);
        let wake = Arc::new(wake);
        let thread_wake = Arc::clone(&wake);
        let spawned = thread::Builder::new()
            .name("boop-updater".into())
            .spawn(move || {
                let (state, release, staged) = job();
                {
                    let mut inner = lock(&inner);
                    inner.state = state;
                    inner.release = release;
                    inner.staged = staged;
                }
                thread_wake();
            });
        if let Err(e) = spawned {
            lock(&self.inner).state =
                UpdateState::Failed(format!("Could not start the update task: {e}"));
            wake();
        }
    }

    /// Replace the running exe with the staged one and relaunch. Caller should then quit.
    pub fn apply(&self) -> Result<(), String> {
        let mut inner = lock(&self.inner);
        let staged = match (&inner.state, &inner.staged) {
            (UpdateState::Ready, Some(path)) => path.clone(),
            _ => return Err("No downloaded update is ready to install".into()),
        };
        let exe = std::env::current_exe()
            .map_err(|e| format!("Could not locate the boop executable: {e}"))?;
        if let Err(e) = swap_and_relaunch(&exe, &staged) {
            // Surface the failure; the release stays available for another attempt.
            inner.staged = None;
            inner.state = UpdateState::Failed(e.clone());
            return Err(e);
        }
        inner.staged = None;
        inner.release = None;
        inner.state = UpdateState::Idle;
        Ok(())
    }
}

fn swap_and_relaunch(exe: &Path, staged: &Path) -> Result<(), String> {
    let dir = exe
        .parent()
        .ok_or_else(|| "Could not locate the boop folder".to_string())?;
    let old = dir.join(OLD_NAME);

    let bytes =
        fs::read(staged).map_err(|e| format!("Could not read the downloaded update: {e}"))?;
    validate_exe(&bytes)?;
    drop(bytes);

    if old.exists() {
        fs::remove_file(&old)
            .map_err(|e| format!("Could not remove a previous update backup: {e}"))?;
    }
    fs::rename(exe, &old)
        .map_err(|e| format!("Could not move the current executable aside: {e}"))?;
    if let Err(e) = fs::rename(staged, exe) {
        let _ = fs::rename(&old, exe);
        return Err(format!("Could not install the update: {e}"));
    }
    if let Err(e) = Command::new(exe).arg("--updated").current_dir(dir).spawn() {
        let _ = fs::rename(exe, staged);
        let _ = fs::rename(&old, exe);
        return Err(format!("Could not relaunch boop: {e}"));
    }
    tracing::info!("update installed; relaunched boop");
    Ok(())
}

/// Removes the executable left behind by a previous update.
pub fn cleanup_previous_update() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    let staged = dir.join(STAGED_NAME);
    if staged.exists() && staged != exe {
        let _ = fs::remove_file(&staged);
    }
    let old = dir.join(OLD_NAME);
    if !old.exists() || old == exe || fs::remove_file(&old).is_ok() {
        return;
    }
    // The previous instance may still be exiting and holding the file open.
    let _ = thread::Builder::new()
        .name("boop-update-cleanup".into())
        .spawn(move || {
            for _ in 0..40 {
                thread::sleep(Duration::from_millis(250));
                if fs::remove_file(&old).is_ok() || !old.exists() {
                    return;
                }
            }
            tracing::warn!("could not remove {}", old.display());
        });
}

/// Creates `path` if needed and opens it in File Explorer.
pub fn open_folder(path: &std::path::Path) {
    if let Err(e) = fs::create_dir_all(path) {
        tracing::warn!("could not create {}: {e}", path.display());
        return;
    }
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let explorer = std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join("explorer.exe"))
        .unwrap_or_else(|| PathBuf::from("explorer.exe"));
    if let Err(e) = Command::new(explorer).arg(&path).spawn() {
        tracing::warn!("could not open {}: {e}", path.display());
    }
}

fn fetch_latest_release() -> Result<Option<Release>, String> {
    let response = http_get(
        LATEST_RELEASE_URL,
        "Accept: application/vnd.github+json\r\n",
        MAX_API_BYTES,
        |url| url.host == API_HOST,
    )?;
    match response.status {
        200 => {}
        404 => return Ok(None),
        403 | 429 => return Err("GitHub rate limit reached. Please try again later.".into()),
        status => return Err(format!("GitHub returned HTTP {status}")),
    }
    let body =
        String::from_utf8(response.body).map_err(|_| "Invalid response from GitHub".to_string())?;
    newer_release(&body, CURRENT_VERSION)
}

fn newer_release(json: &str, current: &str) -> Result<Option<Release>, String> {
    let parsed = parse_release(json)?;
    let latest = Version::parse(&parsed.tag)
        .ok_or_else(|| format!("Unrecognized release version: {}", parsed.tag))?;
    let current = Version::parse(current)
        .ok_or_else(|| format!("Unrecognized current version: {current}"))?;
    if latest <= current {
        return Ok(None);
    }
    let url = parsed
        .download_url
        .ok_or_else(|| format!("Release {} does not include boop.exe", parsed.tag))?;
    let checked = HttpsUrl::parse(&url)?;
    if checked.host != "github.com"
        || !checked
            .path
            .to_ascii_lowercase()
            .starts_with(RELEASE_PATH_PREFIX)
        || checked.path.contains("..")
    {
        return Err("The update download URL is not trusted".into());
    }
    let version = parsed.tag.trim().trim_start_matches(['v', 'V']).to_string();
    Ok(Some(Release { version, url }))
}

fn download_release(release: &Release) -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("Could not locate the boop executable: {e}"))?;
    let dir = exe
        .parent()
        .ok_or_else(|| "Could not locate the boop folder".to_string())?;
    let staged = dir.join(STAGED_NAME);

    let response = http_get(&release.url, "", MAX_EXE_BYTES, is_trusted_download)?;
    if response.status != 200 {
        return Err(format!("Download failed with HTTP {}", response.status));
    }
    validate_exe(&response.body)?;

    let write = || -> std::io::Result<()> {
        let mut file = fs::File::create(&staged)?;
        file.write_all(&response.body)?;
        file.sync_all()
    };
    if let Err(e) = write() {
        let _ = fs::remove_file(&staged);
        return Err(format!("Could not save the update: {e}"));
    }
    Ok(staged)
}

fn validate_exe(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < MIN_EXE_BYTES || bytes.len() > MAX_EXE_BYTES {
        return Err(format!(
            "The downloaded update has an unexpected size ({} bytes)",
            bytes.len()
        ));
    }
    if !bytes.starts_with(b"MZ") {
        return Err("The downloaded update is not a Windows executable".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// HTTPS via WinHTTP
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct HttpsUrl {
    host: String,
    path: String,
}

impl HttpsUrl {
    fn parse(url: &str) -> Result<Self, String> {
        let invalid = || "Invalid or insecure update URL".to_string();
        if url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
        {
            return Err(invalid());
        }
        let scheme = url.get(..8).ok_or_else(invalid)?;
        if !scheme.eq_ignore_ascii_case("https://") {
            return Err(invalid());
        }
        let rest = &url[8..];
        let rest = rest.split('#').next().unwrap_or(rest);
        let split = rest.find(['/', '?']).unwrap_or(rest.len());
        let (authority, path) = rest.split_at(split);
        let host = authority.strip_suffix(":443").unwrap_or(authority);
        if host.is_empty()
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        {
            return Err(invalid());
        }
        let path = if path.starts_with('/') {
            path.to_string()
        } else {
            format!("/{path}")
        };
        Ok(Self {
            host: host.to_ascii_lowercase(),
            path,
        })
    }

    fn join(&self, location: &str) -> Result<Self, String> {
        if location.starts_with("//") {
            Self::parse(&format!("https:{location}"))
        } else if location.starts_with('/') {
            Self::parse(&format!("https://{}{location}", self.host))
        } else {
            Self::parse(location)
        }
    }
}

fn is_trusted_download(url: &HttpsUrl) -> bool {
    let host = url.host.as_str();
    host == "github.com"
        || host == "githubusercontent.com"
        || host
            .strip_suffix(".githubusercontent.com")
            .is_some_and(|sub| !sub.is_empty() && !sub.starts_with('.') && !sub.ends_with('.'))
}

struct Handle(*mut c_void);

impl Handle {
    fn new(raw: *mut c_void, what: &str) -> Result<Self, String> {
        if raw.is_null() {
            Err(format!(
                "{what} failed: {}",
                std::io::Error::last_os_error()
            ))
        } else {
            Ok(Self(raw))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn check_ok(ok: i32, what: &str) -> Result<(), String> {
    if ok == 0 {
        Err(format!(
            "{what} failed: {}",
            std::io::Error::last_os_error()
        ))
    } else {
        Ok(())
    }
}

struct Response {
    status: u32,
    body: Vec<u8>,
}

fn query_header(request: &Handle, info: u32) -> Option<String> {
    let mut len = 0u32;
    unsafe { WinHttpQueryHeaders(request.0, info, null(), null_mut(), &mut len, null_mut()) };
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u16; (len as usize).div_ceil(2) + 1];
    let mut len = (buf.len() * 2) as u32;
    let ok = unsafe {
        WinHttpQueryHeaders(
            request.0,
            info,
            null(),
            buf.as_mut_ptr().cast(),
            &mut len,
            null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }
    String::from_utf16(&buf[..len as usize / 2]).ok()
}

fn http_get(
    url: &str,
    headers: &str,
    max_bytes: usize,
    allowed: impl Fn(&HttpsUrl) -> bool,
) -> Result<Response, String> {
    let agent = wide(format!("boop/{CURRENT_VERSION}"));
    let session = Handle::new(
        unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            )
        },
        "Opening network session",
    )?;
    unsafe { WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 30_000) };

    let verb = wide("GET");
    let headers_w = wide(headers);
    let mut current = HttpsUrl::parse(url)?;

    for _ in 0..=MAX_REDIRECTS {
        if !allowed(&current) {
            return Err(format!(
                "Refusing to connect to untrusted host {}",
                current.host
            ));
        }
        let host = wide(&current.host);
        let path = wide(&current.path);
        let connection = Handle::new(
            unsafe { WinHttpConnect(session.0, host.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0) },
            "Connecting",
        )?;
        let request = Handle::new(
            unsafe {
                WinHttpOpenRequest(
                    connection.0,
                    verb.as_ptr(),
                    path.as_ptr(),
                    null(),
                    null(),
                    null(),
                    WINHTTP_FLAG_SECURE,
                )
            },
            "Creating request",
        )?;
        // Redirects are followed manually so every hop is checked.
        let policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        check_ok(
            unsafe {
                WinHttpSetOption(
                    request.0,
                    WINHTTP_OPTION_REDIRECT_POLICY,
                    (&policy as *const u32).cast(),
                    4,
                )
            },
            "Configuring request",
        )?;
        let (header_ptr, header_len) = if headers.is_empty() {
            (null(), 0)
        } else {
            (headers_w.as_ptr(), (headers_w.len() - 1) as u32)
        };
        check_ok(
            unsafe { WinHttpSendRequest(request.0, header_ptr, header_len, null(), 0, 0, 0) },
            "Sending request",
        )?;
        check_ok(
            unsafe { WinHttpReceiveResponse(request.0, null_mut()) },
            "Receiving response",
        )?;

        let mut status = 0u32;
        let mut len = 4u32;
        check_ok(
            unsafe {
                WinHttpQueryHeaders(
                    request.0,
                    WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                    null(),
                    (&mut status as *mut u32).cast(),
                    &mut len,
                    null_mut(),
                )
            },
            "Reading response status",
        )?;

        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            let location = query_header(&request, WINHTTP_QUERY_LOCATION)
                .ok_or_else(|| "Redirect without a location".to_string())?;
            current = current.join(location.trim())?;
            continue;
        }
        if status != 200 {
            return Ok(Response {
                status,
                body: Vec::new(),
            });
        }

        let expected = query_header(&request, WINHTTP_QUERY_CONTENT_LENGTH)
            .and_then(|v| v.trim().parse::<usize>().ok());
        if expected.is_some_and(|n| n > max_bytes) {
            return Err("The server response is too large".into());
        }
        let mut body = Vec::with_capacity(expected.unwrap_or(0));
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0u32;
            check_ok(
                unsafe {
                    WinHttpReadData(
                        request.0,
                        chunk.as_mut_ptr().cast(),
                        chunk.len() as u32,
                        &mut read,
                    )
                },
                "Reading response",
            )?;
            if read == 0 {
                break;
            }
            if body.len() + read as usize > max_bytes {
                return Err("The server response is too large".into());
            }
            body.extend_from_slice(&chunk[..read as usize]);
        }
        if expected.is_some_and(|n| n != body.len()) {
            return Err("The download was interrupted".into());
        }
        return Ok(Response { status, body });
    }
    Err("Too many redirects".into())
}

// ---------------------------------------------------------------------------
// Versions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Version {
    core: [u64; 3],
    pre: Vec<String>,
}

impl Version {
    fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
        let s = s.split('+').next()?;
        let (core, pre) = match s.split_once('-') {
            Some((core, pre)) => {
                if pre.is_empty() || pre.split('.').any(str::is_empty) {
                    return None;
                }
                (core, pre.split('.').map(str::to_owned).collect())
            }
            None => (s, Vec::new()),
        };
        let mut parts = [0u64; 3];
        let mut count = 0;
        for (i, part) in core.split('.').enumerate() {
            if i >= 3 || part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            parts[i] = part.parse().ok()?;
            count += 1;
        }
        (count > 0).then_some(Self { core: parts, pre })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core.cmp(&other.core).then_with(|| {
            match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => return Ordering::Equal,
                (true, false) => return Ordering::Greater,
                (false, true) => return Ordering::Less,
                (false, false) => {}
            }
            for (a, b) in self.pre.iter().zip(&other.pre) {
                let numeric = |s: &str| s.bytes().all(|c| c.is_ascii_digit());
                let ord = match (numeric(a), numeric(b)) {
                    (true, true) => {
                        let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
                        a.len().cmp(&b.len()).then_with(|| a.cmp(b))
                    }
                    (true, false) => Ordering::Less,
                    (false, true) => Ordering::Greater,
                    (false, false) => a.cmp(b),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            self.pre.len().cmp(&other.pre.len())
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

// ---------------------------------------------------------------------------
// Minimal GitHub release JSON parsing
// ---------------------------------------------------------------------------

#[derive(Debug, Default, PartialEq, Eq)]
struct ReleaseJson {
    tag: String,
    download_url: Option<String>,
}

fn parse_release(json: &str) -> Result<ReleaseJson, String> {
    let invalid = || "Could not read the release information from GitHub".to_string();
    let mut p = JsonParser {
        bytes: json.as_bytes(),
        pos: 0,
    };
    let mut release = ReleaseJson::default();
    p.object(&mut |p, key| match key {
        "tag_name" => {
            release.tag = p.string()?;
            Some(())
        }
        "assets" => p.array(&mut |p| {
            p.object(&mut |p, key| {
                if key == "browser_download_url" {
                    let url = p.string()?;
                    if release.download_url.is_none() && url.ends_with("/boop.exe") {
                        release.download_url = Some(url);
                    }
                    Some(())
                } else {
                    p.skip(0)
                }
            })
        }),
        _ => p.skip(0),
    })
    .ok_or_else(invalid)?;
    p.ws();
    if p.pos != p.bytes.len() || release.tag.is_empty() {
        return Err(invalid());
    }
    Ok(release)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl JsonParser<'_> {
    fn ws(&mut self) {
        while matches!(self.bytes.get(self.pos), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.ws();
        self.bytes.get(self.pos).copied()
    }

    fn expect(&mut self, c: u8) -> Option<()> {
        (self.peek()? == c).then(|| self.pos += 1)
    }

    fn object(&mut self, f: &mut dyn FnMut(&mut Self, &str) -> Option<()>) -> Option<()> {
        self.expect(b'{')?;
        if self.peek()? == b'}' {
            self.pos += 1;
            return Some(());
        }
        loop {
            let key = self.string()?;
            self.expect(b':')?;
            f(self, &key)?;
            match self.peek()? {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    return Some(());
                }
                _ => return None,
            }
        }
    }

    fn array(&mut self, f: &mut dyn FnMut(&mut Self) -> Option<()>) -> Option<()> {
        self.expect(b'[')?;
        if self.peek()? == b']' {
            self.pos += 1;
            return Some(());
        }
        loop {
            f(self)?;
            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    return Some(());
                }
                _ => return None,
            }
        }
    }

    fn skip(&mut self, depth: usize) -> Option<()> {
        if depth > 64 {
            return None;
        }
        match self.peek()? {
            b'"' => self.string().map(drop),
            b'{' => self.object(&mut |p, _| p.skip(depth + 1)),
            b'[' => self.array(&mut |p| p.skip(depth + 1)),
            _ => {
                let start = self.pos;
                while self
                    .bytes
                    .get(self.pos)
                    .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'+' | b'.'))
                {
                    self.pos += 1;
                }
                (self.pos > start).then_some(())
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let digits = self.bytes.get(self.pos..self.pos + 4)?;
        if !digits.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        self.pos += 4;
        u32::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
    }

    fn string(&mut self) -> Option<String> {
        self.expect(b'"')?;
        let mut out = Vec::new();
        loop {
            let b = *self.bytes.get(self.pos)?;
            self.pos += 1;
            match b {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let esc = *self.bytes.get(self.pos)?;
                    self.pos += 1;
                    let c = match esc {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let mut code = self.hex4()?;
                            if (0xD800..0xDC00).contains(&code)
                                && self.bytes.get(self.pos..self.pos + 2) == Some(b"\\u")
                            {
                                let save = self.pos;
                                self.pos += 2;
                                let low = self.hex4()?;
                                if (0xDC00..0xE000).contains(&low) {
                                    code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                } else {
                                    self.pos = save;
                                }
                            }
                            char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)
                        }
                        _ => return None,
                    };
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                }
                0..=0x1F => return None,
                _ => out.push(b),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn compares_versions() {
        assert!(v("v0.4.0") > v("0.3.0"));
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert_eq!(v("v1.2.3"), v("1.2.3+build.5"));
        assert_eq!(v("1.2"), v("1.2.0"));
        assert!(v("1.0.0-rc.1") < v("1.0.0"));
        assert!(v("1.0.0-alpha") < v("1.0.0-alpha.1"));
        assert!(v("1.0.0-alpha.2") < v("1.0.0-alpha.10"));
        assert!(v("1.0.0-alpha.1") < v("1.0.0-beta"));
        assert!(v("1.0.0-1") < v("1.0.0-alpha"));
    }

    #[test]
    fn rejects_invalid_versions() {
        for bad in [
            "", "v", "latest", "1..2", "1.2.3.4", "1.x.0", "1.0.0-", "-1.0.0",
        ] {
            assert!(Version::parse(bad).is_none(), "{bad}");
        }
    }

    const SAMPLE: &str = r#"{
        "url": "https://api.github.com/repos/Fahri-Hilm/boop/releases/1",
        "id": 1,
        "author": {"login": "someone", "tag_name": "v9.9.9", "site_admin": false},
        "body": "Notes with \"tag_name\": \"v8.8.8\" and \u2014 \ud83d\ude00",
        "draft": false,
        "assets": [
            {"name": "boop-setup.exe", "uploader": {"id": 2},
             "browser_download_url": "https://github.com/Fahri-Hilm/boop/releases/download/v0.5.0/boop-setup.exe"},
            {"name": "boop.exe", "size": 7537664, "label": null,
             "browser_download_url": "https:\/\/github.com\/Fahri-Hilm\/boop\/releases\/download\/v0.5.0\/boop.exe"}
        ],
        "tag_name": "v0.5.0"
    }"#;

    #[test]
    fn parses_release_json() {
        let release = parse_release(SAMPLE).unwrap();
        assert_eq!(release.tag, "v0.5.0");
        assert_eq!(
            release.download_url.as_deref(),
            Some("https://github.com/Fahri-Hilm/boop/releases/download/v0.5.0/boop.exe")
        );
    }

    #[test]
    fn handles_missing_asset_and_bad_json() {
        let release = parse_release(r#"{"tag_name":"v1.0.0","assets":[]}"#).unwrap();
        assert_eq!(release.download_url, None);
        assert!(newer_release(r#"{"tag_name":"v1.0.0","assets":[]}"#, "0.4.0").is_err());
        for bad in [
            "",
            "[]",
            "{}",
            r#"{"tag_name":"v1""#,
            r#"{"message":"Not Found"}"#,
        ] {
            assert!(parse_release(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn detects_newer_release() {
        let release = newer_release(SAMPLE, "0.4.0").unwrap().unwrap();
        assert_eq!(release.version, "0.5.0");
        assert_eq!(newer_release(SAMPLE, "0.5.0").unwrap(), None);
        assert_eq!(newer_release(SAMPLE, "0.6.0").unwrap(), None);
        let foreign = SAMPLE.replace("github.com\\/Fahri-Hilm", "evil.example\\/Fahri-Hilm");
        assert!(newer_release(&foreign, "0.4.0").is_err());
    }

    #[test]
    fn restricts_download_hosts() {
        let trusted = |u: &str| HttpsUrl::parse(u).is_ok_and(|u| is_trusted_download(&u));
        assert!(trusted("https://github.com/a/b/boop.exe"));
        assert!(trusted(
            "https://release-assets.githubusercontent.com/x?y=1"
        ));
        assert!(trusted("https://objects.githubusercontent.com:443/x"));
        assert!(!trusted("http://github.com/a/b/boop.exe"));
        assert!(!trusted("https://github.com.evil.example/x"));
        assert!(!trusted("https://evilgithubusercontent.com/x"));
        assert!(!trusted("https://github.com@evil.example/x"));
        assert!(!trusted("https://github.com:8443/x"));
        assert!(!trusted("https://evil.example\\@github.com/x"));
    }

    #[test]
    fn validates_executable() {
        let mut exe = vec![0u8; MIN_EXE_BYTES];
        assert!(validate_exe(&exe).is_err());
        exe[..2].copy_from_slice(b"MZ");
        assert!(validate_exe(&exe).is_ok());
        assert!(validate_exe(b"MZ").is_err());
    }

    #[test]
    fn updater_starts_idle() {
        let updater = Updater::new();
        assert_eq!(updater.state(), UpdateState::Idle);
        updater.download(|| {});
        assert_eq!(updater.state(), UpdateState::Idle);
        assert!(updater.apply().is_err());
    }
}
