# Kalkulator Modul Struktur

Aplikasi lokal berbahasa **Rust** dengan panel web untuk estimasi awal
(preliminary sizing) ukuran struktur beton bertulang berdasarkan modul grid.

Contohnya, modul **5×8 m** berarti kolom utama berjarak 5 m pada satu arah
dan 8 m pada arah lainnya. Dari modul itu, jumlah lantai, fungsi bangunan,
bentuk kolom, tinggi antarlantai, dan mutu beton, aplikasi menghitung:

- diameter kolom bulat atau ukuran kolom persegi (interior, tepi, sudut)
- balok induk, balok rangka bentang pendek, balok anak, dan balok atap
- sloof bentang panjang dan bentang pendek
- tebal pelat lantai
- area tributari dan beban aksial pendekatan pada kolom interior

## Unduh versi siap pakai

Versi siap pakai ada di halaman
[Releases](https://github.com/GedeBayu/kalkulator-modul-struktur/releases/latest),
tidak perlu memasang Rust.

Windows: unduh `kalkulator-modul-struktur-v0.1.1-windows-x64.zip`, ekstrak,
lalu klik dua kali `kalkulator-modul-struktur.exe`. Panel web terbuka
otomatis di <http://127.0.0.1:8787>. Tutup jendela konsolnya untuk
berhenti. Karena exe belum ditandatangani digital, Windows SmartScreen
mungkin menampilkan peringatan — pilih **More info** lalu **Run anyway**.

Linux: unduh `kalkulator-modul-struktur-v0.1.1-linux-x64.tar.gz`, ekstrak,
lalu jalankan `./kalkulator-modul-struktur`.

## Menjalankan dari kode sumber

Butuh [Rust](https://rustup.rs). Tidak ada dependensi eksternal, jadi tidak
perlu mengunduh crate apa pun.

Windows: klik dua kali `jalankan.bat`, atau dari terminal:

```powershell
cargo run --release
```

Linux/macOS:

```bash
cargo run --release
```

Panel web terbuka otomatis di <http://127.0.0.1:8787>. Server hanya
mendengarkan di komputer lokal (127.0.0.1), tidak terbuka ke jaringan.
Tekan `Ctrl+C` untuk berhenti.

Pilihan lain:

```bash
cargo run --release -- --port 8790 --no-browser
```

## Contoh hasil

Modul 5×8 m, kantor, kolom bulat, f′c 30 MPa, tinggi antarlantai 4 m:

| Lantai | Kolom interior |
| ------ | -------------- |
| 2      | Ø40 cm         |
| 3      | Ø45 cm         |
| 4      | Ø50 cm         |

Untuk 2–3 lantai pada modul yang sama: balok induk 35×70 cm, balok rangka
bentang 5 m 30×50 cm, balok anak 25×50 cm, sloof 30×50 dan 25×40 cm,
pelat 15 cm. Ukuran balok ditulis lebar × tinggi dan tingginya sudah
termasuk tebal pelat.

## Cara hitung singkat

- Area tributari kolom interior = modul X × modul Y.
- Beban lantai terfaktor pendekatan menurut fungsi bangunan
  (hunian 11,0; kantor 12,3; pendidikan 12,0; komersial 13,5;
  parkir 11,5 kN/m²).
- Beban aksial kolom `Pu` = area tributari × beban lantai × jumlah lantai.
- Luas penampang kolom awal `Ag = Pu / (0,35 f′c)`, lalu diubah menjadi
  diameter atau sisi persegi dan dibulatkan ke atas kelipatan 5 cm,
  dengan diameter minimum praktis pada bentang panjang dan tambahan
  ukuran untuk tinggi antarlantai di atas 5 m.
- Tinggi balok awal sekitar bentang/12, dibulatkan ke atas kelipatan 5 cm.
- Sloof membesar mengikuti jumlah lantai karena beban kolom yang
  diikatnya ikut membesar.

## Batasan

Ini alat bantu tahap konsep dan gambar arsitektur, **bukan desain struktur
final**. Ukuran akhir, tulangan, fondasi, beban gempa, dan detail sambungan
tetap harus dihitung perencana struktur berdasarkan SNI yang berlaku,
kondisi tanah, dan sistem struktur bangunan sebenarnya.

## Struktur proyek

```text
src/main.rs      server HTTP lokal + mesin perhitungan + tes
web/index.html   panel web (ditanam ke dalam binary saat kompilasi)
jalankan.bat     jalan pintas menjalankan di Windows
```

## Tes

```bash
cargo test
```

Tes mengunci kalibrasi patokan modul 5×8 dan 8×8 yang menjadi dasar
aplikasi ini.
