#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    {
        if let Err(err) = boop::app::run() {
            tracing::error!("boop stopped with an error: {err}");
            boop::win::show_error(&format!("boop tidak dapat dijalankan:\n{err}"));
            std::process::exit(1);
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("boop is a Windows desktop application.");
    }
}
