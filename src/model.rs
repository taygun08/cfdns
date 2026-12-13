//! Cloudflare veri tipleri ve icerik normalizasyonu.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Account {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Zone {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub status: String,
    /// Zone'un bagli oldugu hesap (API `account` alani).
    #[serde(default)]
    pub account: Option<Account>,
}

/// Cloudflare'den okunan DNS kaydi. Bilinmeyen alanlar `extra` icinde korunur
/// (rollback sirasinda kaydi aynen geri olusturabilmek icin).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DnsRecord {
    pub id: String,
    #[serde(rename = "type")]
    pub record_type: String,
    pub name: String,
    pub content: String,
    #[serde(default = "default_ttl")]
    pub ttl: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxied: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn default_ttl() -> u32 {
    1
}

/// Olusturma/guncelleme icin gonderilen govde.
/// `ttl = 1` Cloudflare'de "automatic" demektir.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecordPayload {
    #[serde(rename = "type")]
    pub record_type: String,
    /// Tam nitelikli isim (FQDN, sonda nokta yok), orn. `_dmarc.example.com`.
    pub name: String,
    pub content: String,
    pub ttl: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxied: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}

impl RecordPayload {
    /// Mevcut bir kaydin birebir kopyasini payload olarak dondurur (rollback icin).
    pub fn from_record(r: &DnsRecord) -> Self {
        RecordPayload {
            record_type: r.record_type.clone(),
            name: r.name.clone(),
            content: r.content.clone(),
            ttl: r.ttl,
            proxied: r.proxied,
            priority: r.priority,
            comment: r.comment.clone(),
        }
    }
}

/// Karsilastirma icin icerik normalizasyonu.
///
/// - TXT/SPF: dis tirnaklar kaldirilir, `"a" "b"` gibi bolunmus parcalar birlestirilir,
///   bas/son bosluk kirpilir. (`v=DMARC1; p=none` ile `"v=DMARC1; p=none"` esittir.)
/// - Hostname tasiyan tipler (MX, CNAME, NS, PTR, SRV hedefi): kucuk harf + sondaki nokta silinir.
/// - Diger tipler: bas/son bosluk kirpilir.
pub fn normalize_content(record_type: &str, content: &str) -> String {
    let t = content.trim();
    match record_type.to_ascii_uppercase().as_str() {
        "TXT" | "SPF" => join_txt_strings(t),
        "MX" | "CNAME" | "NS" | "PTR" => t.trim_end_matches('.').to_ascii_lowercase(),
        _ => t.to_string(),
    }
}

/// `"abc" "def"` -> `abcdef`; tirnaksiz icerigi oldugu gibi (trim) dondurur.
/// Tirnak icindeki `\"` kacislarini cozer.
pub fn join_txt_strings(s: &str) -> String {
    let s = s.trim();
    if !s.starts_with('"') {
        return s.to_string();
    }
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    let mut in_q = false;
    while let Some(c) = chars.next() {
        match (in_q, c) {
            (false, '"') => in_q = true,
            (true, '"') => in_q = false,
            (true, '\\') => {
                if let Some(n) = chars.next() {
                    out.push(n);
                }
            }
            (true, c) => out.push(c),
            (false, _) => {} // parcalar arasi bosluk
        }
    }
    out
}

/// TXT icerigini Cloudflare'in onerdigi tirnakli bicime getirir.
/// Zaten tirnakliysa dokunmaz. 255 karakterden uzunsa `"..." "..."` parcalarina boler.
pub fn quote_txt(s: &str) -> String {
    let s = s.trim();
    if s.starts_with('"') {
        return s.to_string();
    }
    quote_txt_literal(s)
}

/// Degeri HER ZAMAN tek literal metin sayip tirnaklar (bastaki `"` da veridir).
pub fn quote_txt_literal(s: &str) -> String {
    let s = s.trim();
    split_utf8_chunks(s, 255)
        .into_iter()
        .map(|c| format!("\"{}\"", c.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect::<Vec<_>>()
        .join(" ")
}

/// En fazla `max` baytlik parcalara boler; cok baytli karakterler bolunmez.
fn split_utf8_chunks(s: &str, max: usize) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut end = 0;
    for (i, c) in s.char_indices() {
        let next = i + c.len_utf8();
        if next - start > max && end > start {
            out.push(&s[start..end]);
            start = end;
        }
        end = next;
    }
    if end > start || out.is_empty() {
        out.push(&s[start..end]);
    }
    out
}

/// Isim karsilastirmasi: kucuk harf, sondaki nokta yok.
pub fn normalize_name(name: &str) -> String {
    name.trim().trim_end_matches('.').to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn txt_quotes_are_equivalent() {
        let a = normalize_content("TXT", "v=DMARC1; p=none");
        let b = normalize_content("TXT", "\"v=DMARC1; p=none\"");
        assert_eq!(a, b);
        assert_eq!(normalize_content("TXT", "\"v=DM\" \"ARC1\""), "v=DMARC1");
    }

    #[test]
    fn mx_normalized() {
        assert_eq!(
            normalize_content("MX", "Mail.Example.NET."),
            "mail.example.net"
        );
    }

    #[test]
    fn quote_roundtrip() {
        let s = "v=DMARC1; p=none; sp=none; adkim=r; aspf=r";
        assert_eq!(join_txt_strings(&quote_txt(s)), s);
        let long = "x".repeat(600);
        assert_eq!(join_txt_strings(&quote_txt(&long)), long);
    }

    #[test]
    fn quote_keeps_multibyte_chars_intact() {
        // 'ş' 254. ve 255. baytlara denk gelir: bolunmemeli.
        let s = format!("{}ş{}", "a".repeat(254), "b".repeat(10));
        let q = quote_txt(&s);
        assert!(!q.contains('\u{FFFD}'), "{q}");
        assert_eq!(join_txt_strings(&q), s);
        assert_eq!(normalize_content("TXT", &q), normalize_content("TXT", &s));
        for part in split_utf8_chunks(&s, 255) {
            assert!(part.len() <= 255);
        }
        let tr = "çğıöşü".repeat(100);
        assert_eq!(join_txt_strings(&quote_txt(&tr)), tr);
        assert_eq!(quote_txt(""), "\"\"");
    }
}
