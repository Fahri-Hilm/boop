//! boop — a transparent desktop character overlay by FJ_Dev.

pub mod animation;
pub mod assets;
pub mod audio;
pub mod behavior;
pub mod config;
pub mod hotkeys;
pub mod input;
pub mod logging;
pub mod metrics;
pub mod overlay;
pub mod render;
pub mod state;
pub mod tray;
pub mod ui;

#[cfg(windows)]
pub mod app;
#[cfg(windows)]
pub mod win;

/// Title used by every window the application creates.
pub const WINDOW_TITLE: &str = "boop — by FJ_Dev";
pub const APP_NAME: &str = "boop";
pub const AUTHOR: &str = "FJ_Dev";
