//! Membaca elemen di layar HP dan mencari sasaran sebuah langkah.

use crate::adb::Adb;
use serde::Serialize;

const DUMP: &str = "/data/local/tmp/panel-ui.xml";

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub text: String,
    pub desc: String,
    pub id: String,
    /// kiri, atas, kanan, bawah dalam piksel
    pub rect: [i32; 4],
}

impl Node {
    pub fn center(&self) -> (i32, i32) {
        ((self.rect[0] + self.rect[2]) / 2, (self.rect[1] + self.rect[3]) / 2)
    }
}

pub fn read(adb: &Adb, serial: &str) -> Result<Vec<Node>, String> {
    // Hasil lama dihapus dulu supaya kegagalan tidak terbaca sebagai layar sekarang.
    let xml = adb.shell(
        serial,
        &format!("rm -f {DUMP}; uiautomator dump {DUMP} >/dev/null 2>&1; cat {DUMP} 2>/dev/null; rm -f {DUMP}"),
    )?;
    if !xml.contains("<hierarchy") {
        return Err("Layar HP tidak bisa dibaca, biasanya karena video sedang berputar. Pakai sasaran Titik di layar untuk langkah ini.".into());
    }
    parse(&xml)
}

fn parse(xml: &str) -> Result<Vec<Node>, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("Isi layar tidak terbaca: {e}"))?;
    Ok(doc
        .descendants()
        .filter(|n| n.has_tag_name("node") && n.attribute("package") != Some("com.android.systemui"))
        .filter_map(|n| {
            let get = |key: &str| n.attribute(key).unwrap_or("").trim().to_string();
            let rect = bounds(n.attribute("bounds")?)?;
            (rect[2] > rect[0] && rect[3] > rect[1])
                .then(|| Node { text: get("text"), desc: get("content-desc"), id: get("resource-id"), rect })
        })
        .collect())
}

fn bounds(text: &str) -> Option<[i32; 4]> {
    let numbers: Vec<i32> = text.split(['[', ']', ',']).filter_map(|p| p.parse().ok()).collect();
    numbers.try_into().ok()
}

fn plain(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn matches(node: &Node, by: &str, target: &str) -> bool {
    let target = plain(target);
    let any = |test: &dyn Fn(&str) -> bool| test(&plain(&node.text)) || test(&plain(&node.desc));
    match by {
        "text" => any(&|t| t == target),
        "contains" => any(&|t| t.contains(&target)),
        "id" => plain(&node.id) == target,
        _ => false,
    }
}

/// Teks acuan, termasuk judul panjang yang dipotong aplikasi dengan elipsis.
fn anchors(node: &Node, near: &str) -> bool {
    let near = plain(near);
    [&node.text, &node.desc].iter().any(|text| {
        let text = plain(text);
        let cut = text.strip_suffix('…').or_else(|| text.strip_suffix("...")).map(str::trim_end);
        text.contains(&near) || cut.is_some_and(|c| c.chars().count() >= 12 && near.starts_with(c))
    })
}

/// Semua elemen yang cocok, dari atas ke bawah.
pub fn all<'a>(nodes: &'a [Node], by: &str, target: &str) -> Vec<&'a Node> {
    let mut found: Vec<&Node> = nodes.iter().filter(|n| matches(n, by, target)).collect();
    found.sort_by_key(|n| n.center().1);
    found
}

/// Elemen yang cocok. Dengan acuan `near`, dipilih yang terdekat di bawah teks acuan pertama,
/// supaya tombol yang sama di kartu produk lain tidak tertekan.
pub fn find<'a>(nodes: &'a [Node], by: &str, target: &str, near: &str) -> Option<&'a Node> {
    if target.trim().is_empty() {
        return None;
    }
    let mut found = nodes.iter().filter(|n| matches(n, by, target));
    if near.trim().is_empty() {
        return found.next();
    }
    let anchor = nodes.iter().find(|n| anchors(n, near))?;
    let (ax, ay) = anchor.center();
    found
        .filter(|n| n.center().1 >= anchor.rect[1])
        .min_by_key(|n| {
            let (x, y) = n.center();
            let (dx, dy) = ((x - ax) as i64, (y - ay) as i64);
            dx * dx + dy * dy
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(text: &str, rect: [i32; 4]) -> Node {
        Node { text: text.into(), rect, ..Default::default() }
    }

    /// Susunan hasil pencarian marketplace TikTok.
    fn market() -> Vec<Node> {
        vec![
            node("Isla Zora Skort", [120, 80, 900, 110]),
            node("Isla Liora Skort - Celana Rok Pendek", [370, 480, 1020, 540]),
            node("Tambah", [760, 690, 1000, 780]),
            node("Isla Zora Skort - Celana Rok Pend...", [370, 850, 1020, 910]),
            node("Tambah", [760, 1060, 1000, 1150]),
        ]
    }

    #[test]
    fn button_of_the_right_card() {
        let nodes = market();
        let hit = find(&nodes, "text", "tambah", "Isla Zora Skort - Celana Rok Pendek Wanita").unwrap();
        assert_eq!(hit.rect[1], 1060);
        assert_eq!(find(&nodes, "text", "Tambah", "Isla Liora Skort - Celana").unwrap().rect[1], 690);
    }

    #[test]
    fn missing_anchor_never_falls_back() {
        assert!(find(&market(), "text", "Tambah", "Produk lain sama sekali").is_none());
    }

    #[test]
    fn exact_text_is_not_a_part() {
        let nodes = market();
        assert!(find(&nodes, "text", "Tamb", "").is_none());
        assert!(find(&nodes, "contains", "Tamb", "").is_some());
        assert!(find(&nodes, "contains", " ", "").is_none(), "sasaran kosong tidak cocok dengan apa pun");
    }

    #[test]
    fn reads_real_dump() {
        let xml = r#"<?xml version='1.0'?><hierarchy rotation="0"><node text="Isla Liora Skort - Skort Korea" resource-id="" package="com.ss.android.ugc.trill" content-desc="edit_anchor_name_input" bounds="[44,954][1011,1003]"><node text="" package="com.ss.android.ugc.trill" content-desc=" edit_anchor_add_button" bounds="[44,2094][1036,2177]"/><node text="x" package="p" bounds="[0,0][0,0]"/></node></hierarchy>"#;
        let nodes = parse(xml).unwrap();
        assert_eq!(nodes.len(), 2);
        assert_eq!(find(&nodes, "text", "edit_anchor_add_button", "").unwrap().center(), (540, 2135));
    }
}
