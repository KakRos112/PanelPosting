//! Perintah ADB ke HP yang tersambung lewat USB.

use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const NO_WINDOW: u32 = 0x0800_0000;
/// Hanya folder ini yang ditulis dan dihapus aplikasi.
pub const FOLDER: &str = "/storage/emulated/0/DCIM/PanelPosting";
/// Sisa ruang yang selalu disisakan di HP.
const RESERVE: u64 = 500 * 1024 * 1024;

#[derive(Serialize, Clone, Default, Debug, PartialEq)]
pub struct Phone {
    pub serial: String,
    /// "siap", "izin" (popup belum diterima), atau "putus"
    pub state: String,
    pub name: String,
    pub free: u64,
}

#[derive(Clone)]
pub struct Adb {
    pub dir: PathBuf,
}

/// Program tanpa jendela konsol.
pub fn quiet(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.creation_flags(NO_WINDOW).stdin(Stdio::null());
    command
}

pub fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

impl Adb {
    pub fn exe(&self) -> PathBuf {
        self.dir.join("adb.exe")
    }

    pub fn run(&self, args: &[&str]) -> Result<String, String> {
        let out = quiet(&self.exe())
            .args(args)
            .output()
            .map_err(|e| format!("adb tidak bisa dijalankan: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if out.status.success() {
            return Ok(text);
        }
        let error = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if error.is_empty() { text } else { error })
    }

    pub fn on(&self, serial: &str, args: &[&str]) -> Result<String, String> {
        self.run(&[&["-s", serial], args].concat())
    }

    pub fn shell(&self, serial: &str, command: &str) -> Result<String, String> {
        self.on(serial, &["shell", command])
    }

    /// Gambar layar HP dalam format PNG.
    pub fn screenshot(&self, serial: &str) -> Result<Vec<u8>, String> {
        let out = quiet(&self.exe())
            .args(["-s", serial, "exec-out", "screencap", "-p"])
            .output()
            .map_err(|e| e.to_string())?;
        if out.stdout.starts_with(b"\x89PNG") {
            Ok(out.stdout)
        } else {
            Err("Gambar layar HP tidak bisa diambil.".into())
        }
    }

    /// Ukuran layar sesuai putarannya sekarang.
    pub fn display(&self, serial: &str) -> Result<(i32, i32), String> {
        let text = self.shell(serial, "dumpsys window displays | grep -m 1 -o 'cur=[0-9]*x[0-9]*'")?;
        text.trim()
            .strip_prefix("cur=")
            .and_then(|t| t.split_once('x'))
            .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
            .ok_or_else(|| "Ukuran layar HP tidak terbaca.".into())
    }

    pub fn foreground(&self, serial: &str) -> Result<String, String> {
        self.shell(serial, "dumpsys window | grep mCurrentFocus || true")
    }

    /// Popup milik salah satu aplikasi ini sedang menutupi halamannya.
    pub fn popup(&self, serial: &str, packages: &[String]) -> Result<bool, String> {
        let text = self.shell(serial, "dumpsys window | grep mCurrentFocus; dumpsys window windows | grep -E 'Window #|ty='")?;
        Ok(popup(&text, packages))
    }

    /// Semua HP yang tersambung USB. Emulator dan ADB lewat jaringan dilewati.
    pub fn phones(&self) -> Result<Vec<Phone>, String> {
        // Server ADB mewarisi pipa keluaran, sehingga harus dinyalakan tanpa pipa.
        quiet(&self.exe())
            .arg("start-server")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("adb tidak bisa dijalankan: {e}"))?;
        Ok(list(&self.run(&["devices"])?).into_iter().map(|phone| self.describe(phone)).collect())
    }

    /// Lengkapi nama dan sisa ruang. HP yang tercabut di tengah jalan menjadi "putus".
    fn describe(&self, mut phone: Phone) -> Phone {
        if phone.state == "siap" {
            let ask = "getprop ro.product.marketname; getprop ro.product.model; df -k /storage/emulated/0 | tail -n 1";
            match self.shell(&phone.serial, ask) {
                Ok(text) => {
                    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                    phone.name = lines.first().unwrap_or(&"HP Android").to_string();
                    phone.free = lines.last().and_then(|l| free_bytes(l)).unwrap_or(0);
                }
                Err(_) => phone.state = "putus".into(),
            }
        }
        phone
    }

    /// HP dengan serial ini, siap dikendalikan.
    pub fn ready(&self, serial: &str) -> Result<Phone, String> {
        let phone = self.phones()?.into_iter().find(|p| p.serial == serial);
        match phone.as_ref().map(|p| p.state.as_str()) {
            Some("siap") => Ok(phone.unwrap_or_default()),
            Some("izin") => Err("Buka kunci HP, lalu terima popup izin USB debugging.".into()),
            _ => Err("HP belum tersambung. Periksa kabel USB.".into()),
        }
    }

    /// Nyalakan layar. Kunci dengan PIN atau pola tidak bisa dan tidak boleh dilewati dari PC.
    pub fn wake(&self, serial: &str) -> Result<(), String> {
        let locked = || self.shell(serial, "dumpsys window | grep -c 'isKeyguardShowing=true' || true").map(|n| n != "0");
        self.shell(serial, "input keyevent KEYCODE_WAKEUP")?;
        if locked()? {
            self.shell(serial, "wm dismiss-keyguard")?;
            std::thread::sleep(std::time::Duration::from_millis(1200));
            if locked()? {
                return Err("HP terkunci. Buka kuncinya, lalu coba lagi.".into());
            }
        }
        Ok(())
    }

    /// Layar mati, atau menyala tetapi masih terkunci.
    pub fn locked(&self, serial: &str) -> Result<bool, String> {
        let text = self.shell(serial, "dumpsys power | grep mWakefulness=; dumpsys window | grep isKeyguardShowing= || true")?;
        if text.contains("mWakefulness=") { Ok(locked(&text)) } else { Err("Keadaan layar HP tidak terbaca.".into()) }
    }

    /// Matikan layar, yang sekaligus menguncinya.
    pub fn sleep(&self, serial: &str) -> Result<(), String> {
        self.shell(serial, "input keyevent KEYCODE_SLEEP").map(|_| ())
    }

    /// Volume media HP sekarang dan paling besarnya. Dengan `level`, diubah dulu.
    pub fn volume(&self, serial: &str, level: Option<u32>) -> Result<(u32, u32), String> {
        let ask = "cmd media_session volume --stream 3";
        let set = level.map(|n| format!("{ask} --set {n}; ")).unwrap_or_default();
        volume(&self.shell(serial, &format!("{set}{ask} --get"))?).ok_or_else(|| "Volume HP tidak terbaca.".into())
    }

    /// Kirim video, lalu daftarkan ke galeri sebagai video terbaru. Dengan `reuse`, video yang
    /// sudah lengkap di HP tidak dikirim lagi dan hanya dinaikkan ke urutan teratas.
    pub fn send(&self, phone: &Phone, file: &Path, name: &str, reuse: bool) -> Result<u64, String> {
        let size = std::fs::metadata(file)
            .map_err(|_| format!("File video tidak ditemukan: {}", file.display()))?
            .len();
        let target = remote(name)?;
        let quoted = quote(&target);
        let stored = || self.shell(&phone.serial, &format!("stat -c %s {quoted} 2>/dev/null || true"));
        if !reuse || stored()? != size.to_string() {
            if phone.free < size + RESERVE {
                return Err(format!(
                    "Ruang HP tidak cukup. Video {} MB, sisa {} MB. Hapus beberapa file di HP.",
                    size >> 20,
                    phone.free >> 20
                ));
            }
            self.shell(&phone.serial, &format!("mkdir -p \"$(dirname {quoted})\""))?;
            self.on(&phone.serial, &["push", &file.to_string_lossy(), &target])
                .map_err(|e| format!("Video gagal dikirim. {e}"))?;
            if stored()? != size.to_string() {
                return Err("Ukuran video di HP tidak sama. Kirim lagi.".into());
            }
        }
        self.shell(&phone.serial, &format!("touch {quoted}"))?;
        self.scan(&phone.serial, &target)?;
        Ok(size)
    }

    pub fn delete(&self, serial: &str, name: &str) -> Result<(), String> {
        let target = remote(name)?;
        // rmdir hanya berhasil untuk folder kosong, jadi berkas lain tidak ikut hilang.
        let folder = if name.contains('/') { format!("; rmdir \"$(dirname {})\" 2>/dev/null || true", quote(&target)) } else { String::new() };
        self.shell(serial, &format!("rm -f {}{folder}", quote(&target)))?;
        self.scan(serial, &target)
    }

    /// Tutup keyboard HP bila sedang tampil. Hasilnya apakah tadi tampil.
    pub fn hide_keyboard(&self, serial: &str) -> Result<bool, String> {
        let shown = self.shell(serial, "dumpsys input_method | grep -c 'mInputShown=true' || true")?;
        if shown == "0" {
            return Ok(false);
        }
        self.shell(serial, "input keyevent 4")?;
        Ok(true)
    }

    /// Serahkan satu video tertentu ke aplikasi lewat Bagikan Android. Memilih lewat galeri aplikasi
    /// tidak pasti, karena daftarnya bisa berubah di antara pembacaan layar dan ketukan.
    pub fn share(&self, serial: &str, name: &str, packages: &[&str]) -> Result<(), String> {
        let found = self.shell(
            serial,
            &format!(
                "content query --uri content://media/external/video/media --projection _id --where \"_data='{}'\"",
                remote(name)?
            ),
        )?;
        let id = media_id(&found).ok_or("Video tidak ada di galeri HP. Jalankan lagi langkah Kirim video.")?;
        let list = self.shell(serial, "cmd package query-activities --brief -a android.intent.action.SEND -t video/mp4")?;
        let activity = list
            .lines()
            .map(str::trim)
            .find(|l| packages.iter().any(|p| l.strip_prefix(p).is_some_and(|rest| rest.starts_with('/'))))
            .ok_or("Aplikasi ini tidak menerima video lewat Bagikan.")?;
        // Tanpa clear-task, TikTok yang sedang terbuka di beranda menelan perintah ini. Prosesnya tidak dimatikan, jadi unggahan lain tetap jalan.
        let started = self.shell(
            serial,
            &format!(
                "input keyevent KEYCODE_WAKEUP; am start --activity-clear-task -a android.intent.action.SEND -t video/mp4 \
                 --eu android.intent.extra.STREAM content://media/external/video/media/{id} \
                 --grant-read-uri-permission -n {} 2>&1",
                quote(activity)
            ),
        )?;
        if started.contains("Error") {
            return Err(format!("Video tidak bisa dibagikan. {started}"));
        }
        Ok(())
    }

    /// Hapus salinan video panel yang sudah lebih dari `days` hari di HP. File di PC tidak disentuh.
    pub fn sweep(&self, serial: &str, days: u32) -> Result<(), String> {
        let list = self.shell(serial, &format!("cd {FOLDER} 2>/dev/null && find . -type f -mtime +{days} || true"))?;
        for name in list.lines().filter_map(|l| l.trim().strip_prefix("./")) {
            if remote(name).is_ok() {
                self.delete(serial, name)?;
            }
        }
        Ok(())
    }

    fn scan(&self, serial: &str, target: &str) -> Result<(), String> {
        let command = format!("content call --uri content://media --method scan_file --arg {}", quote(target));
        self.shell(serial, &command).map(|_| ())
    }

    /// Buka aplikasi pertama yang terpasang dari daftar paket. `fresh` membuang halaman yang sedang terbuka.
    pub fn open(&self, serial: &str, packages: &[String], fresh: bool) -> Result<(), String> {
        for package in packages {
            // Aplikasi dengan beberapa ikon (misalnya Kontak dan Telepon) tidak punya satu jawaban, jadi diambil ikon pertamanya.
            let found = ["resolve-activity --brief", "query-activities --brief -a android.intent.action.MAIN"].iter().find_map(|ask| {
                let text = self.shell(serial, &format!("cmd package {ask} -c android.intent.category.LAUNCHER {package}")).ok()?;
                text.lines().map(str::trim).find(|l| l.starts_with(&format!("{package}/"))).map(String::from)
            });
            let Some(activity) = found else { continue };
            let command = format!(
                "input keyevent KEYCODE_WAKEUP; am start {}-a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n {}",
                if fresh { "--activity-clear-task " } else { "" },
                quote(&activity)
            );
            return self.shell(serial, &command).map(|_| ());
        }
        Err("Aplikasinya tidak ditemukan di HP.".into())
    }

    /// Buka alamat di aplikasi pertama yang terpasang dari daftar (paket, alamat).
    pub fn view(&self, serial: &str, links: &[(&str, &str)]) -> Result<(), String> {
        for (package, link) in links {
            if self.shell(serial, &format!("pm path {package}")).is_ok_and(|p| p.starts_with("package:")) {
                let command = format!("input keyevent KEYCODE_WAKEUP; am start --activity-clear-task -a android.intent.action.VIEW -d {} {package}", quote(link));
                return self.shell(serial, &command).map(|_| ());
            }
        }
        Err("Aplikasinya tidak ditemukan di HP.".into())
    }
}

/// Jendela yang sedang aktif milik salah satu paket ini dan jenisnya popup. Halaman biasa berjenis BASE_APPLICATION, popup di atasnya APPLICATION.
fn popup(text: &str, packages: &[String]) -> bool {
    let Some(focus) = text.lines().find_map(|l| l.trim().strip_prefix("mCurrentFocus=")) else { return false };
    let Some(id) = focus.split_whitespace().next().filter(|_| packages.iter().any(|p| focus.contains(&format!(" {p}/")))) else { return false };
    let mut lines = text.lines().skip_while(|l| !(l.contains("Window #") && l.contains(&format!("{id} "))));
    lines.next();
    lines.take_while(|l| !l.contains("Window #")).any(|l| l.split_whitespace().any(|w| w == "ty=APPLICATION"))
}

/// Nama aman untuk HP, berbeda untuk tiap isi video. Tiap video punya folder sendiri, yang tampil sebagai album berisi satu video.
pub fn remote_name(file: &Path) -> Result<String, String> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let info = std::fs::metadata(file).map_err(|_| format!("File video tidak ditemukan: {}", file.display()))?;
    let mut hash = DefaultHasher::new();
    (file, info.len(), info.modified().ok()).hash(&mut hash);
    let ext: String = file.extension().unwrap_or_default().to_string_lossy().to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
    let album = format!("V{:016x}", hash.finish());
    Ok(format!("{album}/{album}.{}", if ext.is_empty() { "mp4".into() } else { ext }))
}

fn remote(name: &str) -> Result<String, String> {
    let safe = |part: &str| {
        !part.is_empty() && !part.starts_with('.') && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
    };
    let ok = name.split('/').count() <= 2 && name.split('/').all(safe);
    if ok {
        Ok(format!("{FOLDER}/{name}"))
    } else {
        Err("Nama file HP tidak valid.".into())
    }
}

fn list(text: &str) -> Vec<Phone> {
    text.lines()
        .skip_while(|l| !l.starts_with("List of devices"))
        .skip(1)
        .filter_map(|l| l.split_once('\t'))
        .filter(|(serial, _)| !serial.starts_with("emulator-") && !serial.contains(':') && !serial.contains("._tcp"))
        .map(|(serial, state)| {
            let state = match state.trim() {
                "device" => "siap",
                "unauthorized" | "authorizing" => "izin",
                _ => "putus",
            };
            Phone { serial: serial.into(), state: state.into(), ..Default::default() }
        })
        .collect()
}

/// Harus tepat satu baris, supaya video lain tidak pernah ikut terpilih.
fn media_id(rows: &str) -> Option<u64> {
    let mut ids = rows.lines().filter_map(|l| l.trim().split_once("_id=")?.1.parse().ok());
    ids.next().filter(|_| ids.next().is_none())
}

fn free_bytes(line: &str) -> Option<u64> {
    line.split_whitespace().nth(3)?.parse::<u64>().ok().map(|kb| kb * 1024)
}

fn locked(text: &str) -> bool {
    !text.contains("mWakefulness=Awake") || text.contains("isKeyguardShowing=true")
}

/// "volume is 49 in range [0..150]"
fn volume(text: &str) -> Option<(u32, u32)> {
    let (now, range) = text.rsplit_once("volume is ")?.1.split_once(" in range [")?;
    Some((now.parse().ok()?, range.split_once(']')?.0.split_once("..")?.1.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_usb_phones() {
        let text = "List of devices attached\nemulator-5562\toffline\n192.168.1.2:5555\tdevice\naaa\tunauthorized\nbbb\tdevice\n";
        let found: Vec<_> = list(text).into_iter().map(|p| (p.serial, p.state)).collect();
        assert_eq!(found, [("aaa".to_string(), "izin".to_string()), ("bbb".into(), "siap".into())]);
    }

    #[test]
    fn popup_is_told_apart_from_its_page() {
        let dump = |focus: &str| format!(
            "  mCurrentFocus=Window{{{focus}}}\n  Window #12 Window{{4ce7e8a u0 com.ss.android.ugc.trill/a.Host}}:\n    mAttrs={{(0,0)(fillxfill) ty=APPLICATION fmt=TRANSLUCENT\n  Window #13 Window{{ddae56 u0 com.ss.android.ugc.trill/a.Host}}:\n    mAttrs={{(0,0)(fillxfill) ty=BASE_APPLICATION fmt=TRANSLUCENT\n"
        );
        let own = ["com.ss.android.ugc.trill".to_string()];
        assert!(popup(&dump("4ce7e8a u0 com.ss.android.ugc.trill/a.Host"), &own));
        assert!(!popup(&dump("ddae56 u0 com.ss.android.ugc.trill/a.Host"), &own));
        assert!(!popup(&dump("4ce7e8a u0 com.ss.android.ugc.trill/a.Host"), &["com.shopee.id".to_string()]));
        assert!(!popup("  mCurrentFocus=null\n", &own));
    }

    #[test]
    fn remote_names_stay_in_folder() {
        let name = remote_name(&std::env::current_exe().unwrap()).unwrap();
        assert!(name.ends_with(".exe") && remote(&name).is_ok(), "{name}");
        assert!(remote_name(Path::new("D:/tidak-ada.mp4")).is_err());
        for bad in ["", "..", "../x.mp4", "/a.mp4", "a/b/c.mp4", "a/..", "a b.mp4", "x;rm.mp4"] {
            assert!(remote(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn shares_only_one_exact_video() {
        assert_eq!(media_id("Row: 0 _id=1001701541"), Some(1001701541));
        assert_eq!(media_id("Row: 0 _id=1\nRow: 1 _id=2"), None);
        assert_eq!(media_id("No result found."), None);
    }

    #[test]
    fn quotes_for_shell() {
        assert_eq!(quote("a'b"), r"'a'\''b'");
    }

    #[test]
    fn dark_or_guarded_screen_is_locked() {
        assert!(!locked("  mWakefulness=Awake\n    isKeyguardShowing=false"));
        assert!(locked("  mWakefulness=Awake\n    isKeyguardShowing=true"));
        // Kuncinya baru terpasang beberapa saat setelah layar mati.
        assert!(locked("  mWakefulness=Asleep\n    isKeyguardShowing=false"));
    }

    #[test]
    fn reads_volume() {
        assert_eq!(volume("[V] will get volume\n[V] Connecting to AudioService\n[V] volume is 49 in range [0..150]"), Some((49, 150)));
        assert_eq!(volume("cmd: Can't find service: media_session"), None);
    }

    #[test]
    fn reads_free_space() {
        assert_eq!(free_bytes("/dev/fuse 112000000 106000000 5976000 95% /storage/emulated"), Some(5976000 * 1024));
    }
}
