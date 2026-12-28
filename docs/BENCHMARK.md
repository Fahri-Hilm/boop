# Benchmark boop

Hasil pengukuran `boop.exe` versi 0.1.0 dari build GitHub Actions, dijalankan pada 28 Desember 2026.

## Perangkat uji

| Komponen | Spesifikasi |
|---|---|
| Sistem operasi | Windows 10 (build 19045) 64-bit |
| CPU | Intel Core i5-12500H, 16 thread |
| RAM | 16 GB |
| GPU | Intel Iris Xe dan NVIDIA GeForce RTX 3050 Laptop |
| Layar | 1920×1080 |
| Mikrofon | SteelSeries Sonar Microphone |

## Hasil

Overlay berukuran 320 px dan jendela pengaturan ditutup. Setiap skenario diukur selama 15 detik.

| Skenario | CPU (% satu core) | CPU (% total) | RAM (working set) | RAM privat |
|---|---:|---:|---:|---:|
| Diam, mikrofon mati | 0,15% | 0,010% | 16,6 MB | 4,6 MB |
| Mikrofon aktif | 0,52% | 0,033% | 17,0 MB | 4,7 MB |
| Animasi mengetik | 0,49% | 0,030% | 14,5 MB | 4,4 MB |
| Animasi bicara | 0,42% | 0,026% | 14,5 MB | 4,5 MB |
| Tidur | 0,09% | 0,005% | 14,5 MB | 4,4 MB |

CPU dihitung dari jumlah siklus proses. Saat jendela pengaturan terbuka, pemakaian RAM naik menjadi sekitar 26 MB.

## Pengujian fungsi

| Pengujian | Hasil |
|---|---|
| Overlay tampil transparan di atas desktop | Lulus |
| Judul jendela `boop — by FJ_Dev` | Lulus |
| Jendela pengaturan dibuka dan ditutup, semua tab tampil | Lulus |
| Hotkey overlay, tembus klik, dan ganti animasi | Lulus |
| Reaksi tangan terhadap keyboard | Lulus |
| Reaksi tangan dan mouse terhadap gerakan kursor | Lulus |
| Mikrofon terdeteksi dan bukaan mulut mengikuti level suara | Lulus |
| Karakter tertidur setelah tidak ada aktivitas | Lulus |
| Jendela overlay terdaftar sebagai jendela aplikasi untuk capture | Lulus |

## Belum diuji

- Capture langsung di dalam TikTok Studio Rust. Jika latar overlay tertangkap hitam, gunakan **Latar belakang** chroma key di tab Overlay.
- Pemakaian bersama game dan saat live streaming.
- Setup multi-monitor.
- Pencabutan mikrofon fisik saat aplikasi berjalan.

---

[Kembali ke README](../README.md)
