//! Sambungan ke Rupa Studio: membaca produk dan videonya, dan meminta gambar serta prompt untuk tab Produksi.

use crate::store::Content;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Product {
    pub code: String,
    pub title: String,
    pub content: Content,
}

/// Kunci pencocokan video. Windows tidak membedakan huruf besar dan kecil.
pub fn key(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

pub const OFF: &str = "Rupa Studio sedang mati.";

pub fn port() -> u16 {
    std::env::var("PANEL_RUPA_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(3211)
}

/// Aplikasi tray Rupa Studio di PC ini. Folder lain dipilih pengguna sekali bila tidak ada di sini.
const FOLDER: &str = r"D:\Karakter Model\RupaStudio";
const PROGRAM: &str = "Rupa Studio.exe";

pub fn is_on() -> bool {
    std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port()).into(), Duration::from_millis(300)).is_ok()
}

/// Program Rupa Studio di `folder`, atau di tempat biasanya bila `folder` kosong.
pub fn program(folder: &str) -> Option<PathBuf> {
    let path = PathBuf::from(if folder.is_empty() { FOLDER } else { folder }).join(PROGRAM);
    path.is_file().then_some(path)
}

/// Ikonnya sudah ada di tray, walau servernya mungkin mati. Namanya sama dengan di `tray/RupaStudio.cs`.
fn in_tray() -> bool {
    let name = windows::core::HSTRING::from(format!(r"Local\RupaStudio-{}", port()));
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &name).map(|handle| CloseHandle(handle)).is_ok() }
}

/// Nyalakan di tray tanpa membuka browser, lalu tunggu sampai menjawab.
pub fn start(program: &Path) -> Result<(), String> {
    if is_on() {
        return Ok(());
    }
    // Membuka program kedua kali hanya membuka browser, jadi server yang mati dinyalakan lewat ikon yang sudah ada.
    let option = if in_tray() { "--restart" } else { "--hidden" };
    let mut command = std::process::Command::new(program);
    command.arg(option).env("RUPA_PORT", port().to_string()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // Setelan mode dev panel tidak boleh terbawa ke program yang dibuka dari Studio.
    for name in ["PANEL_DATA", "WEBVIEW2_USER_DATA_FOLDER", "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "CARGO_TARGET_DIR"] {
        command.env_remove(name);
    }
    command.spawn().map_err(|e| format!("Rupa Studio tidak bisa dinyalakan: {e}"))?;
    let end = Instant::now() + Duration::from_secs(40);
    while Instant::now() < end {
        if is_on() && get(port(), "/api/shopee/products").is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Err("Rupa Studio belum menjawab. Klik kanan ikonnya di dekat jam, lalu pilih Lihat log.".into())
}

/// Kode status dan isi jawaban. Kode galat bukan `Err`, supaya pesan dari Studio bisa dibaca.
fn send(port: u16, seconds: u64, path: &str, post: Option<(&str, &[u8])>) -> Result<(u16, Vec<u8>), String> {
    // Port tertutup di Windows baru gagal setelah sekitar 2 detik bila tidak dibatasi.
    std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(300)).map_err(|_| OFF.to_string())?;
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(seconds))).http_status_as_error(false).build().into();
    let url = format!("http://127.0.0.1:{port}{path}");
    let reply = match post {
        Some((kind, body)) => agent.post(url).header("X-Rupa", "1").header("Content-Type", kind).send(body),
        None => agent.get(url).call(),
    };
    let mut reply = reply.map_err(|e| format!("Rupa Studio tidak menjawab: {e}"))?;
    let status = reply.status().as_u16();
    let body = reply.body_mut().with_config().limit(64 << 20).read_to_vec().map_err(|e| format!("Jawaban Rupa Studio terputus: {e}"))?;
    Ok((status, body))
}

/// Jawaban 2xx saja; selain itu pesan dari Studio.
fn good((status, body): (u16, Vec<u8>)) -> Result<Vec<u8>, String> {
    if (200..300).contains(&status) {
        return Ok(body);
    }
    let text: String = String::from_utf8_lossy(&body).trim().chars().take(300).collect();
    Err(if text.is_empty() { format!("Rupa Studio menjawab {status}.") } else { text })
}

fn json(body: &[u8]) -> Result<Value, String> {
    serde_json::from_slice(body).map_err(|_| "Data Rupa Studio tidak dikenali.".into())
}

pub fn bytes(port: u16, path: &str) -> Result<Vec<u8>, String> {
    good(send(port, 60, path, None)?)
}

pub fn get(port: u16, path: &str) -> Result<Value, String> {
    json(&bytes(port, path)?)
}

/// `None` berarti Studio sedang mengerjakan yang lain.
pub fn post(port: u16, path: &str, kind: &str, body: &[u8]) -> Result<Option<Value>, String> {
    let reply = send(port, 300, path, Some((kind, body)))?;
    if reply.0 == 409 { Ok(None) } else { json(&good(reply)?).map(Some) }
}

/// Isian formulir dengan berkas gambar, seperti yang dikirim halaman Rupa Studio.
pub struct Form {
    mark: String,
    body: Vec<u8>,
}

impl Form {
    pub fn new() -> Self {
        Form { mark: format!("panel-{}", uuid::Uuid::new_v4()), body: Vec::new() }
    }

    pub fn text(&mut self, name: &str, value: &str) {
        self.body.extend(format!("--{}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n", self.mark).bytes());
    }

    pub fn image(&mut self, name: &str, bytes: &[u8]) {
        self.body.extend(format!("--{}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n", self.mark).bytes());
        self.body.extend(bytes);
        self.body.extend(b"\r\n");
    }

    pub fn post(mut self, port: u16, path: &str) -> Result<Option<Value>, String> {
        self.body.extend(format!("--{}--\r\n", self.mark).bytes());
        post(port, path, &format!("multipart/form-data; boundary={}", self.mark), &self.body)
    }
}

pub fn fetch() -> Result<BTreeMap<String, Product>, String> {
    let list = get(port(), "/api/shopee/products")?;
    list.as_array().map(|items| products(items)).ok_or_else(|| "Data Rupa Studio tidak dikenali.".into())
}

fn products(items: &[Value]) -> BTreeMap<String, Product> {
    let text = |item: &Value, name: &str| item[name].as_str().unwrap_or("").to_string();
    let mut out = BTreeMap::new();
    for item in items {
        let product = Product { code: text(item, "code"), title: text(item, "title"), content: split(&text(item, "caption"), &text(item, "affiliate")) };
        for path in item["videos"].as_array().into_iter().flatten().filter_map(|v| v["path"].as_str()) {
            out.insert(key(path), product.clone());
        }
    }
    out
}

/// Caption Rupa Studio sering sudah memuat baris link dan hashtag. Dipisah supaya tidak tertulis dua kali.
fn split(caption: &str, link: &str) -> Content {
    let link = link.trim();
    let mut lines: Vec<&str> = caption.lines().map(str::trim_end).filter(|l| link.is_empty() || l.trim() != link).collect();
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    let hashtag = if lines.last().is_some_and(|l| l.trim_start().starts_with('#')) { lines.pop().unwrap_or("").trim() } else { "" };
    let caption = lines.join("\n").trim().to_string();
    // Link di tengah kalimat dibiarkan di tempatnya.
    let link = if !link.is_empty() && caption.contains(link) { "" } else { link };
    Content { caption, link: link.into(), hashtag: hashtag.into(), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn link_and_hashtags_are_separated_once() {
        let c = split("Halo 🎾\nbaris dua\nhttps://s.shopee.co.id/a\n#satu #dua NR18", "https://s.shopee.co.id/a");
        assert_eq!((c.caption.as_str(), c.link.as_str(), c.hashtag.as_str()), ("Halo 🎾\nbaris dua", "https://s.shopee.co.id/a", "#satu #dua NR18"));
        let c = split("Cek https://s.shopee.co.id/a ya", "https://s.shopee.co.id/a");
        assert_eq!((c.caption.as_str(), c.link.as_str()), ("Cek https://s.shopee.co.id/a ya", ""));
        assert_eq!(split("Teks saja", "l"), Content { caption: "Teks saja".into(), link: "l".into(), ..Default::default() });
        assert_eq!(split("", ""), Content::default());
    }

    #[test]
    fn products_are_found_by_video() {
        let list = products(&[json!({"code":"P1","title":"T","caption":"c","affiliate":"l","videos":[{"path":"D:\\A\\B.mp4"},{"path":"D:\\A\\c.mp4"}]}), json!({"code":"P2","videos":[]})]);
        assert_eq!(list.len(), 2);
        assert_eq!(list[&key("d:/a/b.MP4")].code, "P1");
    }

    #[test]
    fn the_studio_program_must_exist_in_the_chosen_folder() {
        let dir = std::env::temp_dir().join(format!("panel-uji-studio-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let folder = dir.display().to_string();
        assert_eq!(program(&folder), None);
        std::fs::write(dir.join(PROGRAM), b"").unwrap();
        assert_eq!(program(&folder), Some(dir.join(PROGRAM)));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
