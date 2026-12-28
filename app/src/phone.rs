//! Menjalankan langkah TikTok dan Shopee Video di HP: ketuk, tempel teks, kirim video, dan menekan Posting.

use crate::adb::Adb;
use crate::runner::{is_publish_name, Done, Driver, Published, BLOCKED};
use crate::screen::{self, Node};
use crate::store::{id, Content, Step};
use crate::mirror::{self, Mirror};
use crate::{adb, template};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Aplikasi tujuan di HP, menurut jenis akun.
pub struct App {
    pub kind: &'static str,
    pub name: &'static str,
    packages: &'static [&'static str],
    /// Ganti "link di bawah" di caption, karena di aplikasi link tidak bisa diklik
    invite: &'static str,
    /// Tanda bawaan bahwa posting sudah selesai
    sign: &'static str,
    /// Halaman yang terbuka setelah posting. Berandanya memutar video, sehingga isinya sering tidak terbaca: nama activity, dan lama menunggu di sana sampai unggahannya beres (detik)
    home: Option<(&'static str, u64)>,
}
const TIKTOK: App = App { kind: "tiktok", name: "TikTok", packages: &["com.ss.android.ugc.trill", "com.zhiliaoapp.musically"], invite: "keranjang kuning", sign: "Profil", home: Some(("aweme.main.MainActivity", 10)) };
const SHOPEE: App = App { kind: "shopee", name: "Shopee", packages: &["com.shopee.id"], invite: "produk di video ini", sign: "click top right create icon | click post tab", home: Some(("HomeActivity_", 60)) };

pub fn app(kind: &str) -> &'static App {
    if kind == SHOPEE.kind { &SHOPEE } else { &TIKTOK }
}

/// Aplikasi mana pun di HP, untuk dibuka atau ditutup.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    name: String,
    packages: Vec<String>,
    /// Aplikasi yang membuka lagi halaman terakhirnya, jadi selalu dimulai bersih
    fresh: bool,
}
impl From<&App> for Target {
    fn from(app: &App) -> Self {
        Target { name: app.name.into(), packages: app.packages.iter().map(|p| p.to_string()).collect(), fresh: app.kind == SHOPEE.kind }
    }
}

/// Nama paket Android. Masuk ke perintah shell HP, jadi hanya huruf, angka, titik, dan garis bawah.
pub fn is_package(text: &str) -> bool {
    text.contains('.') && text.split('.').all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

/// Paket yang sudah punya pilihannya sendiri: TikTok dan Shopee.
pub fn is_known(package: &str) -> bool {
    TIKTOK.packages.contains(&package) || SHOPEE.packages.contains(&package)
}

/// Aplikasi yang dipilih di langkah Buka atau Tutup aplikasi: "TikTok", "Shopee", atau "YouTube (com.google.android.youtube)".
/// Kosong atau tidak dikenal berarti aplikasi akunnya.
fn chosen(value: &str, own: &'static App) -> Target {
    let value = value.trim();
    if let Some(app) = [&TIKTOK, &SHOPEE].into_iter().find(|a| a.name.eq_ignore_ascii_case(value)) {
        return app.into();
    }
    match value.strip_suffix(')').and_then(|v| v.rsplit_once(" (")) {
        Some((name, package)) if is_package(package) => Target { name: name.into(), packages: vec![package.into()], fresh: false },
        _ => own.into(),
    }
}

/// Aplikasi yang seharusnya tampil setelah `steps` dijalankan, untuk memulai dari tengah tugas.
pub fn opened(steps: &[Step], own: &'static App) -> Target {
    match steps.iter().rev().find(|s| !s.off && ["app", "share"].contains(&s.action.as_str())) {
        Some(step) if step.action == "app" => chosen(&step.value, own),
        _ => own.into(),
    }
}

/// Alamat profil sendiri di dalam tiap aplikasi TikTok
const PROFILE: [(&str, &str); 2] = [("com.ss.android.ugc.trill", "snssdk1180://user/profile"), ("com.zhiliaoapp.musically", "snssdk1233://user/profile")];
/// Batas caption Shopee Video
const SHORT: usize = 150;
/// Batas TikTok untuk teks di keranjang
pub const CART: usize = 30;
/// Kolom nama di halaman yang terbuka setelah produk TikTok ditambahkan
const NAME: &str = "edit_anchor_name_input";
/// Banyaknya produk yang dicoba sebelum menyerah
const TRIES: usize = 5;
/// Kata yang muncul di hampir semua judul produk, jadi tidak membedakan satu produk dari yang lain
const COMMON: &[&str] = &[
    "rok", "skort", "skirt", "celana", "baju", "dress", "gamis", "kaos", "kemeja", "atasan", "bawahan", "jaket", "hijab", "tas", "sepatu", "sandal", "set", "setelan",
    "wanita", "pria", "cewek", "cowok", "perempuan", "laki", "anak", "dewasa", "remaja", "unisex", "women", "woman", "men", "man", "girl",
    "olahraga", "sport", "tennis", "tenis", "padel", "golf", "gym", "running", "lari", "yoga",
    "pendek", "panjang", "mini", "midi", "maxi", "jumbo", "size", "ukuran", "warna", "look", "style", "korea", "korean", "model", "motif", "polos", "bahan",
    "premium", "original", "ori", "baru", "terbaru", "new", "murah", "promo", "import", "cod", "dan", "untuk", "dengan", "for", "the", "and",
];
/// Salinan video di HP dihapus setelah sekian hari.
const KEEP_DAYS: u32 = 3;

pub struct Phone<'a> {
    pub app: &'static App,
    /// Aplikasi yang terakhir dibuka tugasnya; bisa lain dari aplikasi akunnya
    pub opened: Target,
    /// Aplikasi akunnya ditinggal di halaman profil oleh `verify`, jadi pembukaan berikutnya dimulai dari halaman awal
    pub strayed: std::cell::Cell<bool>,
    pub adb: &'a Adb,
    pub serial: &'a str,
    pub video: &'a str,
    pub stop: &'a AtomicBool,
    /// Layar yang sedang tampil di panel. Menempel lewat sini jauh lebih cepat.
    pub live: &'a dyn Fn() -> Option<Arc<Mirror>>,
}

/// Username di halaman profil: "@nama" teratas di TikTok, "Username: nama" di Shopee.
/// Bio bisa menyebut akun lain, tetapi letaknya selalu di bawahnya.
fn username(nodes: &[Node]) -> Option<String> {
    if let Some(name) = nodes.iter().find_map(|n| n.text.strip_prefix("Username:")).map(str::trim).filter(|t| !t.is_empty()) {
        return Some(name.to_lowercase());
    }
    let name = |n: &&Node| n.text.strip_prefix('@').is_some_and(|t| !t.is_empty() && !t.contains(char::is_whitespace));
    nodes.iter().filter(name).min_by_key(|n| n.rect[1]).map(|n| n.text[1..].to_lowercase())
}

enum Miss {
    /// Layar terbaca, tetapi sasarannya tidak ada
    Absent(String),
    Other(String),
}
impl From<String> for Miss {
    fn from(text: String) -> Self {
        Miss::Other(text)
    }
}
impl From<&str> for Miss {
    fn from(text: &str) -> Self {
        Miss::Other(text.into())
    }
}
impl From<Miss> for String {
    fn from(miss: Miss) -> Self {
        match miss {
            Miss::Absent(t) | Miss::Other(t) => t,
        }
    }
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Nama di TikTok, yang dipotong di 30 huruf, adalah produk yang dicari. Merek dan nama modelnya harus sama; kata umum saja tidak cukup.
fn same_product(found: &str, title: &str) -> bool {
    let want = keyword(title);
    // Kata yang tidak muat di potongannya tidak bisa diperiksa.
    let (mut room, mut list) = (CART, Vec::new());
    for word in words(&want) {
        let long = word.chars().count();
        if long > room && !list.is_empty() {
            break;
        }
        room = room.saturating_sub(long + 1);
        list.push(word);
    }
    let have = words(found);
    let cut = found.trim_end().chars().count() + 1 >= CART;
    let has = |word: &String| {
        have.contains(word) || cut && have.last().is_some_and(|last| last.chars().count() >= 3 && word.starts_with(last.as_str()))
    };
    let share = |list: &[&String]| list.iter().filter(|w| has(w)).count() as f64 / list.len().max(1) as f64;
    let every: Vec<&String> = list.iter().collect();
    let own: Vec<&String> = list.iter().filter(|w| !COMMON.contains(&w.as_str())).collect();
    if own.is_empty() { share(&every) >= 0.6 } else { share(&own) > 0.67 && share(&every) >= 0.5 }
}

/// Urutan mencoba tombol Tambah menurut letaknya: yang teratas, lalu yang pertama sesudah jarak lebar, yaitu awal bagian berikutnya ("Marketplace produk"), lalu sisanya.
fn order(tops: &[i32]) -> Vec<usize> {
    let gaps: Vec<i32> = tops.windows(2).map(|w| w[1] - w[0]).collect();
    let least = gaps.iter().copied().min().unwrap_or(0);
    let mut list: Vec<usize> = (0..tops.len()).collect();
    if let Some(at) = gaps.iter().position(|g| *g * 5 > least * 6) {
        list.remove(at + 1);
        list.insert(1, at + 1);
    }
    list
}

impl Phone<'_> {
    fn shell(&self, command: &str) -> Result<String, String> {
        self.adb.shell(self.serial, command)
    }

    fn rest(&self, millis: u64) -> Result<(), String> {
        let end = Instant::now() + Duration::from_millis(millis);
        while Instant::now() < end {
            self.go_on()?;
            std::thread::sleep(Duration::from_millis(50).min(end.saturating_duration_since(Instant::now())));
        }
        self.go_on()
    }

    fn go_on(&self) -> Result<(), String> {
        if self.stop.load(Ordering::SeqCst) { Err("Dihentikan.".into()) } else { Ok(()) }
    }

    fn in_front(&self, app: &Target) -> Result<bool, String> {
        let front = self.adb.foreground(self.serial)?;
        Ok(app.packages.iter().any(|p| front.contains(&format!("{p}/"))))
    }

    /// Tunggu sampai sasaran tampil di layar.
    fn locate(&self, step: &Step) -> Result<Node, Miss> {
        if step.target.trim().is_empty() {
            return Err("Sasaran belum dipilih. Klik Pilih di HP, lalu klik elemennya.".into());
        }
        if step.by == "point" {
            // Titik buta terhadap isi layar, jadi paling tidak aplikasinya harus benar.
            if !self.in_front(&self.opened)? {
                return Err("Aplikasi lain sedang terbuka di HP, jadi titiknya tidak ditekan.".into());
            }
            let (w, h) = self.adb.display(self.serial)?;
            let (x, y) = point(&step.target, w, h).ok_or("Titik ditulis seperti 50, 90 (persen lebar, persen tinggi).")?;
            return Ok(Node { rect: [x, y, x, y], ..Default::default() });
        }
        let end = Instant::now() + Duration::from_secs_f64(if step.timeout.is_finite() { step.timeout.clamp(0.1, 1800.0) } else { 1.0 });
        loop {
            let read = screen::read(self.adb, self.serial);
            self.go_on()?;
            if let Some(node) = read.as_ref().ok().and_then(|nodes| screen::find(nodes, &step.by, &step.target, &step.near)) {
                return Ok(node.clone());
            }
            if Instant::now() >= end {
                read?;
                let near = if step.near.trim().is_empty() { String::new() } else { format!(" di dekat \"{}\"", step.near) };
                return Err(Miss::Absent(format!("\"{}\"{near} tidak ada di layar HP setelah {} detik.", step.target, step.timeout)));
            }
            self.rest(400)?;
        }
    }

    /// Buka aplikasinya dari halaman awal.
    fn launch(&self, app: &Target) -> Result<(), String> {
        self.adb.open(self.serial, &app.packages, app.fresh)
    }

    /// Username yang sedang login di aplikasi HP, dibaca dari halaman profil sendiri.
    pub fn user(&self) -> Result<String, String> {
        if self.app.kind == SHOPEE.kind {
            self.launch(&self.app.into())?;
            self.rest(5000)?;
            for target in [VIDEO_TAB, "6.7, 6.5"] {
                let step = Step { by: "point".into(), target: target.into(), ..Default::default() };
                let node = self.locate(&step)?;
                self.tap(&step, node)?;
                self.rest(2500)?;
            }
        } else {
            self.adb.view(self.serial, &PROFILE)?;
        }
        let end = Instant::now() + Duration::from_secs(30);
        loop {
            self.rest(1500)?;
            let read = screen::read(self.adb, self.serial);
            self.go_on()?;
            if let Some(name) = read.as_ref().ok().and_then(|nodes| username(nodes)) {
                return Ok(name);
            }
            if Instant::now() >= end {
                read?;
                return Err(format!("Username tidak terbaca di profil {0} HP. Periksa apakah {0} sudah login dan tidak tertutup popup.", self.app.name));
            }
        }
    }

    /// Pastikan aplikasi di HP login ke akun ini, supaya video tidak terposting ke akun yang salah.
    pub fn verify(&self, user: &str) -> Result<String, String> {
        let now = self.user()?;
        self.strayed.set(true);
        if now != user {
            return Err(format!("{0} di HP login sebagai @{now}, bukan @{user}. Ganti akun di {0}, atau betulkan username lewat Ubah akun.", self.app.name));
        }
        Ok(format!("{} login sebagai @{now}", self.app.name))
    }

    /// Ketuk sekali. Keyboard HP bisa menutupi tombol yang tetap terbaca sebagai elemen, jadi ditutup dulu.
    fn tap(&self, step: &Step, mut node: Node) -> Result<(), Miss> {
        if node.center().1 > self.adb.display(self.serial)?.1 * 11 / 20 && self.adb.hide_keyboard(self.serial)? {
            self.rest(700)?;
            node = self.locate(step)?;
        }
        self.go_on()?;
        let (x, y) = node.center();
        Ok(self.shell(&format!("input tap {x} {y}")).map(|_| ())?)
    }

    /// Tunggu sampai `test` menemukan sesuatu di layar.
    fn until<T>(&self, seconds: u64, test: impl Fn(&[Node]) -> Option<T>) -> Result<Option<T>, String> {
        let end = Instant::now() + Duration::from_secs(seconds);
        loop {
            let read = screen::read(self.adb, self.serial);
            self.go_on()?;
            if let Some(found) = read.as_ref().ok().and_then(|nodes| test(nodes)) {
                return Ok(Some(found));
            }
            if Instant::now() >= end {
                return read.map(|_| None);
            }
            self.rest(400)?;
        }
    }

    /// Ketuk Tambah pada satu produk dan baca namanya di halaman berikutnya.
    fn peek(&self, node: &Node) -> Result<String, String> {
        let tap = |node: &Node| self.shell(&format!("input tap {} {}", node.center().0, node.center().1));
        let name = |nodes: &[Node]| screen::find(nodes, "contains", NAME, "").map(|n| n.text.trim().to_string()).filter(|t| !t.is_empty());
        let ask = |nodes: &[Node]| screen::find(nodes, "text", "Tambah", "Tambahkan produk?").cloned().or_else(|| screen::unnamed_popup(nodes));
        tap(node)?;
        let mut found = self.until(20, |nodes| name(nodes).map(Ok).or_else(|| ask(nodes).map(Err)))?;
        if let Some(Err(button)) = &found {
            tap(button)?;
            found = self.until(20, name)?.map(Ok);
        }
        found.and_then(Result::ok).ok_or_else(|| "Halaman nama produk tidak terbuka setelah Tambah diketuk.".into())
    }

    /// Kembali dari halaman nama ke hasil pencarian.
    fn back(&self, step: &Step) -> Result<(), String> {
        for _ in 0..3 {
            if self.adb.hide_keyboard(self.serial)? {
                self.rest(700)?;
            }
            // Menekan Kembali di luar halaman nama akan menutup hasil pencariannya.
            if self.until(2, |nodes| screen::find(nodes, "contains", NAME, "").map(|_| ()))?.is_some() {
                self.shell("input keyevent 4")?;
            }
            if self.until(4, |nodes| screen::find(nodes, &step.by, &step.target, "").map(|_| ()))?.is_some() {
                return self.rest(700);
            }
        }
        Err("Hasil pencarian produk tidak muncul lagi.".into())
    }

    /// Nama produk di hasil pencarian TikTok tidak terbaca, jadi tiap produk dibuka sampai namanya cocok dengan `title`.
    fn product(&self, step: &Step, title: &str) -> Result<String, Miss> {
        if words(title).is_empty() {
            return Err("Nama produknya kosong. Isi nama produk di kontennya.".into());
        }
        if step.by == "point" {
            return Err("Tombol Tambah harus dicari dengan teks atau ID, bukan titik.".into());
        }
        if self.adb.hide_keyboard(self.serial)? {
            self.rest(700)?;
        }
        self.locate(step)?;
        // Hasilnya menyusul satu per satu; dibaca setelah tenang.
        self.rest(1500)?;
        let list = || screen::read(self.adb, self.serial).map(|nodes| screen::all(&nodes, &step.by, &step.target).into_iter().cloned().collect::<Vec<Node>>());
        let tops: Vec<i32> = list()?.iter().map(|n| n.center().1).collect();
        let mut seen: Vec<String> = Vec::new();
        for at in order(&tops).into_iter().take(TRIES) {
            if !seen.is_empty() {
                self.back(step)?;
            }
            let Some(node) = list()?.get(at).cloned() else { continue };
            let name = self.peek(&node)?;
            if same_product(&name, title) {
                let others = if seen.is_empty() { String::new() } else { format!(" Dilewati karena beda: {}.", seen.join(", ")) };
                return Ok(format!("Produk ke-{}: {name}.{others}", at + 1));
            }
            seen.push(format!("\"{name}\""));
        }
        Err(Miss::Other(format!("Tidak ada produk yang cocok dengan \"{}\". Yang sudah dibuka: {}.", keyword(title), seen.join(", "))))
    }

    fn one(&self, step: &Step, value: &str) -> Result<Done, Miss> {
        let ok = |text: String| Ok(Done::Ok(text));
        match step.action.as_str() {
            "send" => {
                let phone = self.adb.ready(self.serial)?;
                let file = Path::new(self.video);
                let size = self.adb.send(&phone, file, &adb::remote_name(file)?, true)?;
                self.adb.sweep(self.serial, KEEP_DAYS)?;
                ok(format!("Video {:.1} MB ada di HP", size as f64 / 1048576.0))
            }
            "share" => {
                self.adb.share(self.serial, &adb::remote_name(Path::new(self.video))?, self.app.packages)?;
                ok(format!("Video diserahkan ke {}", self.app.name))
            }
            "app" => {
                let mut app = chosen(value, self.app);
                if app == self.app.into() && self.strayed.take() {
                    app.fresh = true;
                }
                self.launch(&app).map_err(|e| format!("{}: {e}", app.name))?;
                ok(format!("{} terbuka", app.name))
            }
            "product" => self.product(step, value).and_then(ok),
            "close" => {
                let app = chosen(value, self.app);
                for package in &app.packages {
                    self.shell(&format!("am force-stop {package}"))?;
                }
                ok(format!("{} ditutup", app.name))
            }
            "wake" => {
                self.adb.wake(self.serial)?;
                ok("Layar menyala dan kuncinya terbuka".into())
            }
            "home" => {
                self.shell("input keyevent 3")?;
                ok("HP di layar beranda".into())
            }
            "wait" => self.locate(step).and_then(|_| ok("Sudah muncul".into())),
            "if" => match self.locate(step) {
                Err(Miss::Absent(_)) => Ok(Done::Skipped("Tidak muncul, bagian ini dilewati.".into())),
                found => found.and_then(|_| ok("Muncul, bagian ini dijalankan".into())),
            },
            "click" => {
                let node = self.locate(step)?;
                if names(&node).any(is_publish_name) {
                    return Err(BLOCKED.into());
                }
                let name = names(&node).next().map_or(step.target.clone(), String::from);
                self.tap(step, node)?;
                ok(format!("Diketuk: {name}"))
            }
            "type" => {
                if value.trim().is_empty() {
                    return Err("Teksnya kosong.".into());
                }
                // Tanpa sasaran, teks masuk ke kolom yang sedang aktif.
                if !step.target.trim().is_empty() {
                    let node = self.locate(step)?;
                    self.tap(step, node)?;
                    self.rest(700)?;
                }
                match (self.live)() {
                    Some(live) => live.paste(value, true)?,
                    None => mirror::paste(self.adb, self.serial, value, true)?,
                }
                ok(format!("Diketik: {}", value.lines().next().unwrap_or("").chars().take(60).collect::<String>()))
            }
            "key" => {
                let code = match value.trim().to_lowercase().as_str() {
                    "tutup keyboard" => {
                        self.adb.hide_keyboard(self.serial)?;
                        return ok("Keyboard ditutup".into());
                    }
                    "enter" => 66,
                    "kembali" => 4,
                    "beranda" => 3,
                    _ => return Err("Tombol yang tersedia: Enter, Tutup keyboard, Kembali, Beranda.".into()),
                };
                self.shell(&format!("input keyevent {code}"))?;
                ok(format!("Tombol {value}"))
            }
            "scroll" => {
                let (w, h) = self.adb.display(self.serial)?;
                let (up, fast, far) = scroll(value);
                let (low, high) = (h * (100 + far) / 200, h * (100 - far) / 200);
                let (from, to) = if up { (high, low) } else { (low, high) };
                // Biasa: pelan dan sama untuk semua jarak, supaya layarnya tidak meluncur melewati jarak yang diminta.
                // Cepat: sentakan jari yang waktunya tetap, jadi layarnya meluncur dan makin jauh jaraknya makin kencang.
                let time = if fast { 120 } else { far * 50 };
                self.shell(&format!("input swipe {x} {from} {x} {to} {time}", x = w / 2))?;
                ok(format!("Digulir {}ke {} {far}% layar", if fast { "cepat " } else { "" }, if up { "atas" } else { "bawah" }))
            }
            "delay" => {
                let seconds: f64 = value.trim().replace(',', ".").parse().map_err(|_| "Isi jeda dengan angka detik.")?;
                self.rest((if seconds.is_finite() { seconds.clamp(0.0, 600.0) } else { 0.0 } * 1000.0) as u64)?;
                ok(format!("{seconds} detik"))
            }
            // Dengan sasaran, hanya berhenti bila sasarannya muncul.
            "halt" => {
                if !step.target.trim().is_empty() {
                    match self.locate(step) {
                        Err(Miss::Absent(_)) => return ok("Tidak muncul, lanjut".into()),
                        found => found?,
                    };
                }
                Ok(Done::Halt(if value.is_empty() { "Berhenti di sini.".into() } else { value.into() }))
            }
            other => Err(Miss::Other(format!("Aksi ini tidak tersedia di HP: {other}"))),
        }
    }

    /// Berhasil hanya bila `sign` tampil di aplikasinya (beberapa pilihan dipisah |) dan tombol Posting sudah tidak ada.
    fn stay(&self, seconds: u64) -> Result<(), String> {
        for _ in 0..seconds / 5 {
            self.rest(5000)?;
            self.shell("input keyevent KEYCODE_WAKEUP")?;
        }
        Ok(())
    }

    /// Nama halaman aplikasi yang sedang tampil sama dengan halaman sesudah posting.
    fn at_home(&self) -> Result<bool, String> {
        let front = self.adb.foreground(self.serial)?;
        Ok(self.app.home.is_some_and(|(page, _)| is_page(&front, self.app.packages, page)))
    }

    /// `left`: sebelum Posting ditekan halamannya bukan halaman utama, jadi kembali ke sana berarti postingnya diterima.
    fn confirm(&self, step: &Step, sign: &str, left: bool) -> Result<Published, String> {
        let limit = step.timeout.max(90.0);
        let end = Instant::now() + Duration::from_secs_f64(limit);
        while Instant::now() < end {
            self.rest(1000)?;
            // Menahan layar tetap menyala selama video diunggah.
            self.shell("input keyevent KEYCODE_WAKEUP")?;
            if !self.in_front(&self.app.into())? {
                continue;
            }
            if let (true, Some((_, stay)), true) = (left, self.app.home, self.at_home()?) {
                // Unggahannya berlanjut di halaman ini; aplikasi tidak boleh langsung ditinggal.
                self.stay(stay)?;
                return Ok(Published::Sure(format!("Posting ditekan, {} kembali ke halaman utama, dan ditunggu {stay} detik untuk unggahannya.", self.app.name)));
            }
            // Beranda dengan video berputar kadang gagal dibaca; dicoba lagi.
            let Ok(nodes) = screen::read(self.adb, self.serial) else { continue };
            if sign.split('|').any(|s| screen::find(&nodes, "text", s, "").is_some()) && screen::find(&nodes, &step.by, &step.target, &step.near).is_none() {
                return Ok(Published::Sure(format!("Posting ditekan dan {} kembali ke halaman utama (\"{sign}\" tampil).", self.app.name)));
            }
        }
        Ok(Published::Unclear(format!("Posting sudah ditekan, tetapi \"{sign}\" tidak tampil setelah {limit} detik.")))
    }
}

impl Driver for Phone<'_> {
    fn act(&mut self, step: &Step, value: &str) -> Result<Done, String> {
        let strayed = self.strayed.get();
        match self.one(step, value) {
            Ok(done) => {
                match step.action.as_str() {
                    "app" => self.opened = chosen(value, self.app),
                    "share" => self.opened = self.app.into(),
                    _ => {}
                }
                self.rest(match step.action.as_str() {
                    "share" => 2200,
                    "app" => if self.opened.fresh || strayed { 5000 } else { 3200 },
                    "delay" | "if" | "halt" | "wait" => 0,
                    _ => 700,
                })?;
                Ok(done)
            }
            Err(Miss::Absent(text)) if step.optional => Ok(Done::Skipped(text)),
            Err(miss) => Err(miss.into()),
        }
    }

    fn press(&mut self, step: &Step, sign: &str, before: &mut dyn FnMut() -> Result<(), String>) -> Result<Published, String> {
        if step.by == "point" {
            return Err("Tombol Posting harus dicari dengan teks atau ID, bukan titik.".into());
        }
        if self.adb.hide_keyboard(self.serial)? {
            self.rest(700)?;
        }
        if !self.in_front(&self.app.into())? {
            return Err(format!("{} sedang tidak terbuka di HP.", self.app.name));
        }
        let node = self.locate(step)?;
        if !names(&node).any(is_publish_name) {
            return Err(format!("Sasarannya bukan tombol Posting, melainkan \"{}\".", names(&node).next().unwrap_or("elemen tanpa teks")));
        }
        self.go_on()?;
        let left = !self.at_home()?;
        before()?;
        let (x, y) = node.center();
        let sign = if sign.is_empty() { self.app.sign } else { sign };
        Ok(match self.shell(&format!("input tap {x} {y}")).and_then(|_| self.confirm(step, sign, left)) {
            Ok(published) => published,
            Err(error) => Published::Unclear(format!("Posting sudah ditekan, tetapi hasilnya tidak terbaca: {error}")),
        })
    }

    fn shot(&mut self) -> Result<Vec<u8>, String> {
        self.adb.screenshot(self.serial)
    }

    fn place(&mut self) -> Option<String> {
        let front = self.adb.foreground(self.serial).ok()?;
        front.split_whitespace().last().map(|t| format!("Layar HP: {}", t.trim_end_matches('}')))
    }
}

/// `front` dari `dumpsys`: aplikasinya salah satu dari `packages` dan halamannya `page`.
fn is_page(front: &str, packages: &[&str], page: &str) -> bool {
    packages.iter().any(|p| front.contains(&format!("{p}/"))) && front.contains(page)
}

fn names(node: &Node) -> impl Iterator<Item = &str> {
    [node.text.as_str(), node.desc.as_str()].into_iter().filter(|t| !t.is_empty())
}

/// Isi Gulir, misalnya "bawah 15" atau "atas cepat 50": apakah ke atas, apakah cepat, dan jaraknya dalam persen tinggi layar.
/// Tanpa angka berarti 40.
fn scroll(value: &str) -> (bool, bool, i32) {
    let words = words(value);
    let has = |word: &str| words.iter().any(|w| w == word);
    (has("atas"), has("cepat"), words.iter().find_map(|w| w.parse().ok()).unwrap_or(40).clamp(5, 60))
}

fn point(text: &str, w: i32, h: i32) -> Option<(i32, i32)> {
    let (x, y) = text.split_once(',')?;
    let share = |t: &str| t.trim().parse::<f64>().ok().filter(|n| (0.0..=100.0).contains(n)).map(|n| n / 100.0);
    Some(((share(x)? * (w - 1) as f64) as i32, (share(y)? * (h - 1) as f64) as i32))
}

// ---------- Teks untuk aplikasi di HP ----------

/// Variabel langkah. `title` adalah judul produk dari Rupa Studio.
pub fn vars(app: &App, content: &Content, title: &str, button: &str) -> template::Vars {
    let word = content.keyword.trim();
    // Kata kunci yang diketik sendiri berarti produk di TikTok namanya lain dari judul di Rupa Studio.
    let title = if app.kind == TIKTOK.kind && !word.is_empty() { word } else { title };
    let caption = caption(&content.caption, app.invite);
    let hashtag = content.hashtag.trim();
    [
        ("caption", caption.clone()),
        ("caption_pendek", brief(&caption, hashtag)),
        ("link", content.link.trim().into()),
        ("awal_caption", caption.lines().next().unwrap_or("").chars().take(25).collect::<String>().trim().into()),
        ("hashtag", hashtag.into()),
        ("teks_tombol", button.into()),
        ("kata_kunci", if word.is_empty() { keyword(title) } else { word.into() }),
        ("judul", title.into()),
        ("awal_judul", shorten(title).trim_end_matches(|c: char| c.is_whitespace() || "-–|/,".contains(c)).into()),
    ]
    .map(|(k, v)| (k.to_string(), v))
    .into()
}

/// Panjang teks menurut Android: emoji dihitung dua.
fn width(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Caption dan hashtag dalam batas Shopee. Hashtag utuh; caption dipotong per kalimat, atau per kata bila kalimat pertamanya pun terlalu panjang.
fn brief(caption: &str, hashtag: &str) -> String {
    let mut tags: Vec<&str> = hashtag.split_whitespace().collect();
    while width(&tags.join(" ")) > SHORT / 2 {
        tags.pop();
    }
    let tags = tags.join(" ");
    let room = SHORT - if tags.is_empty() { 0 } else { width(&tags) + 1 };
    let words: Vec<&str> = caption.split_whitespace().collect();
    let all = words.join(" ");
    let mut text = String::new();
    if width(&all) <= room {
        text = all;
    } else {
        let (mut now, mut whole) = (String::new(), String::new());
        for word in words {
            let next = format!("{now} {word}").trim().to_string();
            if width(&next) > room {
                break;
            }
            now = next;
            if now.ends_with(['.', '!', '?']) {
                whole = now.clone();
            }
        }
        text.push_str(if whole.is_empty() { &now } else { &whole });
    }
    format!("{text}\n{tags}").trim().to_string()
}

/// Caption ditulis untuk Facebook. Di aplikasi HP link tidak bisa diklik; produknya ditautkan ke videonya.
fn caption(text: &str, invite: &str) -> String {
    let line = |line: &str| {
        let words: Vec<&str> = line.split_whitespace().map(|w| w.find("https://").or(w.find("http://")).map_or(w, |at| &w[..at])).filter(|w| !w.is_empty()).collect();
        let mut line = words.join(" ");
        for phrase in ["linknya di bawah ini", "link di bawah ini", "linknya di bawah", "link di bawah"] {
            while let Some(at) = line.to_ascii_lowercase().find(phrase) {
                line.replace_range(at..at + phrase.len(), invite);
            }
        }
        line
    };
    text.lines().map(line).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Judul Shopee penuh kata kunci. Bagian pertamanya biasanya merek dan jenis produk.
pub fn keyword(title: &str) -> String {
    let first = title.split([',', '|', '(', '[']).find(|p| !p.trim().is_empty()).unwrap_or("");
    let mut words = Vec::new();
    for word in first.split_whitespace() {
        // "NLONKE - Rok Jala": merek saja belum cukup untuk mencari produknya.
        match ["-", "–", "/"].contains(&word) {
            true if words.len() > 1 => break,
            true => {}
            false => words.push(word),
        }
    }
    words.truncate(6);
    words.join(" ")
}

/// Kata-kata pertama, di bawah 20 karakter.
fn shorten(text: &str) -> String {
    let mut name = String::new();
    for word in text.split_whitespace() {
        let next = format!("{name} {word}").trim().to_string();
        if next.chars().count() >= 20 {
            break;
        }
        name = next;
    }
    if name.is_empty() { text.chars().take(19).collect::<String>().trim().into() } else { name }
}

fn step(label: &str, action: &str, by: &str, target: &str, value: &str, timeout: u32) -> Step {
    Step {
        id: id(),
        label: label.into(),
        action: action.into(),
        by: by.into(),
        target: target.into(),
        value: value.into(),
        timeout: timeout.into(),
        ..Default::default()
    }
}

/// Tab Live & Video di bawah layar Shopee. Umpan videonya sering tidak terbaca, jadi memakai titik.
const VIDEO_TAB: &str = "37.4, 91.2";

/// Nama elemen diambil dari Shopee Android 3.53 berbahasa Indonesia, Desember 2026.
pub fn shopee() -> Vec<Step> {
    vec![
        step("Kirim video ke HP", "send", "text", "", "", 15),
        step("Buka Shopee", "app", "text", "", "", 15),
        step("Buka Live & Video", "click", "point", VIDEO_TAB, "", 15),
        step("Tunggu ikon buat video", "delay", "text", "", "2", 15),
        step("Buat video", "click", "point", "93.4, 6.5", "", 15),
        step("Buka Galeri", "click", "text", "Galeri", "", 20),
        step("Tunggu isi galeri", "wait", "text", "Semua", "", 20),
        step("Buka tab Video", "click", "text", "Video", "", 15),
        // Langkah pertama menaikkan videonya ke urutan teratas galeri.
        step("Centang video terbaru", "click", "point", "21.1, 17.2", "", 15),
        step("Pastikan satu video dipilih", "wait", "text", "1 Dipilih", "", 10),
        step("Lanjutkan dari galeri", "click", "text", "Lanjutkan (1)", "", 15),
        step("Lanjutkan dari editor", "click", "text", "Lanjutkan", "", 40),
        // Tulisan tombolnya berganti-ganti, jadi memakai panahnya.
        step("Buka Tambah Produk", "click", "id", "com.shopee.id.dfpluginshopee16:id/iv_right_arrow", "", 60),
        step("Tunggu daftar produk", "wait", "text", "Tambahkan Produk", "", 20),
        step("Buka tempel link", "click", "point", "92.9, 6.4", "", 15),
        step("Tempel link produk", "type", "contains", "Hanya berlaku untuk link produk", "{{link}}", 20),
        step("Tutup keyboard", "key", "text", "", "Tutup keyboard", 15),
        step("Import link", "click", "text", "Import", "", 15),
        step("Cek produknya benar", "wait", "contains", "{{awal_judul}}", "", 20),
        step("Centang produknya", "click", "text", "Pilih Semua", "", 15),
        step("Tambahkan produk", "click", "text", "Tambah(1)", "", 15),
        step("Pastikan produk terpasang", "wait", "text", "Tambah Lainnya", "", 20),
        step("Tulis caption", "type", "contains", "Tambah keterangan pada", "{{caption_pendek}}", 20),
        step("Selesai menulis", "click", "text", "OK", "", 10),
        step("Cek caption tertulis", "wait", "contains", "{{awal_caption}}", "", 10),
        // Selalu menyala di draf baru, dan membuka WhatsApp setelah posting.
        step("Matikan bagikan ke WhatsApp", "click", "id", "com.shopee.id.dfpluginshopee16:id/iv_whatsapp", "", 10),
        step("Posting", "publish", "text", "Posting", SHOPEE.sign, 90),
    ]
}

/// Dari resep TikTok di Remot HP. Nama elemen diambil dari TikTok Android berbahasa Indonesia, Desember 2026.
pub fn tiktok() -> Vec<Step> {
    let near = |near: &str, step: Step| Step { near: near.into(), ..step };
    let maybe = |step: Step| Step { optional: true, ..step };
    vec![
        step("Kirim video ke HP", "send", "text", "", "", 15),
        step("Bagikan ke TikTok", "share", "text", "", "", 15),
        near("Bagikan di TikTok", step("Pilih Video", "click", "text", "Video", "", 20)),
        step("Tunggu halaman edit", "wait", "text", "Berikutnya", "", 30),
        maybe(step("Lepas lagu saran TikTok", "click", "id", "com.ss.android.ugc.trill:id/e1d", "", 3)),
        step("Berikutnya", "click", "text", "Berikutnya", "", 15),
        step("Tambah tautan", "click", "text", "Tambah tautan", "", 30),
        step("Pilih Produk", "click", "text", "Produk", "", 15),
        step("Buka cari produk", "click", "text", "Cari produk", "", 20),
        step("Tunggu kolom cari", "delay", "text", "", "2", 15),
        step("Isi kata kunci produk", "type", "text", "", "{{kata_kunci}}", 15),
        step("Cari", "key", "text", "", "Enter", 15),
        step("Pilih produk yang cocok", "product", "text", "button_add_product", "{{judul}}", 20),
        step("Isi teks keranjang", "type", "contains", "edit_anchor_name_input", "{{teks_tombol}}", 15),
        step("Simpan produk", "click", "contains", "edit_anchor_add_button", "", 15),
        step("Bila ada peringatan suara", "if", "contains", "mungkin dibisukan", "", 5),
        step("Buka Ganti suara", "click", "text", "Ganti suara", "", 15),
        step("Tunggu Suara komersial", "wait", "text", "Suara komersial", "", 20),
        step("Tulis judul lagu", "type", "text", "Cari", "negoro angin", 15),
        step("Cari lagu", "click", "id", "com.ss.android.ugc.trill:id/tv_search_action", "", 15),
        step("Tunggu hasil lagu", "delay", "text", "", "6", 15),
        // Hasil lagu tidak terbaca sebagai elemen. Baris pertama di tinggi 19.3%, jarak antar baris 9.4%.
        step("Pakai lagu di baris 2", "click", "point", "88.3, 28.7", "", 15),
        step("Buka editor", "click", "text", "Edit", "", 20),
        step("Tunggu editor", "wait", "contains", "Suara video", "", 20),
        // TikTok menamai tombol ini menurut aksinya: "aktif" berarti suara asli sekarang bisu.
        maybe(step("Bisukan suara asli", "click", "text", "Suara video tidak aktif", "", 1)),
        step("Pastikan suara asli bisu", "wait", "text", "Suara video aktif", "", 10),
        step("Kembali ke halaman posting", "click", "point", "91.8, 6.2", "", 15),
        step("Tunggu halaman posting", "wait", "text", "Tambah tautan", "", 30),
        step("Berhenti bila masih diperingatkan", "halt", "contains", "mungkin dibisukan", "Lagu ini juga diperingatkan TikTok. Ganti suaranya di HP.", 4),
        step("Akhir bagian suara", "endif", "text", "", "", 15),
        step("Tulis caption", "type", "contains", "Tambah deskripsi", "{{caption}}\n{{hashtag}}", 30),
        step("Tutup keyboard", "key", "text", "", "Tutup keyboard", 15),
        step("Cek caption tertulis", "wait", "contains", "{{awal_caption}}", "", 10),
        step("Posting", "publish", "text", "Posting", "Profil", 90),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn username_is_the_top_handle_on_the_profile() {
        let node = |text: &str, top| Node { text: text.into(), rect: [0, top, 10, top + 10], ..Default::default() };
        let nodes = [node("Toko", 300), node("@toko.lain", 640), node("@Toko.Ku7", 380), node("@ kosong", 10)];
        assert_eq!(username(&nodes).as_deref(), Some("toko.ku7"));
        assert_eq!(username(&nodes[..1]), None);
        assert_eq!(username(&[node("Alpha", 1), node("Username: Toko.Ku", 5)]).as_deref(), Some("toko.ku"));
    }

    #[test]
    fn caption_points_to_the_basket() {
        let text = "Mau padel? Cek link di bawah, ya! 🎾\nhttps://s.shopee.co.id/a\nLinknya di bawah ini kak";
        assert_eq!(caption(text, TIKTOK.invite), "Mau padel? Cek keranjang kuning, ya! 🎾\nkeranjang kuning kak");
        assert!(caption(text, SHOPEE.invite).starts_with("Mau padel? Cek produk di video ini, ya!"));
    }

    #[test]
    fn words_come_from_the_title() {
        let title = "Isla Liora Skort - Skort Korean Look - Rok Celana";
        let vars = vars(&TIKTOK, &Content { caption: "Halo".into(), ..Default::default() }, title, "BELI");
        assert_eq!((vars["kata_kunci"].as_str(), vars["awal_judul"].as_str()), ("Isla Liora Skort", "Isla Liora Skort"));
        assert_eq!(keyword("Tas satu dua tiga empat lima enam, tas lain"), "Tas satu dua tiga empat lima");
        assert_eq!(keyword("NLONKE - Rok Jala Polkadot - Elegan"), "NLONKE Rok Jala Polkadot");
        assert_eq!(keyword(""), "");
    }

    #[test]
    fn products_match_by_brand_and_model() {
        let reytorrm = "Reytorrm Skort Rok Wanita Olahraga Pendek - Rok Tenis";
        for (found, title) in [
            ("Reytorrm Skort Rok Wanita Olah", reytorrm),
            ("Isla Liora Skort - Skort Korea", "Isla Liora Skort - Skort Korean Look - Rok Celana"),
            ("Beatrice Clothing Lexi A-Line M", "Beatrice Lexi Skirt"),
            ("ROK CELANA WANITA", "Rok Celana Wanita Murah"),
        ] {
            assert!(same_product(found, title), "{found}");
        }
        for (found, title) in [
            ("Isla Liora Skort - Skort Korea", reytorrm),
            ("Isla Zora Skort - Skort Korean", "Isla Liora Skort"),
            ("Beatrice Clothing Viona Skirt M", "Beatrice Lexi Skirt"),
            ("Reytorrm Legging", reytorrm),
            ("", reytorrm),
        ] {
            assert!(!same_product(found, title), "{found}");
        }
    }

    #[test]
    fn marketplace_is_tried_right_after_the_first_product() {
        assert_eq!(order(&[566, 929, 1292, 1784, 2147]), [0, 3, 1, 2, 4]);
        assert_eq!(order(&[566, 1058, 1421]), [0, 1, 2]);
        assert_eq!(order(&[566, 929]), [0, 1]);
        assert_eq!(order(&[566]), [0]);
        assert!(order(&[]).is_empty());
    }

    #[test]
    fn old_product_steps_are_replaced_once() {
        let mut steps = tiktok();
        let at = steps.iter().position(|s| s.action == "product").unwrap();
        let old = [
            step("Tambah produk teratas", "click", "text", "button_add_product", "", 20),
            Step { near: "Tambahkan produk?".into(), ..step("Konfirmasi tambah produk", "click", "text", "Tambah", "", 3) },
            step("Tunggu halaman nama produk", "wait", "contains", NAME, "", 20),
            step("Cek produknya benar", "wait", "contains", "{{awal_judul}}", "", 5),
        ];
        steps.splice(at..=at, old);
        let mut task = crate::store::Task { kind: "tiktok".into(), steps, ..Default::default() };
        task.renew();
        let brief = |steps: &[Step]| steps.iter().map(|s| (s.label.clone(), s.action.clone(), s.target.clone(), s.value.clone())).collect::<Vec<_>>();
        assert_eq!(brief(&task.steps), brief(&tiktok()));
        task.renew();
        assert_eq!(task.steps.len(), tiktok().len());
    }

    #[test]
    fn app_step_can_open_another_app() {
        for (value, want) in [("", "TikTok"), ("Shopee", "Shopee"), ("TikTok", "TikTok"), ("bawah 15", "TikTok"), ("YouTube (com.google.android.youtube)", "YouTube"), ("Catatan (lama) (com.miui.notes)", "Catatan (lama)")] {
            assert_eq!(chosen(value, &TIKTOK).name, want, "{value}");
        }
        assert_eq!(chosen("YouTube (com.google.android.youtube)", &TIKTOK).packages, ["com.google.android.youtube"]);
        // Tugas bisa berasal dari berkas orang lain, dan nama paketnya masuk ke shell HP.
        for value in ["X (com.a; reboot)", "X (com.a$(id))", "X (com)", "X (com..a)", "X ()"] {
            assert_eq!(chosen(value, &TIKTOK).name, "TikTok", "{value}");
        }
        assert_eq!(chosen("", &SHOPEE).name, "Shopee");
        let step = |action: &str, value: &str, off: bool| Step { action: action.into(), value: value.into(), off, ..Default::default() };
        let mut steps = vec![step("app", "Shopee", false), step("click", "", false)];
        assert_eq!(opened(&steps, &TIKTOK).name, "Shopee");
        assert_eq!(opened(&steps[..0], &TIKTOK).name, "TikTok");
        steps.push(step("app", "TikTok", true));
        assert_eq!(opened(&steps, &TIKTOK).name, "Shopee", "langkah yang dimatikan tidak dihitung");
        steps.push(step("share", "", false));
        assert_eq!(opened(&steps, &TIKTOK).name, "TikTok");
    }

    #[test]
    fn scroll_has_direction_speed_and_distance() {
        for (value, want) in [
            ("bawah 15", (false, false, 15)),
            ("Atas 30", (true, false, 30)),
            ("bawah", (false, false, 40)),
            ("", (false, false, 40)),
            ("bawah 1", (false, false, 5)),
            ("atas 100", (true, false, 60)),
            ("bawah cepat 50", (false, true, 50)),
            ("Atas cepat", (true, true, 40)),
        ] {
            assert_eq!(scroll(value), want, "{value}");
        }
    }

    #[test]
    fn points_are_percentages() {
        assert_eq!(point("50, 100", 1081, 2401), Some((540, 2400)));
        assert_eq!(point("120, 5", 1080, 2400), None);
        assert_eq!(point("tengah", 1080, 2400), None);
    }

    #[test]
    fn default_steps_can_post() {
        for (kind, steps) in [("tiktok", tiktok()), ("shopee", shopee())] {
            crate::posting::check(&crate::store::Task { kind: kind.into(), steps, ..Default::default() }).unwrap();
        }
    }

    #[test]
    fn short_caption_keeps_whole_sentences_and_tags() {
        assert_eq!(brief("Halo.\nApa kabar?", "#a #b"), "Halo. Apa kabar?\n#a #b");
        let long = format!("Kalimat satu. {} selesai.", "kata ".repeat(40));
        assert_eq!(brief(&long, "#a"), "Kalimat satu.\n#a");
        let cut = brief(&"kata😀 ".repeat(60), "#a");
        assert!(width(&cut) <= SHORT && width(&cut) > 130 && cut.ends_with("kata😀\n#a"));
        assert!(width(&brief(&long, &"#panjang ".repeat(40))) <= SHORT);
    }

    #[test]
    fn home_page_is_known_without_reading_the_screen() {
        let (page, _) = TIKTOK.home.unwrap();
        let front = |name: &str| format!("mCurrentFocus=Window{{1 u0 com.ss.android.ugc.trill/com.ss.android.ugc.aweme.{name}}}");
        assert!(is_page(&front("main.MainActivity"), TIKTOK.packages, page));
        assert!(!is_page(&front("adaptation.saa.SAASceneWrapperActivity"), TIKTOK.packages, page), "halaman posting bukan beranda");
        assert!(!is_page("com.lain/com.ss.android.ugc.aweme.main.MainActivity", TIKTOK.packages, page));
    }
}
