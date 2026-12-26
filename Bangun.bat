@echo off
cd /d "%~dp0app"
cargo build --release
if errorlevel 1 goto gagal
copy /y "target\release\panel-posting.exe" "..\Panel Posting.exe"
if errorlevel 1 goto gagal
exit /b 0
:gagal
echo Gagal. Tutup Panel Posting bila masih terbuka, lalu coba lagi.
pause
exit /b 1
