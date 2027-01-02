#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adb;
mod cdp;
mod chrome;
mod cookies;
mod cover;
mod engine;
mod flow;
mod log;
mod mirror;
mod notify;
mod ocr;
mod phone;
mod posting;
mod produce;
mod product;
mod runner;
mod rupa;
mod screen;
mod share;
mod sheet;
mod store;
mod template;
#[cfg(test)]
mod tests;
mod view;
mod window;

use log::{Entry, Log};
use posting::{New, Posting, Status};
use runner::{Done, Driver, Published, Runner};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use mirror::Mirror;
use store::{Account, Content, Data, Source, Step, Store, Task};
use tauri::ipc::{Channel, InvokeBody, InvokeResponseBody, Request};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

struct App {
    dir: PathBuf,
    store: Mutex<Store>,
    adb: adb::Adb,
    /// Layar HP yang sedang tampil di panel
    mirror: Mutex<Option<Arc<Mirror>>>,
    /// Satu pekerjaan Chrome atau HP dalam satu waktu.
    working: Mutex<()>,
    stop: AtomicBool,
    /// Diminta menjeda tugas; berlaku di antara dua langkah dan selama langkah Jeda
    pause: AtomicBool,
    job: Mutex<Job>,
    log: Mutex<Log>,
    view: Mutex<view::View>,
    /// Lapisan di atas Chrome selama tugas berjalan
    cover: Mutex<Option<Arc<cover::Pane>>>,
    /// Jendelanya sengaja dihancurkan; aplikasi tidak boleh ikut berhenti.
    in_tray: AtomicBool,
    /// Ringkasan yang diminta lewat klik notifikasi, sampai diambil tampilan
    wanted: Mutex<Option<u64>>,
    /// Produk baru dari ekstensi Shopee belum ditunjukkan di tab Studio
    arrived: AtomicBool,
    /// Alasan status belum bisa ditulis ke Excel, menurut ID sumber
    unwritten: Mutex<BTreeMap<String, String>>,
    /// Tab Produksi, dengan antrean dan jendela Chrome-nya sendiri
    engine: engine::Engine,
    studio: produce::Studio,
}

/// Tugas terakhir, dicatat supaya jendela yang dibuka lagi dari tray bisa menampilkannya.
#[derive(Serialize, Clone, Default)]
struct Job {
    running: bool,
    /// Sedang dijeda, jadi HP atau Chrome boleh dipakai
    paused: bool,
    /// ID tugasnya
    task: String,
    /// ID akunnya
    account: String,
    /// Nama video bila ini posting dari antrean
    title: String,
    results: BTreeMap<String, Value>,
    text: String,
    /// ok, fail, atau kosong bila dihentikan
    state: &'static str,
}
type Shared<'a> = State<'a, App>;

impl App {
    fn data(&self) -> Data {
        self.store.lock().unwrap().data.clone()
    }

    fn change(&self, edit: impl FnOnce(&mut Data) -> Result<(), String>) -> Result<Data, String> {
        let mut store = self.store.lock().unwrap();
        edit(&mut store.data)?;
        store.save()?;
        Ok(store.data.clone())
    }

    fn busy(&self) -> Result<MutexGuard<'_, ()>, String> {
        let guard = self.working.try_lock().map_err(|_| "Masih ada pekerjaan lain berjalan.".to_string())?;
        self.stop.store(false, Ordering::SeqCst);
        Ok(guard)
    }

    /// Untuk berpindah tampilan. Tugas yang berjalan memegang salinan akun dan langkahnya sendiri, jadi tidak ikut berpindah.
    fn look(&self) -> Result<Option<MutexGuard<'_, ()>>, String> {
        if self.job.lock().unwrap().running { Ok(None) } else { self.busy().map(Some) }
    }

    fn account(&self) -> Result<Account, String> {
        let data = self.data();
        data.accounts.into_iter().find(|a| a.id == data.current).ok_or_else(|| "Pilih akun dulu.".into())
    }

    /// Layar HP yang sedang tampil, untuk HP tertentu bila disebut.
    fn live(&self, serial: Option<&str>) -> Option<Arc<Mirror>> {
        let mirror = self.mirror.lock().unwrap().clone()?;
        (mirror.alive() && serial.is_none_or(|s| s == mirror.serial)).then_some(mirror)
    }

    /// Akun yang dipilih, bila memakai Chrome.
    fn chrome(&self) -> Result<Account, String> {
        self.account().and_then(|a| if a.kind.is_empty() { Ok(a) } else { Err("Akun ini memakai HP, bukan Chrome.".into()) })
    }

    /// Ubah satu posting, simpan ke disk, lalu kabari tampilan.
    fn posting(&self, handle: &AppHandle, id: &str, edit: impl FnOnce(&mut Posting)) -> Result<(), String> {
        let data = self.change(|d| {
            edit(d.postings.iter_mut().find(|p| p.id == id).ok_or("Posting tidak ditemukan.")?);
            Ok(())
        })?;
        postings_changed(handle, &data);
        Ok(())
    }

    fn note(&self, handle: &AppHandle, entry: Entry) {
        let task = if entry.task.is_empty() { self.job.lock().unwrap().task.clone() } else { entry.task.clone() };
        let entry = Entry { time: log::now(), task, ..entry };
        self.log.lock().unwrap().add(entry.clone());
        let _ = handle.emit("log", entry);
    }

    fn profile(&self, account: &Account) -> PathBuf {
        self.dir.join("chrome").join(&account.id)
    }

    fn saved_profile(&self, id: &str) -> Result<PathBuf, String> {
        let data = self.data();
        let account = data.accounts.iter().find(|a| a.id == id).ok_or("Akun tidak ditemukan.")?;
        Ok(self.profile(account))
    }
}

#[tauri::command(async)]
fn load(app: Shared) -> Data {
    app.data()
}

/// Simpan isi posting satu video dan pola teks tombol.
#[tauri::command(async)]
fn save_content(app: Shared, video: String, content: Content, button: String) -> Result<Data, String> {
    app.change(|d| {
        d.draft.button = button;
        if !video.is_empty() {
            d.set_content(video, content);
        }
        Ok(())
    })
}

/// Buang perubahan di panel, kembali memakai isi dari Rupa Studio.
#[tauri::command(async)]
fn revert_content(app: Shared, video: String) -> Result<Data, String> {
    app.change(|d| {
        d.contents.remove(&video);
        Ok(())
    })
}

/// Ambil produk terbaru dari Rupa Studio. Hasilnya true bila ada yang berubah.
#[tauri::command(async)]
fn sync_rupa(app: Shared) -> Result<bool, String> {
    let list = rupa::fetch()?;
    if app.store.lock().unwrap().data.rupa == list {
        return Ok(false);
    }
    app.change(|d| {
        d.rupa = list;
        Ok(())
    })?;
    Ok(true)
}

#[tauri::command(async)]
fn select_video(app: Shared, video: String) -> Result<Data, String> {
    app.change(|d| {
        d.draft.video = video;
        Ok(())
    })
}

#[tauri::command(async)]
fn save_steps(app: Shared, task: String, steps: Vec<Step>) -> Result<Data, String> {
    app.change(|d| {
        d.open_task(&task)?.steps = steps;
        Ok(())
    })
}

/// Tugas baru untuk jenis akun yang dipilih: kosong, salinan tugas lain (`from`), atau "bawaan". Langsung dibuka.
#[tauri::command(async)]
fn add_task(app: Shared, name: String, from: String) -> Result<Data, String> {
    let _one = app.busy()?;
    let name = task_name(&name)?;
    app.change(|d| {
        let mut steps = match from.as_str() {
            "" => Vec::new(),
            "bawaan" => store::starter(&d.kind()).1,
            id => d.task(id)?.steps.clone(),
        };
        store::renew(&mut steps);
        d.task = store::id();
        d.tasks.push(Task { id: d.task.clone(), name, kind: d.kind(), steps, ..Default::default() });
        Ok(())
    })
}

/// Simpan satu tugas, atau semua bila `id` kosong, ke file pilihan pengguna. `None` bila dibatalkan.
#[tauri::command(async)]
fn export_tasks(window: tauri::WebviewWindow, app: Shared, id: String) -> Result<Option<String>, String> {
    let data = app.data();
    let tasks: Vec<&Task> = data.tasks.iter().filter(|t| id.is_empty() || t.id == id).collect();
    let name = match tasks[..] {
        [] => return Err("Tugas tidak ditemukan.".into()),
        [task] => share::file_name(&task.name),
        _ => share::file_name("Panel Posting"),
    };
    let text = share::pack(&tasks)?;
    let owner = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let Some(path) = share::ask_path(owner, &name)? else { return Ok(None) };
    std::fs::write(&path, text).map_err(|e| format!("File tidak bisa disimpan: {e}"))?;
    Ok(Some(path.display().to_string()))
}

/// Tambahkan tugas dari isi file ekspor. Mengembalikan data baru serta nama dan jenis tugas yang masuk.
#[tauri::command(async)]
fn import_tasks(app: Shared, text: String) -> Result<(Data, Vec<[String; 2]>), String> {
    let _one = app.busy()?;
    let mut names = Vec::new();
    let data = app.change(|d| {
        names = share::unpack(d, &text)?;
        Ok(())
    })?;
    Ok((data, names))
}

fn task_name(name: &str) -> Result<String, String> {
    Some(name.trim().to_string()).filter(|n| !n.is_empty()).ok_or_else(|| "Nama tugas masih kosong.".into())
}

#[tauri::command(async)]
fn rename_task(app: Shared, id: String, name: String) -> Result<Data, String> {
    let name = task_name(&name)?;
    app.change(|d| {
        d.task(&id)?.name = name;
        Ok(())
    })
}

#[tauri::command(async)]
fn lock_task(app: Shared, id: String, locked: bool) -> Result<Data, String> {
    app.change(|d| {
        d.task(&id)?.locked = locked;
        Ok(())
    })
}

/// Mode jalan tanpa jendela. Chrome yang sedang terbuka langsung mengikuti, juga di tengah tugas.
#[tauri::command(async)]
fn set_hidden(app: Shared, hidden: bool) -> Result<Data, String> {
    let data = app.change(|d| {
        d.hidden = hidden;
        Ok(())
    })?;
    if let Some(port) = app.chrome().ok().and_then(|a| chrome::running(&app.profile(&a))) {
        window::place(port, hidden)?;
    }
    Ok(data)
}

#[tauri::command(async)]
fn select_task(app: Shared, id: String) -> Result<Data, String> {
    let _one = app.look()?;
    app.change(|d| {
        d.task = d.task(&id)?.id.clone();
        Ok(())
    })
}

#[tauri::command(async)]
fn delete_task(app: Shared, id: String) -> Result<Data, String> {
    let _one = app.busy()?;
    app.change(|d| {
        if d.tasks.iter().filter(|t| t.kind == d.kind()).count() < 2 {
            return Err("Ini satu-satunya tugas. Buat tugas lain dulu.".into());
        }
        d.open_task(&id)?;
        d.tasks.retain(|t| t.id != id);
        d.align();
        Ok(())
    })
}

#[tauri::command(async)]
fn save_account(app: Shared, mut account: Account) -> Result<Data, String> {
    let _one = app.busy()?;
    if account.name.trim().is_empty() {
        return Err("Nama akun masih kosong.".into());
    }
    if !account.kind.is_empty() {
        account.page = account.page.trim().trim_start_matches('@').to_lowercase();
    }
    match account.kind.as_str() {
        "" if !runner::facebook(&account.page) => return Err("Alamat fanspage harus https:// di facebook.com.".into()),
        "tiktok" | "shopee" if account.serial.is_empty() => return Err("Pilih HP-nya dulu. Sambungkan kabel USB bila belum muncul.".into()),
        "tiktok" | "shopee" if account.page.is_empty() || account.page.contains(char::is_whitespace) => {
            return Err(format!("Isi username {}-nya, misalnya @namaakun.", phone::app(&account.kind).name));
        }
        "" | "tiktok" | "shopee" => {}
        _ => return Err("Jenis akun tidak dikenal.".into()),
    }
    app.change(|d| {
        match d.accounts.iter_mut().find(|a| a.id == account.id) {
            Some(old) => *old = account,
            None => {
                let new = Account { id: store::id(), ..account };
                d.current = new.id.clone();
                d.accounts.push(new);
            }
        }
        d.align();
        Ok(())
    })
}

/// Letak Google Chrome dan folder data akun ini, untuk ditampilkan di dialog akun.
#[tauri::command(async)]
fn chrome_paths(app: Shared, id: String) -> Result<Value, String> {
    let dir = app.saved_profile(&id)?;
    let program = chrome::program();
    Ok(json!({ "program": program.as_ref().ok(), "error": program.as_ref().err(), "profile": dir, "made": dir.is_dir() }))
}

#[tauri::command(async)]
fn open_profile(app: Shared, id: String) -> Result<(), String> {
    let dir = app.saved_profile(&id)?;
    if !dir.is_dir() {
        return Err("Foldernya belum ada. Buka Chrome akun ini dulu.".into());
    }
    explore(&dir)
}

#[tauri::command(async)]
fn select_account(app: Shared, id: String) -> Result<Data, String> {
    let _one = app.look()?;
    app.change(|d| {
        if !d.accounts.iter().any(|a| a.id == id) {
            return Err("Akun tidak ditemukan.".into());
        }
        d.current = id;
        d.align();
        Ok(())
    })
}

#[derive(Serialize, Default)]
struct Login {
    /// Keadaan HP bila akunnya memakai HP; sisanya hanya untuk Chrome
    phone: Option<adb::Phone>,
    open: bool,
    /// ID akun Facebook bila cookies loginnya ada
    user: Option<String>,
}

/// Dibaca berkala oleh tampilan. Hanya melihat, tidak menyentuh halaman.
#[tauri::command(async)]
fn status(app: Shared) -> Result<Login, String> {
    let account = app.account()?;
    if !account.kind.is_empty() {
        let found = app.adb.phones()?.into_iter().find(|p| p.serial == account.serial);
        return Ok(Login { phone: Some(found.unwrap_or_default()), ..Default::default() });
    }
    let Some(port) = chrome::running(&app.profile(&account)) else { return Ok(Login::default()) };
    let user = chrome::browser(port).and_then(|mut b| cookies::user(&mut b)).unwrap_or(None);
    Ok(Login { open: true, user, phone: None })
}

/// HP yang tersambung USB, untuk dipilih di dialog akun.
#[tauri::command(async)]
fn phones(app: Shared) -> Result<Vec<adb::Phone>, String> {
    app.adb.phones()
}

/// Aplikasi yang terpasang di HP akun ini, selain TikTok dan Shopee yang selalu ada di pilihan. Hanya membaca, jadi boleh selagi tugas berjalan.
#[tauri::command(async)]
fn phone_apps(app: Shared) -> Result<Vec<mirror::Installed>, String> {
    let serial = app.adb.ready(&app.account()?.serial)?.serial;
    Ok(mirror::apps(&app.adb, &serial)?.into_iter().filter(|a| !phone::is_known(&a.package)).collect())
}

/// Username yang sedang login di TikTok atau Shopee di HP ini.
#[tauri::command(async)]
fn phone_user(app: Shared, serial: String, kind: String) -> Result<String, String> {
    let _one = app.busy()?;
    let serial = app.adb.ready(&serial)?.serial;
    app.adb.wake(&serial)?;
    phone::Phone { app: phone::app(&kind), opened: phone::app(&kind).into(), strayed: Default::default(), adb: &app.adb, serial: &serial, video: "", stop: &app.stop, live: &|| None }.user()
}

/// Kata kunci bawaan dari judul produk video ini.
#[tauri::command(async)]
fn keyword(app: Shared, video: String) -> String {
    phone::keyword(&app.data().title(&video))
}

#[derive(Serialize)]
struct Capture {
    /// Data URL
    image: String,
    nodes: Vec<screen::Node>,
    /// Alasan elemen tidak terbaca; gambarnya tetap bisa dipakai untuk memilih titik.
    error: String,
    /// Elemen yang sekarang cocok dengan langkahnya
    hit: Option<[i32; 4]>,
}

/// Gambar dan elemen layar HP, untuk memilih atau memeriksa sasaran satu langkah.
#[tauri::command(async)]
fn capture(app: Shared, step: Step) -> Result<Capture, String> {
    let _one = app.busy()?;
    let (account, data) = (app.account()?, app.data());
    let serial = app.adb.ready(&account.serial)?.serial;
    app.adb.wake(&serial)?;
    let image = picture(&app.adb.screenshot(&serial)?);
    let (nodes, error) = match screen::read(&app.adb, &serial) {
        Ok(nodes) => (nodes, String::new()),
        Err(error) => (Vec::new(), error),
    };
    let video = &data.draft.video;
    let step = filled(&step, &phone::vars(phone::app(&data.kind()), &data.content(video), &data.title(video), ""));
    let hit = step.ok().and_then(|s| screen::find(&nodes, &s.by, &s.target, &s.near).map(|n| n.rect));
    Ok(Capture { image, nodes, error, hit })
}

/// Mulai kirim layar HP akun yang dipilih ke tampilan.
#[tauri::command(async)]
fn mirror_start(app: Shared, frames: Channel<InvokeResponseBody>, quality: String) -> Result<(), String> {
    let mut slot = app.mirror.lock().unwrap();
    *slot = None;
    let serial = app.adb.ready(&app.account()?.serial)?.serial;
    let show = move |packet| frames.send(InvokeResponseBody::Raw(packet)).is_ok();
    *slot = Some(Arc::new(Mirror::start(&app.adb, &serial, &quality, show, copy_to_pc)?));
    Ok(())
}

/// Samakan bingkai jendela dengan tema yang dipilih.
#[tauri::command]
fn set_theme(window: tauri::WebviewWindow, dark: bool) -> Result<(), String> {
    window.set_theme(Some(if dark { tauri::Theme::Dark } else { tauri::Theme::Light })).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn mirror_stop(app: Shared) {
    *app.mirror.lock().unwrap() = None;
}

/// Ketukan dan tombol dari ui/mirror.js.
#[tauri::command(async)]
fn mirror_send(app: Shared, request: Request) -> Result<(), String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Pesan layar tidak valid.".into());
    };
    app.live(None).ok_or("Layar HP sedang mati.")?.send(bytes)
}

/// Apakah HP yang sedang tampil terkunci. Dengan `flip`, dibalik dulu: yang terbuka dikunci, yang terkunci dibuka.
#[tauri::command(async)]
fn mirror_lock(app: Shared, flip: bool) -> Result<bool, String> {
    let serial = &app.live(None).ok_or("Layar HP sedang mati.")?.serial;
    let locked = app.adb.locked(serial)?;
    if !flip {
        return Ok(locked);
    }
    let busy = { let job = app.job.lock().unwrap(); job.running && !job.paused };
    if busy {
        return Err("Tugas sedang berjalan, jadi HP tidak dikunci.".into());
    }
    if locked { app.adb.wake(serial)? } else { app.adb.sleep(serial)? }
    Ok(!locked)
}

/// Volume media HP yang sedang tampil: sekarang dan paling besarnya. Dengan `level`, diubah dulu.
#[tauri::command(async)]
fn mirror_volume(app: Shared, level: Option<u32>) -> Result<(u32, u32), String> {
    app.adb.volume(&app.live(None).ok_or("Layar HP sedang mati.")?.serial, level)
}

/// Ctrl+V di layar HP: tempel isi clipboard PC.
#[tauri::command(async)]
fn mirror_paste(app: Shared) -> Result<(), String> {
    let text = arboard::Clipboard::new().and_then(|mut c| c.get_text()).map_err(|_| "Clipboard PC tidak berisi teks.")?;
    app.live(None).ok_or("Layar HP sedang mati.")?.paste(&text, false)
}

/// Teks yang disalin di HP ikut masuk ke clipboard PC.
fn copy_to_pc(text: String) {
    if let Ok(mut clipboard) = arboard::Clipboard::new() {
        if !clipboard.get_text().is_ok_and(|now| now == text) {
            let _ = clipboard.set_text(text);
        }
    }
}

/// Sasaran langkah HP boleh berisi variabel.
fn filled(step: &Step, vars: &template::Vars) -> Result<Step, String> {
    Ok(Step { target: template::fill(&step.target, vars, &[])?, near: template::fill(&step.near, vars, &[])?, ..step.clone() })
}

fn picture(bytes: &[u8]) -> String {
    use base64::Engine;
    let kind = if is_png(bytes) { "png" } else { "jpeg" };
    format!("data:image/{kind};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG")
}

#[tauri::command(async)]
fn open_chrome(app: Shared) -> Result<(), String> {
    let _one = app.busy()?;
    let dir = app.profile(&app.chrome()?);
    let port = chrome::open(&dir, &[])?;
    let mut page = chrome::page(port)?;
    let mut runner = Runner { cdp: &mut page, stop: &app.stop, allowed: runner::site };
    let now = runner.agent("page()").unwrap_or(Value::Null);
    if !runner::facebook(now["url"].as_str().unwrap_or("")) {
        runner.navigate(chrome::HOME)?;
    }
    window::place(port, false)?;
    runner.cdp.call("Page.bringToFront", json!({})).map(|_| ())
}

#[tauri::command(async)]
fn close_chrome(app: Shared) -> Result<(), String> {
    let _one = app.busy()?;
    chrome::close(&app.profile(&app.chrome()?))
}

/// ID akun Facebook yang berhasil masuk. Panel diangkat ke depan setelahnya, karena hasilnya tertutup jendela Chrome.
#[tauri::command(async)]
fn import_cookies(handle: AppHandle, app: Shared, text: String) -> Result<String, String> {
    let done = enter_cookies(&app, text);
    view::raise(&handle);
    done
}

fn enter_cookies(app: &App, text: String) -> Result<String, String> {
    let _one = app.busy()?;
    let list = cookies::parse(&text)?;
    drop(text);
    let port = chrome::open(&app.profile(&app.chrome()?), &[])?;
    // Facebook bisa meminta verifikasi, jadi jendelanya harus terlihat.
    window::place(port, false)?;
    let mut page = chrome::page(port)?;
    let mut browser = chrome::browser(port)?;
    cookies::replace(&mut page, &mut browser, &list)?;
    let mut runner = Runner { cdp: &mut page, stop: &app.stop, allowed: runner::site };
    runner.navigate(chrome::HOME)?;
    runner.rest(Duration::from_secs(2))?;
    let now = runner.agent("page()")?;
    let url = now["url"].as_str().unwrap_or("");
    if url.contains("/checkpoint") || url.contains("two_step") {
        return Err("Facebook meminta verifikasi. Klik Batal di sini, lalu selesaikan di jendela Chrome. Cookies-nya tidak perlu diimpor lagi.".into());
    }
    match cookies::user(&mut browser)? {
        Some(user) if now["password"] != true && !url.contains("/login") => Ok(user),
        _ => Err("Facebook menolak cookies ini. Ekspor ulang selagi masih login, atau login manual di Chrome.".into()),
    }
}

#[derive(Serialize)]
struct Video {
    path: String,
    name: String,
    /// Nama subfolder, misalnya nama fanspage
    group: String,
    time: u64,
}

/// File video di satu folder dan subfoldernya.
fn video_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let read = |dir: &Path| std::fs::read_dir(dir).map(|list| list.flatten().map(|e| e.path()).collect::<Vec<_>>());
    let mut files = read(root).map_err(|_| format!("Folder {} tidak bisa dibuka.", root.display()))?;
    let inner: Vec<PathBuf> = files.iter().filter(|p| p.is_dir()).filter_map(|p| read(p).ok()).flatten().collect();
    files.extend(inner);
    files.retain(|p| p.is_file() && p.extension().is_some_and(|e| ["mp4", "mov", "m4v", "webm"].contains(&e.to_string_lossy().to_lowercase().as_str())));
    Ok(files)
}

/// Kapan file terakhir diubah, dalam milidetik.
fn modified(path: &Path) -> u64 {
    path.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |t| t.as_millis() as u64)
}

/// Video di folder konten atau folder sumber Excel, terbaru dulu.
#[tauri::command(async)]
fn videos(app: Shared, source: String) -> Result<Vec<Video>, String> {
    let data = app.data();
    let root = PathBuf::from(if source.is_empty() { data.folder } else { find_source(&data, &source)?.folder });
    let files = video_files(&root)?;
    let text = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let mut list: Vec<Video> = files
        .iter()
        .map(|p| Video {
            path: p.display().to_string(),
            name: text(p.file_name()),
            group: p.parent().filter(|d| **d != root).map(|d| text(d.file_name())).unwrap_or_default(),
            time: modified(p),
        })
        .collect();
    list.sort_by_key(|v| std::cmp::Reverse(v.time));
    Ok(list)
}

/// Tampilan hanya boleh membaca file di folder konten.
fn allow_folder(handle: &tauri::AppHandle, folder: &str) -> Result<(), String> {
    handle.asset_protocol_scope().allow_directory(folder, true).map_err(|e| e.to_string())
}

/// Lokasi video satu posting, untuk diputar. Folder kontennya bisa sudah diganti sejak dijadwalkan, jadi filenya diizinkan sendiri.
#[tauri::command(async)]
fn posting_video(handle: tauri::AppHandle, app: Shared, id: String) -> Result<String, String> {
    let path = app.data().postings.into_iter().find(|p| p.id == id).ok_or("Posting ini sudah tidak ada di daftar.")?.video;
    if !std::path::Path::new(&path).is_file() {
        return Err(format!("File videonya sudah tidak ada: {path}"));
    }
    handle.asset_protocol_scope().allow_file(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Semua video di daftar Posting, dari sumber mana pun, untuk gambar kecilnya. Nilainya waktu file, atau kosong bila filenya sudah tidak ada.
#[tauri::command(async)]
fn posting_files(handle: tauri::AppHandle, app: Shared) -> Result<std::collections::HashMap<String, Option<u64>>, String> {
    let scope = handle.asset_protocol_scope();
    let mut files = std::collections::HashMap::new();
    for post in app.data().postings {
        if files.contains_key(&post.video) {
            continue;
        }
        let path = Path::new(&post.video);
        let there = path.is_file();
        if there && !scope.is_allowed(path) {
            scope.allow_file(path).map_err(|e| e.to_string())?;
        }
        let time = there.then(|| modified(path));
        files.insert(post.video, time);
    }
    Ok(files)
}

#[tauri::command(async)]
fn set_folder(handle: tauri::AppHandle, app: Shared, folder: String) -> Result<Data, String> {
    let folder = clean_folder(&folder)?;
    allow_folder(&handle, &folder)?;
    app.change(|d| {
        d.folder = folder;
        Ok(())
    })
}

fn clean_folder(folder: &str) -> Result<String, String> {
    let folder = folder.trim().trim_matches('"').trim_end_matches(['\\', '/']).replace('/', "\\");
    let path = PathBuf::from(&folder);
    if !path.is_absolute() || !path.is_dir() || path.parent().is_none() {
        return Err("Folder tidak ditemukan. Tulis lokasi lengkap, misalnya D:\\Konten\\Siap Posting.".into());
    }
    Ok(folder)
}

// ---------- Sumber Excel ----------
fn find_source(data: &Data, id: &str) -> Result<Source, String> {
    data.sources.iter().find(|s| s.id == id).cloned().ok_or_else(|| "Sumber tidak ditemukan.".into())
}

#[tauri::command(async)]
fn pick_folder(window: tauri::WebviewWindow) -> Result<Option<String>, String> {
    let owner = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    Ok(share::ask_folder(owner)?.map(|p| p.display().to_string()))
}

/// Buka satu sumber di tab Konten; kosong berarti Rupa Studio.
#[tauri::command(async)]
fn select_source(app: Shared, id: String) -> Result<Data, String> {
    app.change(|d| {
        if !id.is_empty() {
            find_source(d, &id)?;
        }
        d.source = id;
        Ok(())
    })
}

/// Simpan sumber; ID kosong berarti baru. `jadwal.xlsx` dibuat bila belum ada, dan yang sudah ada tidak diubah.
#[tauri::command(async)]
fn save_source(handle: AppHandle, app: Shared, mut source: Source) -> Result<Data, String> {
    source.name = source.name.trim().into();
    if source.name.is_empty() {
        return Err("Isi nama bisnisnya.".into());
    }
    source.folder = clean_folder(&source.folder)?;
    let mut data = app.data();
    if data.sources.iter().any(|s| s.id != source.id && rupa::key(&s.folder) == rupa::key(&source.folder)) {
        return Err("Folder ini sudah dipakai sumber lain.".into());
    }
    let account = data.accounts.iter().find(|a| a.id == source.account && a.kind.is_empty()).cloned().ok_or("Pilih fanspage tujuannya.")?;
    if data.task(&source.task)?.kind != account.kind {
        return Err("Pilih tugas untuk Facebook.".into());
    }
    if !sheet::file(&source.folder).exists() {
        sheet::fill(&source.folder, &video_files(Path::new(&source.folder))?)?;
    }
    allow_folder(&handle, &source.folder)?;
    app.change(|d| {
        if source.id.is_empty() {
            source.id = store::id();
            d.sources.push(source.clone());
        } else {
            *d.sources.iter_mut().find(|s| s.id == source.id).ok_or("Sumber tidak ditemukan.")? = source.clone();
        }
        d.source = source.id.clone();
        forget_sheets(d);
        Ok(())
    })
}

/// Lepaskan sumber dari panel. Folder, video, Excel, dan jadwal yang sudah dibuat tidak dihapus.
#[tauri::command(async)]
fn delete_source(app: Shared, id: String) -> Result<Data, String> {
    app.change(|d| {
        d.sources.retain(|s| s.id != id);
        if d.source == id {
            d.source.clear();
        }
        forget_sheets(d);
        Ok(())
    })
}

/// Buang salinan isi Excel dari folder yang bukan sumber lagi.
fn forget_sheets(d: &mut Data) {
    let roots: Vec<PathBuf> = d.sources.iter().map(|s| rupa::key(&s.folder).into()).collect();
    d.sheets.retain(|video, _| roots.iter().any(|root| Path::new(video).starts_with(root)));
}

#[derive(Serialize)]
struct Sheet {
    rows: Vec<sheet::Row>,
    /// Banyaknya video di folder yang belum ada di Excel
    fresh: usize,
    /// Alasan status belum tertulis ke Excel, kosong bila sudah
    unwritten: String,
    contents: BTreeMap<String, Content>,
}

/// Baca ulang Excel satu sumber. Isinya disimpan supaya posting yang dibuat sesudah ini sama dengan yang tampil.
#[tauri::command(async)]
fn read_source(app: Shared, id: String) -> Result<Sheet, String> {
    let source = find_source(&app.data(), &id)?;
    let files = video_files(Path::new(&source.folder))?;
    let rows = sheet::read(&source.folder, &files)?;
    let fresh = sheet::missing(&source.folder, &files, &rows).len();
    let found: BTreeMap<String, Content> = rows.iter().filter(|r| !r.path.is_empty()).map(|r| (rupa::key(&r.path), r.content.clone())).collect();
    let next = |d: &Data| {
        let root = PathBuf::from(rupa::key(&source.folder));
        let mut next = d.sheets.clone();
        next.retain(|video, _| !Path::new(video).starts_with(&root));
        next.extend(found.clone());
        next
    };
    let mut data = app.data();
    if next(&data) != data.sheets {
        data = app.change(|d| {
            d.sheets = next(d);
            Ok(())
        })?;
    }
    let unwritten = app.unwritten.lock().unwrap().get(&id).cloned().unwrap_or_default();
    Ok(Sheet { rows, fresh, unwritten, contents: data.sheets })
}

/// Tambahkan baris untuk video yang belum ada di Excel.
#[tauri::command(async)]
fn fill_source(app: Shared, id: String) -> Result<usize, String> {
    let source = find_source(&app.data(), &id)?;
    let made = sheet::fill(&source.folder, &video_files(Path::new(&source.folder))?);
    made.map_err(|e| if e == sheet::BUSY { format!("{e} Simpan dan tutup dulu, lalu coba lagi.") } else { e })
}

/// Simpan isi yang diketik di panel ke Excel.
#[tauri::command(async)]
fn set_source_content(app: Shared, id: String, line: u32, name: String, values: BTreeMap<String, String>) -> Result<(), String> {
    sheet::set_content(&find_source(&app.data(), &id)?.folder, line, &name, &values)
}

/// Simpan tanggal dan jam satu baris ke Excel.
#[tauri::command(async)]
fn set_source_time(app: Shared, id: String, line: u32, name: String, day: String, clock: String) -> Result<(), String> {
    let source = find_source(&app.data(), &id)?;
    let done = sheet::set_time(&source.folder, line, &name, &day, &clock);
    done.map_err(|e| if e == sheet::BUSY { format!("{e} Simpan dan tutup dulu, lalu coba lagi.") } else { e })
}

/// Buka Excel satu sumber, atau foldernya.
#[tauri::command(async)]
fn open_source(app: Shared, id: String, folder: bool) -> Result<(), String> {
    let source = find_source(&app.data(), &id)?;
    let path = if folder { PathBuf::from(&source.folder) } else { sheet::file(&source.folder) };
    if !path.exists() {
        return Err(format!("{} tidak ditemukan.", path.display()));
    }
    explore(&path)
}

fn explore(path: &Path) -> Result<(), String> {
    let windows = std::env::var_os("WINDIR").ok_or("Folder Windows tidak ditemukan.")?;
    std::process::Command::new(PathBuf::from(windows).join("explorer.exe")).arg(path).spawn().map(|_| ()).map_err(|e| format!("{} tidak bisa dibuka: {e}", path.display()))
}

/// Tulis status posting ke Excel tiap sumber, di utas sendiri supaya jadwal tidak menunggu. Selama Excel terbuka, dicoba lagi.
fn write_sheets(handle: AppHandle) {
    let app = handle.state::<App>();
    let mut written = BTreeMap::new();
    loop {
        let data = app.data();
        for source in &data.sources {
            let results = sheet::results(&data.postings, &source.account);
            let stamp = std::fs::metadata(sheet::file(&source.folder)).and_then(|m| m.modified()).ok();
            let now = (source.folder.clone(), stamp, results.clone());
            if written.get(&source.id) == Some(&now) {
                continue;
            }
            let done = video_files(Path::new(&source.folder)).and_then(|files| sheet::write(&source.folder, &files, &results));
            let text = done.as_ref().err().cloned().unwrap_or_default();
            // File yang baru ditulis diperiksa sekali lagi di putaran berikutnya.
            if done == Ok(false) {
                written.insert(source.id.clone(), now);
            }
            let before = app.unwritten.lock().unwrap().insert(source.id.clone(), text.clone()).unwrap_or_default();
            if before != text {
                let _ = handle.emit("sheet", &source.id);
            }
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

/// Contoh teks tombol dari pola, tanpa mencatatnya sebagai terpakai.
#[tauri::command(async)]
fn sample(app: Shared, text: String) -> Result<String, String> {
    let data = app.data();
    template::fill(&template::choices(&text), &template::Vars::new(), data.used.get(&data.current).map_or(&[], |u| u))
}

#[tauri::command(async)]
fn stop(app: Shared) {
    app.stop.store(true, Ordering::SeqCst);
}

/// Jeda atau lanjutkan tugas yang dijalankan sendiri. Posting dari antrean tidak bisa dijeda, supaya layarnya tidak berubah di tengah jalan.
#[tauri::command(async)]
fn pause(app: Shared, on: bool) -> Result<(), String> {
    let job = app.job.lock().unwrap();
    if on && (!job.running || !job.title.is_empty()) {
        return Err("Hanya tugas yang dijalankan sendiri yang bisa di-pause.".into());
    }
    app.pause.store(on, Ordering::SeqCst);
    Ok(())
}

#[tauri::command(async)]
fn pick(app: Shared) -> Result<Value, String> {
    let _one = app.busy()?;
    let port = chrome::running(&app.profile(&app.chrome()?)).ok_or("Buka Chrome dulu.")?;
    window::place(port, false)?;
    let mut page = chrome::page(port)?;
    Runner { cdp: &mut page, stop: &app.stop, allowed: runner::site }.pick()
}

#[derive(Serialize)]
struct Session {
    job: Job,
    compact: bool,
}

/// Keadaan yang tidak tersimpan di data, dibaca saat jendela dibuka.
#[tauri::command(async)]
fn session(app: Shared) -> Session {
    let compact = app.view.lock().unwrap().compact;
    Session { job: app.job.lock().unwrap().clone(), compact }
}

/// Tunjukkan elemen sasaran satu langkah di Chrome.
#[tauri::command(async)]
fn show_step(app: Shared, step: Step) -> Result<String, String> {
    let _one = app.busy()?;
    let port = chrome::running(&app.profile(&app.chrome()?)).ok_or("Buka Chrome dulu.")?;
    window::place(port, false)?;
    let mut page = chrome::page(port)?;
    page.call("Page.bringToFront", json!({}))?;
    Runner { cdp: &mut page, stop: &app.stop, allowed: runner::site }.show(&step)
}

#[tauri::command(async)]
fn read_log(app: Shared) -> Vec<Entry> {
    app.log.lock().unwrap().list.clone()
}

#[tauri::command(async)]
fn clear_log(app: Shared, task: String) -> Result<(), String> {
    app.log.lock().unwrap().clear(&task)
}

/// Gambar layar dari langkah yang gagal, sebagai data URL.
#[tauri::command(async)]
fn read_shot(app: Shared, name: String) -> Result<String, String> {
    if !name.strip_suffix(".jpg").or(name.strip_suffix(".png")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) {
        return Err("Nama gambar tidak valid.".into());
    }
    let bytes = std::fs::read(app.dir.join("gagal").join(name)).map_err(|_| "Gambarnya sudah tidak ada.")?;
    Ok(picture(&bytes))
}

/// Satu kali jalan: coba-coba dari daftar langkah, atau satu posting dari antrean.
struct Work {
    account: Account,
    task: Task,
    video: String,
    content: Content,
    title: String,
    button: String,
    from: usize,
    only: bool,
    /// ID posting. Tanpa ini tombol Publish tidak pernah ditekan.
    posting: Option<String>,
}

/// Jalankan dari langkah `from`; `only` berarti satu langkah itu saja. Selalu berhenti sebelum Publish.
#[tauri::command(async)]
fn run(handle: AppHandle, app: Shared, from: usize, only: bool) -> Result<String, String> {
    let one = app.busy()?;
    let (account, mut data) = (app.account()?, app.data());
    let used = data.used.get(&account.id).cloned().unwrap_or_default();
    let button = template::fill(&template::choices(&data.button(&data.draft.video)), &template::Vars::new(), &used)?;
    let id = data.task.clone();
    let task = data.task(&id)?.clone();
    let (content, title) = (data.content(&data.draft.video), data.title(&data.draft.video));
    execute(&handle, &app, one, Work { account, task, video: data.draft.video, content, title, button, from, only, posting: None })
}

fn execute(handle: &AppHandle, app: &App, one: MutexGuard<'_, ()>, work: Work) -> Result<String, String> {
    let title = work.posting.as_ref().map_or(String::new(), |_| work.video_name());
    let job = Job { running: true, title, task: work.task.id.clone(), account: work.account.id.clone(), ..Default::default() };
    app.pause.store(false, Ordering::SeqCst);
    *app.job.lock().unwrap() = job.clone();
    let _ = handle.emit("begin", job);
    view::tell(handle, "berjalan");
    let begun = Instant::now();
    let mut done = run_steps(handle, app, &work);
    // Gangguan sesaat di HP (layar lambat, popup, kabel) dicoba sekali lagi dari awal, hanya bila Posting pasti belum ditekan.
    if let (Some(id), Err(text)) = (&work.posting, &done) {
        let untouched = app.data().postings.iter().any(|p| p.id == *id && p.status == Status::Running);
        if !work.account.kind.is_empty() && untouched && !app.stop.load(Ordering::SeqCst) && posting::worth_again(text) {
            app.note(handle, Entry { kind: "skip".into(), text: "Gagal sebelum Posting ditekan. Dicoba sekali lagi dari awal.".into(), detail: text.clone(), ..Default::default() });
            app.job.lock().unwrap().results.clear();
            done = run_steps(handle, app, &work);
        }
    }
    if let Some(id) = &work.posting {
        close_posting(handle, app, id, &done);
    }
    let (text, state) = match &done {
        Ok(text) => (text.clone(), "ok"),
        Err(text) if text == "Dihentikan." || text.starts_with(UNCLEAR) => (text.clone(), ""),
        Err(text) => (text.clone(), "fail"),
    };
    view::tell(handle, &text);
    // Galat langkah sudah punya barisnya sendiri; di sini cukup galat yang terjadi sebelum langkah pertama.
    let (failed, any) = {
        let results = &app.job.lock().unwrap().results;
        (results.values().any(|r| r["state"] == "fail"), !results.is_empty())
    };
    let last = if failed && done.is_err() { "Tugas berhenti karena ada langkah yang gagal.".into() } else { text.clone() };
    let kind = if state == "fail" { "fail" } else { "end" };
    // Mencoba satu langkah cukup dicatat oleh langkahnya.
    if !(work.only && any) {
        app.note(handle, Entry { kind: kind.into(), text: last, seconds: begun.elapsed().as_secs_f64(), ..Default::default() });
    }
    {
        let mut job = app.job.lock().unwrap();
        *job = Job { running: false, paused: false, text, state, results: std::mem::take(&mut job.results), title: std::mem::take(&mut job.title), task: std::mem::take(&mut job.task), account: std::mem::take(&mut job.account) };
    }
    drop(one);
    let _ = handle.emit("done", app.job.lock().unwrap().clone());
    done
}

const UNCLEAR: &str = "Perlu dicek: ";

impl Work {
    fn video_name(&self) -> String {
        std::path::Path::new(&self.video).file_name().unwrap_or_default().to_string_lossy().into_owned()
    }
}

fn run_steps(handle: &AppHandle, app: &App, work: &Work) -> Result<String, String> {
    let Work { account, task, button, from, only, .. } = work;
    let video = work.video_name();
    let what = match (&work.posting, *only, *from) {
        (Some(_), ..) => "posting".into(),
        (_, true, _) => format!("coba langkah {}", from + 1),
        (_, _, 0) => "semua langkah".into(),
        _ => format!("mulai dari langkah {}", from + 1),
    };
    app.note(handle, Entry {
        kind: "start".into(),
        text: format!("{}: {what}", task.name),
        detail: format!("Akun: {}\nVideo: {}", account.name, if video.is_empty() { "belum dipilih" } else { &video }),
        ..Default::default()
    });
    if !account.kind.is_empty() {
        let serial = app.adb.ready(&account.serial)?.serial;
        app.adb.wake(&serial)?;
        let vars = phone::vars(phone::app(&account.kind), &work.content, &work.title, button);
        let live = || app.live(Some(&serial));
        let own = phone::app(&account.kind);
        let opened = phone::opened(&task.steps[..(*from).min(task.steps.len())], own);
        let mut phone = phone::Phone { app: own, opened, strayed: Default::default(), adb: &app.adb, serial: &serial, video: &work.video, stop: &app.stop, live: &live };
        // Mulai dari tengah berarti melanjutkan layar yang sekarang, jadi halamannya tidak boleh berpindah.
        if *from == 0 && !only {
            let begun = Instant::now();
            let found = phone.verify(&account.page);
            let (kind, text) = match &found {
                Ok(text) => ("ok", text),
                Err(text) => (if app.stop.load(Ordering::SeqCst) { "stop" } else { "fail" }, text),
            };
            let seconds = begun.elapsed().as_secs_f64();
            let shot = if kind == "fail" { keep_shot(app, &mut phone).unwrap_or_default() } else { String::new() };
            app.note(handle, Entry { kind: kind.into(), step: "Cek akun".into(), text: text.clone(), seconds, shot, ..Default::default() });
            found?;
            phone.settle(&task.steps)?;
        }
        return walk(handle, app, work, &vars, &mut phone);
    }
    let vars: template::Vars = [
        ("fanspage", account.page.trim()),
        ("video", work.video.trim()),
        ("caption", work.content.caption.trim()),
        ("link", work.content.link.trim()),
        ("hashtag", work.content.hashtag.trim()),
        ("teks_tombol", button),
    ]
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .into();

    let hidden = || store::starts_hidden(&task.steps, *from, app.data().hidden);
    let port = chrome::open(&app.profile(account), if hidden() { &[window::AWAY] } else { &[] })?;
    // Dibaca ulang: pilihannya bisa berubah selama Chrome sedang dibuka.
    window::place(port, hidden())?;
    let owner = handle.clone();
    let about = [platform(&account.kind), &account.name, &video].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("  ·  ");
    // Tanpa lapisan pun tugasnya tetap bisa berjalan.
    let cover = cover::Cover::over(port, about, move || owner.state::<App>().stop.store(true, Ordering::SeqCst)).ok();
    let _covered = Covered(app);
    *app.cover.lock().unwrap() = cover.as_ref().map(|c| c.pane.clone());
    let mut page = chrome::page(port)?;
    walk(handle, app, work, &vars, &mut Runner { cdp: &mut page, stop: &app.stop, allowed: runner::site })
}

/// Lepaskan catatan lapisannya saat tugas selesai, juga bila berakhir dengan galat.
struct Covered<'a>(&'a App);
impl Drop for Covered<'_> {
    fn drop(&mut self) {
        *self.0.cover.lock().unwrap() = None;
    }
}

fn platform(kind: &str) -> &'static str {
    match kind {
        "" => "Facebook Reels",
        "tiktok" => "TikTok",
        _ => "Shopee Video",
    }
}

/// Bila diminta menjeda, tunggu di sini sampai dilanjutkan atau dihentikan.
fn hold(handle: &AppHandle, app: &App, account: &Account) -> Result<(), String> {
    if !app.pause.load(Ordering::SeqCst) {
        return Ok(());
    }
    let tell = |on: bool| {
        app.job.lock().unwrap().paused = on;
        if let Some(pane) = &*app.cover.lock().unwrap() {
            pane.open(on);
        }
        let _ = handle.emit("paused", on);
        view::tell(handle, if on { "di-pause" } else { "berjalan" });
    };
    tell(true);
    while app.pause.load(Ordering::SeqCst) && !app.stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(50));
    }
    tell(false);
    if app.stop.load(Ordering::SeqCst) {
        return Err("Dihentikan.".into());
    }
    // Layarnya bisa sudah mati selama ditinggal.
    if account.kind.is_empty() { Ok(()) } else { app.adb.wake(&account.serial) }
}

/// Langkah Jeda: sisa detiknya dikabarkan ke tampilan, dan ikut berhenti selama tugas di-pause.
fn nap(handle: &AppHandle, app: &App, account: &Account, id: &str, value: &str) -> Result<Done, String> {
    let seconds = template::seconds(value)?;
    let mut left = Duration::from_secs_f64(seconds);
    let mut told = 0;
    while !left.is_zero() {
        let now = left.as_secs_f64().ceil() as u64;
        if now != told {
            told = now;
            let _ = handle.emit("left", json!({ "id": id, "seconds": now }));
        }
        if app.stop.load(Ordering::SeqCst) {
            return Err("Dihentikan.".into());
        }
        hold(handle, app, account)?;
        let begun = Instant::now();
        std::thread::sleep(left.min(Duration::from_millis(50)));
        left = left.saturating_sub(begun.elapsed());
    }
    Ok(Done::Ok(format!("{seconds} detik")))
}

/// Jalankan langkahnya satu per satu, di Chrome atau di HP.
fn walk(handle: &AppHandle, app: &App, work: &Work, vars: &template::Vars, runner: &mut dyn Driver) -> Result<String, String> {
    let Work { account, task, button, .. } = work;
    let (from, only) = (work.from, work.only);
    let (video, phone) = (work.video_name(), !account.kind.is_empty());
    let ends = store::sections(&task.steps)?;
    let mut course = store::Course::new(&task.steps, from, only)?;
    let mut told: Option<store::Round> = None;
    let mut laps = 0;
    // Sekali terposting, langkah penutup yang gagal atau dihentikan tidak mengubah hasilnya.
    let mut posted = false;
    let sent = |text: &str| Ok(format!("{video} terposting.{text}"));
    let title = |index: usize, step: &Step| if step.label.trim().is_empty() { format!("Langkah {}", index + 1) } else { step.label.clone() };
    let tell = |id: &str, state: &str, text: &str, turn: &str| {
        let at = task.steps.iter().position(|s| s.id == id).unwrap_or(0);
        let label = format!("{}{turn}", title(at, &task.steps[at]));
        let result = json!({ "id": id, "state": state, "text": text, "at": at + 1, "total": task.steps.len(), "label": label });
        app.job.lock().unwrap().results.insert(id.into(), result.clone());
        if let (Some(pane), "run") = (&*app.cover.lock().unwrap(), state) {
            pane.step(format!("Langkah {} dari {}: {label}", at + 1, task.steps.len()));
        }
        let _ = handle.emit("step", result);
    };
    while let Some(index) = course.step()? {
        let step = &task.steps[index];
        if course.round != told {
            told = course.round;
            // Hasil putaran sebelumnya dihapus, supaya tanda selesainya tidak dikira milik putaran ini.
            if let Some(round) = told {
                laps = round.total;
                let (id, inner) = (&task.steps[round.end].id, &task.steps[round.start..round.end]);
                let result = json!({ "id": id, "state": "", "round": round.now, "rounds": round.total, "steps": inner.iter().map(|s| &s.id).collect::<Vec<_>>() });
                let mut job = app.job.lock().unwrap();
                inner.iter().for_each(|s| drop(job.results.remove(&s.id)));
                job.results.insert(id.clone(), result.clone());
                drop(job);
                let _ = handle.emit("round", result);
            }
        }
        let turn = told.map(|r| format!(" (putaran {} dari {})", r.now, r.total)).unwrap_or_default();
        if ["note", "endif"].contains(&step.action.as_str()) {
            continue;
        }
        if step.off && !only {
            // Mematikan "Bila muncul" mematikan seluruh bagiannya.
            course.skip(ends.get(&index).copied().unwrap_or(0));
            continue;
        }
        if work.posting.is_none() {
            hold(handle, app, account)?;
        }
        tell(&step.id, "run", "Berjalan…", &turn);
        let begun = Instant::now();
        let value = template::fill(&step.value, vars, &[]);
        let ready = if phone { filled(step, vars) } else { Ok(step.clone()) };
        let note = |kind: &str, text: &str, detail: String, shot: String| {
            let name = if step.label.is_empty() { &step.action } else { &step.label };
            let seconds = begun.elapsed().as_secs_f64();
            app.note(handle, Entry { kind: kind.into(), step: format!("{}. {name}{turn}", index + 1), text: text.into(), detail, seconds, shot, ..Default::default() });
        };
        let done = match (step.action.as_str(), &work.posting) {
            ("publish", None) => Ok(Done::Halt(format!("Siap. Periksa di {}. Belum dipublikasikan.", if phone { "HP" } else { "Chrome" }))),
            ("publish", Some(id)) => {
                let mut before = || app.posting(handle, id, |p| p.status = Status::Publishing);
                match value.clone().and_then(|sign| runner.press(ready.as_ref()?, sign.trim(), &mut before)) {
                    Ok(result) => {
                        let (status, text) = match result {
                            Published::Sure(text) => (Status::Posted, text),
                            Published::Unclear(text) => (Status::Check, text),
                        };
                        let shot = keep_shot(app, runner).unwrap_or_default();
                        // Status dicatat dulu; sesudah tombolnya ditekan, tidak ada yang boleh membuatnya tampak belum diposting.
                        app.posting(handle, id, |p| (p.status, p.note, p.shot, p.done) = (status, text.clone(), shot.clone(), log::now()))?;
                        if status == Status::Check {
                            note("halt", &text, describe(ready.as_ref().unwrap_or(step), &value, runner), shot);
                            tell(&step.id, "halt", &text, &turn);
                            return Err(format!("{UNCLEAR}{text}"));
                        }
                        note("ok", &text, String::new(), shot);
                        tell(&step.id, "ok", &text, &turn);
                        posted = true;
                        continue;
                    }
                    Err(error) => Err(error),
                }
            }
            ("repeat", _) => Ok(Done::Ok(match std::mem::take(&mut laps) {
                0 => "Tidak ada yang diulang".into(),
                laps => format!("Dijalankan {laps} kali"),
            })),
            ("delay", _) => value.clone().and_then(|value| nap(handle, app, account, &step.id, &value)),
            ("scroll", _) => value.clone().and_then(|value| {
                let total = template::rounds(&step.times)?;
                let mut last = Done::Ok(String::new());
                for now in 1..=total {
                    if now > 1 {
                        if !step.rest.trim().is_empty() {
                            nap(handle, app, account, &step.id, &step.rest)?;
                        }
                        if app.stop.load(Ordering::SeqCst) {
                            return Err("Dihentikan.".into());
                        }
                        hold(handle, app, account)?;
                    }
                    if total > 1 {
                        let result = json!({ "id": step.id, "state": "run", "text": "Berjalan…", "round": now, "rounds": total, "steps": [], "at": index + 1, "total": task.steps.len(), "label": format!("{}{turn} ({now} dari {total})", title(index, step)) });
                        app.job.lock().unwrap().results.insert(step.id.clone(), result.clone());
                        let _ = handle.emit("round", result);
                    }
                    last = runner.act(ready.as_ref()?, &value)?;
                }
                Ok(if total > 1 { Done::Ok(format!("Digulir {total} kali")) } else { last })
            }),
            // Login tetap tersimpan, sama dengan tombol Tutup Chrome.
            ("window", _) if !phone => (|| {
                let hide = step.value != store::SHOW;
                window::place(chrome::running(&app.profile(account)).ok_or("Chrome sudah tertutup.")?, hide)?;
                Ok(Done::Ok(if hide { "Chrome disembunyikan" } else { "Chrome ditampilkan" }.into()))
            })(),
            ("close", _) if !phone => chrome::close(&app.profile(account)).map(|_| Done::Ok("Browser ditutup".into())),
            _ => value.clone().and_then(|value| runner.act(ready.as_ref()?, &value)),
        };
        match done {
            Ok(Done::Ok(text)) => {
                if work.posting.is_none() && step.action == "type" && step.value.contains("teks_tombol") {
                    app.change(|d| {
                        if template::has_choice(&template::choices(&d.button(&work.video))) {
                            let list = d.used.entry(account.id.clone()).or_default();
                            list.retain(|t| t != button);
                            list.push(button.clone());
                        }
                        Ok(())
                    })?;
                }
                note("ok", &text, String::new(), String::new());
                tell(&step.id, "ok", &text, &turn)
            }
            Ok(Done::Skipped(text)) => {
                if step.action == "if" {
                    course.skip(ends.get(&index).copied().unwrap_or(0));
                }
                note("skip", &text, describe(ready.as_ref().unwrap_or(step), &value, runner), String::new());
                tell(&step.id, "skip", &text, &turn)
            }
            Ok(Done::Halt(text)) => {
                note("halt", &text, String::new(), String::new());
                tell(&step.id, "halt", &text, &turn);
                if posted {
                    return sent("");
                }
                return if work.posting.is_some() { Err(format!("Berhenti di langkah {} sebelum Publish.", index + 1)) } else { Ok(text) };
            }
            Err(_) if app.stop.load(Ordering::SeqCst) => {
                note("stop", "Dihentikan di langkah ini.", String::new(), String::new());
                tell(&step.id, "stop", "Dihentikan di langkah ini.", &turn);
                if posted {
                    return sent(" Langkah sesudahnya dihentikan.");
                }
                return Err("Dihentikan.".into());
            }
            Err(error) => {
                let mut text = error;
                let shot = keep_shot(app, runner);
                note("fail", &text, describe(ready.as_ref().unwrap_or(step), &value, runner), shot.clone().unwrap_or_default());
                if let (Some(id), Some(shot), false) = (&work.posting, &shot, posted) {
                    app.posting(handle, id, |p| p.shot = shot.clone())?;
                }
                if shot.is_some() {
                    text = format!("{text} Gambar layarnya ada di Log.");
                }
                tell(&step.id, "fail", &text, &turn);
                if posted {
                    return sent(&format!(" Langkah penutup \"{}\" gagal.", title(index, step)));
                }
                return Err(format!("{}: {text}", title(index, step)));
            }
        }
    }
    if posted {
        return sent("");
    }
    if work.posting.is_some() { Err("Tugas selesai tanpa menekan Publish.".into()) } else { Ok("Selesai.".into()) }
}

/// Pastikan posting tidak tertinggal berstatus berjalan.
fn close_posting(handle: &AppHandle, app: &App, id: &str, done: &Result<String, String>) {
    let text = done.as_ref().err().cloned().unwrap_or_default();
    let _ = app.posting(handle, id, |p| {
        let status = match p.status {
            Status::Running => Status::Failed,
            Status::Publishing => Status::Check,
            _ => return,
        };
        (p.status, p.done) = (status, log::now());
        p.note = if text == "Dihentikan." { "Dihentikan sebelum Publish ditekan.".into() } else { text };
    });
}

fn postings_changed(handle: &AppHandle, data: &Data) {
    let _ = handle.emit("postings", &data.postings);
}

/// Simpan template waktu; id kosong berarti template baru. Yang disimpan langsung menjadi pilihan.
#[tauri::command(async)]
fn save_slots(app: Shared, slots: store::Slots) -> Result<Data, String> {
    let slots = slots.tidy()?;
    app.change(|d| {
        let list = d.slots.get_or_insert_default();
        if list.iter().any(|s| s.id != slots.id && s.name.eq_ignore_ascii_case(&slots.name)) {
            return Err(format!("Sudah ada template bernama \"{}\".", slots.name));
        }
        d.plan = slots.id.clone();
        match list.iter_mut().find(|s| s.id == slots.id) {
            Some(old) => *old = slots,
            None => list.push(slots),
        }
        Ok(())
    })
}

#[tauri::command(async)]
fn delete_slots(app: Shared, id: String) -> Result<Data, String> {
    app.change(|d| {
        let list = d.slots.get_or_insert_default();
        list.retain(|s| s.id != id);
        if d.plan == id {
            d.plan = list.first().map(|s| s.id.clone()).unwrap_or_default();
        }
        Ok(())
    })
}

#[tauri::command(async)]
fn add_postings(handle: AppHandle, app: Shared, new: New) -> Result<Data, String> {
    let data = app.change(|d| {
        // Dikerjakan di salinan supaya galat di tengah tidak meninggalkan sebagian.
        let mut next = d.clone();
        posting::add(&mut next, new, log::now())?;
        *d = next;
        Ok(())
    })?;
    postings_changed(&handle, &data);
    Ok(data)
}

#[tauri::command(async)]
fn set_posting(handle: AppHandle, app: Shared, id: String, action: String, time: Option<u64>) -> Result<Data, String> {
    let data = app.change(|d| posting::act(d, &id, &action, time, log::now()))?;
    postings_changed(&handle, &data);
    Ok(data)
}

#[tauri::command(async)]
fn retry_postings(handle: AppHandle, app: Shared, ids: Vec<String>) -> Result<Data, String> {
    let data = app.change(|d| posting::retry(d, &ids, log::now()))?;
    postings_changed(&handle, &data);
    Ok(data)
}

#[tauri::command(async)]
fn delete_postings(handle: AppHandle, app: Shared, ids: Vec<String>) -> Result<Data, String> {
    let data = app.change(|d| {
        posting::remove(d, &ids);
        Ok(())
    })?;
    postings_changed(&handle, &data);
    Ok(data)
}

#[tauri::command(async)]
fn close_report(app: Shared, time: u64) -> Result<Data, String> {
    app.change(|d| {
        d.reports.retain(|r| r.time != time);
        Ok(())
    })
}

/// Ringkasan yang diminta lewat klik notifikasi. Hanya diberikan sekali.
#[tauri::command(async)]
fn wanted(app: Shared) -> Option<u64> {
    app.wanted.lock().unwrap().take()
}

/// Produk baru dari ekstensi Shopee menunggu ditunjukkan. Hanya diberikan sekali.
#[tauri::command(async)]
fn arrived(app: Shared) -> bool {
    app.arrived.swap(false, Ordering::SeqCst)
}

/// Tampilkan panel begitu ekstensi Shopee mengirim produk baru ke Studio.
fn watch_shopee(handle: AppHandle) {
    let app = handle.state::<App>();
    let mut arrivals = rupa::Arrivals::default();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        if app.engine.state().0 != "on" {
            continue;
        }
        let Ok(list) = rupa::get(rupa::port(), "/api/shopee/") else { continue };
        if arrivals.is_new(&list) {
            app.arrived.store(true, Ordering::SeqCst);
            let _ = handle.emit("arrived", ());
            view::show(&handle);
        }
    }
}

/// Kerjakan posting yang jamnya sudah tiba, satu per satu. Jalan terus selama aplikasi hidup, juga di tray.
fn schedule(handle: AppHandle) {
    let app = handle.state::<App>();
    let mut last = 0;
    let mut told = 0;
    loop {
        let now = log::now();
        // Lompatan waktu berarti aplikasi baru dibuka atau PC baru bangun.
        if now.saturating_sub(last) > 120_000 {
            let mut any = false;
            let changed = app.change(|d| {
                any = (last == 0 && posting::recover(d, now)) | posting::miss(d, now);
                Ok(())
            });
            if let (true, Ok(data)) = (any, changed) {
                postings_changed(&handle, &data);
            }
        }
        last = now;
        // Diberi tahu sekali untuk semua posting di jam yang sama.
        let soon = posting::soon(&app.store.lock().unwrap().data, now, 12_000);
        if let Some(time) = soon.filter(|t| *t != told) {
            told = time;
            announce(&app.data(), time, now);
        }
        let next = posting::due(&app.store.lock().unwrap().data, now).cloned();
        if let Some((item, one)) = next.and_then(|item| app.busy().ok().map(|one| (item, one))) {
            start_posting(&handle, &app, one, item);
            last = log::now();
        }
        if posting::settled(&app.store.lock().unwrap().data, log::now()) {
            let mut report = Default::default();
            let changed = app.change(|d| {
                report = posting::report(d, log::now());
                Ok(())
            });
            if let Ok(data) = changed {
                let _ = handle.emit("reports", &data.reports);
                // Tanpa notifikasi pun, ringkasannya sudah ada di panel.
                let _ = notify::show(&handle, &data, &report);
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Paling banyak tiga nama, sisanya jumlahnya saja.
fn crowd(all: impl Iterator<Item = String>) -> String {
    let mut names: Vec<String> = Vec::new();
    all.for_each(|name| if !names.contains(&name) { names.push(name) });
    let more = if names.len() > 3 { format!(" dan {} lainnya", names.len() - 3) } else { String::new() };
    names.truncate(3);
    names.join(", ") + &more
}

/// Pemberitahuan sebelum posting terjadwal mulai, supaya jendela atau HP yang bergerak sendiri tidak mengagetkan.
fn announce(data: &Data, time: u64, now: u64) {
    let list: Vec<_> = data.postings.iter().filter(|p| p.status == Status::Waiting && p.time == time).collect();
    let owners: Vec<_> = list.iter().filter_map(|p| data.accounts.iter().find(|a| a.id == p.account)).collect();
    let names = crowd(owners.iter().map(|a| format!("{} {}", platform(&a.kind), a.name)));
    let care = if owners.iter().any(|a| !a.kind.is_empty()) { "Jangan sentuh HP sampai selesai. Klik untuk menutup." } else { "Klik untuk menutup." };
    let lines = vec!["Posting terjadwal segera mulai".into(), names, care.into()];
    cover::announce(lines, Duration::from_millis(time - now + 2000));
}

fn start_posting(handle: &AppHandle, app: &App, one: MutexGuard<'_, ()>, item: Posting) {
    let ready = || {
        let mut data = app.data();
        // Bisa saja dibatalkan atau diubah tepat sebelum ini.
        let item = data.postings.iter().find(|p| p.id == item.id && p.status == Status::Waiting && p.time <= log::now()).cloned();
        let Some(item) = item else { return Ok(None) };
        let account = data.accounts.iter().find(|a| a.id == item.account).cloned().ok_or("Akunnya sudah dihapus.")?;
        let task = data.task(&item.task).map_err(|_| "Tugasnya sudah dihapus.")?.clone();
        posting::check(&task)?;
        // Data dev adalah salinan; memposting dari sana bisa menggandakan posting panel yang asli.
        if tauri::is_dev() && (!account.kind.is_empty() || runner::facebook(&account.page)) {
            return Err("Mode dev tidak memposting. Pakai Panel Posting yang asli.".into());
        }
        if !std::path::Path::new(&item.video).is_file() {
            return Err("File videonya sudah tidak ada.".to_string());
        }
        Ok(Some(Work { account, task, video: item.video, content: item.content, title: item.title, button: item.button, from: 0, only: false, posting: Some(item.id) }))
    };
    match ready() {
        Ok(None) => {}
        Ok(Some(work)) => {
            // Bila statusnya tidak bisa disimpan, jangan memposting.
            if app.posting(handle, &item.id, |p| (p.status, p.note, p.shot, p.tell) = (Status::Running, String::new(), String::new(), !p.manual)).is_ok() {
                let _ = execute(handle, app, one, work);
            }
        }
        Err(text) => {
            app.note(handle, Entry { kind: "fail".into(), task: item.task.clone(), text: format!("Posting {}: {text}", item.video), ..Default::default() });
            let _ = app.posting(handle, &item.id, |p| (p.status, p.note, p.done, p.tell) = (Status::Failed, text, log::now(), !p.manual));
        }
    }
}

/// Keterangan langkah untuk log: apa yang dicari, isinya, dan halaman saat itu.
fn describe(step: &Step, value: &Result<String, String>, runner: &mut dyn Driver) -> String {
    let mut lines = vec![format!("Aksi: {}", step.action)];
    if !step.target.is_empty() {
        lines.push(format!("Sasaran ({}): {}", step.by, step.target));
        lines.push(format!("Batas menunggu: {} detik", step.timeout));
    }
    if let Some(value) = value.as_ref().ok().filter(|v| !v.is_empty()) {
        lines.push(format!("Isi: {value}"));
    }
    lines.extend(runner.place());
    lines.join("\n")
}

/// Nama file gambar layar yang disimpan.
fn keep_shot(app: &App, runner: &mut dyn Driver) -> Option<String> {
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_millis();
    let dir = app.dir.join("gagal");
    std::fs::create_dir_all(&dir).ok()?;
    let shot = runner.shot().ok()?;
    let name = format!("{time}.{}", if is_png(&shot) { "png" } else { "jpg" });
    std::fs::write(dir.join(&name), shot).ok()?;
    Some(name)
}

/// Folder `tools\scrcpy` di samping exe; saat pengembangan, di folder proyek. Tanpa folder ini hanya fitur HP yang tidak jalan.
fn tools_dir() -> PathBuf {
    let inside = |dir: &std::path::Path| dir.join("tools").join("scrcpy");
    let exe = std::env::current_exe().unwrap_or_default();
    let found = exe.ancestors().skip(1).map(inside).find(|d| d.join("adb.exe").is_file());
    found.unwrap_or_else(|| inside(exe.parent().unwrap_or(&exe)))
}

/// Folder data di samping exe; saat pengembangan, di folder proyek.
fn data_dir() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("PANEL_DATA") {
        return Ok(dir.into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let parent = exe.parent().ok_or("Lokasi aplikasi tidak dikenal.")?;
    let root = exe.ancestors().find(|d| d.join("app").join("Cargo.toml").is_file()).unwrap_or(parent);
    Ok(root.join("data"))
}

fn main() {
    let mut builder = tauri::Builder::default();
    if tauri::is_dev() || std::env::var_os("PANEL_DATA").is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if let Some(time) = notify::clicked(app, args) {
                *app.state::<App>().wanted.lock().unwrap() = Some(time);
                let _ = app.emit("wanted", ());
            }
            view::show(app);
        }));
    }
    builder
        .on_page_load(|webview, _| view::watch_frame(&webview.window()))
        .setup(|app| {
            // Notifikasi dev diklik setelah panel dev ditutup. Tanpa Dev.bat, yang terbuka adalah data panel asli.
            if tauri::is_dev() && std::env::var_os("PANEL_DATA").is_none() && notify::clicked(app.handle(), std::env::args()).is_some() {
                std::process::exit(0);
            }
            let dir = data_dir()?;
            let store = Store::open(dir.clone())?;
            // Folder yang sedang tidak ada (misalnya drive dilepas) tidak boleh menghalangi aplikasi terbuka.
            for folder in store.data.sources.iter().map(|s| &s.folder).chain([&store.data.folder]) {
                let _ = allow_folder(app.handle(), folder);
            }
            let mut log = Log::open(dir.join("log.jsonl"));
            log.adopt(&store.data.tasks.iter().map(|t| (t.id.clone(), t.name.clone())).collect::<Vec<_>>());
            let log = Mutex::new(log);
            app.manage(App { engine: engine::Engine::new(&dir), studio: produce::Studio::open(&dir), mirror: Mutex::new(None), adb: adb::Adb { dir: tools_dir() }, log, store: Mutex::new(store), dir, working: Mutex::new(()), stop: AtomicBool::new(false), pause: AtomicBool::new(false), job: Default::default(), view: Default::default(), cover: Default::default(), in_tray: AtomicBool::new(false), wanted: Mutex::new(notify::clicked(app.handle(), std::env::args())), arrived: AtomicBool::new(false), unwritten: Default::default() });
            notify::register(app.handle());
            view::tray(app)?;
            let handle = app.handle().clone();
            std::thread::spawn(move || schedule(handle));
            let handle = app.handle().clone();
            // Dinyalakan sejak awal, supaya ekstensi Shopee bisa mengirim produk. Kegagalannya tampil di tab Studio.
            std::thread::spawn(move || handle.state::<App>().engine.start());
            let handle = app.handle().clone();
            std::thread::spawn(move || watch_shopee(handle));
            let handle = app.handle().clone();
            std::thread::spawn(move || write_sheets(handle));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load, save_content, revert_content, sync_rupa, select_video, save_steps, add_task, rename_task, lock_task, set_hidden, select_task, delete_task, export_tasks, import_tasks, save_slots, delete_slots, save_account, chrome_paths, open_profile, select_account, status, phones, phone_apps, phone_user, keyword, capture, set_theme, mirror_start, mirror_stop, mirror_send, mirror_paste, mirror_lock, mirror_volume,
            open_chrome, close_chrome, import_cookies, videos, set_folder, pick_folder, select_source, save_source, delete_source, read_source, fill_source, set_source_time, set_source_content, open_source, sample, stop, pause, pick, run, add_postings, set_posting, retry_postings, delete_postings, close_report, wanted, arrived, session, show_step, read_log, clear_log, posting_video, posting_files, read_shot, view::compact, view::to_tray,
            produce::produce_state, produce::produce_products, produce::produce_image, produce::produce_photo, produce::produce_history, produce::produce_style, produce::produce_form, produce::produce_adjust, produce::produce_poses, produce::produce_sent, produce::produce_delete_preset, produce::produce_options, produce::produce_choices, produce::produce_item, produce::produce_use, produce::produce_plan, produce::produce_start, produce::produce_act, produce::produce_stop, produce::produce_lock, produce::studio_state, produce::studio_start, produce::studio_link, produce::shopee_open, produce::produce_flow, produce::produce_credits, produce::produce_save_flow, produce::produce_select_flow, produce::produce_delete_flow
        ])
        .build(tauri::generate_context!())
        .expect("Panel Posting gagal dibuka")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                *app.state::<App>().mirror.lock().unwrap() = None;
            }
            // `code` kosong berarti jendela terakhir hilang, bukan perintah Keluar.
            if let RunEvent::ExitRequested { code: None, api, .. } = event {
                if app.state::<App>().in_tray.load(Ordering::SeqCst) {
                    api.prevent_exit();
                }
            }
        });
}
