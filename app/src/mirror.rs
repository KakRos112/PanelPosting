//! Layar HP langsung dan tempel teks, lewat server scrcpy.
//!
//! `adb shell input text` gagal untuk emoji dan baris baru. Server scrcpy mengisi clipboard HP
//! lalu menekan tombol tempel pada kolom yang sedang aktif. Protokolnya terikat versi:
//! ubah VERSION bersama isi folder tools/scrcpy.

use crate::adb::{quiet, Adb};
use std::io::{BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const VERSION: &str = "5.2";
/// Berkas server di HP untuk menempel teks; dipakai berulang.
const JAR: &str = "/data/local/tmp/panelposting-server.jar";
const INJECT_KEYCODE: u8 = 0;
const SET_CLIPBOARD: u8 = 9;
const H264: [u8; 4] = *b"h264";
/// Paket video terbesar yang masuk akal; lebih dari ini berarti alirannya rusak.
const MAX_PACKET: usize = 16 << 20;

/// Server yang berjalan di HP. Dilepas berarti dihentikan.
struct Server {
    adb: Adb,
    serial: String,
    port: String,
    child: Option<Child>,
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = self.adb.on(&self.serial, &["forward", "--remove", &format!("tcp:{}", self.port)]);
    }
}

impl Server {
    fn start(adb: &Adb, serial: &str, target: &str, options: &str) -> Result<Self, String> {
        let jar = adb.dir.join("scrcpy-server");
        adb.on(serial, &["push", "--sync", &jar.to_string_lossy(), target])?;
        let scid = uuid::Uuid::new_v4().as_u128() as u32 & 0x7fff_ffff;
        let port = adb.on(serial, &["forward", "tcp:0", &format!("localabstract:scrcpy_{scid:08x}")])?;
        let mut server = Server { adb: adb.clone(), serial: serial.into(), port, child: None };
        let command = format!(
            "CLASSPATH={target} app_process / com.genymobile.scrcpy.Server {VERSION} scid={scid:08x} log_level=warn \
             audio=false control=true tunnel_forward=true send_device_meta=false {options}"
        );
        server.child = Some(
            quiet(&adb.exe())
                .args(["-s", serial, "shell", &command])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())?,
        );
        Ok(server)
    }

    fn connect(&self) -> std::io::Result<TcpStream> {
        let socket = TcpStream::connect(format!("127.0.0.1:{}", self.port))?;
        socket.set_nodelay(true)?;
        socket.set_write_timeout(Some(Duration::from_secs(3)))?;
        Ok(socket)
    }

    /// ADB menerima sambungan sebelum server siap, jadi byte pertama menandai sambungan sungguhan.
    fn first(&self) -> Result<TcpStream, String> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            if let Ok(mut socket) = self.connect() {
                let _ = socket.set_read_timeout(Some(Duration::from_secs(5)));
                let mut first = [1u8];
                if socket.read_exact(&mut first).is_ok() && first[0] == 0 {
                    return Ok(socket);
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err("Penghubung untuk menempel teks tidak bisa dijalankan di HP. Cabut lalu pasang lagi kabelnya.".into())
    }
}

/// Pesan dari HP di sambungan kontrol.
#[derive(Debug, PartialEq)]
enum Reply {
    Clipboard(String),
    Pasted(u64),
    Other,
}

fn reply(input: &mut impl Read) -> std::io::Result<Reply> {
    let mut kind = [0u8];
    input.read_exact(&mut kind)?;
    let mut bytes = |n: usize| {
        let mut data = vec![0u8; n];
        input.read_exact(&mut data).map(|_| data)
    };
    let number = |data: &[u8]| data.iter().fold(0u64, |n, b| n << 8 | *b as u64);
    match kind[0] {
        0 => {
            let len = number(&bytes(4)?) as usize;
            if len > 1 << 18 {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
            Ok(Reply::Clipboard(String::from_utf8_lossy(&bytes(len)?).into_owned()))
        }
        1 => Ok(Reply::Pasted(number(&bytes(8)?))),
        2 => {
            let len = number(&bytes(4)?[2..]) as usize;
            bytes(len)?;
            Ok(Reply::Other)
        }
        _ => Err(std::io::ErrorKind::InvalidData.into()),
    }
}

/// `replace` memilih semua isi kolom lebih dulu, sehingga teks lama terganti.
fn write_paste(socket: &mut TcpStream, text: &str, replace: bool, sequence: u64) -> std::io::Result<()> {
    if replace {
        socket.write_all(&select_all())?;
        std::thread::sleep(Duration::from_millis(150));
    }
    socket.write_all(&message(text, sequence))
}

const SILENT: &str = "HP tidak menjawab saat menempel. Coba lagi.";

/// Tempel ke kolom yang sedang aktif. Isi clipboard HP ikut terganti.
pub fn paste(adb: &Adb, serial: &str, text: &str, replace: bool) -> Result<(), String> {
    let server = Server::start(adb, serial, JAR, "video=false clipboard_autosync=false cleanup=false power_on=false")?;
    let mut socket = server.first()?;
    write_paste(&mut socket, text, replace, 1).map_err(|_| SILENT)?;
    if reply(&mut socket).map_err(|_| SILENT)? != Reply::Pasted(1) {
        return Err("Jawaban HP tidak dikenal. Versi scrcpy mungkin tidak cocok.".into());
    }
    // Tombol tempel dikirim tanpa ditunggu; beri waktu sebelum server ditutup.
    std::thread::sleep(Duration::from_millis(200));
    Ok(())
}

/// Aplikasi di HP yang bisa dibuka.
#[derive(serde::Serialize, Debug, PartialEq)]
pub struct Installed {
    pub name: String,
    pub package: String,
    /// Bawaan HP, bukan dipasang sendiri
    pub system: bool,
}

/// Nama aplikasi tidak bisa ditanyakan lewat perintah ADB biasa, tetapi server scrcpy bisa membacanya.
pub fn apps(adb: &Adb, serial: &str) -> Result<Vec<Installed>, String> {
    adb.on(serial, &["push", "--sync", &adb.dir.join("scrcpy-server").to_string_lossy(), JAR])?;
    let text = adb.shell(serial, &format!("CLASSPATH={JAR} app_process / com.genymobile.scrcpy.Server {VERSION} list_apps=true cleanup=false"))?;
    let list = installed(&text);
    if list.is_empty() { Err("Daftar aplikasi HP tidak terbaca.".into()) } else { Ok(list) }
}

/// Baris seperti " * Chrome    com.android.chrome"; bintang berarti bawaan HP. Nama yang panjang membuat paketnya pindah ke baris berikutnya.
fn installed(text: &str) -> Vec<Installed> {
    let mut list: Vec<Installed> = Vec::new();
    let mut open: Option<(String, bool)> = None;
    for line in text.lines().map(str::trim_end) {
        let (body, system) = match (line.strip_prefix(" * "), line.strip_prefix(" - ")) {
            (Some(body), _) => (body.trim(), true),
            (_, Some(body)) => (body.trim(), false),
            _ => match open.take() {
                Some((name, system)) if crate::phone::is_package(line.trim()) => {
                    list.push(Installed { name, package: line.trim().into(), system });
                    continue;
                }
                _ => continue,
            },
        };
        open = None;
        match body.rsplit_once(char::is_whitespace) {
            Some((name, package)) if crate::phone::is_package(package) => list.push(Installed { name: name.trim().into(), package: package.into(), system }),
            _ => open = Some((body.into(), system)),
        }
    }
    list.sort_by_key(|a| a.name.to_lowercase());
    list
}

/// Layar HP yang sedang tampil. Dilepas berarti dimatikan.
pub struct Mirror {
    pub serial: String,
    control: Mutex<TcpStream>,
    video: TcpStream,
    pasted: Mutex<Receiver<u64>>,
    sequence: AtomicU64,
    alive: Arc<AtomicBool>,
    _server: Server,
}

impl Drop for Mirror {
    fn drop(&mut self) {
        let _ = self.video.shutdown(Shutdown::Both);
        if let Ok(control) = self.control.lock() {
            let _ = control.shutdown(Shutdown::Both);
        }
    }
}

/// Pengaturan video menurut pilihan di panel. Yang tidak dikenal berarti Tinggi.
fn quality(name: &str) -> &'static str {
    match name {
        "sedang" => "max_size=1280 max_fps=30 video_bit_rate=4000000",
        "hemat" => "max_size=800 max_fps=24 video_bit_rate=1500000",
        _ => "max_size=1600 max_fps=60 video_bit_rate=8000000",
    }
}

impl Mirror {
    /// `show` menerima paket video utuh beserta kepala 12 byte, lalu paket kosong saat berakhir.
    pub fn start(
        adb: &Adb,
        serial: &str,
        level: &str,
        show: impl Fn(Vec<u8>) -> bool + Send + 'static,
        copied: impl Fn(String) + Send + 'static,
    ) -> Result<Self, String> {
        // Server layar menghapus berkasnya sendiri saat berhenti, jadi tiap sambungan memakai berkas lain.
        let target = format!("/data/local/tmp/panelposting-{}.jar", uuid::Uuid::new_v4().simple());
        let server = Server::start(
            adb,
            serial,
            &target,
            &format!("video=true video_codec=h264 {} stay_awake=true", quality(level)),
        )?;
        let mut video = server.first()?;
        let control = server.connect().map_err(|e| e.to_string())?;
        let mut codec = [0u8; 4];
        video.read_exact(&mut codec).map_err(|_| "HP tidak mengirim gambar layar.")?;
        if codec != H264 {
            return Err("HP tidak bisa mengirim gambar layar dalam format H.264.".into());
        }
        // Layar yang diam tidak mengirim apa pun, jadi menunggu tidak boleh dibatasi.
        video.set_read_timeout(None).map_err(|e| e.to_string())?;

        let alive = Arc::new(AtomicBool::new(true));
        let running = alive.clone();
        let mut frames = BufReader::with_capacity(1 << 18, video.try_clone().map_err(|e| e.to_string())?);
        std::thread::spawn(move || {
            while let Ok(data) = packet(&mut frames) {
                if !show(data) {
                    break;
                }
            }
            running.store(false, Ordering::SeqCst);
            show(Vec::new());
        });
        let (tell, pasted) = channel();
        let mut replies = control.try_clone().map_err(|e| e.to_string())?;
        std::thread::spawn(move || {
            while let Ok(message) = reply(&mut replies) {
                match message {
                    Reply::Clipboard(text) => copied(text),
                    Reply::Pasted(sequence) => drop(tell.send(sequence)),
                    Reply::Other => {}
                }
            }
        });
        Ok(Mirror {
            serial: serial.into(),
            control: Mutex::new(control),
            video,
            pasted: Mutex::new(pasted),
            sequence: AtomicU64::new(0),
            alive,
            _server: server,
        })
    }

    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Ketukan dan tombol, sudah berbentuk pesan kontrol dari ui/mirror.js.
    pub fn send(&self, bytes: &[u8]) -> Result<(), String> {
        self.control.lock().unwrap().write_all(bytes).map_err(|_| "Sambungan layar HP terputus.".into())
    }

    pub fn paste(&self, text: &str, replace: bool) -> Result<(), String> {
        let pasted = self.pasted.lock().unwrap();
        let sequence = self.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        write_paste(&mut self.control.lock().unwrap(), text, replace, sequence).map_err(|_| SILENT)?;
        while let Ok(done) = pasted.recv_timeout(Duration::from_secs(5)) {
            if done == sequence {
                std::thread::sleep(Duration::from_millis(200));
                return Ok(());
            }
        }
        Err(SILENT.into())
    }
}

/// Satu paket video. Bit pertama menandai paket sesi, yang hanya berisi ukuran layar.
fn packet(input: &mut impl Read) -> std::io::Result<Vec<u8>> {
    let mut data = vec![0u8; 12];
    input.read_exact(&mut data)?;
    if data[0] & 0x80 != 0 {
        return Ok(data);
    }
    let len = u32::from_be_bytes(data[8..12].try_into().unwrap()) as usize;
    if len > MAX_PACKET {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    data.resize(12 + len, 0);
    input.read_exact(&mut data[12..])?;
    Ok(data)
}

/// Ctrl+A: tekan lalu lepas.
fn select_all() -> Vec<u8> {
    const KEYCODE_A: u32 = 29;
    const CTRL: u32 = 0x1000 | 0x2000;
    let mut out = Vec::new();
    for action in [0u8, 1] {
        out.extend([INJECT_KEYCODE, action]);
        out.extend(KEYCODE_A.to_be_bytes());
        out.extend(0u32.to_be_bytes());
        out.extend(CTRL.to_be_bytes());
    }
    out
}

fn message(text: &str, sequence: u64) -> Vec<u8> {
    let mut out = vec![SET_CLIPBOARD];
    out.extend(sequence.to_be_bytes());
    out.push(1); // tekan tempel setelah clipboard terisi
    out.extend((text.len() as u32).to_be_bytes());
    out.extend(text.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_installed_apps() {
        let text = "[server] INFO: Device: [Xiaomi] Redmi (Android 12)\r\n[server] List of apps:\r\n * YouTube                        com.google.android.youtube\r\n - by.U                           com.byu.id\r\n - Nama yang panjang sekali sampai penuh\r\n                                  com.contoh.panjang\r\n";
        let found: Vec<_> = installed(text).into_iter().map(|a| (a.name, a.package, a.system)).collect();
        let want = [("by.U", "com.byu.id", false), ("Nama yang panjang sekali sampai penuh", "com.contoh.panjang", false), ("YouTube", "com.google.android.youtube", true)];
        assert_eq!(found, want.map(|(n, p, s)| (n.to_string(), p.to_string(), s)));
    }

    #[test]
    fn length_counts_bytes_not_characters() {
        let m = message("a🎾", 1);
        assert_eq!(m[..10], [9, 0, 0, 0, 0, 0, 0, 0, 1, 1]);
        assert_eq!(m[10..14], [0, 0, 0, 5]);
        assert_eq!(&m[14..], "a🎾".as_bytes());
    }

    #[test]
    fn splits_video_packets() {
        let mut stream: &[u8] = &[0x80, 0, 0, 0, 0, 0, 2, 0xd0, 0, 0, 6, 0x40, 0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 7, 8, 1];
        assert_eq!(packet(&mut stream).unwrap().len(), 12);
        assert_eq!(packet(&mut stream).unwrap()[12..], [7, 8]);
        assert!(packet(&mut stream).is_err());
    }

    #[test]
    fn reads_replies_in_sequence() {
        let mut stream: &[u8] = &[0, 0, 0, 0, 2, b'o', b'k', 2, 0, 1, 0, 1, 9, 1, 0, 0, 0, 0, 0, 0, 0, 5];
        assert_eq!(reply(&mut stream).unwrap(), Reply::Clipboard("ok".into()));
        assert_eq!(reply(&mut stream).unwrap(), Reply::Other);
        assert_eq!(reply(&mut stream).unwrap(), Reply::Pasted(5));
    }
}
