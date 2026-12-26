//! Isi {{variabel}} dan pilihan acak {{A|B|C}}. Pilihan yang belum pernah dipakai didahulukan.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

pub type Vars = BTreeMap<String, String>;
const LIMIT: usize = 5000;

pub fn random(below: usize) -> usize {
    RandomState::new().build_hasher().finish() as usize % below.max(1)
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
    fn content_is_not_expanded_twice() {
        let vars: Vars = [("caption".into(), "isi {{A|B}}".into()), ("tag".into(), "".into())].into();
        assert_eq!(fill("{{caption}}\n{{tag}}", &vars, &[]).unwrap(), "isi {{A|B}}");
        assert!(fill("{{salah}}", &vars, &[]).is_err());
    }
}
