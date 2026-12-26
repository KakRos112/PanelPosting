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
    /// ID tugas yang mencatatnya
    pub task: String,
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

fn lines(list: &[Entry]) -> String {
    list.iter().filter_map(|e| serde_json::to_string(e).ok()).map(|l| l + "\n").collect()
}

impl Log {
    pub fn open(path: PathBuf) -> Self {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        // Baris yang terpotong karena PC mati mendadak dilewati.
        let mut list: Vec<Entry> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        if list.len() > KEEP {
            list.drain(..list.len() - KEEP);
            let _ = std::fs::write(&path, lines(&list));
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

    /// Catatan lama belum menyimpan tugasnya. Kenali dari baris awalnya, "Nama tugas: ...".
    pub fn adopt(&mut self, tasks: &[(String, String)]) {
        let mut owner = String::new();
        for entry in &mut self.list {
            if !entry.task.is_empty() {
                continue;
            }
            if entry.kind == "start" {
                let named = |name: &str| entry.text.strip_prefix(name).is_some_and(|rest| rest.starts_with(": "));
                owner = tasks.iter().find(|(_, name)| named(name)).map(|(id, _)| id.clone()).unwrap_or_default();
            }
            entry.task = owner.clone();
        }
    }

    /// Kosongkan catatan satu tugas; yang lain tetap.
    pub fn clear(&mut self, task: &str) -> Result<(), String> {
        let rest: Vec<Entry> = self.list.iter().filter(|e| e.task != task).cloned().collect();
        std::fs::write(&self.path, lines(&rest)).map_err(|e| format!("Log tidak bisa dikosongkan: {e}"))?;
        self.list = rest;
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
        again.clear("").unwrap();
        assert!(Log::open(path.clone()).list.is_empty());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn each_task_has_its_own_log() {
        let path = std::env::temp_dir().join(format!("panel-log-{}.jsonl", crate::store::id()));
        let mut log = Log::open(path.clone());
        for (kind, text) in [("ok", "tanpa awal"), ("start", "Posting TikTok (2): posting"), ("ok", "a"), ("start", "Posting TikTok: posting"), ("ok", "b")] {
            log.add(Entry { kind: kind.into(), text: text.into(), ..Default::default() });
        }
        log.add(Entry { task: "s".into(), ..Default::default() });
        log.adopt(&[("t".into(), "Posting TikTok".into()), ("u".into(), "Posting TikTok (2)".into())]);
        let owners = |log: &Log| log.list.iter().map(|e| e.task.clone()).collect::<Vec<_>>();
        assert_eq!(owners(&log), ["", "u", "u", "t", "t", "s"]);
        log.clear("t").unwrap();
        assert_eq!(owners(&Log::open(path.clone())), ["", "u", "u", "s"]);
        let _ = std::fs::remove_file(path);
    }
}
