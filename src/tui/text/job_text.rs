//! İş cümleleri ve `validate()` iletilerinin Türkçeleştirilmesi. Spesifikasyon
//! §4.5 (`zones_sentence_tr`, `describe_condition_tr`, `describe_action_tr`, `job_sentence_tr`)
//! ve §4.6 (`validation_tr`). Saf fonksiyonlar, tablo testli.

use std::sync::OnceLock;

use regex::Regex;

use crate::job::{
    Action, Condition, Job, MatchExpr, MatchMode, OnDuplicates, OnMissing, Quantifier, ZoneSelector,
};

/// `*` → `tüm alan adları`; liste → `x, y ve z`; exclude → `…, a hariç`; active_only → ` (yalnızca etkin olanlar)`.
pub fn zones_sentence_tr(z: &ZoneSelector) -> String {
    let inc = if z.include.is_empty() || z.include.iter().any(|g| g == "*") {
        "tüm alan adları".to_string()
    } else {
        join_ve(&z.include)
    };
    let mut s = inc;
    if !z.exclude.is_empty() {
        s.push_str(&format!(", {} hariç", join_ve(&z.exclude)));
    }
    if z.active_only {
        s.push_str(" (yalnızca etkin olanlar)");
    }
    s
}

/// `a, b ve c`
pub fn join_ve(v: &[String]) -> String {
    match v.len() {
        0 => String::new(),
        1 => v[0].clone(),
        n => format!("{} ve {}", v[..n - 1].join(", "), v[n - 1]),
    }
}

/// İlk harfi büyütür (Türkçe i → İ). Alan adıyla başlayan metne dokunmaz
/// (`alpha.com.tr …` → `Alpha.com.tr` olmasın).
pub fn capitalize_tr(s: &str) -> String {
    if s.split_whitespace().next().is_some_and(|w| w.contains('.')) {
        return s.to_string();
    }
    let mut c = s.chars();
    match c.next() {
        None => String::new(),
        Some('i') => format!("İ{}", c.as_str()),
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
    }
}

fn type_up(t: &str) -> String {
    t.trim().to_ascii_uppercase()
}

fn is_apex(name: &str) -> bool {
    let n = name.trim();
    n.is_empty() || n == "@"
}

/// Koşulun ad ifadesi (`kayıtlarından` öncesi): `Alan adının kendi (@)` / `www.<alan adı> adındaki`.
fn cond_name_phrase(name: &str) -> String {
    if is_apex(name) {
        "Alan adının kendi (@)".into()
    } else {
        format!("{}.<alan adı> adındaki", name.trim())
    }
}

/// Koşulun "bulunma" ad ifadesi (`any` kipi): `Alan adının kendisinde (@)` / `www.<alan adı> adında`.
fn cond_place_phrase(name: &str) -> String {
    if is_apex(name) {
        "Alan adının kendisinde (@)".into()
    } else {
        format!("{}.<alan adı> adında", name.trim())
    }
}

fn quant_word(q: Quantifier) -> &'static str {
    match q {
        Quantifier::Any => "en az biri",
        Quantifier::All => "hepsi",
        Quantifier::None => "hiçbiri",
    }
}

fn case_note(m: &MatchExpr) -> &'static str {
    if m.case_sensitive && m.mode != MatchMode::Any {
        " (büyük/küçük harf duyarlı)"
    } else {
        ""
    }
}

/// Eşleşme yüklemi (cümle sonu): `tam olarak "x" olmalı` / `"x" ile başlamalı` ...
/// `neg`: olumsuz (`olmamalı`, `başlamamalı`, ...).
fn match_predicate(m: &MatchExpr, neg: bool) -> String {
    let v = &m.value;
    match (m.mode, neg) {
        (MatchMode::Exact, false) => format!("tam olarak \"{v}\" olmalı"),
        (MatchMode::Exact, true) => format!("tam olarak \"{v}\" olmamalı"),
        (MatchMode::Prefix, false) => format!("\"{v}\" ile başlamalı"),
        (MatchMode::Prefix, true) => format!("\"{v}\" ile başlamamalı"),
        (MatchMode::Contains, false) => format!("\"{v}\" içermeli"),
        (MatchMode::Contains, true) => format!("\"{v}\" içermemeli"),
        (MatchMode::Regex, false) => format!("/{v}/ düzenli ifadesine uymalı"),
        (MatchMode::Regex, true) => format!("/{v}/ düzenli ifadesine uymamalı"),
        (MatchMode::Any, _) => String::new(),
    }
}

/// Eşleşme sıfat-fiili (`… olan` yapısı için): `tam olarak "x" olan` / `"x" ile başlayan` ...
fn match_participle(m: &MatchExpr, neg: bool) -> String {
    let v = &m.value;
    match (m.mode, neg) {
        (MatchMode::Exact, false) => format!("tam olarak \"{v}\" olan"),
        (MatchMode::Exact, true) => format!("tam olarak \"{v}\" olmayan"),
        (MatchMode::Prefix, false) => format!("\"{v}\" ile başlayan"),
        (MatchMode::Prefix, true) => format!("\"{v}\" ile başlamayan"),
        (MatchMode::Contains, false) => format!("\"{v}\" içeren"),
        (MatchMode::Contains, true) => format!("\"{v}\" içermeyen"),
        (MatchMode::Regex, false) => format!("/{v}/ düzenli ifadesine uyan"),
        (MatchMode::Regex, true) => format!("/{v}/ düzenli ifadesine uymayan"),
        (MatchMode::Any, _) => String::new(),
    }
}

/// Koşul cümlesi (§4.5): `<ad-ifadesi> <TİP> kayıtlarından <nicelik> <mod> "<değer>" olmalı.`
pub fn describe_condition_tr(c: &Condition) -> String {
    let t = type_up(&c.record_type);
    if c.content.mode == MatchMode::Any {
        return match c.quantifier {
            Quantifier::None => format!("{} hiç {t} kaydı olmamalı.", cond_place_phrase(&c.name)),
            _ => format!("{} en az bir {t} kaydı olmalı.", cond_place_phrase(&c.name)),
        };
    }
    let neg = c.quantifier == Quantifier::None;
    format!(
        "{} {t} kayıtlarından {} {}{}.",
        cond_name_phrase(&c.name),
        quant_word(c.quantifier),
        match_predicate(&c.content, neg),
        case_note(&c.content)
    )
}

/// Kısa koşul (E1 özetleri, P1): `@ MX kayıtlarından en az biri tam olarak "x"`.
pub fn condition_short_tr(c: &Condition) -> String {
    let t = type_up(&c.record_type);
    let n = if is_apex(&c.name) {
        "@".to_string()
    } else {
        c.name.trim().to_string()
    };
    match (c.content.mode, c.quantifier) {
        (MatchMode::Any, Quantifier::None) => format!("{n} adında hiç {t} kaydı yok"),
        (MatchMode::Any, _) => format!("{n} adında en az bir {t} kaydı var"),
        (_, q) => {
            let pred = match c.content.mode {
                MatchMode::Exact => format!("tam olarak \"{}\"", c.content.value),
                MatchMode::Prefix => format!("\"{}\" ile başlıyor", c.content.value),
                MatchMode::Contains => format!("\"{}\" içeriyor", c.content.value),
                _ => format!("/{}/ ifadesine uyuyor", c.content.value),
            };
            format!(
                "{n} {t} kayıtlarından {} {pred}{}",
                quant_word(q),
                case_note(&c.content)
            )
        }
    }
}

/// `… olan` yapısında koşul (iş cümlesi için).
fn condition_clause_tr(c: &Condition) -> String {
    let t = type_up(&c.record_type);
    let n = if is_apex(&c.name) {
        "@".to_string()
    } else {
        c.name.trim().to_string()
    };
    if c.content.mode == MatchMode::Any {
        return match c.quantifier {
            Quantifier::None => format!("{n} adında hiç {t} kaydı olmayan"),
            _ => format!("{n} adında en az bir {t} kaydı olan"),
        };
    }
    let neg = c.quantifier == Quantifier::None;
    format!(
        "{n} {t} kayıtlarından {} {}{}",
        quant_word(c.quantifier),
        match_participle(&c.content, neg),
        case_note(&c.content)
    )
}

/// Değişikliğin ad ifadesi: `_dmarc` / `@` / `tüm adlardaki`.
fn action_name(name: Option<&str>) -> String {
    match name {
        None => "tüm adlardaki".into(),
        Some(n) if is_apex(n) => "@".into(),
        Some(n) => n.trim().to_string(),
    }
}

/// Seçim (select) ifadesi — tamlayan: `değeri tam olarak "x" olanların` ...
fn select_genitive(m: &MatchExpr) -> String {
    let v = &m.value;
    let s = match m.mode {
        MatchMode::Any => "tümünün".to_string(),
        MatchMode::Exact => format!("değeri tam olarak \"{v}\" olanların"),
        MatchMode::Prefix => format!("\"{v}\" ile başlayanların"),
        MatchMode::Contains => format!("\"{v}\" içerenlerin"),
        MatchMode::Regex => format!("/{v}/ düzenli ifadesine uyanların"),
    };
    format!("{s}{}", case_note(m))
}

/// Seçim ifadesi — belirtme: `değeri tam olarak "x" olanları` ...
fn select_accusative(m: &MatchExpr) -> String {
    let v = &m.value;
    let s = match m.mode {
        MatchMode::Any => "tümünü".to_string(),
        MatchMode::Exact => format!("değeri tam olarak \"{v}\" olanları"),
        MatchMode::Prefix => format!("\"{v}\" ile başlayanları"),
        MatchMode::Contains => format!("\"{v}\" içerenleri"),
        MatchMode::Regex => format!("/{v}/ düzenli ifadesine uyanları"),
    };
    format!("{s}{}", case_note(m))
}

/// Değişikliğin ana cümlesi (§4.5):
/// - upsert: `<ad> <TİP> kaydını şu değere getir (yoksa <ekle|ekleme>): <değer>`
/// - replace: `<ad|tüm adlardaki> <TİP> kayıtlarından <seçim> değerini "<yeni>" yap.`
/// - delete: `- SİL: <ad|tüm adlardaki> <TİP> kayıtlarından <seçim> sil.`
pub fn describe_action_tr(a: &Action) -> String {
    match a {
        Action::Upsert {
            record_type,
            name,
            content,
            on_missing,
            ..
        } => format!(
            "{} {} kaydını şu değere getir ({}): {content}",
            action_name(Some(name)),
            type_up(record_type),
            match on_missing {
                OnMissing::Create => "kayıt yoksa yeni eklenir",
                OnMissing::Skip => "kayıt yoksa dokunulmaz, eklenmez",
            }
        ),
        Action::Replace {
            record_type,
            name,
            select,
            content,
            ..
        } => format!(
            "{} {} kayıtlarından {} değerini \"{content}\" yap.",
            action_name(name.as_deref()),
            type_up(record_type),
            select_genitive(select)
        ),
        Action::Delete {
            record_type,
            name,
            select,
            ..
        } => format!(
            "- SİL: {} {} kayıtlarından {} sil.",
            action_name(name.as_deref()),
            type_up(record_type),
            select_accusative(select)
        ),
    }
}

/// Değişikliğin madde imleri (S4 listesi): seçim, çoğulluk, Gelişmiş değerler.
pub fn action_bullets_tr(a: &Action) -> Vec<String> {
    let mut v = vec![];
    match a {
        Action::Upsert {
            record_type,
            select,
            on_duplicates,
            ttl,
            proxied,
            priority,
            comment,
            ..
        } => {
            let t = type_up(record_type);
            let select = select.as_ref().unwrap_or(&crate::job::ANY_MATCH);
            let sel = match select.mode {
                MatchMode::Any => format!("Aynı addaki tüm {t} kayıtları bu değişikliğe dahildir."),
                MatchMode::Exact => format!(
                    "Yalnızca değeri tam olarak \"{}\" olan kayda dokunulur.",
                    select.value
                ),
                MatchMode::Prefix => {
                    format!(
                        "Yalnızca \"{}\" ile başlayan kayda dokunulur.",
                        select.value
                    )
                }
                MatchMode::Contains => {
                    format!("Yalnızca \"{}\" içeren kayda dokunulur.", select.value)
                }
                MatchMode::Regex => format!(
                    "Yalnızca /{}/ düzenli ifadesine uyan kayda dokunulur.",
                    select.value
                ),
            };
            let sel = if select.mode != MatchMode::Any && (t == "TXT" || t == "SPF") {
                format!(
                    "{sel} Aynı addaki başka {t} kayıtlarına (örn. doğrulama kodları) dokunulmaz."
                )
            } else {
                sel
            };
            v.push(sel);
            v.push(
                match on_duplicates {
                    OnDuplicates::Conflict => "Birden fazlaysa: çakışma sayılır, dokunulmaz.",
                    OnDuplicates::Collapse => {
                        "Birden fazlaysa: ilki güncellenir, diğerleri SİLİNİR."
                    }
                    OnDuplicates::UpdateAll => "Birden fazlaysa: hepsi güncellenir.",
                }
                .to_string(),
            );
            let adv = advanced_parts(*ttl, *proxied, *priority, comment.as_deref());
            if !adv.is_empty() {
                v.push(format!("Gelişmiş: {}", adv.join(", ")));
            }
        }
        Action::Replace { ttl, .. } => {
            v.push("Kaydın adı, önceliği ve yorumu korunur; yalnız değeri değişir.".into());
            let adv = advanced_parts(*ttl, None, None, None);
            if !adv.is_empty() {
                v.push(format!("Gelişmiş: {}", adv.join(", ")));
            }
        }
        Action::Delete { .. } => {
            v.push("Silinen kayıtlar geçmişten GERİ ALINABİLİR.".into());
        }
    }
    v
}

fn advanced_parts(
    ttl: Option<u32>,
    proxied: Option<bool>,
    priority: Option<u16>,
    comment: Option<&str>,
) -> Vec<String> {
    let mut v = vec![];
    if let Some(t) = ttl {
        if t == 1 {
            v.push("TTL otomatik".to_string());
        } else {
            v.push(format!("TTL {t}"));
        }
    }
    if let Some(p) = proxied {
        v.push(if p { "Proxy açık" } else { "Proxy kapalı" }.to_string());
    }
    if let Some(p) = priority {
        v.push(format!("Öncelik {p}"));
    }
    if let Some(c) = comment {
        v.push(format!("Not: \"{c}\""));
    }
    v
}

/// Kısa değişiklik (özet satırı): `_dmarc TXT → "v=…" (kayıt yoksa yeni eklenir; birden fazlaysa dokunma)`.
pub fn action_short_tr(a: &Action) -> String {
    match a {
        Action::Upsert {
            record_type,
            name,
            content,
            on_missing,
            on_duplicates,
            ..
        } => format!(
            "{} {} → \"{content}\" ({}; birden fazlaysa {})",
            action_name(Some(name)),
            type_up(record_type),
            match on_missing {
                OnMissing::Create => "kayıt yoksa yeni eklenir",
                OnMissing::Skip => "kayıt yoksa dokunulmaz",
            },
            match on_duplicates {
                OnDuplicates::Conflict => "dokunma",
                OnDuplicates::Collapse => "ilkini güncelle, diğerlerini SİL",
                OnDuplicates::UpdateAll => "hepsini güncelle",
            }
        ),
        Action::Replace {
            record_type,
            name,
            select,
            content,
            ..
        } => format!(
            "{} {}: {} → \"{content}\"",
            action_name(name.as_deref()),
            type_up(record_type),
            select_short(select)
        ),
        Action::Delete {
            record_type,
            name,
            select,
            ..
        } => format!(
            "- SİL: {} {} ({})",
            action_name(name.as_deref()),
            type_up(record_type),
            select_short(select)
        ),
    }
}

fn select_short(m: &MatchExpr) -> String {
    match m.mode {
        MatchMode::Any => "hepsi".into(),
        MatchMode::Exact => format!("\"{}\"", m.value),
        MatchMode::Prefix => format!("\"{}…\"", m.value),
        MatchMode::Contains => format!("\"…{}…\"", m.value),
        MatchMode::Regex => format!("/{}/", m.value),
    }
}

/// İş cümlesi (I1 paneli, G2): tek kuralda `<alan adları> içinde, <koşullar "ve" ile> alan
/// adlarında: <değişiklikler>.`; çok kuralda kural başına `Kural n 'ad': …` cümleleri.
pub fn job_sentence_tr(j: &Job) -> String {
    if j.rules.len() <= 1 {
        let r = j.rules.first().cloned().unwrap_or_default();
        return rule_sentence_tr(&r, r.scope(j));
    }
    j.rules
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let off = if r.enabled { "" } else { " (kapalı)" };
            format!("{}{off}: {}", r.label(i), rule_sentence_tr(r, r.scope(j)))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Tek kuralın cümlesi (kapsamı verilmiş).
pub fn rule_sentence_tr(r: &crate::job::Rule, scope: &ZoneSelector) -> String {
    let zones = zones_sentence_tr(scope);
    let where_ = if r.conditions.is_empty() {
        format!("{} içindeki her alan adında", capitalize_tr(&zones))
    } else {
        let sep = match r.join {
            crate::job::CondJoin::All => " ve ",
            crate::job::CondJoin::Any => " ya da ",
        };
        let conds: Vec<String> = r.conditions.iter().map(condition_clause_tr).collect();
        format!(
            "{} içinde, {} alan adlarında",
            capitalize_tr(&zones),
            conds.join(sep)
        )
    };
    let acts: Vec<String> = r
        .actions
        .iter()
        .map(|a| describe_action_tr(a).trim_end_matches('.').to_string())
        .collect();
    if acts.is_empty() {
        return format!("{where_}: (yalnızca rapor; değişiklik yok).");
    }
    format!("{where_}: {}.", acts.join("; ardından "))
}

// ---------------------------------------------------------------------------
// validate() iletileri (§4.6)
// ---------------------------------------------------------------------------

/// Sorunun ait olduğu bölüm (ilgili bölümün altında gösterilir).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Name,
    Account,
    AccountId,
    Zones,
    /// 1 tabanlı koşul no.
    Condition(usize),
    /// 1 tabanlı değişiklik no.
    Action(usize),
    Other,
}

struct Rx {
    cond: Regex,
    act: Regex,
    rule: Regex,
    glob: Regex,
    unknown_type: Regex,
}

fn rx() -> &'static Rx {
    static R: OnceLock<Rx> = OnceLock::new();
    R.get_or_init(|| Rx {
        cond: Regex::new(r"^Kural (\d+), Koşul (\d+): (.*)$").unwrap(),
        act: Regex::new(r"^Kural (\d+), Eylem (\d+): (.*)$").unwrap(),
        rule: Regex::new(r"^Kural (\d+)(?:, zones\.(?:include|exclude))?: (.*)$").unwrap(),
        glob: Regex::new(r"zones\.(include|exclude): geçersiz desen `([^`]*)`").unwrap(),
        unknown_type: Regex::new(r"bilinmeyen kayıt tipi `([^`]*)`").unwrap(),
    })
}

/// Tek motor iletisinin (`Job::validate` maddesi, bkz. `job::ValidationIssue`) Türkçe
/// kullanıcı metni ve bölümü. Eşleşmeyen: `Teknik not: <ileti>`.
pub fn validation_item_tr(msg: &str) -> (Section, String) {
    let m = msg.trim().trim_start_matches("- ").trim();
    let r = rx();
    if m.starts_with("`name`: boş olamaz") {
        return (Section::Name, "İşin adı boş olamaz.".into());
    }
    if m.starts_with("`account`: boş olamaz") {
        return (Section::Account, "Cloudflare hesabı seçilmemiş.".into());
    }
    if m.starts_with("`account_id`: verilmişse boş olamaz") {
        return (
            Section::AccountId,
            "Account ID boş bırakılacaksa alanı temizleyin.".into(),
        );
    }
    if m.starts_with("zones.") && m.contains(": boş desen") {
        return (
            Section::Zones,
            "Desen listesinde boş öğe var (fazla virgül?).".into(),
        );
    }
    if m.starts_with("zones.") {
        if let Some(c) = r.glob.captures(m) {
            return (Section::Zones, format!("Geçersiz desen \"{}\".", &c[2]));
        }
    }
    // Kural numarası 1 değilse metinde belirtilir (bu düzenleyici ilk kuralı gösterir).
    let rule_prefix = |n: &str| {
        if n == "1" {
            String::new()
        } else {
            format!("Kural {n}, ")
        }
    };
    let (sec, who, rest) = if let Some(c) = r.cond.captures(m) {
        let n: usize = c[2].parse().unwrap_or(1);
        (
            Section::Condition(n),
            format!("{}Koşul {n}", rule_prefix(&c[1])),
            c[3].to_string(),
        )
    } else if let Some(c) = r.act.captures(m) {
        let n: usize = c[2].parse().unwrap_or(1);
        (
            Section::Action(n),
            format!("{}Değişiklik {n}", rule_prefix(&c[1])),
            c[3].to_string(),
        )
    } else if let Some(c) = r.rule.captures(m) {
        return (Section::Other, format!("Kural {}: {}", &c[1], &c[2]));
    } else {
        return (Section::Other, format!("Teknik not: {m}"));
    };
    let text = if rest.contains("modunda değer (`value`) boş olamaz") {
        format!("{who}: değer boş olamaz.")
    } else if rest.contains("regex derlenemedi") {
        format!("{who}: düzenli ifade hatalı.")
    } else if rest.contains("TXT/SPF upsert'te `select` açıkça belirtilmeli") {
        format!(
            "{who}: TXT/SPF'te \"Hangisi\" belirtilmeli (örn. … ile başlar: v=spf1); boş bırakılırsa \
             aynı addaki doğrulama TXT'leri de ezilir."
        )
    } else if rest.contains("on_duplicates=collapse ile select=any") {
        format!(
            "{who}: \"İlkini güncelle, diğerlerini sil\" ile \"Fark etmez\" birlikte kullanılamaz \
             (yalnız _dmarc gibi tek amaçlı TXT adlarında serbest)."
        )
    } else if rest.contains("`select` açıkça belirtilmeli") {
        format!("{who}: hangi kayıtların değişeceğini/silineceğini belirtin.")
    } else if rest.contains("`content` boş olamaz") {
        format!("{who}: yeni değer boş olamaz.")
    } else if rest.contains("`proxied` sadece A/AAAA/CNAME") {
        format!("{who}: Proxy yalnızca A, AAAA, CNAME kayıtlarında kullanılır.")
    } else if rest.contains("kayıt tipi (`type`) boş olamaz") {
        format!("{who}: kayıt tipi boş.")
    } else if let Some(c) = r.unknown_type.captures(&rest) {
        format!("{who}: bilinmeyen kayıt tipi \"{}\".", &c[1])
    } else if rest.contains("geçersiz ttl") {
        format!("{who}: TTL 1 (otomatik) ya da 30–86400 arası olmalı.")
    } else {
        // Motor iletisi zaten Türkçe (for_each, yer tutucu, isim deseni ...).
        format!("{who}: {rest}")
    };
    (sec, text)
}

/// Motor doğrulama iletisinin Türkçesi (§4.6). Eşleşmeyen: `Teknik not: <ileti>`.
pub fn validation_tr(msg: &str) -> String {
    validation_item_tr(msg).1
}

/// `Job::validate()` hata metninin (`... (n sorun):\n  - a\n  - b`) maddeleri, Türkçe.
/// Madde yoksa metnin tamamı tek madde sayılır.
pub fn validation_issues(full: &str) -> Vec<(Section, String)> {
    let items: Vec<&str> = full
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("- "))
        .collect();
    if items.is_empty() {
        let l = full.lines().last().unwrap_or(full);
        return vec![validation_item_tr(l)];
    }
    items.into_iter().map(validation_item_tr).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cond(t: &str, n: &str, mode: MatchMode, v: &str, q: Quantifier, cs: bool) -> Condition {
        Condition {
            record_type: t.into(),
            name: n.into(),
            content: MatchExpr {
                mode,
                value: v.into(),
                case_sensitive: cs,
            },
            quantifier: q,
        }
    }

    #[test]
    fn zones_sentence() {
        let z = ZoneSelector {
            include: vec!["*".into()],
            exclude: vec!["a.com".into(), "b.com".into()],
            active_only: true,
        };
        assert_eq!(
            zones_sentence_tr(&z),
            "tüm alan adları, a.com ve b.com hariç (yalnızca etkin olanlar)"
        );
        let z = ZoneSelector {
            include: vec!["*.com.tr".into(), "x.com".into()],
            exclude: vec![],
            active_only: false,
        };
        assert_eq!(zones_sentence_tr(&z), "*.com.tr ve x.com");
        assert_eq!(join_ve(&["a".into(), "b".into(), "c".into()]), "a, b ve c");
        assert_eq!(capitalize_tr("içinde"), "İçinde");
        assert_eq!(
            capitalize_tr("alpha.com.tr (yalnızca etkin)"),
            "alpha.com.tr (yalnızca etkin)"
        );
    }

    #[test]
    fn condition_sentences_every_mode_and_quantifier() {
        use MatchMode as M;
        use Quantifier as Q;
        let at = "Alan adının kendi (@) MX kayıtlarından";
        let table: Vec<(Condition, String)> = vec![
            (
                cond("mx", "@", M::Exact, "mail.example.net", Q::Any, false),
                format!("{at} en az biri tam olarak \"mail.example.net\" olmalı."),
            ),
            (
                cond("MX", "@", M::Exact, "x", Q::All, false),
                format!("{at} hepsi tam olarak \"x\" olmalı."),
            ),
            (
                cond("MX", "@", M::Exact, "x", Q::None, false),
                format!("{at} hiçbiri tam olarak \"x\" olmamalı."),
            ),
            (
                cond("MX", "@", M::Prefix, "v=", Q::Any, false),
                format!("{at} en az biri \"v=\" ile başlamalı."),
            ),
            (
                cond("MX", "@", M::Prefix, "v=", Q::None, false),
                format!("{at} hiçbiri \"v=\" ile başlamamalı."),
            ),
            (
                cond("MX", "@", M::Contains, "example", Q::All, false),
                format!("{at} hepsi \"example\" içermeli."),
            ),
            (
                cond("MX", "@", M::Contains, "example", Q::None, false),
                format!("{at} hiçbiri \"example\" içermemeli."),
            ),
            (
                cond("MX", "@", M::Regex, "^a.*", Q::Any, true),
                format!("{at} en az biri /^a.*/ düzenli ifadesine uymalı (büyük/küçük harf duyarlı)."),
            ),
            (
                cond("MX", "@", M::Regex, "^a", Q::None, false),
                format!("{at} hiçbiri /^a/ düzenli ifadesine uymamalı."),
            ),
            (
                cond("MX", "@", M::Any, "", Q::Any, false),
                "Alan adının kendisinde (@) en az bir MX kaydı olmalı.".into(),
            ),
            (
                cond("MX", "@", M::Any, "", Q::All, false),
                "Alan adının kendisinde (@) en az bir MX kaydı olmalı.".into(),
            ),
            (
                cond("MX", "@", M::Any, "", Q::None, true),
                "Alan adının kendisinde (@) hiç MX kaydı olmamalı.".into(),
            ),
            (
                cond("TXT", "_dmarc", M::Prefix, "v=DMARC1", Q::Any, false),
                "_dmarc.<alan adı> adındaki TXT kayıtlarından en az biri \"v=DMARC1\" ile başlamalı."
                    .into(),
            ),
        ];
        for (c, want) in table {
            assert_eq!(describe_condition_tr(&c), want);
        }
        assert_eq!(
            condition_short_tr(&cond("MX", "@", M::Exact, "p.s", Q::Any, false)),
            "@ MX kayıtlarından en az biri tam olarak \"p.s\""
        );
        assert_eq!(
            condition_short_tr(&cond("MX", "@", M::Any, "", Q::None, false)),
            "@ adında hiç MX kaydı yok"
        );
    }

    fn upsert(t: &str, n: &str, c: &str, sel: MatchExpr, dup: OnDuplicates) -> Action {
        Action::Upsert {
            record_type: t.into(),
            name: n.into(),
            content: c.into(),
            select: Some(sel),
            on_missing: OnMissing::Create,
            on_duplicates: dup,
            ttl: None,
            proxied: None,
            priority: None,
            comment: None,
            for_each: None,
        }
    }

    fn sel(mode: MatchMode, v: &str) -> MatchExpr {
        MatchExpr {
            mode,
            value: v.into(),
            case_sensitive: false,
        }
    }

    #[test]
    fn action_sentences_every_kind() {
        let up = upsert(
            "txt",
            "_dmarc",
            "v=DMARC1; p=none",
            sel(MatchMode::Prefix, "v=DMARC1"),
            OnDuplicates::Conflict,
        );
        assert_eq!(
            describe_action_tr(&up),
            "_dmarc TXT kaydını şu değere getir (kayıt yoksa yeni eklenir): v=DMARC1; p=none"
        );
        let b = action_bullets_tr(&up);
        assert!(b[0].starts_with("Yalnızca \"v=DMARC1\" ile başlayan kayda dokunulur."));
        assert!(b[0].contains("doğrulama kodları"));
        assert_eq!(b[1], "Birden fazlaysa: çakışma sayılır, dokunulmaz.");
        let mut up2 = upsert(
            "A",
            "@",
            "1.2.3.4",
            sel(MatchMode::Any, ""),
            OnDuplicates::Collapse,
        );
        if let Action::Upsert {
            on_missing,
            ttl,
            proxied,
            priority,
            comment,
            ..
        } = &mut up2
        {
            *on_missing = OnMissing::Skip;
            *ttl = Some(300);
            *proxied = Some(true);
            *priority = Some(10);
            *comment = Some("not".into());
        }
        assert_eq!(
            describe_action_tr(&up2),
            "@ A kaydını şu değere getir (kayıt yoksa dokunulmaz, eklenmez): 1.2.3.4"
        );
        let b = action_bullets_tr(&up2);
        assert_eq!(
            b[1],
            "Birden fazlaysa: ilki güncellenir, diğerleri SİLİNİR."
        );
        assert_eq!(
            b[2],
            "Gelişmiş: TTL 300, Proxy açık, Öncelik 10, Not: \"not\""
        );
        let rep = Action::Replace {
            record_type: "MX".into(),
            name: Some("@".into()),
            select: sel(MatchMode::Exact, "eski.mx"),
            content: "yeni.mx".into(),
            ttl: None,
            for_each: None,
        };
        assert_eq!(
            describe_action_tr(&rep),
            "@ MX kayıtlarından değeri tam olarak \"eski.mx\" olanların değerini \"yeni.mx\" yap."
        );
        let rep_all = Action::Replace {
            record_type: "A".into(),
            name: None,
            select: sel(MatchMode::Exact, "203.0.113.10"),
            content: "198.51.100.20".into(),
            ttl: Some(1),
            for_each: None,
        };
        assert!(describe_action_tr(&rep_all).starts_with("tüm adlardaki A kayıtlarından"));
        assert_eq!(action_bullets_tr(&rep_all)[1], "Gelişmiş: TTL otomatik");
        let del = Action::Delete {
            record_type: "TXT".into(),
            name: Some("_dmarc".into()),
            select: sel(MatchMode::Contains, "p=reject"),
            for_each: None,
        };
        assert_eq!(
            describe_action_tr(&del),
            "- SİL: _dmarc TXT kayıtlarından \"p=reject\" içerenleri sil."
        );
        assert_eq!(action_short_tr(&del), "- SİL: _dmarc TXT (\"…p=reject…\")");
        assert_eq!(
            action_short_tr(&up),
            "_dmarc TXT → \"v=DMARC1; p=none\" (kayıt yoksa yeni eklenir; birden fazlaysa dokunma)"
        );
    }

    #[test]
    fn job_sentence() {
        let j: Job = toml::from_str(include_str!("../../../jobs/dmarc-standart.toml")).unwrap();
        let s = job_sentence_tr(&j);
        assert_eq!(
            s,
            "Tüm alan adları (yalnızca etkin olanlar) içinde, @ MX kayıtlarından en az biri tam olarak \"mail.example.net\" olan alan adlarında: _dmarc TXT kaydını şu değere getir (kayıt yoksa yeni eklenir): v=DMARC1; p=none; sp=none; adkim=r; aspf=r."
        );
        let mut j2 = j.clone();
        j2.rules.clear();
        assert_eq!(
            job_sentence_tr(&j2),
            "Tüm alan adları (yalnızca etkin olanlar) içindeki her alan adında: (yalnızca rapor; değişiklik yok)."
        );
    }

    #[test]
    fn validation_table() {
        let t = |m: &str| validation_item_tr(m);
        assert_eq!(
            t("`name`: boş olamaz"),
            (Section::Name, "İşin adı boş olamaz.".into())
        );
        assert_eq!(
            t("`account`: boş olamaz (profil adı)"),
            (Section::Account, "Cloudflare hesabı seçilmemiş.".into())
        );
        assert_eq!(
            t("`account_id`: verilmişse boş olamaz").0,
            Section::AccountId
        );
        assert_eq!(
            t("zones.exclude: boş desen"),
            (
                Section::Zones,
                "Desen listesinde boş öğe var (fazla virgül?).".into()
            )
        );
        assert_eq!(
            t("zones.include: geçersiz desen `[a`: unclosed").1,
            "Geçersiz desen \"[a\"."
        );
        assert_eq!(
            t("Kural 1, Koşul 2: content: `exact` modunda değer (`value`) boş olamaz"),
            (Section::Condition(2), "Koşul 2: değer boş olamaz.".into())
        );
        assert_eq!(
            t("Kural 1, Koşul 1: content: regex derlenemedi `(`: x").1,
            "Koşul 1: düzenli ifade hatalı."
        );
        assert_eq!(
            t("Kural 1, Eylem 1: select: regex derlenemedi `(`: x").1,
            "Değişiklik 1: düzenli ifade hatalı."
        );
        assert_eq!(
            t("Kural 1, Eylem 3: on_duplicates=collapse ile select=any kullanılamaz (aynı isimdeki tüm kayıtlar silinir); yalnız `_dmarc`, `_mta-sts`, `_smtp._tls`, `<seçici>._domainkey` TXT adlarında serbest"),
            (
                Section::Action(3),
                "Değişiklik 3: \"İlkini güncelle, diğerlerini sil\" ile \"Fark etmez\" birlikte kullanılamaz (yalnız _dmarc gibi tek amaçlı TXT adlarında serbest).".into()
            )
        );
        assert_eq!(
            t("Kural 1, Eylem 2: tüm kayıtları silmek/değiştirmek için `select` açıkça belirtilmeli (mode=any kabul edilmez)").1,
            "Değişiklik 2: hangi kayıtların değişeceğini/silineceğini belirtin."
        );
        assert_eq!(
            t("Kural 1, Eylem 1: `content` boş olamaz").1,
            "Değişiklik 1: yeni değer boş olamaz."
        );
        assert_eq!(
            t("Kural 1, Eylem 1: `proxied` sadece A/AAAA/CNAME kayıtlarında kullanılabilir (TXT)")
                .1,
            "Değişiklik 1: Proxy yalnızca A, AAAA, CNAME kayıtlarında kullanılır."
        );
        assert_eq!(
            t("Kural 1, Koşul 1: kayıt tipi (`type`) boş olamaz").1,
            "Koşul 1: kayıt tipi boş."
        );
        assert_eq!(
            t("Kural 1, Eylem 1: bilinmeyen kayıt tipi `XYZ`").1,
            "Değişiklik 1: bilinmeyen kayıt tipi \"XYZ\"."
        );
        assert_eq!(
            t("Kural 1, Eylem 1: geçersiz ttl 5 (1=otomatik ya da 30..86400)").1,
            "Değişiklik 1: TTL 1 (otomatik) ya da 30–86400 arası olmalı."
        );
        // Diğer kurallar ve motorun Türkçe iletileri
        assert_eq!(
            t("Kural 2, Eylem 1: `for_each` 1'den başlar (koşul numarası)"),
            (
                Section::Action(1),
                "Kural 2, Değişiklik 1: `for_each` 1'den başlar (koşul numarası)".into()
            )
        );
        assert_eq!(
            t("Kural 3, zones.include: boş desen"),
            (Section::Other, "Kural 3: boş desen".into())
        );
        assert_eq!(
            t("tuhaf bir ileti"),
            (Section::Other, "Teknik not: tuhaf bir ileti".into())
        );
        assert_eq!(validation_tr("`name`: boş olamaz"), "İşin adı boş olamaz.");
    }

    #[test]
    fn validation_issues_from_real_validate() {
        let j: Job = toml::from_str(
            "name = \"\"\naccount = \"p\"\n[[actions]]\nkind = \"upsert\"\ntype = \"TXT\"\nname = \"@\"\ncontent = \"x\"\non_duplicates = \"collapse\"\n",
        )
        .unwrap();
        // @'da TXT select yazılmamış (örtük any) hata; collapse + any de hata.
        let e = format!("{:#}", j.validate().unwrap_err());
        let v = validation_issues(&e);
        assert_eq!(v.len(), 3, "{e}");
        assert_eq!(v[0].0, Section::Name);
        assert_eq!(v[1].0, Section::Action(1));
        assert_eq!(
            v[1].1,
            "Değişiklik 1: TXT/SPF'te \"Hangisi\" belirtilmeli (örn. … ile başlar: v=spf1); boş bırakılırsa aynı addaki doğrulama TXT'leri de ezilir.",
            "{v:?}"
        );
        assert!(v[2].1.contains("birlikte kullanılamaz"), "{v:?}");
        assert!(v.iter().all(|(_, m)| !m.starts_with("Teknik not")), "{v:?}");
    }
}
