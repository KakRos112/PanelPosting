//! Uji dengan Chrome sungguhan (tanpa jendela) dan halaman tiruan lokal. Tidak menyentuh Facebook.

use crate::flow::{Flow, Trouble};
use crate::runner::{Done, Published, Runner};
use crate::store::{defaults, Step};
use crate::{chrome, cookies, template, window};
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
    host(include_str!("../tests-page/reels.html"))
}

fn host(body: &'static str) -> String {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            std::thread::spawn(move || {
                let mut ask = [0; 4096];
                let size = stream.read(&mut ask).unwrap_or(0);
                if ask[..size].starts_with(b"GET /video.mp4") {
                    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: 5\r\nConnection: close\r\n\r\nvideo");
                    return;
                }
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

/// Alur Flow lengkap di halaman tiruan. Hasilnya: berapa kali tombol pembuatan ditekan, dan galat yang muncul.
fn film(mode: &str) -> (u64, Option<Trouble>) {
    film_in(mode, false)
}

/// `hidden`: jendela biasa di luar layar, bukan Chrome tanpa jendela.
fn film_in(mode: &str, hidden: bool) -> (u64, Option<Trouble>) {
    let profile = Profile::new();
    let stop = AtomicBool::new(false);
    let home = format!("{}?mode={mode}", host(include_str!("../tests-page/flow.html")));
    chrome::hush_downloads(&profile.0);
    let port = chrome::open(&profile.0, if hidden { &[window::AWAY] } else { &["--headless=new", "--window-size=1200,900"] }).unwrap();
    if hidden {
        window::place(port, true).unwrap();
    }
    let mut flow = Flow::open(port, &home, &stop).unwrap();
    let image = profile.0.join("P001-abc.png");
    std::fs::write(&image, b"gambar").unwrap();
    let prompt = "Baris satu.\n\n[00s-01s] NEAR: \"dia\" tersenyum.\n";
    let mut marked = false;
    let mut all = || -> Result<(), Trouble> {
        flow.enter()?;
        let before = flow.balance()?;
        assert_eq!((before.left, before.reset.as_str()), (1720, "Direset pada 12 Jan pukul 14.30"));
        let project = flow.prepare(&image, prompt, 10)?;
        flow.generate(prompt, 10, || {
            marked = true;
            Ok(())
        })?;
        flow.watch(|_| {})?;
        // Setelah panel dibuka ulang, videonya diambil dari project yang sama.
        flow.resume(&project)?;
        flow.watch(|_| {})?;
        let file = flow.save(&profile.0.join("unduhan"))?;
        assert_eq!(std::fs::read(file).unwrap(), b"video");
        // Dicek lewat tab lain; project-nya tetap terbuka dan tabnya tidak tertinggal.
        assert_eq!(crate::flow::peek(port, &home, &stop).unwrap().left, 1690);
        assert_eq!(flow.resume(&project), Ok(()));
        let tabs = chrome::browser(port).unwrap().call("Target.getTargets", json!({})).unwrap();
        assert_eq!(tabs["targetInfos"].as_array().unwrap().iter().filter(|t| t["type"] == "page").count(), 1);
        Ok(())
    };
    let error = all().err();
    if hidden {
        // Gelembung unduhan Chrome muncul sesaat setelah unduhannya selesai.
        let process = window::process(port).unwrap();
        for _ in 0..15 {
            assert!(window::shown(process).is_empty(), "ada jendela yang tampak di layar");
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    let mut page = chrome::tab(port, &["127.0.0.1"]).unwrap();
    let clicks = page.call("Runtime.evaluate", json!({ "expression": "Number(localStorage.clicks)" })).unwrap()["result"]["value"].as_u64().unwrap_or(0);
    assert_eq!(marked, clicks > 0, "pembuatan harus tercatat sebelum tombolnya ditekan");
    (clicks, error)
}

#[test]
fn flow_makes_one_video_and_downloads_it() {
    assert_eq!(film("tour"), (1, None));
}

#[test]
fn hidden_flow_never_shows_a_window() {
    assert_eq!(film_in("", true), (1, None));
}

#[test]
fn flow_spends_nothing_when_the_price_or_login_is_wrong() {
    for (mode, word) in [("pricey", "60 kredit"), ("login", "login")] {
        match film(mode) {
            (0, Some(Trouble::Pause(text) | Trouble::Login(text))) => assert!(text.contains(word), "{text}"),
            other => panic!("{mode}: {other:?}"),
        }
    }
}

#[test]
fn a_card_without_a_video_is_shown_to_the_user() {
    match film("fail") {
        (1, Some(Trouble::Check(text))) => assert!(text.contains("Gagal membuat video"), "{text}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn unclear_flow_result_is_not_a_failure() {
    assert!(matches!(film("silent"), (1, Some(Trouble::Check(_)))));
}

/// Sisa kredit di Flow asli, lewat tab sementara di Chrome yang sudah terbuka. Tidak memakai kredit.
/// `PANEL_UJI_FLOW` berisi folder profilnya: `cargo test real_flow_shows -- --ignored --nocapture`.
#[test]
#[ignore]
fn real_flow_shows_its_credits() {
    let port = chrome::running(&PathBuf::from(std::env::var("PANEL_UJI_FLOW").unwrap())).unwrap();
    println!("{:?}", crate::flow::peek(port, &crate::flow::home(), &AtomicBool::new(false)).unwrap());
}

/// Halaman Flow asli dengan jendela tersembunyi, sampai tepat sebelum tombol pembuatan. Tidak memakai kredit.
/// `PANEL_UJI_FLOW` berisi folder profil yang sudah login: `cargo test hidden_window -- --ignored`.
#[test]
#[ignore]
fn hidden_window_can_prepare_a_real_video() {
    let dir = PathBuf::from(std::env::var("PANEL_UJI_FLOW").unwrap());
    let stop = AtomicBool::new(false);
    let port = chrome::open(&dir, &[crate::window::AWAY]).unwrap();
    crate::window::place(port, true).unwrap();
    let mut flow = Flow::open(port, &crate::flow::home(), &stop).unwrap();
    flow.enter().unwrap();
    if let Ok(image) = std::env::var("PANEL_UJI_GAMBAR") {
        println!("{}", flow.prepare(&PathBuf::from(image), "Uji jendela tersembunyi.", 10).unwrap());
    }
    // Alamat project lama yang videonya sudah jadi, untuk membuktikan unduhannya.
    if let Ok(project) = std::env::var("PANEL_UJI_PROJECT") {
        flow.resume(&project).unwrap();
        flow.watch(|_| {}).unwrap();
        let file = flow.save(&std::env::temp_dir().join("panel-uji-unduhan")).unwrap();
        println!("{} {}", file.display(), std::fs::metadata(&file).unwrap().len());
    }
    let shown = window::shown(window::process(port).unwrap()).len();
    // Jendelanya milik pengguna, jadi ditampilkan lagi.
    window::place(port, false).unwrap();
    assert_eq!(shown, 0);
}

/// Cek akun di HP sungguhan: username terbaca dari profil TikTok, lalu TikTok kembali ke beranda walau tugasnya tanpa langkah Buka TikTok. Tidak memposting apa pun.
/// `PANEL_UJI_HP` berisi nomor seri HP dan `PANEL_UJI_AKUN` username yang login: `cargo test real_phone -- --ignored --nocapture`.
#[test]
#[ignore]
fn real_phone_account_check_returns_home() {
    use crate::{adb::Adb, phone, runner::Driver};
    let (serial, user) = (std::env::var("PANEL_UJI_HP").unwrap(), std::env::var("PANEL_UJI_AKUN").unwrap());
    let adb = Adb { dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(r"..\tools\scrcpy") };
    let (stop, app) = (AtomicBool::new(false), phone::app("tiktok"));
    let mut phone = phone::Phone { app, opened: app.into(), strayed: Default::default(), adb: &adb, serial: &serial, video: "", stop: &stop, live: &|| None };
    adb.wake(&serial).unwrap();
    println!("{}", phone.verify(&user).unwrap());
    let step = |action: &str, target: &str| Step { action: action.into(), by: "text".into(), target: target.into(), timeout: 30.0, ..Default::default() };
    assert!(!adb.foreground(&serial).unwrap().contains("ProfileEdit"), "halaman Edit profil tidak boleh dibuka");
    phone.settle(&[]).unwrap();
    phone.act(&step("wait", "Beranda"), "").unwrap();
}

/// Popup sungguhan di atas profil TikTok (kotak info jumlah suka) menyembunyikan username, lalu `uncover` menutupnya. Tidak mengubah apa pun di akunnya.
#[test]
#[ignore]
fn real_phone_popup_over_the_profile_is_closed() {
    use crate::{adb::Adb, phone, screen};
    let (serial, user) = (std::env::var("PANEL_UJI_HP").unwrap(), std::env::var("PANEL_UJI_AKUN").unwrap());
    let adb = Adb { dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(r"..\tools\scrcpy") };
    let (stop, app) = (AtomicBool::new(false), phone::app("tiktok"));
    let phone = phone::Phone { app, opened: app.into(), strayed: Default::default(), adb: &adb, serial: &serial, video: "", stop: &stop, live: &|| None };
    let named = || screen::glance(&adb, &serial).unwrap().iter().any(|n| n.text == format!("@{user}"));
    adb.wake(&serial).unwrap();
    phone.verify(&user).unwrap();
    assert!(!phone.uncover().unwrap(), "profil tanpa popup tidak boleh ditutup");
    let nodes = screen::glance(&adb, &serial).unwrap();
    let (x, y) = screen::find(&nodes, "text", "Suka", "").expect("jumlah suka tampil").center();
    adb.shell(&serial, &format!("input tap {x} {y}")).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert!(!named(), "popup seharusnya menyembunyikan username");
    assert!(phone.uncover().unwrap(), "popup seharusnya dikenali dan ditutup");
    assert!(named(), "username seharusnya terbaca lagi");
    phone.settle(&[]).unwrap();
}

/// Cari dan pilih produk di HP sungguhan, sampai halaman nama produknya. Tidak menyimpan produknya ke video dan tidak memposting.
/// `PANEL_UJI_HP` nomor seri HP, `PANEL_UJI_VIDEO` berkas videonya, `PANEL_UJI_JUDUL` judul produk.
#[test]
#[ignore]
fn real_phone_finds_the_product() {
    use crate::{adb::Adb, phone, runner::{Done, Driver}, store::Content, template};
    let var = |name: &str| std::env::var(name).unwrap();
    let (serial, video, title) = (var("PANEL_UJI_HP"), var("PANEL_UJI_VIDEO"), var("PANEL_UJI_JUDUL"));
    let adb = Adb { dir: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(r"..\tools\scrcpy") };
    let (stop, app) = (AtomicBool::new(false), phone::app("tiktok"));
    let mut phone = phone::Phone { app, opened: app.into(), strayed: Default::default(), adb: &adb, serial: &serial, video: &video, stop: &stop, live: &|| None };
    let vars = phone::vars(app, &Content::default(), &title, "");
    adb.wake(&serial).unwrap();
    for step in phone::tiktok() {
        let begun = std::time::Instant::now();
        let value = template::fill(&step.value, &vars, &[]).unwrap();
        // Layar yang mati sendiri di tengah tugas tidak boleh menggagalkannya.
        if ["Berikutnya", "Pilih produk yang cocok"].contains(&step.label.as_str()) {
            adb.sleep(&serial).unwrap();
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        let text = match phone.act(&step, &value).unwrap_or_else(|e| panic!("{}: {e}", step.label)) {
            Done::Ok(text) | Done::Skipped(text) | Done::Halt(text) => text,
        };
        println!("{:>5.1} {}: {text}", begun.elapsed().as_secs_f64(), step.label);
        if step.action == "product" {
            return;
        }
    }
    panic!("langkah produk tidak ada");
}
