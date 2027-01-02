//! Menilai apakah produk yang tampil di TikTok sama atau sejenis dengan produk di videonya.

use crate::ocr::Line;
use crate::phone::{keyword, words, CART};
use crate::screen::Node;

/// Jenis produk dan nama lainnya. Produk yang jenisnya jelas berbeda tidak pernah dipilih.
const KINDS: &[&[&str]] = &[
    &["rok", "skort", "skirt"],
    &["kulot", "cullotes", "culottes", "cullote", "culotte"],
    &["legging", "leggings", "leging"],
    &["jogger", "joger"],
    &["jeans", "denim"],
    &["dress", "gamis", "daster"],
    &["kaos", "tshirt", "tee"],
    &["kemeja", "blouse", "blus"],
    &["jaket", "hoodie", "sweater", "cardigan"],
    &["bra", "bh"],
    &["hijab", "jilbab", "kerudung", "pashmina"],
    &["tas", "bag", "ransel"],
    &["sepatu", "sneakers", "shoes"],
    &["sandal"],
    &["setelan", "set"],
];
/// Kata yang muncul di hampir semua judul produk, jadi bukan merek atau nama model.
const COMMON: &[&str] = &[
    "celana", "pants", "baju", "atasan", "bawahan", "short", "shorts",
    "wanita", "pria", "cewek", "cowok", "perempuan", "laki", "anak", "dewasa", "remaja", "unisex", "women", "woman", "men", "man", "girl",
    "olahraga", "sport", "sports", "tennis", "tenis", "padel", "golf", "gym", "running", "lari", "yoga", "senam", "training", "workout",
    "pendek", "panjang", "mini", "midi", "maxi", "jumbo", "size", "ukuran", "warna", "look", "style", "korea", "korean", "model", "motif", "polos", "bahan",
    "high", "waist", "highwaist", "oversize", "premium", "original", "ori", "baru", "terbaru", "new", "hadir", "murah", "promo", "import", "cod", "dan", "untuk", "dengan", "for", "the", "and",
];

/// Huruf yang sering tertukar saat dibaca dari gambar disamakan: "KUIot" adalah "Kulot".
fn fold(word: &str) -> String {
    word.chars().map(|c| match c { 'i' | '1' => 'l', '0' => 'o', c => c }).collect()
}

fn kind(word: &str) -> Option<usize> {
    let word = fold(word);
    KINDS.iter().position(|names| names.iter().any(|n| fold(n) == word))
}

/// Seberapa dekat satu produk dengan yang dicari.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Match {
    /// Merek, nama model, dan jenisnya sama
    Same,
    /// Jenisnya sama, merek atau modelnya lain
    Alike,
    /// Judulnya belum cukup untuk memastikan jenisnya
    Unsure,
    Different,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grade {
    pub is: Match,
    pub score: f64,
}

pub struct Wanted {
    title: String,
    all: Vec<String>,
    /// Merek dan nama model: kata khusus sebelum jenis produknya disebut
    brand: Vec<String>,
    kinds: Vec<usize>,
}

impl Wanted {
    pub fn new(title: &str) -> Self {
        let head = words(&keyword(title));
        let plain = |w: &String| kind(w).is_none() && !COMMON.contains(&w.as_str());
        let brand: Vec<String> = head.iter().take_while(|w| plain(w)).cloned().collect();
        // Tanpa merek di depan, kata khusus di mana pun di bagian pertama judulnya yang dipakai.
        let brand = if brand.is_empty() { head.iter().filter(|w| plain(w)).cloned().collect() } else { brand };
        let pick = |list: &[String]| {
            let mut kinds: Vec<usize> = list.iter().filter_map(|w| kind(w)).collect();
            kinds.dedup();
            kinds
        };
        let (all, mut kinds) = (words(title), pick(&head));
        if kinds.is_empty() {
            kinds = pick(&all);
        }
        Wanted { title: title.into(), all, brand, kinds }
    }

    /// Nilai judul `found`, yang bisa terpotong di ujungnya. `shop` nama tokonya bila terbaca.
    pub fn grade(&self, found: &str, shop: &str) -> Grade {
        let trimmed = found.trim_end();
        let cut = trimmed.ends_with('…') || trimmed.ends_with("..") || trimmed.chars().count() + 1 >= CART;
        let mut have: Vec<String> = words(found).iter().map(|w| fold(w)).collect();
        let last = if cut { have.pop().filter(|w| w.chars().count() >= 3) } else { None };
        let part = |word: &str| last.as_ref().is_some_and(|l| fold(word).starts_with(l.as_str()));
        let has = |word: &String| have.contains(&fold(word)) || part(word);
        let share = |hits: usize, of: usize| if of == 0 { 0.0 } else { hits as f64 / of as f64 };

        let mut seen: Vec<usize> = have.iter().filter_map(|w| kind(w)).collect();
        seen.extend((0..KINDS.len()).filter(|&i| KINDS[i].iter().any(|w| part(w))));
        let brand = share(self.brand.iter().filter(|w| has(w)).count(), self.brand.len());
        let known = have.iter().filter(|w| self.all.iter().any(|a| fold(a) == **w)).count() + usize::from(self.all.iter().any(|w| part(w)));
        let rest = share(known, have.len() + usize::from(last.is_some()));
        let nothing = Grade { is: Match::Different, score: 0.0 };
        let kind = if self.kinds.is_empty() {
            // Jenis yang tidak dikenal dinilai dari kata-katanya saja.
            if brand == 0.0 && rest < 0.5 {
                return nothing;
            }
            rest
        } else if self.kinds.iter().any(|k| seen.contains(k)) {
            1.0
        } else if seen.is_empty() {
            0.5
        } else {
            return nothing;
        };
        // Toko resmi merek itu didahulukan dari penjual lain yang memakai judul sama.
        let (shop, mark) = (fold(&words(shop).concat()), fold(&self.brand.concat()));
        let official = mark.len() >= 3 && shop.contains(&mark);
        let score = 0.5 * kind + 0.3 * brand + 0.2 * rest + if official { 0.1 } else { 0.0 };
        let is = if have.is_empty() && last.is_none() {
            return nothing;
        } else if !self.kinds.is_empty() && kind < 1.0 {
            // Judul yang utuh tanpa jenis yang dicari berarti memang bukan jenis itu.
            if cut { Match::Unsure } else { Match::Different }
        } else if brand >= 1.0 || self.brand.is_empty() && rest >= 0.6 {
            Match::Same
        } else if self.kinds.is_empty() && kind < 0.5 {
            Match::Different
        } else {
            Match::Alike
        };
        Grade { is, score: if is == Match::Different { 0.0 } else { score } }
    }

    /// Kata pencarian yang makin umum, dipakai bila pencarian pertama tidak menemukan produknya.
    pub fn queries(&self) -> Vec<String> {
        let head = words(&keyword(&self.title));
        let sort = head.iter().find(|w| kind(w).is_some()).or_else(|| self.all.iter().find(|w| kind(w).is_some()));
        let general: Vec<String> = head.iter().filter(|w| !self.brand.contains(w)).cloned().collect();
        let mut list = vec![head.join(" ")];
        let short = self.brand.iter().chain(sort).cloned().collect::<Vec<_>>().join(" ");
        for query in [short, general.join(" "), sort.cloned().unwrap_or_default()] {
            if !query.is_empty() && !list.contains(&query) {
                list.push(query);
            }
        }
        list.remove(0);
        list
    }
}

/// Satu produk di daftar hasil pencarian.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub title: String,
    pub shop: String,
    /// Tombol Tambah
    pub button: Node,
}

/// Pasangkan tulisan di gambar dengan tombol Tambah di kartunya. Judul adalah baris pertama di kolom kanan kartu, nama toko baris sesudahnya.
pub fn cards(buttons: &[&Node], lines: &[Line], wide: i32) -> Vec<Card> {
    let (left, mut top) = (wide * 33 / 100, 0);
    let mut list = Vec::new();
    for button in buttons {
        let mut inside: Vec<&Line> = lines
            .iter()
            .filter(|l| l.rect[0] >= left && l.rect[1] >= top && l.rect[3] <= button.rect[1] + (button.rect[3] - button.rect[1]) / 2)
            .filter(|l| !["mall", "selengkapnya"].contains(&words(&l.text).first().map_or("", |w| w.as_str())))
            .collect();
        // Kartu tingginya tetap: judulnya paling jauh 2,8 kali tinggi tombol di atas tombolnya. Yang lebih tinggi milik bagian lain.
        let high = button.rect[3] - button.rect[1];
        inside.retain(|l| l.rect[1] >= button.rect[1] - high * 28 / 10);
        inside.sort_by_key(|l| l.rect[1]);
        top = button.rect[3];
        let text = |at: usize| inside.get(at).map_or(String::new(), |l| l.text.trim().to_string());
        list.push(Card { title: text(0), shop: text(1), button: (*button).clone() });
    }
    list
}

/// Judul lengkap di halaman "Ubah nama produk": paling banyak dua baris di kanan fotonya, di atas kolom nama.
pub fn heading(lines: &[Line], name: &Node, wide: i32) -> String {
    let mut inside: Vec<&Line> = lines.iter().filter(|l| l.rect[0] >= wide * 33 / 100 && l.rect[1] > name.rect[1] * 34 / 100 && l.rect[3] < name.rect[1] * 48 / 100).collect();
    inside.sort_by_key(|l| l.rect[1]);
    inside.iter().map(|l| l.text.trim()).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const COSI: &str = "COSI COZY Celana Yoga Legging Highwaist Training Wanita Celana Olahraga Wanita";
    const KKTOP: &str = "KKTOP Kulot Wanita Lycra® High Waist Oversize Lentur Adem Celana Olahraga Senam Hangout X006";
    const SPORTS: &str = "SPORTS CULLOTES Celana Kulot Olahraga Yoga Workout Gym Celana panjang Olahraga Wanita";
    const REYTORRM: &str = "Reytorrm Skort Rok Wanita Olahraga Pendek - Rok Tenis";

    fn is(title: &str, found: &str) -> Match {
        Wanted::new(title).grade(found, "").is
    }

    #[test]
    fn same_brand_and_kind_is_the_product() {
        for (title, found) in [
            (COSI, "COSI COZY Legging Yoga Wanit..."),
            (COSI, "COSI COZY Celana Yoga Legging High..."),
            (COSI, "[Warna Baru Hadir] COSI COZY Legging sport olahraga Wanita Pinggan..."),
            (KKTOP, "KKTOP Celana Kulot Olahraga Wa..."),
            (SPORTS, "Sports Cullotes Celana Kulot Ol..."),
            (KKTOP, "KKTOP Celana KUIot Panjang Jum"),
            (REYTORRM, "Reytorrm Skort Rok Wanita Olah"),
            ("Isla Liora Skort - Skort Korean Look - Rok Celana", "Isla Liora Skort - Skort Korea"),
            ("Beatrice Lexi Skirt", "Beatrice Clothing Lexi A-Line Skirt"),
            ("Rok Celana Wanita Murah", "ROK CELANA WANITA"),
        ] {
            assert_eq!(is(title, found), Match::Same, "{found}");
        }
    }

    #[test]
    fn other_brands_of_the_same_kind_can_stand_in() {
        for (title, found) in [
            (COSI, "KKTOP Legging Celana Olahraga"),
            (KKTOP, "Celana Kulot Wanita Premium"),
            ("Isla Liora Skort", "Isla Zora Skort - Skort Korean"),
            ("Beatrice Lexi Skirt", "Beatrice Clothing Viona Skirt M"),
        ] {
            assert_eq!(is(title, found), Match::Alike, "{found}");
        }
    }

    #[test]
    fn another_kind_is_never_chosen() {
        for (title, found) in [
            (COSI, "COSI COZY Rok Plisket Skort Ol"),
            (COSI, "COSI ACTIVE Rok Olahraga Wanit"),
            (KKTOP, "KKTOP Legging Celana Olahraga"),
            (KKTOP, "Reytorrm Skort Rok Wanita Olah"),
            (REYTORRM, "Reytorrm Legging"),
            (COSI, "COSI COZY Celana Flare"),
            (REYTORRM, ""),
            ("Terpal Kolam Bulat A12", "Panci Masak Anti Lengket"),
        ] {
            assert_eq!(is(title, found), Match::Different, "{found}");
        }
    }

    #[test]
    fn a_cut_title_waits_for_the_full_one() {
        assert_eq!(is(COSI, "【Warna Baru Hadir】COSI COZY Le"), Match::Unsure);
        assert_eq!(is(COSI, "[Warna Baru Hadid COSI COZY..."), Match::Unsure);
    }

    #[test]
    fn the_brand_shop_comes_before_resellers() {
        let want = Wanted::new(COSI);
        let score = |title: &str, shop: &str| want.grade(title, shop).score;
        assert!(score("COSI COZY Legging Yoga Wanit...", "cosicozy.id Stok 1,7 rb") > score("COSI COZY Celana Yoga Legging High...", "NURIL ANWARI."));
        assert!(score("COSI COZY Celana Yoga Legging High...", "") > score("KKTOP Legging Celana Olahraga ...", "KKTOP"));
    }

    #[test]
    fn searches_widen_step_by_step() {
        assert_eq!(Wanted::new(COSI).queries(), ["cosi cozy legging", "celana yoga legging highwaist", "legging"]);
        assert_eq!(Wanted::new(KKTOP).queries()[0], "kktop kulot");
        assert_eq!(Wanted::new(SPORTS).queries(), ["cullotes"]);
        assert!(Wanted::new("Terpal").queries().is_empty());
    }

    /// Ukuran dari hasil pencarian TikTok 47.0.3 di layar 1080 piksel.
    #[test]
    fn titles_belong_to_the_button_below_them() {
        let line = |text: &str, rect| Line { text: text.into(), rect };
        let button = |top: i32| Node { desc: "button_add_product".into(), rect: [728, top, 1036, top + 88], ..Default::default() };
        let lines = [
            line("Showcase Anda", [44, 278, 352, 316]),
            line("COSI COZY Rok Plisket Skort Ola...", [470, 384, 1022, 416]),
            line("Mall", [384, 386, 448, 412]),
            line("cosicozy.id Stok 1,8 rb", [374, 440, 750, 470]),
            line("Tambah", [807, 595, 956, 627]),
            line("Selengkapnya v", [384, 1454, 694, 1490]),
            line("CELANA YOGA HIGH", [57, 1770, 161, 1784]),
            line("COSI COZY Legging...", [480, 1700, 1026, 1734]),
            line("cosicozy.id Stok 4,3 rb", [374, 1754, 756, 1784]),
        ];
        let (first, second) = (button(566), button(1880));
        let found = cards(&[&first, &second], &lines, 1080);
        assert_eq!((found[0].title.as_str(), found[0].shop.as_str()), ("COSI COZY Rok Plisket Skort Ola...", "cosicozy.id Stok 1,8 rb"));
        assert_eq!(found[1].title, "COSI COZY Legging...");
        let name = Node { rect: [44, 954, 1011, 1003], ..Default::default() };
        let page = [line("Ubah nama produk", [333, 146, 747, 184]), line("COSI COZY", [376, 350, 1020, 384]), line("Legging sport", [376, 398, 1030, 432]), line("cosicozy.id Stok:4322", [374, 448, 766, 478])];
        assert_eq!(heading(&page, &name, 1080), "COSI COZY Legging sport");
    }
}
