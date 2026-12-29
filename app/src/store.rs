//! Data panel: akun, konten uji, daftar langkah, dan teks tombol yang sudah dipakai.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Account {
    pub id: String,
    pub name: String,
    /// Kosong berarti fanspage Facebook di Chrome, "tiktok" dan "shopee" berarti aplikasi itu di HP
    pub kind: String,
    /// Alamat fanspage, atau username TikTok dan Shopee tanpa @
    pub page: String,
    /// Nomor seri ADB
    pub serial: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Draft {
    /// Video yang sedang dipilih
    pub video: String,
    pub button: String,
    #[serde(flatten)]
    old: Content,
}

/// Konten satu bisnis dari folder berisi video dan `jadwal.xlsx`.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub folder: String,
    /// Fanspage tujuan dan tugasnya
    pub account: String,
    pub task: String,
}

/// Isi posting satu video.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Content {
    pub caption: String,
    pub link: String,
    pub hashtag: String,
    /// Kata kunci pencarian produk di TikTok. Kosong berarti diambil dari judulnya.
    pub keyword: String,
    /// Teks tombol khusus video ini dari Excel. Kosong berarti memakai teks yang berlaku untuk semua video.
    pub own_button: String,
}

/// Daftar langkah yang disimpan dengan nama.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Task {
    pub id: String,
    pub name: String,
    /// Sama dengan `Account::kind`
    pub kind: String,
    /// Langkahnya tidak boleh diubah sampai kuncinya dibuka.
    pub locked: bool,
    pub steps: Vec<Step>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Step {
    pub id: String,
    pub label: String,
    /// Chrome dan HP: click, type, wait, key, delay, publish, halt, repeat, note. Chrome saja: open, upload, window.
    /// HP saja: send, share, app, scroll, if, endif.
    pub action: String,
    /// Chrome: xpath, css, text, contains. HP: text, contains, id, point.
    pub by: String,
    pub target: String,
    /// Teks acuan di HP: dipilih sasaran yang paling dekat di bawahnya
    pub near: String,
    pub value: String,
    /// Grup langkah: ID pemisah yang menjadi kepalanya. Kepala grup berisi ID-nya sendiri. Hanya untuk tampilan.
    pub group: String,
    /// Hanya untuk aksi repeat: ID langkah pertama yang diulang. Berapa kalinya ada di `value`, misalnya "8" atau "6-10".
    pub start: String,
    /// Hanya untuk aksi scroll: berapa kali digulir, seperti isi repeat. Kosong, 0, atau 1 berarti sekali.
    pub times: String,
    /// Hanya untuk aksi scroll yang diulang: jeda di antara dua guliran, ditulis seperti aksi delay. Boleh kosong.
    pub rest: String,
    /// Detik
    pub timeout: f64,
    pub optional: bool,
    pub off: bool,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Data {
    pub accounts: Vec<Account>,
    pub current: String,
    pub draft: Draft,
    pub tasks: Vec<Task>,
    /// Tugas yang sedang dibuka
    pub task: String,
    /// Isi yang diubah di panel, menurut lokasi video. Didahulukan dari isi Rupa Studio.
    pub contents: BTreeMap<String, Content>,
    /// Salinan terakhir dari Rupa Studio menurut `rupa::key`, supaya tetap ada saat servernya mati.
    pub rupa: BTreeMap<String, crate::rupa::Product>,
    pub folder: String,
    pub sources: Vec<Source>,
    /// Sumber yang sedang dibuka di tab Konten. Kosong berarti Rupa Studio.
    pub source: String,
    /// Salinan terakhir isi Excel menurut `rupa::key`. Didahulukan dari isi lain.
    pub sheets: BTreeMap<String, Content>,
    /// Jalankan tugas dengan jendela Chrome tersembunyi.
    pub hidden: bool,
    pub postings: Vec<crate::posting::Posting>,
    /// Ringkasan jadwal yang belum ditutup pengguna, yang terbaru di belakang
    pub reports: Vec<crate::posting::Report>,
    /// Tujuan terakhir menurut subfolder konten: akun dan tugasnya
    pub targets: BTreeMap<String, Vec<crate::posting::Target>>,
    /// Jeda acak antar posting yang terakhir dipakai, menit
    pub gap: [u32; 2],
    /// Template waktu posting. `None` berarti belum pernah diisi, jadi diberi contoh; daftar kosong berarti sengaja dihapus.
    pub slots: Option<Vec<Slots>>,
    /// Template yang terakhir dipakai. Kosong berarti jeda acak.
    pub plan: String,
    /// Bentuk lama: satu daftar langkah. Hanya dibaca, untuk dipindahkan ke `tasks`.
    #[serde(skip_serializing)]
    steps: Vec<Step>,
    /// Hasil pilihan acak per akun dan langkah, yang terbaru di belakang.
    pub used: BTreeMap<String, Vec<String>>,
}

/// Jam posting dalam sehari, misalnya "08:00".
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Slots {
    pub id: String,
    pub name: String,
    pub times: Vec<String>,
}

impl Slots {
    /// Rapikan: jam diurutkan dan yang sama digabung.
    pub fn tidy(mut self) -> Result<Self, String> {
        self.name = self.name.trim().to_string();
        if self.name.is_empty() {
            return Err("Isi nama template.".into());
        }
        let good = |t: &String| {
            let part = |s: &str, max: u8| s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<u8>().is_ok_and(|n| n < max);
            t.split_once(':').is_some_and(|(h, m)| part(h, 24) && part(m, 60))
        };
        if self.times.is_empty() || !self.times.iter().all(good) {
            return Err("Isi semua jamnya, minimal satu.".into());
        }
        self.times.sort();
        self.times.dedup();
        if self.id.is_empty() {
            self.id = id();
        }
        Ok(self)
    }
}

pub struct Store {
    path: PathBuf,
    pub data: Data,
}

pub fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Dari tugas "Resl tes" di ekstensi. Langkah teks tombol dan Publikasikan belum punya sasaran: dipilih sekali di Chrome.
pub fn defaults() -> Vec<Step> {
    let step = |label: &str, action: &str, target: &str, value: &str, timeout: u32| Step {
        id: id(),
        label: label.into(),
        action: action.into(),
        by: "xpath".into(),
        target: target.into(),
        value: value.into(),
        timeout: timeout.into(),
        ..Default::default()
    };
    vec![
        step("Buka fanspage", "open", "", "{{fanspage}}", 45),
        step("Klik Reel", "click", "//div[@aria-label=\"Reel\"]", "", 20),
        step("Unggah video", "upload", "//span[normalize-space(text())=\"Upload\"]", "{{video}}", 20),
        step("Tunggu video terunggah", "wait", "//span[normalize-space(text())=\"Checking for copyrighted content\"]", "", 300),
        step("Next pertama", "click", "//span[normalize-space(text())=\"Next\"]", "", 60),
        step("Next kedua", "click", "//span[normalize-space(text())=\"Next\"]", "", 60),
        step("Tulis caption", "type", "//div[@aria-label=\"Describe your reel...\"]", "{{caption}}\n{{link}}\n{{hashtag}}", 30),
        step("Buka ubah teks tombol", "click", "", "", 30),
        step("Isi teks tombol", "type", "", "{{teks_tombol}}", 20),
        step("Publikasikan", "publish", "", "", 60),
    ]
}

/// Pasangan "Bila muncul" dan "Akhir bagian", menurut nomor urut langkah. Tidak boleh bersarang.
pub fn sections(steps: &[Step]) -> Result<BTreeMap<usize, usize>, String> {
    let mut ends = BTreeMap::new();
    let mut start: Option<usize> = None;
    for (index, step) in steps.iter().enumerate() {
        match (step.action.as_str(), start) {
            ("if", None) => start = Some(index),
            ("endif", Some(from)) => {
                ends.insert(from, index);
                start = None;
            }
            ("endif", None) => return Err(format!("Langkah {}: \"Akhir bagian\" tanpa \"Bila muncul\" di atasnya.", index + 1)),
            _ => {}
        }
        if let ("if", Some(from)) = (step.action.as_str(), start.filter(|from| *from != index)) {
            return Err(format!("Langkah {} belum punya \"Akhir bagian\".", from + 1));
        }
    }
    match start {
        Some(from) => Err(format!("Langkah {} belum punya \"Akhir bagian\".", from + 1)),
        None => Ok(ends),
    }
}

/// Langkah `start` sampai tepat sebelum `end` diulang. `end` adalah langkah Ulangi-nya.
struct Loop {
    start: usize,
    end: usize,
    text: String,
}

fn loops(steps: &[Step]) -> Result<Vec<Loop>, String> {
    let ends = sections(steps)?;
    let mut list: Vec<Loop> = Vec::new();
    for (end, step) in steps.iter().enumerate().filter(|(_, s)| s.action == "repeat" && !s.off) {
        let wrong = |text: &str| Err(format!("Langkah {} (Ulangi): {text}", end + 1));
        let Some(start) = steps[..end].iter().position(|s| !step.start.is_empty() && s.id == step.start) else {
            return wrong("langkah awalnya belum dipilih, atau tidak lagi berada di atasnya.");
        };
        if let Err(error) = crate::template::rounds(&step.value) {
            return wrong(&error);
        }
        if steps[start..end].iter().any(|s| s.action == "publish" && !s.off) {
            return wrong("Publikasikan tidak boleh ikut diulang, supaya videonya tidak terposting dua kali.");
        }
        if list.last().is_some_and(|l| l.end >= start) {
            return wrong("langkah yang diulang tidak boleh berisi Ulangi lain.");
        }
        let inside = |at: usize| (start..end).contains(&at);
        if ends.iter().any(|(from, to)| inside(*from) != inside(*to) && !(*from < start && *to > end)) {
            return wrong("\"Bila muncul\" dan \"Akhir bagian\" harus ikut diulang dua-duanya, atau tidak sama sekali.");
        }
        list.push(Loop { start, end, text: step.value.clone() });
    }
    Ok(list)
}

/// Pastikan semua langkah Ulangi, dan Gulir yang diulang, bisa dijalankan.
pub fn check_loops(steps: &[Step]) -> Result<(), String> {
    loops(steps)?;
    for (index, step) in steps.iter().enumerate().filter(|(_, s)| s.action == "scroll" && !s.off) {
        let rest = if step.rest.trim().is_empty() { Ok(0.0) } else { crate::template::seconds(&step.rest) };
        crate::template::rounds(&step.times).and(rest.map(|_| 0)).map_err(|e| format!("Langkah {} (Gulir): {e}", index + 1))?;
    }
    Ok(())
}

/// Putaran yang sedang berjalan.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Round {
    pub start: usize,
    /// Langkah Ulangi-nya
    pub end: usize,
    pub now: u32,
    pub total: u32,
}

/// Urutan langkah yang dijalankan, termasuk yang diulang.
pub struct Course {
    next: usize,
    end: usize,
    loops: Vec<Loop>,
    pub round: Option<Round>,
}

impl Course {
    /// Mulai dari langkah `from`. Mulai di tengah rentang yang diulang dihitung sebagai putaran pertamanya.
    pub fn new(steps: &[Step], from: usize, only: bool) -> Result<Self, String> {
        let loops = if only { Vec::new() } else { loops(steps)? };
        Ok(Course { next: from, end: if only { steps.len().min(from + 1) } else { steps.len() }, loops, round: None })
    }

    /// Lanjut ke langkah `to`, melewati yang di antaranya.
    pub fn skip(&mut self, to: usize) {
        self.next = self.next.max(to);
    }

    pub fn step(&mut self) -> Result<Option<usize>, String> {
        loop {
            match &mut self.round {
                Some(round) if self.next >= round.end => {
                    if round.now < round.total {
                        round.now += 1;
                        self.next = round.start;
                    } else {
                        self.round = None;
                    }
                    continue;
                }
                Some(_) => {}
                None => {
                    if let Some(found) = self.loops.iter().find(|l| (l.start..l.end).contains(&self.next)) {
                        self.round = Some(Round { start: found.start, end: found.end, now: 1, total: crate::template::rounds(&found.text)? });
                    }
                }
            }
            if self.next >= self.end {
                return Ok(None);
            }
            self.next += 1;
            return Ok(Some(self.next - 1));
        }
    }
}

/// Beri ID baru ke semua langkah salinan, dan arahkan grupnya ke kepala yang baru.
pub fn renew(steps: &mut [Step]) {
    let old: Vec<String> = steps.iter().map(|s| s.id.clone()).collect();
    steps.iter_mut().for_each(|s| s.id = id());
    let new: BTreeMap<String, String> = old.into_iter().zip(steps.iter().map(|s| s.id.clone())).filter(|(old, _)| !old.is_empty()).collect();
    for step in steps {
        for link in [&mut step.group, &mut step.start] {
            *link = new.get(link).cloned().unwrap_or_default();
        }
    }
}

/// Isi langkah "Jendela Chrome" yang menampilkan jendelanya. Selain ini berarti menyembunyikan.
pub const SHOW: &str = "Tampilkan";

/// Keadaan jendela Chrome saat tugas dimulai dari langkah `from`: menurut langkah "Jendela Chrome" terakhir sebelumnya,
/// atau yang tepat di awal, supaya jendelanya tidak sempat tampil. Tanpa langkah itu mengikuti pilihan umum.
pub fn starts_hidden(steps: &[Step], from: usize, usual: bool) -> bool {
    let used = |s: &&Step| !s.off && s.action != "note";
    let first = steps.iter().skip(from).find(used).filter(|s| s.action == "window");
    let before = steps.iter().take(from).rev().find(|s| !s.off && s.action == "window");
    first.or(before).map_or(usual, |s| s.value != SHOW)
}

/// Langkah bawaan untuk satu jenis tujuan.
pub fn starter(kind: &str) -> (&'static str, Vec<Step>) {
    match kind {
        "tiktok" => ("Posting TikTok", crate::phone::tiktok()),
        "shopee" => ("Posting Shopee Video", crate::phone::shopee()),
        _ => ("Upload Reels Facebook", defaults()),
    }
}

impl Data {
    /// Jenis akun yang sedang dipilih.
    pub fn kind(&self) -> String {
        self.accounts.iter().find(|a| a.id == self.current).map(|a| a.kind.clone()).unwrap_or_default()
    }

    /// Buka tugas yang cocok dengan jenis akun yang dipilih; dibuatkan bila belum ada.
    pub fn align(&mut self) {
        let kind = self.kind();
        if self.tasks.iter().any(|t| t.id == self.task && t.kind == kind) {
            return;
        }
        if !self.tasks.iter().any(|t| t.kind == kind) {
            let (name, steps) = starter(&kind);
            self.tasks.push(Task { id: id(), name: name.into(), kind: kind.clone(), steps, ..Default::default() });
        }
        self.task = self.tasks.iter().find(|t| t.kind == kind).map(|t| t.id.clone()).unwrap_or_default();
    }

    /// Judul produk dari Rupa Studio untuk satu video.
    pub fn title(&self, video: &str) -> String {
        // Video yang belum dipasang di Rupa Studio memakai nama yang diketik sendiri.
        self.rupa.get(&crate::rupa::key(video)).map(|p| p.title.clone()).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| self.content(video).keyword.trim().into())
    }

    /// Lengkapi data baru, atau pindahkan data versi pertama (satu daftar langkah, satu caption).
    fn upgrade(&mut self) {
        if self.tasks.is_empty() {
            let old = std::mem::take(&mut self.steps);
            let steps = if old.is_empty() { defaults() } else { old };
            self.tasks.push(Task { id: id(), name: "Upload Reels Facebook".into(), steps, ..Default::default() });
        }
        self.tasks.iter_mut().for_each(Task::renew);
        self.align();
        let old = std::mem::take(&mut self.draft.old);
        if !self.draft.video.is_empty() && !(old.caption.is_empty() && old.link.is_empty() && old.hashtag.is_empty()) {
            self.contents.entry(self.draft.video.clone()).or_insert(old);
        }
        if self.gap == [0, 0] {
            self.gap = [20, 40];
        }
        if self.slots.is_none() {
            let made = |name: &str, times: &[&str]| Slots { id: id(), name: name.into(), times: times.iter().map(|t| t.to_string()).collect() };
            let slots = vec![made("Sehari 2x", &["11:00", "19:00"]), made("Sehari 3x", &["08:00", "12:00", "19:00"])];
            self.plan = slots[1].id.clone();
            self.slots = Some(slots);
        }
        if self.folder.is_empty() {
            self.folder = r"D:\Konten\Siap Posting".into();
        }
    }

    pub fn content(&self, video: &str) -> Content {
        if let Some(content) = self.sheets.get(&crate::rupa::key(video)) {
            return content.clone();
        }
        let from = || self.rupa.get(&crate::rupa::key(video)).map(|p| p.content.clone());
        self.contents.get(video).cloned().or_else(from).unwrap_or_default()
    }

    /// Pola teks tombol untuk satu video.
    pub fn button(&self, video: &str) -> String {
        Some(self.content(video).own_button).filter(|b| !b.trim().is_empty()).unwrap_or_else(|| self.draft.button.clone())
    }

    /// Simpan perubahan di panel. Isi yang sama dengan Rupa Studio tidak disimpan, supaya tetap mengikuti sumbernya.
    pub fn set_content(&mut self, video: String, content: Content) {
        self.contents.remove(&video);
        if self.content(&video) != content {
            self.contents.insert(video, content);
        }
    }

    pub fn task(&mut self, id: &str) -> Result<&mut Task, String> {
        self.tasks.iter_mut().find(|t| t.id == id).ok_or_else(|| "Tugas tidak ditemukan.".into())
    }

    /// Tugas yang boleh diubah langkahnya.
    pub fn open_task(&mut self, id: &str) -> Result<&mut Task, String> {
        let task = self.task(id)?;
        if task.locked {
            return Err("Tugas ini terkunci. Buka gemboknya dulu.".into());
        }
        Ok(task)
    }
}

impl Task {
    /// Tugas TikTok lama selalu mengambil produk teratas, yang sering milik Showcase sendiri. Langkah yang masih bawaan diganti dengan "Pilih produk yang cocok".
    pub fn renew(&mut self) {
        const OLD: [(&str, &str, &str); 4] =
            [("click", "button_add_product", ""), ("click", "Tambah", "Tambahkan produk?"), ("wait", "edit_anchor_name_input", ""), ("wait", "{{awal_judul}}", "")];
        let same = |s: &Step, (action, target, near): (&str, &str, &str)| !s.off && s.action == action && s.target == target && s.near == near;
        if self.kind != "tiktok" {
            return;
        }
        if let Some(at) = self.steps.windows(4).position(|w| w.iter().zip(OLD).all(|(s, old)| same(s, old))) {
            // Langkah baru ini mengerjakan keempatnya: mengetuk, mengonfirmasi, menunggu, dan memeriksa nama.
            self.steps.drain(at + 1..at + 4);
            let step = &mut self.steps[at];
            (step.action, step.value, step.label) = ("product".into(), "{{judul}}".into(), "Pilih produk yang cocok".into());
        }
    }
}

impl Store {
    pub fn open(dir: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("state.json");
        let mut data: Data = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("{} rusak: {e}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let first = Account { id: id(), name: "Fanspage saya".into(), page: "https://www.facebook.com/".into(), ..Default::default() };
                Data {
                    current: first.id.clone(),
                    accounts: vec![first],
                    draft: Draft { button: "{{Cek harga|Lihat produk|Beli di sini}} {{sekarang|hari ini|yuk}}".into(), ..Default::default() },
                    ..Default::default()
                }
            }
            Err(e) => return Err(e.to_string()),
        };
        data.upgrade();
        let store = Store { path, data };
        store.save()?;
        Ok(store)
    }

    pub fn save(&self) -> Result<(), String> {
        let temp = self.path.with_extension("tmp");
        serde_json::to_vec_pretty(&self.data)
            .map_err(|e| e.to_string())
            .and_then(|bytes| std::fs::write(&temp, bytes).map_err(|e| e.to_string()))
            .and_then(|_| std::fs::rename(&temp, &self.path).map_err(|e| e.to_string()))
            .map_err(|e| format!("Data tidak tersimpan: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_version_data_moves_to_a_task() {
        let old = r#"{"accounts":[{"id":"a","name":"X","page":"p"}],"current":"a","draft":{"video":"v.mp4","caption":"isi","link":"l","hashtag":"","button":"b"},
            "steps":[{"id":"1","label":"Satu","action":"click","target":"//a"}],"used":{"a":["x"]}}"#;
        let mut data: Data = serde_json::from_str(old).unwrap();
        data.upgrade();
        let mut data: Data = serde_json::from_slice(&serde_json::to_vec(&data).unwrap()).unwrap();
        data.upgrade();
        assert_eq!((data.tasks.len(), data.tasks[0].steps[0].target.as_str()), (1, "//a"));
        assert_eq!((data.contents["v.mp4"].caption.as_str(), data.draft.button.as_str()), ("isi", "b"));
        assert_eq!((data.accounts.len(), data.used["a"].len(), data.task == data.tasks[0].id), (1, 1, true));
    }

    #[test]
    fn each_kind_of_account_opens_its_own_tasks() {
        let account = |id: &str, kind: &str| Account { id: id.into(), kind: kind.into(), ..Default::default() };
        let mut data = Data { accounts: vec![account("f", ""), account("t", "tiktok")], current: "f".into(), ..Default::default() };
        data.upgrade();
        let reels = data.task.clone();
        data.current = "t".into();
        data.align();
        assert_eq!((data.tasks.len(), data.task != reels), (2, true));
        data.current = "f".into();
        data.align();
        assert_eq!((data.tasks.len(), data.task == reels), (2, true));
    }

    #[test]
    fn sections_must_be_paired() {
        let steps = |list: &[&str]| list.iter().map(|a| Step { action: a.to_string(), ..Default::default() }).collect::<Vec<_>>();
        assert_eq!(sections(&steps(&["click", "if", "click", "endif", "if", "endif"])).unwrap(), BTreeMap::from([(1, 3), (4, 5)]));
        for bad in [&["if"][..], &["endif"], &["if", "if", "endif"], &["if", "endif", "endif"]] {
            assert!(sections(&steps(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn repeat_runs_the_steps_above_it_in_rounds() {
        let step = |id: &str, action: &str| Step { id: id.into(), action: action.into(), ..Default::default() };
        let again = |start: &str, times: &str| Step { start: start.into(), value: times.into(), ..step("r", "repeat") };
        let order = |steps: &[Step], from: usize, only: bool| {
            let mut course = Course::new(steps, from, only).unwrap();
            let mut out = Vec::new();
            while let Some(index) = course.step().unwrap() {
                out.push((index, course.round.map_or(0, |r| r.now)));
            }
            out
        };
        let mut steps = vec![step("a", "click"), step("b", "delay"), step("c", "scroll"), again("b", "3"), step("d", "home")];
        assert_eq!(order(&steps, 0, false), [(0, 0), (1, 1), (2, 1), (1, 2), (2, 2), (1, 3), (2, 3), (3, 0), (4, 0)]);
        assert_eq!(order(&steps, 2, false), [(2, 1), (1, 2), (2, 2), (1, 3), (2, 3), (3, 0), (4, 0)], "mulai di tengah");
        assert_eq!(order(&steps, 3, false), [(3, 0), (4, 0)], "mulai dari Ulangi-nya");
        assert_eq!(order(&steps, 1, true), [(1, 0)], "satu langkah saja");
        assert_eq!(order(&steps[..4], 1, false).len(), 7, "Ulangi di akhir tugas");
        for once in ["", " ", "0", "1"] {
            steps[3].value = once.into();
            assert_eq!(order(&steps, 0, false).iter().map(|x| x.0).collect::<Vec<_>>(), [0, 1, 2, 3, 4], "{once:?}");
        }
        // Grup tidak berpengaruh, walau rentangnya melewati batas grup.
        steps[3].value = "2".into();
        steps[1].group = "g".into();
        assert_eq!(order(&steps, 0, false).len(), 7);
        steps[3].off = true;
        assert_eq!(order(&steps, 0, false).len(), 5, "Ulangi dimatikan");
        // Dua Ulangi berurutan masing-masing punya rentang sendiri.
        let two = [step("a", "delay"), again("a", "2"), step("b", "scroll"), again("b", "2")];
        assert_eq!(order(&two, 0, false).iter().map(|x| x.0).collect::<Vec<_>>(), [0, 0, 1, 2, 2, 3]);

        // "Bila muncul" di dalamnya dilewati sampai akhir bagiannya saja, lalu putaran berikutnya mencobanya lagi.
        let skipping = |steps: &[Step], at: usize, to: usize| {
            let mut course = Course::new(steps, 0, false).unwrap();
            let mut seen = Vec::new();
            while let Some(index) = course.step().unwrap() {
                seen.push(index);
                if index == at {
                    course.skip(to);
                }
            }
            seen
        };
        assert_eq!(skipping(&[step("i", "if"), step("x", "click"), step("e", "endif"), step("y", "scroll"), again("i", "2")], 0, 2), [0, 2, 3, 0, 2, 3, 4]);
        assert_eq!(skipping(&[step("i", "if"), step("x", "click"), again("x", "4"), step("e", "endif"), step("y", "home")], 0, 3), [0, 3, 4]);

        let error = |steps: &[Step]| check_loops(steps).unwrap_err();
        let scroll = |times: &str, rest: &str| [Step { times: times.into(), rest: rest.into(), ..step("s", "scroll") }];
        assert!(["", "0", "8", "6-10"].iter().all(|t| check_loops(&scroll(t, "")).is_ok() && check_loops(&scroll(t, "5-15")).is_ok()));
        assert!(error(&scroll("x", "")).contains("Gulir") && error(&scroll("3", "x")).contains("Isi jeda"));
        assert!(error(&[step("a", "delay"), again("a", "banyak")]).contains("tidak dikenal"));
        assert!(error(&[step("a", "delay"), again("", "2")]).contains("belum dipilih"));
        assert!(error(&[again("a", "2"), step("a", "delay")]).contains("belum dipilih"));
        assert!(error(&[step("p", "publish"), step("a", "delay"), again("p", "2")]).contains("Publikasikan"));
        assert!(error(&[step("a", "delay"), again("a", "2"), step("b", "delay"), again("a", "2")]).contains("Ulangi lain"));
        assert!(error(&[step("i", "if"), step("a", "delay"), step("e", "endif"), again("a", "2")]).contains("dua-duanya"));

        // Salinan menunjuk langkah awalnya sendiri.
        let mut copy = vec![step("a", "delay"), again("a", "2"), again("hilang", "2")];
        renew(&mut copy);
        assert!(copy[1].start == copy[0].id && copy[0].id != "a" && copy[2].start.is_empty());
    }

    #[test]
    fn locked_task_refuses_changes() {
        let mut data = Data::default();
        data.upgrade();
        let id = data.task.clone();
        assert!(data.open_task(&id).is_ok());
        data.task(&id).unwrap().locked = true;
        let mut data: Data = serde_json::from_slice(&serde_json::to_vec(&data).unwrap()).unwrap();
        assert!(data.open_task(&id).is_err());
    }

    #[test]
    fn panel_edits_win_until_reverted() {
        let text = |t: &str| Content { caption: t.into(), ..Default::default() };
        let mut data = Data::default();
        let product = |t: &str| crate::rupa::Product { content: text(t), ..Default::default() };
        data.rupa.insert(crate::rupa::key("D:\\V.mp4"), product("rupa"));
        data.set_content("D:\\V.mp4".into(), text("rupa"));
        assert!(data.contents.is_empty());
        data.set_content("D:\\V.mp4".into(), text("panel"));
        data.rupa.insert(crate::rupa::key("D:\\V.mp4"), product("rupa baru"));
        assert_eq!(data.content("D:\\V.mp4").caption, "panel");
        data.set_content("D:\\V.mp4".into(), text("rupa baru"));
        assert!(data.contents.is_empty());
        assert_eq!(data.content("d:\\v.mp4").caption, "rupa baru");
        data.set_content("D:\\V.mp4".into(), text("panel"));
        data.sheets.insert(crate::rupa::key("D:\\V.mp4"), text("excel"));
        assert_eq!(data.content("d:\\v.mp4").caption, "excel", "isi Excel didahulukan");
    }

    #[test]
    fn chrome_window_follows_the_task_step() {
        let step = |action: &str, value: &str| Step { action: action.into(), value: value.into(), ..Default::default() };
        let list = [step("note", ""), step("window", "Sembunyikan"), step("open", ""), step("window", SHOW), step("click", "")];
        assert!(starts_hidden(&list, 0, false));
        assert!(starts_hidden(&list, 2, false));
        assert!(!starts_hidden(&list, 4, true));
        assert!(!starts_hidden(&list[2..], 0, false) && starts_hidden(&list[2..], 0, true), "yang di tengah belum berlaku di awal");
        assert!(!starts_hidden(&[Step { off: true, ..step("window", "") }], 0, false));
    }
}
