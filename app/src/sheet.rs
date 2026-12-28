//! Konten dari Excel: satu folder video dengan `jadwal.xlsx` di dalamnya. Kolom isi hanya dibaca; panel hanya menulis status dan keterangan.

use crate::posting::{Posting, Status};
use crate::rupa::key;
use crate::store::Content;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use umya_spreadsheet::{Workbook, Worksheet};

pub const FILE: &str = "jadwal.xlsx";
const HEADS: [&str; 9] = ["video", "caption", "hashtag", "link", "teks_tombol", "tanggal", "jam", "status", "keterangan"];
const VIDEO: usize = 0;
const CAPTION: usize = 1;
const HASHTAG: usize = 2;
const LINK: usize = 3;
const BUTTON: usize = 4;
const DAY: usize = 5;
const CLOCK: usize = 6;
const STATUS: usize = 7;
const NOTE: usize = 8;
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];
/// Satu penulis dalam satu waktu: status ditulis dari utas sendiri, sisanya dari tampilan.
static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub const BUSY: &str = "Excel-nya sedang terbuka.";

#[derive(Serialize, Clone, Default, PartialEq, Debug)]
pub struct Row {
    /// Nomor baris di Excel
    pub line: u32,
    /// Nama file seperti tertulis di Excel
    pub name: String,
    /// Lokasi videonya; kosong bila tidak ditemukan
    pub path: String,
    pub content: Content,
    /// 2026-12-30, atau kosong
    pub day: String,
    /// 08:00, atau kosong
    pub clock: String,
    /// Yang harus diperbaiki di Excel sebelum bisa diposting
    pub problem: String,
    /// Status yang tertulis di Excel
    pub status: String,
    /// Menurut Excel sudah atau mungkin sudah terposting
    pub done: bool,
}

pub fn file(folder: &str) -> PathBuf {
    Path::new(folder).join(FILE)
}

fn load(bytes: &[u8]) -> Result<Workbook, String> {
    // File yang rusak tidak boleh menjatuhkan penjadwal.
    std::panic::catch_unwind(|| umya_spreadsheet::reader::xlsx::read_reader(std::io::Cursor::new(bytes), true))
        .ok()
        .and_then(Result::ok)
        .ok_or_else(|| format!("{FILE} tidak bisa dibaca. Pastikan disimpan sebagai Excel Workbook (.xlsx)."))
}

fn bytes(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("{} tidak ditemukan.", path.display()),
        _ => format!("{} tidak bisa dibuka: {e}", path.display()),
    })
}

fn first(book: &Workbook) -> Result<&Worksheet, String> {
    book.sheet(0).map_err(|_| format!("{FILE} tidak punya lembar."))
}

fn text(sheet: &Worksheet, col: Option<u32>, row: u32) -> String {
    col.and_then(|c| sheet.cell((c, row))).map(|c| c.value().replace("\r\n", "\n").trim().to_string()).unwrap_or_default()
}

/// Letak tiap kolom menurut judul di baris pertama. Urutannya bebas dan kolom lain dibiarkan.
fn heads(sheet: &Worksheet) -> Result<[Option<u32>; 9], String> {
    let mut found = [None; 9];
    for col in 1..=sheet.highest_column() {
        let title = text(sheet, Some(col), 1).to_lowercase();
        if let Some(at) = HEADS.iter().position(|h| *h == title) {
            found[at].get_or_insert(col);
        }
    }
    match [VIDEO, CAPTION, DAY, CLOCK].into_iter().find(|&at| found[at].is_none()) {
        Some(at) => Err(format!("Kolom \"{}\" tidak ada di baris pertama {FILE}.", HEADS[at])),
        None => Ok(found),
    }
}

/// Baris Excel yang berisi, dipasangkan dengan video di folder.
pub fn read(folder: &str, videos: &[PathBuf]) -> Result<Vec<Row>, String> {
    let book = load(&bytes(&file(folder))?)?;
    rows(first(&book)?, folder, videos)
}

fn rows(sheet: &Worksheet, folder: &str, videos: &[PathBuf]) -> Result<Vec<Row>, String> {
    let heads = heads(sheet)?;
    // Lokasi diambil dari isi folder, supaya beda huruf besar tidak membuat satu video dianggap dua.
    let mut known: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for video in videos {
        let Ok(inner) = video.strip_prefix(folder) else { continue };
        let path = video.display().to_string();
        // Windows sering menyembunyikan akhiran file, jadi nama tanpa akhiran juga diterima.
        for name in [inner.to_path_buf(), inner.with_extension("")] {
            known.entry(key(&name.display().to_string())).or_default().push(path.clone());
        }
    }
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    let mut list = Vec::new();
    for line in 2..=sheet.highest_row() {
        let get = |at: usize| text(sheet, heads[at], line);
        if (VIDEO..=CLOCK).all(|at| get(at).is_empty()) {
            continue;
        }
        let mut row = Row { line, name: get(VIDEO), status: get(STATUS), ..Default::default() };
        row.content = Content { caption: get(CAPTION), link: get(LINK), hashtag: get(HASHTAG), own_button: get(BUTTON), ..Default::default() };
        row.done = [Status::Posted, Status::Check].iter().any(|s| label(*s).eq_ignore_ascii_case(&row.status));
        let mut problems = Vec::new();
        if row.name.is_empty() {
            problems.push("Nama video kosong".to_string());
        } else {
            match known.get(&key(&row.name)).map(Vec::as_slice) {
                Some([path]) => match seen.get(path) {
                    Some(before) => problems.push(format!("Video sama dengan baris {before}")),
                    None => {
                        seen.insert(path.clone(), line);
                        row.path = path.clone();
                    }
                },
                Some(_) => problems.push("Ada beberapa video bernama ini, tulis dengan akhirannya".into()),
                None => problems.push("Video tidak ada di folder".into()),
            }
        }
        if row.content.caption.is_empty() {
            problems.push("Caption kosong".into());
        }
        let (day, clock) = (get(DAY), get(CLOCK));
        match date(&day) {
            Some((day, rest)) => {
                row.day = day;
                // Tanggal dan jam yang ditulis di satu sel.
                if clock.is_empty() {
                    row.clock = rest;
                }
            }
            None if day.is_empty() => {}
            None => problems.push(format!("Tanggal \"{day}\" tidak dikenali")),
        }
        match time(&clock) {
            Some(clock) => row.clock = clock,
            None if clock.is_empty() => {}
            None => problems.push(format!("Jam \"{clock}\" tidak dikenali")),
        }
        if !clock.is_empty() && day.is_empty() {
            problems.push("Tanggal kosong".into());
        }
        row.problem = problems.join(", ");
        list.push(row);
    }
    Ok(list)
}

/// Hari sejak 1970 menjadi tahun, bulan, hari.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = ((doy - (153 * mp + 2) / 5 + 1) as u32, if mp < 10 { mp + 3 } else { mp - 9 } as u32);
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Kebalikan `civil`.
fn days(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn hours(fraction: f64) -> String {
    let minutes = (fraction * 1440.0).round() as u32 % 1440;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Tanggal Excel, atau teks seperti 30/12/2026, 2026-12-30, dan 30 Des 2026. Unsur kedua adalah jamnya bila ikut tertulis.
fn date(value: &str) -> Option<(String, String)> {
    if let Ok(serial) = value.parse::<f64>() {
        // 2000 sampai 2100; angka lain pasti salah ketik.
        if !(36_526.0..73_051.0).contains(&serial) {
            return None;
        }
        let (y, m, d) = civil(serial.floor() as i64 - 25_569);
        let rest = if serial.fract() > 0.0 { hours(serial.fract()) } else { String::new() };
        return Some((format!("{y}-{m:02}-{d:02}"), rest));
    }
    let parts: Vec<&str> = value.split(['/', '-', '.', ' ']).filter(|p| !p.is_empty()).collect();
    let &[a, b, c] = parts.as_slice() else { return None };
    let (y, m, d) = if a.len() == 4 { (a, b, c) } else { (c, b, a) };
    let month = m.parse::<u32>().ok().or_else(|| {
        let m = m.to_lowercase();
        let short: String = m.chars().take(3).collect();
        let short = match short.as_str() { "may" => "mei", "aug" | "ags" => "agu", "oct" => "okt", "dec" => "des", s => s };
        MONTHS.iter().position(|n| n.to_lowercase() == short).map(|at| at as u32 + 1)
    })?;
    let (year, day) = (y.parse::<i64>().ok()?, d.parse::<u32>().ok()?);
    let year = if y.len() == 2 { year + 2000 } else { year };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month { 2 => 28 + u32::from(leap), 4 | 6 | 9 | 11 => 30, 1..=12 => 31, _ => return None };
    ((2000..2100).contains(&year) && (1..=last).contains(&day)).then(|| (format!("{year}-{month:02}-{day:02}"), String::new()))
}

/// Jam Excel (pecahan hari), atau 08:00, 8.00, 19.30, 8.
fn time(value: &str) -> Option<String> {
    let number = value.parse::<f64>().ok();
    if let Some(fraction) = number.filter(|n| (0.0..1.0).contains(n)) {
        return Some(hours(fraction));
    }
    // 19.30 yang diketik sebagai angka tersimpan sebagai 19.3.
    let value = number.map_or_else(|| value.to_string(), |n| format!("{n:.2}"));
    let mut parts = value.split([':', '.']);
    let hour = parts.next()?.trim().parse::<u32>().ok()?;
    let minute = parts.next().map_or(Some(0), |m| Some(m.trim()).filter(|m| m.len() == 2).and_then(|m| m.parse::<u32>().ok()))?;
    let seconds = parts.next().is_none_or(|s| s.trim().parse::<u32>().is_ok_and(|s| s < 60));
    (hour < 24 && minute < 60 && seconds && parts.next().is_none()).then(|| format!("{hour:02}:{minute:02}"))
}

pub fn label(status: Status) -> &'static str {
    match status {
        Status::Waiting => "Terjadwal",
        Status::Running | Status::Publishing => "Berjalan",
        Status::Posted => "Terposting",
        Status::Failed => "Gagal",
        Status::Check => "Perlu dicek",
        Status::Missed => "Terlewat",
    }
}

/// Tanggal setempat untuk nama folder, misalnya 30 Des.
pub fn day_name(time: u64) -> String {
    local(time).split(' ').take(2).collect::<Vec<_>>().join(" ")
}

/// Waktu setempat, misalnya 30 Des 2026 08.00.
fn local(time: u64) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ticks = (time + 11_644_473_600_000) * 10_000;
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    let done = unsafe { FileTimeToSystemTime(&file, &mut utc).and_then(|_| SystemTimeToTzSpecificLocalTime(None, &utc, &mut here)) };
    if done.is_err() {
        return String::new();
    }
    format!("{} {} {} {:02}.{:02}", here.wDay, MONTHS[usize::from(here.wMonth.clamp(1, 12)) - 1], here.wYear, here.wHour, here.wMinute)
}

/// Status dan keterangan tiap video di fanspage ini, menurut `rupa::key`. Yang sedang berjalan ditunggu sampai selesai.
pub fn results(postings: &[Posting], account: &str) -> BTreeMap<String, Option<(String, String)>> {
    let rank = |s: Status| [Status::Publishing, Status::Running, Status::Waiting, Status::Check, Status::Posted, Status::Missed, Status::Failed].iter().position(|x| *x == s);
    let mut best: BTreeMap<String, &Posting> = BTreeMap::new();
    for post in postings.iter().filter(|p| p.account == account) {
        let slot = best.entry(key(&post.video)).or_insert(post);
        if rank(post.status) <= rank(slot.status) {
            *slot = post;
        }
    }
    best.into_iter()
        .map(|(video, p)| {
            let time = local(if p.done > 0 { p.done } else { p.time });
            let note = if matches!(p.status, Status::Posted | Status::Waiting) || p.note.is_empty() { time } else { format!("{time}. {}", p.note) };
            (video, (!matches!(p.status, Status::Running | Status::Publishing)).then(|| (label(p.status).to_string(), note)))
        })
        .collect()
}

/// Tulis status ke Excel. Hasilnya false bila tidak ada yang berubah.
pub fn write(folder: &str, videos: &[PathBuf], results: &BTreeMap<String, Option<(String, String)>>) -> Result<bool, String> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let path = file(folder);
    let old = bytes(&path)?;
    let mut book = load(&old)?;
    let mut heads = heads(first(&book)?)?;
    let mut edits = Vec::new();
    for row in rows(first(&book)?, folder, videos)? {
        let now = [row.status.clone(), text(first(&book)?, heads[NOTE], row.line)];
        let next = match results.get(&key(&row.path)).filter(|_| !row.path.is_empty()) {
            Some(Some((status, note))) => [status.clone(), note.clone()],
            Some(None) => continue,
            // Postingnya sudah dihapus dari panel. Tanda terposting dibiarkan supaya videonya tidak terkirim dua kali.
            None if [Status::Waiting, Status::Failed, Status::Missed].iter().any(|s| label(*s) == row.status) => Default::default(),
            None => continue,
        };
        if now != next {
            edits.push((row.line, next));
        }
    }
    if edits.is_empty() {
        return Ok(false);
    }
    let sheet = book.sheet_mut(0).map_err(|_| "Lembar Excel tidak ditemukan.")?;
    for at in [STATUS, NOTE] {
        if heads[at].is_none() {
            let col = sheet.highest_column() + 1;
            sheet.cell_mut((col, 1)).set_value_string(HEADS[at]);
            heads[at] = Some(col);
        }
    }
    for (line, values) in edits {
        for (at, value) in [STATUS, NOTE].into_iter().zip(values) {
            sheet.cell_mut((heads[at].unwrap_or_default(), line)).set_value_string(value);
        }
    }
    save(&path, Some(&old), &book)?;
    Ok(true)
}

/// Ganti tanggal dan jam satu baris. Keduanya boleh kosong, atau jamnya saja. `name` memastikan barisnya belum bergeser.
pub fn set_time(folder: &str, line: u32, name: &str, day: &str, clock: &str) -> Result<(), String> {
    let day_value = if day.is_empty() {
        None
    } else {
        let (day, _) = date(day).ok_or("Tanggalnya tidak dikenali.")?;
        let part: Vec<i64> = day.split('-').filter_map(|p| p.parse().ok()).collect();
        let &[y, m, d] = part.as_slice() else { return Err("Tanggalnya tidak dikenali.".into()) };
        Some((days(y, m, d) + 25_569) as f64)
    };
    let clock_value = if clock.is_empty() {
        None
    } else {
        let clock = time(clock).ok_or("Jamnya tidak dikenali.")?;
        let (h, m) = clock.split_once(':').ok_or("Jamnya tidak dikenali.")?;
        Some((h.parse::<f64>().unwrap_or(0.0) * 60.0 + m.parse::<f64>().unwrap_or(0.0)) / 1440.0)
    };
    if clock_value.is_some() && day_value.is_none() {
        return Err("Isi tanggalnya juga.".into());
    }
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let path = file(folder);
    let old = bytes(&path)?;
    let mut book = load(&old)?;
    let heads = heads(first(&book)?)?;
    if line < 2 || text(first(&book)?, heads[VIDEO], line) != name {
        return Err("Baris di Excel sudah bergeser. Tutup dialog ini, lalu coba lagi.".into());
    }
    let sheet = book.sheet_mut(0).map_err(|_| "Lembar Excel tidak ditemukan.")?;
    for (at, value, format) in [(DAY, day_value, "dd mmm yyyy"), (CLOCK, clock_value, "hh:mm")] {
        let Some(col) = heads[at] else { continue };
        match value {
            Some(value) => sheet.cell_mut((col, line)).set_value_number(value),
            None => sheet.cell_mut((col, line)).set_value_string(""),
        };
        sheet.style_mut((col, line)).number_format_mut().set_format_code(format);
    }
    save(&path, Some(&old), &book)
}

/// Tulis sebagian isi satu baris: `caption`, `hashtag`, atau `link`. Yang tidak disebut tidak berubah.
pub fn set_content(folder: &str, line: u32, name: &str, values: &BTreeMap<String, String>) -> Result<(), String> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let path = file(folder);
    let old = bytes(&path)?;
    let mut book = load(&old)?;
    let heads = heads(first(&book)?)?;
    if line < 2 || text(first(&book)?, heads[VIDEO], line) != name {
        return Err("Baris di Excel sudah bergeser.".into());
    }
    let sheet = book.sheet_mut(0).map_err(|_| "Lembar Excel tidak ditemukan.")?;
    for (key, value) in values {
        let at = [CAPTION, HASHTAG, LINK].into_iter().find(|&at| HEADS[at] == key).ok_or("Kolom ini tidak bisa diisi dari panel.")?;
        let col = heads[at].unwrap_or_else(|| {
            let col = sheet.highest_column() + 1;
            sheet.cell_mut((col, 1)).set_value_string(HEADS[at]);
            col
        });
        sheet.cell_mut((col, line)).set_value_string(value.replace("\r\n", "\n"));
        if at == CAPTION {
            sheet.style_mut((col, line)).alignment_mut().set_wrap_text(true);
        }
    }
    save(&path, Some(&old), &book)
}

/// Video di folder yang belum ada di Excel, lokasinya.
pub fn missing(folder: &str, videos: &[PathBuf], rows: &[Row]) -> Vec<String> {
    let used: BTreeSet<&str> = rows.iter().map(|r| r.path.as_str()).collect();
    let mut list: Vec<String> = videos.iter().filter(|v| v.starts_with(folder)).map(|v| v.display().to_string()).filter(|v| !used.contains(v.as_str())).collect();
    list.sort_by_key(|v| key(v));
    list
}

/// Buat `jadwal.xlsx` bila belum ada, lalu tambahkan baris untuk video yang belum tercantum. Baris lama tidak diubah.
pub fn fill(folder: &str, videos: &[PathBuf]) -> Result<usize, String> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let path = file(folder);
    let old = if path.exists() { Some(bytes(&path)?) } else { None };
    let mut book = match &old {
        Some(old) => load(old)?,
        None => blank()?,
    };
    let list = missing(folder, videos, &rows(first(&book)?, folder, videos)?);
    let heads = heads(first(&book)?)?;
    let sheet = book.sheet_mut(0).map_err(|_| "Lembar Excel tidak ditemukan.")?;
    let last = (1..=sheet.highest_row()).rev().find(|&row| heads.iter().any(|col| !text(sheet, *col, row).is_empty())).unwrap_or(1);
    for (at, video) in list.iter().enumerate() {
        let line = last + 1 + at as u32;
        let name = Path::new(video).strip_prefix(folder).unwrap_or(Path::new(video)).display().to_string();
        sheet.cell_mut((heads[VIDEO].unwrap_or(1), line)).set_value_string(name);
        dress(sheet, &heads, line);
    }
    if old.is_none() || !list.is_empty() {
        save(&path, old.as_deref(), &book)?;
    }
    Ok(list.len())
}

/// Bentuk sel satu baris. Nama bulan ditampilkan supaya tanggal dan bulan yang tertukar langsung terlihat.
fn dress(sheet: &mut Worksheet, heads: &[Option<u32>; 9], line: u32) {
    for (at, format) in [(DAY, "dd mmm yyyy"), (CLOCK, "hh:mm")] {
        if let Some(col) = heads[at] {
            sheet.style_mut((col, line)).number_format_mut().set_format_code(format);
        }
    }
    if let Some(col) = heads[CAPTION] {
        sheet.style_mut((col, line)).alignment_mut().set_wrap_text(true);
    }
}

fn blank() -> Result<Workbook, String> {
    let mut book = umya_spreadsheet::new_file();
    let sheet = book.sheet_mut(0).map_err(|_| "Lembar Excel tidak bisa dibuat.")?;
    sheet.set_name("Jadwal");
    for (at, (head, width)) in HEADS.iter().zip([30.0, 60.0, 30.0, 30.0, 26.0, 14.0, 10.0, 14.0, 40.0]).enumerate() {
        let col = at as u32 + 1;
        sheet.cell_mut((col, 1)).set_value_string(*head);
        sheet.style_mut((col, 1)).font_mut().set_bold(true);
        sheet.column_dimension_by_number_mut(col).set_width(width);
    }
    // Baris kosong ikut diberi bentuk, untuk video yang diketik sendiri.
    let heads = std::array::from_fn(|at| Some(at as u32 + 1));
    (2..=200).for_each(|line| dress(sheet, &heads, line));
    Ok(book)
}

/// Isi semua lembar, untuk memastikan tidak ada yang hilang saat ditulis.
fn contents(book: &Workbook) -> Vec<(usize, u32, u32, String, String)> {
    let mut list = Vec::new();
    for at in 0..book.sheet_count() {
        let Ok(sheet) = book.sheet(at) else { continue };
        for cell in sheet.cells() {
            let (value, formula) = (cell.value().replace("\r\n", "\n"), cell.formula().to_string());
            if !(value.is_empty() && formula.is_empty()) {
                list.push((at, cell.coordinate().row_num(), cell.coordinate().col_num(), value, formula));
            }
        }
    }
    list.sort();
    list
}

/// Ganti file sekaligus. Ditolak bila filenya sedang dibuka, berubah sejak dibaca, atau hasil tulisannya tidak sama.
fn save(path: &Path, old: Option<&[u8]>, book: &Workbook) -> Result<(), String> {
    let mut new = Vec::new();
    umya_spreadsheet::writer::xlsx::write_writer(book, &mut new).map_err(|e| format!("Excel tidak bisa ditulis: {e:?}"))?;
    if contents(&load(&new)?) != contents(book) {
        return Err(format!("{FILE} memuat isi yang tidak bisa ditulis ulang dengan aman, jadi tidak diubah."));
    }
    let temp = path.with_extension("tmp");
    std::fs::write(&temp, new).map_err(|e| format!("Excel tidak bisa ditulis: {e}"))?;
    let swap = || {
        if let Some(old) = old {
            // Tanpa berbagi: gagal selama Excel masih memegang filenya.
            std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(path).map_err(|_| BUSY.to_string())?;
            if bytes(path)? != old {
                return Err("Excel-nya baru saja berubah. Coba lagi.".to_string());
            }
        }
        std::fs::rename(&temp, path).map_err(|_| BUSY.to_string())
    };
    swap().inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);
    impl Folder {
        fn new(videos: &[&str]) -> Self {
            let dir = std::env::temp_dir().join(format!("panel-excel-{}", crate::store::id()));
            std::fs::create_dir_all(&dir).unwrap();
            videos.iter().for_each(|v| std::fs::write(dir.join(v), "").unwrap());
            Self(dir)
        }
        fn at(&self) -> &str {
            self.0.to_str().unwrap()
        }
        fn videos(&self) -> Vec<PathBuf> {
            std::fs::read_dir(&self.0).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "mp4")).collect()
        }
        fn edit(&self, edit: impl FnOnce(&mut Worksheet)) {
            let path = file(self.at());
            let old = bytes(&path).unwrap();
            let mut book = load(&old).unwrap();
            edit(book.sheet_mut(0).unwrap());
            save(&path, Some(&old), &book).unwrap();
        }
        fn rows(&self) -> Vec<Row> {
            read(self.at(), &self.videos()).unwrap()
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn post(folder: &Folder, video: &str, status: Status) -> Posting {
        Posting { account: "a".into(), video: folder.0.join(video).display().to_string(), status, time: 1_800_000_000_000, note: "alasan".into(), ..Default::default() }
    }

    #[test]
    fn days_and_hours_are_read_in_every_usual_form() {
        for value in ["46386", "30/12/2026", "30-12-2026", "2026-12-30", "30 Des 2026", "30 December 2026", "30.12.26"] {
            assert_eq!(date(value).map(|d| d.0).as_deref(), Some("2026-12-30"), "{value}");
        }
        assert_eq!(date("46386.8125").unwrap(), ("2026-12-30".into(), "19:30".into()));
        for value in ["31/02/2027", "12/30/2026", "besok", "8", "30/12"] {
            assert_eq!(date(value), None, "{value}");
        }
        for (value, clock) in [("0.8125", "19:30"), ("19.3", "19:30"), ("19:30", "19:30"), ("8", "08:00"), ("08.05", "08:05"), ("8:00:00", "08:00"), ("0", "00:00")] {
            assert_eq!(time(value).as_deref(), Some(clock), "{value}");
        }
        for value in ["25", "8.75", "pagi", "8:5", ""] {
            assert_eq!(time(value), None, "{value}");
        }
    }

    #[test]
    fn a_new_file_lists_the_videos_and_later_ones_are_added_below() {
        let folder = Folder::new(&["b.mp4", "A.mp4"]);
        assert_eq!(fill(folder.at(), &folder.videos()).unwrap(), 2);
        folder.edit(|s| {
            s.cell_mut((2, 2)).set_value_string("Baris satu\nbaris dua");
        });
        std::fs::write(folder.0.join("c.mp4"), "").unwrap();
        assert_eq!(fill(folder.at(), &folder.videos()).unwrap(), 1);
        assert_eq!(fill(folder.at(), &folder.videos()).unwrap(), 0);
        let rows = folder.rows();
        assert_eq!(rows.iter().map(|r| (r.line, r.name.as_str())).collect::<Vec<_>>(), [(2, "A.mp4"), (3, "b.mp4"), (4, "c.mp4")]);
        assert_eq!((rows[0].content.caption.as_str(), rows[0].problem.as_str(), rows[1].problem.as_str()), ("Baris satu\nbaris dua", "", "Caption kosong"));
    }

    #[test]
    fn mistakes_are_named_and_never_get_a_video() {
        let folder = Folder::new(&["a.mp4", "b.mp4"]);
        fill(folder.at(), &folder.videos()).unwrap();
        folder.edit(|s| {
            for (line, values) in [(2, ["A", "isi", "", "", "Pesan|Cek harga", "46386", "0.8125"]), (3, ["a.MP4", "isi", "", "", "", "", ""]), (4, ["../lain.mp4", "isi", "", "", "", "", "08:00"]), (5, ["b", "isi", "", "", "", "32/12/2026", "25"])] {
                for (at, value) in values.iter().enumerate() {
                    s.cell_mut((at as u32 + 1, line)).set_value(*value);
                }
            }
        });
        let rows = folder.rows();
        assert_eq!((rows[0].problem.as_str(), rows[0].day.as_str(), rows[0].clock.as_str(), rows[0].path.ends_with("a.mp4")), ("", "2026-12-30", "19:30", true));
        assert_eq!((rows[0].content.own_button.as_str(), rows[1].content.own_button.as_str()), ("Pesan|Cek harga", ""));
        // Excel lama tanpa kolom ini tetap terbaca.
        folder.edit(|s| {
            s.cell_mut((5, 1)).set_value_string("lain");
        });
        assert_eq!(folder.rows()[0].content.own_button, "");
        assert_eq!((rows[1].problem.as_str(), rows[1].path.as_str()), ("Video sama dengan baris 2", ""));
        assert_eq!((rows[2].problem.as_str(), rows[2].path.as_str()), ("Video tidak ada di folder, Tanggal kosong", ""));
        assert_eq!(rows[3].problem, "Tanggal \"32/12/2026\" tidak dikenali, Jam \"25\" tidak dikenali");
    }

    #[test]
    fn only_the_status_columns_are_written() {
        let folder = Folder::new(&["a.mp4", "b.mp4", "c.mp4"]);
        fill(folder.at(), &folder.videos()).unwrap();
        folder.edit(|s| {
            s.cell_mut((2, 2)).set_value_string("Terpal 🎉\nbaris dua");
            s.cell_mut((10, 2)).set_value_string("catatan sendiri");
            s.cell_mut((8, 4)).set_value_string("arsip");
        });
        let write = |posts: &[Posting]| write(folder.at(), &folder.videos(), &results(posts, "a"));
        let posts = [post(&folder, "a.mp4", Status::Posted), post(&folder, "b.mp4", Status::Failed), Posting { account: "lain".into(), ..post(&folder, "c.mp4", Status::Posted) }];
        assert_eq!((write(&posts), write(&posts)), (Ok(true), Ok(false)));
        let rows = folder.rows();
        assert_eq!(rows.iter().map(|r| (r.status.as_str(), r.done)).collect::<Vec<_>>(), [("Terposting", true), ("Gagal", false), ("arsip", false)]);
        assert_eq!(rows[0].content.caption, "Terpal 🎉\nbaris dua");
        let book = load(&bytes(&file(folder.at())).unwrap()).unwrap();
        assert_eq!(text(first(&book).unwrap(), Some(10), 2), "catatan sendiri");
        assert!(text(first(&book).unwrap(), Some(9), 3).ends_with(". alasan"));
        // Catatan panel dihapus: yang sudah terposting tetap bertanda, yang gagal dikosongkan.
        assert_eq!(write(&[]), Ok(true));
        assert_eq!(folder.rows().iter().map(|r| r.status.as_str()).collect::<Vec<_>>(), ["Terposting", "", "arsip"]);
    }

    #[test]
    fn text_typed_in_the_panel_changes_only_its_own_cells() {
        let folder = Folder::new(&["a.mp4", "b.mp4"]);
        fill(folder.at(), &folder.videos()).unwrap();
        folder.edit(|s| {
            s.cell_mut((4, 1)).set_value_string("lain");
            s.cell_mut((3, 2)).set_value_string("#lama");
            s.cell_mut((2, 3)).set_value_string("isi b");
        });
        let values = |list: &[(&str, &str)]| list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<BTreeMap<_, _>>();
        // Teks yang diawali sama dengan tidak boleh menjadi rumus. Kolom link yang hilang dibuatkan.
        set_content(folder.at(), 2, "a.mp4", &values(&[("caption", "=Promo 🎉\nbaris dua"), ("link", "https://contoh.id")])).unwrap();
        let rows = folder.rows();
        let seen = |c: &Content| [c.caption.clone(), c.hashtag.clone(), c.link.clone()];
        assert_eq!(seen(&rows[0].content), ["=Promo 🎉\nbaris dua", "#lama", "https://contoh.id"]);
        assert_eq!(seen(&rows[1].content), ["isi b", "", ""]);
        assert!(set_content(folder.at(), 2, "b.mp4", &values(&[("caption", "x")])).is_err());
        assert!(set_content(folder.at(), 2, "a.mp4", &values(&[("status", "x")])).is_err());
    }

    #[test]
    fn a_time_set_in_the_panel_reads_back_the_same() {
        for (y, m, d) in [(2000, 2, 29), (2026, 12, 30), (2027, 1, 1), (2028, 3, 1)] {
            assert_eq!(civil(days(y, m, d)), (y, m as u32, d as u32));
        }
        let folder = Folder::new(&["a.mp4", "b.mp4"]);
        fill(folder.at(), &folder.videos()).unwrap();
        folder.edit(|s| {
            s.cell_mut((2, 2)).set_value_string("isi");
        });
        let set = |name: &str, day: &str, clock: &str| set_time(folder.at(), 2, name, day, clock);
        for (day, clock) in [("2027-01-05", "19:35"), ("2027-01-05", "00:00"), ("2027-02-28", ""), ("", "")] {
            set("a.mp4", day, clock).unwrap();
            let row = &folder.rows()[0];
            assert_eq!((row.day.as_str(), row.clock.as_str(), row.content.caption.as_str(), row.problem.as_str()), (day, clock, "isi", ""));
        }
        assert!(set("b.mp4", "2027-01-05", "08:00").is_err(), "baris bergeser");
        assert!(set("a.mp4", "", "08:00").is_err());
        assert_eq!(folder.rows()[0].day, "");
    }

    #[test]
    fn a_file_held_by_excel_is_left_alone() {
        let folder = Folder::new(&["a.mp4"]);
        fill(folder.at(), &folder.videos()).unwrap();
        let results = results(&[post(&folder, "a.mp4", Status::Posted)], "a");
        let before = bytes(&file(folder.at())).unwrap();
        // Excel mengizinkan pembaca lain, tetapi bukan penulis.
        let held = std::fs::OpenOptions::new().read(true).write(true).share_mode(1).open(file(folder.at()));
        // Pembaca harus mengizinkan penulis yang sudah ada; std melakukannya.
        assert_eq!(write(folder.at(), &folder.videos(), &results), Err(BUSY.into()));
        drop(held);
        assert_eq!(bytes(&file(folder.at())).unwrap(), before);
        assert!(!file(folder.at()).with_extension("tmp").exists());
        assert_eq!(write(folder.at(), &folder.videos(), &results), Ok(true));
    }
}
