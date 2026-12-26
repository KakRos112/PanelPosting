//! Impor cookies Facebook. Isinya tidak pernah dicatat atau disimpan panel; hanya masuk ke Chrome akun itu.

use crate::cdp::Cdp;
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

fn ours(domain: &str) -> bool {
    let domain = domain.trim_start_matches('.').to_lowercase();
    domain == "facebook.com" || domain.ends_with(".facebook.com")
}

fn later() -> f64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    now + 90.0 * 86400.0
}

/// Menerima JSON (Cookie-Editor, EditThisCookie, Playwright), cookies.txt, atau "nama=nilai; nama=nilai".
pub fn parse(text: &str) -> Result<Vec<Value>, String> {
    let text = text.trim();
    let list = if text.starts_with(['[', '{']) {
        let data: Value = serde_json::from_str(text).map_err(|_| "JSON cookies tidak lengkap atau rusak.")?;
        let items = data.as_array().or_else(|| data["cookies"].as_array()).ok_or("Daftar cookies tidak ditemukan di JSON.")?;
        items.iter().filter_map(from_json).collect()
    } else if text.contains('\t') {
        text.lines().filter_map(from_line).collect()
    } else {
        text.split(';')
            .filter_map(|pair| pair.trim().split_once('='))
            .map(|(name, value)| cookie(name, value, ".facebook.com", "/", true, name == "xs" || name == "fr" || name == "datr" || name == "sb", None))
            .collect::<Vec<_>>()
    };
    for need in ["c_user", "xs"] {
        if !list.iter().any(|c| c["name"] == need && c["value"] != "") {
            return Err(format!("Cookie {need} dari facebook.com tidak ada. Ekspor lewat ekstensi cookie saat membuka facebook.com."));
        }
    }
    Ok(list)
}

fn cookie(name: &str, value: &str, domain: &str, path: &str, secure: bool, http_only: bool, expires: Option<f64>) -> Value {
    // Tanpa tanggal kedaluwarsa, login hilang setiap Chrome ditutup.
    let expires = expires.filter(|e| *e > 0.0).unwrap_or_else(later);
    json!({ "name": name.trim(), "value": value, "domain": domain, "path": path, "secure": secure, "httpOnly": http_only, "expires": expires })
}

fn from_json(item: &Value) -> Option<Value> {
    let domain = item["domain"].as_str()?;
    if !ours(domain) {
        return None;
    }
    let expires = item["expirationDate"].as_f64().or_else(|| item["expires"].as_f64());
    let secure = item["secure"].as_bool().unwrap_or(true);
    let mut out = cookie(
        item["name"].as_str()?,
        item["value"].as_str()?,
        domain,
        item["path"].as_str().unwrap_or("/"),
        secure,
        item["httpOnly"].as_bool().unwrap_or(false),
        expires,
    );
    let same = match item["sameSite"].as_str().unwrap_or("").to_lowercase().as_str() {
        "no_restriction" | "none" if secure => Some("None"),
        "lax" => Some("Lax"),
        "strict" => Some("Strict"),
        _ => None,
    };
    if let Some(same) = same {
        out["sameSite"] = json!(same);
    }
    Some(out)
}

fn from_line(line: &str) -> Option<Value> {
    let (line, http_only) = match line.strip_prefix("#HttpOnly_") {
        Some(rest) => (rest, true),
        None => (line, false),
    };
    let part: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
    if line.starts_with('#') || part.len() < 7 || !ours(part[0]) {
        return None;
    }
    Some(cookie(part[5], part[6], part[0], part[2], part[3].eq_ignore_ascii_case("true"), http_only, part[4].parse().ok()))
}

fn stored(browser: &mut Cdp) -> Result<Vec<Value>, String> {
    let all = browser.call("Storage.getCookies", json!({}))?;
    Ok(all["cookies"].as_array().into_iter().flatten().filter(|c| ours(c["domain"].as_str().unwrap_or(""))).cloned().collect())
}

/// ID akun Facebook yang sedang masuk menurut cookies, atau None.
pub fn user(browser: &mut Cdp) -> Result<Option<String>, String> {
    let list = stored(browser)?;
    let value = |name: &str| list.iter().find(|c| c["name"] == name).and_then(|c| c["value"].as_str()).filter(|v| !v.is_empty());
    Ok(value("xs").and(value("c_user")).map(String::from))
}

/// Ganti cookies Facebook lama dengan yang baru.
pub fn replace(page: &mut Cdp, browser: &mut Cdp, list: &[Value]) -> Result<(), String> {
    for old in stored(browser)? {
        page.call("Network.deleteCookies", json!({ "name": old["name"], "domain": old["domain"], "path": old["path"] }))?;
    }
    browser.call("Storage.setCookies", json!({ "cookies": list })).map(|_| ()).map_err(|_| "Chrome menolak cookies ini. Ekspor ulang lalu coba lagi.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_format() {
        let json = r#"[{"domain":".facebook.com","name":"c_user","value":"1","expirationDate":1900000000,"sameSite":"no_restriction","secure":true},
            {"domain":".facebook.com","name":"xs","value":"a%3Ab","httpOnly":true},{"domain":".jahatfacebook.com","name":"x","value":"y"}]"#;
        let list = parse(json).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!((&list[0]["sameSite"], &list[1]["httpOnly"]), (&json!("None"), &json!(true)));
        assert!(list[1]["expires"].as_f64().unwrap() > 0.0);
        assert_eq!(parse(&format!("{{\"cookies\":{json}}}")).unwrap().len(), 2);
        let text = "# Netscape\n.facebook.com\tTRUE\t/\tTRUE\t1900000000\tc_user\t1\n#HttpOnly_.facebook.com\tTRUE\t/\tTRUE\t1900000000\txs\tz\n";
        assert_eq!(parse(text).unwrap()[1]["httpOnly"], true);
        assert_eq!(parse("c_user=1; xs=a=b").unwrap()[1]["value"], "a=b");
    }

    #[test]
    fn refuses_incomplete_login_without_echoing_it() {
        let error = parse(r#"[{"domain":".facebook.com","name":"c_user","value":"rahasia"}]"#).unwrap_err();
        assert!(error.contains("xs") && !error.contains("rahasia"));
        assert!(parse("[{").is_err());
    }
}
