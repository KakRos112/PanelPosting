//! Mesin Rupa Studio: server Node di folder `studio`, dijalankan tanpa jendela dan ikut berhenti saat panel keluar.

use crate::{adb, rupa};
use std::io::Write;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::*;

/// Hanya tampilan panel yang boleh memuat halaman Studio di dalamnya.
const PARENTS: &str = "http://tauri.localhost http://127.0.0.1:1430 http://localhost:1430";

pub struct Engine {
    /// Data Studio, terpisah dari kodenya
    data: PathBuf,
    child: Mutex<Option<Child>>,
    /// Windows mematikan server dan Codex miliknya begitu panel keluar, juga bila panelnya macet.
    job: Option<isize>,
    starting: AtomicBool,
    error: Mutex<String>,
}

impl Engine {
    pub fn new(dir: &Path) -> Self {
        Engine { data: dir.join("studio"), child: Mutex::new(None), job: job(), starting: AtomicBool::new(false), error: Mutex::new(String::new()) }
    }

    /// `on`, `start`, atau `off`, beserta alasan terakhir gagal menyala.
    pub fn state(&self) -> (&'static str, String) {
        if self.starting.load(Ordering::SeqCst) {
            return ("start", String::new());
        }
        if self.alive() && rupa::is_on() {
            return ("on", String::new());
        }
        ("off", self.error.lock().unwrap().clone())
    }

    fn alive(&self) -> bool {
        self.child.lock().unwrap().as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }

    /// Nyalakan dan tunggu sampai menjawab. Tidak apa-apa bila sudah menyala.
    pub fn start(&self) -> Result<(), String> {
        if self.starting.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let done = self.launch();
        *self.error.lock().unwrap() = done.as_ref().err().cloned().unwrap_or_default();
        self.starting.store(false, Ordering::SeqCst);
        done
    }

    fn launch(&self) -> Result<(), String> {
        if self.alive() {
            if rupa::is_on() {
                return Ok(());
            }
            self.stop();
        }
        if rupa::is_on() {
            return Err(format!("Port {} sudah dipakai program lain, biasanya Rupa Studio lama. Klik kanan ikonnya di dekat jam, pilih Keluar, lalu coba lagi.", rupa::port()));
        }
        let folder = folder().ok_or("Folder studio tidak ada di folder Panel Posting.")?;
        if !folder.join("node_modules").join("sharp").is_dir() {
            return Err(format!("Komponen Studio belum terpasang. Jalankan npm install di {}.", folder.display()));
        }
        std::fs::create_dir_all(&self.data).map_err(|e| format!("Folder data Studio tidak bisa dibuat: {e}"))?;
        let log = self.log();
        let old = std::fs::metadata(&log).is_ok_and(|m| m.len() > 1_000_000);
        let mut file = std::fs::OpenOptions::new().create(true).write(true).append(!old).truncate(old).open(&log).map_err(|e| format!("Log Studio tidak bisa ditulis: {e}"))?;
        let _ = writeln!(file, "--- Server dinyalakan");
        let copy = file.try_clone().map_err(|e| e.to_string())?;
        let mut command = adb::quiet(Path::new("node"));
        command.arg("server.js").current_dir(folder).stdout(file).stderr(copy);
        command.env("RUPA_DATA", &self.data).env("RUPA_PORT", rupa::port().to_string()).env("RUPA_FRAME", PARENTS);
        // Setelan mode dev panel tidak boleh terbawa ke program yang dibuka dari Studio.
        for name in ["PANEL_DATA", "WEBVIEW2_USER_DATA_FOLDER", "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "CARGO_TARGET_DIR"] {
            command.env_remove(name);
        }
        let mut child = command.spawn().map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { "Node.js belum terpasang di PC ini. Pasang Node.js 24 atau lebih baru.".into() } else { format!("Studio tidak bisa dinyalakan: {e}") })?;
        if let Some(job) = self.job {
            if let Err(e) = unsafe { AssignProcessToJobObject(HANDLE(job as _), HANDLE(child.as_raw_handle())) } {
                let _ = child.kill();
                return Err(format!("Studio tidak bisa dinyalakan: {}", e.message()));
            }
        }
        *self.child.lock().unwrap() = Some(child);
        let end = Instant::now() + Duration::from_secs(40);
        while Instant::now() < end {
            if !self.alive() {
                return Err(format!("Studio berhenti saat dinyalakan. Lihat {}.", log.display()));
            }
            if rupa::is_on() && rupa::get(rupa::port(), "/api/shopee/products").is_ok() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Err(format!("Studio belum menjawab. Lihat {}.", log.display()))
    }

    fn log(&self) -> PathBuf {
        self.data.with_file_name("studio.log")
    }

    fn stop(&self) {
        if let Some(mut child) = self.child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Folder `studio` di samping exe; saat pengembangan, di folder proyek.
fn folder() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().skip(1).map(|d| d.join("studio")).find(|d| d.join("server.js").is_file())
}

fn job() -> Option<isize> {
    unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut limit = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limit as *const _ as *const _, size_of_val(&limit) as u32).ok()?;
        Some(job.0 as isize)
    }
}
