//! Log langkah: satu baris JSON per kejadian di `data/log.jsonl`, supaya tetap ada setelah aplikasi ditutup.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;

const KEEP: usize = 1000;

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Entry {
    /// Milidetik sejak 1970
    pub time: u64,
    /// start, ok, skip, fail, halt, stop, end
    pub kind: String,
    /// Nomor dan nama langkah, kosong untuk awal dan akhir tugas
    pub step: String,
    pub text: String,
    /// Keterangan untuk mencari penyebab: aksi, sasaran, isi, halaman
    pub detail: String,
    pub seconds: f64,
    /// Nama file gambar layar di `data/gagal`
    pub shot: String,
}

pub struct Log {
    path: PathBuf,
    pub list: Vec<Entry>,
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_millis() as u64)
}

impl Log {
    pub fn open(path: PathBuf) -> Self {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        // Baris yang terpotong karena PC mati mendadak dilewati.
        let mut list: Vec<Entry> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        if list.len() > KEEP {
            list.drain(..list.len() - KEEP);
            let lines: String = list.iter().filter_map(|e| serde_json::to_string(e).ok()).map(|l| l + "\n").collect();
            let _ = std::fs::write(&path, lines);
        }
        Log { path, list }
    }

    /// Log yang gagal ditulis tidak boleh menghentikan tugas.
    pub fn add(&mut self, entry: Entry) {
        if let (Ok(line), Ok(mut file)) = (serde_json::to_string(&entry), std::fs::OpenOptions::new().create(true).append(true).open(&self.path)) {
            let _ = file.write_all((line + "\n").as_bytes());
        }
        self.list.push(entry);
        if self.list.len() > KEEP {
            self.list.remove(0);
        }
    }

    pub fn clear(&mut self) -> Result<(), String> {
        std::fs::write(&self.path, "").map_err(|e| format!("Log tidak bisa dikosongkan: {e}"))?;
        self.list.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_survives_a_restart_and_skips_broken_lines() {
        let path = std::env::temp_dir().join(format!("panel-log-{}.jsonl", crate::store::id()));
        let mut log = Log::open(path.clone());
        for n in 0..KEEP + 5 {
            log.add(Entry { time: n as u64, text: "baris\nkedua".into(), ..Default::default() });
        }
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"{\"time\":").unwrap();
        let mut again = Log::open(path.clone());
        assert_eq!((again.list.len(), &again.list), (KEEP, &log.list));
        again.clear().unwrap();
        assert!(Log::open(path.clone()).list.is_empty());
        let _ = std::fs::remove_file(path);
    }
}
