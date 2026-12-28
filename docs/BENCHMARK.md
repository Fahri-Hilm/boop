# Benchmark boop

> Template pengujian performa — diisi setelah build Windows tersedia.

## Perangkat uji

| Item | Nilai |
|------|--------|
| OS | Windows 10/11 x64 |
| CPU | |
| RAM | |
| GPU | |
| Mikrofon | |
| Resolusi layar | |

## Skenario

1. **Idle** — overlay aktif, tanpa input, tanpa suara (5 menit)
2. **Mengetik** — aktivitas keyboard kontinu (2 menit)
3. **Mouse** — gerakan mouse aktif (2 menit)
4. **Mikrofon** — bicara normal + noise gate aktif (2 menit)
5. **Game + overlay** — open.mp / SA-MP windowed + overlay click-through (10 menit)
6. **Streaming** — TikTok Live Studio menangkap overlay (rekaman 5 menit)

## Hasil (isi setelah pengujian)

| Skenario | CPU rata-rata | RAM | GPU | Catatan |
|----------|---------------|-----|-----|---------|
| Idle | | | | |
| Mengetik | | | | |
| Mouse | | | | |
| Mikrofon | | | | |
| Game | | | | |
| Streaming | | | | |

## Kriteria lulus (dari PRD)

- Tanpa lonjakan CPU terus-menerus saat idle
- Audio tidak membuat animasi stutter
- Overlay tidak menurunkan performa game/streaming secara tidak wajar

## Capture TikTok Studio Rust

- [ ] Transparansi alpha benar (tanpa kotak hitam)
- [ ] Posisi/skala konsisten
- [ ] Click-through tidak mengganggu game

Tanggal pengujian: _belum diuji_
Oleh: FJ_Dev