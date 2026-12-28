//! User interface languages and their text.

use std::fmt::Display;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "id")]
    Indonesian,
}

macro_rules! strings {
    ($($key:ident: $en:literal, $id:literal;)*) => {
        /// Static user-facing text for one language.
        pub struct Strings {
            $(pub $key: &'static str,)*
        }

        static ENGLISH: Strings = Strings { $($key: $en,)* };
        static INDONESIAN: Strings = Strings { $($key: $id,)* };

        #[cfg(test)]
        fn all_pairs() -> Vec<(&'static str, &'static str, &'static str)> {
            vec![$((stringify!($key), $en, $id),)*]
        }
    };
}

strings! {
    // Tabs and chrome.
    tab_dashboard: "Dashboard", "Dasbor";
    tab_character: "Character", "Karakter";
    tab_input: "Input & Hotkeys", "Input & Hotkey";
    tab_audio: "Audio", "Audio";
    tab_overlay: "Overlay", "Overlay";
    tab_performance: "Performance", "Performa";
    by_author: "by FJ_Dev", "oleh FJ_Dev";
    mic_on: "Microphone on", "Mikrofon aktif";
    mic_off: "Microphone off", "Mikrofon nonaktif";
    language: "Language", "Bahasa";
    quit_boop: "Quit boop", "Keluar dari boop";
    autosave_hint: "Settings are saved automatically.", "Pengaturan disimpan otomatis.";

    // Shared.
    overlay: "Overlay", "Overlay";
    character: "Character", "Karakter";
    animation: "Animation", "Animasi";
    keyboard: "Keyboard", "Keyboard";
    mouse: "Mouse", "Mouse";
    microphone: "Microphone", "Mikrofon";
    monitor: "Monitor", "Monitor";
    off: "Off", "Nonaktif";
    show_overlay: "Show overlay", "Tampilkan overlay";
    hide_overlay: "Hide overlay", "Sembunyikan overlay";
    click_through: "Click-through", "Tembus klik";
    mic_reaction: "Microphone reaction", "Reaksi mikrofon";
    frame_time: "Frame time", "Waktu frame";
    position: "Position", "Posisi";
    reset: "Reset", "Atur ulang";
    seconds_suffix: " s", " dtk";

    // Dashboard.
    status: "Status", "Status";
    visible: "Visible", "Tampil";
    hidden: "Hidden", "Tersembunyi";
    behavior: "Behavior", "Perilaku";
    monitored: "Monitored", "Dipantau";
    muted_suffix: " (muted)", " (dibisukan)";
    quick_toggles: "Quick toggles", "Sakelar cepat";
    always_on_top: "Always on top", "Selalu di atas";
    monitor_keyboard: "Monitor keyboard", "Pantau keyboard";
    monitor_mouse: "Monitor mouse", "Pantau mouse";
    resource_summary: "Resource summary", "Ringkasan sumber daya";

    // Character.
    appearance: "Appearance", "Tampilan";
    size: "Size", "Ukuran";
    scale: "Scale", "Skala";
    opacity: "Opacity", "Opasitas";
    animation_mode: "Animation mode", "Mode animasi";
    animation_speed: "Animation speed", "Kecepatan animasi";
    breathing: "Breathing animation", "Animasi bernapas";
    blinking: "Blinking", "Berkedip";
    sleep: "Sleep", "Tidur";
    sleep_enabled: "Character can get drowsy and sleep", "Karakter bisa mengantuk dan tidur";
    drowsy_after: "Drowsy after", "Mengantuk setelah";
    drowsy_duration: "Drowsy duration", "Lama mengantuk";

    // Input and hotkeys.
    input_monitoring: "Input monitoring", "Pemantauan input";
    react_keyboard: "React to keyboard", "Reaksi terhadap keyboard";
    react_mouse: "React to mouse", "Reaksi terhadap mouse";
    mouse_sensitivity: "Mouse sensitivity", "Sensitivitas mouse";
    mouse_threshold: "Mouse threshold", "Ambang gerak mouse";
    finger_clicks: "Animate fingers for mouse clicks, WASD, Space, and Shift",
        "Gerakan jari untuk klik mouse, WASD, spasi, dan Shift";
    click_effects: "Light up mouse buttons, WASD, Space, and Shift when pressed",
        "Nyalakan tombol mouse, WASD, spasi, dan Shift saat ditekan";
    input_privacy: "boop only uses activity, mouse clicks, and the WASD, Space, and Shift keys for animation. No keystrokes are stored or logged.",
        "boop hanya memakai aktivitas, klik mouse, serta tombol WASD, spasi, dan Shift untuk animasi. Tidak ada ketikan yang disimpan atau dicatat.";
    global_hotkeys: "Global hotkeys", "Hotkey global";
    enable_hotkeys: "Enable global hotkeys", "Aktifkan hotkey global";
    press_shortcut: "Press a shortcut...", "Tekan kombinasi...";
    no_binding: "(none)", "(tidak ada)";
    clear: "Clear", "Hapus";
    hotkey_hint: "Click a shortcut to change it. Press Esc to cancel.",
        "Klik kombinasi untuk mengubahnya. Tekan Esc untuk membatalkan.";
    restore_hotkeys: "Restore default hotkeys", "Kembalikan hotkey bawaan";
    action_toggle_overlay: "Show/hide overlay", "Tampilkan/sembunyikan overlay";
    action_toggle_click_through: "Toggle click-through", "Alihkan tembus klik";
    action_toggle_microphone: "Toggle microphone", "Alihkan mikrofon";
    action_cycle_animation: "Cycle animation", "Ganti animasi";
    hotkey_empty: "Hotkey is empty", "Hotkey kosong";
    hotkey_missing_key: "A main key is required", "Butuh satu tombol utama";
    hotkey_multiple_keys: "Only one main key is allowed", "Hanya satu tombol utama yang diizinkan";
    hotkey_missing_modifier: "Use Ctrl, Alt, Shift, or Win", "Gunakan Ctrl, Alt, Shift, atau Win";
    hotkey_unsupported: "This key is not supported", "Tombol ini tidak didukung";
    hotkey_in_use: "Already in use by another app", "Sudah dipakai aplikasi lain";

    // Audio.
    enable_mic: "Enable microphone reaction", "Aktifkan reaksi mikrofon";
    mute: "Mute", "Bisukan";
    system_default: "System default", "Bawaan sistem";
    refresh: "Refresh", "Segarkan";
    device_missing: "Selected device not found.", "Perangkat terpilih tidak ditemukan.";
    input_level: "Input level", "Level input";
    noise_gate_hint: "The gold line marks the noise gate. Sound below it is ignored.",
        "Garis emas menandai ambang kebisingan. Suara di bawah garis diabaikan.";
    stop_mouth_test: "Stop mouth test", "Hentikan uji mulut";
    test_mouth: "Test mouth animation", "Uji animasi mulut";
    mouth_test_hint: "The test uses a sample signal with the settings below.",
        "Uji memakai sinyal contoh dengan pengaturan di bawah.";
    response: "Response", "Respons";
    sensitivity: "Sensitivity", "Sensitivitas";
    noise_gate: "Noise gate", "Ambang kebisingan";
    smoothing: "Smoothing", "Penghalusan";
    mouth_speed: "Mouth speed", "Kecepatan mulut";
    min_opening: "Minimum opening", "Bukaan minimum";
    max_opening: "Maximum opening", "Bukaan maksimum";
    audio_privacy: "Audio is processed locally and is never recorded, stored, or sent.",
        "Audio diproses secara lokal dan tidak pernah direkam, disimpan, atau dikirim.";
    audio_starting: "Starting...", "Memulai...";
    audio_active: "Active", "Aktif";
    audio_error: "Error", "Bermasalah";
    audio_stopped: "audio module stopped", "modul audio berhenti";
    audio_not_found: "microphone not found", "mikrofon tidak ditemukan";
    audio_unsupported: "unsupported audio format", "format audio tidak didukung";
    audio_disconnected: "microphone disconnected, retrying", "mikrofon terputus, mencoba lagi";
    audio_open_failed: "failed to open microphone", "gagal membuka mikrofon";

    // Overlay.
    window: "Window", "Jendela";
    always_on_top_long: "Always on top of other windows", "Selalu di atas jendela lain";
    click_through_long: "Click-through (clicks pass to the app behind)",
        "Tembus klik (klik diteruskan ke aplikasi di belakang)";
    lock_position: "Lock position", "Kunci posisi";
    mic_indicator: "Show microphone indicator on overlay", "Tampilkan indikator mikrofon di overlay";
    position_and_monitor: "Position and monitor", "Posisi dan monitor";
    primary_suffix: " - primary", " - utama";
    top_left: "Top left", "Kiri atas";
    top_right: "Top right", "Kanan atas";
    bottom_left: "Bottom left", "Kiri bawah";
    bottom_right: "Bottom right", "Kanan bawah";
    screen_capture: "Screen capture", "Tangkapan layar";
    capture_friendly: "Window capture-friendly mode", "Mode ramah tangkapan jendela";
    capture_hint: "Enable this so the overlay appears in your streaming app's Window Capture list.",
        "Aktifkan agar overlay muncul di daftar Window Capture aplikasi streaming.";
    backdrop: "Backdrop", "Latar belakang";
    backdrop_hint: "Use a chroma color if your streaming app doesn't support transparency.",
        "Gunakan warna chroma jika aplikasi streaming tidak mendukung transparansi.";
    backdrop_transparent: "Transparent", "Transparan";
    backdrop_green: "Green (chroma)", "Hijau (chroma)";
    backdrop_blue: "Blue (chroma)", "Biru (chroma)";
    backdrop_magenta: "Magenta (chroma)", "Magenta (chroma)";

    // Performance.
    resource_usage: "Resource usage", "Penggunaan sumber daya";
    performance_settings: "Performance settings", "Pengaturan performa";
    power_saving: "Power saving mode", "Mode hemat daya";
    power_saving_hint: "Limits animation to 30 FPS and lowers the rate when idle.",
        "Membatasi animasi ke 30 FPS dan menurunkan frekuensi saat diam.";
    max_fps: "Maximum FPS", "FPS maksimum";
    idle_fps: "Idle FPS", "FPS saat diam";
    diagnostic_log: "Diagnostic log", "Log diagnostik";
    log_level: "Log level", "Level log";
    restore_defaults: "Restore all default settings", "Kembalikan semua pengaturan bawaan";

    // Behavior and animation states.
    state_idle: "Idle", "Diam";
    state_typing: "Typing", "Mengetik";
    state_mouse: "Moving mouse", "Menggerakkan mouse";
    state_talking: "Talking", "Berbicara";
    state_drowsy: "Drowsy", "Mengantuk";
    state_sleeping: "Sleeping", "Tidur";
    anim_auto: "Automatic", "Otomatis";
    anim_sleep: "Sleep", "Tidur";
    anim_talk_demo: "Talking demo", "Demo bicara";
    anim_typing_demo: "Typing demo", "Demo mengetik";

    // Tray.
    open_settings: "Open settings", "Buka pengaturan";
    quit: "Quit", "Keluar";
}

impl Language {
    pub const ALL: [Language; 2] = [Language::English, Language::Indonesian];

    /// The language's own name, shown in the selector.
    pub fn native_name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::Indonesian => "Bahasa Indonesia",
        }
    }

    pub fn strings(self) -> &'static Strings {
        match self {
            Language::English => &ENGLISH,
            Language::Indonesian => &INDONESIAN,
        }
    }

    pub fn final_size(self, px: u32) -> String {
        match self {
            Language::English => format!("Final size: {px} px. Drag the character to move it."),
            Language::Indonesian => format!("Ukuran akhir: {px} px. Seret karakter untuk memindahkannya."),
        }
    }

    pub fn mouse_range(self, px: f32) -> String {
        match self {
            Language::English => format!("Character mouse movement range: {px:.0} px."),
            Language::Indonesian => format!("Jangkauan gerak mouse karakter: {px:.0} px."),
        }
    }

    pub fn mouth_opening(self, mouth: u8) -> String {
        match self {
            Language::English => format!("Mouth opening: {mouth} / 3"),
            Language::Indonesian => format!("Bukaan mulut: {mouth} / 3"),
        }
    }

    pub fn monitor_name(self, index: usize, primary: bool, w: i32, h: i32) -> String {
        let s = self.strings();
        let tag = if primary { s.primary_suffix } else { "" };
        format!("{} {index}{tag} ({w}x{h})", s.monitor)
    }

    pub fn logic_rate(self, tick_hz: f32, target_fps: u32) -> String {
        match self {
            Language::English => format!(
                "Logic updates {tick_hz:.0}/s, current limit {target_fps} FPS. Frames are only drawn when the visuals change."
            ),
            Language::Indonesian => format!(
                "Pembaruan logika {tick_hz:.0}/dtk, batas saat ini {target_fps} FPS. Frame hanya digambar saat tampilan berubah."
            ),
        }
    }

    pub fn unknown_key(self, key: &str) -> String {
        match self {
            Language::English => format!("Unknown key: {key}"),
            Language::Indonesian => format!("Tombol tidak dikenal: {key}"),
        }
    }

    pub fn hotkey_conflict(self, other: &str) -> String {
        match self {
            Language::English => format!("Conflicts with \"{other}\""),
            Language::Indonesian => format!("Bentrok dengan \"{other}\""),
        }
    }

    pub fn hotkey_taken(self, hotkey: impl Display, other: &str) -> String {
        match self {
            Language::English => format!("{hotkey} is already used for \"{other}\""),
            Language::Indonesian => format!("{hotkey} sudah dipakai untuk \"{other}\""),
        }
    }

    pub fn startup_failed(self, err: &str) -> String {
        match self {
            Language::English => format!("boop failed to start:\n{err}"),
            Language::Indonesian => format!("boop gagal dijalankan:\n{err}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_english() {
        assert_eq!(Language::default(), Language::English);
        assert_eq!(Language::default().strings().open_settings, "Open settings");
        assert_eq!(Language::Indonesian.strings().open_settings, "Buka pengaturan");
    }

    #[test]
    fn every_string_is_present() {
        for (key, en, id) in all_pairs() {
            assert!(!en.trim().is_empty(), "{key} en");
            assert!(!id.trim().is_empty(), "{key} id");
        }
    }
}
