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
    tab_input: "Input & Hotkeys", "Input & Pintasan";
    tab_audio: "Audio", "Audio";
    tab_overlay: "Overlay", "Overlay";
    tab_performance: "Performance", "Performa";
    by_author: "by FJ_Dev", "oleh FJ_Dev";
    mic_on: "Microphone on", "Mikrofon aktif";
    mic_off: "Microphone off", "Mikrofon nonaktif";
    language: "Language", "Bahasa";
    quit_boop: "Quit boop", "Keluar dari boop";
    autosave_hint: "Settings are saved automatically.", "Pengaturan disimpan otomatis.";
    desc_dashboard: "Your companion at a glance.", "Ringkasan teman desktop Anda.";
    desc_character: "Pick a look and tune how it moves.", "Pilih tampilan dan atur gerakannya.";
    desc_input: "Choose what boop reacts to and set shortcuts.", "Pilih apa yang direspons boop dan atur pintasan.";
    desc_audio: "Make your character talk along with you.", "Buat karakter ikut berbicara bersama Anda.";
    desc_overlay: "Place and frame boop on your screen.", "Atur posisi dan bingkai boop di layar.";
    desc_performance: "Keep boop light and responsive.", "Jaga boop tetap ringan dan responsif.";
    customize: "Customize", "Sesuaikan";
    open_audio: "Open audio settings", "Buka pengaturan audio";
    selected: "Selected", "Dipilih";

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
    reset_position_hint: "Move boop back to its default spot.", "Kembalikan boop ke posisi bawaan.";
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
    view_performance: "Details", "Detail";

    // Character.
    appearance: "Appearance", "Tampilan";
    size: "Size", "Ukuran";
    scale: "Scale", "Skala";
    opacity: "Opacity", "Opasitas";
    animation_mode: "Animation mode", "Mode animasi";
    animation_speed: "Animation speed", "Kecepatan animasi";
    animation_mode_hint: "Automatic follows your activity. The other modes loop one animation.",
        "Otomatis mengikuti aktivitas Anda. Mode lain mengulang satu animasi.";
    reactions: "Reactions and behavior", "Reaksi dan perilaku";
    reactions_hint: "Gameplay reactions and idle animations only play in Automatic mode.",
        "Reaksi bermain dan animasi diam hanya berjalan dalam mode Otomatis.";
    breathing: "Breathing", "Bernapas";
    breathing_desc: "A gentle rise and fall while resting.", "Gerakan naik turun halus saat bersantai.";
    blinking: "Blinking", "Berkedip";
    blinking_desc: "Blinks naturally every few seconds.", "Berkedip secara alami setiap beberapa detik.";
    sleep: "Sleep", "Tidur";
    sleep_enabled: "Allow drowsiness and sleep", "Izinkan mengantuk dan tidur";
    sleep_desc: "Nods off after a period of inactivity.", "Tertidur setelah beberapa saat tanpa aktivitas.";
    drowsy_after: "Drowsy after", "Mengantuk setelah";
    drowsy_duration: "Drowsy duration", "Lama mengantuk";

    // Input and hotkeys.
    input_monitoring: "Input monitoring", "Pemantauan input";
    react_keyboard: "React to keyboard", "Reaksi terhadap keyboard";
    react_mouse: "React to mouse", "Reaksi terhadap mouse";
    mouse_sensitivity: "Mouse sensitivity", "Sensitivitas mouse";
    mouse_threshold: "Mouse threshold", "Ambang gerak mouse";
    mouse_threshold_hint: "How far the mouse must move before boop reacts.",
        "Seberapa jauh mouse harus bergerak sebelum boop bereaksi.";
    hand_animation: "Hands and keys", "Tangan dan tombol";
    finger_clicks: "Animate fingers", "Animasikan jari";
    finger_clicks_desc: "Moves fingers for mouse clicks, WASD, Space, and Shift.",
        "Menggerakkan jari untuk klik mouse, WASD, spasi, dan Shift.";
    click_effects: "Light up pressed keys", "Nyalakan tombol yang ditekan";
    click_effects_desc: "Highlights mouse buttons, WASD, Space, and Shift when pressed.",
        "Menyorot tombol mouse, WASD, spasi, dan Shift saat ditekan.";
    input_privacy: "boop only uses activity, mouse clicks, and the WASD, Space, and Shift keys for animation. No keystrokes are stored or logged.",
        "boop hanya memakai aktivitas, klik mouse, serta tombol WASD, spasi, dan Shift untuk animasi. Tidak ada ketikan yang disimpan atau dicatat.";
    global_hotkeys: "Global hotkeys", "Pintasan global";
    enable_hotkeys: "Enable global hotkeys", "Aktifkan pintasan global";
    press_shortcut: "Press a shortcut...", "Tekan pintasan...";
    no_binding: "Not set", "Belum diatur";
    clear: "Clear", "Hapus";
    hotkey_hint: "Click a shortcut to change it. Press Esc to cancel.",
        "Klik pintasan untuk mengubahnya. Tekan Esc untuk membatalkan.";
    restore_hotkeys: "Restore default hotkeys", "Kembalikan pintasan bawaan";
    action_toggle_overlay: "Show/hide overlay", "Tampilkan/sembunyikan overlay";
    action_toggle_click_through: "Toggle click-through", "Alihkan tembus klik";
    action_toggle_microphone: "Toggle microphone", "Alihkan mikrofon";
    action_cycle_animation: "Cycle animation", "Ganti animasi";
    hotkey_empty: "Hotkey is empty", "Pintasan kosong";
    hotkey_missing_key: "A main key is required", "Butuh satu tombol utama";
    hotkey_multiple_keys: "Only one main key is allowed", "Hanya satu tombol utama yang diizinkan";
    hotkey_missing_modifier: "Use Ctrl, Alt, Shift, or Win", "Gunakan Ctrl, Alt, Shift, atau Win";
    hotkey_unsupported: "This key is not supported", "Tombol ini tidak didukung";
    hotkey_in_use: "Already in use by another app", "Sudah dipakai aplikasi lain";

    // Audio.
    enable_mic: "Enable microphone reaction", "Aktifkan reaksi mikrofon";
    enable_mic_desc: "Moves the character's mouth when you speak.", "Menggerakkan mulut karakter saat Anda berbicara.";
    mute: "Mute", "Bisukan";
    mute_desc: "Temporarily pauses the reaction.", "Menjeda reaksi untuk sementara.";
    input_device: "Input device", "Perangkat input";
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
    always_on_top_long: "Always on top", "Selalu di atas";
    always_on_top_desc: "Keeps boop above other windows.", "Menjaga boop tetap di atas jendela lain.";
    click_through_long: "Click-through", "Tembus klik";
    click_through_desc: "Clicks pass through to the app behind.", "Klik diteruskan ke aplikasi di belakang.";
    lock_position: "Lock position", "Kunci posisi";
    lock_position_desc: "Prevents moving boop by dragging.", "Mencegah boop dipindahkan dengan menyeret.";
    mic_indicator: "Microphone indicator", "Indikator mikrofon";
    mic_indicator_desc: "Shows a dot on the overlay while the mic is active.",
        "Menampilkan titik di overlay saat mikrofon aktif.";
    show_overlay_desc: "Displays the character on your desktop.", "Menampilkan karakter di desktop Anda.";
    position_and_monitor: "Position and monitor", "Posisi dan monitor";
    snap_to: "Snap to corner", "Tempel ke sudut";
    primary_suffix: " (primary)", " (utama)";
    top_left: "Top left", "Kiri atas";
    top_right: "Top right", "Kanan atas";
    bottom_left: "Bottom left", "Kiri bawah";
    bottom_right: "Bottom right", "Kanan bawah";
    screen_capture: "Screen capture", "Perekaman layar";
    capture_friendly: "Capture-friendly window", "Jendela ramah perekaman";
    capture_hint: "Enable this so the overlay appears in your streaming app's Window Capture list.",
        "Aktifkan agar overlay muncul di daftar Window Capture aplikasi streaming.";
    backdrop: "Capture backdrop", "Latar perekaman";
    backdrop_hint: "Use a chroma color if your streaming app doesn't support transparency.",
        "Gunakan warna chroma jika aplikasi streaming tidak mendukung transparansi.";
    backdrop_transparent: "Transparent", "Transparan";
    backdrop_green: "Green (chroma)", "Hijau (chroma)";
    backdrop_blue: "Blue (chroma)", "Biru (chroma)";
    backdrop_magenta: "Magenta (chroma)", "Magenta (chroma)";

    // Performance.
    resource_usage: "Resource usage", "Penggunaan sumber daya";
    performance_settings: "Performance settings", "Pengaturan performa";
    power_saving: "Power-saving mode", "Mode hemat daya";
    power_saving_hint: "Limits animation to 30 FPS and lowers the rate when idle.",
        "Membatasi animasi ke 30 FPS dan menurunkan frekuensi saat diam.";
    max_fps: "Maximum FPS", "FPS maksimum";
    idle_fps: "Idle FPS", "FPS saat diam";
    diagnostic_log: "Diagnostic log", "Log diagnostik";
    log_level: "Log level", "Level log";
    log_off: "Off", "Nonaktif";
    log_error: "Error", "Kesalahan";
    log_warn: "Warning", "Peringatan";
    log_info: "Info", "Info";
    log_debug: "Debug", "Debug";
    log_trace: "Trace", "Jejak";
    log_empty: "No log entries yet.", "Belum ada catatan log.";
    reset_section: "Reset", "Atur ulang";
    restore_defaults: "Restore all default settings", "Kembalikan semua pengaturan bawaan";
    restore_defaults_hint: "Resets every setting to its default. Your chosen language is kept.",
        "Mengembalikan semua pengaturan ke bawaan. Bahasa pilihan Anda tetap dipakai.";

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

    // Characters, skins and modes.
    character_and_skin: "Character and skin", "Karakter dan skin";
    skin: "Outfit skin", "Skin pakaian";
    skin_original: "Original", "Asli";
    skin_charcoal: "Charcoal", "Arang";
    skin_cream: "Cream", "Krem";
    skin_gold: "Gold", "Emas";
    skin_crimson: "Crimson", "Merah tua";
    skin_ocean: "Ocean", "Samudra";
    skin_forest: "Forest", "Hutan";
    skin_violet: "Violet", "Ungu";
    skin_rose: "Rose", "Merah muda";
    custom_packs: "Custom characters", "Karakter kustom";
    open_packs: "Open character packs folder", "Buka folder paket karakter";
    reload_packs: "Reload packs", "Muat ulang paket";
    packs_hint: "Add your own character by placing a folder with body.png and character.toml in the packs folder.",
        "Tambahkan karakter sendiri dengan menaruh folder berisi body.png dan character.toml di folder paket.";
    desk_mode: "Desk mode", "Mode meja";
    prop_keyboard: "Keyboard & mouse", "Keyboard & mouse";
    prop_driving: "Driving", "Menyetir";
    prop_gamepad: "Gamepad", "Gamepad";
    prop_auto: "Auto (gamepad when used)", "Otomatis (gamepad saat dipakai)";
    transitions: "Animate mode transitions", "Animasikan transisi mode";
    desk_mode_hint: "Driving steers with A and D or the left stick. Switch modes with the cycle mode hotkey.",
        "Mode menyetir memakai A dan D atau stik kiri. Ganti mode dengan pintasan ganti mode.";
    locked_mode_hint: "This mode is still in development and can't be selected yet.",
        "Mode ini masih dalam pengembangan dan belum bisa dipilih.";
    intense_reactions: "Intense gameplay reactions", "Reaksi saat bermain intens";
    intense_reactions_desc: "Looks focused and sweats during fast input.",
        "Tampak fokus dan berkeringat saat input cepat.";
    idle_animations: "Random idle animations", "Animasi diam acak";
    idle_animations_desc: "Occasionally yawns, stretches, or looks around.",
        "Sesekali menguap, meregangkan badan, atau menoleh.";
    react_gamepad: "React to gamepad", "Reaksi terhadap gamepad";
    gamepad: "Gamepad", "Gamepad";
    gamepad_connected: "Connected", "Terhubung";
    gamepad_missing: "Not detected", "Tidak terdeteksi";
    action_cycle_mode: "Cycle desk mode", "Ganti mode meja";
    in_development: "In development", "Sedang dikembangkan";

    // Frame and background.
    frame_and_background: "Frame and background", "Bingkai dan latar";
    border: "Border", "Bingkai";
    border_none: "None", "Tanpa bingkai";
    border_classic: "Classic wood & gold", "Kayu & emas klasik";
    border_glow: "Golden glow", "Cahaya emas";
    background: "Background", "Latar";
    bg_none: "None", "Tanpa latar";
    bg_image: "Image", "Gambar";
    bg_video: "Video", "Video";
    bg_aurora: "Aurora", "Aurora";
    bg_embers: "Embers", "Bara api";
    bg_grid: "Retro grid", "Grid retro";
    bg_live: "Live", "Live";
    bg_file_tag: "File", "File";
    bg_file: "Background file", "File latar";
    choose_file: "Choose file...", "Pilih file...";
    no_file: "No file selected", "Belum ada file";
    pick_image_title: "Choose a background image", "Pilih gambar latar";
    pick_video_title: "Choose a background video", "Pilih video latar";
    pick_images: "Images", "Gambar";
    pick_videos: "Videos", "Video";
    pick_all_files: "All files", "Semua file";
    bg_err_open: "Couldn't open the background file.", "Tidak dapat membuka file latar.";
    bg_err_empty: "The background file is empty.", "File latar kosong.";
    bg_err_size: "This background's dimensions aren't supported.", "Ukuran latar ini tidak didukung.";
    bg_err_image: "Couldn't load this image. It may be unsupported or damaged.",
        "Tidak dapat memuat gambar ini. Mungkin formatnya tidak didukung atau rusak.";
    bg_err_video: "Couldn't play this video. It may be unsupported or damaged.",
        "Tidak dapat memutar video ini. Mungkin formatnya tidak didukung atau rusak.";
    bg_err_media: "Video playback isn't available on this system.", "Pemutaran video tidak tersedia di sistem ini.";
    background_dim: "Darken background", "Gelapkan latar";
    background_hint: "Live and video backgrounds are rendered at a reduced frame rate to stay light.",
        "Latar live dan video dirender dengan frame rate rendah agar tetap ringan.";

    // App and updates.
    app_and_updates: "App and updates", "Aplikasi dan pembaruan";
    start_with_windows: "Start with Windows", "Jalankan saat Windows mulai";
    check_updates_auto: "Check for updates on startup", "Periksa pembaruan saat mulai";
    check_updates: "Check for updates", "Periksa pembaruan";
    update_idle: "Check whether a newer version is available.", "Periksa apakah ada versi yang lebih baru.";
    update_checking: "Checking for updates...", "Memeriksa pembaruan...";
    update_latest: "boop is up to date.", "boop sudah versi terbaru.";
    update_download: "Download update", "Unduh pembaruan";
    update_downloading: "Downloading update...", "Mengunduh pembaruan...";
    update_install: "Restart and install", "Mulai ulang dan pasang";
    update_ready: "Update ready to install.", "Pembaruan siap dipasang.";
    version: "Version", "Versi";
    update_err_network: "Couldn't reach the update server. Check your connection.",
        "Tidak dapat menghubungi server pembaruan. Periksa koneksi Anda.";
    update_err_rate: "Too many requests. Please try again later.", "Terlalu banyak permintaan. Coba lagi nanti.";
    update_err_server: "The update server returned an unexpected response.",
        "Server pembaruan memberikan respons yang tidak terduga.";
    update_err_download: "The update couldn't be downloaded or verified.",
        "Pembaruan tidak dapat diunduh atau diverifikasi.";
    update_err_install: "The update couldn't be installed.", "Pembaruan tidak dapat dipasang.";
    update_err_generic: "Something went wrong. Please try again.", "Terjadi kesalahan. Silakan coba lagi.";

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

    /// A compact form of the language's own name for the selector.
    pub fn short_name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::Indonesian => "Indonesia",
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
        format!("{} {index}{tag} · {w}×{h}", s.monitor)
    }

    pub fn logic_rate(self, tick_hz: f32, target_fps: u32) -> String {
        match self {
            Language::English => format!(
                "Logic updates {tick_hz:.0} times per second, with a current limit of {target_fps} FPS. Frames are only drawn when the visuals change."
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

    pub fn update_available(self, v: &str) -> String {
        match self {
            Language::English => format!("Version {v} is available."),
            Language::Indonesian => format!("Versi {v} tersedia."),
        }
    }

    /// A localized summary of an updater error. The raw detail is meant for a tooltip.
    pub fn update_failed(self, e: &str) -> String {
        let s = self.strings();
        let has = |k: &str| e.contains(k);
        let reason = if has("rate limit") {
            s.update_err_rate
        } else if [
            "Opening network session",
            "Connecting",
            "Creating request",
            "Configuring request",
            "Sending request",
            "Receiving response",
            "Reading response",
        ]
        .iter()
        .any(|k| e.starts_with(k))
        {
            s.update_err_network
        } else if has("install") || has("relaunch") || has("locate") || has("aside") || has("update backup") || has("read the downloaded") {
            s.update_err_install
        } else if has("ownload") || has("save the update") || has("untrusted") || has("insecure") || has("response is too large") {
            s.update_err_download
        } else if has("GitHub") || has("version") || has("Release") || has("edirect") {
            s.update_err_server
        } else {
            s.update_err_generic
        };
        match self {
            Language::English => format!("Update failed: {reason}"),
            Language::Indonesian => format!("Pembaruan gagal: {reason}"),
        }
    }

    /// A localized summary of a background loading error.
    pub fn background_error(self, e: &str, video: bool) -> &'static str {
        let s = self.strings();
        if e == "no file selected" {
            s.no_file
        } else if e.starts_with("cannot open") || e.contains("path") {
            s.bg_err_open
        } else if e.ends_with("file is empty") {
            s.bg_err_empty
        } else if e.contains("Media Foundation") {
            s.bg_err_media
        } else if e.contains("too large") || e == "video is too small" || e.contains("zero size") || e.contains("unsupported video size") {
            s.bg_err_size
        } else if video {
            s.bg_err_video
        } else {
            s.bg_err_image
        }
    }

    pub fn log_level(self, level: &str) -> &str {
        let s = self.strings();
        match level {
            "off" => s.log_off,
            "error" => s.log_error,
            "warn" => s.log_warn,
            "info" => s.log_info,
            "debug" => s.log_debug,
            "trace" => s.log_trace,
            other => other,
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
