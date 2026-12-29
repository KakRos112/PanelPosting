//! Ekspor dan impor tugas lewat file JSON. Isinya hanya nama, jenis, dan langkah; akun, caption, dan jadwal tidak ikut.

use crate::store::{self, Data, Task};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH};

const FORMAT: &str = "panel-posting-tugas";
const VERSION: u32 = 1;
const CHROME: &[&str] = &["open", "click", "type", "upload", "wait", "key", "delay", "publish", "halt", "repeat", "note", "close", "window"];
const PHONE: &[&str] = &["wake", "send", "share", "app", "product", "close", "home", "scroll", "if", "endif", "click", "type", "wait", "key", "delay", "publish", "halt", "repeat", "note"];

#[derive(Serialize, Deserialize)]
struct Bundle {
    format: String,
    version: u32,
    tasks: Vec<Task>,
}

/// Isi file untuk tugas ini saja.
pub fn pack(tasks: &[&Task]) -> Result<String, String> {
    let tasks = tasks.iter().map(|t| Task { id: String::new(), locked: false, ..(*t).clone() }).collect();
    serde_json::to_string_pretty(&Bundle { format: FORMAT.into(), version: VERSION, tasks }).map_err(|e| e.to_string())
}

/// Tambahkan tugas dari isi file. Tugas yang sudah ada tidak pernah ditimpa. Mengembalikan nama dan jenis tiap tugas baru.
pub fn unpack(data: &mut Data, text: &str) -> Result<Vec<[String; 2]>, String> {
    let head: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "File ini bukan file tugas Panel Posting.")?;
    if head["format"] != FORMAT {
        return Err("File ini bukan file tugas Panel Posting.".into());
    }
    if head["version"].as_u64().is_none_or(|v| v > VERSION.into()) {
        return Err("File ini dibuat oleh Panel Posting yang lebih baru. Perbarui panel ini dulu.".into());
    }
    let bundle: Bundle = serde_json::from_value(head).map_err(|e| format!("Isi file tugas rusak: {e}"))?;
    if bundle.tasks.is_empty() {
        return Err("File ini tidak berisi tugas.".into());
    }
    let mut made: Vec<Task> = Vec::new();
    for mut task in bundle.tasks {
        let title = task.name.trim().to_string();
        if title.is_empty() {
            return Err("Ada tugas tanpa nama di file ini.".into());
        }
        let known = match task.kind.as_str() {
            "" => CHROME,
            "tiktok" | "shopee" => PHONE,
            _ => return Err(format!("Tugas \"{title}\" untuk platform yang belum didukung panel ini.")),
        };
        if let Some(step) = task.steps.iter().find(|s| !known.contains(&s.action.as_str())) {
            return Err(format!("Langkah \"{}\" di tugas \"{title}\" memakai aksi yang tidak dikenal.", step.label));
        }
        let used = |name: &str| data.tasks.iter().chain(&made).any(|t| t.kind == task.kind && t.name == name);
        task.name = std::iter::once(title.clone()).chain((2..).map(|n| format!("{title} ({n})"))).find(|n| !used(n)).unwrap_or(title);
        task.id = store::id();
        task.locked = false;
        task.renew();
        store::renew(&mut task.steps);
        task.steps.iter_mut().for_each(|s| s.timeout = s.timeout.clamp(0.1, 1800.0));
        made.push(task);
    }
    // Buka tugas barunya bila cocok dengan akun yang sedang dipilih.
    let kind = data.kind();
    if let Some(task) = made.iter().find(|t| t.kind == kind) {
        data.task = task.id.clone();
    }
    let names = made.iter().map(|t| [t.name.clone(), t.kind.clone()]).collect();
    data.tasks.extend(made);
    Ok(names)
}

/// Nama file dari nama tugas, tanpa karakter yang dilarang Windows.
pub fn file_name(name: &str) -> String {
    let clean: String = name.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '-' } else { c }).take(80).collect();
    format!("Tugas {}.json", clean.trim().trim_end_matches('.'))
}

/// Jendela Simpan milik Windows. `None` bila dibatalkan.
pub fn ask_path(owner: isize, name: &str) -> Result<Option<PathBuf>, String> {
    let name = HSTRING::from(name);
    ask(owner, move |owner| unsafe { dialog(owner, &name) })
}

/// Jendela pilih folder milik Windows. `None` bila dibatalkan.
pub fn ask_folder(owner: isize) -> Result<Option<PathBuf>, String> {
    ask(owner, |owner| unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        match dialog.Show(Some(owner)) {
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            shown => shown?,
        }
        let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0 as _));
        Ok(Some(PathBuf::from(text?)))
    })
}

fn ask(owner: isize, show: impl FnOnce(HWND) -> windows::core::Result<Option<PathBuf>> + Send + 'static) -> Result<Option<PathBuf>, String> {
    // Utas sendiri, karena jendela ini perlu mode COM-nya sendiri.
    std::thread::spawn(move || unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let made = show(HWND(owner as _));
        CoUninitialize();
        made
    })
    .join()
    .map_err(|_| "Jendela file tidak bisa dibuka.")?
    .map_err(|e: windows::core::Error| format!("Jendela file tidak bisa dibuka: {}", e.message()))
}

unsafe fn dialog(owner: HWND, name: &HSTRING) -> windows::core::Result<Option<PathBuf>> {
    let (label, pattern, extension) = (HSTRING::from("File tugas"), HSTRING::from("*.json"), HSTRING::from("json"));
    let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
    dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(label.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) }])?;
    dialog.SetDefaultExtension(&extension)?;
    dialog.SetFileName(name)?;
    match dialog.Show(Some(owner)) {
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
        shown => shown?,
    }
    let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
    let text = path.to_string();
    CoTaskMemFree(Some(path.0 as _));
    Ok(Some(PathBuf::from(text?)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Step;

    fn data() -> Data {
        let task = |id: &str, kind: &str, steps| Task { id: id.into(), name: "Unggah".into(), kind: kind.into(), locked: true, steps };
        let mut data = Data::default();
        data.task = "a".into();
        data.tasks = vec![task("a", "", store::starter("").1), task("b", "shopee", store::starter("shopee").1)];
        data
    }

    #[test]
    fn round_trip_adds_copies_without_touching_old_tasks() {
        let mut d = data();
        let text = pack(&d.tasks.iter().collect::<Vec<_>>()).unwrap();
        let names = unpack(&mut d, &format!("\u{feff}{text}")).unwrap();
        assert_eq!(names, [["Unggah (2)", ""], ["Unggah (2)", "shopee"]]);
        assert_eq!((d.tasks.len(), d.tasks[0].id.as_str(), d.tasks[0].locked, d.tasks[2].locked), (4, "a", true, false));
        assert_eq!(d.task, d.tasks[2].id);
        let bare = |t: &Task| serde_json::to_value(t.steps.iter().map(|s| Step { id: String::new(), ..s.clone() }).collect::<Vec<_>>()).unwrap();
        assert_eq!(bare(&d.tasks[1]), bare(&d.tasks[3]));
        assert!(d.tasks[1].steps.iter().all(|s| d.tasks[3].steps.iter().all(|n| n.id != s.id)));
        assert_eq!(unpack(&mut d, &text).unwrap()[0][0], "Unggah (3)");
    }

    #[test]
    fn copied_groups_point_at_their_own_header() {
        let mut d = data();
        let step = |id: &str, action: &str, group: &str| Step { id: id.into(), action: action.into(), group: group.into(), ..Default::default() };
        d.tasks[0].steps = vec![step("g", "note", "g"), step("x", "click", "g"), step("y", "click", ""), step("z", "click", "hilang")];
        let text = pack(&[&d.tasks[0]]).unwrap();
        unpack(&mut d, &text).unwrap();
        let steps = &d.tasks[2].steps;
        assert_ne!(steps[0].id, "g");
        assert_eq!(steps.iter().map(|s| s.group.clone()).collect::<Vec<_>>(), [steps[0].id.clone(), steps[0].id.clone(), String::new(), String::new()]);
    }

    #[test]
    fn bad_files_change_nothing() {
        let mut d = data();
        let good = pack(&[&d.tasks[0]]).unwrap();
        for bad in ["", "[]", "{\"tasks\":[]}", &good.replace("\"version\": 1", "\"version\": 2"), &good.replace("\"open\"", "\"hapus\""), &good.replace("\"kind\": \"\"", "\"kind\": \"lain\""), &good.replace("Unggah", " ")] {
            assert!(unpack(&mut d, bad).is_err(), "{bad}");
        }
        assert_eq!((d.tasks.len(), d.task.as_str()), (2, "a"));
        assert_eq!(file_name("A/B: c?"), "Tugas A-B- c-.json");
    }
}
