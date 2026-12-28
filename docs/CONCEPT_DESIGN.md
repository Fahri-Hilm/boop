# Konsep Desain boop

## Arah visual

boop memakai gaya ilustrasi kartun dengan garis luar tegas dan bayangan lembut. Keseluruhan tampilannya terasa seperti setup seorang streamer: gelap, hangat, dan punya aksen emas.

## Karakter

<img src="images/concept_character_sheet.png" alt="Character sheet" width="100%">

Ciri utama karakter:

- Topi hitam dengan lidah abu-abu
- Mata biru
- Hoodie off-white
- Kalung emas
- Tato di leher

Karakter menghadap kamera dan duduk di belakang meja kayu, dengan tangan kiri di keyboard dan tangan kanan di mouse. Susunan keyboard mengikuti sudut pandang karakter: spasi berada paling dekat dengan badan, D di sisi kiri layar, A di sisi kanan, dan W di bawah S.

## Palet warna

<img src="images/concept_palette.png" alt="Palet warna" width="100%">

| Warna | Hex | Pemakaian |
|---|---|---|
| Charcoal | `#1C1C1E` | Latar jendela pengaturan |
| Panel | `#252528` | Panel samping |
| Card | `#2C2C30` | Kartu dan kontrol |
| Off-white | `#EEE8DC` | Teks utama |
| Muted | `#A8A094` | Teks sekunder |
| Wood | `#8B5E3C` | Garis tepi dan aksen hangat |
| Gold | `#D4AF37` | Tab aktif, tombol utama, dan sorotan |

## Susunan lapisan

<img src="images/concept_layers.png" alt="Lapisan karakter" width="100%">

Setiap lapisan adalah PNG transparan 1024×1024 yang sejajar. Urutan gambar dari belakang ke depan:

`body` → `eyes` → `mouth` → `desk` → `keyboard` → `mouse` → `hand_keyboard` → `hand_mouse`

| Lapisan | Varian | Gerakan |
|---|---|---|
| `body` | 1 | Naik turun pelan saat bernapas |
| `eyes` | terbuka, setengah, tertutup | Berkedip dan mengantuk |
| `mouth` | 4 tingkat bukaan | Mengikuti volume mikrofon |
| `sleep` | 1 | Menggantikan badan, mata, dan mulut |
| `desk`, `keyboard` | 1 | Diam |
| `mouse`, `hand_mouse` | 1 | Bergerak bersama mengikuti kursor |
| `hand_keyboard` | diam, menekan | Menekan saat ada ketikan |
| `finger_left`, `finger_right` | diam, menekan | Telunjuk untuk klik kiri, jari tengah untuk klik kanan |
| `finger_a`, `finger_ws`, `finger_d` | diam, menekan | Jari manis untuk A, jari tengah untuk W/S, dan telunjuk untuk D |
| `key_w_lit` sampai `key_d_lit` | 4 | Tombol WASD yang menyala saat ditekan |
| `finger_space`, `key_space_lit` | 3 | Jempol dan tombol spasi |
| `finger_shift`, `key_shift_lit` | 3 | Kelingking dan tombol Shift |
| `mouse_left_lit`, `mouse_right_lit` | 2 | Tombol mouse yang menyala saat diklik |

Definisi lengkapnya ada di [`character.toml`](../assets/characters/fj/character.toml).

## Antarmuka

Jendela pengaturan memakai tema gelap yang senada dengan karakter. Navigasi ada di sisi kiri, dan setiap kelompok pengaturan ditaruh dalam kartu. Aksen emas menandai bagian yang sedang aktif.

<img src="images/ui_dasbor.png" alt="Jendela pengaturan" width="100%">

---

[Kembali ke README](../README.md)
