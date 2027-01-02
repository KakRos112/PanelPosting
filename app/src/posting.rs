//! Antrean posting: isi yang dikunci saat dibuat, jadwal, dan status. Tidak menyentuh Chrome.

use crate::store::{id, sections, Content, Data, Task};
use crate::template;
use serde::{Deserialize, Serialize};

/// Jadwal yang terlewat lebih lama dari ini (PC atau panel mati) menunggu keputusan pengguna, supaya tidak terposting beruntun.
const LATE: u64 = 5 * 60_000;
const MINUTE: u64 = 60_000;

#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Waiting,
    /// Langkah sebelum Publish sedang berjalan
    Running,
    /// Tombol Publish sudah atau sedang ditekan, hasilnya belum diketahui
    Publishing,
    Posted,
    /// Pasti belum terposting
    Failed,
    /// Mungkin sudah terposting. Tidak pernah diulang otomatis.
    Check,
    Missed,
}
use Status::*;

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Posting {
    pub id: String,
    pub account: String,
    pub task: String,
    pub video: String,
    pub content: Content,
    /// Judul produk, dipakai untuk mencarinya di TikTok
    pub title: String,
    pub button: String,
    pub status: Status,
    /// Jadwal, milidetik sejak 1970
    pub time: u64,
    /// Waktu selesai
    pub done: u64,
    pub note: String,
    pub shot: String,
    /// Diminta mulai saat itu juga, bukan dari jadwal. Hasilnya tidak masuk ringkasan.
    pub manual: bool,
    /// Hasilnya belum masuk ringkasan
    pub tell: bool,
}

/// Hasil satu rombongan jadwal. Statusnya dibaca dari postingnya, supaya ikut berubah saat dicoba lagi atau ditandai.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Report {
    /// Waktu selesai, sekaligus tanda pengenalnya
    pub time: u64,
    pub ids: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Target {
    pub account: String,
    pub task: String,
}

#[derive(Deserialize)]
pub struct New {
    pub videos: Vec<String>,
    pub targets: Vec<Target>,
    /// Subfolder konten; tujuannya diingat untuk folder ini. Kosong bila videonya dari beberapa folder.
    pub group: Option<String>,
    /// Kosong berarti sekarang
    pub time: Option<u64>,
    /// Jeda acak antar video, menit
    pub gap: [u32; 2],
    /// Jam tiap video menurut template waktu, seurutan `videos`. Kosong berarti memakai `time` dan `gap`.
    #[serde(default)]
    pub times: Vec<u64>,
    /// Template yang dipakai, diingat untuk jadwal berikutnya. `None` untuk posting sekarang.
    #[serde(default)]
    pub plan: Option<String>,
    /// Buat juga untuk tujuan yang sudah pernah menerima video itu
    pub again: bool,
}

/// Tugas yang bisa memposting: tepat satu langkah Publikasikan, tanpa Berhenti di depannya, semua sasaran terisi.
pub fn check(task: &Task) -> Result<(), String> {
    let steps: Vec<_> = task.steps.iter().filter(|s| !s.off && s.action != "note").collect();
    let publish: Vec<usize> = (0..steps.len()).filter(|&i| steps[i].action == "publish").collect();
    let &[at] = publish.as_slice() else {
        return Err(if publish.is_empty() {
            format!("Tugas \"{}\" belum punya langkah Publikasikan. Ubah aksi langkah Berhenti menjadi Publikasikan, lalu pilih tombol Post di Chrome.", task.name)
        } else {
            format!("Tugas \"{}\" punya lebih dari satu langkah Publikasikan.", task.name)
        });
    };
    let ends = sections(&task.steps)?;
    if task.steps.iter().position(|s| s.id == steps[at].id && s.action == "publish").is_some_and(|i| ends.iter().any(|(a, b)| (*a..*b).contains(&i))) {
        return Err("Langkah Publikasikan tidak boleh berada di dalam bagian \"Bila muncul\".".into());
    }
    crate::store::check_loops(&task.steps)?;
    let phone = !task.kind.is_empty();
    // Di HP, Berhenti yang punya sasaran hanya berhenti bila sasarannya muncul.
    if let Some(step) = steps[..at].iter().find(|s| s.action == "halt" && !(phone && !s.target.trim().is_empty())) {
        return Err(format!("Langkah \"{}\" menghentikan tugas sebelum Publikasikan. Matikan atau hapus dulu.", step.label));
    }
    if let Some(step) = steps[..at].iter().find(|s| s.action == "close" && !phone) {
        return Err(format!("Langkah \"{}\" menutup browser sebelum Publikasikan. Pindahkan ke bawahnya.", step.label));
    }
    // Isian dengan variabel atau pilihan {{A|B}} baru diketahui saat berjalan.
    if let Some((step, error)) = steps.iter().filter(|s| s.action == "delay" && !s.value.contains("{{")).find_map(|s| crate::template::seconds(&s.value).err().map(|e| (s, e))) {
        return Err(format!("Langkah \"{}\": {error}", step.label));
    }
    let needs: &[&str] = if phone { &["click", "wait", "publish", "if", "product"] } else { &["click", "type", "upload", "wait", "publish"] };
    match steps.iter().find(|s| needs.contains(&s.action.as_str()) && s.target.trim().is_empty()) {
        Some(step) => Err(format!("Sasaran langkah \"{}\" belum dipilih.", step.label)),
        None => Ok(()),
    }
}

fn name(path: &str) -> String {
    std::path::Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn names(list: &[&String]) -> String {
    let more = if list.len() > 3 { format!(" dan {} lainnya", list.len() - 3) } else { String::new() };
    format!("{}{more}", list.iter().take(3).map(|v| name(v)).collect::<Vec<_>>().join(", "))
}

/// Buat posting untuk tiap video ke tiap tujuan. Yang sudah ada di suatu tujuan dilewati, kecuali `again`.
pub fn add(data: &mut Data, new: New, now: u64) -> Result<(), String> {
    if new.videos.is_empty() {
        return Err("Pilih video dulu.".into());
    }
    if new.targets.is_empty() {
        return Err("Centang minimal satu tujuan.".into());
    }
    let fixed = !new.times.is_empty();
    if fixed && new.times.len() != new.videos.len() {
        return Err("Jumlah jam tidak sama dengan jumlah video.".into());
    }
    let [low, high] = new.gap;
    if !fixed && new.videos.len() > 1 && (low < 1 || high < low || high > 1440) {
        return Err("Jeda harus 1 sampai 1440 menit, dan angka kedua tidak boleh lebih kecil.".into());
    }
    let mut time = new.time.unwrap_or(now);
    if new.times.iter().copied().min().unwrap_or(time) + MINUTE < now {
        return Err("Jam itu sudah lewat.".into());
    }
    let gone: Vec<&String> = new.videos.iter().filter(|v| !std::path::Path::new(v).is_file()).collect();
    if !gone.is_empty() {
        return Err(format!("File tidak ditemukan: {}", names(&gone)));
    }
    let empty: Vec<&String> = new.videos.iter().filter(|v| data.content(v).caption.trim().is_empty()).collect();
    if !empty.is_empty() {
        return Err(format!("Belum ada caption: {}. Klik videonya di tab Konten, lalu isi caption di sebelah kiri.", names(&empty)));
    }
    let mut accounts = Vec::new();
    for target in &new.targets {
        let account = data.accounts.iter().find(|a| a.id == target.account).cloned().ok_or("Akun tidak ditemukan.")?;
        let task = data.task(&target.task)?;
        if task.kind != account.kind {
            return Err(format!("Tugas \"{}\" bukan untuk {}.", task.name, account.name));
        }
        check(task).map_err(|e| format!("{}: {e}", account.name))?;
        let loose: Vec<&String> = new.videos.iter().filter(|v| data.title(v).trim().is_empty()).collect();
        if account.kind == "tiktok" && !loose.is_empty() {
            return Err(format!("Nama produknya belum ada, jadi tidak bisa dicari di TikTok: {}. Isi Kata kunci cari produk di sebelah kiri, atau pasang videonya ke produk di Rupa Studio.", names(&loose)));
        }
        if account.kind == "shopee" && !loose.is_empty() {
            return Err(format!("Nama produknya belum ada, jadi tidak bisa dicocokkan di Shopee: {}. Pilih akun Shopee, lalu isi Nama produk di sebelah kiri, atau pasang videonya ke produk di Rupa Studio.", names(&loose)));
        }
        let bare: Vec<&String> = new.videos.iter().filter(|v| data.content(v).link.trim().is_empty()).collect();
        if account.kind == "shopee" && !bare.is_empty() {
            return Err(format!("Belum ada link afiliasinya, jadi tidak bisa ditautkan di Shopee: {}. Pilih akun Shopee, lalu isi Link afiliasi di sebelah kiri.", names(&bare)));
        }
        accounts.push(account);
    }
    let before = data.postings.len();
    for (at, video) in new.videos.iter().enumerate() {
        if fixed {
            time = new.times[at];
        }
        let pattern = template::choices(&data.button(video));
        let start = data.postings.len();
        for (target, account) in new.targets.iter().zip(&accounts) {
            let twice = data.postings.iter().any(|p| p.video == *video && p.account == account.id && !matches!(p.status, Failed | Missed));
            if twice && !new.again {
                continue;
            }
            let used = data.used.entry(account.id.clone()).or_default();
            let button = template::fill(&pattern, &template::Vars::new(), used)?;
            if account.kind == "tiktok" && button.chars().count() > crate::phone::CART {
                return Err(format!("Teks keranjang TikTok paling banyak {} karakter: {button}", crate::phone::CART));
            }
            if template::has_choice(&pattern) {
                used.retain(|t| *t != button);
                used.push(button.clone());
            }
            let (content, title) = (data.content(video), data.title(video));
            data.postings.push(Posting { id: id(), account: account.id.clone(), task: target.task.clone(), video: video.clone(), content, title, button, time, manual: time <= now, ..Default::default() });
        }
        if !fixed && data.postings.len() > start {
            let span = (high.saturating_sub(low) as u64 * MINUTE) as usize;
            time += low as u64 * MINUTE + template::random(span + 1) as u64;
        }
    }
    if data.postings.len() == before {
        return Err("Sudah diposting atau dijadwalkan ke semua tujuan yang dicentang.".into());
    }
    if !fixed {
        data.gap = new.gap;
    }
    if let Some(plan) = new.plan {
        data.plan = plan;
    }
    if let Some(group) = new.group {
        data.targets.insert(group, new.targets);
    }
    Ok(())
}

/// Tindakan pengguna atas satu posting. Yang mungkin sudah terposting harus ditandai dulu, tidak bisa langsung diulang.
pub fn act(data: &mut Data, id: &str, action: &str, time: Option<u64>, now: u64) -> Result<(), String> {
    let at = data.postings.iter().position(|p| p.id == id).ok_or("Posting tidak ditemukan.")?;
    let item = &mut data.postings[at];
    match (action, item.status) {
        (_, Running | Publishing) => return Err("Posting ini sedang berjalan.".into()),
        ("delete", _) => {
            data.postings.remove(at);
        }
        ("time", Waiting | Missed | Failed) => {
            let time = time.filter(|t| t + MINUTE >= now).ok_or("Jam itu sudah lewat.")?;
            *item = Posting { status: Waiting, time, done: 0, note: String::new(), shot: String::new(), manual: time <= now, tell: false, ..item.clone() };
        }
        ("posted", Check) => (item.status, item.note) = (Posted, "Ditandai berhasil olehmu.".into()),
        ("failed", Check) => (item.status, item.note) = (Failed, "Ditandai gagal olehmu.".into()),
        _ => return Err("Tindakan ini tidak berlaku untuk status sekarang.".into()),
    }
    Ok(())
}

/// Hapus beberapa posting dari daftar. Yang sedang berjalan dilewati.
pub fn remove(data: &mut Data, ids: &[String]) {
    data.postings.retain(|p| matches!(p.status, Running | Publishing) || !ids.contains(&p.id));
}

/// Posting sekarang untuk beberapa sekaligus, dikerjakan bergiliran. Yang sudah atau mungkin sudah terposting dilewati.
pub fn retry(data: &mut Data, ids: &[String], now: u64) -> Result<(), String> {
    let list: Vec<String> = data.postings.iter().filter(|p| matches!(p.status, Waiting | Missed | Failed) && ids.contains(&p.id)).map(|p| p.id.clone()).collect();
    if list.is_empty() {
        return Err("Tidak ada yang bisa diposting dari yang dicentang.".into());
    }
    list.iter().try_for_each(|id| act(data, id, "time", Some(now), now))
}

/// Kegagalan yang mungkin hilang bila dicoba lagi. Salah akun, produk yang memang tidak ada, dan langkah Berhenti hasilnya akan sama.
pub fn worth_again(error: &str) -> bool {
    !["Dihentikan.", "Berhenti di langkah", "login sebagai @", "Tidak ada produk yang", "Nama produknya kosong"].iter().any(|t| error.contains(t))
}

/// Sisa pekerjaan dari aplikasi yang ditutup di tengah jalan. Hasilnya true bila ada yang berubah.
pub fn recover(data: &mut Data, now: u64) -> bool {
    let mut any = false;
    for item in &mut data.postings {
        let (status, note) = match item.status {
            Running => (Failed, "Panel tertutup sebelum Publish ditekan."),
            Publishing => (Check, "Panel tertutup saat Publish ditekan. Periksa hasilnya."),
            _ => continue,
        };
        (item.status, item.note, item.done, any) = (status, note.into(), now, true);
    }
    any
}

/// Dipanggil saat aplikasi baru dibuka atau PC baru bangun.
pub fn miss(data: &mut Data, now: u64) -> bool {
    let mut any = false;
    for item in data.postings.iter_mut().filter(|p| p.status == Waiting && p.time + LATE < now) {
        (item.status, item.note, item.tell, any) = (Missed, "Panel atau PC mati saat jamnya tiba.".into(), !item.manual, true);
    }
    any
}

/// Jam posting berikutnya, bila tinggal paling lama `ahead` milidetik lagi.
pub fn soon(data: &Data, now: u64, ahead: u64) -> Option<u64> {
    data.postings.iter().filter(|p| p.status == Waiting && p.time > now && p.time <= now + ahead).map(|p| p.time).min()
}

pub fn due(data: &Data, now: u64) -> Option<&Posting> {
    data.postings.iter().filter(|p| p.status == Waiting && p.time <= now).min_by_key(|p| p.time)
}

/// Ada hasil jadwal yang belum diringkas, dan tidak ada posting lain yang berjalan atau mulai dalam semenit.
pub fn settled(data: &Data, now: u64) -> bool {
    let near = |p: &Posting| matches!(p.status, Running | Publishing) || (p.status == Waiting && p.time <= now + MINUTE);
    data.postings.iter().any(|p| p.tell) && !data.postings.iter().any(near)
}

/// Ringkas hasil yang belum diringkas. Ringkasan lama tetap disimpan hanya bila masih ada yang bermasalah.
pub fn report(data: &mut Data, now: u64) -> Report {
    let mut ids = Vec::new();
    for item in data.postings.iter_mut().filter(|p| p.tell) {
        item.tell = false;
        ids.push(item.id.clone());
    }
    let report = Report { time: now, ids };
    let postings = &data.postings;
    data.reports.retain(|r| postings.iter().any(|p| r.ids.contains(&p.id) && matches!(p.status, Failed | Check | Missed)));
    data.reports.push(report.clone());
    let extra = data.reports.len().saturating_sub(3);
    data.reports.drain(..extra);
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Account, Step};

    const NOW: u64 = 1_800_000_000_000;

    #[test]
    fn only_passing_trouble_is_tried_again() {
        assert!(worth_again("Tunggu beranda muncul: \"Beranda\" di dekat \"Toko\" tidak ada di layar HP setelah 20 detik."));
        assert!(worth_again("Username tidak terbaca di profil TikTok HP."));
        for text in ["Dihentikan.", "Berhenti di langkah 4 sebelum Publish.", "TikTok di HP login sebagai @a, bukan @b.", "Pilih produk yang cocok: Tidak ada produk yang sama atau sejenis dengan \"X\""] {
            assert!(!worth_again(text), "{text}");
        }
    }

    fn step(action: &str) -> Step {
        Step { action: action.into(), label: action.into(), target: "//a".into(), ..Default::default() }
    }

    fn data(video: &str) -> Data {
        let mut data = Data::default();
        data.accounts = vec![Account { id: "a".into(), ..Default::default() }];
        data.tasks = vec![Task { id: "t".into(), steps: vec![step("click"), step("publish")], ..Default::default() }];
        data.draft.button = "A|B|C".into();
        data.contents.insert(video.into(), Content { caption: "isi".into(), ..Default::default() });
        data
    }

    #[test]
    fn button_text_from_excel_wins_over_the_shared_one() {
        let dir = std::env::temp_dir().join(format!("panel-tombol-{}", id()));
        std::fs::create_dir_all(&dir).unwrap();
        let [own, shared] = ["a.mp4", "b.mp4"].map(|n| dir.join(n).display().to_string());
        let mut d = data(&shared);
        d.draft.button = "Umum".into();
        d.sheets.insert(crate::rupa::key(&own), Content { caption: "isi".into(), own_button: "Pesan terpal|Pesan terpal".into(), ..Default::default() });
        [&own, &shared].iter().for_each(|v| std::fs::write(v, "").unwrap());
        let made = add(&mut d, new(&[&own, &shared], false), NOW);
        std::fs::remove_dir_all(&dir).unwrap();
        made.unwrap();
        assert_eq!(d.postings.iter().map(|p| p.button.as_str()).collect::<Vec<_>>(), ["Pesan terpal", "Umum"]);
    }

    fn new(videos: &[&str], again: bool) -> New {
        New { videos: videos.iter().map(|v| v.to_string()).collect(), targets: vec![Target { account: "a".into(), task: "t".into() }], group: None, time: Some(NOW), gap: [20, 40], times: Vec::new(), plan: None, again }
    }

    fn video() -> String {
        std::env::current_exe().unwrap().display().to_string()
    }

    #[test]
    fn only_tasks_that_really_publish_are_accepted() {
        let task = |steps: Vec<Step>| check(&Task { steps, ..Default::default() });
        assert!(task(vec![step("click"), step("publish"), step("halt")]).is_ok());
        assert!(task(vec![step("click")]).unwrap_err().contains("belum punya"));
        assert!(task(vec![step("publish"), step("publish")]).is_err());
        assert!(task(vec![step("halt"), step("publish")]).unwrap_err().contains("menghentikan"));
        assert!(task(vec![Step { off: true, ..step("halt") }, step("publish")]).is_ok());
        assert!(task(vec![Step { target: " ".into(), ..step("publish") }]).unwrap_err().contains("Sasaran"));
    }

    #[test]
    fn phone_tasks_have_their_own_rules() {
        let task = |steps: Vec<Step>| check(&Task { kind: "tiktok".into(), steps, ..Default::default() });
        let id = |id: &str, step: Step| Step { id: id.into(), ..step };
        assert!(task(vec![step("halt"), step("publish")]).is_ok(), "berhenti bersyarat");
        assert!(task(vec![Step { target: "".into(), ..step("halt") }, step("publish")]).is_err());
        assert!(task(vec![Step { target: "".into(), ..step("type") }, step("publish")]).is_ok());
        assert!(task(vec![id("a", step("if")), id("b", step("publish")), id("c", step("endif"))]).unwrap_err().contains("di dalam"));
        assert!(task(vec![step("if"), step("publish")]).is_err());
        let again = Step { start: "p".into(), value: "2".into(), ..step("repeat") };
        assert!(task(vec![id("p", step("publish")), again.clone()]).unwrap_err().contains("terposting dua kali"));
        assert!(task(vec![step("publish"), id("p", step("scroll")), again]).is_ok());
    }

    #[test]
    fn tiktok_needs_a_product_and_the_right_task() {
        let video = video();
        let mut d = data(&video);
        d.accounts[0].kind = "tiktok".into();
        assert!(add(&mut d, new(&[&video], false), NOW).unwrap_err().contains("bukan untuk"));
        d.tasks[0].kind = "tiktok".into();
        assert!(add(&mut d, new(&[&video], false), NOW).unwrap_err().contains("Nama produknya"));
        d.contents.get_mut(&video).unwrap().keyword = "Tas biru".into();
        assert_eq!(d.title(&video), "Tas biru", "nama yang diketik cukup");
        d.rupa.insert(crate::rupa::key(&video), crate::rupa::Product { title: "Rok".into(), ..Default::default() });
        d.draft.button = "x".repeat(31);
        assert!(add(&mut d, new(&[&video], false), NOW).unwrap_err().contains("30"));
        d.draft.button = "A".into();
        add(&mut d, new(&[&video], false), NOW).unwrap();
        assert_eq!(d.postings[0].title, "Rok");
    }

    #[test]
    fn template_times_are_used_as_given() {
        let video = video();
        let mut d = data(&video);
        let with = |times: Vec<u64>| New { times, time: None, gap: [7, 7], plan: Some("p".into()), ..new(&[&video], false) };
        assert!(add(&mut d, with(vec![NOW, NOW]), NOW).is_err());
        assert!(add(&mut d, with(vec![NOW - 5 * MINUTE]), NOW).unwrap_err().contains("lewat"));
        add(&mut d, with(vec![NOW + 90 * MINUTE]), NOW).unwrap();
        assert_eq!((d.postings[0].time, d.plan.as_str()), (NOW + 90 * MINUTE, "p"));
        assert_ne!(d.gap, [7, 7]);
    }

    #[test]
    fn many_are_removed_but_never_a_running_one() {
        let item = |id: &str, status| Posting { id: id.into(), status, ..Default::default() };
        let mut d = data(&video());
        d.postings = vec![item("a", Failed), item("b", Running), item("c", Publishing), item("d", Waiting), item("e", Posted)];
        remove(&mut d, &["a", "b", "c", "d", "tidak ada"].map(String::from));
        assert_eq!(d.postings.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["b", "c", "e"]);
    }

    #[test]
    fn many_are_retried_but_never_a_possibly_posted_one() {
        let item = |id: &str, status| Posting { id: id.into(), status, time: 1, note: "x".into(), ..Default::default() };
        let mut d = data(&video());
        d.postings = vec![item("a", Failed), item("b", Check), item("c", Posted), item("d", Running), item("e", Missed), item("f", Failed)];
        retry(&mut d, &["a", "b", "c", "d", "e"].map(String::from), NOW).unwrap();
        assert_eq!(d.postings.iter().map(|p| p.status).collect::<Vec<_>>(), [Waiting, Check, Posted, Running, Waiting, Failed]);
        assert_eq!((d.postings[0].time, d.postings[0].note.as_str(), due(&d, NOW).unwrap().id.as_str()), (NOW, "", "a"));
        assert!(retry(&mut d, &["b", "c"].map(String::from), NOW).is_err());
    }

    #[test]
    fn a_batch_is_reported_once_when_all_of_it_ended() {
        let mut d = Data::default();
        let item = |id: &str, status, time, tell| Posting { id: id.into(), status, time, tell, ..Default::default() };
        d.postings = vec![item("a", Posted, NOW, true), item("b", Running, NOW, true), item("c", Waiting, NOW, false), item("d", Waiting, NOW + 3 * MINUTE, false)];
        assert!(!settled(&d, NOW));
        (d.postings[1].status, d.postings[1].tell) = (Failed, true);
        assert!(!settled(&d, NOW), "masih ada yang menunggu giliran");
        (d.postings[2].status, d.postings[2].tell) = (Check, true);
        assert!(settled(&d, NOW), "jadwal yang masih lama tidak ditunggu");
        assert_eq!(report(&mut d, NOW).ids, ["a", "b", "c"]);
        assert!(!settled(&d, NOW));

        // Ringkasan bermasalah bertahan; yang sudah beres hilang saat ada yang baru.
        (d.postings[3].status, d.postings[3].tell) = (Posted, true);
        report(&mut d, NOW + 1);
        assert_eq!(d.reports.len(), 2);
        (d.postings[1].status, d.postings[2].status, d.postings[3].tell) = (Posted, Posted, true);
        report(&mut d, NOW + 2);
        assert_eq!(d.reports.iter().map(|r| r.time).collect::<Vec<_>>(), [NOW + 2]);
    }

    #[test]
    fn only_scheduled_postings_are_reported() {
        let video = video();
        let mut d = data(&video);
        add(&mut d, New { time: None, ..new(&[&video], false) }, NOW).unwrap();
        add(&mut d, New { time: Some(NOW + MINUTE), ..new(&[&video], true) }, NOW).unwrap();
        assert_eq!(d.postings.iter().map(|p| p.manual).collect::<Vec<_>>(), [true, false]);
        miss(&mut d, NOW + 60 * MINUTE);
        assert_eq!(d.postings.iter().map(|p| p.tell).collect::<Vec<_>>(), [false, true]);
        let id = d.postings[1].id.clone();
        act(&mut d, &id, "time", Some(NOW), NOW).unwrap();
        assert!(d.postings[1].manual && !d.postings[1].tell);
    }

    #[test]
    fn only_the_near_schedule_is_announced() {
        let item = |status, time| Posting { status, time, ..Default::default() };
        let mut d = data(&video());
        d.postings = vec![item(Waiting, NOW), item(Failed, NOW + 2000), item(Waiting, NOW + 60_000), item(Waiting, NOW + 9000)];
        assert_eq!(soon(&d, NOW, 12_000), Some(NOW + 9000));
        assert_eq!(soon(&d, NOW + 9000, 12_000), None);
    }

    #[test]
    fn shopee_needs_the_affiliate_link() {
        let video = video();
        let mut d = data(&video);
        (d.accounts[0].kind, d.tasks[0].kind) = ("shopee".into(), "shopee".into());
        d.rupa.insert(crate::rupa::key(&video), crate::rupa::Product { title: "Rok".into(), ..Default::default() });
        assert!(add(&mut d, new(&[&video], false), NOW).unwrap_err().contains("link"));
        d.contents.get_mut(&video).unwrap().link = "https://s.shopee.co.id/a".into();
        add(&mut d, new(&[&video], false), NOW).unwrap();
    }

    #[test]
    fn one_video_goes_to_every_ticked_target_once() {
        let video = video();
        let mut d = data(&video);
        d.accounts.push(Account { id: "b".into(), ..Default::default() });
        add(&mut d, new(&[&video], false), NOW).unwrap();
        let both = || New { targets: ["a", "b"].map(|a| Target { account: a.into(), task: "t".into() }).into(), group: Some("risa".into()), ..new(&[&video], false) };
        add(&mut d, both(), NOW).unwrap();
        assert_eq!(d.postings.iter().map(|p| p.account.as_str()).collect::<Vec<_>>(), ["a", "b"], "yang sudah ada dilewati");
        assert_eq!(d.targets["risa"].len(), 2);
        assert!(add(&mut d, both(), NOW).unwrap_err().contains("Sudah"));
        add(&mut d, New { again: true, ..both() }, NOW).unwrap();
        assert_eq!((d.postings.len(), d.postings[2].time == d.postings[3].time), (4, true));
        assert!(add(&mut d, New { targets: vec![], ..both() }, NOW).is_err());
    }

    #[test]
    fn batches_are_spaced_and_content_is_frozen() {
        let video = video();
        let mut d = data(&video);
        add(&mut d, new(&[&video, &video, &video], true), NOW).unwrap();
        for pair in d.postings.windows(2) {
            assert!((20 * MINUTE..=40 * MINUTE).contains(&(pair[1].time - pair[0].time)));
        }
        let texts: std::collections::BTreeSet<_> = d.postings.iter().map(|p| p.button.clone()).collect();
        assert_eq!(texts.len(), 3, "teks tombol tidak berulang");
        d.set_content(video.clone(), Content { caption: "baru".into(), ..Default::default() });
        assert_eq!(d.postings[0].content.caption, "isi");
        assert!(add(&mut d, new(&[&video], false), NOW).unwrap_err().contains("Sudah"));
        assert!(add(&mut d, new(&[&video], true), NOW).is_ok());
        assert!(add(&mut d, New { time: Some(NOW - 10 * MINUTE), ..new(&[&video], true) }, NOW).is_err());
        assert!(add(&mut d, new(&["D:\\tidak-ada.mp4"], true), NOW).unwrap_err().contains("tidak ditemukan"));
    }

    #[test]
    fn unclear_results_are_never_repeated_by_themselves() {
        let video = video();
        let mut d = data(&video);
        add(&mut d, new(&[&video, &video, &video], true), NOW).unwrap();
        d.postings[0].status = Publishing;
        d.postings[1].status = Running;
        assert!(recover(&mut d, NOW));
        assert_eq!((d.postings[0].status, d.postings[1].status), (Check, Failed));
        let late = d.postings[2].time + LATE + 1;
        assert!(due(&d, late).is_some());
        assert!(miss(&mut d, late) && due(&d, late).is_none());

        let ids: Vec<String> = d.postings.iter().map(|p| p.id.clone()).collect();
        assert!(act(&mut d, &ids[0], "time", Some(late), late).is_err(), "Perlu dicek tidak bisa langsung diulang");
        act(&mut d, &ids[0], "failed", None, late).unwrap();
        act(&mut d, &ids[0], "time", Some(late), late).unwrap();
        assert_eq!(due(&d, late).unwrap().id, ids[0]);
        d.postings[0].status = Posted;
        assert!(act(&mut d, &ids[0], "time", Some(late), late).is_err());
        d.postings[1].status = Publishing;
        assert!(act(&mut d, &ids[1], "delete", None, late).is_err());
    }
}
