//! Isi {{variabel}} dan pilihan acak {{A|B|C}}. Pilihan yang belum pernah dipakai didahulukan.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

pub type Vars = BTreeMap<String, String>;
const LIMIT: usize = 5000;

pub fn random(below: usize) -> usize {
    RandomState::new().build_hasher().finish() as usize % below.max(1)
}

/// Lama jeda dalam detik: "5", acak dari daftar "3, 5, 9", acak dalam rentang "3-20", atau campurannya.
/// Koma selalu pemisah; desimal memakai titik.
pub fn seconds(text: &str) -> Result<f64, String> {
    let wrong = || format!("Isi jeda \"{}\" tidak dikenal. Contoh: 5, atau 3,5,9 untuk acak dari daftar, atau 3-20 untuk acak dalam rentang.", text.trim());
    let number = |t: &str| t.trim().parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0).map(|n| n.min(600.0)).ok_or_else(wrong);
    let list = text
        .split(',')
        .map(|part| match part.split_once(['-', '–']) {
            Some((a, b)) => Ok((number(a)?, number(b)?)),
            None => number(part).map(|n| (n, n)),
        })
        .collect::<Result<Vec<_>, String>>()?;
    let (a, b) = list[random(list.len())];
    let (low, high) = (a.min(b), a.max(b));
    // Rentang dibagi per sepersepuluh detik.
    let made = low + random(((high - low) * 10.0).round() as usize + 1) as f64 / 10.0;
    Ok((made.min(high) * 100.0).round() / 100.0)
}

/// Paling banyak satu rentang langkah diulang.
pub const ROUNDS: u32 = 100;

/// Isian Ulangi: "8", acak dari daftar "3, 5", atau acak dalam rentang "6-10". Kosong berarti sekali.
fn counts(text: &str) -> Result<Vec<(u32, u32)>, String> {
    if text.trim().is_empty() {
        return Ok(vec![(1, 1)]);
    }
    let wrong = || format!("Isi Ulangi \"{}\" tidak dikenal. Contoh: 8, atau 6-10 untuk acak dalam rentang.", text.trim());
    let number = |t: &str| t.trim().parse::<u32>().map(|n| n.clamp(1, ROUNDS)).map_err(|_| wrong());
    text.split(',')
        .map(|part| {
            let (a, b) = part.split_once(['-', '–']).unwrap_or((part, part));
            let (a, b) = (number(a)?, number(b)?);
            Ok((a.min(b), a.max(b)))
        })
        .collect()
}

/// Berapa kali langkahnya dijalankan kali ini.
pub fn rounds(text: &str) -> Result<u32, String> {
    let list = counts(text)?;
    let (low, high) = list[random(list.len())];
    Ok(low + random((high - low) as usize + 1) as u32)
}

enum Part {
    Text(String),
    Any(Vec<String>),
}

fn parts(text: &str, vars: &Vars) -> Result<Vec<Part>, String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start..].find("}}") else { break };
        out.push(Part::Text(rest[..start].into()));
        let inside = &rest[start + 2..start + len];
        if inside.contains('|') {
            let list: Vec<String> = inside.split('|').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            if list.is_empty() {
                return Err("Pilihan acak {{…|…}} masih kosong.".into());
            }
            out.push(Part::Any(list));
        } else {
            let key = inside.trim();
            out.push(Part::Text(vars.get(key).cloned().ok_or_else(|| format!("Variabel {{{{{key}}}}} tidak dikenal."))?));
        }
        rest = &rest[start + len + 2..];
    }
    out.push(Part::Text(rest.into()));
    Ok(out)
}

/// Hasil akhir. `used` berisi hasil sebelumnya, yang paling lama di depan.
pub fn fill(text: &str, vars: &Vars, used: &[String]) -> Result<String, String> {
    let parts = parts(text, vars)?;
    let total = parts.iter().fold(1usize, |n, p| if let Part::Any(list) = p { n.saturating_mul(list.len()) } else { n });
    let build = |mut index: usize| -> String {
        let made: String = parts
            .iter()
            .map(|p| match p {
                Part::Text(t) => t.as_str(),
                Part::Any(list) => {
                    let pick = &list[index % list.len()];
                    index /= list.len();
                    pick
                }
            })
            .collect();
        tidy(&made)
    };
    let start = random(total);
    // Mulai dari titik acak, ambil yang belum dipakai; bila habis, yang paling lama tidak dipakai.
    let mut oldest: Option<(usize, String)> = None;
    for step in 0..total.min(LIMIT) {
        let made = build((start + step) % total);
        match used.iter().rposition(|u| *u == made) {
            None => return Ok(made),
            Some(at) if oldest.as_ref().is_none_or(|(old, _)| at < *old) => oldest = Some((at, made)),
            _ => {}
        }
    }
    Ok(oldest.map(|(_, made)| made).unwrap_or_default())
}

/// Daftar "A|B|C" tanpa kurung kurawal dianggap pilihan acak, supaya tanda | tidak ikut terketik.
pub fn choices(text: &str) -> String {
    if text.contains('|') && !text.contains("{{") {
        format!("{{{{{}}}}}", text.replace(['\r', '\n'], " "))
    } else {
        text.into()
    }
}

pub fn has_choice(text: &str) -> bool {
    text.split("{{").skip(1).any(|t| t.split("}}").next().is_some_and(|inside| inside.contains('|')))
}

/// Variabel kosong tidak meninggalkan baris atau spasi kosong di ujung.
fn tidy(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let mut out = lines.join("\n");
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_delay_is_fixed_or_drawn_from_a_list_or_range() {
        let many = |text: &str| (0..400).map(|_| seconds(text).unwrap()).collect::<Vec<_>>();
        assert!(many(" 2.5 ").iter().all(|n| *n == 2.5));
        assert!(many("0").iter().all(|n| *n == 0.0));
        assert!(many("9999").iter().all(|n| *n == 600.0));
        let list = many("3,5, 6,9,11");
        assert!([3.0, 5.0, 6.0, 9.0, 11.0].iter().all(|n| list.contains(n)) && list.iter().all(|n| [3.0, 5.0, 6.0, 9.0, 11.0].contains(n)));
        for text in ["3-20", "20 - 3", "3–20"] {
            let range = many(text);
            assert!(range.iter().all(|n| (3.0..=20.0).contains(n)));
            assert!(range.iter().any(|n| *n < 8.0) && range.iter().any(|n| *n > 15.0));
        }
        assert!(many("1, 5-6").iter().all(|n| *n == 1.0 || (5.0..=6.0).contains(n)));
        for text in ["", "a", "3,", "3-", "-3", "3-5-7", "inf", "NaN"] {
            assert!(seconds(text).is_err(), "{text}");
        }
    }

    #[test]
    fn choices_do_not_repeat_until_all_used() {
        let mut used = Vec::new();
        for _ in 0..6 {
            let made = fill("{{Cek|Lihat|Beli}} {{yuk|sekarang}}", &Vars::new(), &used).unwrap();
            assert!(!used.contains(&made));
            used.push(made);
        }
        assert_eq!(fill("{{Cek|Lihat|Beli}} {{yuk|sekarang}}", &Vars::new(), &used).unwrap(), used[0]);
    }

    #[test]
    fn braces_are_optional_for_a_plain_list() {
        assert_eq!(choices("BELI|CEK DISINI"), "{{BELI|CEK DISINI}}");
        assert_eq!(choices("{{A|B}} yuk"), "{{A|B}} yuk");
        assert_eq!(choices("Beli"), "Beli");
        assert!(["BELI", "CEK DISINI"].contains(&fill(&choices("BELI|CEK DISINI|"), &Vars::new(), &[]).unwrap().as_str()));
    }

    #[test]
    fn rounds_are_whole_and_bounded() {
        for (text, low, high) in [("", 1, 1), ("0", 1, 1), ("8", 8, 8), (" 6 - 10 ", 6, 10), ("10-6", 6, 10), ("3,5", 3, 5), ("999", ROUNDS, ROUNDS)] {
            assert!((0..100).all(|_| (low..=high).contains(&rounds(text).unwrap())), "{text:?}");
        }
        assert!((0..200).all(|_| [3, 5].contains(&rounds("3,5").unwrap())));
        for bad in ["x", "2.5", "-3", "3-", "1-2-3", ","] {
            assert!(rounds(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn content_is_not_expanded_twice() {
        let vars: Vars = [("caption".into(), "isi {{A|B}}".into()), ("tag".into(), "".into())].into();
        assert_eq!(fill("{{caption}}\n{{tag}}", &vars, &[]).unwrap(), "isi {{A|B}}");
        assert!(fill("{{salah}}", &vars, &[]).is_err());
    }
}
