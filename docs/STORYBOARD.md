# Storyboard boop

Storyboard ini menunjukkan bagaimana karakter boop bereaksi terhadap aktivitas pengguna.

<img src="images/storyboard.png" alt="Ringkasan storyboard" width="100%">

```mermaid
stateDiagram-v2
  [*] --> Santai
  Santai --> Mengetik: ada ketikan
  Santai --> Mouse: kursor bergerak
  Santai --> Bicara: suara mikrofon
  Mengetik --> Santai: berhenti
  Mouse --> Santai: berhenti
  Bicara --> Santai: hening
  Santai --> Mengantuk: lama tanpa aktivitas
  Mengantuk --> Tidur: tetap tanpa aktivitas
  Mengantuk --> Santai: input atau suara
  Tidur --> Bangun: input atau suara
  Bangun --> Santai
```

## 01 · Santai

<img src="images/story_idle.png" alt="Santai" width="420">

Karakter duduk di meja, bernapas pelan, dan berkedip secara acak. Ini keadaan dasar saat tidak ada aktivitas.

## 02 · Mengetik

<img src="images/story_typing.png" alt="Mengetik" width="420">

Setiap ketikan membuat tangan karakter menekan keyboard. Ketikan yang beruntun menghasilkan gerakan menekan yang berulang. Jari manis menekan A, jari tengah menekan W dan S, dan telunjuk menekan D. Setiap jari bergerak sendiri dan tombolnya menyala. Saat spasi ditekan, jempol menekan tombol spasi, dan saat Shift ditekan, kelingking menekan tombol Shift.

## 03 · Mouse

<img src="images/story_mouse.png" alt="Mouse" width="420">

Tangan dan mouse bergeser mengikuti arah gerakan kursor, lalu kembali ke tengah saat mouse diam. Klik kiri menekan jari telunjuk dan menyalakan tombol kiri mouse, sedangkan klik kanan menekan jari tengah dan menyalakan tombol kanan mouse.

## 04 · Bicara

<img src="images/story_talking.png" alt="Bicara" width="420">

Mulut punya empat tingkat bukaan yang mengikuti volume mikrofon. Suara latar yang kecil disaring oleh noise gate.

## 05 · Tidur

<img src="images/story_sleep.png" alt="Tidur" width="420">

Setelah lama tanpa aktivitas, mata karakter mulai sayu, lalu kepalanya tertunduk dan dia tertidur. Waktu tunggunya bisa diatur.

## 06 · Bangun

<img src="images/story_wake.png" alt="Bangun" width="420">

Begitu ada ketikan, gerakan mouse, atau suara, karakter langsung terbangun dan kembali santai.

---

[Kembali ke README](../README.md)
