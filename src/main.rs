//! Kalkulator Modul Struktur
//!
//! Aplikasi lokal berbahasa Rust dengan panel web. Server HTTP ditulis
//! memakai pustaka standar saja, jadi tidak ada dependensi eksternal dan
//! `cargo run --release` langsung bisa dipakai.
//!
//! Perhitungan di sini adalah estimasi awal (preliminary sizing) untuk
//! tahap konsep arsitektur: ukuran kolom, balok, sloof, dan pelat dari
//! modul grid (misalnya 5x8 m atau 8x8 m) dan jumlah lantai. Hasilnya
//! bukan desain struktur final dan tidak menggantikan perhitungan
//! perencana struktur berdasarkan SNI yang berlaku.

use std::collections::HashMap;
use std::env;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;

const PANEL_HTML: &str = include_str!("../web/index.html");
const PORT_BAWAAN: u16 = 8787;

// ---------------------------------------------------------------------------
// Model perhitungan
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Masukan {
    /// Jarak antar kolom arah X (meter).
    modul_x: f64,
    /// Jarak antar kolom arah Y (meter).
    modul_y: f64,
    lantai: u32,
    /// hunian | kantor | pendidikan | komersial | parkir
    fungsi: String,
    /// bulat | persegi
    bentuk_kolom: String,
    tinggi_lantai: f64,
    /// Mutu beton f'c (MPa).
    fc: f64,
}

impl Default for Masukan {
    fn default() -> Self {
        Self {
            modul_x: 5.0,
            modul_y: 8.0,
            lantai: 3,
            fungsi: "kantor".to_string(),
            bentuk_kolom: "bulat".to_string(),
            tinggi_lantai: 4.0,
            fc: 30.0,
        }
    }
}

#[derive(Debug, Clone)]
struct Hasil {
    area_tributari: f64,
    beban_per_lantai_kn: f64,
    pu_total_kn: f64,
    ag_perlu_cm2: f64,
    ukuran_mentah_cm: f64,
    kolom_interior_cm: i32,
    kolom_tepi_cm: i32,
    kolom_sudut_cm: i32,
    balok_induk: (i32, i32),
    balok_pendek: (i32, i32),
    balok_anak: (i32, i32),
    balok_atap: (i32, i32),
    sloof_panjang: (i32, i32),
    sloof_pendek: (i32, i32),
    tebal_pelat_cm: i32,
    catatan: Vec<String>,
}

/// Beban lantai terfaktor pendekatan (kN/m2), gabungan beban mati pelat,
/// balok, finishing, plafon/MEP, partisi, dan beban hidup fungsi bangunan.
fn beban_terfaktor(fungsi: &str) -> f64 {
    match fungsi {
        "hunian" => 11.0,
        "pendidikan" => 12.0,
        "komersial" => 13.5,
        "parkir" => 11.5,
        _ => 12.3, // kantor
    }
}

fn bulat_ke_atas_5(nilai_cm: f64) -> i32 {
    ((nilai_cm / 5.0).ceil() * 5.0) as i32
}

/// Ukuran balok (lebar, tinggi) cm dari bentangnya.
/// Tinggi awal sekitar bentang/12, dibulatkan ke atas kelipatan 5 cm.
fn ukuran_balok(bentang_m: f64, balok_rangka: bool) -> (i32, i32) {
    let mut tinggi = bulat_ke_atas_5(bentang_m * 100.0 / 12.0);
    if bentang_m <= 5.5 {
        // Bentang pendek tetap butuh kekakuan rangka yang cukup.
        tinggi += 5;
    }
    tinggi = tinggi.max(40);
    let lebar_min = if balok_rangka { 30 } else { 25 };
    let lebar = bulat_ke_atas_5(tinggi as f64 / 2.0).max(lebar_min);
    (lebar, tinggi)
}

fn hitung(m: &Masukan) -> Hasil {
    let modul_x = m.modul_x.clamp(2.0, 15.0);
    let modul_y = m.modul_y.clamp(2.0, 15.0);
    let lantai = m.lantai.clamp(1, 30);
    let tinggi_lantai = m.tinggi_lantai.clamp(2.6, 10.0);
    let fc = m.fc.clamp(15.0, 50.0);
    let bulat = m.bentuk_kolom != "persegi";

    let bentang_panjang = modul_x.max(modul_y);
    let bentang_pendek = modul_x.min(modul_y);
    let area_tributari = modul_x * modul_y;

    // Beban aksial kolom interior. Beban atap dianggap sama dengan lantai
    // biasa supaya estimasinya konservatif.
    let beban_per_lantai_kn = area_tributari * beban_terfaktor(&m.fungsi);
    let pu_total_kn = beban_per_lantai_kn * lantai as f64;

    // Luas penampang kolom awal: Ag = Pu / (0,35 f'c).
    // Koefisien 0,35 memberi ruang untuk momen, kelangsingan, dan tulangan.
    let ag_perlu_m2 = pu_total_kn * 1000.0 / (0.35 * fc * 1_000_000.0);
    let ukuran_mentah_cm = if bulat {
        (4.0 * ag_perlu_m2 / std::f64::consts::PI).sqrt() * 100.0
    } else {
        ag_perlu_m2.sqrt() * 100.0
    };

    let mut kolom = bulat_ke_atas_5(ukuran_mentah_cm).max(30);
    if bulat && bentang_panjang >= 7.5 && lantai >= 2 {
        // Kolom bulat pada bentang panjang butuh diameter minimum praktis
        // untuk kekakuan rangka dan pertemuan balok-kolom.
        kolom = kolom.max(40);
    }
    if !bulat && area_tributari >= 56.0 {
        kolom = kolom.max(35);
    }
    if tinggi_lantai > 5.0 {
        kolom += 5;
    }
    if tinggi_lantai > 7.0 {
        kolom += 5;
    }

    let balok_induk = ukuran_balok(bentang_panjang, true);
    let balok_pendek = ukuran_balok(bentang_pendek, true);
    // Balok anak membentang arah pendek dan membagi bentang panjang
    // menjadi dua panel pelat.
    let balok_anak = ukuran_balok(bentang_pendek, false);
    let balok_atap = (balok_induk.0, (balok_induk.1 - 10).max(40));

    // Sloof membesar mengikuti beban kolom yang diikatnya.
    let (tambah_tinggi_sloof, lebar_sloof_panjang, lebar_sloof_pendek) = match lantai {
        1 => (-10, 25, 20),
        2..=3 => (0, 30, 25),
        _ => (10, 35, 30),
    };
    let sloof_panjang = (
        lebar_sloof_panjang,
        (balok_induk.1 - 20 + tambah_tinggi_sloof).max(30),
    );
    let sloof_pendek = (
        lebar_sloof_pendek,
        (balok_pendek.1 - 10 + tambah_tinggi_sloof).max(30),
    );

    // Panel pelat setelah dipasang balok anak: bentang_pendek x
    // (bentang_panjang / 2). Tebal awal dari sisi pendek panel.
    let sisi_pendek_panel = bentang_pendek.min(bentang_panjang / 2.0);
    let tebal_pelat_cm = ((sisi_pendek_panel * 100.0 / 28.0).ceil() as i32).max(12);

    let mut catatan = vec![
        "Ukuran balok ditulis lebar x tinggi, tinggi sudah termasuk tebal pelat.".to_string(),
        "Kolom tepi dan sudut hanya dikurangi sedikit dari kolom interior supaya kekakuan rangka dan bekisting tetap rapi.".to_string(),
        "Sloof dihitung sebagai pengikat antar fondasi/pile cap dengan bentang bebas; sloof di atas fondasi menerus bisa lebih kecil.".to_string(),
    ];
    if bentang_panjang > 10.0 {
        catatan.push(
            "Bentang di atas 10 m: pertimbangkan balok prategang, baja, atau sistem pelat khusus."
                .to_string(),
        );
    }
    if lantai > 8 {
        catatan.push(
            "Di atas 8 lantai biasanya dibutuhkan dinding geser/core untuk menahan beban lateral."
                .to_string(),
        );
    }
    if tinggi_lantai > 5.0 {
        catatan.push(
            "Tinggi antarlantai di atas 5 m: ukuran kolom sudah dinaikkan satu tingkat karena kelangsingan."
                .to_string(),
        );
    }
    if m.fungsi == "komersial" {
        catatan.push(
            "Fungsi komersial memakai beban lantai lebih besar; gudang dan industri berat perlu perhitungan khusus."
                .to_string(),
        );
    }

    Hasil {
        area_tributari,
        beban_per_lantai_kn,
        pu_total_kn,
        ag_perlu_cm2: ag_perlu_m2 * 10_000.0,
        ukuran_mentah_cm,
        kolom_interior_cm: kolom,
        kolom_tepi_cm: (kolom - 5).max(30),
        kolom_sudut_cm: (kolom - 10).max(30),
        balok_induk,
        balok_pendek,
        balok_anak,
        balok_atap,
        sloof_panjang,
        sloof_pendek,
        tebal_pelat_cm,
        catatan,
    }
}

fn label_kolom(bentuk: &str, ukuran_cm: i32) -> String {
    if bentuk == "persegi" {
        format!("{ukuran_cm}×{ukuran_cm} cm")
    } else {
        format!("Ø{ukuran_cm} cm")
    }
}

fn hasil_ke_json(m: &Masukan, h: &Hasil) -> String {
    let catatan = h
        .catatan
        .iter()
        .map(|c| format!("\"{}\"", c.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        concat!(
            "{{",
            "\"modul_x\":{:.2},\"modul_y\":{:.2},\"lantai\":{},",
            "\"area_tributari\":{:.2},\"beban_per_lantai_kn\":{:.1},",
            "\"beban_per_lantai_ton\":{:.1},\"pu_total_kn\":{:.0},\"pu_total_ton\":{:.0},",
            "\"ag_perlu_cm2\":{:.0},\"ukuran_mentah_cm\":{:.1},",
            "\"kolom_interior\":\"{}\",\"kolom_tepi\":\"{}\",\"kolom_sudut\":\"{}\",",
            "\"balok_induk\":\"{}×{} cm\",\"balok_pendek\":\"{}×{} cm\",",
            "\"balok_anak\":\"{}×{} cm\",\"balok_atap\":\"{}×{} cm\",",
            "\"sloof_panjang\":\"{}×{} cm\",\"sloof_pendek\":\"{}×{} cm\",",
            "\"tebal_pelat_cm\":{},\"catatan\":[{}]",
            "}}"
        ),
        m.modul_x,
        m.modul_y,
        m.lantai,
        h.area_tributari,
        h.beban_per_lantai_kn,
        h.beban_per_lantai_kn / 9.81,
        h.pu_total_kn,
        h.pu_total_kn / 9.81,
        h.ag_perlu_cm2,
        h.ukuran_mentah_cm,
        label_kolom(&m.bentuk_kolom, h.kolom_interior_cm),
        label_kolom(&m.bentuk_kolom, h.kolom_tepi_cm),
        label_kolom(&m.bentuk_kolom, h.kolom_sudut_cm),
        h.balok_induk.0,
        h.balok_induk.1,
        h.balok_pendek.0,
        h.balok_pendek.1,
        h.balok_anak.0,
        h.balok_anak.1,
        h.balok_atap.0,
        h.balok_atap.1,
        h.sloof_panjang.0,
        h.sloof_panjang.1,
        h.sloof_pendek.0,
        h.sloof_pendek.1,
        h.tebal_pelat_cm,
        catatan
    )
}

// ---------------------------------------------------------------------------
// Server HTTP lokal (pustaka standar saja)
// ---------------------------------------------------------------------------

fn urai_query(query: &str) -> HashMap<String, String> {
    let mut hasil = HashMap::new();
    for pasangan in query.split('&') {
        if let Some((kunci, nilai)) = pasangan.split_once('=') {
            hasil.insert(kunci.to_string(), dekode_url(nilai));
        }
    }
    hasil
}

fn dekode_url(teks: &str) -> String {
    let byte = teks.as_bytes();
    let mut keluar = Vec::with_capacity(byte.len());
    let mut i = 0;
    while i < byte.len() {
        match byte[i] {
            b'+' => {
                keluar.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < byte.len() => {
                let hex = std::str::from_utf8(&byte[i + 1..i + 3]).unwrap_or("");
                if let Ok(nilai) = u8::from_str_radix(hex, 16) {
                    keluar.push(nilai);
                    i += 3;
                } else {
                    keluar.push(byte[i]);
                    i += 1;
                }
            }
            b => {
                keluar.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&keluar).into_owned()
}

fn masukan_dari_query(query: &str) -> Masukan {
    let q = urai_query(query);
    let bawaan = Masukan::default();
    let ambil_f64 = |kunci: &str, cadangan: f64| {
        q.get(kunci)
            .and_then(|v| v.replace(',', ".").parse::<f64>().ok())
            .unwrap_or(cadangan)
    };
    Masukan {
        modul_x: ambil_f64("modul_x", bawaan.modul_x),
        modul_y: ambil_f64("modul_y", bawaan.modul_y),
        lantai: q
            .get("lantai")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(bawaan.lantai),
        fungsi: q.get("fungsi").cloned().unwrap_or(bawaan.fungsi),
        bentuk_kolom: q
            .get("bentuk_kolom")
            .cloned()
            .unwrap_or(bawaan.bentuk_kolom),
        tinggi_lantai: ambil_f64("tinggi_lantai", bawaan.tinggi_lantai),
        fc: ambil_f64("fc", bawaan.fc),
    }
}

fn kirim_respons(stream: &mut TcpStream, status: &str, tipe: &str, isi: &str) {
    let respons = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {tipe}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{isi}",
        isi.len()
    );
    let _ = stream.write_all(respons.as_bytes());
    let _ = stream.flush();
}

fn tangani_koneksi(mut stream: TcpStream) {
    let mut pembaca = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut baris_pertama = String::new();
    if pembaca.read_line(&mut baris_pertama).is_err() {
        return;
    }
    // Habiskan header permintaan.
    loop {
        let mut baris = String::new();
        match pembaca.read_line(&mut baris) {
            Ok(0) => break,
            Ok(_) if baris == "\r\n" || baris == "\n" => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }

    let target = baris_pertama
        .split_whitespace()
        .nth(1)
        .unwrap_or("/")
        .to_string();
    let (jalur, query) = match target.split_once('?') {
        Some((j, q)) => (j, q),
        None => (target.as_str(), ""),
    };

    match jalur {
        "/" | "/index.html" => kirim_respons(&mut stream, "200 OK", "text/html", PANEL_HTML),
        "/api/hitung" => {
            let masukan = masukan_dari_query(query);
            let hasil = hitung(&masukan);
            kirim_respons(
                &mut stream,
                "200 OK",
                "application/json",
                &hasil_ke_json(&masukan, &hasil),
            );
        }
        "/api/sehat" => kirim_respons(
            &mut stream,
            "200 OK",
            "application/json",
            "{\"ok\":true,\"aplikasi\":\"kalkulator-modul-struktur\"}",
        ),
        "/favicon.ico" => kirim_respons(&mut stream, "204 No Content", "text/plain", ""),
        _ => kirim_respons(
            &mut stream,
            "404 Not Found",
            "text/plain",
            "Tidak ditemukan.",
        ),
    }
}

fn buka_browser(url: &str) {
    #[cfg(target_os = "windows")]
    {
        // rundll32 FileProtocolHandler paling andal membuka browser bawaan;
        // cmd start jadi cadangan bila spawn-nya gagal.
        let hasil = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
        if hasil.is_err() {
            let _ = std::process::Command::new("cmd")
                .args(["/C", "start", "", url])
                .spawn();
        }
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

fn main() {
    let argumen: Vec<String> = env::args().skip(1).collect();
    if argumen.iter().any(|a| a == "--help" || a == "-h") {
        println!("Kalkulator Modul Struktur");
        println!("Pemakaian: kalkulator-modul-struktur [--port 8787] [--no-browser]");
        println!("Panel web lokal untuk estimasi awal ukuran kolom, balok, sloof, dan pelat.");
        return;
    }

    let mut port = env::var("PORT")
        .ok()
        .and_then(|v| v.parse::<u16>().ok())
        .unwrap_or(PORT_BAWAAN);
    let mut tanpa_browser = env::var_os("NO_BROWSER").is_some();
    let mut i = 0;
    while i < argumen.len() {
        match argumen[i].as_str() {
            "--port" if i + 1 < argumen.len() => {
                if let Ok(p) = argumen[i + 1].parse::<u16>() {
                    port = p;
                }
                i += 1;
            }
            "--no-browser" => tanpa_browser = true,
            _ => {}
        }
        i += 1;
    }

    // Bila port bawaan sedang dipakai (mis. klik dua kali saat instance
    // pertama masih jalan), coba port berikutnya sampai dapat yang bebas,
    // supaya jendela tidak langsung tertutup tanpa penjelasan.
    let mut pendengar = None;
    let mut port_terpakai = port;
    let mut galat_terakhir = None;
    for calon in port..=port.saturating_add(20) {
        match TcpListener::bind(format!("127.0.0.1:{calon}")) {
            Ok(p) => {
                pendengar = Some(p);
                port_terpakai = calon;
                break;
            }
            Err(e) => galat_terakhir = Some(e),
        }
    }
    let pendengar = match pendengar {
        Some(p) => p,
        None => {
            eprintln!(
                "Tidak bisa membuka port {port} sampai {}: {}",
                port.saturating_add(20),
                galat_terakhir.map(|e| e.to_string()).unwrap_or_default()
            );
            eprintln!("Tekan Enter untuk menutup jendela ini.");
            let mut baris = String::new();
            let _ = std::io::stdin().read_line(&mut baris);
            std::process::exit(1);
        }
    };

    let url = format!("http://127.0.0.1:{port_terpakai}");
    println!("Kalkulator Modul Struktur berjalan di {url}");
    if port_terpakai != port {
        println!("Port {port} sedang dipakai, jadi memakai port {port_terpakai}.");
    }
    println!("Panel web dibuka di browser. Bila tidak terbuka, buka alamat di atas manual.");
    println!("Jangan tutup jendela ini selama panel dipakai. Tekan Ctrl+C untuk berhenti.");
    if !tanpa_browser {
        buka_browser(&url);
    }

    for koneksi in pendengar.incoming() {
        match koneksi {
            Ok(stream) => {
                thread::spawn(move || tangani_koneksi(stream));
            }
            Err(e) => eprintln!("Koneksi gagal: {e}"),
        }
    }
}

// ---------------------------------------------------------------------------
// Tes kalibrasi terhadap patokan yang dibahas: modul 5x8 dan 8x8
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn masukan(modul_x: f64, modul_y: f64, lantai: u32, bentuk: &str) -> Masukan {
        Masukan {
            modul_x,
            modul_y,
            lantai,
            bentuk_kolom: bentuk.to_string(),
            ..Masukan::default()
        }
    }

    #[test]
    fn modul_5x8_kolom_bulat() {
        assert_eq!(hitung(&masukan(5.0, 8.0, 2, "bulat")).kolom_interior_cm, 40);
        assert_eq!(hitung(&masukan(5.0, 8.0, 3, "bulat")).kolom_interior_cm, 45);
        assert_eq!(hitung(&masukan(5.0, 8.0, 4, "bulat")).kolom_interior_cm, 50);
    }

    #[test]
    fn modul_5x8_balok_dan_sloof() {
        let h = hitung(&masukan(5.0, 8.0, 3, "bulat"));
        assert_eq!(h.balok_induk, (35, 70));
        assert_eq!(h.balok_pendek, (30, 50));
        assert_eq!(h.balok_anak, (25, 50));
        assert_eq!(h.sloof_panjang, (30, 50));
        assert_eq!(h.sloof_pendek, (25, 40));
        assert_eq!(h.tebal_pelat_cm, 15);
    }

    #[test]
    fn modul_8x8_kolom_persegi() {
        assert_eq!(hitung(&masukan(8.0, 8.0, 2, "persegi")).kolom_interior_cm, 40);
        assert_eq!(hitung(&masukan(8.0, 8.0, 4, "persegi")).kolom_interior_cm, 55);
        assert_eq!(hitung(&masukan(8.0, 8.0, 6, "persegi")).kolom_interior_cm, 70);
    }

    #[test]
    fn query_dan_json() {
        let m = masukan_dari_query("modul_x=5&modul_y=8&lantai=3&bentuk_kolom=bulat");
        let json = hasil_ke_json(&m, &hitung(&m));
        assert!(json.contains("\"kolom_interior\":\"Ø45 cm\""));
        assert!(json.contains("\"balok_induk\":\"35×70 cm\""));
    }
}
