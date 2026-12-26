@echo off
chcp 65001 >nul
cd /d "%~dp0"
echo Menjalankan Kalkulator Modul Struktur...
echo Panel web akan terbuka di http://127.0.0.1:8787
echo Tekan Ctrl+C untuk berhenti.
cargo run --release
pause
