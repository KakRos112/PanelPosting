//! Menjalankan satu langkah di halaman. Klik dan ketikan dikirim sebagai input asli lewat CDP.

use crate::cdp::Cdp;
use crate::store::Step;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const SCRIPTS: [&str; 3] = [include_str!("page/dom.js"), include_str!("page/locator.js"), include_str!("page/agent.js")];

/// Sebutan tombol Publish. Hanya `publish` yang boleh menekannya, dan `publish` hanya boleh menekan ini.
const PUBLISH: [&str; 16] = [
    "post", "publish", "share", "post now", "publish now", "share now", "share reel", "publish reel", "posting", "terbitkan",
    "publikasikan", "bagikan", "kirim", "bagikan sekarang", "posting sekarang", "terbitkan sekarang",
];

pub fn is_publish_name(name: &str) -> bool {
    PUBLISH.contains(&name.trim().to_lowercase().as_str())
}

fn is_publish(names: &Value) -> bool {
    names.as_array().into_iter().flatten().filter_map(Value::as_str).any(is_publish_name)
}

pub const BLOCKED: &str = "Ini tombol Publish. Hanya langkah dengan aksi Publikasikan yang boleh menekannya.";

pub enum Done {
    Ok(String),
    Skipped(String),
    /// Langkah "Berhenti": sisanya dikerjakan sendiri.
    Halt(String),
}

/// Hasil setelah tombol Publish ditekan. Galat sebelum itu dikembalikan sebagai `Err`.
pub enum Published {
    Sure(String),
    /// Mungkin sudah terposting, jadi tidak boleh diulang otomatis.
    Unclear(String),
}

/// Pelaksana langkah: Chrome (`Runner`) atau HP (`phone::Phone`).
pub trait Driver {
    /// `value` sudah diisi variabel.
    fn act(&mut self, step: &Step, value: &str) -> Result<Done, String>;
    /// Tekan tombol Publish sekali. `before` mencatat bahwa tombolnya akan ditekan; bila gagal, tombolnya tidak ditekan.
    fn press(&mut self, step: &Step, sign: &str, before: &mut dyn FnMut() -> Result<(), String>) -> Result<Published, String>;
    /// Gambar layar, JPEG atau PNG.
    fn shot(&mut self) -> Result<Vec<u8>, String>;
    /// Halaman yang sedang tampil, untuk log.
    fn place(&mut self) -> Option<String>;
}

impl Driver for Runner<'_> {
    fn act(&mut self, step: &Step, value: &str) -> Result<Done, String> {
        self.run(step, value)
    }

    fn press(&mut self, step: &Step, sign: &str, before: &mut dyn FnMut() -> Result<(), String>) -> Result<Published, String> {
        self.publish(step, sign, before)
    }

    fn shot(&mut self) -> Result<Vec<u8>, String> {
        self.screenshot()
    }

    /// Tanpa parameter alamat.
    fn place(&mut self) -> Option<String> {
        let page = self.agent("page()").ok()?;
        Some(format!("Halaman: {}", page["url"].as_str()?.split(['?', '#']).next().unwrap_or("")))
    }
}

pub struct Runner<'a> {
    pub cdp: &'a mut Cdp,
    pub stop: &'a AtomicBool,
    pub allowed: fn(&str) -> bool,
}

enum Miss {
    Absent(String),
    Other(String),
}
impl From<String> for Miss {
    fn from(text: String) -> Self {
        Miss::Other(text)
    }
}
impl From<Miss> for String {
    fn from(miss: Miss) -> Self {
        match miss {
            Miss::Absent(t) | Miss::Other(t) => t,
        }
    }
}

pub fn facebook(url: &str) -> bool {
    url.strip_prefix("https://")
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .is_some_and(|host| host == "facebook.com" || (host.ends_with(".facebook.com") && !host.contains(['@', ':', '\\'])))
}

/// Alamat yang boleh dikendalikan. Halaman tiruan lokal hanya untuk pengujian dengan `PANEL_DATA`.
pub fn site(url: &str) -> bool {
    facebook(url) || (std::env::var_os("PANEL_DATA").is_some() && url.starts_with("http://127.0.0.1:"))
}

impl Runner<'_> {
    pub fn rest(&self, time: Duration) -> Result<(), String> {
        let end = Instant::now() + time;
        while Instant::now() < end {
            if self.stop.load(Ordering::SeqCst) {
                return Err("Dihentikan.".into());
            }
            std::thread::sleep(Duration::from_millis(50).min(end.saturating_duration_since(Instant::now())));
        }
        Ok(())
    }

    /// Dunia terpisah di halaman yang sedang tampil, dengan skrip panel sudah terpasang.
    fn world(&mut self) -> Result<Value, String> {
        let tree = self.cdp.call("Page.getFrameTree", json!({}))?;
        let made = self.cdp.call("Page.createIsolatedWorld", json!({ "frameId": tree["frameTree"]["frame"]["id"], "worldName": "panel" }))?;
        let id = made["executionContextId"].clone();
        if self.raw(&id, "!!globalThis.FBAA?.agent", true)? != json!(true) {
            for script in SCRIPTS {
                self.raw(&id, script, true)?;
            }
        }
        Ok(id)
    }

    fn raw(&mut self, world: &Value, code: &str, by_value: bool) -> Result<Value, String> {
        let mut reply = self.cdp.call("Runtime.evaluate", json!({ "expression": code, "contextId": world, "returnByValue": by_value }))?;
        if let Some(error) = reply.get("exceptionDetails") {
            let text = error["exception"]["description"].as_str().or(error["text"].as_str()).unwrap_or("?");
            return Err(format!("Skrip halaman gagal: {}", text.lines().next().unwrap_or("")));
        }
        Ok(if by_value { reply["result"]["value"].take() } else { reply["result"]["objectId"].take() })
    }

    pub fn agent(&mut self, code: &str) -> Result<Value, String> {
        let world = self.world()?;
        self.raw(&world, &format!("FBAA.agent.{code}"), true)
    }

    pub fn navigate(&mut self, url: &str) -> Result<(), String> {
        if !(self.allowed)(url) {
            return Err("Alamat harus https:// di facebook.com.".into());
        }
        let reply = self.cdp.call("Page.navigate", json!({ "url": url }))?;
        if let Some(error) = reply["errorText"].as_str().filter(|e| *e != "net::ERR_ABORTED") {
            return Err(format!("Halaman gagal dibuka: {error}"));
        }
        let end = Instant::now() + Duration::from_secs(45);
        while Instant::now() < end {
            self.rest(Duration::from_millis(300))?;
            // Selama berpindah halaman, skrip boleh gagal; dicoba lagi.
            if self.agent("page()").is_ok_and(|p| p["ready"] == "complete") {
                return Ok(());
            }
        }
        Err("Halaman tidak selesai dimuat dalam 45 detik.".into())
    }

    /// Tunggu sampai sasaran ada, aktif, tidak tertutup, dan berhenti bergerak.
    fn locate(&mut self, step: &Step, mode: &str) -> Result<Value, Miss> {
        if step.target.trim().is_empty() {
            return Err(Miss::Other("Sasaran belum dipilih. Klik Pilih, lalu klik elemennya di Chrome.".into()));
        }
        let page = self.agent("page()").ok().and_then(|p| p["url"].as_str().map(String::from)).unwrap_or_default();
        if !page.is_empty() && !(self.allowed)(&page) {
            return Err(Miss::Other("Tab kerja sedang tidak di facebook.com.".into()));
        }
        let code = format!("find({}, {}, {})", json!(step.by), json!(step.target), json!(mode));
        let end = Instant::now() + Duration::from_secs_f64(if step.timeout.is_finite() { step.timeout.clamp(0.1, 1800.0) } else { 1.0 });
        let mut last = Value::Null;
        let mut why = "tidak ditemukan";
        loop {
            // Halaman yang sedang berpindah membuat pembacaan gagal sesaat.
            let found = self.agent(&code).unwrap_or(Value::Null);
            if let Some(error) = found["invalid"].as_str() {
                return Err(Miss::Other(error.into()));
            }
            if found.is_null() {
                why = "tidak ditemukan";
            } else if mode == "wait" {
                return Ok(found);
            } else if found["disabled"] == true {
                why = "ada, tetapi belum aktif";
            } else if found["ready"] != true {
                why = "ada, tetapi tertutup elemen lain";
            } else if found["file"] == true || (found["x"] == last["x"] && found["y"] == last["y"]) {
                return Ok(found);
            }
            last = found;
            if Instant::now() >= end {
                let text = format!("Sasaran {why} setelah {} detik.", step.timeout);
                return Err(if last.is_null() { Miss::Absent(text) } else { Miss::Other(text) });
            }
            self.rest(Duration::from_millis(200))?;
        }
    }

    fn click(&mut self, at: &Value) -> Result<(), String> {
        let mut send = |kind: &str, buttons: u8| {
            let button = if kind == "mouseMoved" { "none" } else { "left" };
            self.cdp.call(
                "Input.dispatchMouseEvent",
                json!({ "type": kind, "x": at["x"], "y": at["y"], "button": button, "buttons": buttons, "clickCount": u8::from(kind != "mouseMoved") }),
            )
        };
        send("mouseMoved", 0)?;
        std::thread::sleep(Duration::from_millis(40));
        send("mousePressed", 1)?;
        std::thread::sleep(Duration::from_millis(50));
        send("mouseReleased", 0).map(|_| ())
    }

    fn key(&mut self, name: &str, code: u32, text: &str, ctrl: bool, command: &str) -> Result<(), String> {
        let modifiers = if ctrl { 2 } else { 0 };
        let mut down = json!({ "type": if text.is_empty() { "rawKeyDown" } else { "keyDown" }, "key": name, "windowsVirtualKeyCode": code, "modifiers": modifiers });
        down["code"] = json!(if name == "a" { "KeyA" } else { name });
        if !text.is_empty() {
            down["text"] = json!(text);
        }
        if !command.is_empty() {
            down["commands"] = json!([command]);
        }
        self.cdp.call("Input.dispatchKeyEvent", down)?;
        self.cdp.call("Input.dispatchKeyEvent", json!({ "type": "keyUp", "key": name, "windowsVirtualKeyCode": code, "modifiers": modifiers })).map(|_| ())
    }

    fn type_text(&mut self, step: &Step, value: &str) -> Result<String, Miss> {
        if value.is_empty() {
            return Err(Miss::Other("Teksnya kosong.".into()));
        }
        let at = self.locate(step, "type")?;
        self.click(&at)?;
        self.rest(Duration::from_millis(200))?;
        if self.agent("focused()")? != json!(true) {
            return Err(Miss::Other("Kolomnya tidak aktif setelah diklik.".into()));
        }
        if self.agent("multiline()")? != json!(true) && value.contains('\n') {
            return Err(Miss::Other("Kolom ini hanya satu baris, tetapi teksnya beberapa baris.".into()));
        }
        self.key("a", 65, "", true, "selectAll")?;
        self.key("Backspace", 8, "", false, "")?;
        for (n, line) in value.split('\n').enumerate() {
            if n > 0 {
                self.key("Enter", 13, "\r", false, "")?;
            }
            if !line.is_empty() {
                self.cdp.call("Input.insertText", json!({ "text": line }))?;
            }
            self.rest(Duration::from_millis(60))?;
        }
        self.rest(Duration::from_millis(400))?;
        let now = self.agent("text()")?;
        let bare = |t: &str| t.chars().filter(|c| !c.is_whitespace() && *c != '\u{200b}' && *c != '\u{feff}').collect::<String>();
        if bare(now.as_str().unwrap_or("")) != bare(value) {
            return Err(Miss::Other("Teks di halaman tidak sama dengan yang diketik. Mungkin melewati batas karakter.".into()));
        }
        Ok(format!("Diketik: {}", value.lines().next().unwrap_or("").chars().take(60).collect::<String>()))
    }

    fn upload(&mut self, step: &Step, file: &str) -> Result<String, Miss> {
        let path = std::path::Path::new(file);
        if !path.is_absolute() || !path.is_file() {
            return Err(Miss::Other(format!("File tidak ditemukan: {file}")));
        }
        let at = self.locate(step, "upload")?;
        if at["file"] == true {
            let world = self.world()?;
            let input = self.raw(&world, "FBAA.agent.file()", false)?;
            self.cdp.call("DOM.setFileInputFiles", json!({ "files": [file], "objectId": input }))?;
        } else {
            if is_publish(&at["names"]) {
                return Err(Miss::Other(BLOCKED.into()));
            }
            self.cdp.forget("Page.fileChooserOpened");
            self.cdp.call("Page.setInterceptFileChooserDialog", json!({ "enabled": true }))?;
            let opened = self.click(&at).and_then(|_| self.cdp.wait("Page.fileChooserOpened", Duration::from_secs(8), self.stop));
            self.cdp.call("Page.setInterceptFileChooserDialog", json!({ "enabled": false }))?;
            let chooser = opened?.ok_or_else(|| "Jendela pilih file tidak muncul setelah tombol diklik.".to_string())?;
            self.cdp.call("DOM.setFileInputFiles", json!({ "files": [file], "backendNodeId": chooser["backendNodeId"] }))?;
        }
        Ok(format!("Video dipilih: {}", path.file_name().unwrap_or_default().to_string_lossy()))
    }

    /// Tekan tombol Publish sekali. `before` mencatat bahwa tombolnya akan ditekan; bila gagal, tombolnya tidak ditekan.
    pub fn publish(&mut self, step: &Step, sign: &str, before: impl FnOnce() -> Result<(), String>) -> Result<Published, String> {
        let at = self.locate(step, "click")?;
        if !is_publish(&at["names"]) {
            return Err(format!("Sasarannya bukan tombol Publish, melainkan \"{}\". Pilih ulang tombol Post di Chrome.", at["names"][0].as_str().unwrap_or("elemen tanpa teks")));
        }
        before()?;
        Ok(match self.click(&at).and_then(|_| self.confirm(step, sign)) {
            Ok(published) => published,
            Err(error) => Published::Unclear(format!("Publish sudah ditekan, tetapi hasilnya tidak terbaca: {error}")),
        })
    }

    /// Berhasil bila teks `sign` muncul; tanpa `sign`, bila tombol Publish hilang dari halaman dan tidak kembali.
    fn confirm(&mut self, step: &Step, sign: &str) -> Result<Published, String> {
        let least = if cfg!(test) { 0.0 } else { 90.0 };
        let limit = step.timeout.max(least);
        let code = if sign.is_empty() { format!("find({}, {}, \"wait\")", json!(step.by), json!(step.target)) } else { format!("find(\"contains\", {}, \"wait\")", json!(sign)) };
        let end = Instant::now() + Duration::from_secs_f64(limit);
        let mut calm = 0;
        while Instant::now() < end {
            self.rest(Duration::from_millis(500))?;
            let Ok(page) = self.agent("page()") else { continue };
            let url = page["url"].as_str().unwrap_or("");
            if !(self.allowed)(url) || ["/login", "/checkpoint", "two_step"].iter().any(|part| url.contains(part)) {
                return Ok(Published::Unclear("Setelah Publish ditekan, Facebook meminta login atau verifikasi.".into()));
            }
            let Ok(found) = self.agent(&code) else { continue };
            if sign.is_empty() {
                calm = if found.is_null() && page["ready"] == "complete" { calm + 1 } else { 0 };
                if calm >= 6 {
                    return Ok(Published::Sure("Publish ditekan dan jendela pembuat Reel sudah tertutup.".into()));
                }
            } else if !found.is_null() {
                return Ok(Published::Sure(format!("Muncul tanda berhasil: {sign}")));
            }
        }
        Ok(Published::Unclear(format!("Publish sudah ditekan, tetapi {} setelah {limit} detik.", if sign.is_empty() { "tombolnya masih ada" } else { "tanda berhasilnya tidak muncul" })))
    }

    /// `value` sudah diisi variabel.
    pub fn run(&mut self, step: &Step, value: &str) -> Result<Done, String> {
        let made: Result<String, Miss> = match step.action.as_str() {
            "open" => self.navigate(value).map(|_| "Halaman terbuka".into()).map_err(Miss::Other),
            "wait" => self.locate(step, "wait").map(|_| "Sudah muncul".into()),
            "click" => self.locate(step, "click").and_then(|at| {
                if is_publish(&at["names"]) {
                    return Err(Miss::Other(BLOCKED.into()));
                }
                self.click(&at)?;
                Ok(format!("Diklik: {}", at["names"][0].as_str().unwrap_or("elemen tanpa teks")))
            }),
            "type" => self.type_text(step, value),
            "upload" => self.upload(step, value),
            "key" => (|| {
                let (code, text) = match value {
                    "Enter" => (13, "\r"),
                    "Escape" => (27, ""),
                    "Tab" => (9, ""),
                    "ArrowDown" => (40, ""),
                    "ArrowUp" => (38, ""),
                    _ => return Err(Miss::Other("Tombol yang tersedia: Enter, Escape, Tab, ArrowDown, ArrowUp.".into())),
                };
                if value == "Enter" && is_publish(&self.agent("activeNames()")?) {
                    return Err(Miss::Other(BLOCKED.into()));
                }
                self.key(value, code, text, false, "")?;
                Ok(format!("Tombol {value}"))
            })(),
            "delay" => (|| {
                let seconds: f64 = value.trim().replace(',', ".").parse().map_err(|_| "Isi jeda dengan angka detik.".to_string())?;
                self.rest(Duration::from_secs_f64(if seconds.is_finite() { seconds.clamp(0.0, 600.0) } else { 0.0 }))?;
                Ok(format!("{seconds} detik"))
            })(),
            "halt" => return Ok(Done::Halt(if value.is_empty() { "Berhenti di sini.".into() } else { value.into() })),
            other => Err(Miss::Other(format!("Aksi tidak dikenal: {other}"))),
        };
        match made {
            Ok(text) => {
                self.rest(Duration::from_millis(1000))?;
                Ok(Done::Ok(text))
            }
            Err(Miss::Absent(text)) if step.optional => Ok(Done::Skipped(text)),
            Err(miss) => Err(miss.into()),
        }
    }

    /// Mode pilih bawaan Chrome: klik pengguna di halaman ditangkap, tidak diteruskan ke Facebook.
    pub fn pick(&mut self) -> Result<Value, String> {
        self.cdp.call("Overlay.enable", json!({}))?;
        self.cdp.forget("Overlay.inspectNodeRequested");
        self.cdp.call("Page.bringToFront", json!({}))?;
        let look = json!({ "showInfo": true, "contentColor": { "r": 80, "g": 120, "b": 255, "a": 0.35 }, "borderColor": { "r": 60, "g": 90, "b": 255, "a": 1 } });
        self.cdp.call("Overlay.setInspectMode", json!({ "mode": "searchForNode", "highlightConfig": look }))?;
        let picked = self.cdp.wait("Overlay.inspectNodeRequested", Duration::from_secs(120), self.stop);
        let _ = self.cdp.call("Overlay.setInspectMode", json!({ "mode": "none", "highlightConfig": look }));
        let node = picked?.ok_or("Tidak ada elemen yang dipilih dalam 2 menit.")?;
        let world = self.world()?;
        let object = self.cdp.call("DOM.resolveNode", json!({ "backendNodeId": node["backendNodeId"], "executionContextId": world }))?;
        let mut reply = self.cdp.call(
            "Runtime.callFunctionOn",
            json!({ "objectId": object["object"]["objectId"], "returnByValue": true,
                "functionDeclaration": "function () { return FBAA.agent.describe(this.nodeType === 1 ? this : this.parentElement); }" }),
        )?;
        if reply["result"]["value"]["candidates"][0].is_null() {
            return Err("Elemen ini tidak bisa dikenali. Coba klik bagian lain.".into());
        }
        Ok(reply["result"]["value"].take())
    }

    /// Tandai sasaran langkah di halaman selama beberapa detik, tanpa mengklik apa pun.
    pub fn show(&mut self, step: &Step) -> Result<String, String> {
        if step.target.trim().is_empty() {
            return Err("Sasaran belum dipilih. Klik Pilih di Chrome, lalu klik elemennya.".into());
        }
        let url = self.agent("page()")?["url"].as_str().unwrap_or("").to_string();
        if !(self.allowed)(&url) {
            return Err("Tab kerja sedang tidak di facebook.com.".into());
        }
        let mode = if ["type", "upload"].contains(&step.action.as_str()) { &step.action } else { "click" };
        let code = format!("find({}, {}, {})", json!(step.by), json!(step.target), json!(mode));
        let end = Instant::now() + Duration::from_secs(2);
        let found = loop {
            let found = self.agent(&code).unwrap_or(Value::Null);
            if let Some(error) = found["invalid"].as_str() {
                return Err(error.into());
            }
            if found["ready"] == true || Instant::now() >= end {
                break found;
            }
            self.rest(Duration::from_millis(200))?;
        };
        if found.is_null() {
            return Err("Elemen langkah ini tidak ada di halaman yang sedang terbuka. Mungkin baru muncul setelah langkah sebelumnya dijalankan.".into());
        }
        let world = self.world()?;
        let element = self.raw(&world, "FBAA.agent.element()", false)?;
        self.cdp.call("Overlay.enable", json!({}))?;
        let look = json!({ "showInfo": true, "contentColor": { "r": 255, "g": 120, "b": 0, "a": 0.35 }, "borderColor": { "r": 255, "g": 80, "b": 0, "a": 1 } });
        self.cdp.call("Overlay.highlightNode", json!({ "objectId": element, "highlightConfig": look }))?;
        let rested = self.rest(Duration::from_secs(4));
        let _ = self.cdp.call("Overlay.hideHighlight", json!({}));
        rested?;
        let name = found["names"][0].as_str().map_or("elemen tanpa teks".into(), |n| format!("\"{n}\""));
        let state = if found["disabled"] == true {
            " Saat ini belum aktif."
        } else if found["ready"] != true {
            " Saat ini tertutup atau tidak terlihat."
        } else {
            ""
        };
        Ok(format!("Sasarannya {name}.{state}"))
    }

    pub fn screenshot(&mut self) -> Result<Vec<u8>, String> {
        use base64::Engine;
        let shot = self.cdp.call("Page.captureScreenshot", json!({ "format": "jpeg", "quality": 75 }))?;
        base64::engine::general_purpose::STANDARD.decode(shot["data"].as_str().unwrap_or("")).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_facebook_addresses() {
        for good in ["https://www.facebook.com/namahalaman/", "https://facebook.com", "https://business.facebook.com/x"] {
            assert!(facebook(good), "{good}");
        }
        for bad in ["http://www.facebook.com/", "https://facebook.com.jahat.id/", "https://jahat.id/facebook.com", "https://a@jahat.facebook.com/", "javascript:1"] {
            assert!(!facebook(bad), "{bad}");
        }
    }

    #[test]
    fn publish_is_recognised() {
        assert!(is_publish(&json!(["ikon", " Post "])));
        assert!(is_publish_name("Posting") && !is_publish_name("Berikutnya"));
        assert!(!is_publish(&json!(["Next", "Post settings"])));
    }
}
