//! tracing setup: a log file plus a small in-memory buffer for the diagnostics view.

use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::sync::{Mutex, OnceLock};

use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{reload, Layer, Registry};

static RECENT: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
static RELOAD: OnceLock<reload::Handle<LevelFilter, Registry>> = OnceLock::new();

pub fn parse_level(s: &str) -> LevelFilter {
    match s {
        "off" => LevelFilter::OFF,
        "error" => LevelFilter::ERROR,
        "warn" => LevelFilter::WARN,
        "debug" => LevelFilter::DEBUG,
        "trace" => LevelFilter::TRACE,
        _ => LevelFilter::INFO,
    }
}

struct Writer(Vec<u8>);

impl Write for Writer {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        if self.0.is_empty() {
            return;
        }
        if let Ok(mut f) = FILE.lock() {
            if let Some(f) = f.as_mut() {
                let _ = f.write_all(&self.0);
            }
        }
        if cfg!(debug_assertions) {
            let _ = std::io::stderr().write_all(&self.0);
        }
        if let Ok(mut r) = RECENT.lock() {
            let line = String::from_utf8_lossy(&self.0).trim_end().to_string();
            if r.len() >= 100 {
                r.pop_front();
            }
            r.push_back(line);
        }
    }
}

struct Maker;
impl<'a> MakeWriter<'a> for Maker {
    type Writer = Writer;
    fn make_writer(&'a self) -> Writer {
        Writer(Vec::new())
    }
}

pub fn init(level: &str) {
    let dir = crate::config::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("boop.log");
    if std::fs::metadata(&path).map(|m| m.len() > 512 * 1024).unwrap_or(false) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut f) = FILE.lock() {
        *f = OpenOptions::new().create(true).append(true).open(path).ok();
    }
    let (filter, handle) = reload::Layer::new(parse_level(level));
    let _ = RELOAD.set(handle);
    let fmt = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(Maker)
        .with_filter(tracing_subscriber::filter::filter_fn(|m| m.target().starts_with("boop")));
    let _ = Registry::default().with(filter).with(fmt).try_init();
}

pub fn set_level(level: &str) {
    if let Some(h) = RELOAD.get() {
        let _ = h.reload(parse_level(level));
    }
}

pub fn recent() -> Vec<String> {
    RECENT.lock().map(|r| r.iter().cloned().collect()).unwrap_or_default()
}
