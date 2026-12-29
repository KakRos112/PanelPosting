//! Tab Produksi: dari produk Rupa Studio menjadi video siap posting. Satu produk selesai dulu, baru produk berikutnya:
//! gambar dan prompt di Rupa Studio, video di Google Flow, lalu suaranya diganti lagu dengan FFmpeg.
//! Tidak memegang `App.working`, jadi posting terjadwal tetap berjalan. Video tidak pernah diterbitkan dari sini.

use crate::flow::{self, Balance, Flow, Trouble};
use crate::{adb, chrome, cover, log, rupa, sheet, window, App, Shared};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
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
    /// Hasil di riwayat Rupa Studio yang diikuti, `FORM`, atau `ADJUSTED`; kosong untuk kiriman "Pakai di Panel"
    source: String,
    fields: BTreeMap<String, String>,
    images: Vec<String>,
}

/// Asal setelan yang disalin dari formulir Studio.
const FORM: &str = "formulir";
/// Asal setelan yang diubah sedikit di dialog, untuk satu kali jalan.
const ADJUSTED: &str = "ubahan";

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
    /// Terakhir dibuka ternyata belum login di Chrome panel ini
    signed_out: bool,
}

impl FlowAccount {
    /// Kredit hanya berarti selama akunnya login di panel ini.
    fn sign_out(&mut self) {
        (self.credits, self.checked, self.signed_out) = (None, 0, true);
        self.reset.clear();
    }

    /// Kredit yang dibaca sebelum folder Chrome-nya dibuat berasal dari tempat lain, misalnya data panel yang disalin tanpa loginnya.
    fn recheck(&mut self, root: &Path) {
        let made = std::fs::metadata(profile_in(root, &self.id)).and_then(|m| m.created()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        match made {
            None => self.sign_out(),
            Some(made) if self.credits.is_some() && made.as_millis() as u64 > self.checked => {
                (self.credits, self.checked) = (None, 0);
                self.reset.clear();
            }
            Some(_) => {}
        }
    }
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

/// Sampai mana produk ini dikerjakan.
#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Goal {
    /// Sampai video jadi; gambar yang sudah ada dipakai lagi
    #[default]
    Video,
    /// Gambar baru saja, tanpa kredit Flow
    Image,
    /// Pasang lagu lain ke video Flow yang tersimpan, tanpa kredit
    Song,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Item {
    pub stage: Stage,
    goal: Goal,
    /// Kosong berarti setelan bawaan
    pub preset: String,
    /// Lokasi MP3; kosong berarti bergantian sesuai setelan
    pub music: String,
    /// Akun Flow yang membuat videonya; kosong berarti akun bawaan. Setelah `clicked`, project-nya hanya ada di akun ini.
    pub flow: String,
    /// Urutan masuk antrean
    order: u64,
    /// Setelan yang dipakai membuat gambarnya; durasi videonya mengikuti ini
    used: String,
    job: String,
    /// Nomor gambar di hasil itu
    pick: usize,
    /// Durasi video untuk gambar ini; nol berarti mengikuti setelannya
    seconds: u32,
    approved: bool,
    /// Gambarnya diperiksa dulu sebelum dibuatkan video; kosong berarti mengikuti `Book::review`
    check: Option<bool>,
    /// Produk yang gambarnya menjadi contoh: gambar produk ini dibuat dengan mengganti produk di gambar itu saja
    twin: String,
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
    /// MP3 yang dipakai bergantian; kosong berarti semua yang ada di folder
    pub rotation: Vec<String>,
    /// Lagu terakhir yang dipasang dari giliran
    last_song: String,
    /// Satu lagu bawaan dari versi lama, dipindah ke `rotation` saat dibuka
    #[serde(skip_serializing)]
    music: String,
    /// Subfolder tujuan; kosong berarti tanggal hari ini
    pub target: String,
    pub review: bool,
    /// Pilihan terakhir di **Langsung sampai video**: berhenti dulu untuk memeriksa gambarnya
    pub check: bool,
    /// Pilihan terakhir: variasi dari produk yang sama memakai satu gambar contoh
    pub same: bool,
    /// Jendela Flow disembunyikan selama bekerja
    pub hidden: bool,
    /// Pindah ke akun Flow lain bila kreditnya kurang
    pub switch: bool,
    pub flows: Vec<FlowAccount>,
    /// Akun Flow bawaan
    pub flow: String,
    pub items: BTreeMap<String, Item>,
}

impl Default for Book {
    fn default() -> Self {
        Book { presets: Vec::new(), preset: String::new(), songs: String::new(), rotation: Vec::new(), last_song: String::new(), music: String::new(), target: String::new(), review: true, check: false, same: true, hidden: false, switch: false, flows: Vec::new(), flow: String::new(), items: BTreeMap::new() }
    }
}

impl Book {
    /// Setelan kiriman menjadi bawaan, kecuali masih ada produk di antrean yang menunggu bawaan lama. Hasilnya nama akhirnya dan apakah menjadi bawaan.
    fn receive(&mut self, mut preset: Preset) -> (String, bool) {
        let taken = |name: &str| self.presets.iter().any(|p| p.name.to_lowercase() == name.to_lowercase());
        if taken(&preset.name) {
            preset.name = (2..).map(|n| format!("{} {n}", preset.name)).find(|n| !taken(n)).unwrap_or_default();
        }
        let chosen = !self.items.values().any(|i| active(&i.stage) && i.preset.is_empty() && i.used.is_empty());
        if chosen {
            self.preset = preset.id.clone();
        }
        let name = preset.name.clone();
        self.presets.push(preset);
        (name, chosen)
    }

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

impl Book {
    /// Produk berikutnya di antrean. Yang mengikuti gambar produk lain menunggu gambar itu jadi dan, bila perlu, disetujui.
    fn next(&self) -> Option<String> {
        let mut queue: Vec<_> = self.items.iter().filter(|(_, i)| i.stage == Stage::Queued).collect();
        queue.sort_by_key(|(_, i)| i.order);
        queue.into_iter().find_map(|(id, item)| {
            if item.twin.is_empty() || !item.job.is_empty() || item.clicked {
                return Some(id.clone());
            }
            match self.items.get(&item.twin) {
                Some(first) if first.stage == Stage::Review => None,
                Some(first) if first.stage == Stage::Queued && first.job.is_empty() => Some(item.twin.clone()),
                _ => Some(id.clone()),
            }
        })
    }
}

impl Book {
    /// Produk berikutnya yang gambarnya bisa dibuat selagi video produk lain dikerjakan.
    fn next_image(&self) -> Option<String> {
        let ready = |i: &Item| i.twin.is_empty() || self.items.get(&i.twin).is_none_or(|first| !first.job.is_empty() && !matches!(first.stage, Stage::Review | Stage::Image));
        let waiting = |i: &Item| i.stage == Stage::Queued && i.goal != Goal::Song && i.job.is_empty() && !i.clicked;
        self.items.iter().filter(|(_, i)| waiting(i) && ready(i)).min_by_key(|(_, i)| i.order).map(|(id, _)| id.clone())
    }
}

impl Book {
    /// Masih ada video di antrean yang akan dibuat di akun ini, tanpa menunggu pengguna dulu.
    fn needs_flow(&self, account: &str) -> bool {
        let held = |i: &Item| i.job.is_empty() && self.items.get(&i.twin).is_some_and(|first| first.stage == Stage::Review);
        self.items.values().any(|i| i.goal == Goal::Video && matches!(i.stage, Stage::Queued | Stage::Image | Stage::Flow) && !held(i) && self.flow_of(i).is_ok_and(|f| f.id == account))
    }
}

/// Variasi dari produk yang sama, dikenali dari judulnya, dan produk yang gambarnya menjadi contoh.
/// Contohnya produk yang sudah punya gambar, atau yang pertama ditambahkan: daftarnya dari yang terbaru.
fn twins(list: &[(String, String, bool)]) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for (id, title, drawn) in list {
        let group = list.iter().filter(|(_, t, _)| !title.trim().is_empty() && t.trim() == title.trim());
        let first = group.clone().find(|(_, _, drawn)| *drawn).or_else(|| group.last());
        if let Some((first, ..)) = first.filter(|(first, ..)| !drawn && first != id) {
            found.insert(id.clone(), first.clone());
        }
    }
    found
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
            _ if f.signed_out => 3,
            Some(left) if left >= cost => 1,
            _ => 2,
        });
        Ok(list)
    }
}

impl Item {
    /// Videonya sudah dibayar dan belum diambil, jadi akunnya tidak boleh berganti.
    fn bound(&self) -> bool {
        self.clicked && self.stage != Stage::Done && self.goal != Goal::Song
    }

    /// Berhenti setelah gambarnya jadi, sebelum ada kredit yang terpakai.
    fn must_check(&self, book: &Book) -> bool {
        !self.approved && self.check.unwrap_or(book.review)
    }

    /// Gambarnya disetujui dan menunggu dibuatkan video.
    fn accept(&mut self) {
        (self.stage, self.goal, self.approved) = (Stage::Draft, Goal::Video, true);
    }

    /// Gambarnya selesai dan memang hanya gambarnya yang diminta.
    fn drawn(&mut self, book: &Book) {
        if book.review { self.stage = Stage::Review } else { self.accept() }
    }

    /// Lepaskan gambarnya, supaya yang berikutnya dibuat baru.
    fn drop_image(&mut self) {
        self.job.clear();
        self.used.clear();
        (self.pick, self.seconds, self.approved) = (0, 0, false);
    }

    /// Buat gambarnya mengikuti gaya ini. Gambar yang sudah dipilih untuk video tidak berubah.
    fn restyle(&mut self, style: &str) {
        if self.goal == Goal::Image && self.used != style {
            self.drop_image();
        }
        if self.job.is_empty() {
            self.preset = style.into();
        }
    }

    /// Keadaan produk ini saat mulai dikerjakan sampai `goal`.
    fn toward(&self, goal: Goal) -> Item {
        let mut next = self.clone();
        // Videonya sudah selesai, jadi yang berikutnya video baru dengan gambar yang sama.
        if goal == Goal::Video && (self.stage == Stage::Done || self.goal == Goal::Song) {
            next = Item { used: self.used.clone(), job: self.job.clone(), pick: self.pick, seconds: self.seconds, approved: true, ..fresh(self) };
        }
        // Gambar yang sudah jadi tetapi promptnya gagal cukup diteruskan, tidak dibuat ulang.
        let halfway = self.stage == Stage::Failed && self.goal == Goal::Image && !self.job.is_empty();
        if goal == Goal::Image && !halfway {
            next = Item { flow: self.flow.clone(), ..fresh(self) };
        }
        next.goal = goal;
        next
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
    /// Produk yang gambarnya disiapkan selagi video produk lain dikerjakan
    ahead: String,
    ahead_text: String,
}

/// Hasil satu kali antrean berjalan, untuk kabar selesainya.
#[derive(Default)]
struct Tally {
    videos: usize,
    images: usize,
    songs: usize,
    failed: usize,
}

impl Tally {
    /// Judul, isi, dan apakah ada yang berhasil. `review` = gambar yang menunggu diperiksa.
    fn summary(&self, review: usize) -> Option<(&'static str, String, bool)> {
        let parts: Vec<String> = [(self.videos, "video jadi"), (self.images, "gambar jadi"), (self.songs, "lagu diganti"), (review, "gambar menunggu di Periksa gambar"), (self.failed, "bermasalah")]
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, text)| format!("{count} {text}"))
            .collect();
        let made = self.videos + self.images + self.songs;
        let title = if made == 0 && review > 0 { "Gambar siap diperiksa" } else { "Produksi selesai" };
        (!parts.is_empty()).then(|| (title, parts.join(", "), made + review > 0))
    }
}

pub struct Studio {
    dir: PathBuf,
    book: Mutex<Book>,
    now: Mutex<Now>,
    tally: Mutex<Tally>,
    stop: AtomicBool,
    cover: Mutex<Option<Arc<cover::Pane>>>,
    lengths: Mutex<BTreeMap<String, f64>>,
    /// Hasil Rupa Studio yang sudah diperiksa, dan apakah ukurannya 9:16
    tall: Mutex<BTreeMap<String, bool>>,
    /// Dipegang selama Flow dipakai, supaya cek kredit dan antrean tidak berebut Chrome yang sama
    flow_busy: Mutex<()>,
    /// Pengguna meminta jendela Flow ditampilkan
    shown: AtomicBool,
    /// Akun yang Chrome-nya selesai dipakai antrean dan boleh ditutup
    spent: Mutex<BTreeSet<String>>,
}

type Result<T> = std::result::Result<T, String>;

impl Studio {
    pub fn open(root: &Path) -> Self {
        let dir = root.join("produksi");
        let mut book: Book = std::fs::read(dir.join("produksi.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // Aplikasi tertutup di tengah jalan: tunggu pengguna melanjutkan.
        for item in book.items.values_mut().filter(|i| matches!(i.stage, Stage::Image | Stage::Flow | Stage::Music)) {
            item.stage = Stage::Queued;
        }
        let old = std::mem::take(&mut book.music);
        if book.rotation.is_empty() && !old.is_empty() {
            book.rotation.push(old);
        }
        book.settle_flows();
        for account in &mut book.flows {
            account.recheck(root);
        }
        Studio { dir, book: Mutex::new(book), now: Default::default(), tally: Default::default(), stop: AtomicBool::new(false), cover: Default::default(), lengths: Default::default(), tall: Default::default(), flow_busy: Default::default(), shown: AtomicBool::new(false), spent: Default::default() }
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
                (flow.credits, flow.reset, flow.checked, flow.signed_out) = (Some(found.left), found.reset.clone(), log::now(), false);
            }
            Ok(())
        })
    }

    fn note_signed_out(&self, account: &str) -> Result<()> {
        self.change(|b| {
            if let Some(flow) = b.flows.iter_mut().find(|f| f.id == account) {
                flow.sign_out();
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

    /// Lagu untuk satu produk: pilihannya sendiri, atau giliran berikutnya dari lagu yang dicentang di setelan.
    fn song(&self, book: &Book, item: &Item, seconds: u32) -> Result<PathBuf> {
        if !item.music.is_empty() {
            let path = PathBuf::from(&item.music);
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if !path.is_file() {
                return Err(format!("Lagu {name} tidak ditemukan."));
            }
            let time = self.length(&path)?;
            return if fits(time, seconds) { Ok(path) } else { Err(format!("Lagu {name} hanya {time:.1} detik, videonya {seconds} detik.")) };
        }
        if !book.rotation.is_empty() {
            let mut list: Vec<PathBuf> = book.rotation.iter().map(PathBuf::from).filter(|p| p.is_file()).collect();
            if list.is_empty() {
                return Err("Lagu yang dicentang di Setelan tidak ditemukan lagi.".into());
            }
            list.retain(|p| self.length(p).is_ok_and(|t| fits(t, seconds)));
            skip_current(&mut list, item);
            return next_song(list, &book.last_song).ok_or_else(|| format!("Lagu yang dicentang di Setelan lebih pendek dari videonya ({seconds} detik)."));
        }
        // Yang durasinya paling dekat dengan video didahulukan, supaya lagunya tidak terpotong.
        let fitting: Vec<_> = self.songs(&book.songs).into_iter().filter(|(_, t)| fits(*t, seconds)).collect();
        let exact: Vec<_> = fitting.iter().filter(|(_, t)| *t <= f64::from(seconds) + 1.0).cloned().collect();
        let list = if exact.is_empty() { fitting } else { exact };
        let mut list = list.into_iter().map(|(p, _)| p).collect();
        skip_current(&mut list, item);
        next_song(list, &book.last_song).ok_or_else(|| format!("Belum ada MP3 sepanjang {seconds} detik. Pilih folder lagunya di Setelan."))
    }

    /// Video sudah jadi dengan lagu ini. Lagu khusus satu produk tidak menggeser giliran.
    fn finish(&self, id: &str, out: &Path, song: &Path) -> Result<()> {
        self.change(|b| {
            let item = b.items.entry(id.into()).or_default();
            (item.stage, item.goal, item.error) = (Stage::Done, Goal::Video, String::new());
            (item.out, item.song) = (out.display().to_string(), song.display().to_string());
            if item.music.is_empty() {
                b.last_song = song.display().to_string();
            }
            Ok(())
        })
    }
}

/// Saat mengganti lagu, lagu yang sedang terpasang dilewati selama ada yang lain.
fn skip_current(list: &mut Vec<PathBuf>, item: &Item) {
    if item.goal == Goal::Song && list.iter().any(|p| p.as_path() != Path::new(&item.song)) {
        list.retain(|p| p.as_path() != Path::new(&item.song));
    }
}

/// Lagu sesudah `last` menurut urutan lokasinya, lalu kembali ke yang pertama.
fn next_song(mut list: Vec<PathBuf>, last: &str) -> Option<PathBuf> {
    list.sort();
    let at = list.iter().position(|p| p.as_path() > Path::new(last)).unwrap_or(0);
    list.into_iter().nth(at)
}

fn fits(time: f64, seconds: u32) -> bool {
    time >= f64::from(seconds) - 0.3
}

fn preset<'a>(book: &'a Book, item: &Item) -> Result<&'a Preset> {
    // Setelah gambarnya jadi, durasinya mengikuti setelan yang dipakai saat itu.
    let id = [&item.used, &item.preset, &book.preset].into_iter().find(|i| !i.is_empty()).ok_or("Pilih setelan gambar dulu.")?;
    book.presets.iter().find(|p| &p.id == id).ok_or_else(|| "Setelan gambarnya sudah dihapus. Pilih yang lain.".into())
}

/// Durasi video satu produk.
fn duration(book: &Book, item: &Item) -> Result<u32> {
    if item.seconds > 0 { Ok(item.seconds) } else { preset(book, item).map(|p| p.duration) }
}

fn announce(handle: &AppHandle) {
    let _ = handle.emit("produce", handle.state::<App>().studio.snapshot());
}

/// Kabari bahwa antreannya habis: teks di panel, suara, dan notifikasi Windows bila panelnya tidak sedang dilihat.
fn finished(handle: &AppHandle) {
    let studio = &handle.state::<App>().studio;
    let review = studio.book().items.values().filter(|i| i.stage == Stage::Review).count();
    let Some((title, text, good)) = studio.tally.lock().unwrap().summary(review) else { return };
    let _ = handle.emit("finished", json!({ "text": format!("{title}: {text}."), "good": good }));
    if good {
        crate::notify::chime(handle);
    }
    let seen = handle.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false));
    if !seen {
        let _ = crate::notify::produced(handle, title, &text, good);
    }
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
    *studio.tally.lock().unwrap() = Tally::default();
    let halt = loop {
        if studio.stop.load(Ordering::SeqCst) {
            break "Dihentikan.".to_string();
        }
        let next = {
            // Diperiksa sambil memegang kuncinya, supaya persetujuan yang masuk tepat saat antrean habis tidak terlewat.
            let book = studio.book.lock().unwrap();
            let next = book.next();
            if next.is_none() {
                *studio.now.lock().unwrap() = Now::default();
            }
            next
        };
        let Some(id) = next else {
            announce(&handle);
            finished(&handle);
            tidy(&handle);
            return;
        };
        let goal = studio.get(&id).goal;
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
                let mut tally = studio.tally.lock().unwrap();
                let stage = studio.get(&id).stage;
                match goal {
                    // Yang menunggu diperiksa dihitung tersendiri.
                    _ if stage == Stage::Review => {}
                    Goal::Image => tally.images += 1,
                    Goal::Song => tally.songs += 1,
                    Goal::Video if stage == Stage::Done => tally.videos += 1,
                    Goal::Video => {}
                }
                (Ok(()), None)
            }
            Err(Trouble::Fail(text)) => {
                failed += 1;
                let halt = (failed >= 2).then(|| format!("Dua produk berturut-turut gagal. {text}"));
                studio.tally.lock().unwrap().failed += 1;
                (set(Stage::Failed, &text), halt)
            }
            Err(Trouble::Check(text)) => {
                failed += 1;
                let halt = (failed >= 2).then(|| format!("Dua produk berturut-turut bermasalah. {text}"));
                studio.tally.lock().unwrap().failed += 1;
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

/// Tutup Chrome Flow yang sudah tidak dipakai, setelah jeda singkat. Yang masih dibutuhkan antrean dibiarkan,
/// begitu juga yang selama jeda itu dibuka pengguna lewat Buka Flow.
fn tidy(handle: &AppHandle) {
    let handle = handle.clone();
    std::thread::spawn(move || {
        let app = handle.state::<App>();
        let studio = &app.studio;
        studio.shown.store(false, Ordering::SeqCst);
        std::thread::sleep(Duration::from_secs(5));
        let _held = loop {
            if let Some(held) = studio.take_flow() {
                break held;
            }
            std::thread::sleep(Duration::from_millis(500));
        };
        let book = studio.book();
        let done: Vec<String> = studio.spent.lock().unwrap().iter().filter(|id| !book.needs_flow(id)).cloned().collect();
        for id in done {
            studio.spent.lock().unwrap().remove(&id);
            if !studio.shown.load(Ordering::SeqCst) {
                let _ = chrome::close(&profile(&app, &id));
            }
        }
    });
}

/// Siapkan gambar produk berikutnya satu per satu sampai `done`, dengan jeda singkat di antaranya.
/// Gambar yang sedang dibuat diselesaikan dulu. Masalah apa pun menghentikannya; antrean utama yang menanganinya.
fn prepare(handle: &AppHandle, done: &AtomicBool) {
    let studio = &handle.state::<App>().studio;
    let idle = |time: u64| {
        for _ in 0..time / 100 {
            if done.load(Ordering::SeqCst) || studio.stop.load(Ordering::SeqCst) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        true
    };
    while idle(5000 + crate::template::random(10001) as u64) {
        let Some(id) = studio.book().next_image() else { continue };
        if studio.item(&id, |i| i.stage = Stage::Image).is_err() {
            return;
        }
        studio.now.lock().unwrap().ahead = id.clone();
        let made = picture(handle, &id, true);
        {
            let mut now = studio.now.lock().unwrap();
            now.ahead.clear();
            now.ahead_text.clear();
        }
        let book = studio.book();
        let good = made.is_ok();
        let failed = matches!(made, Err(Trouble::Fail(_)));
        let saved = studio.item(&id, |i| match made {
            Ok(()) if i.goal == Goal::Image => i.drawn(&book),
            Ok(()) => i.stage = if i.must_check(&book) { Stage::Review } else { Stage::Queued },
            Err(Trouble::Fail(text)) => (i.stage, i.error) = (Stage::Failed, text),
            Err(_) => i.stage = Stage::Queued,
        });
        let item = studio.get(&id);
        {
            let mut tally = studio.tally.lock().unwrap();
            tally.failed += usize::from(failed);
            tally.images += usize::from(good && item.goal == Goal::Image && item.stage != Stage::Review);
        }
        announce(handle);
        if !good || saved.is_err() {
            return;
        }
    }
}

/// Buat gambar satu produk di folder kerjanya.
fn picture(handle: &AppHandle, id: &str, ahead: bool) -> std::result::Result<(), Trouble> {
    let studio = &handle.state::<App>().studio;
    let port = rupa::port();
    let dir = studio.work(id);
    std::fs::create_dir_all(&dir).map_err(|e| pause(format!("Folder kerja tidak bisa dibuat: {e}")))?;
    draw(handle, port, id, &product(port, id)?, &studio.book(), &dir, ahead)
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

/// Durasi video Flow yang tersimpan, dalam detik penuh.
fn kept(raw: &Path) -> Result<u32> {
    if !raw.is_file() {
        return Err("Video asli dari Flow sudah tidak tersimpan, jadi lagunya tidak bisa diganti.".into());
    }
    probe(raw).map(|t| t.round() as u32)
}

/// Lanjutkan satu produk dari tahap terakhirnya.
fn make(handle: &AppHandle, id: &str) -> std::result::Result<(), Trouble> {
    let app = handle.state::<App>();
    let studio = &app.studio;
    let port = rupa::port();
    let product = product(port, id)?;
    let book = studio.book();
    let item = studio.get(id);
    let dir = studio.work(id);
    std::fs::create_dir_all(&dir).map_err(|e| pause(format!("Folder kerja tidak bisa dibuat: {e}")))?;
    let raw = dir.join("flow.mp4");
    if item.goal == Goal::Image {
        studio.item(id, |i| i.stage = Stage::Image).map_err(pause)?;
        draw(handle, port, id, &product, &book, &dir, false)?;
        return studio.item(id, |i| i.drawn(&book)).map_err(pause);
    }
    let length = if item.goal == Goal::Song { kept(&raw) } else { duration(&book, &item) }.map_err(Trouble::Fail)?;
    // Diperiksa sebelum ada kredit yang terpakai.
    let song = studio.song(&book, &item, length).map_err(Trouble::Fail)?;
    let fetched = item.goal == Goal::Song || item.clicked && raw.is_file();

    if !fetched {
        if !studio.get(id).clicked {
            studio.item(id, |i| i.stage = Stage::Image).map_err(pause)?;
            draw(handle, port, id, &product, &book, &dir, false)?;
            if studio.get(id).must_check(&book) {
                return studio.item(id, |i| i.stage = Stage::Review).map_err(pause);
            }
        }
    }
    // Studio menganggur selama Flow dan lagunya dikerjakan, jadi gambar berikutnya disiapkan sekalian.
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let ahead = scope.spawn(|| prepare(handle, &done));
        // Galat tak terduga pun harus menghentikan yang menyiapkan gambar, supaya antreannya tidak menggantung.
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| finish(handle, id, &product, &book, length, &song, fetched)));
        done.store(true, Ordering::SeqCst);
        if !ahead.is_finished() && !studio.now.lock().unwrap().ahead.is_empty() {
            tell(handle, "Menunggu gambar berikutnya selesai");
        }
        let _ = ahead.join();
        made.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    })
}

/// Tahap setelah gambarnya jadi: video di Flow, lagu, lalu dipindah ke folder Siap Posting.
fn finish(handle: &AppHandle, id: &str, product: &Value, book: &Book, length: u32, song: &Path, fetched: bool) -> std::result::Result<(), Trouble> {
    let app = handle.state::<App>();
    let studio = &app.studio;
    let port = rupa::port();
    let code = product["code"].as_str().unwrap_or("").to_string();
    let dir = studio.work(id);
    let raw = dir.join("flow.mp4");
    if !fetched {
        studio.item(id, |i| i.stage = Stage::Flow).map_err(pause)?;
        film_anywhere(handle, id, &code, product, length, &dir, &raw)?;
    }

    studio.item(id, |i| i.stage = Stage::Music).map_err(pause)?;
    if !fetched {
        tidy(handle);
    }
    tell(handle, "Mengganti suara dengan lagu");
    let seconds = probe(&raw).map_err(Trouble::Fail)?.min(f64::from(length));
    let ready = dir.join("jadi.tmp");
    mix(&raw, song, seconds, &ready, &studio.stop)?;
    let out = deliver(&app, port, book, &code, &ready)?;
    studio.finish(id, &out, song).map_err(pause)?;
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

/// `ahead`: disiapkan selagi video produk lain dikerjakan, jadi kemajuannya dicatat terpisah.
/// Gambar dan prompt dari Rupa Studio, disimpan ke `gambar.png` dan `prompt.txt`.
fn draw(handle: &AppHandle, port: u16, id: &str, product: &Value, book: &Book, dir: &Path, ahead: bool) -> std::result::Result<(), Trouble> {
    let studio = &handle.state::<App>().studio;
    let tell = |handle: &AppHandle, text: &str| {
        if ahead {
            studio.now.lock().unwrap().ahead_text = text.into();
            announce(handle);
        } else {
            tell(handle, text);
        }
    };
    let (image, text) = (dir.join("gambar.png"), dir.join("prompt.txt"));
    if studio.get(id).job.is_empty() {
        let set = preset(book, &studio.get(id)).map_err(Trouble::Fail)?;
        let twin = studio.get(id).twin;
        let example = if twin.is_empty() { None } else { Some(example(port, &studio.get(&twin))?) };
        let shared = example.is_none() && book.items.values().any(|i| i.twin == id && active(&i.stage));
        let mut form = Vec::new();
        for i in 0..product["count"].as_u64().unwrap_or(0).min(5) {
            form.push(rupa::bytes(port, &format!("/api/shopee/{id}/{i}")).map_err(|e| if e == rupa::OFF { pause(e) } else { Trouble::Fail(format!("Foto produk tidak terbaca: {e}")) })?);
        }
        let job = loop {
            let mut body = rupa::Form::new();
            let path = if let Some(path) = &example {
                // Hanya produknya yang diganti. Prompt videonya disalin Studio bila durasinya sama.
                for (name, value) in [("type", "variant"), ("count", "1"), ("auto", "true"), ("shopeeId", id), ("duration", &set.duration.to_string())] {
                    body.text(name, value);
                }
                body.image("editReference", form.first().ok_or_else(|| Trouble::Fail("Produk ini tidak punya foto.".into()))?);
                path.as_str()
            } else {
                fill(&mut body, studio, set, id, product, &form, shared)?;
                "/api/new"
            };
            match body.post(port, path).map_err(|e| if e == rupa::OFF { pause(e) } else { Trouble::Fail(format!("Rupa Studio menolak: {e}")) })? {
                Some(reply) => break reply["id"].as_str().unwrap_or("").to_string(),
                None => {
                    tell(handle, "Menunggu Rupa Studio selesai dengan pekerjaan lain");
                    rest(&studio.stop, 4000)?;
                }
            }
        };
        studio.item(id, |i| (i.job, i.used, i.pick, i.seconds, i.approved) = (job, set.id.clone(), 0, set.duration, false)).map_err(pause)?;
    }
    let Item { job, pick, .. } = studio.get(id);
    let forget = || studio.item(id, Item::drop_image).map_err(pause);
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
        let item = &now["items"][pick];
        let prompt = item["prompt"].as_str().unwrap_or("");
        let error = now["error"].as_str().unwrap_or("");
        if let (Some(url), false) = (item["url"].as_str(), prompt.is_empty()) {
            let bytes = rupa::bytes(port, url).map_err(pause)?;
            return std::fs::write(&image, bytes).and_then(|_| std::fs::write(&text, prompt)).map_err(|e| pause(format!("Gambar tidak tersimpan: {e}")));
        }
        // Gambarnya sudah ada tetapi promptnya belum: cukup minta promptnya, sekali.
        if item["url"].is_string() && !asked {
            asked = rupa::post(port, &format!("/api/{job}/flow/{pick}"), "application/json", b"{}").map_err(pause)?.is_some();
            rest(&studio.stop, 1500)?;
            continue;
        }
        if !item["url"].is_string() {
            forget()?;
        }
        return Err(studio_trouble(if error.is_empty() { "Rupa Studio tidak menghasilkan gambar." } else { error }));
    }
}

/// Isian untuk gambar baru. `shared`: prompt videonya akan dipakai juga oleh variasi lain, jadi tidak menyebut warnanya.
fn fill(body: &mut rupa::Form, studio: &Studio, set: &Preset, id: &str, product: &Value, form: &[Vec<u8>], shared: bool) -> std::result::Result<(), Trouble> {
    for (name, value) in &set.fields {
        body.text(name, value);
    }
    body.text("productTitle", product["title"].as_str().unwrap_or(""));
    body.text("shopeeId", id);
    for name in &set.images {
        let file = studio.dir.join("setelan").join(&set.id).join(format!("{name}.png"));
        body.image(name, &std::fs::read(&file).map_err(|_| Trouble::Fail(format!("Gambar {name} di setelan {} hilang.", set.name)))?);
    }
    for photo in form {
        body.image("product", photo);
    }
    if shared {
        body.text("variants", "true");
    }
    Ok(())
}

/// Alamat untuk membuat gambar yang sama dengan contohnya, tetapi produknya lain.
fn example(port: u16, first: &Item) -> std::result::Result<String, Trouble> {
    let missing = || Trouble::Fail("Gambar contohnya belum jadi atau sudah dihapus. Buat dulu gambar contohnya, atau jalankan produk ini tanpa Samakan gambar.".into());
    if first.job.is_empty() {
        return Err(missing());
    }
    let job = rupa::get(port, &format!("/api/job/{}", first.job)).map_err(pause)?;
    if job["items"][first.pick]["url"].is_string() { Ok(format!("/api/edit/{}/{}", first.job, first.pick)) } else { Err(missing()) }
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
        tell(handle, "Menunggu Flow selesai dipakai");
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
    if flow.signed_out {
        let _ = studio.note_signed_out(&account.id);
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
    {
        // Jendela yang bermasalah dibiarkan terbuka supaya bisa dilihat pengguna.
        let mut spent = studio.spent.lock().unwrap();
        if matches!(done, Ok(()) | Err(Trouble::Short(_))) || spare && matches!(done, Err(Trouble::Login(_))) {
            spent.insert(account.id.clone());
        } else {
            spent.remove(&account.id);
        }
    }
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
    profile_in(&app.dir, account)
}

fn profile_in(root: &Path, account: &str) -> PathBuf {
    root.join("chrome").join(if account == FIRST { "flow".into() } else { format!("flow-{account}") })
}

// ---------- Perintah untuk tampilan ----------
#[tauri::command(async)]
pub fn produce_state(app: Shared) -> Value {
    app.studio.snapshot()
}

/// Video satu produk yang filenya masih ada beserta waktu filenya, terbaru lebih dulu.
fn films(product: &Value) -> Vec<(String, u64)> {
    let mut list: Vec<(String, u64)> = product["videos"].as_array().into_iter().flatten().filter(|v| v["missing"] != json!(true)).filter_map(|v| {
        // Cap dari Studio: ukuran, tanda hubung, lalu waktu file.
        let time = v["stamp"].as_str().and_then(|s| s.rsplit('-').next()?.parse().ok()).unwrap_or(0);
        Some((v["path"].as_str()?.to_string(), time))
    }).collect();
    list.sort_by_key(|(_, time)| std::cmp::Reverse(*time));
    list
}

/// Hasil dan nomor gambarnya dari alamat seperti `/media/<id>/result-0.png`.
fn result_of(url: &str) -> Option<(&str, usize)> {
    let (job, name) = url.strip_prefix("/media/")?.split_once('/')?;
    Some((safe(job).ok()?, name.strip_prefix("result-")?.strip_suffix(".png")?.parse().ok()?))
}

impl Studio {
    /// Gambar 9:16 satu produk di Rupa Studio, terbaru lebih dulu. Ukuran lain tidak bisa dijadikan video.
    fn pictures(&self, port: u16, product: &Value) -> Vec<Value> {
        product["results"].as_array().into_iter().flatten().filter_map(|u| result_of(u.as_str()?)).filter(|(job, _)| {
            if let Some(known) = self.tall.lock().unwrap().get(*job) {
                return *known;
            }
            let Some(ratio) = rupa::get(port, &format!("/api/job/{job}")).ok().and_then(|j| Some(j["ratio"].as_str()? == "9:16")) else { return false };
            self.tall.lock().unwrap().insert(job.to_string(), ratio);
            ratio
        }).map(|(job, index)| json!({ "job": job, "index": index })).collect()
    }
}

#[tauri::command(async)]
pub fn produce_products(handle: AppHandle, app: Shared) -> Result<Vec<Value>> {
    let scope = handle.asset_protocol_scope();
    let list = rupa::get(rupa::port(), "/api/shopee/products")?;
    let films = |p: &Value| {
        let list = films(p);
        // Videonya sekaligus diizinkan untuk diputar di panel.
        for (path, _) in &list {
            if !scope.is_allowed(path) {
                let _ = scope.allow_file(path);
            }
        }
        list.into_iter().map(|(path, time)| json!({ "path": path, "time": time })).collect::<Vec<_>>()
    };
    let keep = |p: &Value| {
        let filled = |k: &str| p[k].as_str().is_some_and(|t| !t.trim().is_empty());
        json!({ "id": p["id"], "code": p["code"], "title": p["title"], "photos": p["count"], "link": filled("affiliate"), "caption": filled("caption"), "created": p["created"], "about": p["about"] == json!(1), "videos": films(p),
            "images": app.studio.pictures(rupa::port(), p), "raw": p["id"].as_str().is_some_and(|id| app.studio.work(id).join("flow.mp4").is_file()) })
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

/// Foto produk ukuran penuh, untuk dilihat di atas panel.
#[tauri::command(async)]
pub fn produce_photo(id: String, index: u32) -> Result<String> {
    rupa::bytes(rupa::port(), &format!("/api/shopee/{}/{index}", safe(&id)?)).map(|b| data_url(&b))
}

/// Gambar kecil. `kind`: produk, setelan, wajah, referensi, atau tempat (foto di satu setelan), riwayat (hasil di Studio), gambar (satu gambar, `<hasil>-<nomor>`),
/// besar (gambar yang sama, cukup besar untuk diperiksa), atau hasil (gambar utuh yang akan diperiksa).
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
        "gambar" | "besar" => {
            let (job, index) = id.rsplit_once('-').ok_or("Gambar tidak dikenal.")?;
            rupa::bytes(port, &format!("/media/{job}/result-{index}.png"))?
        }
        "riwayat" => rupa::bytes(port, &format!("/media/{id}/result-0.png"))?,
        "setelan" | "wajah" | "referensi" | "tempat" => {
            let name = match kind.as_str() { "wajah" => "face", "referensi" => "ref", "tempat" => "location", _ => "contoh" };
            std::fs::read(studio.dir.join("setelan").join(id).join(format!("{name}.png"))).map_err(|e| e.to_string())?
        }
        _ => return Err("Gambar tidak dikenal.".into()),
    };
    std::fs::create_dir_all(studio.dir.join("kecil")).map_err(|e| e.to_string())?;
    let source = small.with_extension(format!("{}.src", uuid::Uuid::new_v4()));
    std::fs::write(&source, &bytes).map_err(|e| e.to_string())?;
    let made = tool("ffmpeg", &["-y", "-v", "error", "-i"]).arg(&source).args(["-vf", if kind == "besar" { "scale=-2:1280" } else { "scale=-2:320" }, "-q:v", "3", "-frames:v", "1"]).arg(&small).output();
    let _ = std::fs::remove_file(&source);
    match made {
        Ok(out) if out.status.success() => std::fs::read(&small).map(|b| data_url(&b)).map_err(|e| e.to_string()),
        _ => Ok(data_url(&bytes)),
    }
}

/// Hasil di Rupa Studio yang bisa dijadikan setelan: 9:16 dan bukan hasil edit.
#[tauri::command(async)]
pub fn produce_history(app: Shared) -> Result<Vec<Value>> {
    let status = rupa::get(rupa::port(), "/api/status")?;
    let list: Vec<Value> = status["history"].as_array().into_iter().flatten().filter(|j| j["ratio"] == "9:16" && j["edit"] != json!(true) && j["thumb"].is_string()).cloned().collect();
    // Tautan yang gagal dibuat hanya membuat setelan lama tampil terpisah.
    let _ = link(&app.studio, rupa::port(), &list);
    Ok(list)
}

/// Setelan dari versi lama belum mencatat asalnya. Yang sama persis dengan satu hasil di riwayat ditautkan ke situ.
fn link(studio: &Studio, port: u16, history: &[Value]) -> Result<()> {
    let loose: Vec<Preset> = studio.book().presets.into_iter().filter(|p| p.source.is_empty()).collect();
    if loose.is_empty() {
        return Ok(());
    }
    let ids = || history.iter().filter_map(|j| safe(j["id"].as_str()?).ok());
    let Some(first) = ids().next() else { return Ok(()) };
    let first = rupa::get(port, &format!("/api/job/{first}"))?;
    let Some(root) = first["items"][0]["localPath"].as_str().and_then(|p| Some(Path::new(p).parent()?.parent()?.to_path_buf())) else { return Ok(()) };
    for preset in loose {
        let shown = studio.dir.join("setelan").join(&preset.id).join("contoh.png");
        let size = std::fs::metadata(&shown).map(|m| m.len()).unwrap_or(0);
        for id in ids() {
            let result = root.join(id).join("result-0.png");
            if size == 0 || std::fs::metadata(&result).map_or(true, |m| m.len() != size) || std::fs::read(&result).ok() != std::fs::read(&shown).ok() {
                continue;
            }
            if recipe(&rupa::get(port, &format!("/api/job/{id}"))?).is_ok_and(|r| r == (preset.duration, preset.fields.clone(), preset.images.clone())) {
                studio.change(|b| {
                    if let Some(p) = b.presets.iter_mut().find(|p| p.id == preset.id) {
                        p.source = id.into();
                    }
                    Ok(())
                })?;
                break;
            }
        }
    }
    Ok(())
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

/// Ikuti satu hasil di riwayat Rupa Studio. Wajah, gaya, latar, dan isiannya disalin, supaya antrean tetap jalan
/// walaupun hasil itu dihapus dari Studio. Yang sudah pernah disalin dipakai lagi.
#[tauri::command(async)]
pub fn produce_style(app: Shared, job: String) -> Result<Value> {
    let studio = &app.studio;
    let known = |b: &Book| b.presets.iter().find(|p| p.source == job).map(|p| p.id.clone());
    if let Some(id) = known(&studio.book()) {
        return Ok(json!({ "id": id, "state": studio.snapshot() }));
    }
    let found = rupa::get(rupa::port(), &format!("/api/job/{}", safe(&job)?))?;
    if found.is_null() {
        return Err("Hasil ini sudah dihapus dari Rupa Studio.".into());
    }
    let (duration, fields, images) = recipe(&found)?;
    let result = PathBuf::from(found["items"][0]["localPath"].as_str().ok_or("Hasil gambarnya tidak ditemukan.")?);
    let from = result.parent().ok_or("Folder hasilnya tidak ditemukan.")?;
    let id = uuid::Uuid::new_v4().to_string();
    let to = studio.dir.join("setelan").join(&id);
    std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
    let copied = std::fs::copy(&result, to.join("contoh.png")).and_then(|_| images.iter().try_for_each(|n| std::fs::copy(from.join(format!("{n}.png")), to.join(format!("{n}.png"))).map(|_| ())));
    if let Err(e) = copied {
        let _ = std::fs::remove_dir_all(&to);
        return Err(format!("Gambar dari hasil ini tidak bisa disalin: {e}"));
    }
    let name = format!("hasil {}", sheet::day_name(found["time"].as_u64().unwrap_or(0)));
    studio.change(|b| {
        b.presets.push(Preset { id: id.clone(), name, duration, source: job.clone(), fields, images });
        Ok(())
    })?;
    Ok(json!({ "id": id, "state": studio.snapshot() }))
}

/// Salin isi formulir Studio yang baru saja dikirim halamannya. Isi yang sama persis tidak disalin dua kali.
#[tauri::command(async)]
pub fn produce_form(app: Shared, id: String) -> Result<Value> {
    let (studio, port, sent) = (&app.studio, rupa::port(), safe(&id)?);
    let form = rupa::get(port, &format!("/api/panel/presets/{sent}"))?;
    let (duration, fields, images) = recipe(&form)?;
    let photos = images.iter().map(|n| rupa::bytes(port, &format!("/api/panel/presets/{sent}/{n}")).map(|b| (n.clone(), b))).collect::<Result<Vec<_>>>()?;
    let _ = rupa::post(port, &format!("/api/panel/presets/{sent}/taken"), "application/json", b"{}");
    let id = studio.keep_form(sent, duration, fields, photos)?;
    Ok(json!({ "id": id, "state": studio.snapshot() }))
}

/// Salinan setelan `id` dengan beberapa isian diganti. Setelan aslinya tidak berubah.
#[tauri::command(async)]
pub fn produce_adjust(app: Shared, id: String, changes: BTreeMap<String, String>) -> Result<Value> {
    let id = app.studio.adjust(&id, changes)?;
    Ok(json!({ "id": id, "state": app.studio.snapshot() }))
}

/// Gaya Clone Pose yang tersimpan di Studio.
#[tauri::command(async)]
pub fn produce_poses() -> Result<Vec<Value>> {
    let list = rupa::get(rupa::port(), "/api/prompts")?;
    Ok(list.as_array().into_iter().flatten().filter(|p| !p["pose"].is_null()).map(|p| json!({ "id": p["id"].to_string(), "title": p["title"] })).collect())
}

/// Terapkan perubahan dari dialog. Kosong berarti isiannya dihapus.
fn tweak(mut fields: BTreeMap<String, String>, changes: BTreeMap<String, String>) -> Result<(u32, BTreeMap<String, String>)> {
    for (name, value) in changes {
        if !["motion", "poseId", "place", "light", "duration", "notes"].contains(&name.as_str()) {
            return Err(format!("Isian {name} tidak bisa diubah di sini."));
        }
        let value = value.trim();
        if value.is_empty() { fields.remove(&name) } else { fields.insert(name, value.into()) };
    }
    if fields.get("motion").is_some_and(|m| m == "clone") {
        if !fields.contains_key("poseId") {
            return Err("Pilih gaya tersimpannya dulu.".into());
        }
        fields.entry("poseMode".into()).or_insert_with(|| "auto".into());
    } else {
        fields.remove("poseId");
        fields.remove("poseMode");
    }
    for (name, label) in [("place", "latar tempat"), ("light", "pencahayaan")] {
        if !fields.contains_key(name) {
            return Err(format!("Isi {label}nya dulu."));
        }
    }
    let duration = fields.get("duration").and_then(|d| d.parse().ok()).filter(|d| *d == 8 || (10..=15).contains(d)).ok_or("Durasinya tidak dikenal.")?;
    Ok((duration, fields))
}

/// Ambil setelan yang dikirim lewat tombol "Pakai di Panel" di Rupa Studio.
#[tauri::command(async)]
pub fn produce_sent(app: Shared) -> Result<Value> {
    // Pemeriksaan berkala bisa tumpang tindih dengan pembukaan tab.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let port = rupa::port();
    let sent = rupa::get(port, "/api/panel/presets")?;
    let (mut added, mut errors) = (Vec::new(), Vec::new());
    for item in sent.as_array().into_iter().flatten() {
        match receive(&app.studio, port, item) {
            Ok(Some(new)) => added.push(new),
            Ok(None) => {}
            Err(e) => errors.push(format!("Setelan {} dari Rupa Studio belum masuk: {e}", item["name"].as_str().unwrap_or(""))),
        }
    }
    Ok(json!({ "added": added, "errors": errors, "state": app.studio.snapshot() }))
}

fn receive(studio: &Studio, port: u16, sent: &Value) -> Result<Option<Value>> {
    let id = safe(sent["id"].as_str().unwrap_or(""))?;
    let mut new = None;
    // Yang sudah masuk tetapi belum sempat dikabarkan ke Studio tidak disalin lagi.
    if !studio.book().presets.iter().any(|p| p.id == id) {
        let (duration, fields, images) = recipe(sent)?;
        let to = studio.dir.join("setelan").join(id);
        std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
        let copy = || -> Result<()> {
            for name in &images {
                let bytes = rupa::bytes(port, &format!("/api/panel/presets/{id}/{name}"))?;
                std::fs::write(to.join(format!("{name}.png")), bytes).map_err(|e| e.to_string())?;
            }
            // Belum ada hasil gambarnya, jadi gayanya yang ditampilkan di daftar.
            let shown = if images.iter().any(|n| n == "ref") { "ref.png" } else { "face.png" };
            std::fs::copy(to.join(shown), to.join("contoh.png")).map(|_| ()).map_err(|e| e.to_string())
        };
        let name = sent["name"].as_str().unwrap_or("").trim();
        let preset = Preset { id: id.into(), name: name.into(), duration, source: String::new(), fields, images: images.clone() };
        match copy().and_then(|_| studio.change(|b| Ok(b.receive(preset)))) {
            Ok((name, chosen)) => new = Some(json!({ "name": name, "chosen": chosen })),
            Err(e) => {
                let _ = std::fs::remove_dir_all(&to);
                return Err(e);
            }
        }
    }
    let _ = rupa::post(port, &format!("/api/panel/presets/{id}/taken"), "application/json", b"{}");
    Ok(new)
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
    songs: String,
    rotation: Vec<String>,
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
        (b.songs, b.rotation, b.target, b.review, b.hidden, b.switch) = (songs, options.rotation, target, options.review, hidden, options.switch);
        Ok(switched)
    })?;
    // Berlaku juga untuk video yang sedang dibuat.
    let now = app.studio.now.lock().unwrap().clone();
    if let Some(port) = chrome::running(&profile(&app, &now.account)).filter(|_| switched && now.flow) {
        window::place(port, hidden)?;
    }
    Ok(app.studio.snapshot())
}

/// MP3 di folder lagu beserta durasinya, dan subfolder tujuan yang sudah ada. Lagunya sekaligus diizinkan untuk diputar di panel.
#[tauri::command(async)]
pub fn produce_choices(handle: AppHandle, app: Shared, songs: String) -> Value {
    let found = app.studio.songs(&songs);
    let scope = handle.asset_protocol_scope();
    for (path, _) in &found {
        if !scope.is_allowed(path) {
            let _ = scope.allow_file(path);
        }
    }
    let list: Vec<Value> = found.into_iter().map(|(p, time)| json!({ "path": p, "name": p.file_stem().unwrap_or_default().to_string_lossy(), "seconds": time })).collect();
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
            item.preset = preset;
            item.drop_image();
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
    app.studio.moved();
    Ok(app.studio.snapshot())
}

#[derive(Deserialize)]
pub struct Pick {
    id: String,
    job: String,
    index: usize,
}

/// Pakai gambar yang sudah ada di Rupa Studio untuk video produk-produk ini.
#[tauri::command(async)]
pub fn produce_use(app: Shared, picks: Vec<Pick>) -> Result<Value> {
    let mut found = Vec::new();
    for pick in &picks {
        let job = rupa::get(rupa::port(), &format!("/api/job/{}", safe(&pick.job)?))?;
        if job["shopeeId"] != json!(pick.id) || job["ratio"] != "9:16" || !job["items"][pick.index]["url"].is_string() {
            return Err("Gambarnya sudah tidak ada di Rupa Studio. Muat ulang daftarnya.".into());
        }
        found.push(job["duration"].as_u64().unwrap_or(0) as u32);
    }
    app.studio.change(|b| {
        for (pick, seconds) in picks.iter().zip(&found) {
            let item = b.items.entry(safe(&pick.id)?.into()).or_default();
            if active(&item.stage) || item.bound() {
                return Err("Produk ini sedang dikerjakan atau videonya sudah dibayar, jadi gambarnya tidak bisa diganti.".into());
            }
            item.drop_image();
            (item.job, item.pick, item.seconds, item.approved) = (pick.job.clone(), pick.index, *seconds, true);
        }
        Ok(())
    })?;
    Ok(app.studio.snapshot())
}

/// Yang akan terjadi bila produk-produk ini dijalankan. Tidak mengubah apa pun.
#[tauri::command(async)]
pub fn produce_plan(app: Shared, ids: Vec<String>, goal: Goal, style: Option<String>, seconds: Option<u32>) -> Result<Value> {
    plan(&app.studio, &ids, goal, style.as_deref(), seconds)
}

/// `seconds`: durasi yang diganti di dialog dan belum disimpan ke setelan mana pun.
fn plan(studio: &Studio, ids: &[String], goal: Goal, style: Option<&str>, seconds: Option<u32>) -> Result<Value> {
    let mut book = studio.book();
    if let (Some(seconds), Some(preset)) = (seconds, book.presets.iter_mut().find(|p| Some(p.id.as_str()) == style)) {
        preset.duration = seconds;
    }
    let (mut credits, mut problems) = (0, Vec::new());
    for id in ids {
        match ready(studio, &book, id, goal, style) {
            Ok((item, seconds)) => {
                if goal == Goal::Video && !item.clicked {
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
    Ok(json!({ "credits": credits, "problems": problems, "review": book.review }))
}

/// Keadaan satu produk saat mulai dan durasi videonya, atau alasan kenapa belum bisa dikerjakan.
fn ready(studio: &Studio, book: &Book, id: &str, goal: Goal, style: Option<&str>) -> Result<(Item, u32)> {
    let item = book.items.get(id).cloned().unwrap_or_default();
    if goal != Goal::Video && item.bound() {
        return Err("Ada produk yang videonya sudah dibayar di Flow tetapi belum selesai. Selesaikan dulu lewat Buat video.".into());
    }
    let mut item = item.toward(goal);
    if let Some(style) = style {
        item.restyle(style);
    }
    let seconds = if goal == Goal::Song { kept(&studio.work(safe(id)?).join("flow.mp4"))? } else { duration(book, &item)? };
    Ok((item, seconds))
}

/// Mulai dari awal, dengan pilihan setelan dan lagu yang sama.
fn fresh(item: &Item) -> Item {
    Item { preset: item.preset.clone(), music: item.music.clone(), ..Default::default() }
}

fn titles(port: u16) -> Result<BTreeMap<String, String>> {
    let list = rupa::get(port, "/api/shopee/products")?;
    Ok(list.as_array().into_iter().flatten().filter_map(|p| Some((p["id"].as_str()?.to_string(), p["title"].as_str()?.to_string()))).collect())
}

/// `same`: variasi dari produk yang sama memakai satu gambar contoh.
/// `style`: gaya untuk gambar yang dibuat, sekaligus menjadi pilihan awal berikutnya.
/// `base`: pilihan awal berikutnya bila `style` hanya untuk kali ini.
/// `check`: periksa gambarnya dulu sebelum dibuatkan video. Tanpa itu, pilihan sebelumnya yang dipakai.
/// `music`: lagu untuk semua produk ini, kosong berarti bergantian. Tanpa itu, pilihan tiap produk yang dipakai.
#[allow(clippy::too_many_arguments)]
#[tauri::command(async)]
pub fn produce_start(handle: AppHandle, app: Shared, ids: Vec<String>, goal: Goal, style: Option<String>, base: Option<String>, flow: Option<String>, switch: Option<bool>, music: Option<String>, check: Option<bool>, same: Option<bool>) -> Result<Value> {
    if !ids.is_empty() {
        let same = same.map(|on| Ok::<_, String>((on, if on { titles(rupa::port())? } else { BTreeMap::new() }))).transpose()?;
        app.studio.enqueue(&ids, goal, style, flow, switch, music, check, same)?;
        if let Some(base) = base {
            app.studio.return_to(&base)?;
        }
        app.studio.tidy();
    }
    begin(&handle);
    Ok(app.studio.snapshot())
}

impl Studio {
    /// Antrean tertahan di satu akun, lalu produk berikutnya dipindah ke akun lain: alasan lamanya tidak berlaku lagi,
    /// dan **Buka Flow** harus membuka akun yang baru.
    fn moved(&self) {
        let book = self.book();
        let next = book.items.values().filter(|i| i.stage == Stage::Queued).min_by_key(|i| i.order);
        let Some(account) = next.and_then(|i| book.flow_of(i).ok()) else { return };
        let mut now = self.now.lock().unwrap();
        if !now.running && !now.halt.is_empty() && !now.account.is_empty() && now.account != account.id {
            now.halt = format!("Berikutnya memakai akun Flow {}. Klik Lanjutkan.", account.name);
            now.account = account.id;
        }
    }

    fn keep_form(&self, id: &str, duration: u32, fields: BTreeMap<String, String>, photos: Vec<(String, Vec<u8>)>) -> Result<String> {
        let images: Vec<String> = photos.iter().map(|(n, _)| n.clone()).collect();
        let folder = |id: &str| self.dir.join("setelan").join(id);
        let same = |p: &&Preset| {
            p.source == FORM && p.fields == fields && p.images == images && photos.iter().all(|(n, b)| std::fs::read(folder(&p.id).join(format!("{n}.png"))).is_ok_and(|old| old == *b))
        };
        if let Some(known) = self.book().presets.iter().find(same) {
            return Ok(known.id.clone());
        }
        // Dialog yang dibuka lalu dibatalkan tidak meninggalkan salinan.
        self.tidy();
        // Belum ada hasil gambarnya, jadi gayanya yang ditampilkan.
        let shown = photos.iter().find(|(n, _)| n == "ref").or(photos.first()).ok_or("Foto wajahnya belum ada.")?;
        let files = photos.iter().map(|(n, b)| (format!("{n}.png"), b)).chain([("contoh.png".into(), &shown.1)]);
        self.add_preset(files, Preset { id: id.into(), name: "Pengaturan Studio".into(), duration, source: FORM.into(), fields: fields.clone(), images: images.clone() })
    }

    fn adjust(&self, id: &str, changes: BTreeMap<String, String>) -> Result<String> {
        let base = self.book().presets.into_iter().find(|p| p.id == id).ok_or("Setelan gambarnya sudah dihapus. Pilih yang lain.")?;
        let (duration, fields) = tweak(base.fields.clone(), changes)?;
        let from = self.dir.join("setelan").join(safe(&base.id)?);
        let files = base.images.iter().map(String::as_str).chain(["contoh"]).map(|n| {
            let name = format!("{n}.png");
            std::fs::read(from.join(&name)).map(|b| (name, b)).map_err(|_| format!("Gambar {n} di setelan {} hilang.", base.name))
        });
        let files = files.collect::<Result<Vec<_>>>()?;
        self.add_preset(files, Preset { id: uuid::Uuid::new_v4().to_string(), name: format!("{} (diubah)", base.name), duration, source: ADJUSTED.into(), fields, images: base.images.clone() })
    }

    fn add_preset<B: AsRef<[u8]>>(&self, files: impl IntoIterator<Item = (String, B)>, preset: Preset) -> Result<String> {
        let (id, to) = (preset.id.clone(), self.dir.join("setelan").join(&preset.id));
        let saved = std::fs::create_dir_all(&to)
            .and_then(|_| files.into_iter().try_for_each(|(name, bytes)| std::fs::write(to.join(name), bytes)))
            .map_err(|e| format!("Setelannya tidak bisa disalin: {e}"))
            .and_then(|_| self.change(|b| { b.presets.push(preset); Ok(()) }));
        if let Err(e) = saved {
            let _ = std::fs::remove_dir_all(&to);
            return Err(e);
        }
        Ok(id)
    }

    /// Pilihan awal berikutnya. Produk yang baru masuk antrean sudah mencatat setelannya sendiri.
    fn return_to(&self, base: &str) -> Result<()> {
        self.change(|b| {
            if b.presets.iter().any(|p| p.id == base) {
                b.preset = base.into();
            }
            Ok(())
        })
    }

    /// Buang salinan hasil Studio yang tidak dipakai produk mana pun. Kiriman "Pakai di Panel" dihapus sendiri oleh pengguna.
    fn tidy(&self) {
        let gone = self.change(|b| {
            let used = |id: &str| b.preset == id || b.items.values().any(|i| i.preset == id || i.used == id && (i.seconds == 0 || active(&i.stage)));
            let gone: Vec<String> = b.presets.iter().filter(|p| !p.source.is_empty() && !used(&p.id)).map(|p| p.id.clone()).collect();
            b.presets.retain(|p| !gone.contains(&p.id));
            Ok(gone)
        });
        for id in gone.unwrap_or_default() {
            let _ = std::fs::remove_dir_all(self.dir.join("setelan").join(id));
        }
    }

    /// `same`: apakah variasi mengikuti satu gambar contoh, dan judul produk-produknya. Kosong bila pilihannya tidak ditawarkan.
    #[allow(clippy::too_many_arguments)]
    fn enqueue(&self, ids: &[String], goal: Goal, style: Option<String>, flow: Option<String>, switch: Option<bool>, music: Option<String>, check: Option<bool>, same: Option<(bool, BTreeMap<String, String>)>) -> Result<()> {
        let book = self.book();
        if flow.as_ref().is_some_and(|f| !book.flows.iter().any(|a| a.id == *f)) {
            return Err("Akun Flow-nya sudah dihapus. Pilih akun lain.".into());
        }
        // Semuanya diperiksa dulu, supaya tidak ada yang masuk antrean separuh.
        for id in ids {
            let (mut item, seconds) = ready(self, &book, id, goal, style.as_deref())?;
            if goal != Goal::Image {
                item.music = music.clone().unwrap_or(item.music);
                self.song(&book, &item, seconds)?;
            }
        }
        self.change(|b| {
            b.switch = switch.unwrap_or(b.switch);
            b.check = check.unwrap_or(b.check);
            if let Some(style) = &style {
                // Yang sudah menunggu dengan pilihan lama tidak ikut berganti.
                let old = std::mem::replace(&mut b.preset, style.clone());
                for item in b.items.values_mut().filter(|i| active(&i.stage) && i.preset.is_empty() && i.used.is_empty()) {
                    item.preset = old.clone();
                }
            }
            let mut order = b.items.values().map(|i| i.order).max().unwrap_or(0);
            for id in ids {
                let item = b.items.entry(safe(id)?.into()).or_default();
                if active(&item.stage) {
                    continue;
                }
                if goal != Goal::Video && item.bound() {
                    return Err("Keadaan produk ini sudah berubah. Coba lagi.".into());
                }
                *item = item.toward(goal);
                if let Some(style) = &style {
                    item.restyle(style);
                }
                if let Some(music) = music.as_ref().filter(|_| goal != Goal::Image) {
                    item.music = music.clone();
                }
                if let Some(flow) = flow.as_ref().filter(|_| goal == Goal::Video && !item.bound()) {
                    item.flow = flow.clone();
                }
                item.check = check.or(item.check);
                order += 1;
                (item.stage, item.order, item.error) = (Stage::Queued, order, String::new());
                item.twin.clear();
            }
            if let Some((on, titles)) = &same {
                b.same = *on;
                let list: Vec<_> = ids.iter().map(|id| (id.clone(), titles.get(id).cloned().unwrap_or_default(), !b.items[id].job.is_empty())).collect();
                for (id, first) in twins(&list) {
                    if let Some(item) = b.items.get_mut(&id).filter(|i| i.stage == Stage::Queued) {
                        item.twin = first;
                    }
                }
            }
            Ok(())
        })
    }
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
            // Yang hanya dibuatkan gambar tidak langsung memakai kredit.
            ("approve", Stage::Review) if item.goal == Goal::Image => item.accept(),
            ("approve", Stage::Review) => (item.approved, item.stage) = (true, Stage::Queued),
            ("redraw", Stage::Review) => {
                item.drop_image();
                item.stage = Stage::Queued;
            }
            // Hanya membuka project yang sama lalu menunggu dan mengunduh, tanpa kredit baru.
            ("resume", Stage::Check) => item.stage = Stage::Queued,
            // Pengguna memastikan videonya memang tidak ada di Flow.
            ("again", Stage::Check) => {
                (item.clicked, item.stage) = (false, Stage::Queued);
                item.project.clear();
            }
            // Batal ganti lagu: video yang sudah jadi tetap selesai.
            ("remove", Stage::Queued | Stage::Failed) if item.goal == Goal::Song => {
                (item.goal, item.stage) = (Goal::Video, if item.out.is_empty() { Stage::Draft } else { Stage::Done });
                if item.out.is_empty() {
                    *item = fresh(item);
                }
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
pub fn studio_state(app: Shared) -> Value {
    let (state, error) = app.engine.state();
    json!({ "state": state, "error": error, "port": rupa::port() })
}

#[tauri::command(async)]
pub fn studio_start(app: Shared) -> Result<()> {
    app.engine.start()
}

/// Buka tautan dari halaman Studio di browser bawaan.
#[tauri::command(async)]
pub fn studio_link(url: String) -> Result<()> {
    if !is_link(&url, rupa::port()) {
        return Err("Tautan ini tidak bisa dibuka.".into());
    }
    // explorer.exe salah membaca sebagian alamat yang memuat tanda tanya.
    tool("rundll32", &["url.dll,FileProtocolHandler", &url]).spawn().map(|_| ()).map_err(|e| format!("Browser tidak bisa dibuka: {e}"))
}

fn is_link(url: &str, port: u16) -> bool {
    (url.starts_with("https://") || url.starts_with(&format!("http://127.0.0.1:{port}/"))) && !url.contains(|c: char| c.is_whitespace() || c.is_control() || c == '"')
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
pub fn produce_credits(handle: AppHandle, app: Shared, id: String) -> Result<Value> {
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
    let found = if ours { window::place(port, true).map_err(|e| (e, false)) } else { Ok(()) }.and_then(|_| flow::peek(port, &flow::home(), &AtomicBool::new(false)));
    // Jendela yang sementara itu diminta pengguna dibiarkan terbuka.
    if ours && !studio.shown.load(Ordering::SeqCst) {
        let _ = chrome::close(&dir);
    }
    match found {
        Ok(found) => studio.note_credits(&id, &found)?,
        Err((text, signed_out)) => {
            if signed_out {
                studio.note_signed_out(&id)?;
                announce(&handle);
            }
            return Err(text);
        }
    }
    Ok(studio.snapshot())
}

/// Jadikan akun bawaan. `all`: produk yang masih menunggu ikut pindah, kecuali yang videonya sudah dibayar atau sedang dibuat.
#[tauri::command(async)]
pub fn produce_select_flow(app: Shared, id: String, all: bool) -> Result<Value> {
    app.studio.change(|b| b.select_flow(&id, all))?;
    app.studio.moved();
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

    #[test]
    fn the_end_of_a_run_is_summed_up() {
        let tally = |videos, images, songs, failed| Tally { videos, images, songs, failed };
        assert!(Tally::default().summary(0).is_none(), "tidak ada yang dikerjakan");
        assert_eq!(tally(3, 0, 0, 1).summary(0), Some(("Produksi selesai", "3 video jadi, 1 bermasalah".to_string(), true)));
        assert_eq!(tally(0, 0, 0, 0).summary(2), Some(("Gambar siap diperiksa", "2 gambar menunggu di Periksa gambar".to_string(), true)));
        assert!(!tally(0, 0, 0, 1).summary(0).unwrap().2, "yang gagal semua tidak memakai suara berhasil");
    }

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
    fn a_sent_preset_never_changes_what_the_queue_waits_for() {
        let sent = |id: &str| Preset { id: id.into(), name: "Balkon".into(), ..Default::default() };
        let mut book = Book::default();
        assert_eq!(book.receive(sent("a")), ("Balkon".into(), true));
        assert_eq!(book.receive(sent("b")), ("Balkon 2".into(), true));
        book.items.insert("x".into(), Item { stage: Stage::Queued, ..Default::default() });
        assert_eq!(book.receive(sent("c")), ("Balkon 3".into(), false));
        assert_eq!(book.preset, "b");
        book.items.insert("x".into(), Item { stage: Stage::Queued, used: "b".into(), ..Default::default() });
        assert!(book.receive(sent("d")).1, "gambarnya sudah jadi, jadi setelannya sudah tetap");
    }

    #[test]
    fn small_changes_apply_once_and_the_form_is_copied_once() {
        let (dir, studio) = studio("formulir");
        let (duration, fields, _) = recipe(&job()).unwrap();
        let photos = |n: u8| vec![("face".to_string(), vec![n]), ("ref".into(), vec![9])];
        let form = studio.keep_form("f1", duration, fields.clone(), photos(1)).unwrap();
        assert_eq!(studio.keep_form("f2", duration, fields.clone(), photos(1)).unwrap(), "f1", "isi yang sama tidak disalin lagi");
        assert_eq!(std::fs::read(studio.dir.join("setelan/f1/contoh.png")).unwrap(), [9]);

        let change = |list: &[(&str, &str)]| list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<BTreeMap<_, _>>();
        let other = studio.adjust(&form, change(&[("motion", "lifestyle"), ("duration", "15"), ("notes", " senyum ")])).unwrap();
        let find = |id: &str| studio.book().presets.into_iter().find(|p| p.id == id).unwrap();
        let (old, new) = (find(&form), find(&other));
        assert_eq!((old.duration, new.duration, new.fields["notes"].as_str(), new.fields["motion"].as_str()), (10, 15, "senyum", "lifestyle"));
        assert!(old.fields.contains_key("poseId") && !new.fields.contains_key("poseId") && !new.fields.contains_key("poseMode"));
        assert_eq!(std::fs::read(studio.dir.join("setelan").join(&other).join("face.png")).unwrap(), [1]);
        for bad in [("poseId", ""), ("light", " "), ("duration", "9"), ("ratio", "1:1")] {
            assert!(studio.adjust(&form, change(&[bad])).is_err(), "{bad:?}");
        }

        // Perubahannya hanya untuk produk ini; pilihan awal berikutnya kembali ke formulir.
        studio.enqueue(&["a".into()], Goal::Image, Some(other.clone()), None, None, None, None, None).unwrap();
        studio.return_to(&form).unwrap();
        studio.tidy();
        assert_eq!((studio.get("a").preset, studio.book().preset, studio.book().presets.len()), (other, form, 2));
        // Formulir yang berubah menggantikan salinan yang tidak dipakai lagi.
        studio.change(|b| { b.preset.clear(); Ok(()) }).unwrap();
        studio.keep_form("f3", duration, fields, photos(2)).unwrap();
        assert!(!studio.book().presets.iter().any(|p| p.id == "f1"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn films_are_newest_first_without_missing_files() {
        let product = json!({ "videos": [
            { "path": "D:\\a.mp4", "stamp": "10-100", "missing": false },
            { "path": "D:\\hilang.mp4", "stamp": "", "missing": true },
            { "path": "D:\\b.mp4", "stamp": "10-200", "missing": false },
        ] });
        assert_eq!(films(&product), [("D:\\b.mp4".to_string(), 200), ("D:\\a.mp4".to_string(), 100)]);
        assert!(films(&json!({})).is_empty());
    }

    #[test]
    fn only_web_links_leave_the_studio_page() {
        for good in ["https://s.shopee.co.id/a?b=1&c=2", "http://127.0.0.1:3212/media/a/result-0.png"] {
            assert!(is_link(good, 3212), "{good}");
        }
        for bad in ["http://127.0.0.1:3211/", "http://contoh.com/", "file:///C:/Windows/notepad.exe", "C:\\a.exe", "https://a\" b", "javascript:alert(1)", ""] {
            assert!(!is_link(bad, 3212), "{bad}");
        }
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
        let plan = |ids: &[&str]| plan(&studio, &ids.iter().map(|i| i.to_string()).collect::<Vec<_>>(), Goal::Video, None, None).unwrap();
        let good = plan(&["new", "paid", "done"]);
        assert_eq!((good["credits"].as_u64(), good["problems"].as_array().unwrap().len()), (Some(60), 0));
        let long = studio.enqueue(&["10".into(), "long".into()], Goal::Video, None, None, None, None, None, None).unwrap_err();
        assert!(long.contains("15 detik"), "{long}");
        assert_eq!(studio.get("10").stage, Stage::Draft, "tidak ada yang masuk antrean separuh");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn straight_to_video_stops_for_the_image_only_when_asked() {
        let (dir, studio) = studio("langsung");
        studio.change(|b| { b.presets = vec![Preset { id: "x".into(), duration: 10, ..Default::default() }]; b.preset = "x".into(); Ok(()) }).unwrap();
        // Setelan "Periksa gambar" menyala, tetapi pilihan di dialognya yang menang.
        assert!(studio.book().review && !studio.book().check);
        let run = |id: &str, check| {
            studio.change(|b| { b.items.insert(id.into(), Item { goal: Goal::Video, stage: Stage::Queued, check, ..Default::default() }); Ok(()) }).unwrap();
            studio.get(id).must_check(&studio.book())
        };
        assert_eq!((run("a", Some(false)), run("b", Some(true)), run("c", None)), (false, true, true));
        // Yang gagal lalu dicoba lagi memakai pilihan yang sama; yang sudah disetujui tidak ditanya lagi.
        let failed = Item { stage: Stage::Failed, check: Some(false), job: "j".into(), ..Default::default() };
        assert!(!failed.toward(Goal::Video).must_check(&studio.book()));
        assert!(!Item { approved: true, check: Some(true), ..Default::default() }.must_check(&studio.book()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn moving_the_next_video_to_another_account_replaces_the_old_reason() {
        let (dir, studio) = studio("pindah-akun");
        studio
            .change(|b| {
                b.flows.push(FlowAccount { id: "dua".into(), name: "Dua".into(), ..Default::default() });
                b.items.insert("a".into(), Item { stage: Stage::Queued, flow: "dua".into(), ..Default::default() });
                Ok(())
            })
            .unwrap();
        let held = Now { halt: "Kredit kurang".into(), account: "dua".into(), ..Default::default() };
        let state = || { let now = studio.now.lock().unwrap(); (now.halt.clone(), now.account.clone()) };
        *studio.now.lock().unwrap() = held.clone();
        // Hanya bawaannya yang berganti: produknya tetap di akun lama, jadi alasannya masih berlaku.
        studio.change(|b| b.select_flow(FIRST, false)).unwrap();
        studio.moved();
        assert_eq!(state(), ("Kredit kurang".into(), "dua".into()));
        studio.change(|b| b.select_flow(FIRST, true)).unwrap();
        studio.moved();
        assert!(state().0.contains("Akun utama") && state().1 == FIRST);
        // Yang sedang berjalan tidak disentuh.
        *studio.now.lock().unwrap() = Now { running: true, ..held };
        studio.moved();
        assert_eq!(state().1, "dua");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn images_come_first_and_need_no_song() {
        let (dir, studio) = studio("gambar");
        studio.change(|b| { b.presets = vec![Preset { id: "x".into(), duration: 10, ..Default::default() }]; b.preset = "x".into(); Ok(()) }).unwrap();
        let ids = ["a".to_string()];
        assert_eq!(plan(&studio, &ids, Goal::Image, None, None).unwrap()["credits"], 0);
        studio.enqueue(&ids, Goal::Image, None, None, None, None, None, None).unwrap();
        assert!(studio.get("a").stage == Stage::Queued && studio.get("a").goal == Goal::Image);
        studio.item("a", |i| { (i.job, i.used, i.seconds) = ("j".into(), "x".into(), 12); i.accept(); }).unwrap();
        let a = studio.get("a");
        assert!(a.stage == Stage::Draft && a.goal == Goal::Video && a.approved && a.job == "j");
        // Durasinya mengikuti gambar itu, dan membuat gambar lagi tidak memakai yang lama.
        assert_eq!(plan(&studio, &ids, Goal::Video, None, None).unwrap()["credits"], 12 * flow::PRICE);
        assert!(a.toward(Goal::Image).job.is_empty() && !a.toward(Goal::Image).approved);
        assert_eq!(Item { stage: Stage::Failed, goal: Goal::Image, ..a.clone() }.toward(Goal::Image).job, "j", "yang gagal separuh jalan diteruskan");
        studio.item("a", |i| (i.stage, i.clicked) = (Stage::Failed, true)).unwrap();
        assert!(studio.enqueue(&ids, Goal::Image, None, None, None, None, None, None).unwrap_err().contains("sudah dibayar"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_new_style_only_reaches_images_that_are_still_to_be_made() {
        let (dir, studio) = studio("gaya");
        let style = |id: &str, seconds| Preset { id: id.into(), duration: seconds, source: format!("hasil-{id}"), ..Default::default() };
        studio
            .change(|b| {
                b.presets = vec![style("lama", 10), style("baru", 15), style("sisa", 10), Preset { source: String::new(), ..style("kiriman", 10) }];
                b.preset = "lama".into();
                b.items.insert("a1".into(), Item { stage: Stage::Queued, ..Default::default() });
                Ok(())
            })
            .unwrap();
        assert_eq!(plan(&studio, &["b2".into()], Goal::Video, Some("baru"), None).unwrap()["credits"], 15 * flow::PRICE);
        assert_eq!(plan(&studio, &["b2".into()], Goal::Video, Some("baru"), Some(8)).unwrap()["credits"], 8 * flow::PRICE);
        studio.enqueue(&["b2".into()], Goal::Image, Some("baru".into()), None, None, None, None, None).unwrap();
        studio.tidy();
        assert_eq!((studio.get("a1").preset.as_str(), studio.get("b2").preset.as_str(), studio.book().preset.as_str()), ("lama", "baru", "baru"));
        assert_eq!(studio.book().presets.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["lama", "baru", "kiriman"]);
        // Gambar yang sudah dipilih untuk video tetap dipakai; gambar separuh jalan dengan gaya lain dibuat ulang.
        let made = Item { job: "j".into(), used: "lama".into(), approved: true, ..Default::default() };
        let after = |goal| { let mut item = Item { goal, ..made.clone() }; item.restyle("baru"); item.job };
        assert_eq!((after(Goal::Video).as_str(), after(Goal::Image).as_str()), ("j", ""));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_finished_video_keeps_its_image_for_the_next_one() {
        let done = Item { stage: Stage::Done, clicked: true, project: "p".into(), job: "j".into(), used: "x".into(), pick: 1, seconds: 10, out: "a.mp4".into(), ..Default::default() };
        let next = done.toward(Goal::Video);
        assert!(!next.clicked && next.project.is_empty() && next.approved && (next.job.as_str(), next.pick, next.seconds) == ("j", 1, 10));
        let song = done.toward(Goal::Song);
        assert!(song.clicked && song.out == "a.mp4" && !Item { stage: Stage::Failed, ..song.clone() }.bound());
        // Ganti lagu yang gagal tidak membuat video berikutnya dianggap sudah dibayar.
        assert!(!Item { stage: Stage::Failed, ..song }.toward(Goal::Video).clicked);
        let failed = Item { stage: Stage::Failed, clicked: true, ..Default::default() };
        assert!(failed.bound() && failed.toward(Goal::Video).clicked);
    }

    #[test]
    fn a_new_song_differs_from_the_current_one() {
        let list = || vec![PathBuf::from("a.mp3"), PathBuf::from("b.mp3")];
        let item = Item { goal: Goal::Song, song: "a.mp3".into(), ..Default::default() };
        let left = |mut list: Vec<PathBuf>, item: &Item| { skip_current(&mut list, item); list.len() };
        assert_eq!((left(list(), &item), left(vec!["a.mp3".into()], &item), left(list(), &Item { goal: Goal::Video, ..item.clone() })), (1, 1, 2));
    }

    #[test]
    fn result_addresses_are_read_strictly() {
        assert_eq!(result_of("/media/ab-1/result-2.png"), Some(("ab-1", 2)));
        for bad in ["/media/../result-0.png", "/media/ab/original.png", "http://x/media/ab/result-0.png", ""] {
            assert_eq!(result_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_the_ticked_songs_take_turns() {
        let (dir, studio) = studio("giliran");
        std::fs::create_dir_all(&dir).unwrap();
        let add = |name: &str, seconds: f64| {
            let path = dir.join(name);
            std::fs::write(&path, b"").unwrap();
            studio.lengths.lock().unwrap().insert(format!("{}|{}", path.display(), crate::modified(&path)), seconds);
            path.display().to_string()
        };
        let [a, b, c, short] = [("a.mp3", 60.0), ("b.mp3", 31.9), ("c.mp3", 10.0), ("d.mp3", 5.0)].map(|(n, t)| add(n, t));
        let set = |list: &[&String]| {
            let list = list.iter().map(|s| s.to_string()).collect();
            studio.change(|k| { k.rotation = list; Ok(()) }).unwrap();
        };
        let run = |item: Item| {
            let song = studio.song(&studio.book(), &item, 10)?;
            studio.change(|k| { k.items.insert("x".into(), item); Ok(()) })?;
            studio.finish("x", Path::new("x.mp4"), &song)?;
            Ok::<_, String>(song.display().to_string())
        };
        let turn = || run(Item::default());
        studio.change(|k| { k.songs = dir.display().to_string(); Ok(()) }).unwrap();
        // c paling pas durasinya, tetapi tidak dicentang.
        set(&[&b, &a]);
        assert_eq!([turn(), turn(), turn()], [Ok(a.clone()), Ok(b.clone()), Ok(a.clone())]);
        assert_eq!(run(Item { music: c.clone(), ..Default::default() }), Ok(c.clone()));
        assert_eq!(turn(), Ok(b.clone()), "lagu khusus satu produk tidak menggeser giliran");
        set(&[&a, &short]);
        assert_eq!([turn(), turn()], [Ok(a.clone()), Ok(a.clone())], "yang terlalu pendek dilewati");
        set(&[&short]);
        assert!(turn().unwrap_err().contains("lebih pendek"));
        set(&[&"Z:\\hilang.mp3".to_string()]);
        assert!(turn().unwrap_err().contains("tidak ditemukan"));
        set(&[]);
        assert_eq!(turn(), Ok(c));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_single_song_of_older_versions_stays_chosen() {
        let (dir, first) = studio("lagu-lama");
        std::fs::create_dir_all(&first.dir).unwrap();
        std::fs::write(first.dir.join("produksi.json"), r#"{"music":"D:\\lagu\\a.mp3"}"#).unwrap();
        let opened = Studio::open(&dir);
        assert_eq!(opened.book().rotation, ["D:\\lagu\\a.mp3"]);
        opened.change(|b| { b.rotation.clear(); Ok(()) }).unwrap();
        assert!(Studio::open(&dir).book().rotation.is_empty(), "pilihan yang dikosongkan tidak muncul lagi");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn credits_without_a_login_in_this_panel_are_not_trusted() {
        let (dir, studio) = studio("login");
        let found = Balance { left: 720, reset: "Direset pada 12 Jan".into() };
        studio.note_credits(FIRST, &found).unwrap();
        let first = |s: &Studio| { let f = s.book().flows[0].clone(); (f.credits, f.signed_out) };
        // Data disalin tanpa folder Chrome-nya.
        assert_eq!(first(&Studio::open(&dir)), (None, true));
        // Folder Chrome dibuat sesudah kreditnya dibaca di tempat lain.
        std::thread::sleep(Duration::from_millis(30));
        std::fs::create_dir_all(profile_in(&dir, FIRST)).unwrap();
        assert_eq!(first(&Studio::open(&dir)), (None, false));
        std::thread::sleep(Duration::from_millis(30));
        studio.note_credits(FIRST, &found).unwrap();
        assert_eq!(first(&Studio::open(&dir)), (Some(720), false));
        studio.note_signed_out(FIRST).unwrap();
        assert_eq!(first(&Studio::open(&dir)), (None, true));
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
        std::fs::create_dir_all(profile_in(&dir, FIRST)).unwrap();
        std::thread::sleep(Duration::from_millis(30));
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
    fn variants_follow_one_image_of_the_same_listing() {
        let row = |id: &str, title: &str, drawn| (id.to_string(), title.to_string(), drawn);
        let pairs = |list: &[_]| twins(list).into_iter().map(|(a, b)| a + &b).collect::<Vec<_>>().join(" ");
        assert_eq!(pairs(&[row("a", "Legging", false), row("x", "Tas", false), row("b", "Legging ", false), row("c", "Legging", false)]), "ac bc");
        assert_eq!(pairs(&[row("a", "Legging", false), row("b", "Legging", true), row("c", "Legging", true)]), "ab", "yang sudah bergambar menjadi contoh dan tidak dibuat ulang");
        assert_eq!(pairs(&[row("a", "", false), row("b", "", false)]), "");
    }

    #[test]
    fn variants_wait_until_their_example_is_approved() {
        let (dir, studio) = studio("contoh");
        studio.change(|b| { b.presets = vec![Preset { id: "x".into(), duration: 10, ..Default::default() }]; b.preset = "x".into(); Ok(()) }).unwrap();
        let ids = ["c".to_string(), "b".to_string(), "a".to_string()];
        let titles = ids.iter().map(|i| (i.clone(), "Legging".to_string())).collect();
        studio.enqueue(&ids, Goal::Image, None, None, None, None, None, Some((true, titles))).unwrap();
        let next = || studio.book().next();
        assert_eq!((next().as_deref(), studio.get("a").twin.as_str(), studio.get("c").twin.as_str()), (Some("a"), "", "a"));
        studio.item("a", |i| (i.stage, i.job) = (Stage::Review, "j".into())).unwrap();
        assert_eq!(next(), None, "belum disetujui, jadi kuotanya belum dipakai untuk variasi lain");
        // Dibuat ulang: contohnya didahulukan walaupun urutannya sudah lewat.
        studio.item("a", |i| { i.drop_image(); (i.stage, i.order) = (Stage::Queued, 99); }).unwrap();
        assert_eq!(next().as_deref(), Some("a"));
        studio.item("a", |i| { i.job = "j".into(); i.accept(); }).unwrap();
        assert_eq!(next().as_deref(), Some("c"));
        // Tanpa pilihan itu, semuanya dibuat sendiri-sendiri lagi.
        studio.item("b", |i| i.stage = Stage::Failed).unwrap();
        studio.enqueue(&ids[1..2], Goal::Image, None, None, None, None, None, Some((false, BTreeMap::new()))).unwrap();
        assert!(studio.get("b").twin.is_empty() && !studio.book().same);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_next_image_is_prepared_while_a_video_is_made() {
        let item = |stage, order, job: &str, twin: &str| Item { stage, order, job: job.into(), twin: twin.into(), ..Default::default() };
        let mut book = Book::default();
        let next = |b: &Book| b.next_image().unwrap_or_default();
        book.items.insert("a".into(), item(Stage::Flow, 1, "j", ""));
        book.items.insert("b".into(), item(Stage::Queued, 2, "", "a"));
        book.items.insert("c".into(), item(Stage::Queued, 3, "", ""));
        assert_eq!(next(&book), "b", "contohnya sudah bergambar walaupun videonya belum jadi");
        book.items.insert("b".into(), item(Stage::Queued, 2, "k", "a"));
        assert_eq!(next(&book), "c", "yang gambarnya sudah siap tidak dibuat lagi");
        book.items.insert("c".into(), item(Stage::Review, 3, "l", ""));
        book.items.insert("d".into(), item(Stage::Queued, 4, "", "c"));
        assert_eq!(next(&book), "", "contohnya belum disetujui");
        book.items.insert("e".into(), Item { goal: Goal::Song, ..item(Stage::Queued, 5, "", "") });
        book.items.insert("f".into(), Item { clicked: true, ..item(Stage::Queued, 6, "", "") });
        assert_eq!(next(&book), "", "ganti lagu dan video yang sudah dibayar tidak butuh gambar");
    }

    #[test]
    fn flow_stays_open_only_while_the_queue_needs_it() {
        let item = |stage, flow: &str| Item { stage, flow: flow.into(), ..Default::default() };
        let mut book = Book::default();
        book.flows = ["a", "b"].map(|id| FlowAccount { id: id.into(), ..Default::default() }).to_vec();
        book.items.insert("1".into(), item(Stage::Music, "a"));
        assert!(!book.needs_flow("a"), "videonya sudah diunduh");
        book.items.insert("2".into(), item(Stage::Queued, "a"));
        assert!(book.needs_flow("a") && !book.needs_flow("b"));
        book.items.insert("2".into(), Item { goal: Goal::Image, ..item(Stage::Queued, "a") });
        assert!(!book.needs_flow("a"), "gambar saja tidak memakai Flow");
        book.items.insert("2".into(), item(Stage::Review, "a"));
        book.items.insert("3".into(), Item { twin: "2".into(), ..item(Stage::Queued, "a") });
        assert!(!book.needs_flow("a"), "menunggu persetujuan pengguna");
    }

    #[test]
    fn studio_quota_stops_the_queue_but_a_bad_photo_does_not() {
        assert!(matches!(studio_trouble("Kuota habis"), Trouble::Pause(_)));
        assert!(matches!(studio_trouble("Wajah tidak ditemukan"), Trouble::Fail(_)));
    }
}
