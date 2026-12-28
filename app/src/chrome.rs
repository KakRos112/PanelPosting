//! Menjalankan Google Chrome yang terinstal dengan folder data sendiri, lalu menemukan tab kerjanya.

use crate::cdp::Cdp;
use serde_json::{json, Value};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const NOTE: &str = "panel-port.json";
pub const HOME: &str = "https://www.facebook.com/";

pub fn program() -> Result<PathBuf, String> {
    ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|dir| PathBuf::from(dir).join(r"Google\Chrome\Application\chrome.exe"))
        .find(|path| path.is_file())
        .ok_or_else(|| "Google Chrome tidak ditemukan di PC ini.".into())
}

fn http(method: &str, url: &str) -> Result<Value, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(2))).build().into();
    let reply = if method == "PUT" { agent.put(url).send_empty() } else { agent.get(url).call() };
    reply.and_then(|mut r| r.body_mut().read_json()).map_err(|e| e.to_string())
}

/// Port Chrome yang sedang terbuka untuk folder ini. Alamat unik browser ikut dicocokkan,
/// supaya port yang sudah dipakai program lain tidak dikira Chrome milik akun ini.
pub fn running(dir: &Path) -> Option<u16> {
    let note: Value = serde_json::from_slice(&std::fs::read(dir.join(NOTE)).ok()?).ok()?;
    let port = u16::try_from(note["port"].as_u64()?).ok()?;
    // Port tertutup di Windows baru gagal setelah sekitar 2 detik bila tidak dibatasi.
    std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(300)).ok()?;
    let version = http("GET", &format!("http://127.0.0.1:{port}/json/version")).ok()?;
    (version["webSocketDebuggerUrl"].is_string() && version["webSocketDebuggerUrl"] == note["ws"]).then_some(port)
}

/// Matikan gelembung unduhan, yang tetap muncul di layar walau jendelanya disembunyikan. Hanya bisa selagi Chrome-nya tertutup.
pub fn hush_downloads(dir: &Path) {
    if running(dir).is_some() {
        return;
    }
    let path = dir.join("Default").join("Preferences");
    let mut all: Value = match std::fs::read(&path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(all) => all,
            // Berkas yang tidak dikenali dibiarkan, supaya loginnya tidak ikut hilang.
            Err(_) => return,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(_) => return,
    };
    if !all.is_object() || all["download_bubble"]["partial_view_enabled"] == json!(false) {
        return;
    }
    if !all["download_bubble"].is_object() {
        all["download_bubble"] = json!({});
    }
    all["download_bubble"]["partial_view_enabled"] = json!(false);
    let temp = path.with_extension("panel");
    let _ = std::fs::create_dir_all(dir.join("Default")).and_then(|_| std::fs::write(&temp, all.to_string())).and_then(|_| std::fs::rename(&temp, &path));
}

pub fn open(dir: &Path, extra: &[&str]) -> Result<u16, String> {
    if let Some(port) = running(dir) {
        return Ok(port);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("Folder akun tidak bisa dibuat: {e}"))?;
    let port = TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port();
    let mut child = Command::new(program()?)
        .arg(format!("--user-data-dir={}", dir.display()))
        .arg(format!("--remote-debugging-port={port}"))
        // Halaman tetap berjalan normal walau jendelanya tertutup jendela lain.
        .args(["--no-first-run", "--no-default-browser-check", "--disable-backgrounding-occluded-windows", "--disable-renderer-backgrounding"])
        .args(extra)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Chrome gagal dibuka: {e}"))?;
    let end = Instant::now() + Duration::from_secs(25);
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(250));
        if let Ok(version) = http("GET", &format!("http://127.0.0.1:{port}/json/version")) {
            let note = json!({ "port": port, "ws": version["webSocketDebuggerUrl"] });
            std::fs::write(dir.join(NOTE), note.to_string()).map_err(|e| e.to_string())?;
            return Ok(port);
        }
        if child.try_wait().ok().flatten().is_some() {
            return Err("Chrome akun ini sudah terbuka tanpa sambungan ke panel. Tutup jendelanya, lalu coba lagi.".into());
        }
    }
    Err("Chrome terbuka tetapi tidak merespons panel.".into())
}

pub fn browser(port: u16) -> Result<Cdp, String> {
    let version = http("GET", &format!("http://127.0.0.1:{port}/json/version"))?;
    Cdp::connect(version["webSocketDebuggerUrl"].as_str().ok_or("Alamat Chrome tidak ada.")?)
}

/// Tab kerja: tab Facebook bila ada, selain itu tab pertama.
pub fn page(port: u16) -> Result<Cdp, String> {
    tab(port, &["facebook.com/"])
}

/// Tab yang alamatnya memuat salah satu `wanted`, yang pertama didahulukan. Bila tidak ada, tab pertama.
pub fn tab(port: u16, wanted: &[&str]) -> Result<Cdp, String> {
    let list = http("GET", &format!("http://127.0.0.1:{port}/json/list"))?;
    let pages: Vec<&Value> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| t["type"] == "page" && !t["url"].as_str().unwrap_or("").starts_with("devtools://"))
        .collect();
    let found = wanted.iter().find_map(|w| pages.iter().find(|t| t["url"].as_str().unwrap_or("").contains(w))).or(pages.first());
    let target = match found {
        Some(target) => (*target).clone(),
        None => http("PUT", &format!("http://127.0.0.1:{port}/json/new?about:blank"))?,
    };
    watched(target["webSocketDebuggerUrl"].as_str().ok_or("Tab ini sedang dipakai DevTools. Tutup DevTools dulu.")?)
}

/// Tab baru di latar belakang, supaya halaman yang sedang dibuka pengguna tidak berpindah. Hasilnya juga ID untuk `close_tab`.
pub fn aside(port: u16) -> Result<(Cdp, String), String> {
    let made = browser(port)?.call("Target.createTarget", json!({ "url": "about:blank", "background": true }))?;
    let id = made["targetId"].as_str().ok_or("Tab baru tidak bisa dibuka.")?.to_string();
    match watched(&format!("ws://127.0.0.1:{port}/devtools/page/{id}")) {
        Ok(cdp) => Ok((cdp, id)),
        Err(e) => {
            close_tab(port, &id);
            Err(e)
        }
    }
}

pub fn close_tab(port: u16, id: &str) {
    let _ = browser(port).and_then(|mut b| b.call("Target.closeTarget", json!({ "targetId": id })));
}

fn watched(url: &str) -> Result<Cdp, String> {
    let mut cdp = Cdp::connect(url)?;
    for domain in ["Page.enable", "DOM.enable", "Runtime.enable"] {
        cdp.call(domain, json!({}))?;
    }
    Ok(cdp)
}

/// Tutup dengan rapi supaya cookies tersimpan ke disk.
pub fn close(dir: &Path) -> Result<(), String> {
    let Some(port) = running(dir) else { return Ok(()) };
    browser(port)?.call("Browser.close", json!({}))?;
    let end = Instant::now() + Duration::from_secs(10);
    while running(dir).is_some() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}
