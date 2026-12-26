//! Membaca produk dari Rupa Studio: caption, link afiliasi, dan video yang terpasang. Hanya membaca.

use crate::store::Content;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Product {
    pub code: String,
    pub title: String,
    pub content: Content,
}

/// Kunci pencocokan video. Windows tidak membedakan huruf besar dan kecil.
pub fn key(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

pub fn fetch() -> Result<BTreeMap<String, Product>, String> {
    let port: u16 = std::env::var("PANEL_RUPA_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(3211);
    let off = || "Rupa Studio sedang mati.".to_string();
    // Port tertutup di Windows baru gagal setelah sekitar 2 detik bila tidak dibatasi.
    std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(300)).map_err(|_| off())?;
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).build().into();
    let list: Value = agent
        .get(format!("http://127.0.0.1:{port}/api/shopee/products"))
        .call()
        .and_then(|mut r| r.body_mut().read_json())
        .map_err(|e| format!("Data Rupa Studio tidak terbaca: {e}"))?;
    list.as_array().map(|items| products(items)).ok_or_else(|| "Data Rupa Studio tidak dikenali.".into())
}

fn products(items: &[Value]) -> BTreeMap<String, Product> {
    let text = |item: &Value, name: &str| item[name].as_str().unwrap_or("").to_string();
    let mut out = BTreeMap::new();
    for item in items {
        let product = Product { code: text(item, "code"), title: text(item, "title"), content: split(&text(item, "caption"), &text(item, "affiliate")) };
        for path in item["videos"].as_array().into_iter().flatten().filter_map(|v| v["path"].as_str()) {
            out.insert(key(path), product.clone());
        }
    }
    out
}

/// Caption Rupa Studio sering sudah memuat baris link dan hashtag. Dipisah supaya tidak tertulis dua kali.
fn split(caption: &str, link: &str) -> Content {
    let link = link.trim();
    let mut lines: Vec<&str> = caption.lines().map(str::trim_end).filter(|l| link.is_empty() || l.trim() != link).collect();
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    let hashtag = if lines.last().is_some_and(|l| l.trim_start().starts_with('#')) { lines.pop().unwrap_or("").trim() } else { "" };
    let caption = lines.join("\n").trim().to_string();
    // Link di tengah kalimat dibiarkan di tempatnya.
    let link = if !link.is_empty() && caption.contains(link) { "" } else { link };
    Content { caption, link: link.into(), hashtag: hashtag.into(), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn link_and_hashtags_are_separated_once() {
        let c = split("Halo 🎾\nbaris dua\nhttps://s.shopee.co.id/a\n#satu #dua NR18", "https://s.shopee.co.id/a");
        assert_eq!((c.caption.as_str(), c.link.as_str(), c.hashtag.as_str()), ("Halo 🎾\nbaris dua", "https://s.shopee.co.id/a", "#satu #dua NR18"));
        let c = split("Cek https://s.shopee.co.id/a ya", "https://s.shopee.co.id/a");
        assert_eq!((c.caption.as_str(), c.link.as_str()), ("Cek https://s.shopee.co.id/a ya", ""));
        assert_eq!(split("Teks saja", "l"), Content { caption: "Teks saja".into(), link: "l".into(), ..Default::default() });
        assert_eq!(split("", ""), Content::default());
    }

    #[test]
    fn products_are_found_by_video() {
        let list = products(&[json!({"code":"P1","title":"T","caption":"c","affiliate":"l","videos":[{"path":"D:\\A\\B.mp4"},{"path":"D:\\A\\c.mp4"}]}), json!({"code":"P2","videos":[]})]);
        assert_eq!(list.len(), 2);
        assert_eq!(list[&key("d:/a/b.MP4")].code, "P1");
    }
}
