# Panel Posting

Aplikasi Windows untuk mengunggah Reels ke fanspage lewat Google Chrome yang terinstal, tanpa ekstensi.
Tombol Publish hanya ditekan oleh langkah **Publikasikan**, dan hanya untuk posting dari antrean. **Jalankan** dan **Coba** selalu berhenti sebelumnya.

## Memasang di PC lain

Minta agen AI (Claude Code atau Codex) membaca [PASANG-UNTUK-AI.md](PASANG-UNTUK-AI.md) lalu membantu memasangnya. Isinya juga bisa diikuti sendiri.

## Memasang dari kode sumber

Perlu Windows 10/11, Google Chrome, [Rust](https://rustup.rs), dan [Node.js](https://nodejs.org) 24 atau lebih baru.

1. Untuk TikTok dan Shopee, unduh `scrcpy-win64` 5.2 dari [rilis scrcpy](https://github.com/Genymobile/scrcpy/releases), lalu salin
   `adb.exe`, `AdbWinApi.dll`, dan `AdbWinUsbApi.dll` ke `tools/scrcpy`. Tidak perlu bila hanya memakai Facebook.
2. Untuk tab **Studio**, ikuti pemasangan di `studio/README.md` (Codex, FFmpeg, dan `npm install`).
3. Jalankan `Bangun.bat`. Hasilnya `Panel Posting.exe` di folder ini.
4. Langkah siap pakai ada di `tugas/semua-tugas.json`: menu titik tiga di samping nama tugas, lalu **Impor tugas**.
   Nama tombol bergantung pada bahasa dan versi aplikasinya, jadi mungkin perlu disesuaikan.

## Memakai

1. Buka `Panel Posting.exe`, lalu klik **Buka Chrome**.
2. Login Facebook di jendela itu, atau klik **Impor cookies**. Cukup sekali per akun. Setelah cookies diterima, panel muncul lagi di depan dan menawarkan menutup Chrome.
3. Klik **Ubah akun** bila alamat fanspage perlu diganti.
4. Klik video di galeri tengah. Ikon putar di kartunya memutar video di tempat; caption, link, dan hashtag terisi
   otomatis dari produk Rupa Studio yang memakai video itu.
5. Pilih **Tugas** di kanan, lalu klik **Jalankan**.
6. Langkah yang belum punya sasaran ditandai kuning. Pilih langkahnya, klik **Pilih di Chrome**, lalu klik elemennya. Cukup sekali.

## Menyusun tugas

- **Kelola** membuat, mengganti nama, menduplikat, dan menghapus tugas.
- Di tiap baris, ikon putar mencoba langkah itu saja. Klik kanan lalu **Jalankan dari sini** menjalankan sampai selesai. Lebar kolom diatur dengan menyeret garis batasnya.
- Klik langkah untuk mengubahnya di bawah daftar, klik lagi untuk menutupnya. Seret untuk memindahkan, Escape membatalkan.
- **Ekspor** dan **Impor** di menu titik tiga memindahkan tugas lewat file JSON, misalnya dari mode dev ke live. Isinya hanya langkah; akun, caption, dan jadwal tidak ikut. Impor selalu menambah tugas baru dan tidak menimpa yang ada.
- Klik kanan untuk menyalin, menempel (juga ke tugas lain), mematikan, atau menghapus.
- Keyboard: panah atas/bawah, Alt+panah memindahkan, Ctrl+C, Ctrl+V, Ctrl+D, Delete.
- Ikon panah melengkung mengurungkan dan mengulangi perubahan langkah (Ctrl+Z, Ctrl+Y). Riwayatnya hilang saat aplikasi ditutup.
- Ikon gembok mengunci langkah tugas ini. Tugas terkunci tetap bisa dijalankan, tetapi tidak bisa diubah atau dihapus.
- Ikon mata di baris langkah menandai elemen sasarannya di Chrome selama 4 detik, tanpa mengkliknya.
- Isian detik (Jeda dan Batas menunggu): panah atas/bawah mengubah 0.1 detik, dengan Shift 1 detik.
- **Jeda** bisa acak: `3,5,9` memilih salah satu, `3-20` memilih angka di antaranya, dan `5,10-15` gabungan keduanya. Diundi ulang tiap kali langkahnya berjalan. Desimal memakai titik, misalnya `2.5`. Paling lama 600 detik.
- **Grup**: pilih beberapa langkah dengan Ctrl+klik (atau Shift+klik untuk rentang), lalu klik kanan **Buat grup**. Klik nama grup untuk menutup atau membuka isinya, atau ikon panah di kanan atas daftar untuk semua grup sekaligus, ikon pensil untuk mengganti nama dan warnanya. Menyeret grup membawa semua isinya, dan langkah yang diseret ke tengah grup ikut masuk. **Bubarkan grup** tidak menghapus langkahnya. Grup hanya soal tampilan: langkahnya tetap berjalan berurutan, juga saat grupnya ditutup.
- **Ulangi**: taruh aksi ini di bawah langkah yang mau diulang, pilih mulai dari langkah mana, lalu isi berapa kali, misalnya `8`, atau `6-10` untuk acak (paling banyak 100). Jeda acak yang ikut diulang diundi lagi di tiap putaran. Untuk scroll berkali-kali tidak perlu aksi ini: langkah **Gulir** punya isian Ulangi dan jedanya sendiri (`0` berarti tidak diulang). Tidak bergantung pada grup. Publikasikan tidak bisa ikut diulang.
- **Pemisah** hanya penanda kelompok dan tidak dijalankan. Klik kanan untuk menambahkannya di bawah langkah mana pun. Warnanya dipilih di isiannya, atau lewat klik kanan **Warna pemisah**.

## Konten dari Excel

Untuk bisnis yang videonya tidak dibuat di Rupa Studio. Hanya untuk akun Facebook di Chrome.

1. Di tab **Konten**, klik tombol plus di samping **Sumber**. Isi nama bisnis, folder video, fanspage tujuan, dan tugasnya. Satu folder, satu Excel, satu fanspage.
2. Panel membuat `jadwal.xlsx` di folder itu dengan nama videonya sudah terisi. Klik **Buka Excel**, isi, lalu simpan.
3. Kembali ke panel. Tabelnya dibaca ulang saat panel diklik, atau tiap 30 detik. Centang barisnya dengan mengklik kotaknya atau nama videonya, atau tahan dan seret mouse untuk beberapa sekaligus, lalu klik **Jadwalkan**. Yang belum siap dilewati dan disebutkan alasannya.

| Kolom | Isi |
| --- | --- |
| `video` | Nama file di folder itu, atau `subfolder\nama.mp4` |
| `caption` | Wajib. Alt+Enter untuk baris baru |
| `hashtag`, `link` | Boleh kosong |
| `teks_tombol` | Boleh kosong, berarti memakai teks tombol di panel. Pilihan acak dipisah dengan garis tegak. Terpakai bila tugasnya punya langkah berisi `{{teks_tombol}}` |
| `tanggal`, `jam` | Misalnya 30/12/2026 dan 08:00. Jam kosong memakai jam template yang kosong berikutnya, di tanggal itu bila tanggalnya diisi |
| `status`, `keterangan` | Diisi panel |

- Jendela **Posting sekarang** dan **Jadwalkan** menampilkan tugas yang dipakai. Menggantinya di sana hanya berlaku untuk posting itu; tugas tetapnya diatur di **Ubah sumber**.
- **Jalankan** mencoba satu video saja: yang sedang dibuka di kolom kiri. Mencentang video ikut membukanya, dan namanya tampil selama tugas berjalan. Untuk beberapa video, pakai **Posting sekarang** atau **Jadwalkan**.
- Tidak ada yang terjadwal sebelum kamu klik **Jadwalkan**. Isi dikunci saat itu; bila Excel diubah sesudahnya, barisnya ditandai "berbeda dengan Excel".
- Caption, link, dan hashtag juga bisa diketik di kolom kiri setelah barisnya diklik. Tersimpan ke Excel sedetik setelah berhenti mengetik. Bila Excel-nya sedang terbuka, ketikannya ditahan dan ditulis setelah ditutup.
- Klik judul **Jam terbit** untuk mengurutkan dari yang paling awal, sekali lagi untuk membalik, dan sekali lagi untuk kembali ke urutan Excel. Yang belum punya jam selalu di bawah. Excel-nya tidak ikut diurutkan.
- Klik kolom **Jam terbit** di tabel untuk mengubah tanggal dan jam tanpa membuka Excel; hasilnya tersimpan ke Excel. Video yang sudah terjadwal ikut pindah jadwalnya. Excel-nya harus ditutup dulu.
- Tombol kotak-kotak di samping **Muat ulang** mengganti daftar menjadi kotak bergambar besar seperti galeri Rupa Studio, dan sebaliknya. Pilihannya diingat.
- Status ditulis dalam beberapa detik. Selama filenya terbuka di Excel, panel menunggu sampai ditutup.
- Baris berstatus Terposting atau Perlu dicek tidak bisa dicentang, juga setelah catatannya dihapus dari panel. Kosongkan sel statusnya untuk memposting lagi.
- Excel yang dibuat sebelum ada `teks_tombol` tetap terbaca. Untuk memakainya, tulis `teks_tombol` di baris pertama kolom kosong.
- Kolom tambahan dan urutan kolom bebas. Hanya lembar pertama yang dibaca, dan harus `.xlsx`.
- `app/src/sheet.rs` membaca dan menulis Excel-nya.

## Tanpa jendela Chrome

Ikon mata di samping Jalankan menyembunyikan jendela Chrome, juga saat tugas sedang berjalan. Ini bukan mode headless: jendelanya
dipindah ke luar layar dan dilepas dari taskbar, jadi halamannya tetap ada dan bisa dilihat lagi dengan **Buka Chrome**.
**Pilih di Chrome** dan **Impor cookies** selalu menampilkan jendelanya.

## Posting dan jadwal

1. Tugasnya harus punya satu langkah **Publikasikan** dengan sasaran tombol Post, tanpa langkah Berhenti di depannya.
2. Centang video di tab **Konten** (atau tahan dan seret mouse untuk mencentang beberapa sekaligus), klik **Posting sekarang** atau **Jadwalkan**, lalu centang akun tujuannya. Video berikutnya menyusul dengan jeda acak.
   Satu video ke dua tujuan menjadi dua baris, jadi kegagalan di satu tempat tidak mengulang yang lain. Pilihan tujuan diingat per subfolder konten.
   Saat menjadwalkan, **Waktu posting** memilih template jam dalam sehari, misalnya 08.00, 12.00, 19.00. Tiap video memakai jam kosong berikutnya dan
   berlanjut ke hari sesudahnya. Template bisa diubah, dibuat sendiri, atau dihapus dari dialog itu.
   Langkah di bawah **Publikasikan** dijalankan hanya bila videonya terposting: **Tutup browser** di Chrome, **Tutup aplikasi** atau **Ke beranda HP** di HP,
   dan **Jeda** di antaranya. Bila langkah penutup gagal, posting tetap berstatus Terposting. **Tutup aplikasi** memutus unggahan yang belum selesai, jadi beri Jeda dulu.
3. Caption, link, hashtag, dan teks tombol dikunci saat itu. Hasilnya ada di tab **Posting**. Klik gambar kecilnya untuk memutar videonya, atau nama akunnya untuk pindah ke akun dan tugas posting itu. Di sana beberapa posting bisa dicentang atau diseret sekaligus, lalu dihapus.

- **Terposting**: Publish ditekan dan jendela pembuat Reel tertutup, atau teks tanda berhasil di langkahnya muncul.
- **Gagal**: berhenti sebelum Publish ditekan, jadi aman dicoba lagi.
- **Perlu dicek**: Publish sudah ditekan tetapi hasilnya tidak jelas. Tidak pernah diulang otomatis; tandai dulu berhasil atau gagal.
- **Terlewat**: panel atau PC mati saat jamnya tiba lebih dari 5 menit. Menunggu keputusanmu.

Di **Semua** dan **Menunggu**, tombol **Hari ini** dan **Besok** menyaring daftar menurut hari postingnya.

Jadwal hanya berjalan selama panel terbuka atau di tray dan PC tidak tidur.

Di kanan tab, jumlah posting yang menunggu, terposting, gagal, perlu dicek, dan terlewat serta jam berikutnya tampil bergantian tiap 4 detik. Klik untuk info berikutnya; arahkan mouse untuk menahannya dan melihat semuanya sekaligus.

## Tray dan mode ringkas

- **Ke tray** menyembunyikan panel ke ikon di dekat jam. Jendelanya ditutup supaya memori WebView2 dilepas; tugas yang sedang
  berjalan tetap jalan. Klik ikonnya untuk membuka lagi di tempat semula. Minimize biasa tetap ke taskbar.
- Tombol X atau **Keluar** di menu tray menutup aplikasi dan menghentikan tugas.
- **Ringkas** menyisakan daftar tugas di jendela kecil yang selalu di atas. **Perluas** mengembalikannya.

## Log

Tiap tugas punya log sendiri; yang tampil mengikuti tugas yang sedang berjalan atau yang dipilih. Selama tugas berjalan, akun dan tugas lain tetap bisa dibuka untuk dilihat. **Log** mengganti daftar langkah dengan catatan tiap langkah: waktu, hasil, lama, dan untuk yang gagal juga sasaran, isi, halaman, dan
gambar layar. Tersimpan di `data/log.jsonl` (1000 catatan terakhir); gambarnya di `data/gagal`.

## Studio

Tab **Studio** berisi Rupa Studio: gambar, prompt, caption, dan daftar produk Shopee. Mesinnya ada di folder `studio`, dinyalakan panel tanpa jendela, dan berhenti saat panel keluar lewat ikon di dekat jam. Bila mesinnya mati, bilah di atas tab menampilkan alasannya beserta tombol **Nyalakan Studio**. Ikon jendela di kanan tab membuka Studio di browser biasa.

Produk yang dikirim ekstensi Shopee (**Tambahkan ke Rupa Studio**) memunculkan panel di tab ini dengan produknya sudah terpilih, juga saat panel sedang di tray.

Warnanya mengikuti tema terang atau gelap panel. Di browser biasa, Studio memakai warnanya sendiri. Warna panel untuk Studio ada di `studio/public/panel.css`.

Foto yang dikunci di Studio tersimpan per browser, jadi perlu dikunci sekali lagi di tab ini. Cara memakainya ada di `studio/README.md`.

## Isi dari Rupa Studio

Panel membaca `http://127.0.0.1:3211/api/shopee/products` tiap 30 detik dan saat jendelanya aktif, lalu mencocokkan lokasi video.
Rupa Studio harus memakai folder video yang sama. Data terakhir tetap dipakai saat Rupa Studio mati. Isi yang diubah di panel
didahulukan sampai **Pakai lagi dari Rupa Studio** diklik. Selain lewat tab Produksi, panel tidak mengubah apa pun di Rupa Studio.

## Produksi video

Tab **Produksi** membuat video dari produk Rupa Studio: gambar dan prompt di Studio, video di Google Flow, lalu suaranya diganti lagu MP3. Hasilnya, misalnya `P007.mp4`, masuk ke folder video dan terpasang ke produknya. Tidak ada yang diposting dari tab ini.
Perlu FFmpeg di PATH.

Produk tetap dicari di browser biasa dan dikirim lewat ekstensi Shopee Analyzer; **Cari di Shopee** membuka Shopee di browser bawaan. Selama tab **Produksi** terbuka, produk yang baru dikirim muncul sendiri dengan tanda **Baru**.

Foto produk dan video hasilnya bisa diklik untuk dilihat besar, dan judulnya bisa disalin. Di samping statusnya ada kapan produk ditambahkan, atau kapan videonya jadi. Tanggal bertanda "sekitar" adalah perkiraan untuk produk yang masuk sebelum waktunya dicatat. Produk juga bisa dipilih di **Daftar produk** Studio, lalu klik **Buat video**.

1. Gaya gambarnya dipilih saat **Buat gambar**. **Pengaturan Studio** memakai isi formulir di tab Studio saat itu: wajah, orang, tempat, gaya gerakan, latar, cahaya, prompt tambahan, dan durasi. Foto dan judulnya tetap dari produk masing-masing. Atau klik hasil 9:16 di riwayat untuk mengikuti hasil itu. Isinya diringkas di bawah pilihan. **Ubah di Studio** membuka formulir lengkapnya, misalnya untuk mengganti wajah; klik **Selesai** di bilah atasnya untuk kembali ke dialog dengan centang yang sama. **Ubah sedikit** mengganti gaya gerakan, latar, cahaya, durasi, atau prompt tambahan untuk kali itu saja, tanpa mengubah Studio. Pilihan terakhir sudah terpilih. Setelan lama yang pernah dikirim dengan nama tetap tampil di urutan paling depan, dan bisa dihapus lewat **Setelan**.
2. Klik **Setelan**, pilih folder MP3, lalu centang lagu yang dipakai. Lagu yang dicentang dipakai bergantian; yang lain di folder itu tidak dipakai. Bila tidak ada yang dicentang, semua lagu di folder dipakai bergantian, mendahulukan yang durasinya pas. Tombol putar memperdengarkan lagunya. Lagu yang lebih pendek dari video ditolak sebelum kredit terpakai.
3. Di **Belum ada gambar**, centang produknya (atau tahan dan seret mouse untuk mencentang beberapa sekaligus), lalu klik **Buat gambar**. Gambarnya dibuat satu per satu, tanpa kredit Flow dan belum perlu lagu.
4. Di **Periksa gambar**, klik **Setujui** atau buat ulang. Bisa satu per satu atau sekaligus lewat centang. Pemeriksaan untuk **Buat gambar** bisa dimatikan di **Setelan**.
5. Di **Siap dibuat video**, centang produknya, klik **Buat video**, lalu pilih akun Flow dan lagunya. Jumlah kredit ditampilkan dulu.
6. Di **Selesai**, video diurutkan dari yang paling baru jadi. Ganti lewat pilihan **Terbaru dulu** / **Terlama dulu** di atas daftar. **Ganti lagu** memasang lagu lain ke video asli dari Flow tanpa kredit. Hasilnya file baru, misalnya `P007-2.mp4`, dan video lamanya tidak dihapus. Hanya untuk video yang dibuat dari tab ini dan video aslinya masih ada di `data/produksi/kerja`.

Saat antrean habis, panel bersuara dan menampilkan ringkasannya di bilah hijau tab Produksi, misalnya "Produksi selesai: 3 video jadi", sampai ditutup. **Lihat hasil** membuka videonya. Bila panel di tray atau tidak sedang dilihat, muncul juga notifikasi Windows; klik untuk membuka hasilnya. Antrean yang dihentikan atau tertahan tidak dianggap selesai.

**Langsung sampai video** di **Belum ada gambar** mengerjakan semuanya sekali jalan: gambar, video, lalu lagu, tanpa berhenti. Centang **Periksa gambarnya dulu sebelum dibuat video** di dialognya bila gambarnya ingin disetujui dulu; kredit baru terpakai setelah itu. Pilihan terakhir diingat.

**Samakan gambar dan prompt videonya** muncul bila ada beberapa variasi dari produk yang sama (judulnya sama) di antara yang dicentang. Satu produk dibuatkan gambar seperti biasa, lalu variasi lainnya memakai gambar itu dengan produknya saja yang diganti. Prompt videonya ditulis sekali tanpa menyebut warna dan dipakai untuk semuanya. Bila gambarnya diperiksa dulu, variasi lain menunggu sampai gambar contohnya disetujui. Pilihan terakhir diingat.

Di tab **Studio**, tombol **Buat juga untuk … variasi lain** di bawah hasil gambar melakukan hal yang sama untuk variasi yang belum punya gambar. Hasilnya masuk ke **Siap dibuat video**. Bila gambarnya dibuat sebelum ada tombol ini, prompt lamanya mungkin menyebut warna, jadi variasi lainnya mendapat satu prompt baru yang dipakai bersama.

Gambar 9:16 yang sudah dibuat di Studio untuk produk itu langsung dipakai, jadi produknya masuk ke **Siap dibuat video**. Bila gambarnya lebih dari satu, pilih dulu yang mana. **Buat gambar** selalu membuat gambar baru, kecuali untuk meneruskan yang gambarnya sudah jadi tetapi promptnya gagal.

- Video dikerjakan satu per satu. Selagi satu video dibuat di Flow dan dipasangi lagu, gambar produk berikutnya disiapkan sekalian dengan jeda 5–15 detik. Yang gagal dilewati beserta alasannya; dua kegagalan berturut-turut, login, verifikasi, kuota, atau harga yang tidak biasa menahan antrean sampai **Lanjutkan** diklik.
- Setelan Flow selalu Video, Frame dengan satu gambar awal, 9:16, Omni 1.2 Flash, 720p, x1. Tiap produk memakai project baru.
- Tombol pembuatan di Flow hanya ditekan sekali per produk. Panel yang tertutup di tengah jalan mengambil videonya dari project yang sama. Bila hasilnya tidak jelas, statusnya **Perlu dicek di Flow** dan tidak diulang sendiri: **Cek lagi** membuka project yang sama tanpa kredit baru, **Buat ulang** memakai kredit lagi.
- Selama bekerja, jendela Flow ditutup peringatan supaya tidak terklik. **Tutup peringatan** membukanya tanpa menghentikan proses, dan **Kunci lagi** di panel memasangnya kembali.
- **Sembunyikan jendela Flow** di **Setelan** membuat Chrome bekerja di luar layar. Ini jendela biasa yang dipindah, bukan mode headless, supaya Google tidak menganggapnya robot. Jendelanya muncul sendiri bila perlu login atau verifikasi.
- Chrome Flow ditutup sendiri sekitar 5 detik setelah videonya diunduh, kecuali video berikutnya di antrean memakai akun yang sama. Yang bermasalah atau kamu hentikan dibiarkan terbuka supaya bisa dilihat.
- Tombol bernama akun di sebelah **Setelan** berisi daftar akun Flow: pilih bawaannya, tambah akun, buka jendelanya untuk login, ganti nama, atau hapus. Akun untuk satu kali jalan dipilih saat mengklik **Buat video**, dan untuk satu produk lewat ikon pensil. Video yang sudah dibayar selalu diambil dari akun yang membuatnya.
- Sisa kredit tampil di sebelah nama akun Flow. Antrean mengeceknya sebelum dan sesudah tiap video, dan berhenti sebelum tombol pembuatan ditekan bila kreditnya kurang. **Cek kredit** di daftar akun membacanya kapan saja lewat tab sementara, tanpa memakai kredit. Akun yang belum login di panel ini ditandai **belum login**, bukan dengan angka kredit lama: klik **Buka jendelanya** untuk login, lalu **Cek kredit**.
- **Pindah ke akun lain bila kreditnya habis**, di dialog **Buat video** dan di **Setelan**, melanjutkan video yang belum dibayar di akun Flow lain yang kreditnya cukup. Akun yang belum login dilewati. Antrean baru berhenti bila tidak ada akun yang siap.
- Login cukup sekali per akun. Datanya di `data/chrome/flow` dan `data/chrome/flow-<id>`, antrean dan salinan setelannya di `data/produksi`.
- Posting terjadwal tetap berjalan selama produksi.

## Data

- `data/chrome/<id akun>`: cookies dan login, satu folder per akun. Jangan dibagikan atau ditaruh di penyimpanan awan.
- `data/state.json`: akun, isi posting tiap video, tugas, dan teks tombol yang sudah dipakai. Teks cookies tidak disimpan di sini.
- `PANEL_DATA` mengganti folder data saat pengujian.

Selama Chrome akun terbuka, port kontrolnya terbuka di 127.0.0.1. Program lain di PC ini bisa memakainya, jadi tutup Chrome
lewat panel bila sudah selesai.

## TikTok di HP

Tambah akun, pilih **TikTok di HP (USB)**, pilih HP-nya, lalu klik **Ambil dari HP** untuk mengisi username. Sebelum posting atau **Jalankan**, panel membuka profil TikTok dan berhenti bila yang login akun lain. USB debugging dan USB debugging (Security settings) harus aktif.

- Galeri, caption, dan jadwal sama dengan Facebook. Link dibuang dan "link di bawah" menjadi "keranjang kuning". Produknya dicari di TikTok dengan judul dari Rupa Studio, atau dengan nama yang diketik sendiri bila videonya belum dipasang di sana.
- Tab **Layar HP** menampilkan layar secara langsung dan bisa diklik, digeser, serta diketik. Layar hanya dikirim selama tab itu terbuka, dan hanya bisa dilihat saat tugas berjalan, kecuali tugasnya di-pause. Di bawahnya ada tombol untuk mengunci atau membuka kunci HP, mengatur volume media HP, dan memilih kualitas layar (Tinggi, Sedang, Hemat).
- **Pilih di HP** membekukan layar itu; klik elemennya di gambar. HP tidak ikut terketuk. Escape membatalkan.
- **Pilih produk yang cocok** membaca judul dan nama toko di sampai 4 layar hasil pencarian lewat OCR Windows, lalu membuka yang paling dekat dan memeriksa judul lengkapnya. Yang merek dan jenisnya sama didahulukan, terutama dari toko resminya. Bila tidak ada, panel mencari lagi dengan kata yang lebih umum, lalu memakai produk sejenis dari merek lain; Log menyebutnya "Produk sejenis". Produk yang jenisnya berbeda, misalnya rok untuk video legging, tidak pernah dipakai. Aturannya di `app/src/product.rs`.
- Popup yang menutupi sasaran ditutup lalu langkahnya dicoba lagi. Posting di HP yang gagal sebelum tombol Posting ditekan diulang sekali dari awal, kecuali salah akun, produknya tidak ada, atau dihentikan.
- **Bila muncul** sampai **Akhir bagian** hanya dijalankan bila sasarannya tampil. Isi langkah "Tulis judul lagu" dan titik "Pakai lagu di baris 2" menentukan lagu pengganti.
- Terposting berarti Posting sudah ditekan dan TikTok kembali ke halaman utama (`MainActivity`), lalu ditunggu 10 detik. TikTok menyelesaikan unggahannya sendiri, jadi biarkan HP menyala.
- HP yang terkunci dengan PIN tidak bisa dibuka dari PC, jadi posting terjadwal akan gagal dengan aman.
- Salinan video ada di `DCIM/PanelPosting` dan dihapus dari HP setelah 3 hari.
- `app/src/phone.rs` menjalankan langkahnya; `adb.rs`, `screen.rs`, `mirror.rs`, dan `ui/mirror.js` berasal dari Remot HP. `tools/scrcpy` berisi ADB dan scrcpy-server 5.2 dan harus ikut di samping exe.

## Shopee Video di HP

Tambah akun, pilih **Shopee Video di HP (USB)**, lalu klik **Ambil dari HP**. Caranya sama dengan TikTok, dengan perbedaan ini:

- Shopee tidak menerima video langsung dari panel, jadi video dikirim ke galeri dan yang terbaru dipilih dari sana.
- Produk ditautkan lewat **Import Link** dari link afiliasi. Video tanpa link atau produk ditolak masuk daftar posting.
- Setelah Posting ditekan, panel menunggu Shopee kembali ke halaman utamanya, lalu 60 detik lagi untuk unggahannya.
- Batas caption Shopee 150 karakter termasuk hashtag. `{{caption_pendek}}` memotong caption per kalimat dan mempertahankan hashtag.
- "Link di bawah" menjadi "produk di video ini".
- Beberapa langkah mengetuk titik layar (persen), karena umpan video Shopee tidak selalu terbaca. Di HP dengan ukuran layar lain, sesuaikan titiknya.

## Selama posting berjalan

- Bilah di atas panel menampilkan tujuan, video, langkah, dan antrean berikutnya di akun atau tab mana pun. Yang gagal tetap tampil sampai ditutup.
- Kotak kecil di kanan bawah layar muncul sekitar 12 detik sebelum posting terjadwal, juga saat panel di tray.
- Setelah satu rombongan jadwal selesai, satu notifikasi Windows merangkum berapa yang berhasil, gagal, perlu dicek, dan terlewat beserta akunnya. Klik untuk membuka panel di posting yang bermasalah. Bersuara hanya bila ada masalah.
- Jadwal yang mulai dalam semenit ikut ditunggu; yang lebih lama mendapat notifikasi sendiri. **Posting sekarang** dan **Jalankan** tidak memunculkan notifikasi.
- Ringkasan yang sama tetap ada di bilah atas panel sampai ditutup, juga bila **Jangan Ganggu** Windows menahan notifikasinya.
- Jendela Chrome yang tampak ditutup lapisan gelap yang menahan mouse dan keyboard sampai tugasnya selesai.
- Langkah **Jendela Chrome** menyembunyikan atau menampilkan jendelanya untuk satu tugas saja. Langkah ini hanya satu per tugas dan selalu di langkah 1, supaya jendelanya tidak sempat muncul.

## Kolom isi video

Tombol di kanan atas kolom kiri menyembunyikan kolom caption, link, hashtag, dan teks tombol. Selama disembunyikan, tombolnya ada di kiri tab **Konten** untuk menampilkannya lagi. Pilihannya diingat, dan isinya tetap dipakai saat posting walau kolomnya disembunyikan. Tombolnya menjadi kuning bila ada ketikan yang belum tersimpan ke Excel.

## Mode terang dan gelap

Ikon matahari atau bulan di kanan atas. Sebelum pernah diklik, panel mengikuti tema Windows.

## Mode dev

`Dev.bat` membuka panel kedua berjudul **Panel Posting DEV**. Perubahan di `app/ui` langsung terlihat; perubahan di `app/src`
dikompilasi lalu panelnya terbuka lagi sendiri. Tutup jendela panel dev atau jendela hitamnya untuk berhenti.

- Datanya di `data-dev`, disalin sekali dari `data` tanpa jadwal yang menunggu. Hapus folder itu untuk menyalin ulang.
- Studio-nya memakai port 3212 dan data sendiri di `data-dev/studio`, jadi bisa berjalan bersama Studio panel asli. Ekstensi Shopee tetap mengirim ke panel asli. Folder videonya sama, jadi video yang dibuat di mode dev ikut masuk ke sana.
- Kode Studio untuk mode dev ada di `dev/studio`, salinan dari `studio` yang tidak masuk git. Ubah dan coba di sana dulu, lalu salin ke `studio` saat dipasang ke live. Tanpa salinan itu, mode dev memakai `studio` yang sama dengan panel asli.
- Profil Chrome-nya juga terpisah, jadi perlu login sendiri. Posting ke Facebook dimatikan di mode dev.
- `Bangun.bat` menerapkan hasilnya ke `Panel Posting.exe`. Tutup panel aslinya dulu.

## Teknis

- Gambar kecil galeri dibuat sekali dari tiap video dan disimpan di cache WebView. Hanya video yang diputar yang dimuat.
- `app/src/posting.rs` berisi aturan antrean dan status; penjadwalnya `schedule` di `main.rs`.
- `app/src/share.rs` mengekspor dan mengimpor tugas.
- `app/src/engine.rs` menyalakan dan mematikan server Studio; `ui/studio.js` memuat halamannya di dalam panel.
- `app/src/view.rs` mengatur jendela panel, mode ringkas, dan tray.
- `app/src/cover.rs` menggambar lapisan di atas Chrome dan kotak pemberitahuan.
- `app/src/produce.rs` menjalankan antrean produksi, `app/src/flow.rs` mengendalikan Google Flow, dan `app/src/page/flow.js` membaca halamannya. `app/tests-page/flow.html` tiruannya untuk tes; `PANEL_FLOW` memakai halaman tiruan itu di build uji.
- `app/src/notify.rs` mengirim notifikasi Windows, memutar suara `app/sounds/selesai.mp3`, dan mendaftarkan alamat kliknya di registry pengguna (`HKCU\Software\Classes`).
- `app/src/window.rs` menyembunyikan jendela Chrome lewat Win32.
- Tauri 2 + Rust. Kendali Chrome lewat CDP di `app/src/cdp.rs`, langkah di `app/src/runner.rs`.
- Ikon tombol: Phosphor Icons 2.1.1 gaya Fill (MIT), disimpan di `app/ui/icons` sehingga jalan tanpa internet.
- `app/src/page/dom.js` dan `locator.js` disalin dari ekstensi FB Autofill.
- Bangun dengan `Bangun.bat`. Tes: `cargo test` di `app`, memakai Chrome tanpa jendela dan halaman tiruan lokal.
