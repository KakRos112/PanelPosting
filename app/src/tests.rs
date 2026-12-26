//! Uji dengan Chrome sungguhan (tanpa jendela) dan halaman tiruan lokal. Tidak menyentuh Facebook.

use crate::runner::{Done, Published, Runner};
use crate::store::{defaults, Step};
use crate::{chrome, cookies, template};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

const QUIET: [&str; 2] = ["--headless=new", "--window-size=1200,800"];

struct Profile(PathBuf);
impl Profile {
    fn new() -> Self {
        Profile(std::env::temp_dir().join(format!("panel-uji-{}", uuid::Uuid::new_v4())))
    }
}
impl Drop for Profile {
    fn drop(&mut self) {
        let _ = chrome::close(&self.0);
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.0).is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
}

fn serve() -> String {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            std::thread::spawn(move || {
                let _ = stream.read(&mut [0; 4096]);
                let body = include_str!("../tests-page/reels.html");
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            });
        }
    });
    url
}

fn local(url: &str) -> bool {
    url.starts_with("http://127.0.0.1:")
}

fn ok(done: Result<Done, String>) -> String {
    match done {
        Ok(Done::Ok(t) | Done::Halt(t)) => t,
        Ok(Done::Skipped(t)) => panic!("dilewati: {t}"),
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn whole_reels_flow_stops_before_publish() {
    let profile = Profile::new();
    let video = profile.0.with_extension("mp4");
    std::fs::write(&video, b"bukan video sungguhan").unwrap();
    let port = chrome::open(&profile.0, &QUIET).unwrap();
    assert_eq!(chrome::open(&profile.0, &QUIET).unwrap(), port, "Chrome yang sama dipakai lagi");
    let stop = AtomicBool::new(false);
    let mut page = chrome::page(port).unwrap();
    let mut runner = Runner { cdp: &mut page, stop: &stop, allowed: local };
    let vars: template::Vars = [
        ("fanspage", serve().as_str()),
        ("video", video.to_str().unwrap()),
        ("caption", "Tas ringan 👜 muat banyak\n\nBaris \"kedua\" 'é'"),
        ("link", "https://s.shopee.co.id/uji"),
        ("hashtag", "#tas #promo"),
        ("teks_tombol", "Cek harga yuk"),
    ]
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .into();
    let mut steps = defaults();
    steps[7].target = "//span[text()=\"Edit button\"]".into();
    steps[8].target = "Label".into();
    steps[8].by = "text".into();
    let mut publish = steps.pop().unwrap();
    assert_eq!(publish.action, "publish");
    for step in &steps {
        let value = template::fill(&step.value, &vars, &[]).unwrap();
        println!("{}: {}", step.label, ok(runner.run(step, &value)));
    }

    // Tombol Publish ditolak, walau langkahnya dibuat sengaja.
    let post = Step { action: "click".into(), by: "text".into(), target: "Post".into(), timeout: 5.0, ..Default::default() };
    assert!(runner.run(&post, "").err().unwrap().contains("Publish"));
    // Sasaran yang tidak ada: gagal, atau dilewati bila opsional.
    let mut gone = Step { target: "Tidak ada".into(), timeout: 1.0, ..post.clone() };
    assert!(runner.run(&gone, "").err().unwrap().contains("tidak ditemukan"));
    gone.optional = true;
    assert!(matches!(runner.run(&gone, ""), Ok(Done::Skipped(_))));
    let long = Step { action: "type".into(), target: "Label".into(), ..post.clone() };
    assert!(runner.run(&long, &"x".repeat(31)).err().unwrap().contains("batas"));
    let bad = Step { by: "xpath".into(), target: "//[".into(), ..post };
    assert!(runner.run(&bad, "").err().unwrap().contains("tidak valid"));

    let code = "JSON.stringify({log, trusted, cap: cap.innerText, count: document.querySelectorAll('span').length})";
    let reply = page.call("Runtime.evaluate", json!({ "expression": code, "returnByValue": true })).unwrap();
    let state: Value = serde_json::from_str(reply["result"]["value"].as_str().unwrap()).unwrap();
    let name = video.file_name().unwrap().to_string_lossy();
    assert_eq!(state["log"], json!([format!("{name}:21")]));
    assert_eq!(state["trusted"], true);
    let caption = state["cap"].as_str().unwrap();
    assert!(caption.contains("👜") && caption.contains("uji\n") && caption.ends_with("#promo"), "{caption:?}");

    // Aksi Publikasikan hanya menekan tombol Publish, sekali, dan membedakan hasil yang jelas dan tidak.
    let count = |cdp: &mut crate::cdp::Cdp| {
        cdp.call("Runtime.evaluate", json!({ "expression": "log.filter((l) => l === 'TERBIT').length", "returnByValue": true })).unwrap()["result"]["value"].as_u64().unwrap()
    };
    (publish.by, publish.timeout) = ("text".into(), 4.0);
    publish.target = "Edit button".into();
    let mut runner = Runner { cdp: &mut page, stop: &stop, allowed: local };
    assert!(runner.publish(&publish, "", || Ok(())).err().unwrap().contains("bukan tombol Publish"));
    publish.target = "Post".into();
    assert!(runner.publish(&publish, "", || Err("tidak tersimpan".into())).is_err());
    assert_eq!(count(runner.cdp), 0, "tidak ditekan bila statusnya gagal dicatat");
    runner.cdp.call("Runtime.evaluate", json!({ "expression": "window.stuck = true" })).unwrap();
    assert!(matches!(runner.publish(&publish, "", || Ok(())), Ok(Published::Unclear(_))));
    assert_eq!(count(runner.cdp), 1, "ditekan tepat sekali");
    runner.cdp.call("Runtime.evaluate", json!({ "expression": "window.stuck = false" })).unwrap();
    assert!(matches!(runner.publish(&publish, "being processed", || Ok(())), Ok(Published::Sure(_))));
    let _ = std::fs::remove_file(video);
}

#[test]
fn picking_an_element_returns_a_working_xpath() {
    let profile = Profile::new();
    let port = chrome::open(&profile.0, &QUIET).unwrap();
    let stop = AtomicBool::new(false);
    let mut page = chrome::page(port).unwrap();
    let url = serve();
    Runner { cdp: &mut page, stop: &stop, allowed: local }.navigate(&url).unwrap();
    // Sambungan kedua berperan sebagai mouse pengguna.
    let mouse = std::thread::spawn(move || {
        let mut other = chrome::page(port).unwrap();
        for _ in 0..12 {
            std::thread::sleep(std::time::Duration::from_millis(400));
            for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
                let button = if kind == "mouseMoved" { "none" } else { "left" };
                let _ = other.call("Input.dispatchMouseEvent", json!({ "type": kind, "x": 45, "y": 40, "button": button, "clickCount": 1 }));
            }
        }
    });
    let picked = Runner { cdp: &mut page, stop: &stop, allowed: local }.pick().unwrap();
    assert_eq!(picked["text"], "Reel");
    let mut runner = Runner { cdp: &mut page, stop: &stop, allowed: local };
    let reel = Step { action: "click".into(), by: "text".into(), target: "Reel".into(), ..Default::default() };
    assert!(runner.show(&reel).unwrap().contains("Reel"));
    assert!(runner.show(&Step { target: "Tidak ada".into(), ..reel }).unwrap_err().contains("tidak ada di halaman"));
    let step = Step { action: "wait".into(), by: "xpath".into(), target: picked["candidates"][0]["xpath"].as_str().unwrap().into(), timeout: 3.0, ..Default::default() };
    ok(Runner { cdp: &mut page, stop: &stop, allowed: local }.run(&step, ""));
    mouse.join().unwrap();
}

#[test]
fn cookies_survive_a_restart_and_are_replaced() {
    let profile = Profile::new();
    let port = chrome::open(&profile.0, &QUIET).unwrap();
    let put = |port: u16, text: &str| {
        let (mut page, mut browser) = (chrome::page(port).unwrap(), chrome::browser(port).unwrap());
        cookies::replace(&mut page, &mut browser, &cookies::parse(text).unwrap()).unwrap();
        cookies::user(&mut browser).unwrap()
    };
    assert_eq!(cookies::user(&mut chrome::browser(port).unwrap()).unwrap(), None);
    assert_eq!(put(port, "c_user=111; xs=satu").as_deref(), Some("111"));
    let json = r#"[{"domain":".facebook.com","name":"c_user","value":"222","session":true},{"domain":".facebook.com","name":"xs","value":"dua","httpOnly":true,"secure":true,"sameSite":"no_restriction"}]"#;
    assert_eq!(put(port, json).as_deref(), Some("222"));
    chrome::close(&profile.0).unwrap();
    assert!(chrome::running(&profile.0).is_none());
    std::thread::sleep(std::time::Duration::from_secs(1));
    let port = chrome::open(&profile.0, &QUIET).unwrap();
    assert_eq!(cookies::user(&mut chrome::browser(port).unwrap()).unwrap().as_deref(), Some("222"));
}
