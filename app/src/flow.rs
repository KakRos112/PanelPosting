//! Membuat satu video di Google Flow: satu project baru per produk, satu gambar awal, satu hasil.
//! Tombol pembuatan memotong kredit, jadi hanya ditekan sekali dan setelah setelannya dicocokkan.

use crate::cdp::Cdp;
use crate::chrome;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const HOME: &str = "https://flow.google.com/";
const PAGE: &str = include_str!("page/flow.js");
const MODEL: &str = "Omni 1.2 Flash";
/// Halaman depan Flow. Build uji boleh memakai halaman tiruan supaya tidak memotong kredit.
pub fn home() -> String {
    let fake = if cfg!(debug_assertions) { std::env::var("PANEL_FLOW").ok() } else { None };
    fake.unwrap_or_else(|| HOME.into())
}

/// Harga Omni 1.2 Flash 720p per detik, menurut Flow. Bila Flow meminta lebih, pembuatannya dibatalkan.
pub const PRICE: u32 = 3;

#[derive(Debug, PartialEq)]
pub enum Trouble {
    /// Dihentikan pengguna
    Stop,
    /// Hanya produk ini yang gagal; antrean boleh lanjut
    Fail(String),
    /// Produk berikutnya akan mengalami hal yang sama, jadi antrean ditahan
    Pause(String),
    /// Kredit akun ini kurang. Belum ada yang terpotong, jadi akun lain boleh dicoba
    Short(String),
    /// Akun ini perlu login atau verifikasi
    Login(String),
    /// Kredit mungkin sudah terpotong tetapi hasilnya tidak jelas. Tidak pernah diulang sendiri
    Check(String),
}

/// Sisa kredit satu akun Flow. `reset` keterangan dari Flow, misalnya "Direset pada 12 Jan pukul 14.30".
#[derive(Debug, PartialEq, Clone)]
pub struct Balance {
    pub left: u32,
    pub reset: String,
}

/// Baca sisa kredit lewat tab sementara di latar belakang. Tidak memakai kredit. Galatnya disertai apakah akunnya belum login.
pub fn peek(port: u16, home: &str, stop: &AtomicBool) -> Result<Balance, (String, bool)> {
    let (page, id) = chrome::aside(port).map_err(|e| (e, false))?;
    let mut flow = Flow { page, port, home: home.into(), stop, needs_user: false, signed_out: false };
    let found = flow.enter().and_then(|_| flow.balance());
    chrome::close_tab(port, &id);
    let signed_out = flow.signed_out;
    found.map_err(|trouble| (match trouble {
        _ if signed_out => "Belum login di Flow. Klik Buka jendelanya, login akun Google-nya, lalu cek lagi.".into(),
        _ if flow.needs_user => "Google meminta verifikasi. Klik Buka jendelanya, selesaikan di sana, lalu cek lagi.".into(),
        Trouble::Stop => "Dihentikan.".into(),
        Trouble::Fail(text) | Trouble::Pause(text) | Trouble::Short(text) | Trouble::Login(text) | Trouble::Check(text) => text,
    }, signed_out))
}

pub struct Flow<'a> {
    page: Cdp,
    port: u16,
    home: String,
    stop: &'a AtomicBool,
    /// Login atau verifikasi yang hanya bisa diselesaikan pengguna di jendelanya
    pub needs_user: bool,
    /// Belum ada akun Google yang login di Chrome ini
    pub signed_out: bool,
}

type Point = (f64, f64);

fn pause(text: String) -> Trouble {
    Trouble::Pause(text)
}

impl<'a> Flow<'a> {
    pub fn open(port: u16, home: &str, stop: &'a AtomicBool) -> Result<Self, Trouble> {
        let page = chrome::tab(port, &["flow.google.com/", "accounts.google.com/", home]).map_err(pause)?;
        Ok(Flow { page, port, home: home.into(), stop, needs_user: false, signed_out: false })
    }

    fn eval(&mut self, call: &str) -> Result<Value, String> {
        let mut answer = self.page.call("Runtime.evaluate", json!({ "expression": format!("({PAGE}).{call}"), "returnByValue": true, "awaitPromise": true }))?;
        match answer["exceptionDetails"]["exception"]["description"].as_str() {
            Some(error) => Err(error.lines().next().unwrap_or("").into()),
            None => Ok(answer["result"]["value"].take()),
        }
    }

    fn rest(&self, time: u64) -> Result<(), Trouble> {
        let end = Instant::now() + Duration::from_millis(time);
        while Instant::now() < end {
            if self.stop.load(Ordering::SeqCst) {
                return Err(Trouble::Stop);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if self.stop.load(Ordering::SeqCst) { Err(Trouble::Stop) } else { Ok(()) }
    }

    /// Tunggu sampai jawabannya ada isinya. Halaman yang sedang berpindah boleh gagal dibaca sebentar.
    fn until(&mut self, call: &str, seconds: u64, what: &str) -> Result<Value, Trouble> {
        let end = Instant::now() + Duration::from_secs(seconds);
        loop {
            let value = self.eval(call);
            if let Ok(value) = &value {
                if !(value.is_null() || value == &json!(false) || value == &json!("")) {
                    return Ok(value.clone());
                }
            }
            if Instant::now() >= end {
                let more = value.err().map(|e| format!(" ({e})")).unwrap_or_default();
                return Err(pause(format!("{what} tidak ditemukan di Flow. Tampilannya mungkin berubah.{more}")));
            }
            self.rest(300)?;
        }
    }

    fn mouse(&mut self, kind: &str, (x, y): Point) -> Result<(), Trouble> {
        let (button, count) = if kind == "mouseMoved" { ("none", 0) } else { ("left", 1) };
        self.page.call("Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": button, "clickCount": count })).map(|_| ()).map_err(pause)
    }

    fn click(&mut self, at: Point) -> Result<(), Trouble> {
        for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
            self.mouse(kind, at)?;
        }
        self.rest(350)
    }

    /// Tunggu elemennya bisa diklik, lalu klik.
    fn press(&mut self, call: &str, what: &str) -> Result<(), Trouble> {
        let at = place(&self.until(call, 15, what)?);
        self.click(at)
    }

    fn key(&mut self, key: &str, code: u32) -> Result<(), Trouble> {
        for kind in ["keyDown", "keyUp"] {
            self.page.call("Input.dispatchKeyEvent", json!({ "type": kind, "key": key, "code": key, "windowsVirtualKeyCode": code })).map_err(pause)?;
        }
        self.rest(150)
    }

    fn radio(&mut self, name: &str, what: &str) -> Result<(), Trouble> {
        let checked = format!("checked({})", json!(name));
        if self.eval(&checked).map_err(pause)? != json!(true) {
            self.press(&format!("at({})", json!(name)), what)?;
            self.until(&checked, 5, what)?;
        }
        Ok(())
    }

    /// Halaman depan Flow, sudah login.
    pub fn enter(&mut self) -> Result<(), Trouble> {
        self.go_to(&self.home.clone())?;
        let end = Instant::now() + Duration::from_secs(40);
        let mut state = String::new();
        while Instant::now() < end {
            let now = self.eval("state()").ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
            // Tautan Masuk bisa tampil sekejap sebelum halamannya tahu siapa yang login, jadi harus terbaca dua kali.
            if !now.is_empty() && (now == "ready" || now == state) {
                state = now;
                break;
            }
            state = now;
            self.rest(1500)?;
        }
        self.needs_user = matches!(state.as_str(), "login" | "captcha");
        self.signed_out = state == "login";
        match state.as_str() {
            "ready" => Ok(()),
            "login" => Err(Trouble::Login("Belum login di Flow. Klik Buka Flow, login akun Google-mu, lalu Lanjutkan.".into())),
            "captcha" => Err(Trouble::Login("Google meminta verifikasi. Klik Buka Flow, selesaikan verifikasinya, lalu Lanjutkan.".into())),
            _ => Err(pause("Halaman Flow tidak terbuka. Cek internetnya, lalu Lanjutkan.".into())),
        }
    }

    /// Sisa kredit dari menu akun. Menunya ditutup lagi supaya tidak menghalangi klik berikutnya.
    pub fn balance(&mut self) -> Result<Balance, Trouble> {
        let found = self.read_balance();
        let closed = self.until("closeAccount()", 5, "Tombol tutup menu akun");
        found.and_then(|balance| closed.map(|_| balance))
    }

    fn read_balance(&mut self) -> Result<Balance, Trouble> {
        self.until("openAccount()", 15, "Menu akun")?;
        self.until("balance()", 10, "Sisa kredit")?;
        // Angka yang tampil pertama bisa berasal dari sebelum Flow selesai memuatnya.
        self.rest(700)?;
        let now = self.until("balance()", 5, "Sisa kredit")?;
        Ok(Balance { left: now["left"].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(0), reset: now["reset"].as_str().unwrap_or("").into() })
    }

    fn go_to(&mut self, url: &str) -> Result<(), Trouble> {
        self.page.call("Page.navigate", json!({ "url": url })).map_err(pause)?;
        self.rest(1500)
    }

    /// Project baru, setelan, gambar, dan prompt. Belum memotong kredit. Hasilnya alamat project.
    pub fn prepare(&mut self, image: &Path, prompt: &str, seconds: u32) -> Result<String, Trouble> {
        if let Ok(Some(at)) = self.eval("skip()").map(|v| point(&v)) {
            self.click(at)?;
        }
        self.press("at('^grid_view ')", "Tab Project")?;
        self.press("at('^add (project baru|proyek baru|new project)$')", "Tombol Project baru")?;
        let project = self.until("project()", 30, "Project baru")?.as_str().unwrap_or("").to_string();
        self.rest(1000)?;

        self.press("summary()", "Setelan video")?;
        self.radio("^videocam ", "Pilihan Video")?;
        self.radio("^crop_free ", "Pilihan Frame")?;
        self.radio("^crop_9_16 ", "Rasio 9:16")?;
        if self.eval("modelText()").map_err(pause)? != json!(MODEL) {
            self.press("model()", "Pilihan model")?;
            self.press(&format!("at({})", json!(format!("^{}$", MODEL.replace('.', r"\.")))), MODEL)?;
        }
        self.radio("^720p", "Resolusi 720p")?;
        self.radio("^x1$", "Jumlah x1")?;
        self.length(seconds)?;
        let cost = self.eval("credits()").map_err(pause)?.as_i64().unwrap_or(-1);
        let limit = i64::from(seconds * PRICE);
        if !(0..=limit).contains(&cost) {
            let now = if cost < 0 { "tidak terbaca".into() } else { format!("{cost} kredit, biasanya {limit}") };
            return Err(pause(format!("Biaya di Flow {now}. Belum ada kredit yang terpotong.")));
        }
        self.key("Escape", 27)?;

        self.attach(image)?;
        self.until("write()", 10, "Kolom prompt")?;
        self.page.call("Input.insertText", json!({ "text": prompt })).map_err(pause)?;
        self.rest(700)?;
        Ok(project)
    }

    /// Geser durasi menurut tulisan di tombol setelan. Nilai penggesernya nomor urut, bukan detik.
    fn length(&mut self, seconds: u32) -> Result<(), Trouble> {
        self.until("slider()", 10, "Penggeser durasi")?;
        for _ in 0..15 {
            let now = self.until("seconds()", 5, "Durasi video")?.as_u64().unwrap_or(0) as u32;
            match now.cmp(&seconds) {
                std::cmp::Ordering::Equal => return Ok(()),
                std::cmp::Ordering::Less => self.key("ArrowRight", 39)?,
                std::cmp::Ordering::Greater => self.key("ArrowLeft", 37)?,
            }
        }
        Err(pause(format!("Durasi {seconds} detik tidak bisa dipilih di Flow.")))
    }

    fn attach(&mut self, image: &Path) -> Result<(), Trouble> {
        self.press("slot()", "Kotak gambar awal")?;
        self.page.call("Page.setInterceptFileChooserDialog", json!({ "enabled": true })).map_err(pause)?;
        self.page.forget("Page.fileChooserOpened");
        let given = self.hand_over(image);
        let _ = self.page.call("Page.setInterceptFileChooserDialog", json!({ "enabled": false }));
        given?;
        let name = image.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let at = place(&self.until(&format!("option({})", json!(name)), 60, "Gambar yang diunggah")?);
        self.click(at)?;
        // Memilih gambar kadang langsung memasangnya, kadang perlu ditegaskan dulu.
        if self.eval("filled()").map_err(pause)? != json!(true) {
            self.press("at('^(tambahkan ke perintah|add to prompt)$')", "Tombol Tambahkan ke perintah")?;
        }
        self.until("filled()", 20, "Gambar di kotak awal").map(|_| ())
    }

    fn hand_over(&mut self, image: &Path) -> Result<(), Trouble> {
        self.press("at('^upload ')", "Tombol Upload media")?;
        let chooser = self.page.wait("Page.fileChooserOpened", Duration::from_secs(10), self.stop).map_err(|_| Trouble::Stop)?;
        let node = chooser.ok_or_else(|| pause("Pemilih file Flow tidak terbuka.".into()))?["backendNodeId"].clone();
        self.page.call("DOM.setFileInputFiles", json!({ "files": [image], "backendNodeId": node })).map(|_| ()).map_err(pause)
    }

    /// Cocokkan semuanya sekali lagi, lalu tekan tombol pembuatan satu kali. `mark` mencatat bahwa tombolnya akan ditekan.
    pub fn generate(&mut self, prompt: &str, seconds: u32, mark: impl FnOnce() -> Result<(), String>) -> Result<(), Trouble> {
        let text = self.eval("written()").map_err(pause)?;
        if text.as_str().unwrap_or("") != flat(prompt) {
            return Err(pause("Prompt di Flow tidak sama dengan dari Studio. Belum ada kredit yang terpotong.".into()));
        }
        let set = self.eval("summaryText()").map_err(pause)?.as_str().unwrap_or("").to_string();
        let right = set.contains("720p") && set.ends_with("crop_9_16 x1") && self.eval("seconds()").map_err(pause)? == json!(seconds);
        if !right || self.eval("filled()").map_err(pause)? != json!(true) {
            return Err(pause(format!("Setelan Flow berubah sebelum dimulai ({set}). Belum ada kredit yang terpotong.")));
        }
        let at = place(&self.until("go()", 15, "Tombol pembuatan")?);
        mark().map_err(pause)?;
        // Mulai dari sini kreditnya mungkin terpotong, jadi gangguan apa pun berarti perlu dicek.
        self.click(at).map_err(|e| match e {
            Trouble::Pause(text) => Trouble::Check(text),
            other => other,
        })
    }

    /// Kembali ke project yang pembuatannya sudah dimulai.
    pub fn resume(&mut self, project: &str) -> Result<(), Trouble> {
        self.go_to(project)?;
        self.until("project()", 40, "Project produk ini").map(|_| ())
    }

    /// Tunggu videonya jadi. `tell` menerima persentasenya.
    pub fn watch(&mut self, mut tell: impl FnMut(&str)) -> Result<(), Trouble> {
        let start = Instant::now();
        let mut found = false;
        let mut idle = Instant::now();
        loop {
            let now = self.eval("video()").unwrap_or_default();
            if now["ready"] == json!(true) {
                return Ok(());
            }
            let message = || -> String { now["text"].as_str().unwrap_or("").chars().take(200).collect() };
            if now["pending"] == json!(true) {
                found = true;
                idle = Instant::now();
                tell(now["percent"].as_str().unwrap_or(""));
            } else if found && now.is_object() && idle.elapsed() > Duration::from_secs(20) {
                // Bisa jadi gagal, bisa juga tampilan yang belum dikenal. Pengguna yang memutuskan, karena mengulang berarti membayar lagi.
                return Err(Trouble::Check(format!("Flow berhenti tanpa menampilkan video. {}", message())));
            } else if !found && start.elapsed() > Duration::from_secs(40) {
                let said = self.eval("message()").ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
                let why = if !said.is_empty() { said } else if now.is_object() { message() } else { "Flow tidak menampilkan videonya.".into() };
                return Err(Trouble::Check(format!("Pembuatan sudah diklik, tetapi hasilnya tidak jelas. {why}")));
            }
            if start.elapsed() > Duration::from_secs(20 * 60) {
                return Err(Trouble::Check("Video belum jadi setelah 20 menit.".into()));
            }
            self.rest(2000)?;
        }
    }

    /// Unduh videonya ke `dir`. Nama sementaranya acak supaya tidak tertukar dengan unduhan lain.
    pub fn save(&mut self, dir: &Path) -> Result<PathBuf, Trouble> {
        std::fs::create_dir_all(dir).map_err(|e| pause(format!("Folder unduhan tidak bisa dibuat: {e}")))?;
        let mut browser = chrome::browser(self.port).map_err(pause)?;
        // Chrome membatalkan unduhan ke lokasi yang ditulis dengan garis miring biasa.
        let folder = dir.display().to_string().replace('/', "\\");
        browser.call("Browser.setDownloadBehavior", json!({ "behavior": "allowAndName", "downloadPath": folder, "eventsEnabled": true })).map_err(pause)?;
        let saved = self.fetch(&mut browser, dir);
        let _ = browser.call("Browser.setDownloadBehavior", json!({ "behavior": "default" }));
        saved
    }

    fn fetch(&mut self, browser: &mut Cdp, dir: &Path) -> Result<PathBuf, Trouble> {
        let at = place(&self.until("tile()", 15, "Kartu video")?);
        self.mouse("mouseMoved", at)?;
        self.rest(700)?;
        self.press("download()", "Tombol unduh")?;
        let end = Instant::now() + Duration::from_secs(120);
        let mut begun = false;
        while Instant::now() < end {
            if let Some(event) = browser.wait("Browser.downloadProgress", Duration::from_millis(900), self.stop).map_err(|_| Trouble::Stop)? {
                begun = true;
                match (event["state"].as_str(), event["guid"].as_str()) {
                    (Some("completed"), Some(guid)) => return Ok(dir.join(guid)),
                    (Some("canceled"), _) => return Err(pause("Unduhan dari Flow dibatalkan. Videonya tetap ada di Flow.".into())),
                    _ => continue,
                }
            }
            // Menu titik tiga, lalu Download, lalu 720p. Kartu yang lebar langsung mengunduh.
            if !begun {
                if let Some(at) = self.eval("choice()").ok().as_ref().and_then(point) {
                    self.click(at)?;
                }
            }
        }
        Err(pause("Unduhan dari Flow tidak selesai. Videonya tetap ada di Flow.".into()))
    }

    /// Gambar halaman, untuk mencari penyebab kegagalan.
    pub fn shot(&mut self) -> Option<Vec<u8>> {
        use base64::Engine;
        let shot = self.page.call("Page.captureScreenshot", json!({ "format": "jpeg", "quality": 70 })).ok()?;
        base64::engine::general_purpose::STANDARD.decode(shot["data"].as_str()?).ok()
    }
}

fn point(value: &Value) -> Option<Point> {
    Some((value["x"].as_f64()?, value["y"].as_f64()?))
}

fn place(value: &Value) -> Point {
    point(value).unwrap_or_default()
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
