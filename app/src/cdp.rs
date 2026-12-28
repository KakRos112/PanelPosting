//! Klien CDP (Chrome DevTools Protocol) sederhana: satu sambungan, satu perintah dalam satu waktu.

use serde_json::{json, Value};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tungstenite::{Error, Message, WebSocket};

pub struct Cdp {
    ws: WebSocket<TcpStream>,
    next: u64,
    events: Vec<Value>,
}

const KEEP: [&str; 3] = ["Page.fileChooserOpened", "Overlay.inspectNodeRequested", "Browser.downloadProgress"];

impl Cdp {
    pub fn connect(url: &str) -> Result<Self, String> {
        let error = |e: &dyn std::fmt::Display| format!("Chrome tidak bisa dihubungi: {e}");
        let host = url.strip_prefix("ws://").and_then(|r| r.split('/').next()).ok_or("Alamat Chrome tidak valid.")?;
        let stream = TcpStream::connect(host).map_err(|e| error(&e))?;
        stream.set_read_timeout(Some(Duration::from_secs(10))).map_err(|e| error(&e))?;
        let _ = stream.set_nodelay(true);
        let (ws, _) = tungstenite::client(url, stream).map_err(|e| error(&e))?;
        ws.get_ref().set_read_timeout(Some(Duration::from_millis(100))).map_err(|e| error(&e))?;
        Ok(Cdp { ws, next: 0, events: Vec::new() })
    }

    fn send(&mut self, method: &str, params: Value) -> Result<u64, String> {
        self.next += 1;
        let text = json!({ "id": self.next, "method": method, "params": params }).to_string();
        self.ws.send(Message::text(text)).map_err(lost)?;
        Ok(self.next)
    }

    /// Satu pesan, atau None bila belum ada dalam 0,1 detik.
    fn read(&mut self) -> Result<Option<Value>, String> {
        match self.ws.read() {
            Ok(Message::Text(text)) => serde_json::from_str(text.as_str()).map(Some).map_err(|e| e.to_string()),
            Ok(_) => Ok(None),
            Err(Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Ok(None),
            Err(e) => Err(lost(e)),
        }
    }

    fn event(&mut self, message: Value) -> Result<(), String> {
        let method = message["method"].as_str().unwrap_or("");
        if method == "Page.javascriptDialogOpening" {
            // Dialog menghentikan halaman. "Tinggalkan halaman?" disetujui, yang lain ditutup.
            let accept = message["params"]["type"] == "beforeunload";
            self.send("Page.handleJavaScriptDialog", json!({ "accept": accept }))?;
        } else if KEEP.contains(&method) {
            self.events.push(message);
        }
        Ok(())
    }

    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.send(method, params)?;
        let end = Instant::now() + Duration::from_secs(30);
        while Instant::now() < end {
            let Some(mut message) = self.read()? else { continue };
            if message["id"].as_u64() == Some(id) {
                if let Some(error) = message["error"]["message"].as_str() {
                    return Err(format!("{method}: {error}"));
                }
                return Ok(message["result"].take());
            }
            if message.get("method").is_some() {
                self.event(message)?;
            }
        }
        Err(format!("Chrome tidak menjawab ({method})."))
    }

    pub fn forget(&mut self, method: &str) {
        self.events.retain(|e| e["method"] != method);
    }

    pub fn wait(&mut self, method: &str, timeout: Duration, stop: &AtomicBool) -> Result<Option<Value>, String> {
        let end = Instant::now() + timeout;
        loop {
            if let Some(at) = self.events.iter().position(|e| e["method"] == method) {
                return Ok(Some(self.events.remove(at)["params"].take()));
            }
            if stop.load(Ordering::SeqCst) {
                return Err("Dihentikan.".into());
            }
            if Instant::now() >= end {
                return Ok(None);
            }
            if let Some(message) = self.read()? {
                if message.get("method").is_some() {
                    self.event(message)?;
                }
            }
        }
    }
}

fn lost(e: Error) -> String {
    format!("Sambungan ke Chrome terputus. Jendelanya mungkin ditutup. ({e})")
}
