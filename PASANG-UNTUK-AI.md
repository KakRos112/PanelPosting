# Memasang Panel Posting di PC lain: panduan untuk agen AI

Dokumen ini untuk agen AI (Claude Code, Codex, atau sejenisnya) yang membantu pemilik aplikasi memasang Panel Posting di PC Windows lain. Pemiliknya bukan programmer: jawab dalam bahasa Indonesia, ringkas, dan jalankan sendiri semua yang bisa dijalankan.

Contoh perintah dari pemilik: *"Baca PASANG-UNTUK-AI.md lalu bantu pasang di PC ini."*

## Yang dipasang

Satu aplikasi, `Panel Posting.exe`, dengan dua folder yang harus berada di sampingnya:

| Isi | Fungsi |
| --- | --- |
| `Panel Posting.exe` | Aplikasinya. Tidak perlu instalasi. |
| `studio` | Rupa Studio (Node.js): gambar, prompt, caption, daftar produk. Dinyalakan dan dimatikan oleh panel. Jangan dipasang sebagai layanan dan jangan dijalankan terpisah. |
| `tools\scrcpy` | ADB untuk HP (TikTok dan Shopee Video). |
| `tugas` | Langkah siap pakai untuk diimpor. |
| `data` | Dibuat otomatis saat pertama dibuka: akun, login, jadwal. |

## Aturan

1. **Jangan menyalin `data\state.json` atau seluruh folder `data` dari PC lama.** Jadwalnya ikut, sehingga video yang sama bisa terposting dua kali. Yang boleh disalin hanya `data\studio` (lihat langkah 6).
2. Jangan menyalin `data\chrome`. Login di dalamnya terikat ke PC lama dan tidak akan jalan.
3. Jangan meminta, membaca, menampilkan, atau menyimpan sandi, cookies, atau token. Semua login dikerjakan sendiri oleh pemilik.
4. Jangan memposting, menekan **Posting sekarang**, membuat jadwal, atau menjalankan antrean **Produksi** untuk menguji. Produksi memakai kredit Google Flow yang berbayar.
5. Jangan menghapus atau menimpa folder yang sudah ada. Bila folder tujuan sudah berisi Panel Posting, berhenti dan tanyakan dulu.
6. Port 3211 dipakai Studio. Bila sudah dipakai program lain, sebutkan programnya dan minta pemilik menutupnya; jangan mematikannya sendiri.

## Langkah 1. Periksa PC

Perlu Windows 10 atau 11 64-bit. Jalankan di PowerShell:

```powershell
[Environment]::Is64BitOperatingSystem; (Get-CimInstance Win32_OperatingSystem).Caption
Get-PSDrive -PSProvider FileSystem | Select-Object Name, @{n='SisaGB';e={[int]($_.Free/1GB)}}
foreach ($p in 'winget','node','npm.cmd','ffmpeg','ffprobe','codex.cmd') { "$p : " + (Get-Command $p -ErrorAction SilentlyContinue).Source }
Test-Path "$env:ProgramFiles\Google\Chrome\Application\chrome.exe", "${env:ProgramFiles(x86)}\Google\Chrome\Application\chrome.exe", "$env:LOCALAPPDATA\Google\Chrome\Application\chrome.exe"
Get-NetTCPConnection -LocalPort 3211 -State Listen -ErrorAction SilentlyContinue
```

Lewati yang sudah terpasang di langkah 2.

## Langkah 2. Pasang program pendukung

```powershell
winget install --id Google.Chrome -e --accept-source-agreements --accept-package-agreements
winget install --id OpenJS.NodeJS.LTS -e
winget install --id Gyan.FFmpeg -e
winget install --id Microsoft.VCRedist.2015+.x64 -e
winget install --id Microsoft.EdgeWebView2Runtime -e
```

- Node.js harus versi **24 atau lebih baru** (`node -v`), karena Studio memakai `node:sqlite` dan `fs.globSync`.
- WebView2 biasanya sudah ada di Windows 11; pesan "sudah terpasang" boleh diabaikan.
- Jendela izin administrator harus diklik pemilik.
- Tanpa `winget`: unduh dari situs resminya (google.com/chrome, nodejs.org, gyan.dev/ffmpeg, learn.microsoft.com).
- PATH baru terbaca setelah terminal dibuka ulang. Bila terminalmu tidak bisa dibuka ulang, muat ulang PATH:

```powershell
$env:Path = [Environment]::GetEnvironmentVariable('Path','Machine') + ';' + [Environment]::GetEnvironmentVariable('Path','User')
```

Lalu pasang Codex, yang dipakai Studio untuk membuat gambar dan teks:

```powershell
npm.cmd install -g @openai/codex
codex.cmd --version
```

- Harus lewat `npm install -g`. Studio mencarinya di `%APPDATA%\npm\node_modules\@openai\codex`; ekstensi VS Code atau aplikasi desktop Codex tidak terbaca.
- Pakai `npm.cmd` dan `codex.cmd`, karena versi `.ps1` bisa ditolak oleh execution policy.
- Minta pemilik menjalankan `codex.cmd login` dan masuk dengan akun ChatGPT-nya di browser. Periksa dengan `codex.cmd login status`.

## Langkah 3. Letakkan foldernya

Bila pemilik punya ZIP-nya (`PanelPosting-Paket-*.zip`), ekstrak ke `D:\PanelPosting`. Tanpa drive D, pakai `C:\PanelPosting`. Hindari `Program Files`, folder OneDrive, dan flashdisk, karena panel menulis datanya di samping exe.

`Panel Posting.exe`, `studio`, dan `tools` harus berada langsung di folder itu, bukan satu folder lebih dalam.

`studio\node_modules` sudah ikut di dalam ZIP. Bila tidak ada atau rusak:

```powershell
cd D:\PanelPosting\studio
npm.cmd ci --omit=dev
```

Tanpa ZIP, bangun dari kode sumber: ikuti bagian **Memasang dari kode sumber** di `README.md`. Itu memerlukan Rust, Visual Studio Build Tools (C++), dan berkas scrcpy.

## Langkah 4. Buka panel dan periksa

Minta pemilik membuka `Panel Posting.exe`. Bila Windows SmartScreen muncul (aplikasinya tidak bertanda tangan digital), pemilik memilih **More info** lalu **Run anyway**, hanya bila berkasnya memang dari PC-nya sendiri.

Buka tab **Studio** di panel, tunggu sebentar, lalu periksa:

```powershell
curl.exe -s http://127.0.0.1:3211/api/status
Get-Content D:\PanelPosting\data\studio.log -Tail 20
```

Studio siap bila alamat itu menjawab JSON. Koneksi ChatGPT tampil di kanan atas tab Studio sebagai **ChatGPT terhubung**.

## Langkah 5. Atur bersama pemilik

1. **Akun**: klik **Tambah akun** untuk tiap halaman atau HP.
2. **Facebook**: klik **Buka Chrome** lalu login di jendela itu, atau pakai **Impor cookies**.
3. **Google Flow**: login dari tab **Produksi**, lewat menu akun Flow.
4. **TikTok dan Shopee di HP**: di HP aktifkan Opsi pengembang, **USB debugging**, dan pada HP Xiaomi juga **USB debugging (Security settings)**. Colok kabel data, lalu setujui izinnya di layar HP. Periksa:

   ```powershell
   & "D:\PanelPosting\tools\scrcpy\adb.exe" devices
   ```

   Statusnya harus `device`. `unauthorized` berarti izinnya belum disetujui di HP. Kosong berarti kabelnya hanya untuk mengisi daya, atau driver USB HP belum terpasang.
5. **Tugas**: menu titik tiga di samping nama tugas, **Impor tugas**, lalu pilih `tugas\tugas-terbaru.json`, atau `tugas\semua-tugas.json` bila tidak ada. Pilih akun Facebook, TikTok, atau Shopee untuk melihat tugas jenisnya masing-masing.
6. **Folder video**: bawaannya `D:\Konten\Siap Posting`. Folder di tab **Konten** dan folder di **Pilih video** pada Daftar produk Studio harus sama. Ganti keduanya bila PC ini tidak punya drive D.
7. **Lagu** untuk Produksi dipilih ulang, karena lokasinya berbeda di tiap PC.

Nama tombol di langkah tugas bergantung pada bahasa dan versi aplikasi, dan sasaran berupa titik layar bergantung pada ukuran HP. Uji langkah satu per satu dengan ikon putar. **Jalankan** dan **Coba** selalu berhenti sebelum Publikasikan.

## Langkah 6. Memindahkan produk Studio (bila diminta)

Isinya produk, gambar, prompt, dan galeri. Setelah disalin, data di kedua PC berdiri sendiri dan tidak saling tersambung.

1. Keluar dari panel di **kedua** PC lewat ikon di dekat jam, **Keluar**. Menutup jendelanya saja belum mematikan Studio.
2. Di PC baru, ganti nama `data\studio` yang sudah ada, jangan dihapus.
3. Salin `data\studio` dari PC lama ke tempat yang sama di PC baru.
4. Salin video ke lokasi yang sama persis dengan PC lama. Bila lokasinya berbeda, videonya tertulis **File tidak ditemukan** dan perlu dipasang lagi.

## Langkah 7. Ekstensi riset Shopee (bila dipakai)

Produk dikirim ke Studio oleh ekstensi Chrome **Shopee Analyzer**, yang tidak termasuk paket ini. Salin folder `D:\GetShopee V2\dist` dari PC lama, buka `chrome://extensions` di Chrome yang biasa dipakai, aktifkan **Developer mode**, lalu **Load unpacked**. Panel harus terbuka saat mengirim produk.

## Bila ada masalah

| Gejala | Penyebab dan perbaikan |
| --- | --- |
| "Node.js belum terpasang di PC ini" | Node.js belum ada atau PATH lama. Keluar dari panel lewat ikon di dekat jam, buka lagi. Bila tetap, keluar-masuk Windows. |
| "Komponen Studio belum terpasang" | `studio\node_modules` tidak ada. Jalankan `npm.cmd ci --omit=dev` di folder `studio`. |
| "Port 3211 sudah dipakai program lain" | Biasanya Rupa Studio lama. Tutup lewat ikonnya di dekat jam. |
| "Folder studio tidak ada" | `studio` tidak berada di samping exe. |
| ChatGPT tidak terhubung | `codex.cmd login status`. Pastikan Codex dipasang lewat npm, lalu klik indikator koneksi untuk mengecek ulang. |
| "FFmpeg belum terpasang di PC ini" | `ffmpeg -version` dan `ffprobe -version` harus jalan di terminal baru, lalu buka ulang panel. |
| Studio berhenti saat dinyalakan | Baca `data\studio.log`. Galat `onnxruntime` atau `DLL` berarti VCRedist belum terpasang. |
| "Google Chrome tidak ditemukan" | Chrome harus terpasang di lokasi bawaannya. |
| Jendela panel kosong atau tidak muncul | Pasang WebView2 Runtime. |

## Selesai bila

- `node -v` 24 ke atas; `ffmpeg`, `ffprobe`, dan `codex.cmd login status` berhasil.
- `http://127.0.0.1:3211/api/status` menjawab selama panel terbuka.
- Tab Studio tampil dan ChatGPT terhubung.
- Akun yang dipakai sudah login, HP berstatus `device`, dan tugasnya sudah diimpor.

Tutup dengan laporan singkat: apa yang terpasang, apa yang belum, dan ingatkan bahwa **satu akun hanya boleh dijadwalkan di satu PC**, PC tidak boleh tidur, dan panel harus tetap terbuka atau di tray saat jamnya posting.
