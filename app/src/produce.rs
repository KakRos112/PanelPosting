//! Tab Produksi: dari produk Rupa Studio menjadi video siap posting. Satu produk selesai dulu, baru produk berikutnya:
//! gambar dan prompt di Rupa Studio, video di Google Flow, lalu suaranya diganti lagu dengan FFmpeg.
//! Tidak memegang `App.working`, jadi posting terjadwal tetap berjalan. Video tidak pernah diterbitkan dari sini.

use crate::flow::{self, Balance, Flow, Trouble};
use crate::{adb, chrome, cover, log, rupa, sheet, window, App, Shared};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// Setelan yang disalin dari satu hasil Rupa Studio: wajah, gaya, latar, dan isian formulirnya.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub duration: u32,
    fields: BTreeMap<String, String>,
    images: Vec<String>,
}

/// Akun pertama memakai folder profil yang sudah ada sebelum akun Flow bisa lebih dari satu.
const FIRST: &str = "utama";

/// Akun Google Flow. Loginnya di folder Chrome masing-masing, tidak dicatat di sini.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct FlowAccount {
    pub id: String,
    pub name: String,
    /// Sisa kredit saat terakhir dicek; kosong bila belum pernah
    credits: Option<u32>,
    /// Keterangan reset kredit, dengan kata-kata Flow
    reset: String,
    /// Kapan terakhir dicek, milidetik
    checked: u64,
}

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    #[default]
    Draft,
    Queued,
    Image,
    /// Gambarnya menunggu persetujuan pengguna
    Review,
    Flow,
    Music,
    Done,
    Failed,
    /// Pembuatan di Flow sudah diklik, tetapi hasilnya tidak jelas
    Check,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Item {
    pub stage: Stage,
    /// Kosong berarti setelan bawaan
    pub preset: String,
    /// Lokasi MP3; kosong berarti lagu bawaan
    pub music: String,
    /// Akun Flow yang membuat videonya; kosong berarti akun bawaan. Setelah `clicked`, project-nya hanya ada di akun ini.
    pub flow: String,
    /// Urutan masuk antrean
    order: u64,
    /// Setelan yang dipakai membuat gambarnya; durasi videonya mengikuti ini
    used: String,
    job: String,
    approved: bool,
    /// Tombol pembuatan di Flow sudah ditekan. Selama masih benar, tidak pernah ditekan lagi.
    pub clicked: bool,
    project: String,
    /// Lagu yang akhirnya dipasang
    song: String,
    pub out: String,
    pub error: String,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Book {
    pub presets: Vec<Preset>,
    pub preset: String,
    /// Folder MP3
    pub songs: String,
    /// Kosong berarti bergiliran dari folder MP3
    pub music: String,
    /// Subfolder tujuan; kosong berarti tanggal hari ini
    pub target: String,
    pub review: bool,
    /// Jendela Flow disembunyikan selama bekerja
    pub hidden: bool,
    /// Pindah ke akun Flow lain bila kreditnya kurang
    pub switch: bool,
    /// Folder Rupa Studio; kosong berarti tempat biasanya
    studio: String,
    pub flows: Vec<FlowAccount>,
    /// Akun Flow bawaan
    pub flow: String,
    pub items: BTreeMap<String, Item>,
}

impl Default for Book {
    fn default() -> Self {
        Book { presets: Vec::new(), preset: String::new(), songs: String::new(), music: String::new(), target: String::new(), review: true, hidden: false, switch: false, studio: String::new(), flows: Vec::new(), flow: String::new(), items: BTreeMap::new() }
    }
}

impl Book {
    /// Selalu ada satu akun Flow, dan bawaannya selalu akun yang ada.
    fn settle_flows(&mut self) {
        if self.flows.is_empty() {
            self.flows.push(FlowAccount { id: FIRST.into(), name: "Akun utama".into(), ..Default::default() });
        }
        if !self.flows.iter().any(|f| f.id == self.flow) {
            self.flow = self.flows[0].id.clone();
        }
        // Video dari sebelum ada pilihan akun dibuat di akun pertama.
        for item in self.items.values_mut().filter(|i| i.clicked && i.flow.is_empty()) {
            item.flow = FIRST.into();
        }
    }

    fn flow_of(&self, item: &Item) -> Result<FlowAccount> {
        let id = if item.flow.is_empty() { &self.flow } else { &item.flow };
        self.flows.iter().find(|f| &f.id == id).cloned().ok_or_else(|| "Akun Flow-nya sudah dihapus. Pilih akun lain.".into())
    }
}

/// Selama ini, akun yang kreditnya terbaca kurang dicoba paling akhir.
const RECENT: u64 = 60 * 60 * 1000;

impl Book {
    /// Akun yang boleh dicoba untuk satu video, berurutan: pilihannya sendiri, yang kreditnya diketahui cukup,
    /// yang belum jelas, lalu yang baru saja terbaca kurang. Semuanya tetap dicek di Flow sebelum dipakai.
    fn line_up(&self, item: &Item, cost: u32, now: u64) -> Result<Vec<FlowAccount>> {
        let own = self.flow_of(item)?;
        if !self.switch || item.clicked {
            return Ok(vec![own]);
        }
        let mut list = self.flows.clone();
        list.sort_by_key(|f| match f.credits {
            Some(left) if left < cost && now.saturating_sub(f.checked) < RECENT => 3,
            _ if f.id == own.id => 0,
            Some(left) if left >= cost => 1,
            _ => 2,
        });
        Ok(list)
    }
}

impl Item {
    /// Videonya sudah dibayar dan belum diambil, jadi akunnya tidak boleh berganti.
    fn bound(&self) -> bool {
        self.clicked && self.stage != Stage::Done
    }
}

/// Yang sedang dikerjakan, untuk bilah di tab Produksi.
#[derive(Serialize, Clone, Default)]
pub struct Now {
    pub running: bool,
    item: String,
    text: String,
    /// Akun Flow yang terakhir dipakai
    account: String,
    /// Alasan antrean ditahan
    halt: String,
    /// Peringatan di jendela Flow sedang terpasang tetapi ditutup pengguna
    unlocked: bool,
    flow: bool,
}

pub struct Studio {
    dir: PathBuf,
    book: Mutex<Book>,
    now: Mutex<Now>,
    stop: AtomicBool,
    cover: Mutex<Option<Arc<cover::Pane>>>,
    lengths: Mutex<BTreeMap<String, f64>>,
    /// Dipegang selama Flow dipakai, supaya cek kredit dan antrean tidak berebut Chrome yang sama
    flow_busy: Mutex<()>,
    /// Pengguna meminta jendela Flow ditampilkan
    shown: AtomicBool,
}

type Result<T> = std::result::Result<T, String>;

impl Studio {
    pub fn open(dir: &Path) -> Self {
        let dir = dir.join("produksi");
        let mut book: Book = std::fs::read(dir.join("produksi.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // Aplikasi tertutup di tengah jalan: tunggu pengguna melanjutkan.
        for item in book.items.values_mut().filter(|i| matches!(i.stage, Stage::Image | Stage::Flow | Stage::Music)) {
            item.stage = Stage::Queued;
        }
        book.settle_flows();
        Studio { dir, book: Mutex::new(book), now: Default::default(), stop: AtomicBool::new(false), cover: Default::default(), lengths: Default::default(), flow_busy: Default::default(), shown: AtomicBool::new(false) }
    }

    pub fn book(&self) -> Book {
        self.book.lock().unwrap().clone()
    }

    fn change<T>(&self, edit: impl FnOnce(&mut Book) -> Result<T>) -> Result<T> {
        let mut book = self.book.lock().unwrap();
        // Perubahan yang tidak tersimpan ke disk tidak boleh dianggap berlaku.
        let mut next = book.clone();
        let done = edit(&mut next)?;
        let bytes = serde_json::to_vec_pretty(&next).map_err(|e| e.to_string())?;
        let (path, temp) = (self.dir.join("produksi.json"), self.dir.join("produksi.tmp"));
        std::fs::create_dir_all(&self.dir)
            .and_then(|_| std::fs::write(&temp, bytes))
            .and_then(|_| std::fs::rename(&temp, &path))
            .map_err(|e| format!("Data produksi tidak tersimpan: {e}"))?;
        *book = next;
        Ok(done)
    }

    fn item(&self, id: &str, edit: impl FnOnce(&mut Item)) -> Result<()> {
        self.change(|b| {
            edit(b.items.entry(id.into()).or_default());
            Ok(())
        })
    }

    fn get(&self, id: &str) -> Item {
        self.book.lock().unwrap().items.get(id).cloned().unwrap_or_default()
    }

    /// Pegang Flow bila sedang tidak dipakai.
    fn take_flow(&self) -> Option<MutexGuard<'_, ()>> {
        match self.flow_busy.try_lock() {
            Ok(guard) => Some(guard),
            Err(TryLockError::Poisoned(guard)) => Some(guard.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }

    fn note_credits(&self, account: &str, found: &Balance) -> Result<()> {
        self.change(|b| {
            if let Some(flow) = b.flows.iter_mut().find(|f| f.id == account) {
                (flow.credits, flow.reset, flow.checked) = (Some(found.left), found.reset.clone(), log::now());
            }
            Ok(())
        })
    }

    fn work(&self, id: &str) -> PathBuf {
        self.dir.join("kerja").join(id)
    }

    fn snapshot(&self) -> Value {
        let mut now = self.now.lock().unwrap().clone();
        now.unlocked = self.cover.lock().unwrap().as_ref().is_some_and(|c| c.is_open());
        json!({ "book": self.book(), "now": now })
    }

    /// Durasi MP3, diingat supaya folder yang sama tidak diperiksa berulang.
    fn length(&self, path: &Path) -> Result<f64> {
        let key = format!("{}|{}", path.display(), crate::modified(path));
        if let Some(known) = self.lengths.lock().unwrap().get(&key) {
            return Ok(*known);
        }
        let seconds = probe(path)?;
        self.lengths.lock().unwrap().insert(key, seconds);
        Ok(seconds)
    }

    fn songs(&self, folder: &str) -> Vec<(PathBuf, f64)> {
        let mut list: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp3"))).collect();
        list.sort();
        list.into_iter().map(|p| { let time = self.length(&p).unwrap_or(0.0); (p, time) }).collect()
    }

    /// Lagu untuk satu produk: pilihannya sendiri, lalu lagu bawaan, lalu bergiliran dari yang paling jarang dipakai.
    fn song(&self, book: &Book, item: &Item, seconds: u32) -> Result<PathBuf> {
        let chosen = [&item.music, &book.music].into_iter().find(|m| !m.is_empty());
        if let Some(path) = chosen.map(PathBuf::from) {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if !path.is_file() {
                return Err(format!("Lagu {name} tidak ditemukan."));
            }
            let time = self.length(&path)?;
            return if fits(time, seconds) { Ok(path) } else { Err(format!("Lagu {name} hanya {time:.1} detik, videonya {seconds} detik.")) };
        }
        let used = |path: &Path| book.items.values().filter(|i| Path::new(&i.song) == path).count();
        // Yang durasinya paling dekat dengan video didahulukan, supaya lagunya tidak terpotong.
        let fitting: Vec<_> = self.songs(&book.songs).into_iter().filter(|(_, t)| fits(*t, seconds)).collect();
        let exact: Vec<_> = fitting.iter().filter(|(_, t)| *t <= f64::from(seconds) + 1.0).cloned().collect();
        let list = if exact.is_empty() { fitting } else { exact };
        list.into_iter().map(|(p, _)| p).min_by_key(|p| used(p)).ok_or_else(|| format!("Belum ada MP3 sepanjang {seconds} detik. Pilih folder lagunya di Setelan."))
    }
}

fn fits(time: f64, seconds: u32) -> bool {
    time >= f64::from(seconds) - 0.3
}

fn preset<'a>(book: &'a Book, item: &Item) -> Result<&'a Preset> {
    // Setelah gambarnya jadi, durasinya mengikuti setelan yang dipakai saat itu.
    let id = [&item.used, &item.preset, &book.preset].into_iter().find(|i| !i.is_empty()).ok_or("Pilih setelan gambar dulu.")?;
    book.presets.iter().find(|p| &p.id == id).ok_or_else(|| "Setelan gambarnya sudah dihapus. Pilih yang lain.".into())
}

fn announce(handle: &AppHandle) {
    let _ = handle.emit("produce", handle.state::<App>().studio.snapshot());
}

fn tell(handle: &AppHandle, text: &str) {
    let studio = &handle.state::<App>().studio;
    studio.now.lock().unwrap().text = text.into();
    if let Some(pane) = studio.cover.lock().unwrap().as_ref() {
        pane.step(text.into());
    }
    announce(handle);
}

// ---------- FFmpeg ----------
fn tool(name: &str, args: &[&str]) -> std::process::Command {
    let mut command = adb::quiet(Path::new(name));
    command.args(args);
    command
}

fn missing(e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound { "FFmpeg belum terpasang di PC ini.".into() } else { e.to_string() }
}

fn probe(path: &Path) -> Result<f64> {
    let out = tool("ffprobe", &["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]).arg(path).output().map_err(missing)?;
    String::from_utf8_lossy(&out.stdout).trim().parse().map_err(|_| format!("Durasi {} tidak terbaca.", path.display()))
}

/// Buang suara aslinya, pasang lagu, dan jadikan 1080x1920.
fn mix(video: &Path, song: &Path, seconds: f64, out: &Path, stop: &AtomicBool) -> std::result::Result<(), Trouble> {
    let fail = |e: String| Trouble::Fail(format!("Lagu tidak terpasang: {e}"));
    let time = format!("{seconds:.3}");
    let notes = out.with_extension("log");
    let file = std::fs::File::create(&notes).map_err(|e| fail(e.to_string()))?;
    let mut child = tool("ffmpeg", &["-y", "-v", "error", "-i"])
        .arg(video)
        .arg("-i")
        .arg(song)
        .args(["-map", "0:v:0", "-map", "1:a:0", "-vf", "scale=1080:1920:flags=lanczos,fps=30", "-t", &time, "-c:v", "libx264", "-preset", "medium", "-crf", "21", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "192k", "-ar", "48000", "-movflags", "+faststart", "-f", "mp4"])
        .arg(out)
        .stdout(std::process::Stdio::null())
        .stderr(file)
        .spawn()
        .map_err(|e| fail(missing(e)))?;
    loop {
        if let Some(status) = child.try_wait().map_err(|e| fail(e.to_string()))? {
            if status.success() {
                break;
            }
            let text = std::fs::read_to_string(&notes).unwrap_or_default();
            return Err(fail(text.lines().last().unwrap_or("FFmpeg gagal.").chars().take(200).collect()));
        }
        if stop.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Trouble::Stop);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let made = probe(out).map_err(fail)?;
    if (made - seconds).abs() > 0.5 { Err(fail(format!("hasilnya {made:.1} detik, seharusnya {seconds:.1} detik."))) } else { Ok(()) }
}

/// `P007.mp4`, lalu `P007-2.mp4`, supaya tidak ada video yang tertimpa di folder mana pun.
fn free_name(taken: &[String], code: &str) -> String {
    (1..).map(|n| if n == 1 { format!("{code}.mp4") } else { format!("{code}-{n}.mp4") }).find(|name| !taken.iter().any(|t| t.eq_ignore_ascii_case(name))).unwrap_or_default()
}

// ---------- Antrean ----------
/// Kerjakan antrean sampai habis, dihentikan, atau ada masalah yang akan menimpa produk berikutnya juga.
fn work(handle: AppHandle) {
    let app = handle.state::<App>();
    let studio = &app.studio;
    let mut failed = 0;
    let mut account = String::new();
    let halt = loop {
        if studio.stop.load(Ordering::SeqCst) {
            break "Dihentikan.".to_string();
        }
        let next = {
            // Diperiksa sambil memegang kuncinya, supaya persetujuan yang masuk tepat saat antrean habis tidak terlewat.
            let book = studio.book.lock().unwrap();
            let next = book.items.iter().filter(|(_, i)| i.stage == Stage::Queued).min_by_key(|(_, i)| i.order).map(|(id, _)| id.clone());
            if next.is_none() {
                *studio.now.lock().unwrap() = Now::default();
            }
            next
        };
        let Some(id) = next else {
            announce(&handle);
            return;
        };
        *studio.now.lock().unwrap() = Now { running: true, item: id.clone(), ..Default::default() };
        let done = make(&handle, &id);
        let used = studio.now.lock().unwrap().account.clone();
        if !used.is_empty() {
            account = used;
        }
        *studio.cover.lock().unwrap() = None;
        let set = |stage: Stage, error: &str| studio.item(&id, |i| (i.stage, i.error) = (stage, error.into()));
        let (saved, halt) = match done {
            Ok(()) => {
                failed = 0;
                (Ok(()), None)
            }
            Err(Trouble::Fail(text)) => {
                failed += 1;
                let halt = (failed >= 2).then(|| format!("Dua produk berturut-turut gagal. {text}"));
                (set(Stage::Failed, &text), halt)
            }
            Err(Trouble::Check(text)) => {
                failed += 1;
                let halt = (failed >= 2).then(|| format!("Dua produk berturut-turut bermasalah. {text}"));
                (set(Stage::Check, &text), halt)
            }
            Err(Trouble::Pause(text) | Trouble::Short(text) | Trouble::Login(text)) => (set(Stage::Queued, ""), Some(text)),
            Err(Trouble::Stop) => (set(Stage::Queued, ""), Some("Dihentikan.".into())),
        };
        announce(&handle);
        if let Some(text) = saved.err().or(halt) {
            break text;
        }
    };
    *studio.now.lock().unwrap() = Now { halt, account, ..Default::default() };
    announce(&handle);
}

fn pause(text: String) -> Trouble {
    Trouble::Pause(text)
}

fn rest(stop: &AtomicBool, time: u64) -> std::result::Result<(), Trouble> {
    for _ in 0..time / 100 {
        if stop.load(Ordering::SeqCst) {
            return Err(Trouble::Stop);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// Lanjutkan satu produk dari tahap terakhirnya.
fn make(handle: &AppHandle, id: &str) -> std::result::Result<(), Trouble> {
    let app = handle.state::<App>();
    let studio = &app.studio;
    let port = rupa::port();
    let product = product(port, id)?;
    let code = product["code"].as_str().unwrap_or("").to_string();
    let book = studio.book();
    let set = preset(&book, &studio.get(id)).map_err(Trouble::Fail)?.clone();
    // Diperiksa sebelum ada kredit yang terpakai.
    let song = studio.song(&book, &studio.get(id), set.duration).map_err(Trouble::Fail)?;
    let dir = studio.work(id);
    std::fs::create_dir_all(&dir).map_err(|e| pause(format!("Folder kerja tidak bisa dibuat: {e}")))?;
    let raw = dir.join("flow.mp4");
    let fetched = studio.get(id).clicked && raw.is_file();

    if !fetched {
        if !studio.get(id).clicked {
            studio.item(id, |i| i.stage = Stage::Image).map_err(pause)?;
            draw(handle, port, id, &product, &set, &dir)?;
            if book.review && !studio.get(id).approved {
                return studio.item(id, |i| i.stage = Stage::Review).map_err(pause);
            }
        }
        studio.item(id, |i| i.stage = Stage::Flow).map_err(pause)?;
        film_anywhere(handle, id, &code, &product, set.duration, &dir, &raw)?;
    }

    studio.item(id, |i| i.stage = Stage::Music).map_err(pause)?;
    tell(handle, "Mengganti suara dengan lagu");
    let seconds = probe(&raw).map_err(Trouble::Fail)?.min(f64::from(set.duration));
    let ready = dir.join("jadi.tmp");
    mix(&raw, &song, seconds, &ready, &studio.stop)?;
    let out = deliver(&app, port, &book, &code, &ready)?;
    studio
        .item(id, |i| {
            (i.stage, i.error) = (Stage::Done, String::new());
            (i.out, i.song) = (out.display().to_string(), song.display().to_string());
        })
        .map_err(pause)?;
    // Videonya sudah aman; caption yang gagal bisa dibuat belakangan di Rupa Studio.
    if product["caption"].as_str().unwrap_or("").trim().is_empty() {
        tell(handle, "Menulis caption");
        let whole = ["affiliate", "tag"].iter().all(|k| !product[k].as_str().unwrap_or("").is_empty());
        let format = if whole { "affiliate" } else { "hashtags" };
        if let Err(e) = rupa::post(port, &format!("/api/shopee/products/{id}/caption"), "application/json", json!({ "format": format }).to_string().as_bytes()) {
            studio.item(id, |i| i.error = format!("Video jadi, tetapi captionnya belum: {e}")).map_err(pause)?;
        }
    }
    let _ = handle.emit("produced", &out);
    Ok(())
}

fn product(port: u16, id: &str) -> std::result::Result<Value, Trouble> {
    let list = rupa::get(port, "/api/shopee/products").map_err(pause)?;
    list.as_array().into_iter().flatten().find(|p| p["id"] == id).cloned().ok_or_else(|| Trouble::Fail("Produknya sudah tidak ada di Rupa Studio.".into()))
}

/// Gambar dan prompt dari Rupa Studio, disimpan ke `gambar.png` dan `prompt.txt`.
fn draw(handle: &AppHandle, port: u16, id: &str, product: &Value, set: &Preset, dir: &Path) -> std::result::Result<(), Trouble> {
    let studio = &handle.state::<App>().studio;
    let (image, text) = (dir.join("gambar.png"), dir.join("prompt.txt"));
    if studio.get(id).job.is_empty() {
        let mut form = Vec::new();
        for i in 0..product["count"].as_u64().unwrap_or(0).min(5) {
            form.push(rupa::bytes(port, &format!("/api/shopee/{id}/{i}")).map_err(|e| if e == rupa::OFF { pause(e) } else { Trouble::Fail(format!("Foto produk tidak terbaca: {e}")) })?);
        }
        let job = loop {
            let mut body = rupa::Form::new();
            for (name, value) in &set.fields {
                body.text(name, value);
            }
            body.text("productTitle", product["title"].as_str().unwrap_or(""));
            body.text("shopeeId", id);
            for name in &set.images {
                let file = studio.dir.join("setelan").join(&set.id).join(format!("{name}.png"));
                body.image(name, &std::fs::read(&file).map_err(|_| Trouble::Fail(format!("Gambar {name} di setelan {} hilang.", set.name)))?);
            }
            for photo in &form {
                body.image("product", photo);
            }
            match body.post(port, "/api/new").map_err(|e| if e == rupa::OFF { pause(e) } else { Trouble::Fail(format!("Rupa Studio menolak: {e}")) })? {
                Some(reply) => break reply["id"].as_str().unwrap_or("").to_string(),
                None => {
                    tell(handle, "Menunggu Rupa Studio selesai dengan pekerjaan lain");
                    rest(&studio.stop, 4000)?;
                }
            }
        };
        studio.item(id, |i| (i.job, i.used, i.approved) = (job, set.id.clone(), false)).map_err(pause)?;
    }
    let job = studio.get(id).job;
    let forget = || studio.item(id, |i| (i.job, i.used) = Default::default()).map_err(pause);
    let mut asked = false;
    loop {
        let now = rupa::get(port, &format!("/api/job/{job}")).map_err(pause)?;
        if now.is_null() {
            forget()?;
            return Err(Trouble::Fail("Hasil gambarnya sudah dihapus dari Rupa Studio. Jalankan lagi untuk membuat yang baru.".into()));
        }
        if now["busy"] == json!(true) {
            let stage = now["stage"].as_str().filter(|s| !s.is_empty()).unwrap_or("Membuat gambar");
            tell(handle, stage);
            if let Err(stop) = rest(&studio.stop, 1500) {
                let _ = rupa::post(port, &format!("/api/{job}/cancel/0"), "application/json", b"{}");
                return Err(stop);
            }
            continue;
        }
        let item = &now["items"][0];
        let prompt = item["prompt"].as_str().unwrap_or("");
        let error = now["error"].as_str().unwrap_or("");
        if let (Some(url), false) = (item["url"].as_str(), prompt.is_empty()) {
            let bytes = rupa::bytes(port, url).map_err(pause)?;
            return std::fs::write(&image, bytes).and_then(|_| std::fs::write(&text, prompt)).map_err(|e| pause(format!("Gambar tidak tersimpan: {e}")));
        }
        // Gambarnya sudah ada tetapi promptnya belum: cukup minta promptnya, sekali.
        if item["url"].is_string() && !asked {
            asked = rupa::post(port, &format!("/api/{job}/flow/0"), "application/json", b"{}").map_err(pause)?.is_some();
            rest(&studio.stop, 1500)?;
            continue;
        }
        if !item["url"].is_string() {
            forget()?;
        }
        return Err(studio_trouble(if error.is_empty() { "Rupa Studio tidak menghasilkan gambar." } else { error }));
    }
}

/// Kuota atau login Codex akan menggagalkan produk berikutnya juga.
fn studio_trouble(error: &str) -> Trouble {
    let low = error.to_lowercase();
    let same = ["kuota", "quota", "limit", "login", "codex", "offline", "koneksi", "jaringan"].iter().any(|w| low.contains(w));
    if same { pause(format!("Rupa Studio: {error}")) } else { Trouble::Fail(format!("Gambar gagal: {error}")) }
}

/// Buat videonya di akun pilihannya. Bila diizinkan, akun yang kreditnya kurang diganti akun lain yang cukup.
fn film_anywhere(handle: &AppHandle, id: &str, code: &str, product: &Value, seconds: u32, dir: &Path, raw: &Path) -> std::result::Result<(), Trouble> {
    let studio = &handle.state::<App>().studio;
    let item = studio.get(id);
    let cost = seconds * flow::PRICE;
    let book = studio.book();
    let own = book.flow_of(&item).map_err(Trouble::Fail)?;
    let line = book.line_up(&item, cost, log::now()).map_err(Trouble::Fail)?;
    let mut skipped = Vec::new();
    let mut done = Ok(());
    for account in &line {
        // Akun cadangan bisa dihapus selagi akun sebelumnya dicoba.
        if !studio.book().flows.iter().any(|f| f.id == account.id) {
            continue;
        }
        let spare = account.id != own.id;
        done = film(handle, id, code, product, seconds, dir, raw, account, spare);
        match &done {
            Err(Trouble::Short(_)) => {
                let left = studio.book().flows.iter().find(|f| f.id == account.id).and_then(|f| f.credits).unwrap_or(0);
                skipped.push(format!("{} {left} kredit", account.name));
            }
            Err(Trouble::Login(_)) if spare => skipped.push(format!("{} belum login", account.name)),
            _ => break,
        }
    }
    if done.is_err() && !studio.get(id).clicked {
        // Belum dibayar di mana pun, jadi pilihan akunnya dikembalikan.
        studio.item(id, |i| i.flow = own.id.clone()).map_err(pause)?;
    }
    match done {
        Err(Trouble::Short(_) | Trouble::Login(_)) if skipped.len() > 1 && skipped.len() == line.len() => {
            Err(pause(format!("Tidak ada akun Flow yang siap untuk video {cost} kredit: {}. Belum ada yang terpotong. Isi atau login salah satunya, lalu Lanjutkan.", skipped.join(", "))))
        }
        other => other,
    }
}

/// Video dari Flow, disimpan ke `raw`. Jendelanya ditutup lapisan peringatan selama tahap ini.
/// `spare`: akun cadangan, yang dilewati saja bila belum login.
#[allow(clippy::too_many_arguments)]
fn film(handle: &AppHandle, id: &str, code: &str, product: &Value, seconds: u32, dir: &Path, raw: &Path, account: &FlowAccount, spare: bool) -> std::result::Result<(), Trouble> {
    let app = handle.state::<App>();
    let studio = &app.studio;
    tell(handle, &if spare { format!("Pindah ke akun Flow {}", account.name) } else { "Membuka Google Flow".into() });
    let book = studio.book();
    let hidden = book.hidden;
    // Dicatat sebelum bekerja, supaya mengganti akun bawaan tidak memindahkan video yang sudah dibayar.
    studio.item(id, |i| i.flow = account.id.clone()).map_err(pause)?;
    studio.now.lock().unwrap().account = account.id.clone();
    let _held = loop {
        if let Some(held) = studio.take_flow() {
            break held;
        }
        tell(handle, "Menunggu cek kredit selesai");
        rest(&studio.stop, 500)?;
    };
    let profile = profile(&app, &account.id);
    chrome::hush_downloads(&profile);
    let port = chrome::open(&profile, if hidden { &[window::AWAY] } else { &[] }).map_err(pause)?;
    window::place(port, hidden).map_err(pause)?;
    let owner = handle.clone();
    let title: String = product["title"].as_str().unwrap_or("").chars().take(60).collect();
    let cover = cover::Cover::shield(port, format!("Google Flow {}  ·  {code}  ·  {title}", account.name), move || owner.state::<App>().studio.stop.store(true, Ordering::SeqCst)).ok();
    *studio.cover.lock().unwrap() = cover.as_ref().map(|c| c.pane.clone());
    studio.now.lock().unwrap().flow = cover.is_some();
    let mut flow = Flow::open(port, &flow::home(), &studio.stop)?;
    let paid = studio.get(id).clicked;
    let done = shoot(handle, &mut flow, id, code, seconds, dir, raw);
    if !matches!(done, Ok(()) | Err(Trouble::Stop)) {
        if let Some(shot) = flow.shot() {
            let _ = std::fs::write(dir.join("gagal.jpg"), shot);
        }
    }
    if flow.needs_user && !spare {
        let _ = window::place(port, false);
    }
    // Lewat tab lain, supaya project yang mungkin perlu dilihat pengguna tetap terbuka.
    if !paid && studio.get(id).clicked && done != Err(Trouble::Stop) {
        tell(handle, "Mengecek sisa kredit");
        if let Ok(found) = flow::peek(port, &flow::home(), &studio.stop) {
            let _ = studio.note_credits(&account.id, &found);
        }
    }
    studio.now.lock().unwrap().flow = false;
    *studio.cover.lock().unwrap() = None;
    match done {
        Err(Trouble::Pause(text)) if book.flows.len() > 1 => Err(Trouble::Pause(format!("{}: {text}", account.name))),
        Err(Trouble::Short(text)) if book.flows.len() > 1 => Err(Trouble::Short(format!("{}: {text}", account.name))),
        Err(Trouble::Login(text)) if book.flows.len() > 1 => Err(Trouble::Login(format!("{}: {text}", account.name))),
        other => other,
    }
}

fn enough(found: &Balance, cost: u32) -> std::result::Result<(), Trouble> {
    if found.left >= cost {
        return Ok(());
    }
    let reset = if found.reset.is_empty() { String::new() } else { format!(" {}.", found.reset) };
    Err(Trouble::Short(format!("Kredit Flow tinggal {}, videonya butuh {cost}. Belum ada yang terpotong.{reset} Pilih akun lain atau tunggu kreditnya terisi, lalu Lanjutkan.", found.left)))
}

fn shoot(handle: &AppHandle, flow: &mut Flow, id: &str, code: &str, seconds: u32, dir: &Path, raw: &Path) -> std::result::Result<(), Trouble> {
    let studio = &handle.state::<App>().studio;
    flow.enter()?;
    let before = studio.get(id);
    if before.clicked {
        tell(handle, "Kembali ke project di Flow");
        flow.resume(&before.project)?;
    } else {
        tell(handle, "Mengecek kredit Flow");
        // Angka yang tidak terbaca tidak menahan antrean: Flow sendiri menolak bila kreditnya kurang.
        match flow.balance() {
            Ok(found) => {
                studio.note_credits(&before.flow, &found).map_err(pause)?;
                enough(&found, seconds * flow::PRICE)?;
            }
            Err(Trouble::Stop) => return Err(Trouble::Stop),
            Err(_) => {}
        }
        tell(handle, "Menyiapkan video di Flow");
        let prompt = std::fs::read_to_string(dir.join("prompt.txt")).map_err(|e| Trouble::Fail(format!("Prompt tidak terbaca: {e}")))?;
        // Nama unik supaya tidak tertukar dengan gambar lain di pustaka Flow.
        let image = dir.join(format!("{code}-{}.png", before.job.chars().take(8).collect::<String>()));
        std::fs::copy(dir.join("gambar.png"), &image).map_err(|e| Trouble::Fail(format!("Gambar tidak terbaca: {e}")))?;
        let project = flow.prepare(&image, &prompt, seconds)?;
        let _ = std::fs::remove_file(raw);
        tell(handle, &format!("Memulai pembuatan, {} kredit", seconds * flow::PRICE));
        flow.generate(&prompt, seconds, || studio.item(id, |i| (i.clicked, i.project) = (true, project)))?;
        let _ = std::fs::remove_file(image);
    }
    tell(handle, "Menunggu video dari Flow");
    flow.watch(|percent| tell(handle, format!("Flow membuat video {percent}").trim_end()))?;
    tell(handle, "Mengunduh video");
    let file = flow.save(&dir.join("unduhan"))?;
    let time = probe(&file).unwrap_or(0.0);
    if time < f64::from(seconds) - 1.0 {
        return Err(Trouble::Check(format!("Video dari Flow {time:.1} detik, seharusnya {seconds} detik.")));
    }
    std::fs::rename(&file, raw).map_err(|e| pause(format!("Unduhan tidak bisa disimpan: {e}")))
}

/// Pindahkan video jadi ke folder Siap Posting. Rupa Studio memasangkannya lewat kode di nama file.
fn deliver(app: &App, port: u16, book: &Book, code: &str, ready: &Path) -> std::result::Result<PathBuf, Trouble> {
    let folder = rupa::get(port, "/api/shopee/videos").map_err(pause)?["folder"].as_str().unwrap_or("").to_string();
    if rupa::key(&folder) != rupa::key(&app.data().folder) {
        return Err(pause(format!("Folder video di Rupa Studio ({folder}) berbeda dengan di panel ({}). Samakan dulu.", app.data().folder)));
    }
    let root = PathBuf::from(folder);
    let taken: Vec<String> = crate::video_files(&root).map_err(pause)?.iter().filter_map(|p| Some(p.file_name()?.to_string_lossy().into_owned())).collect();
    let target = root.join(if book.target.is_empty() { today() } else { book.target.clone() });
    let save = |e: std::io::Error| pause(format!("Video tidak bisa disimpan ke {}: {e}", target.display()));
    std::fs::create_dir_all(&target).map_err(save)?;
    let out = target.join(free_name(&taken, code));
    // Disalin dengan akhiran lain dulu, supaya file yang belum utuh tidak terbaca sebagai video.
    let temp = out.with_extension("tmp");
    std::fs::copy(ready, &temp).map_err(save)?;
    std::fs::rename(&temp, &out).map_err(save)?;
    let _ = std::fs::remove_file(ready);
    // Membaca daftar produk membuat Studio memindai foldernya.
    let _ = rupa::get(port, "/api/shopee/products");
    Ok(out)
}

fn today() -> String {
    sheet::day_name(log::now())
}

fn profile(app: &App, account: &str) -> PathBuf {
    app.dir.join("chrome").join(if account == FIRST { "flow".into() } else { format!("flow-{account}") })
}

// ---------- Perintah untuk tampilan ----------
#[tauri::command(async)]
pub fn produce_state(app: Shared) -> Value {
    app.studio.snapshot()
}

#[tauri::command(async)]
pub fn produce_products() -> Result<Vec<Value>> {
    let list = rupa::get(rupa::port(), "/api/shopee/products")?;
    let keep = |p: &Value| {
        let filled = |k: &str| p[k].as_str().is_some_and(|t| !t.trim().is_empty());
        json!({ "id": p["id"], "code": p["code"], "title": p["title"], "photos": p["count"], "link": filled("affiliate"), "caption": filled("caption"), "videos": p["videos"].as_array().map_or(0, |v| v.iter().filter(|v| v["missing"] != json!(true)).count()) })
    };
    Ok(list.as_array().ok_or("Data Rupa Studio tidak dikenali.")?.iter().map(keep).collect())
}

fn safe(id: &str) -> Result<&str> {
    if !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') { Ok(id) } else { Err("ID tidak dikenal.".into()) }
}

fn data_url(bytes: &[u8]) -> String {
    use base64::Engine;
    let kind = if crate::is_png(bytes) { "png" } else if bytes.starts_with(b"RIFF") { "webp" } else { "jpeg" };
    format!("data:image/{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// Gambar kecil. `kind`: produk, setelan, riwayat (hasil di Studio), atau hasil (gambar utuh yang akan diperiksa).
#[tauri::command(async)]
pub fn produce_image(app: Shared, kind: String, id: String) -> Result<String> {
    let (id, port, studio) = (safe(&id)?, rupa::port(), &app.studio);
    if kind == "hasil" {
        return std::fs::read(studio.work(id).join("gambar.png")).map(|b| data_url(&b)).map_err(|_| "Gambarnya belum ada.".into());
    }
    let small = studio.dir.join("kecil").join(format!("{kind}-{id}.jpg"));
    if let Ok(bytes) = std::fs::read(&small) {
        return Ok(data_url(&bytes));
    }
    let bytes = match kind.as_str() {
        "produk" => rupa::bytes(port, &format!("/api/shopee/{id}/0"))?,
        "riwayat" => rupa::bytes(port, &format!("/media/{id}/result-0.png"))?,
        "setelan" => std::fs::read(studio.dir.join("setelan").join(id).join("contoh.png")).map_err(|e| e.to_string())?,
        _ => return Err("Gambar tidak dikenal.".into()),
    };
    std::fs::create_dir_all(studio.dir.join("kecil")).map_err(|e| e.to_string())?;
    let source = small.with_extension(format!("{}.src", uuid::Uuid::new_v4()));
    std::fs::write(&source, &bytes).map_err(|e| e.to_string())?;
    let made = tool("ffmpeg", &["-y", "-v", "error", "-i"]).arg(&source).args(["-vf", "scale=-2:320", "-frames:v", "1"]).arg(&small).output();
    let _ = std::fs::remove_file(&source);
    match made {
        Ok(out) if out.status.success() => std::fs::read(&small).map(|b| data_url(&b)).map_err(|e| e.to_string()),
        _ => Ok(data_url(&bytes)),
    }
}

/// Hasil di Rupa Studio yang bisa dijadikan setelan: 9:16 dan bukan hasil edit.
#[tauri::command(async)]
pub fn produce_history() -> Result<Vec<Value>> {
    let status = rupa::get(rupa::port(), "/api/status")?;
    Ok(status["history"].as_array().into_iter().flatten().filter(|j| j["ratio"] == "9:16" && j["edit"] != json!(true) && j["thumb"].is_string()).cloned().collect())
}

/// Isian formulir Studio dari satu hasil lama. Produk dan catatannya milik produk lama, kecuali catatan yang ditulis pengguna.
fn recipe(job: &Value) -> Result<(u32, BTreeMap<String, String>, Vec<String>)> {
    if job["ratio"] != "9:16" || job["edit"].is_object() {
        return Err("Pilih hasil 9:16 yang bukan hasil edit.".into());
    }
    let duration = job["duration"].as_u64().filter(|d| *d == 8 || (10..=15).contains(d)).ok_or("Durasi hasil ini tidak dikenal.")? as u32;
    let pose = job["pose"].is_object();
    let motion = job["product"]["motion"].as_str().unwrap_or("combined");
    if (motion == "clone") != pose {
        return Err("Gaya pose hasil ini tidak lengkap. Pilih hasil lain.".into());
    }
    let text = |v: &Value| match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    let mut fields = BTreeMap::new();
    let mut put = |name: &str, value: String| {
        if !value.is_empty() {
            fields.insert(name.to_string(), value);
        }
    };
    put("shot", text(&job["framing"]["shot"]));
    put("headroom", text(&job["framing"]["headroom"]));
    put("category", text(&job["product"]["category"]));
    put("motion", motion.into());
    put("useContext", text(&job["product"]["enabled"]));
    if pose {
        put("poseId", text(&job["pose"]["id"]));
        put("poseMode", text(&job["pose"]["mode"]));
    }
    for name in ["strictFace", "maskProducts", "maskPose"] {
        put(name, text(&job["identity"][name]));
    }
    for name in ["place", "light", "notes"] {
        put(name, text(&job[name]));
    }
    for (name, value) in [("ratio", "9:16"), ("count", "1"), ("auto", "true")] {
        put(name, value.into());
    }
    put("duration", duration.to_string());
    let images = [("face", true), ("ref", job["ref"] == json!(true)), ("location", job["location"] == json!(true))];
    Ok((duration, fields, images.into_iter().filter(|(_, on)| *on).map(|(n, _)| n.to_string()).collect()))
}

#[tauri::command(async)]
pub fn produce_add_preset(app: Shared, job: String, name: String) -> Result<Value> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Isi nama setelannya.".into());
    }
    let found = rupa::get(rupa::port(), &format!("/api/job/{}", safe(&job)?))?;
    let (duration, fields, images) = recipe(&found)?;
    let result = PathBuf::from(found["items"][0]["localPath"].as_str().ok_or("Hasil gambarnya tidak ditemukan.")?);
    let from = result.parent().ok_or("Folder hasilnya tidak ditemukan.")?;
    let id = uuid::Uuid::new_v4().to_string();
    let to = app.studio.dir.join("setelan").join(&id);
    std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
    let copied = std::fs::copy(&result, to.join("contoh.png")).and_then(|_| images.iter().try_for_each(|n| std::fs::copy(from.join(format!("{n}.png")), to.join(format!("{n}.png"))).map(|_| ())));
    if let Err(e) = copied {
        let _ = std::fs::remove_dir_all(&to);
        return Err(format!("Gambar setelan tidak bisa disalin: {e}"));
    }
    app.studio.change(|b| {
        if b.preset.is_empty() {
            b.preset = id.clone();
        }
        b.presets.push(Preset { id, name: name.into(), duration, fields, images });
        Ok(())
    })?;
    Ok(app.studio.snapshot())
}

#[tauri::command(async)]
pub fn produce_delete_preset(app: Shared, id: String) -> Result<Value> {
    app.studio.change(|b| {
        if b.items.values().any(|i| active(&i.stage) && (i.used == id || i.preset == id || (i.preset.is_empty() && b.preset == id))) {
            return Err("Setelan ini masih dipakai produk di antrean.".into());
        }
        b.presets.retain(|p| p.id != id);
        if b.preset == id {
            b.preset = b.presets.first().map(|p| p.id.clone()).unwrap_or_default();
        }
        for item in b.items.values_mut().filter(|i| i.preset == id) {
            item.preset.clear();
        }
        Ok(())
    })?;
    let _ = std::fs::remove_dir_all(app.studio.dir.join("setelan").join(safe(&id)?));
    Ok(app.studio.snapshot())
}

/// Sudah masuk antrean dan belum selesai.
fn active(stage: &Stage) -> bool {
    matches!(stage, Stage::Queued | Stage::Image | Stage::Review | Stage::Flow | Stage::Music | Stage::Check)
}

#[derive(Deserialize)]
pub struct Options {
    preset: String,
    songs: String,
    music: String,
    target: String,
    review: bool,
    hidden: bool,
    switch: bool,
}

#[tauri::command(async)]
pub fn produce_options(app: Shared, options: Options) -> Result<Value> {
    let target = options.target.trim().to_string();
    if target.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) || target.starts_with('.') {
        return Err("Nama folder tujuan tidak boleh memakai tanda khusus.".into());
    }
    let songs = if options.songs.trim().is_empty() { String::new() } else { crate::clean_folder(&options.songs)? };
    let hidden = options.hidden;
    let switched = app.studio.change(|b| {
        let switched = b.hidden != hidden;
        (b.preset, b.songs, b.music, b.target, b.review, b.hidden, b.switch) = (options.preset, songs, options.music, target, options.review, hidden, options.switch);
        Ok(switched)
    })?;
    // Berlaku juga untuk video yang sedang dibuat.
    let now = app.studio.now.lock().unwrap().clone();
    if let Some(port) = chrome::running(&profile(&app, &now.account)).filter(|_| switched && now.flow) {
        window::place(port, hidden)?;
    }
    Ok(app.studio.snapshot())
}

/// MP3 di folder lagu beserta durasinya, dan subfolder tujuan yang sudah ada.
#[tauri::command(async)]
pub fn produce_choices(app: Shared, songs: String) -> Value {
    let list: Vec<Value> = app.studio.songs(&songs).into_iter().map(|(p, time)| json!({ "path": p, "name": p.file_stem().unwrap_or_default().to_string_lossy(), "seconds": time })).collect();
    let mut folders: Vec<String> = std::fs::read_dir(app.data().folder).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    folders.sort();
    json!({ "songs": list, "folders": folders, "today": today() })
}

/// Setelan atau lagu khusus untuk satu produk.
#[tauri::command(async)]
pub fn produce_item(app: Shared, id: String, preset: Option<String>, music: Option<String>, flow: Option<String>) -> Result<Value> {
    app.studio.change(|b| {
        let item = b.items.entry(safe(&id)?.into()).or_default();
        if matches!(item.stage, Stage::Image | Stage::Flow | Stage::Music) {
            return Err("Produk ini sedang dikerjakan.".into());
        }
        if let Some(preset) = preset {
            if item.clicked && active(&item.stage) {
                return Err("Videonya sudah dibuat di Flow, jadi setelannya tidak bisa diganti.".into());
            }
            (item.preset, item.approved) = (preset, false);
            item.job.clear();
            item.used.clear();
            if item.stage == Stage::Review {
                item.stage = Stage::Queued;
            }
        }
        if let Some(music) = music {
            item.music = music;
        }
        if let Some(flow) = flow.filter(|f| *f != item.flow) {
            if item.bound() {
                return Err("Videonya sudah dibuat di akun Flow yang lama, jadi akunnya tidak bisa diganti.".into());
            }
            item.flow = flow;
        }
        Ok(())
    })?;
    Ok(app.studio.snapshot())
}

/// Yang akan terjadi bila produk-produk ini dijalankan. Tidak mengubah apa pun.
#[tauri::command(async)]
pub fn produce_plan(app: Shared, ids: Vec<String>) -> Result<Value> {
    plan(&app.studio, &ids)
}

fn plan(studio: &Studio, ids: &[String]) -> Result<Value> {
    let book = studio.book();
    let (mut credits, mut videos, mut problems) = (0, 0, Vec::new());
    for id in ids {
        let mut item = book.items.get(id).cloned().unwrap_or_default();
        if item.stage == Stage::Done {
            item = fresh(&item);
        }
        match preset(&book, &item).and_then(|p| studio.song(&book, &item, p.duration).map(|_| p.duration)) {
            Ok(seconds) => {
                videos += 1;
                if !item.clicked {
                    credits += seconds * flow::PRICE;
                }
            }
            Err(e) => {
                if !problems.contains(&e) {
                    problems.push(e);
                }
            }
        }
    }
    Ok(json!({ "videos": videos, "credits": credits, "problems": problems, "review": book.review }))
}

/// Mulai dari awal, dengan pilihan setelan dan lagu yang sama.
fn fresh(item: &Item) -> Item {
    Item { preset: item.preset.clone(), music: item.music.clone(), ..Default::default() }
}

#[tauri::command(async)]
pub fn produce_start(handle: AppHandle, app: Shared, ids: Vec<String>, flow: Option<String>, switch: Option<bool>) -> Result<Value> {
    if !ids.is_empty() {
        if flow.as_ref().is_some_and(|f| !app.studio.book().flows.iter().any(|a| a.id == *f)) {
            return Err("Akun Flow-nya sudah dihapus. Pilih akun lain.".into());
        }
        if let Some(problem) = plan(&app.studio, &ids)?["problems"][0].as_str() {
            return Err(problem.into());
        }
        app.studio.change(|b| {
            b.switch = switch.unwrap_or(b.switch);
            let mut order = b.items.values().map(|i| i.order).max().unwrap_or(0);
            for id in &ids {
                let item = b.items.entry(safe(id)?.into()).or_default();
                if active(&item.stage) {
                    continue;
                }
                if item.stage == Stage::Done {
                    *item = fresh(item);
                }
                if let Some(flow) = flow.as_ref().filter(|_| !item.bound()) {
                    item.flow = flow.clone();
                }
                order += 1;
                (item.stage, item.order, item.error) = (Stage::Queued, order, String::new());
            }
            Ok(())
        })?;
    }
    begin(&handle);
    Ok(app.studio.snapshot())
}

/// Jalankan antrean bila belum berjalan.
fn begin(handle: &AppHandle) {
    let studio = &handle.state::<App>().studio;
    let waiting = studio.book.lock().unwrap();
    let queued = waiting.items.values().any(|i| i.stage == Stage::Queued);
    let mut now = studio.now.lock().unwrap();
    if now.running || !queued {
        return;
    }
    *now = Now { running: true, text: "Bersiap".into(), ..Default::default() };
    studio.stop.store(false, Ordering::SeqCst);
    let handle = handle.clone();
    std::thread::spawn(move || {
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(handle.clone())));
        if done.is_err() {
            if let Ok(mut now) = handle.state::<App>().studio.now.lock() {
                *now = Now { halt: "Produksi berhenti karena galat di panel. Tutup lalu buka lagi panelnya.".into(), ..Default::default() };
            }
        }
    });
}

/// Tindakan untuk satu produk.
#[tauri::command(async)]
pub fn produce_act(handle: AppHandle, app: Shared, id: String, action: String) -> Result<Value> {
    let studio = &app.studio;
    studio.change(|b| {
        let item = b.items.get_mut(safe(&id)?).ok_or("Produk ini belum masuk antrean.")?;
        match (action.as_str(), &item.stage) {
            ("approve", Stage::Review) => (item.approved, item.stage) = (true, Stage::Queued),
            ("redraw", Stage::Review) => {
                item.job.clear();
                item.used.clear();
                (item.approved, item.stage) = (false, Stage::Queued);
            }
            // Hanya membuka project yang sama lalu menunggu dan mengunduh, tanpa kredit baru.
            ("resume", Stage::Check) => item.stage = Stage::Queued,
            // Pengguna memastikan videonya memang tidak ada di Flow.
            ("again", Stage::Check) => {
                (item.clicked, item.stage) = (false, Stage::Queued);
                item.project.clear();
            }
            ("remove", Stage::Queued | Stage::Review | Stage::Failed | Stage::Check | Stage::Done) => *item = fresh(item),
            _ => return Err("Keadaan produk ini sudah berubah. Coba lagi.".into()),
        }
        item.error.clear();
        Ok(())
    })?;
    // Yang ditahan karena masalah tetap menunggu tombol Lanjutkan.
    if action != "remove" && studio.now.lock().unwrap().halt.is_empty() {
        begin(&handle);
    }
    announce(&handle);
    Ok(studio.snapshot())
}

#[tauri::command(async)]
pub fn studio_on() -> bool {
    rupa::is_on()
}

/// Nyalakan Rupa Studio di tray. Hasilnya false bila programnya tidak ditemukan dan `folder` perlu dipilih.
#[tauri::command(async)]
pub fn studio_start(app: Shared, folder: Option<String>) -> Result<bool> {
    let saved = app.studio.book().studio;
    let program = match &folder {
        Some(folder) => Some(rupa::program(folder).ok_or("Tidak ada Rupa Studio.exe di folder itu.")?),
        None => rupa::program(&saved).or_else(|| rupa::program("")),
    };
    let Some(program) = program else { return Ok(false) };
    if let Some(folder) = folder {
        app.studio.change(|b| {
            b.studio = folder;
            Ok(())
        })?;
    }
    rupa::start(&program).map(|_| true)
}

/// Buka halaman Rupa Studio di browser bawaan.
#[tauri::command(async)]
pub fn studio_open() -> Result<()> {
    if !rupa::is_on() {
        return Err(rupa::OFF.into());
    }
    crate::explore(Path::new(&format!("http://127.0.0.1:{}/", rupa::port())))
}

/// Buka Shopee di browser bawaan, tempat ekstensi Shopee Analyzer terpasang.
#[tauri::command(async)]
pub fn shopee_open() -> Result<()> {
    crate::explore(Path::new("https://shopee.co.id/"))
}

#[tauri::command(async)]
pub fn produce_stop(app: Shared) {
    app.studio.stop.store(true, Ordering::SeqCst);
}

/// Pasang lagi atau tutup peringatan di jendela Flow.
#[tauri::command(async)]
pub fn produce_lock(app: Shared, on: bool) -> Value {
    if let Some(pane) = app.studio.cover.lock().unwrap().as_ref() {
        pane.open(!on);
    }
    app.studio.snapshot()
}

/// Tambah akun Flow, atau ganti namanya bila `id` diisi.
#[tauri::command(async)]
pub fn produce_save_flow(app: Shared, id: String, name: String) -> Result<Value> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Isi nama akunnya.".into());
    }
    app.studio.change(|b| {
        if b.flows.iter().any(|f| f.id != id && f.name.to_lowercase() == name.to_lowercase()) {
            return Err("Nama ini sudah dipakai akun Flow lain.".into());
        }
        if id.is_empty() {
            b.flows.push(FlowAccount { id: uuid::Uuid::new_v4().to_string(), name, ..Default::default() });
        } else {
            b.flows.iter_mut().find(|f| f.id == id).ok_or("Akun Flow tidak ditemukan.")?.name = name;
        }
        Ok(())
    })?;
    Ok(app.studio.snapshot())
}

/// Cek sisa kredit satu akun. Chrome-nya dibuka tersembunyi bila belum terbuka, lalu ditutup lagi.
#[tauri::command(async)]
pub fn produce_credits(app: Shared, id: String) -> Result<Value> {
    let studio = &app.studio;
    if !studio.book().flows.iter().any(|f| f.id == id) {
        return Err("Akun Flow tidak ditemukan.".into());
    }
    let _held = studio.take_flow().ok_or("Flow sedang dipakai. Sisa kredit dicek sendiri setelah videonya selesai.")?;
    let dir = profile(&app, &id);
    let ours = chrome::running(&dir).is_none();
    studio.shown.store(false, Ordering::SeqCst);
    chrome::hush_downloads(&dir);
    let port = chrome::open(&dir, &[window::AWAY])?;
    let found = if ours { window::place(port, true) } else { Ok(()) }.and_then(|_| flow::peek(port, &flow::home(), &AtomicBool::new(false)));
    // Jendela yang sementara itu diminta pengguna dibiarkan terbuka.
    if ours && !studio.shown.load(Ordering::SeqCst) {
        let _ = chrome::close(&dir);
    }
    studio.note_credits(&id, &found?)?;
    Ok(studio.snapshot())
}

/// Jadikan akun bawaan. `all`: produk yang masih menunggu ikut pindah, kecuali yang videonya sudah dibayar atau sedang dibuat.
#[tauri::command(async)]
pub fn produce_select_flow(app: Shared, id: String, all: bool) -> Result<Value> {
    app.studio.change(|b| b.select_flow(&id, all))?;
    Ok(app.studio.snapshot())
}

impl Book {
    fn select_flow(&mut self, id: &str, all: bool) -> Result<()> {
        if !self.flows.iter().any(|f| f.id == id) {
            return Err("Akun Flow tidak ditemukan.".into());
        }
        let old = std::mem::replace(&mut self.flow, id.into());
        for item in self.items.values_mut().filter(|i| active(&i.stage) && !i.bound() && i.stage != Stage::Flow) {
            if all {
                item.flow = id.into();
            } else if item.flow.is_empty() {
                item.flow = old.clone();
            }
        }
        Ok(())
    }

    fn drop_flow(&mut self, id: &str) -> Result<()> {
        if !self.flows.iter().any(|f| f.id == id) {
            return Err("Akun Flow tidak ditemukan.".into());
        }
        if self.flows.len() < 2 {
            return Err("Harus ada paling sedikit satu akun Flow.".into());
        }
        if self.items.values().any(|i| (active(&i.stage) || i.bound()) && self.flow_of(i).is_ok_and(|f| f.id == id)) {
            return Err("Akun ini masih dipakai produk di antrean. Selesaikan, pindahkan, atau keluarkan dulu.".into());
        }
        self.flows.retain(|f| f.id != id);
        self.settle_flows();
        for item in self.items.values_mut().filter(|i| i.flow == id) {
            item.flow.clear();
        }
        Ok(())
    }
}

/// Hapus akun dari panel beserta loginnya di PC ini. Akun Google dan isinya tidak berubah.
#[tauri::command(async)]
pub fn produce_delete_flow(handle: AppHandle, app: Shared, id: String) -> Result<Value> {
    // Data login baru dihapus setelah akunnya pasti tidak dipakai lagi.
    app.studio.change(|b| b.drop_flow(&id))?;
    let dir = profile(&app, &id);
    let _ = chrome::close(&dir);
    for _ in 0..20 {
        if !dir.exists() || std::fs::remove_dir_all(&dir).is_ok() {
            return Ok(app.studio.snapshot());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let _ = handle.emit("produce", app.studio.snapshot());
    Err(format!("Akunnya sudah dihapus dari daftar, tetapi data loginnya masih tertinggal di {}.", dir.display()))
}

/// Buka jendela Flow satu akun, misalnya untuk login. Tanpa `id`: akun yang terakhir dikerjakan, lalu akun bawaan.
/// Selama antrean berjalan, halamannya tidak dipindah.
#[tauri::command(async)]
pub fn produce_flow(app: Shared, id: Option<String>) -> Result<()> {
    let (book, last) = (app.studio.book(), app.studio.now.lock().unwrap().account.clone());
    let wanted = id.unwrap_or(last);
    let id = book.flows.iter().find(|f| f.id == wanted).map_or(book.flow.clone(), |f| f.id.clone());
    let dir = profile(&app, &id);
    app.studio.shown.store(true, Ordering::SeqCst);
    let home = flow::home();
    let (first, fresh) = (home.as_str(), chrome::running(&dir).is_none());
    chrome::hush_downloads(&dir);
    let port = chrome::open(&dir, if fresh { std::slice::from_ref(&first) } else { &[] })?;
    window::place(port, false)?;
    chrome::tab(port, &["flow.google.com/", "accounts.google.com/"])?.call("Page.bringToFront", json!({})).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job() -> Value {
        json!({ "ratio": "9:16", "duration": 10, "ref": true, "location": false, "place": "Ikuti referensi", "light": "Soft white", "notes": "",
            "framing": { "shot": "full", "headroom": 12 }, "identity": { "strictFace": true, "maskProducts": false, "maskPose": true },
            "product": { "title": "Produk lama", "category": "auto", "motion": "clone", "enabled": true }, "pose": { "id": 3, "mode": "full", "body": "…" } })
    }

    #[test]
    fn a_studio_result_becomes_a_preset_without_its_product() {
        let (duration, fields, images) = recipe(&job()).unwrap();
        assert_eq!((duration, images), (10, vec!["face".to_string(), "ref".into()]));
        let get = |n: &str| fields.get(n).map(String::as_str);
        assert_eq!((get("headroom"), get("poseId"), get("maskProducts"), get("useContext")), (Some("12"), Some("3"), Some("false"), Some("true")));
        assert_eq!((get("count"), get("productTitle"), get("notes")), (Some("1"), None, None));
        let wide = json!({ "ratio": "16:9", "duration": 10 });
        assert!(recipe(&wide).is_err());
    }

    #[test]
    fn names_never_overwrite_a_video() {
        let taken = ["p007.MP4".to_string(), "P007-2.mp4".into(), "P0071.mp4".into()];
        assert_eq!((free_name(&taken, "P007").as_str(), free_name(&taken, "P008").as_str()), ("P007-3.mp4", "P008.mp4"));
    }

    fn studio(name: &str) -> (PathBuf, Studio) {
        let dir = std::env::temp_dir().join(format!("panel-uji-{name}-{}", uuid::Uuid::new_v4()));
        let studio = Studio::open(&dir);
        (dir, studio)
    }

    #[test]
    fn an_interrupted_queue_waits_and_never_forgets_a_paid_video() {
        let (dir, first) = studio("antrean");
        first.item("a", |i| (i.stage, i.clicked, i.project) = (Stage::Flow, true, "p".into())).unwrap();
        first.item("b", |i| i.stage = Stage::Check).unwrap();
        let again = Studio::open(&dir);
        let a = again.get("a");
        assert_eq!((a.stage, a.clicked, a.project.as_str()), (Stage::Queued, true, "p"));
        assert_eq!(again.get("b").stage, Stage::Check);
        assert!(!again.now.lock().unwrap().running && again.book().review);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn credits_count_only_videos_that_are_not_paid_yet() {
        let (dir, studio) = studio("kredit");
        std::fs::write(dir.join("lagu.mp3"), b"").unwrap_or_else(|_| {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("lagu.mp3"), b"").unwrap();
        });
        let song = dir.join("lagu.mp3");
        studio.lengths.lock().unwrap().insert(format!("{}|{}", song.display(), crate::modified(&song)), 10.03);
        studio
            .change(|b| {
                b.presets = vec![Preset { id: "x".into(), duration: 10, ..Default::default() }, Preset { id: "y".into(), duration: 15, ..Default::default() }];
                (b.preset, b.songs) = ("x".into(), dir.display().to_string());
                b.items.insert("paid".into(), Item { stage: Stage::Failed, clicked: true, ..Default::default() });
                b.items.insert("done".into(), Item { stage: Stage::Done, clicked: true, ..Default::default() });
                b.items.insert("long".into(), Item { preset: "y".into(), ..Default::default() });
                Ok(())
            })
            .unwrap();
        let plan = |ids: &[&str]| plan(&studio, &ids.iter().map(|i| i.to_string()).collect::<Vec<_>>()).unwrap();
        let good = plan(&["new", "paid", "done"]);
        assert_eq!((good["videos"].as_u64(), good["credits"].as_u64(), good["problems"].as_array().unwrap().len()), (Some(3), Some(60), 0));
        assert!(plan(&["long"])["problems"][0].as_str().unwrap().contains("15 detik"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_paid_video_stays_with_its_flow_account() {
        let (dir, studio) = studio("akun");
        studio
            .change(|b| {
                b.flows.push(FlowAccount { id: "b".into(), name: "Kedua".into(), ..Default::default() });
                b.items.insert("lama".into(), Item { stage: Stage::Failed, clicked: true, ..Default::default() });
                b.items.insert("tunggu".into(), Item { stage: Stage::Queued, ..Default::default() });
                b.items.insert("bayar".into(), Item { stage: Stage::Queued, clicked: true, flow: FIRST.into(), ..Default::default() });
                b.settle_flows();
                assert_eq!((b.flow.as_str(), b.items["lama"].flow.as_str()), (FIRST, FIRST));
                b.select_flow("b", false)?;
                assert_eq!(b.items["tunggu"].flow, FIRST, "yang sudah menunggu tetap di akun lamanya");
                b.select_flow("b", true)?;
                assert_eq!((b.items["tunggu"].flow.as_str(), b.items["bayar"].flow.as_str(), b.items["lama"].flow.as_str()), ("b", FIRST, FIRST));
                assert!(b.drop_flow("b").is_err() && b.drop_flow(FIRST).is_err(), "masih dipakai");
                b.items.clear();
                b.drop_flow("b")?;
                assert_eq!((b.flow.as_str(), b.flows.len()), (FIRST, 1));
                assert!(b.drop_flow(FIRST).is_err(), "akun terakhir tidak boleh hilang");
                Ok(())
            })
            .unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn checked_credits_are_kept_and_too_few_hold_the_queue() {
        let (dir, studio) = studio("sisa");
        let found = Balance { left: 29, reset: "Direset pada 12 Jan".into() };
        studio.note_credits(FIRST, &found).unwrap();
        studio.note_credits("sudah dihapus", &found).unwrap();
        let flows = Studio::open(&dir).book().flows;
        assert_eq!((flows.len(), flows[0].credits, flows[0].reset.as_str()), (1, Some(29), "Direset pada 12 Jan"));
        assert!(flows[0].checked > 0 && enough(&found, 29).is_ok());
        assert!(matches!(enough(&found, 30), Err(Trouble::Short(text)) if text.contains("tinggal 29") && text.contains("12 Jan")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn another_account_is_tried_only_when_allowed_and_unpaid() {
        let account = |id: &str, credits: Option<u32>, checked: u64| FlowAccount { id: id.into(), credits, checked, ..Default::default() };
        let now = RECENT * 10;
        let mut book = Book { flow: "a".into(), flows: vec![account("a", Some(20), now), account("b", None, 0), account("c", Some(29), now), account("d", Some(30), 0)], ..Default::default() };
        let order = |b: &Book, item: &Item| b.line_up(item, 30, now).unwrap().iter().map(|f| f.id.clone()).collect::<String>();
        let paid = Item { clicked: true, flow: "c".into(), ..Default::default() };
        assert_eq!(order(&book, &Item::default()), "a", "tanpa izin tetap di akunnya");
        book.switch = true;
        assert_eq!(order(&book, &paid), "c", "yang sudah dibayar tidak pernah pindah");
        assert_eq!(order(&book, &Item::default()), "dbac");
        book.flows[0].checked = 0;
        assert_eq!(order(&book, &Item::default()), "adbc", "angka lama tidak dipercaya, mungkin sudah direset");
    }

    #[test]
    fn studio_quota_stops_the_queue_but_a_bad_photo_does_not() {
        assert!(matches!(studio_trouble("Kuota habis"), Trouble::Pause(_)));
        assert!(matches!(studio_trouble("Wajah tidak ditemukan"), Trouble::Fail(_)));
    }
}
