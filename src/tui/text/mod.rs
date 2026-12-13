//! Turkce metin yardimcilari (saf fonksiyonlar, tablo testli) + ekran metin modulleri.
//!
//! Alt moduller: `accounts_text`, `job_text`, `plan_text`, `journal_text`, `help_texts`,
//! `rule_text`.

pub mod accounts_text;
pub mod help_texts;
pub mod job_text;
pub mod journal_text;
pub mod plan_text;
pub mod rule_text;

use crate::engine::{ItemKind, PlanItem};

/// Ilk satir (bos metinde "").
pub fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or("")
}

/// Karakter sayisina gore kisaltir (sonuna `…`).
pub fn truncate(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}

/// Soldan kisaltir: `…/runs/2026…-is` (yollar: sonu onemli). `max` karakter.
pub fn trunc_left(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let tail: String = s.chars().skip(n - (max - 1)).collect();
    format!("…{tail}")
}

/// Sagdan bosluk doldurup `w` genislige getirir (uzunsa `…` ile kisaltir).
pub fn pad(s: &str, w: usize) -> String {
    let t = truncate(s, w);
    let n = t.chars().count();
    format!("{t}{}", " ".repeat(w.saturating_sub(n)))
}

/// Turkce tamlayan (ilgi) eki: `1'in`, `2'nin`, `3'ün`, `6'nın`, `9'un`, `40'ın`.
/// `ek_i`'nin unlusunden turetilir (`'si` → `'nin`, `'i` → `'in`).
pub fn ek_in(n: u64) -> String {
    let e = ek_i(n);
    match e.strip_prefix("'s") {
        Some(v) => format!("'n{v}n"),
        None => format!("{e}n"),
    }
}

/// Turkce belirtme/iyelik eki: sayinin son okunusuna gore `'i/'ı/'u/'ü/'si/'sı/'su/'sü`.
/// Ornek: 1'i, 2'si, 3'ü, 6'sı, 9'u, 10'u, 40'ı, 100'ü, 1000'i, 0'ı.
pub fn ek_i(n: u64) -> &'static str {
    if n == 0 {
        return "'ı"; // sıfır
    }
    let d = n % 10;
    if d != 0 {
        return match d {
            1 => "'i",  // bir
            2 => "'si", // iki
            3 => "'ü",  // üç
            4 => "'ü",  // dört
            5 => "'i",  // beş
            6 => "'sı", // altı
            7 => "'si", // yedi
            8 => "'i",  // sekiz
            _ => "'u",  // dokuz
        };
    }
    let t = (n / 10) % 10;
    if t != 0 {
        return match t {
            1 => "'u",  // on
            2 => "'si", // yirmi
            3 => "'u",  // otuz
            4 => "'ı",  // kırk
            5 => "'si", // elli
            6 => "'ı",  // altmış
            7 => "'i",  // yetmiş
            8 => "'i",  // seksen
            _ => "'ı",  // doksan
        };
    }
    if !(n / 100).is_multiple_of(10) {
        return "'ü"; // yüz
    }
    if !(n / 1000).is_multiple_of(1000) {
        return "'i"; // bin
    }
    if !(n / 1_000_000).is_multiple_of(1000) {
        return "'u"; // milyon
    }
    "'ı" // milyar
}

/// `n` + ek: `with_ek_i(3)` = `3'ü`.
pub fn with_ek_i(n: u64) -> String {
    format!("{n}{}", ek_i(n))
}

/// Yerel saatle kisa zaman: `bugün 17:38`, `dün 09:12`, diger gunler `10.12 09:12`.
pub fn fmt_time_tr(t: &chrono::DateTime<chrono::Utc>) -> String {
    fmt_time_tr_at(t, &chrono::Utc::now())
}

/// `fmt_time_tr`'nin test edilebilir hali (`now` verilir).
pub fn fmt_time_tr_at(
    t: &chrono::DateTime<chrono::Utc>,
    now: &chrono::DateTime<chrono::Utc>,
) -> String {
    let lt = t.with_timezone(&chrono::Local);
    let ln = now.with_timezone(&chrono::Local);
    let (d, today) = (lt.date_naive(), ln.date_naive());
    if d == today {
        format!("bugün {}", lt.format("%H:%M"))
    } else if today.pred_opt() == Some(d) {
        format!("dün {}", lt.format("%H:%M"))
    } else {
        lt.format("%d.%m %H:%M").to_string()
    }
}

/// Uzun zaman: `11.12.2026 17:38:18` (yerel).
pub fn fmt_datetime_tr(t: &chrono::DateTime<chrono::Utc>) -> String {
    t.with_timezone(&chrono::Local)
        .format("%d.%m.%Y %H:%M:%S")
        .to_string()
}

/// Karsilastirma icin Turkce katlama: ı/İ→i, ş→s, ğ→g, ü→u, ö→o, ç→c, kucuk harf,
/// bas/son bosluk ve sondaki nokta atilir (`maıl.example.net.` ~ `mail.example.net`).
pub fn fold_tr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.trim().chars() {
        let m = match c {
            'ı' | 'İ' | 'I' => 'i',
            'ş' | 'Ş' => 's',
            'ğ' | 'Ğ' => 'g',
            'ü' | 'Ü' => 'u',
            'ö' | 'Ö' => 'o',
            'ç' | 'Ç' => 'c',
            c => c,
        };
        out.extend(m.to_lowercase());
    }
    out.trim_end_matches('.').to_string()
}

/// Karakter bazli Levenshtein uzakligi (el yazimi; yeni bagimlilik yok).
pub fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Hata metinlerinde olasi sirlari gizler: `Bearer <x>`, `X-Auth-Key: <x>` ve 32+ karakterlik
/// `[A-Za-z0-9_-]` dizileri `***` olur. (W-HATA "Teknik ayrıntı" gosterilmeden once.)
pub fn mask_secrets(s: &str) -> String {
    use std::sync::OnceLock;
    static RES: OnceLock<[regex::Regex; 3]> = OnceLock::new();
    let res = RES.get_or_init(|| {
        [
            regex::Regex::new(r"(?i)(bearer\s+)\S+").expect("regex"),
            regex::Regex::new(r"(?i)(x-auth-key:\s*)\S+").expect("regex"),
            regex::Regex::new(r"[A-Za-z0-9_\-]{32,}").expect("regex"),
        ]
    });
    let s = res[0].replace_all(s, "${1}***");
    let s = res[1].replace_all(&s, "${1}***");
    res[2].replace_all(&s, "***").into_owned()
}

/// Plan kalemi turunun ekrandaki adi (simgesiz): `Eklenecek`, `Güncellenecek`, `SİLİNECEK`...
pub fn kind_label_tr(k: ItemKind) -> &'static str {
    match k {
        ItemKind::Create => "Eklenecek",
        ItemKind::Update => "Güncellenecek",
        ItemKind::Delete => "SİLİNECEK",
        ItemKind::NoChange => "Zaten doğru",
        ItemKind::Skip => "Atlandı",
        ItemKind::Conflict => "Çakışma",
        ItemKind::Error => "Hata",
    }
}

/// Plan kalemi turunun simgesi (renk tek bilgi tasiyici olmasin diye her zaman yazilir).
pub fn kind_glyph(k: ItemKind, ascii: bool) -> &'static str {
    match k {
        ItemKind::Create => "+",
        ItemKind::Update => "~",
        ItemKind::Delete => "-",
        ItemKind::NoChange => "=",
        ItemKind::Skip => {
            if ascii {
                "."
            } else {
                "·"
            }
        }
        ItemKind::Conflict => "!",
        ItemKind::Error => {
            if ascii {
                "X"
            } else {
                "✗"
            }
        }
    }
}

/// Isimden zone son ekini kaldirir (`_dmarc.ornek.com` -> `_dmarc`, apex -> `@`).
pub fn short_name(name: &str, zone: &str) -> String {
    let n = name.trim_end_matches('.');
    if n.eq_ignore_ascii_case(zone) {
        "@".into()
    } else if let Some(p) = n.strip_suffix(&format!(".{zone}")) {
        p.to_string()
    } else {
        n.to_string()
    }
}

/// `TXT _dmarc` (after > before; zone seviyesi kalemlerde bos).
pub fn item_record(it: &PlanItem) -> String {
    let (t, n) = if let Some(a) = &it.after {
        (a.record_type.as_str(), a.name.as_str())
    } else if let Some(b) = &it.before {
        (b.record_type.as_str(), b.name.as_str())
    } else {
        return String::new();
    };
    format!("{t} {}", short_name(n, &it.zone_name))
}

/// Kelime kaydirmali satir sayisi tahmini (kaydirma siniri icin).
pub fn wrapped_line_count(text: &str, width: usize) -> usize {
    let width = width.max(1);
    text.lines()
        .map(|l| {
            let mut lines = 1;
            let mut col = 0usize;
            for (i, w) in l.split(' ').enumerate() {
                let n = w.chars().count();
                // Bastaki bosluklar da yer kaplar: ilk kelime disinda her kelime +1 bosluk.
                let need = if i == 0 { n } else { col + 1 + n };
                if need <= width {
                    col = need;
                } else {
                    lines += 1 + n.saturating_sub(1) / width;
                    col = n % width;
                }
            }
            lines
        })
        .sum()
}

/// Metni `width` sutuna kelime bazli sarar (cok uzun kelimeler bolunur). Satir basindaki
/// girinti (bosluklar) korunur ve devam satirlarina da uygulanir (JSON, madde listeleri).
pub fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = vec![];
    for l in text.lines() {
        let lead = l.chars().take_while(|c| *c == ' ').count().min(width / 2);
        let indent = " ".repeat(lead);
        let body: String = l.chars().skip(lead).collect();
        let avail = width - lead;
        let mut cur = String::new();
        let mut col = 0usize;
        for w in body.split(' ') {
            let mut word: Vec<char> = w.chars().collect();
            let need = if col == 0 {
                word.len()
            } else {
                col + 1 + word.len()
            };
            if need <= avail {
                if col > 0 {
                    cur.push(' ');
                }
                cur.extend(word.iter());
                col = need;
                continue;
            }
            if col > 0 {
                out.push(format!("{indent}{}", std::mem::take(&mut cur)));
            }
            while word.len() > avail {
                let rest = word.split_off(avail);
                out.push(format!("{indent}{}", word.iter().collect::<String>()));
                word = rest;
            }
            cur = word.iter().collect();
            col = word.len();
        }
        out.push(format!("{indent}{cur}"));
    }
    out
}

/// Düzenli ifade (regex) hatasının Türkçe nedeni. `regex` kütüphanesinin metni çok satırlıdır
/// ("regex parse error:" başlığı + desen + `error: <neden>`); asıl neden son satırdadır.
pub fn regex_error_tr(e: &regex::Error) -> String {
    let full = e.to_string();
    let why = full
        .lines()
        .rev()
        .find_map(|l| l.trim().strip_prefix("error: "))
        .unwrap_or_else(|| first_line(&full))
        .trim()
        .to_string();
    let l = why.to_lowercase();
    let tr = if l.contains("unclosed group") {
        "parantez kapanmamış: '(' için ')' eksik"
    } else if l.contains("unopened group") {
        "')' için açılan '(' yok"
    } else if l.contains("unclosed character class") {
        "köşeli parantez kapanmamış: '[' için ']' eksik"
    } else if l.contains("incomplete escape") {
        "sonda tek başına '\\' var"
    } else if l.contains("unrecognized escape") {
        "tanınmayan kaçış dizisi ('\\' ile başlayan)"
    } else if l.contains("repetition operator missing expression") {
        "'*', '+' ya da '?' işaretinin önünde bir şey yok"
    } else if l.contains("invalid character class range") || l.contains("invalid range") {
        "köşeli parantez içinde geçersiz aralık (ör. z-a)"
    } else if l.contains("counted repetition") || l.contains("decimal") {
        "'{ }' tekrar sayısı hatalı"
    } else if l.contains("size limit") {
        "ifade çok büyük"
    } else {
        return format!("çözümlenemedi ({why})");
    };
    tr.to_string()
}

/// Motordan/Cloudflare istemcisinden gelen ASCII Turkce ve ic terimli metinleri ekranda
/// duzgun Turkceye cevirir ("profil" → "hesap", "hatasi" → "hatası" ...). Anlam degismez.
pub fn engine_text_tr(s: &str) -> String {
    const MAP: &[(&str, &str)] = &[
        ("Cloudflare API hatasi", "Cloudflare API hatası"),
        ("HTTP hatasi", "HTTP hatası"),
        ("yanit cozumlenemedi", "yanıt çözümlenemedi"),
        ("profili için", "hesabı için"),
        ("profili icin", "hesabı için"),
        ("' profili", "' hesabı"),
        ("profil bulunamadi", "hesap bulunamadı"),
        ("profil bulunamadı", "hesap bulunamadı"),
    ];
    let mut out = s.to_string();
    for (a, b) in MAP {
        if out.contains(a) {
            out = out.replace(a, b);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn genitive_suffix() {
        let got: Vec<String> = [1u64, 2, 3, 4, 6, 9, 10, 40, 100]
            .iter()
            .map(|n| format!("{n}{}", ek_in(*n)))
            .collect();
        assert_eq!(
            got,
            ["1'in", "2'nin", "3'ün", "4'ün", "6'nın", "9'un", "10'un", "40'ın", "100'ün"]
        );
    }

    use super::*;

    #[test]
    fn ek_i_table() {
        let cases: &[(u64, &str)] = &[
            (0, "0'ı"),
            (1, "1'i"),
            (2, "2'si"),
            (3, "3'ü"),
            (4, "4'ü"),
            (5, "5'i"),
            (6, "6'sı"),
            (7, "7'si"),
            (8, "8'i"),
            (9, "9'u"),
            (10, "10'u"),
            (20, "20'si"),
            (30, "30'u"),
            (40, "40'ı"),
            (50, "50'si"),
            (60, "60'ı"),
            (70, "70'i"),
            (80, "80'i"),
            (90, "90'ı"),
            (100, "100'ü"),
            (1000, "1000'i"),
            (66, "66'sı"),
            (2000000, "2000000'u"),
            (3000000000, "3000000000'ı"),
        ];
        for (n, want) in cases {
            assert_eq!(&with_ek_i(*n), want, "n={n}");
        }
    }

    #[test]
    fn mask_secrets_hides_tokens() {
        let tok = "abcdefghijklmnopqrstuvwxyz0123456789ABCD";
        let s = format!("Authorization: Bearer {tok} | X-Auth-Key: k3y | id={tok}");
        let m = mask_secrets(&s);
        assert!(!m.contains(tok), "{m}");
        assert!(!m.contains("k3y"), "{m}");
        assert!(m.contains("Bearer ***"), "{m}");
        assert_eq!(mask_secrets("HTTP 403: yetkisiz"), "HTTP 403: yetkisiz");
    }

    #[test]
    fn fold_and_levenshtein() {
        assert_eq!(fold_tr("MAIL.example.net."), "mail.example.net");
        assert_eq!(fold_tr("maıl.example.net"), "mail.example.net");
        assert_eq!(fold_tr(" Çağrı Şükrü Öz "), "cagri sukru oz");
        assert_eq!(levenshtein("kitten", "sitting"), 3);
        assert_eq!(levenshtein("", "abc"), 3);
        assert_eq!(levenshtein("şğ", "şg"), 1);
    }

    #[test]
    fn small_helpers() {
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("şğ", 4), "şğ");
        assert_eq!(pad("ab", 4), "ab  ");
        assert_eq!(short_name("_dmarc.ornek.com.", "ornek.com"), "_dmarc");
        assert_eq!(short_name("ornek.com", "ornek.com"), "@");
        assert_eq!(kind_label_tr(ItemKind::Delete), "SİLİNECEK");
        assert_eq!(kind_glyph(ItemKind::Update, false), "~");
        assert_eq!(first_line("a\nb"), "a");
        assert_eq!(wrap_text("aaa bbb ccc", 7), vec!["aaa bbb", "ccc"]);
        assert_eq!(wrap_text("abcdefghij", 4), vec!["abcd", "efgh", "ij"]);
        let bad = |p: &str| regex::Regex::new(p).unwrap_err();
        let e = bad(&format!("{}posta|mail", '('));
        assert_eq!(
            regex_error_tr(&e),
            "parantez kapanmamış: '(' için ')' eksik"
        );
        let e = bad(&format!("mail{}.example", '['));
        assert!(
            regex_error_tr(&e).starts_with("köşeli parantez"),
            "{}",
            regex_error_tr(&e)
        );
        // Girinti korunur (JSON penceresi): devam satirlari da ayni girintiyle.
        assert_eq!(
            wrap_text("{\n  \"a\": {\n    \"b\": 1\n  },", 70),
            vec!["{", "  \"a\": {", "    \"b\": 1", "  },"]
        );
        assert_eq!(wrap_text("  aa bb cc", 7), vec!["  aa bb", "  cc"]);
        assert_eq!(
            engine_text_tr("✗ Liste alınamadı: Cloudflare API hatasi (HTTP 404)"),
            "✗ Liste alınamadı: Cloudflare API hatası (HTTP 404)"
        );
        assert_eq!(
            engine_text_tr("'x' profili için Cloudflare kimlik bilgisi bulunamadı"),
            "'x' hesabı için Cloudflare kimlik bilgisi bulunamadı"
        );
        let now = chrono::Utc::now();
        assert!(fmt_time_tr_at(&now, &now).starts_with("bugün "));
        let dun = now - chrono::Duration::days(1);
        assert!(fmt_time_tr_at(&dun, &now).starts_with("dün "));
    }

    #[test]
    fn wrapped_line_count_counts_indent() {
        assert_eq!(wrapped_line_count("  abc", 4), 2);
        assert_eq!(wrapped_line_count("ab cd", 5), 1);
        assert_eq!(wrapped_line_count("a\n\nb", 10), 3);
    }
}
