<div align="center">

<img src="docs/images/banner.png" alt="boop by FJ_Dev" width="100%">

**Karakter desktop yang ikut mengetik, menggerakkan mouse, dan bicara bersamamu.**

[![Build](https://github.com/Fahri-Hilm/boop/actions/workflows/build.yml/badge.svg)](https://github.com/Fahri-Hilm/boop/actions/workflows/build.yml)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?style=flat-square&logo=windows&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-stable-CE422B?style=flat-square&logo=rust&logoColor=white)
![License](https://img.shields.io/badge/License-MIT-8FB573?style=flat-square)
![Credit](https://img.shields.io/badge/by-FJ__Dev-D4AF37?style=flat-square)

[**Unduh boop.exe**](https://github.com/Fahri-Hilm/boop/releases/latest) ·
[Storyboard](docs/STORYBOARD.md) ·
[Konsep Desain](docs/CONCEPT_DESIGN.md) ·
[PRD](docs/BOOP_PRD_v1.2.txt) ·
[Benchmark](docs/BENCHMARK.md)

</div>

---

## Apa itu boop?

**boop** adalah overlay karakter transparan untuk Windows. Karakternya duduk di meja di pojok layarmu dan bereaksi langsung terhadap apa yang kamu lakukan: mengetik saat kamu mengetik, menggerakkan mouse saat kursor bergerak, dan membuka mulut saat kamu bicara. Kalau ditinggal lama, dia mengantuk lalu tertidur.

boop dibuat untuk streamer dan gamer yang ingin overlay hidup di desktop atau di atas game. Aplikasinya native, ditulis dengan Rust, dan cukup dijalankan dari satu file `boop.exe`.

<div align="center">
<img src="docs/images/preview.gif" alt="Pratinjau animasi boop" width="420">
</div>

## Fitur

| | Fitur | Penjelasan |
|---|---|---|
| 🪟 | **Overlay transparan** | Selalu di atas, tembus klik, bisa digeser, dikunci, diubah ukuran dan transparansinya. Mendukung multi-monitor. |
| ⌨️ | **Reaksi keyboard** | Tangan karakter menekan keyboard setiap kali kamu mengetik. |
| 🖱️ | **Reaksi mouse** | Tangan dan mouse karakter ikut bergeser searah gerakan kursor. |
| 👆 | **Klik mouse** | Jari telunjuk menekan saat klik kiri dan jari tengah saat klik kanan, lalu tombol mouse yang ditekan ikut menyala. |
| 🎮 | **WASD, spasi, dan Shift** | Jari manis menekan A, jari tengah menekan W dan S, telunjuk menekan D, jempol menekan spasi, kelingking menekan Shift, dan tombol yang ditekan menyala di keyboard. |
| 🎙️ | **Mulut reaktif suara** | Pilih mikrofonmu, lalu mulut bergerak mengikuti volume suara. Ada noise gate, sensitivitas, dan smoothing. |
| 😴 | **Perilaku hidup** | Bernapas, berkedip, mengantuk, tidur, dan bangun sendiri. |
| ⚙️ | **Pengaturan lengkap** | Dasbor, Karakter, Input & Hotkey, Audio, Overlay, dan Performa. |
| 📌 | **System tray** | Kontrol cepat dari ikon tray tanpa membuka jendela. |
| 🎥 | **Siap streaming** | Jendela bisa ditangkap software streaming, dengan opsi latar chroma key. |

## Storyboard

<div align="center">
<img src="docs/images/storyboard.png" alt="Storyboard boop" width="100%">
</div>

Lihat setiap adegan secara detail di [docs/STORYBOARD.md](docs/STORYBOARD.md).

## Konsep desain

<div align="center">
<img src="docs/images/concept_character_sheet.png" alt="Character sheet boop" width="100%">
<img src="docs/images/concept_palette.png" alt="Palet warna boop" width="100%">
</div>

Karakter digambar dengan gaya ilustrasi kartun bergaris tegas. Seluruh antarmuka memakai palet yang sama: charcoal gelap, off-white, cokelat kayu, dan aksen emas. Detailnya ada di [docs/CONCEPT_DESIGN.md](docs/CONCEPT_DESIGN.md).

## Tampilan pengaturan

<table>
  <tr>
    <td><img src="docs/images/ui_dasbor.png" alt="Dasbor"><br><sub>Dasbor</sub></td>
    <td><img src="docs/images/ui_audio.png" alt="Audio"><br><sub>Audio</sub></td>
  </tr>
  <tr>
    <td><img src="docs/images/ui_overlay.png" alt="Overlay"><br><sub>Overlay</sub></td>
    <td><img src="docs/images/ui_performa.png" alt="Performa"><br><sub>Performa</sub></td>
  </tr>
</table>

## Cara pakai

1. Unduh `boop.exe` dari [halaman Releases](https://github.com/Fahri-Hilm/boop/releases/latest).
2. Jalankan `boop.exe`. Karakter akan muncul di pojok kanan bawah layar.
3. Geser karakter ke posisi yang kamu mau.
4. Klik ikon boop di system tray dan pilih **Buka pengaturan** untuk memilih mikrofon dan mengatur tampilan.
5. Aktifkan **Tembus klik** supaya overlay tidak menghalangi game.
6. Untuk streaming, tambahkan jendela `boop — by FJ_Dev` sebagai sumber window capture di software streaming.

### Hotkey bawaan

| Hotkey | Aksi |
|---|---|
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>O</kbd> | Tampilkan atau sembunyikan overlay |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>C</kbd> | Nyalakan atau matikan tembus klik |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>M</kbd> | Nyalakan atau matikan reaksi mikrofon |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>A</kbd> | Ganti mode animasi: otomatis, tidur, demo bicara, demo mengetik |

Semua hotkey bisa diubah dari menu **Input & Hotkey**.

## Arsitektur

```mermaid
flowchart LR
  subgraph Masukan
    KB[Keyboard]
    MS[Mouse]
    MIC[Mikrofon]
  end
  KB --> Input[Raw Input]
  MS --> Input
  MIC --> Audio[Pemroses Audio]
  Input --> Behavior[Behavior Engine]
  Audio --> Behavior
  Behavior --> Anim[Animation Engine]
  Anim --> Render[Renderer]
  Render --> Overlay[Overlay Transparan]
  Tray[System Tray] --> UI[Pengaturan]
  UI --> Config[(config.toml)]
  Config -.-> Input
  Config -.-> Audio
  Config -.-> Overlay
```

| Modul | Tugas |
|---|---|
| [`src/overlay.rs`](src/overlay.rs) | Jendela Win32 transparan dengan alpha per piksel |
| [`src/render.rs`](src/render.rs) | Menyusun lapisan karakter dan hanya menggambar ulang saat ada perubahan |
| [`src/input.rs`](src/input.rs) | Mendeteksi aktivitas keyboard dan mouse |
| [`src/audio.rs`](src/audio.rs) | Menangkap mikrofon dan menghitung bukaan mulut |
| [`src/behavior.rs`](src/behavior.rs) | State machine perilaku karakter |
| [`src/animation.rs`](src/animation.rs) | Animasi napas, kedip, mengetik, mouse, mulut, dan tidur |
| [`src/hotkeys.rs`](src/hotkeys.rs) | Hotkey global dan deteksi konflik |
| [`src/tray.rs`](src/tray.rs) | Ikon dan menu system tray |
| [`src/ui.rs`](src/ui.rs) | Jendela pengaturan |
| [`src/config.rs`](src/config.rs) | Penyimpanan dan validasi konfigurasi |

## Privasi

- Audio mikrofon hanya dipakai untuk menghitung volume. Audio tidak direkam, disimpan, atau dikirim ke mana pun.
- Keyboard dibaca sebagai aktivitas. Hanya tombol WASD, spasi, Shift, dan klik kiri/kanan mouse yang dibedakan untuk animasi jari, dan tidak ada ketikan yang disimpan atau dicatat.
- Reaksi keyboard, mouse, dan mikrofon bisa dimatikan kapan saja.
- boop tidak membaca memori game dan tidak melakukan injeksi ke proses lain.

## Build dari source

Butuh [Rust](https://rustup.rs) dan Windows 10/11 64-bit.

```powershell
git clone https://github.com/Fahri-Hilm/boop.git
cd boop
cargo test
cargo build --release
```

Hasilnya ada di `target/release/boop.exe`. Konfigurasi disimpan di `%APPDATA%\boop\config.toml`.

Untuk membuat ulang aset karakter dan gambar dokumentasi:

```powershell
pip install pillow numpy
python scripts/build_character_layers.py
python scripts/build_docs_images.py
```

## Roadmap

- [x] Overlay transparan dan reaksi input
- [x] Reaksi mikrofon, perilaku karakter, dan hotkey
- [ ] Estimasi aktivitas game dan mode berkendara
- [ ] Character manager, skin, dan aksesori
- [ ] Animation Studio dan Behavior Studio
- [ ] Multi-karakter dan plugin

## Lisensi dan kredit

Dibuat oleh **FJ_Dev**. Dirilis di bawah lisensi [MIT](LICENSE).
