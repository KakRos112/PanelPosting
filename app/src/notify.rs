//! Notifikasi Windows sesudah jadwal atau produksi selesai. Kliknya datang lewat alamat khusus yang didaftarkan ke exe ini,
//! jadi tetap berfungsi dari Notification Center, juga saat jendelanya di tray atau aplikasinya sudah ditutup.

use crate::posting::{Posting, Report, Status};
use crate::store::Data;
use crate::App;
use tauri::{AppHandle, Manager};
use windows::core::{Result, HSTRING};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Win32::Media::Multimedia::mciSendStringW;
use windows::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

const ICON: &[u8] = include_bytes!("../icons/icon.png");
const CHIME: &[u8] = include_bytes!("../sounds/selesai.mp3");

/// Nama aplikasi di mata Windows, sekaligus skema alamat kliknya. Dev memakai nama sendiri.
fn name(handle: &AppHandle) -> &str {
    &handle.config().identifier
}

fn set(key: &str, value: &str, text: &str) -> Result<()> {
    let data: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let (key, value) = (HSTRING::from(format!("Software\\Classes\\{key}")), HSTRING::from(value));
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &value, REG_SZ.0, Some(data.as_ptr().cast()), (data.len() * 2) as u32) }.ok()
}

/// Berkas bawaan exe yang perlu ada di disk supaya bisa dibuka Windows.
fn placed(handle: &AppHandle, name: &str, content: &[u8]) -> std::path::PathBuf {
    let path = handle.state::<App>().dir.join(name);
    if std::fs::read(&path).ok().as_deref() != Some(content) {
        let _ = std::fs::write(&path, content);
    }
    path
}

/// Suara produksi selesai. Diputar dari sini, bukan dari halamannya, karena jendela panel dibuang selagi di tray.
pub fn chime(handle: &AppHandle) {
    let path = placed(handle, "selesai.mp3", CHIME);
    std::thread::spawn(move || {
        let send = |command: &str| unsafe { mciSendStringW(&HSTRING::from(command), None, None) };
        if send(&format!("open \"{}\" type mpegvideo alias selesai", path.display())) == 0 {
            send("play selesai wait");
            send("close selesai");
        }
    });
}

/// Daftarkan nama, ikon, dan alamat klik untuk pengguna Windows ini. Diulang tiap aplikasi dibuka, supaya tetap benar bila foldernya dipindah.
pub fn register(handle: &AppHandle) {
    let name = name(handle);
    let icon = placed(handle, "notifikasi.png", ICON);
    let app = format!("AppUserModelId\\{name}");
    let _ = set(&app, "DisplayName", if tauri::is_dev() { "Panel Posting DEV" } else { "Panel Posting" });
    let _ = set(&app, "IconUri", &icon.display().to_string());
    if let Ok(exe) = std::env::current_exe() {
        let _ = set(name, "", "URL:Panel Posting");
        let _ = set(name, "URL Protocol", "");
        let _ = set(&format!("{name}\\shell\\open\\command"), "", &format!("\"{}\" \"%1\"", exe.display()));
    }
}

/// Ringkasan yang diklik, bila aplikasi dibuka dari notifikasi.
pub fn clicked(handle: &AppHandle, args: impl IntoIterator<Item = String>) -> Option<u64> {
    args.into_iter().skip(1).find_map(|arg| address(name(handle), &arg))
}

fn address(name: &str, arg: &str) -> Option<u64> {
    arg.strip_prefix(name)?.strip_prefix(":")?.trim_matches('/').parse().ok()
}

pub fn show(handle: &AppHandle, data: &Data, report: &Report) -> Result<()> {
    let Some((title, lines, fine)) = summary(data, report) else { return Ok(()) };
    toast(handle, report.time, std::iter::once(&title).chain(&lines), fine)
}

/// Klik notifikasi produksi membuka tab Produksi; angkanya bukan waktu ringkasan posting mana pun.
const PRODUCTION: u64 = 0;

/// Produksi selesai. Yang berhasil sudah bersuara lewat `chime`.
pub fn produced(handle: &AppHandle, title: &str, text: &str, good: bool) -> Result<()> {
    toast(handle, PRODUCTION, [&title.to_string(), &text.to_string()], good)
}

fn toast<'a>(handle: &AppHandle, link: u64, texts: impl IntoIterator<Item = &'a String>, silent: bool) -> Result<()> {
    let texts: String = texts.into_iter().map(|t| format!("<text>{}</text>", escape(t))).collect();
    let xml = format!(
        r#"<toast activationType="protocol" launch="{}:{}"><visual><binding template="ToastGeneric">{texts}</binding></visual><audio {}/></toast>"#,
        name(handle),
        link,
        if silent { r#"silent="true""# } else { r#"src="ms-winsoundevent:Notification.Default""# }
    );
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(name(handle)))?.Show(&ToastNotification::CreateToastNotification(&doc)?)
}

fn escape(text: &str) -> String {
    let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    clean.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Judul, isi, dan apakah semuanya berhasil. Yang bermasalah ditulis dulu karena ruangnya terbatas.
fn summary(data: &Data, report: &Report) -> Option<(String, Vec<String>, bool)> {
    let kinds = [(Status::Failed, "gagal", "Gagal"), (Status::Check, "perlu dicek", "Perlu dicek"), (Status::Missed, "terlewat", "Terlewat"), (Status::Posted, "berhasil", "Berhasil")];
    let (mut counts, mut lines, mut fine) = (Vec::new(), Vec::new(), true);
    for (status, word, label) in kinds {
        let list: Vec<&Posting> = data.postings.iter().filter(|p| p.status == status && report.ids.contains(&p.id)).collect();
        if list.is_empty() {
            continue;
        }
        let names = crate::crowd(list.iter().map(|p| match data.accounts.iter().find(|a| a.id == p.account) {
            Some(a) => format!("{} {}", crate::platform(&a.kind).split(' ').next().unwrap_or_default(), a.name),
            None => "Akun dihapus".into(),
        }));
        let mut line = format!("{label}: {names}");
        if status == Status::Posted {
            counts.insert(0, format!("{} {word}", list.len()));
        } else {
            fine = false;
            counts.push(format!("{} {word}", list.len()));
            if let [one] = list[..] {
                let note: String = one.note.chars().take(90).collect();
                line += &format!(". {note}{}", if one.note.chars().count() > 90 { "…" } else { "" });
            }
        }
        lines.push(line);
    }
    // Windows hanya menampilkan judul dan dua teks.
    if lines.len() > 2 {
        let rest = lines.split_off(1).join(". ");
        lines.push(rest);
    }
    (!counts.is_empty()).then(|| (format!("Posting selesai: {}", counts.join(", ")), lines, fine))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Account;

    fn data(list: &[(&str, &str, Status, &str)]) -> (Data, Report) {
        let mut data = Data::default();
        for (at, (kind, name, status, note)) in list.iter().enumerate() {
            let id = at.to_string();
            data.accounts.push(Account { id: id.clone(), kind: kind.to_string(), name: name.to_string(), ..Default::default() });
            data.postings.push(Posting { id: id.clone(), account: id, status: *status, note: note.to_string(), ..Default::default() });
        }
        let ids = data.postings.iter().map(|p| p.id.clone()).collect();
        (data, Report { time: 1, ids })
    }

    #[test]
    fn problems_come_first_and_unclear_is_not_failed() {
        let (d, r) = data(&[("", "Ros", Status::Posted, "ok"), ("shopee", "Melda", Status::Failed, "Tombol tidak ketemu."), ("tiktok", "Ros", Status::Posted, "ok")]);
        let (title, lines, fine) = summary(&d, &r).unwrap();
        assert_eq!(title, "Posting selesai: 2 berhasil, 1 gagal");
        assert_eq!(lines, ["Gagal: Shopee Melda. Tombol tidak ketemu.", "Berhasil: Facebook Ros, TikTok Ros"]);
        assert!(!fine);
        let (d, r) = data(&[("", "Ros", Status::Check, "")]);
        assert_eq!(summary(&d, &r).unwrap().0, "Posting selesai: 1 perlu dicek");
        let (d, r) = data(&[("", "Ros", Status::Posted, "")]);
        assert!(summary(&d, &r).unwrap().2);
        assert!(summary(&d, &Report::default()).is_none(), "semua catatannya sudah dihapus");
    }

    #[test]
    fn many_accounts_are_counted_and_text_is_safe() {
        let list: Vec<_> = ["a", "b", "c", "d", "e"].map(|n| ("tiktok", n, Status::Failed, "x")).to_vec();
        let (d, r) = data(&list);
        assert_eq!(summary(&d, &r).unwrap().1, ["Gagal: TikTok a, TikTok b, TikTok c dan 2 lainnya"]);
        assert_eq!(escape("a<b>&\u{1}c"), "a&lt;b&gt;&amp; c");
    }

    #[test]
    fn only_our_own_address_counts_as_a_click() {
        assert_eq!(address("id.x", "id.x:123"), Some(123));
        assert_eq!(address("id.x", "id.x://123/"), Some(123));
        assert_eq!(address("id.x", "id.x:data"), None);
        assert_eq!(address("id.x", "--123"), None);
    }
}
