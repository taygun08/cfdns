//! Is tanimi (job): kurallar (rules) — her kural: kapsam, kosullar (VE/VEYA) ve eylemler.
//!
//! Ornekler: `jobs/*.toml`. Eski bicim (`[[conditions]]` / `[[actions]]` en ustte)
//! yuklenirken tek kurala (`rules[0]`) normalize edilir; kaydederken hep `[[rules]]`
//! bicimi yazilir.
//!
//! Degerlendirme ozeti (ayrinti: `engine::plan_zone`):
//! - Her zone'un kayitlari BIR KEZ okunur; kurallar sirayla ama hepsi AYNI ilk duruma
//!   gore degerlendirilir (bir kuralin planladigi degisiklik digerinin kosulunu etkilemez).
//! - Kapsam (`rule.zones`, yoksa `job.zones`) uymayan zone'da kural atlanir.
//! - Iki eylem ayni kaydi hedeflerse ikincisi Conflict olur (kurallar arasi da).

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::Path;

use crate::model::{normalize_content, normalize_name, DnsRecord};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(try_from = "JobFile")]
pub struct Job {
    /// Insan-okur is adi (log'larda gorunur).
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    /// `config.toml` icindeki profil adi (orn. "ornek").
    pub account: String,
    /// Token birden fazla Cloudflare hesabina erisiyorsa tek hesaba kisitlar.
    #[serde(default)]
    pub account_id: Option<String>,
    /// TUM kurallar icin varsayilan kapsam (kural kendi `zones`'unu verirse o gecerli).
    #[serde(default)]
    pub zones: ZoneSelector,
    /// Sirayla degerlendirilen kurallar.
    #[serde(default)]
    pub rules: Vec<Rule>,
}

/// Dosyadaki ham bicim: eski (`conditions`/`actions`) ve yeni (`rules`) alanlar.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JobFile {
    name: String,
    #[serde(default)]
    description: Option<String>,
    account: String,
    #[serde(default)]
    account_id: Option<String>,
    #[serde(default)]
    zones: ZoneSelector,
    #[serde(default)]
    conditions: Vec<Condition>,
    #[serde(default)]
    actions: Vec<Action>,
    #[serde(default)]
    rules: Vec<Rule>,
}

impl TryFrom<JobFile> for Job {
    type Error = String;

    fn try_from(f: JobFile) -> Result<Self, Self::Error> {
        let legacy = !f.conditions.is_empty() || !f.actions.is_empty();
        if legacy && !f.rules.is_empty() {
            return Err(
                "eski bicim (en ustte [[conditions]] / [[actions]]) ile [[rules]] birlikte kullanilamaz; \
                 kosul ve eylemleri bir [[rules]] altina tasiyin"
                    .into(),
            );
        }
        let rules = if legacy {
            // v1'de isimler DESEN degildi: "*" yalniz joker kaydi (*.zone), "*.mail" literal
            // isimdi. Ayni plani uretmek icin desen karakterleri kacislanir ("*" -> "[*]").
            let conditions = f
                .conditions
                .into_iter()
                .map(|mut c| {
                    c.name = legacy_literal(&c.name);
                    c
                })
                .collect();
            let actions = f
                .actions
                .into_iter()
                .map(|mut a| {
                    match &mut a {
                        Action::Upsert { name, .. } => *name = legacy_literal(name),
                        Action::Replace { name, .. } | Action::Delete { name, .. } => {
                            if let Some(n) = name {
                                *n = legacy_literal(n);
                            }
                        }
                    }
                    a
                })
                .collect();
            vec![Rule::new(conditions, actions)]
        } else {
            f.rules
        };
        Ok(Job {
            name: f.name,
            description: f.description,
            account: f.account,
            account_id: f.account_id,
            zones: f.zones,
            rules,
        })
    }
}

/// Kosullarin birlesimi.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum CondJoin {
    /// TUM kosullar saglanmali (VE).
    #[default]
    All,
    /// En az bir kosul saglanmali (VEYA).
    Any,
}

/// Tek kural: "EGER <kosullar> ISE -> <eylemler>".
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// Insan-okur kural adi (plan notlarinda gorunur). Bos olabilir.
    #[serde(default)]
    pub name: String,
    /// `false` = kural atlanir.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Kosullar VE (`all`) / VEYA (`any`) ile birlesir.
    #[serde(default, rename = "match")]
    pub join: CondJoin,
    /// Bu kuralin kapsami; `None` = `job.zones`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zones: Option<ZoneSelector>,
    #[serde(default)]
    pub conditions: Vec<Condition>,
    /// Eylemsiz kural gecerlidir (sadece rapor: hangi zone'larda kosul saglaniyor).
    #[serde(default)]
    pub actions: Vec<Action>,
}

impl Default for Rule {
    fn default() -> Self {
        Rule {
            name: String::new(),
            enabled: true,
            join: CondJoin::All,
            zones: None,
            conditions: vec![],
            actions: vec![],
        }
    }
}

impl Rule {
    /// Adsiz, etkin, VE'li, `job.zones` kapsamli kural.
    pub fn new(conditions: Vec<Condition>, actions: Vec<Action>) -> Self {
        Rule {
            conditions,
            actions,
            ..Default::default()
        }
    }

    /// Plan notlari/raporlar icin etiket: `Kural 2` ya da `Kural 2 'A tasima'`.
    /// `index`: 0 tabanli kural sirasi.
    pub fn label(&self, index: usize) -> String {
        let n = self.name.trim();
        if n.is_empty() {
            format!("Kural {}", index + 1)
        } else {
            format!("Kural {} '{n}'", index + 1)
        }
    }

    /// Kuralin etkin kapsami.
    pub fn scope<'a>(&'a self, job: &'a Job) -> &'a ZoneSelector {
        self.zones.as_ref().unwrap_or(&job.zones)
    }

    /// Turkce okunur cumle, orn.
    /// `EĞER A kaydı (@) = 1.2.3.4 İSE → TXT @ kaydını "v=spf1 …" yap`.
    pub fn describe_tr(&self) -> String {
        let mut s = String::new();
        if !self.enabled {
            s.push_str("[KAPALI] ");
        }
        if self.conditions.is_empty() {
            s.push_str("HER ALAN ADINDA");
        } else {
            let sep = match self.join {
                CondJoin::All => " VE ",
                CondJoin::Any => " VEYA ",
            };
            let conds: Vec<String> = self.conditions.iter().map(|c| c.describe_tr()).collect();
            s.push_str(&format!("EĞER {} İSE", conds.join(sep)));
        }
        s.push_str(" → ");
        if self.actions.is_empty() {
            s.push_str("yalnızca rapor (değişiklik yapılmaz)");
        } else {
            let acts: Vec<String> = self.actions.iter().map(|a| a.describe_tr()).collect();
            s.push_str(&acts.join("; "));
        }
        if let Some(z) = &self.zones {
            s.push_str(&format!(" [kapsam: {}]", z.describe_tr()));
        }
        s
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ZoneSelector {
    /// Glob listesi (`*`, `*.com.tr`, `ornek.com`). Bos = hepsi.
    #[serde(default = "default_include")]
    pub include: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Sadece `active` durumdaki zone'lar (varsayilan: true).
    #[serde(default = "default_true")]
    pub active_only: bool,
}

impl Default for ZoneSelector {
    fn default() -> Self {
        ZoneSelector {
            include: default_include(),
            exclude: vec![],
            active_only: true,
        }
    }
}

fn default_include() -> Vec<String> {
    vec!["*".into()]
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Quantifier {
    /// En az bir kayit eslesmeli.
    #[default]
    Any,
    /// (type,name) ile bulunan kayitlarin hepsi eslesmeli (en az bir kayit olmali).
    All,
    /// Hicbir kayit eslesmemeli ("boyle bir kayit YOK" — olumsuz kosul).
    None,
}

/// Zone filtresi: `type` + `name` deseni ile bulunan kayitlar uzerinde `content` eslesmesi.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    #[serde(rename = "type")]
    pub record_type: String,
    /// Kayit isim deseni: `@` apex, `*` zone'daki HER isim (apex dahil), `www` goreli tam
    /// isim, glob (`*.mail`, `srv-*`), sonda nokta = mutlak. Bkz. [`NamePattern`].
    #[serde(default = "default_apex")]
    pub name: String,
    #[serde(default)]
    pub content: MatchExpr,
    #[serde(default)]
    pub quantifier: Quantifier,
}

fn default_apex() -> String {
    "@".into()
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum MatchMode {
    /// Her sey eslesir (`value` yok sayilir).
    #[default]
    Any,
    Exact,
    Prefix,
    Contains,
    Regex,
}

/// Yazilmamis upsert `select`'inin karsiligi (mode=any).
pub static ANY_MATCH: MatchExpr = MatchExpr {
    mode: MatchMode::Any,
    value: String::new(),
    case_sensitive: false,
};

/// Icerik eslesmesi. Karsilastirma `model::normalize_content` sonrasi yapilir;
/// `value` da ayni sekilde normalize edilir (regex haric).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MatchExpr {
    #[serde(default)]
    pub mode: MatchMode,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub case_sensitive: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OnMissing {
    /// Eslesen kayit yoksa olustur.
    #[default]
    Create,
    /// Eslesen kayit yoksa dokunma.
    Skip,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OnDuplicates {
    /// Birden fazla eslesen kayit varsa zone'u Conflict olarak isaretle, dokunma.
    #[default]
    Conflict,
    /// Ilkini guncelle, digerlerini sil (DMARC gibi tekil olmasi gereken kayitlar icin).
    Collapse,
    /// Hepsini ayni icerige guncelle.
    UpdateAll,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    /// (type,name) altinda `select` ile eslesen kaydi `content`'e getir; yoksa `on_missing`.
    Upsert {
        #[serde(rename = "type")]
        record_type: String,
        /// Somut isim (desen olamaz). Yer tutucular: `{zone}`, for_each ile `{match.*}`.
        name: String,
        /// Yer tutucular: `{zone}`, for_each ile `{match.*}`.
        content: String,
        /// Bu aksiyonun "sahiplendigi" mevcut kayitlari secer (orn. prefix `v=DMARC1`).
        /// Yazilmazsa (`None`) Any: o isimdeki tum ayni tip kayitlar. TXT/SPF'de tek amacli
        /// olmayan adlarda (`@` …) yazilmamasi HATA: ilgisiz dogrulama TXT'lerini sessizce ezerdi
        /// (bilincli "fark etmez" icin `select = { mode = "any" }` acikca yazilir).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        select: Option<MatchExpr>,
        #[serde(default)]
        on_missing: OnMissing,
        #[serde(default)]
        on_duplicates: OnDuplicates,
        /// None = guncellemede mevcut ttl korunur, olusturmada 1 (auto).
        #[serde(default)]
        ttl: Option<u32>,
        #[serde(default)]
        proxied: Option<bool>,
        #[serde(default)]
        priority: Option<u16>,
        #[serde(default)]
        comment: Option<String>,
        /// 1 tabanli kosul no: eylem o kosulun ESLESTIRDIGI HER KAYIT icin ayri uygulanir.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        for_each: Option<usize>,
    },
    /// `select` ile eslesen kayitlarin icerigini `content` yap (isim opsiyonel desen: yoksa tum zone).
    /// `content`'te `{old}` (mevcut icerik) ve regex select'te `{1}`..`{9}` kullanilabilir.
    Replace {
        #[serde(rename = "type")]
        record_type: String,
        #[serde(default)]
        name: Option<String>,
        select: MatchExpr,
        content: String,
        #[serde(default)]
        ttl: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        for_each: Option<usize>,
    },
    /// `select` ile eslesen kayitlari sil (isim opsiyonel desen).
    Delete {
        #[serde(rename = "type")]
        record_type: String,
        #[serde(default)]
        name: Option<String>,
        select: MatchExpr,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        for_each: Option<usize>,
    },
}

impl Action {
    pub fn record_type(&self) -> &str {
        match self {
            Action::Upsert { record_type, .. }
            | Action::Replace { record_type, .. }
            | Action::Delete { record_type, .. } => record_type,
        }
    }

    /// `upsert` / `replace` / `delete`.
    pub fn kind_name(&self) -> &'static str {
        action_kind(self)
    }

    pub fn select(&self) -> &MatchExpr {
        match self {
            Action::Upsert { select, .. } => select.as_ref().unwrap_or(&ANY_MATCH),
            Action::Replace { select, .. } | Action::Delete { select, .. } => select,
        }
    }

    /// 1 tabanli for_each kosul no.
    pub fn for_each(&self) -> Option<usize> {
        match self {
            Action::Upsert { for_each, .. }
            | Action::Replace { for_each, .. }
            | Action::Delete { for_each, .. } => *for_each,
        }
    }

    pub fn set_for_each(&mut self, v: Option<usize>) {
        match self {
            Action::Upsert { for_each, .. }
            | Action::Replace { for_each, .. }
            | Action::Delete { for_each, .. } => *for_each = v,
        }
    }

    /// Tek satirlik ozet (TUI ve log icin).
    pub fn summary(&self) -> String {
        let mut s = match self {
            Action::Upsert {
                record_type,
                name,
                content,
                on_missing,
                on_duplicates,
                ttl,
                proxied,
                priority,
                comment,
                ..
            } => {
                let mut s = format!(
                    "upsert {} {} = \"{}\" [secim: {}; yoksa: {}; coklu: {}",
                    record_type.to_ascii_uppercase(),
                    display_name(name),
                    content,
                    self.select().describe(),
                    match on_missing {
                        OnMissing::Create => "olustur",
                        OnMissing::Skip => "atla",
                    },
                    match on_duplicates {
                        OnDuplicates::Conflict => "conflict",
                        OnDuplicates::Collapse => "collapse",
                        OnDuplicates::UpdateAll => "update_all",
                    }
                );
                push_opt_attrs(&mut s, *ttl, *proxied, *priority, comment.as_deref());
                s.push(']');
                s
            }
            Action::Replace {
                record_type,
                name,
                select,
                content,
                ttl,
                ..
            } => {
                let mut s = format!(
                    "replace {} {} [{}] -> \"{}\"",
                    record_type.to_ascii_uppercase(),
                    name.as_deref().map(display_name).unwrap_or("(tum zone)"),
                    select.describe(),
                    content
                );
                if let Some(t) = ttl {
                    s.push_str(&format!(" (ttl {t})"));
                }
                s
            }
            Action::Delete {
                record_type,
                name,
                select,
                ..
            } => format!(
                "delete {} {} [{}]",
                record_type.to_ascii_uppercase(),
                name.as_deref().map(display_name).unwrap_or("(tum zone)"),
                select.describe()
            ),
        };
        if let Some(k) = self.for_each() {
            s.push_str(&format!(" (for_each: kosul {k})"));
        }
        s
    }

    /// Turkce okunur cumle, orn. `TXT @ kaydını "v=spf1 …" yap`.
    pub fn describe_tr(&self) -> String {
        let mut s = match self {
            Action::Upsert {
                record_type,
                name,
                content,
                select,
                on_missing,
                ..
            } => {
                let mut s = format!(
                    "{} {} kaydını \"{}\" yap",
                    record_type.trim().to_ascii_uppercase(),
                    display_name(name),
                    short(content)
                );
                let select = select.as_ref().unwrap_or(&ANY_MATCH);
                if select.mode != MatchMode::Any {
                    s.push_str(&format!(" (yalnızca {} kayıtlar)", match_adj_tr(select)));
                }
                if *on_missing == OnMissing::Skip {
                    s.push_str(" (yoksa dokunma)");
                }
                s
            }
            Action::Replace {
                record_type,
                name,
                select,
                content,
                ..
            } => format!(
                "{} ({}) kayıtlarından {} her birini \"{}\" yap",
                record_type.trim().to_ascii_uppercase(),
                name.as_deref()
                    .map(name_phrase_tr)
                    .unwrap_or_else(|| "tüm alan adı".into()),
                match_adj_tr(select),
                short(content)
            ),
            Action::Delete {
                record_type,
                name,
                select,
                ..
            } => format!(
                "{} ({}) kayıtlarından {} her birini sil",
                record_type.trim().to_ascii_uppercase(),
                name.as_deref()
                    .map(name_phrase_tr)
                    .unwrap_or_else(|| "tüm alan adı".into()),
                match_adj_tr(select)
            ),
        };
        if let Some(k) = self.for_each() {
            s.push_str(&format!(" — koşul {k} eşleşmelerinin her biri için"));
        }
        s
    }
}

fn display_name(name: &str) -> &str {
    if name.trim().is_empty() {
        "@"
    } else {
        name
    }
}

fn push_opt_attrs(
    s: &mut String,
    ttl: Option<u32>,
    proxied: Option<bool>,
    priority: Option<u16>,
    comment: Option<&str>,
) {
    if let Some(t) = ttl {
        s.push_str(&format!("; ttl: {t}"));
    }
    if let Some(p) = proxied {
        s.push_str(&format!("; proxied: {p}"));
    }
    if let Some(p) = priority {
        s.push_str(&format!("; priority: {p}"));
    }
    if let Some(c) = comment {
        s.push_str(&format!("; yorum: \"{c}\""));
    }
}

// ---------------------------------------------------------------------------
// Turkce okunur cumleler (TUI + CLI)

/// Uzun degerleri kisaltir (40 karakter, sonda `…`).
fn short(v: &str) -> String {
    const MAX: usize = 40;
    let v = v.trim();
    if v.chars().count() <= MAX {
        v.to_string()
    } else {
        let cut: String = v.chars().take(MAX - 1).collect();
        format!("{} …", cut.trim_end())
    }
}

/// `@` -> `@`, `*` -> `herhangi bir isim`, diger -> oldugu gibi.
fn name_phrase_tr(name: &str) -> String {
    let n = name.trim();
    if n.is_empty() || n == "@" {
        "@".into()
    } else if n == "*" {
        "herhangi bir isim".into()
    } else {
        n.to_string()
    }
}

fn cs_suffix(m: &MatchExpr) -> &'static str {
    if m.case_sensitive && m.mode != MatchMode::Any {
        " (harf duyarlı)"
    } else {
        ""
    }
}

/// Yuklem bicimi: `= 1.2.3.4`, `"v=spf1" ile başlıyor` ...
fn match_pred_tr(m: &MatchExpr) -> String {
    let v = short(&m.value);
    let s = match m.mode {
        MatchMode::Any => "var".to_string(),
        MatchMode::Exact => format!("= {v}"),
        MatchMode::Prefix => format!("\"{v}\" ile başlıyor"),
        MatchMode::Contains => format!("\"{v}\" içeriyor"),
        MatchMode::Regex => format!("/{v}/ ile eşleşiyor"),
    };
    format!("{s}{}", cs_suffix(m))
}

/// Sifat bicimi: `değeri 1.2.3.4 olan`, `"v=spf1" ile başlayan` ...
fn match_adj_tr(m: &MatchExpr) -> String {
    let v = short(&m.value);
    let s = match m.mode {
        MatchMode::Any => "herhangi bir değerdeki".to_string(),
        MatchMode::Exact => format!("değeri {v} olan"),
        MatchMode::Prefix => format!("\"{v}\" ile başlayan"),
        MatchMode::Contains => format!("\"{v}\" içeren"),
        MatchMode::Regex => format!("/{v}/ ile eşleşen"),
    };
    format!("{s}{}", cs_suffix(m))
}

impl Condition {
    /// Turkce okunur cumle, orn. `A kaydı (@) = 1.2.3.4`, `"v=spf1" ile başlayan TXT kaydı (@) YOK`.
    pub fn describe_tr(&self) -> String {
        let t = self.record_type.trim().to_ascii_uppercase();
        let n = name_phrase_tr(&self.name);
        let any = self.content.mode == MatchMode::Any;
        match (self.quantifier, any) {
            (Quantifier::Any, true) | (Quantifier::All, true) => format!("{t} kaydı ({n}) var"),
            (Quantifier::Any, false) => {
                format!("{t} kaydı ({n}) {}", match_pred_tr(&self.content))
            }
            (Quantifier::All, false) => {
                format!("tüm {t} kayıtları ({n}) {}", match_pred_tr(&self.content))
            }
            (Quantifier::None, true) => format!("{t} kaydı ({n}) YOK"),
            (Quantifier::None, false) => {
                format!("{} {t} kaydı ({n}) YOK", match_adj_tr(&self.content))
            }
        }
    }
}

impl ZoneSelector {
    /// `tüm alan adları`, `*.com.tr, a.com (hariç: test.com)`.
    pub fn describe_tr(&self) -> String {
        let inc = if self.include.is_empty() || self.include.iter().any(|g| g.trim() == "*") {
            "tüm alan adları".to_string()
        } else {
            self.include.join(", ")
        };
        let mut s = inc;
        if !self.exclude.is_empty() {
            s.push_str(&format!(" (hariç: {})", self.exclude.join(", ")));
        }
        if !self.active_only {
            s.push_str(" (etkin olmayanlar dahil)");
        }
        s
    }
}

// ---------------------------------------------------------------------------
// Kayit tipleri

/// Cloudflare'in kabul ettigi DNS kayit tipleri (buyuk harf).
pub const KNOWN_RECORD_TYPES: &[&str] = &[
    "A", "AAAA", "CNAME", "MX", "TXT", "NS", "SRV", "CAA", "PTR", "SPF", "HTTPS", "SVCB", "DS",
    "DNSKEY", "LOC", "NAPTR", "SMIMEA", "SSHFP", "TLSA", "URI", "CERT",
];

/// Kayit tipi bilinen sette mi (buyuk/kucuk harf duyarsiz)?
pub fn is_known_record_type(t: &str) -> bool {
    let up = t.trim().to_ascii_uppercase();
    KNOWN_RECORD_TYPES.contains(&up.as_str())
}

/// Iki kayit tipi ayni mi (buyuk/kucuk harf duyarsiz)?
pub fn same_type(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// Derlenmis glob (onbellekli: kapsam/ad desenleri her alan adi ve her canli denemede
/// yeniden derlenmez — buyuk hesapta canli deneme UI'yi dondurmasin).
fn build_glob(pat: &str) -> Result<globset::GlobMatcher, globset::Error> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    type Cache = HashMap<String, Result<globset::GlobMatcher, globset::Error>>;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let key = pat.trim();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut g = cache.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(r) = g.get(key) {
        return r.clone();
    }
    let r = globset::GlobBuilder::new(key)
        .case_insensitive(true)
        .build()
        .map(|g| g.compile_matcher());
    if g.len() > 4096 {
        g.clear();
    }
    g.insert(key.to_string(), r.clone());
    r
}

// ---------------------------------------------------------------------------
// Dogrulama

/// Dogrulama sorununun yeri (TUI ilgili alani isaretlemek icin kullanir). Numaralar 1 tabanli.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueLoc {
    Name,
    Account,
    AccountId,
    /// `zones.include` / `zones.exclude`.
    Zones {
        field: &'static str,
    },
    Rule {
        rule: usize,
    },
    RuleZones {
        rule: usize,
        field: &'static str,
    },
    Condition {
        rule: usize,
        cond: usize,
    },
    Action {
        rule: usize,
        action: usize,
    },
}

impl fmt::Display for IssueLoc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IssueLoc::Name => write!(f, "`name`"),
            IssueLoc::Account => write!(f, "`account`"),
            IssueLoc::AccountId => write!(f, "`account_id`"),
            IssueLoc::Zones { field } => write!(f, "zones.{field}"),
            IssueLoc::Rule { rule } => write!(f, "Kural {rule}"),
            IssueLoc::RuleZones { rule, field } => write!(f, "Kural {rule}, zones.{field}"),
            IssueLoc::Condition { rule, cond } => write!(f, "Kural {rule}, Koşul {cond}"),
            IssueLoc::Action { rule, action } => write!(f, "Kural {rule}, Eylem {action}"),
        }
    }
}

/// Tek dogrulama sorunu. `Display`: `Kural 2, Koşul 1: <mesaj>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssue {
    pub loc: IssueLoc,
    /// Turkce mesaj (yer bilgisi olmadan).
    pub message: String,
}

impl fmt::Display for ValidationIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.loc, self.message)
    }
}

struct Issues(Vec<ValidationIssue>);

impl Issues {
    fn push(&mut self, loc: IssueLoc, message: impl Into<String>) {
        self.0.push(ValidationIssue {
            loc,
            message: message.into(),
        });
    }
}

/// `for_each` ile kullanilabilen yer tutucular.
pub const MATCH_PLACEHOLDERS: &[&str] = &["match.name", "match.sub", "match.content", "match.type"];

impl Job {
    pub fn load(path: &Path) -> anyhow::Result<Job> {
        use anyhow::Context;
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("job dosyasi okunamadi: {}", path.display()))?;
        let job: Job = toml::from_str(&text)
            .map_err(|e| anyhow::anyhow!("job dosyasi cozumlenemedi ({}):\n{e}", path.display()))?;
        job.validate()
            .with_context(|| format!("job dosyasi gecersiz: {}", path.display()))?;
        Ok(job)
    }

    /// Her zaman `[[rules]]` bicimi yazilir.
    pub fn to_toml(&self) -> anyhow::Result<String> {
        toml::to_string_pretty(self).map_err(|e| anyhow::anyhow!("job TOML'a cevrilemedi: {e}"))
    }

    /// Ilk kural (eski tek kurallik bicimin karsiligi).
    pub fn primary_rule(&self) -> Option<&Rule> {
        self.rules.first()
    }

    /// Ilk kural; yoksa bos bir kural eklenir.
    pub fn primary_rule_mut(&mut self) -> &mut Rule {
        if self.rules.is_empty() {
            self.rules.push(Rule::default());
        }
        &mut self.rules[0]
    }

    /// Ilk kuralin kosullari (yoksa bos).
    pub fn primary_conditions(&self) -> &[Condition] {
        self.rules
            .first()
            .map(|r| r.conditions.as_slice())
            .unwrap_or(&[])
    }

    /// Ilk kuralin eylemleri (yoksa bos).
    pub fn primary_actions(&self) -> &[Action] {
        self.rules
            .first()
            .map(|r| r.actions.as_slice())
            .unwrap_or(&[])
    }

    /// Plan kaleminin eylemi: `rule_index` None ise 0 (eski plan kayitlari).
    pub fn action_at(&self, rule_index: Option<usize>, action_index: usize) -> Option<&Action> {
        self.rules
            .get(rule_index.unwrap_or(0))
            .and_then(|r| r.actions.get(action_index))
    }

    /// Plan notlarinda kural etiketi gosterilmeli mi? (birden fazla kural ya da adli kural)
    pub fn labels_rules(&self) -> bool {
        self.rules.len() > 1 || self.rules.iter().any(|r| !r.name.trim().is_empty())
    }

    /// Bu zone herhangi bir etkin kuralin kapsaminda mi? (Etkin kural yoksa `job.zones`.)
    pub fn in_scope(&self, zone_name: &str, zone_status: &str) -> bool {
        let mut enabled = self.rules.iter().filter(|r| r.enabled).peekable();
        if enabled.peek().is_none() {
            return self.zones.matches(zone_name, zone_status);
        }
        enabled.any(|r| r.scope(self).matches(zone_name, zone_status))
    }

    /// Anlamsal dogrulama, yapisal sorun listesi (TUI alan isaretleme icin).
    pub fn issues(&self) -> Vec<ValidationIssue> {
        let mut is = Issues(Vec::new());

        if self.name.trim().is_empty() {
            is.push(IssueLoc::Name, "boş olamaz");
        }
        if self.account.trim().is_empty() {
            is.push(IssueLoc::Account, "boş olamaz (profil adı)");
        }
        if let Some(id) = &self.account_id {
            if id.trim().is_empty() {
                is.push(IssueLoc::AccountId, "verilmişse boş olamaz");
            }
        }
        check_zones(&self.zones, None, &mut is);

        for (ri, rule) in self.rules.iter().enumerate() {
            let r = ri + 1;
            if let Some(z) = &rule.zones {
                check_zones(z, Some(r), &mut is);
            }
            for (ci, c) in rule.conditions.iter().enumerate() {
                check_condition(r, ci + 1, c, &mut is);
            }
            for (ai, a) in rule.actions.iter().enumerate() {
                check_action(r, ai + 1, a, rule, &mut is);
            }
        }
        is.0
    }

    /// Anlamsal dogrulama: regex derlenebilir mi, tip gecerli mi, Upsert'te
    /// content bos mu, proxied sadece A/AAAA/CNAME icin mi, for_each / yer tutucular, vb.
    /// Hata metni: `iş tanımı 'x' geçersiz (n sorun):\n  - Kural 1, Koşul 1: ...`.
    pub fn validate(&self) -> anyhow::Result<()> {
        let issues = self.issues();
        if issues.is_empty() {
            return Ok(());
        }
        let list = issues
            .iter()
            .map(|e| format!("  - {e}"))
            .collect::<Vec<_>>()
            .join("\n");
        Err(anyhow::anyhow!(
            "iş tanımı '{}' geçersiz ({} sorun):\n{list}",
            self.name,
            issues.len()
        ))
    }
}

fn check_zones(z: &ZoneSelector, rule: Option<usize>, is: &mut Issues) {
    for (field, globs) in [("include", &z.include), ("exclude", &z.exclude)] {
        let loc = || match rule {
            Some(r) => IssueLoc::RuleZones { rule: r, field },
            None => IssueLoc::Zones { field },
        };
        for g in globs {
            if g.trim().is_empty() {
                is.push(loc(), "boş desen");
            } else if let Err(e) = build_glob(g) {
                is.push(loc(), format!("geçersiz desen `{g}`: {e}"));
            }
        }
    }
}

fn check_condition(r: usize, ci: usize, c: &Condition, is: &mut Issues) {
    let loc = || IssueLoc::Condition { rule: r, cond: ci };
    check_type(loc(), &c.record_type, is);
    check_name_pattern(loc(), &c.name, is);
    check_match(loc(), "content", &c.content, is);
    if is_wildcard_misuse(&c.content) {
        is.push(
            loc(),
            format!(
                "Değer (`content`): {} Her kaydı kastettiyseniz mode=any (herhangi) seçin.",
                wildcard_misuse_text(&c.content)
            ),
        );
    }
    let content_regex = c.content.mode == MatchMode::Regex;
    for (field, text, regex) in [
        ("name", c.name.as_str(), false),
        ("content", c.content.value.as_str(), content_regex),
    ] {
        for tok in placeholders_in(text) {
            if regex && is_regex_quantifier(tok) {
                continue; // `\d{2}` gibi regex niceleyicisi, yer tutucu degil
            }
            if field == "name" && tok.contains(',') {
                is.push(loc(), alternation_msg(tok));
            } else if tok.starts_with("match.") {
                is.push(
                    loc(),
                    format!("`{{{tok}}}` yer tutucusu koşullarda kullanılamaz (`{field}`); yalnızca for_each'li eylemlerde"),
                );
            } else if tok == "old" || is_capture_token(tok) {
                is.push(
                    loc(),
                    format!("`{{{tok}}}` yer tutucusu koşullarda kullanılamaz (`{field}`)"),
                );
            } else if tok != "zone" && !regex && is_identifier_token(tok) {
                is.push(loc(), unknown_placeholder_msg(tok, field));
            }
        }
    }
}

/// `{2}`, `{1,3}`, `{2,}` — regex niceleyicisi (yer tutucu degil).
fn is_regex_quantifier(tok: &str) -> bool {
    !tok.is_empty() && tok.chars().all(|c| c.is_ascii_digit() || c == ',')
}

/// Yer tutucuya benzeyen ad (`{Zone}`, `{match.Sub}`, `{zon}`)?
fn is_identifier_token(tok: &str) -> bool {
    !tok.is_empty()
        && tok
            .chars()
            .all(|c| c.is_alphanumeric() || c == '.' || c == '_' || c == '-')
}

fn unknown_placeholder_msg(tok: &str, field: &str) -> String {
    let hint = if tok.eq_ignore_ascii_case("zone") {
        " — küçük harfle `{zone}` yazın".to_string()
    } else {
        String::new()
    };
    format!(
        "bilinmeyen yer tutucu `{{{tok}}}` (`{field}`){hint}; geçerli: {{zone}}, {{match.name}}, {{match.sub}}, {{match.content}}, {{match.type}}, {{old}}, {{1}}..{{9}}"
    )
}

fn alternation_msg(tok: &str) -> String {
    format!(
        "isim deseninde `{{{tok}}}` seçenek sözdizimi desteklenmiyor; her ad için ayrı koşul ya da eylem yazın"
    )
}

fn check_action(r: usize, ai: usize, a: &Action, rule: &Rule, is: &mut Issues) {
    let loc = || IssueLoc::Action {
        rule: r,
        action: ai,
    };
    check_type(loc(), a.record_type(), is);
    check_match(loc(), "select", a.select(), is);
    if is_wildcard_misuse(a.select()) {
        let hint = match a {
            // `_dmarc` gibi tek amacli adlarda her TXT ayni isin kaydidir: "fark etmez".
            Action::Upsert {
                record_type,
                name,
                ..
            } if is_txt_type(record_type) && single_purpose_txt_name(name) => {
                "mode=any (\"fark etmez\"; bu addaki her TXT aynı işin kaydıdır) seçin".into()
            }
            Action::Upsert {
                record_type,
                content,
                ..
            } if is_txt_type(record_type) => match txt_tag(content) {
                Some(tag) => format!("mode=prefix value=\"{tag}\" kullanın (\"{tag} ile başlayan\")"),
                None => "TXT'de kaydın başını yazın (örn. mode=prefix value=\"v=spf1\")".into(),
            },
            // collapse + any yasak (aynı adlı tüm kayıtlar silinir): "her değer" önerilmez.
            Action::Upsert {
                on_duplicates: OnDuplicates::Collapse,
                ..
            } => "on_duplicates'i collapse dışına alıp mode=any seçin (collapse + any aynı adlı tüm kayıtları siler) ya da değeri açıkça yazın"
                .into(),
            Action::Upsert { .. } => "mode=any (her değer) seçin".into(),
            _ => "değeri ya da düzenli ifadeyi (mode=regex) açıkça yazın; bu eylemde \"her kayıt\" kabul edilmez"
                .into(),
        };
        is.push(
            loc(),
            format!(
                "Hangisi (`select`): {} Her kaydı kastettiyseniz {hint}.",
                wildcard_misuse_text(a.select())
            ),
        );
    }

    // for_each
    match a.for_each() {
        Some(0) => is.push(loc(), "`for_each` 1'den başlar (koşul numarası)"),
        Some(k) if k > rule.conditions.len() => is.push(
            loc(),
            format!(
                "`for_each` = {k} geçersiz: bu kuralda {} koşul var",
                rule.conditions.len()
            ),
        ),
        Some(k) if rule.conditions[k - 1].quantifier == Quantifier::None => is.push(
            loc(),
            format!(
                "`for_each` = {k} olumsuz (`none`) bir koşulu gösteriyor; olumsuz koşul eşleşen kayıt üretmez"
            ),
        ),
        _ => {}
    }

    // yer tutucular
    let is_replace = matches!(a, Action::Replace { .. });
    let regex_groups = if a.select().mode == MatchMode::Regex {
        let sample = PlaceholderVars::sample();
        let m = a.select().rendered(&sample);
        cached_regex(&regex_pattern(&m)).map(|re| re.captures_len().saturating_sub(1))
    } else {
        None
    };
    let (name_text, content_text) = match a {
        Action::Upsert { name, content, .. } => (Some(name.as_str()), Some(content.as_str())),
        Action::Replace { name, content, .. } => (name.as_deref(), Some(content.as_str())),
        Action::Delete { name, .. } => (name.as_deref(), None),
    };
    let select_regex = a.select().mode == MatchMode::Regex;
    let fields = [
        ("name", name_text, false),
        ("content", content_text, false),
        ("select", Some(a.select().value.as_str()), select_regex),
    ];
    for (field, text, regex) in fields {
        let Some(text) = text else { continue };
        for tok in placeholders_in(text) {
            if regex && is_regex_quantifier(tok) {
                continue; // regex niceleyicisi
            }
            if field == "name" && tok.contains(',') {
                is.push(loc(), alternation_msg(tok));
            } else if let Some(rest) = tok.strip_prefix("match.") {
                if !MATCH_PLACEHOLDERS.contains(&tok) {
                    is.push(
                        loc(),
                        format!(
                            "bilinmeyen yer tutucu `{{{tok}}}` (geçerli: {{match.name}}, {{match.sub}}, {{match.content}}, {{match.type}})"
                        ),
                    );
                } else if a.for_each().is_none() {
                    is.push(
                        loc(),
                        format!("`{{match.{rest}}}` yer tutucusu yalnızca `for_each` ile kullanılabilir (`{field}`)"),
                    );
                }
            } else if tok == "old" {
                if !(is_replace && field == "content") {
                    is.push(
                        loc(),
                        format!("`{{old}}` yalnızca replace eyleminin `content` alanında kullanılabilir (`{field}`)"),
                    );
                }
            } else if is_capture_token(tok) {
                let n: usize = tok.parse().unwrap_or(0);
                if !(is_replace && field == "content") {
                    is.push(
                        loc(),
                        format!("`{{{tok}}}` yalnızca replace eyleminin `content` alanında kullanılabilir (`{field}`)"),
                    );
                } else {
                    match regex_groups {
                        None => is.push(
                            loc(),
                            format!("`{{{tok}}}` yakalama grubu yalnızca select mode=regex iken kullanılabilir"),
                        ),
                        Some(g) if n > g => is.push(
                            loc(),
                            format!("`{{{tok}}}` geçersiz: select regex'inde {g} yakalama grubu var"),
                        ),
                        _ => {}
                    }
                }
            } else if tok != "zone" && !regex && is_identifier_token(tok) {
                is.push(loc(), unknown_placeholder_msg(tok, field));
            }
        }
    }

    match a {
        Action::Upsert {
            record_type,
            name,
            content,
            select,
            ttl,
            proxied,
            on_duplicates,
            ..
        } => {
            // TXT'de select=any serbest: tek amacli adlarda (`_dmarc` …) dogal secim, digerlerinde
            // acikca yazilmali (TUI uyarir). Yazilmamis select (`None`) tek amacli olmayan TXT
            // adinda HATA: sessizce `@`'daki dogrulama TXT'lerini ezerdi. collapse+any ise yalniz
            // tek amacli adlarda (aksi halde @'daki SPF/dogrulama TXT'leri silinir).
            let txt = is_txt_type(record_type);
            let single = txt && single_purpose_txt_name(name);
            if select.is_none() && txt && !single {
                let hint = match txt_tag(content) {
                    Some(tag) => format!("mode=prefix value=\"{tag}\""),
                    None => "mode=prefix value=\"v=spf1\"".into(),
                };
                is.push(
                    loc(),
                    format!(
                        "TXT/SPF upsert'te `select` açıkça belirtilmeli (örn. {hint}); yazılmazsa 'her değer' \
                         olur ve aynı addaki ilgisiz kayıtları (doğrulama TXT'leri vb.) ezer. Bilerek hepsini \
                         kastediyorsanız `select = {{ mode = \"any\" }}` yazın (`_dmarc`, `_mta-sts`, \
                         `_smtp._tls`, `<seçici>._domainkey` adlarında gerekmez)"
                    ),
                );
            }
            if select.as_ref().unwrap_or(&ANY_MATCH).mode == MatchMode::Any
                && *on_duplicates == OnDuplicates::Collapse
                && !single
            {
                is.push(
                    loc(),
                    "on_duplicates=collapse ile select=any kullanılamaz (aynı isimdeki tüm kayıtlar silinir); \
                     yalnız `_dmarc`, `_mta-sts`, `_smtp._tls`, `<seçici>._domainkey` TXT adlarında serbest",
                );
            }
            let bare = strip_placeholders(name);
            if is_name_pattern(&bare) && glob_literal(&bare).is_none() {
                is.push(
                    loc(),
                    format!("upsert'te `name` somut olmalı; desen (`*`, `?`, `[`) kullanılamaz: `{name}`"),
                );
            }
            if content.trim().is_empty() {
                is.push(loc(), "`content` boş olamaz");
            }
            check_ttl(loc(), *ttl, is);
            if proxied.is_some() && !is_proxiable(record_type) {
                is.push(
                    loc(),
                    format!(
                        "`proxied` sadece A/AAAA/CNAME kayıtlarında kullanılabilir ({})",
                        record_type.to_ascii_uppercase()
                    ),
                );
            }
        }
        Action::Replace {
            name,
            select,
            content,
            ttl,
            ..
        } => {
            if select.mode == MatchMode::Any {
                is.push(
                    loc(),
                    "tüm kayıtları silmek/değiştirmek için `select` açıkça belirtilmeli (mode=any kabul edilmez)",
                );
            }
            if let Some(n) = name {
                check_name_pattern(loc(), n, is);
            }
            if content.trim().is_empty() {
                is.push(loc(), "`content` boş olamaz");
            }
            check_ttl(loc(), *ttl, is);
        }
        Action::Delete { name, select, .. } => {
            if select.mode == MatchMode::Any {
                is.push(
                    loc(),
                    "tüm kayıtları silmek/değiştirmek için `select` açıkça belirtilmeli (mode=any kabul edilmez)",
                );
            }
            if let Some(n) = name {
                check_name_pattern(loc(), n, is);
            }
        }
    }
}

fn action_kind(a: &Action) -> &'static str {
    match a {
        Action::Upsert { .. } => "upsert",
        Action::Replace { .. } => "replace",
        Action::Delete { .. } => "delete",
    }
}

fn is_proxiable(t: &str) -> bool {
    matches!(
        t.trim().to_ascii_uppercase().as_str(),
        "A" | "AAAA" | "CNAME"
    )
}

fn check_type(loc: IssueLoc, t: &str, is: &mut Issues) {
    if t.trim().is_empty() {
        is.push(loc, "kayıt tipi (`type`) boş olamaz");
    } else if !is_known_record_type(t) {
        is.push(loc, format!("bilinmeyen kayıt tipi `{t}`"));
    }
}

fn check_ttl(loc: IssueLoc, ttl: Option<u32>, is: &mut Issues) {
    if let Some(t) = ttl {
        if t != 1 && !(30..=86400).contains(&t) {
            is.push(
                loc,
                format!("geçersiz ttl {t} (1=otomatik ya da 30..86400)"),
            );
        }
    }
}

fn check_name_pattern(loc: IssueLoc, name: &str, is: &mut Issues) {
    let n = strip_placeholders(name);
    let n = n.trim().trim_end_matches('.');
    if n != "*" && is_name_pattern(n) {
        if let Err(e) = build_glob(n) {
            is.push(loc, format!("geçersiz isim deseni `{name}`: {e}"));
        }
    }
}

fn check_match(loc: IssueLoc, field: &str, m: &MatchExpr, is: &mut Issues) {
    match m.mode {
        MatchMode::Any => {}
        MatchMode::Exact | MatchMode::Prefix | MatchMode::Contains => {
            if m.value.trim().is_empty() {
                is.push(
                    loc,
                    format!(
                        "{field}: `{}` modunda değer (`value`) boş olamaz",
                        mode_name(m.mode)
                    ),
                );
            }
        }
        MatchMode::Regex => {
            if m.value.is_empty() {
                is.push(
                    loc,
                    format!("{field}: `regex` modunda değer (`value`) boş olamaz"),
                );
            } else {
                let r = m.rendered(&PlaceholderVars::sample());
                if let Err(e) = regex::Regex::new(&regex_pattern(&r)) {
                    is.push(
                        loc,
                        format!("{field}: regex derlenemedi `{}`: {e}", m.value),
                    );
                }
            }
        }
    }
}

/// TXT ya da SPF tipi mi?
fn is_txt_type(t: &str) -> bool {
    let t = t.trim();
    t.eq_ignore_ascii_case("TXT") || t.eq_ignore_ascii_case("SPF")
}

/// Tek basina "her deger" niyetiyle yazilmis joker benzeri deger: `*`, `**`, `.*`, `*.*`, `%`,
/// `?`. Ad alanlarinda `*` joker oldugu icin kullanicinin "hangisi"ne de `*` yazmasi dogaldir;
/// ama exact/prefix/contains karsilastirmasinda bunlar LITERAL aranir.
pub fn is_wildcard_value(v: &str) -> bool {
    // TXT'de dogal yazim `"*"`: karsilastirma tirnaklari soydugu icin `*` ile ayni davranir.
    let v = v.trim().trim_matches('"').trim();
    !v.is_empty()
        && v.chars().all(|c| matches!(c, '*' | '%' | '?' | '.'))
        && v.contains(['*', '%', '?'])
}

/// exact/prefix/contains modunda deger yalnizca joker benzeri (`*` …) mi? Regex'te `.*`
/// zaten "herhangi" demektir — orada sorun yok.
pub fn is_wildcard_misuse(m: &MatchExpr) -> bool {
    matches!(
        m.mode,
        MatchMode::Exact | MatchMode::Prefix | MatchMode::Contains
    ) && is_wildcard_value(&m.value)
}

/// `'*' burada joker değil, içeriği tam olarak '*' olan kaydı arar.`
pub fn wildcard_misuse_text(m: &MatchExpr) -> String {
    let v = m.value.trim();
    let what = match m.mode {
        MatchMode::Prefix => format!("'{v}' ile başlayan kaydı arar."),
        MatchMode::Contains => format!("içinde '{v}' geçen kaydı arar."),
        _ => format!("içeriği tam olarak '{v}' olan kaydı arar."),
    };
    format!("'{v}' burada joker değil, {what}")
}

/// Yalniz tek bir amaca ayrilmis TXT adi mi: `_dmarc`, `_mta-sts`, `_smtp._tls`,
/// `<secici>._domainkey` (alt alan adli bicimleri dahil). Bu adlardaki her TXT ayni isin
/// kaydidir; "hangisi = fark etmez" ilgisiz bir kaydi ezmez.
///
/// Ad, motorun yorumladigi gibi okunur: kacisli glob (`[_]dmarc`) literal'e cevrilir, sondaki
/// nokta (mutlak ad `_dmarc.ornek.com.`) yok sayilir, yer tutucu (`{match.sub}`) icindeki
/// noktalar etiket ayirmaz. Ilk etiket yer tutucu iceriyorsa (`{match.sub}._domainkey`) neye
/// genisleyecegi bilinmez: `false` (temkinli).
pub fn single_purpose_txt_name(name: &str) -> bool {
    let Some(lit) = glob_literal(name.trim()) else {
        return false; // kacissiz desen (`*`, `?`): somut ad degil
    };
    let n = lit.trim_end_matches('.').to_ascii_lowercase();
    let mut labels = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (i, c) in n.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            '.' if depth == 0 => {
                labels.push(&n[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    labels.push(&n[start..]);
    let first = labels[0];
    let second = labels.get(1).copied().unwrap_or("");
    if first.contains('{') {
        return false;
    }
    matches!(first, "_dmarc" | "_mta-sts")
        || (first == "_smtp" && second == "_tls")
        || (second == "_domainkey" && !first.is_empty() && !first.contains(['*', '?', '[', ']']))
}

/// TXT/SPF iceriginin `v=ETIKET` on eki (yazildigi bicimde): `v=DMARC1; p=none` -> `v=DMARC1`,
/// `v=spf1 -all` -> `v=spf1`. Etiket ilk `;` ya da bosluga kadardir; yer tutucu iceremez.
pub fn txt_tag(content: &str) -> Option<String> {
    let c = normalize_content("TXT", content);
    let first = c
        .split(|ch: char| ch == ';' || ch.is_whitespace())
        .next()?
        .trim();
    let ok = first.len() > 2
        && first.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("v="))
        && !first.contains(['{', '}']);
    ok.then(|| first.to_string())
}

/// `select`, `tag` (`v=DMARC1`) ile baslayan HER kaydi kapsiyor mu? Regex icin bilinemez
/// (kapsiyor sayilir); exact hicbir zaman kapsamaz (tek bir degeri secer).
pub fn select_covers_tag(m: &MatchExpr, tag: &str) -> bool {
    // `v=DMARC1;` de etiketin tamamini kapsar.
    let mut v = normalize_content("TXT", &m.value)
        .trim_end_matches(|c: char| c == ';' || c.is_whitespace())
        .to_string();
    let mut t = tag.trim().to_string();
    if !m.case_sensitive {
        v = v.to_lowercase();
        t = t.to_lowercase();
    }
    match m.mode {
        MatchMode::Any | MatchMode::Regex => true,
        MatchMode::Prefix => !v.is_empty() && t.starts_with(&v),
        MatchMode::Contains => !v.is_empty() && t.contains(&v),
        MatchMode::Exact => false,
    }
}

fn mode_name(m: MatchMode) -> &'static str {
    match m {
        MatchMode::Any => "any",
        MatchMode::Exact => "exact",
        MatchMode::Prefix => "prefix",
        MatchMode::Contains => "contains",
        MatchMode::Regex => "regex",
    }
}

fn quantifier_name(q: Quantifier) -> &'static str {
    match q {
        Quantifier::Any => "any",
        Quantifier::All => "all",
        Quantifier::None => "none",
    }
}

fn regex_pattern(m: &MatchExpr) -> String {
    if m.case_sensitive {
        m.value.clone()
    } else {
        format!("(?i){}", m.value)
    }
}

/// Derlenmis regex onbellegi (desen -> regex; derlenemeyenler None).
fn cached_regex(pattern: &str) -> Option<regex::Regex> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, Option<regex::Regex>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut g = cache.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(r) = g.get(pattern) {
        return r.clone();
    }
    let r = regex::Regex::new(pattern).ok();
    g.insert(pattern.to_string(), r.clone());
    r
}

impl ZoneSelector {
    pub fn matches(&self, zone_name: &str, zone_status: &str) -> bool {
        if self.active_only && !zone_status.trim().eq_ignore_ascii_case("active") {
            return false;
        }
        let name = crate::model::normalize_name(zone_name);
        let hit = |globs: &[String]| {
            globs
                .iter()
                .filter_map(|g| build_glob(g).ok())
                .any(|m| m.is_match(&name))
        };
        if hit(&self.exclude) {
            return false;
        }
        self.include.is_empty() || hit(&self.include)
    }
}

impl MatchExpr {
    pub fn exact(v: &str) -> Self {
        MatchExpr {
            mode: MatchMode::Exact,
            value: v.into(),
            case_sensitive: false,
        }
    }

    /// `record_type` normalizasyonu ile `content` eslesiyor mu?
    pub fn matches(&self, record_type: &str, content: &str) -> bool {
        match self.mode {
            MatchMode::Any => true,
            MatchMode::Regex => {
                let c = normalize_content(record_type, content);
                cached_regex(&regex_pattern(self)).is_some_and(|r| r.is_match(&c))
            }
            MatchMode::Exact | MatchMode::Prefix | MatchMode::Contains => {
                let mut c = normalize_content(record_type, content);
                let mut v = normalize_content(record_type, &self.value);
                if !self.case_sensitive {
                    c = c.to_lowercase();
                    v = v.to_lowercase();
                }
                match self.mode {
                    MatchMode::Exact => c == v,
                    MatchMode::Prefix => c.starts_with(&v),
                    _ => c.contains(&v),
                }
            }
        }
    }

    /// Regex modunda yakalama gruplari (`{1}`..`{9}` icin; normalize icerik uzerinde).
    /// Grup 1'den baslar; katilmayan grup bos metin. Regex degilse ya da eslesmezse None.
    pub fn captures(&self, record_type: &str, content: &str) -> Option<Vec<String>> {
        if self.mode != MatchMode::Regex {
            return None;
        }
        let c = normalize_content(record_type, content);
        let re = cached_regex(&regex_pattern(self))?;
        let caps = re.captures(&c)?;
        Some(
            (1..caps.len())
                .map(|i| {
                    caps.get(i)
                        .map(|m| m.as_str().to_string())
                        .unwrap_or_default()
                })
                .collect(),
        )
    }

    /// `value` icindeki yer tutucular islenmis kopya (regex modunda degerler kacislanir).
    pub fn rendered(&self, vars: &PlaceholderVars) -> MatchExpr {
        let esc = if self.mode == MatchMode::Regex {
            Escape::Regex
        } else {
            Escape::None
        };
        MatchExpr {
            mode: self.mode,
            value: render_placeholders(&self.value, vars, esc),
            case_sensitive: self.case_sensitive,
        }
    }

    pub fn describe(&self) -> String {
        let cs = if self.case_sensitive && self.mode != MatchMode::Any {
            " (harf duyarli)"
        } else {
            ""
        };
        match self.mode {
            MatchMode::Any => "herhangi".into(),
            MatchMode::Regex => format!("regex /{}/{cs}", self.value),
            m => format!("{} \"{}\"{cs}", mode_name(m), self.value),
        }
    }
}

// ---------------------------------------------------------------------------
// Isim desenleri

/// Kayit isim deseni (kosul adi, replace/delete adi).
#[derive(Debug, Clone)]
pub enum NamePattern {
    /// Zone'daki her isim (`*`).
    Any,
    /// Tam isim (FQDN, kucuk harf, noktasiz) — `@`, `www`, `x.ornek.com.` ...
    Exact(String),
    /// Glob; `absolute` ise FQDN'e, degilse zone'a goreli isme (apex = `@`) uygulanir.
    Glob {
        matcher: globset::GlobMatcher,
        absolute: bool,
    },
    /// Derlenemeyen glob (validate yakalar) — hicbir seyle eslesmez.
    Invalid,
}

/// Eski bicim isimlerini literal yapar: `*` `?` `[` `]` -> `[*]` `[?]` `[[]` `[]]`.
fn legacy_literal(name: &str) -> String {
    let mut o = String::with_capacity(name.len());
    for c in name.chars() {
        match c {
            '*' | '?' | '[' | ']' => {
                o.push('[');
                o.push(c);
                o.push(']');
            }
            c => o.push(c),
        }
    }
    o
}

/// Kacisli ama desen olmayan ismi literal metne cevirir: `[*]` -> `*`, `[*].mail` -> `*.mail`.
/// Kacissiz desen karakteri (`*`, `?`, cok karakterli `[...]`) varsa `None`.
pub fn glob_literal(name: &str) -> Option<String> {
    let mut out = String::with_capacity(name.len());
    let mut it = name.chars();
    while let Some(c) = it.next() {
        match c {
            '*' | '?' => return None,
            '[' => {
                let a = it.next()?;
                if it.next()? != ']' {
                    return None;
                }
                out.push(a);
            }
            c => out.push(c),
        }
    }
    Some(out)
}

/// Desen karakteri (`*`, `?`, `[`) iceriyor mu?
pub fn is_name_pattern(name: &str) -> bool {
    name.contains(['*', '?', '['])
}

/// Yer tutucu (`{...}`) gruplarini silinmis metin (desen kontrolu icin).
fn strip_placeholders(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        match rest[i..].find('}') {
            Some(j) => rest = &rest[i + j + 1..],
            None => {
                out.push_str(&rest[i..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

impl NamePattern {
    /// `pat`'i `zone` icin cozer.
    pub fn parse(pat: &str, zone: &str) -> NamePattern {
        let p = pat.trim();
        if p == "*" {
            return NamePattern::Any;
        }
        if !is_name_pattern(p) {
            return NamePattern::Exact(resolve_name(p, zone));
        }
        if let Some(lit) = glob_literal(p) {
            // yalniz kacisli karakterler: tek somut isim (orn. "[*]" = joker kayit)
            return NamePattern::Exact(resolve_name(&lit, zone));
        }
        let zone_n = normalize_name(zone);
        let lower = p.to_ascii_lowercase();
        let (glob, absolute) = if let Some(s) = lower.strip_suffix('.') {
            (s.to_string(), true)
        } else if !zone_n.is_empty() && lower.ends_with(&format!(".{zone_n}")) {
            (lower.clone(), true)
        } else {
            (lower.clone(), false)
        };
        match build_glob(&glob) {
            Ok(matcher) => NamePattern::Glob { matcher, absolute },
            Err(_) => NamePattern::Invalid,
        }
    }

    /// `record_name` (FQDN) bu desene uyuyor mu?
    pub fn matches(&self, record_name: &str, zone: &str) -> bool {
        match self {
            NamePattern::Any => true,
            NamePattern::Exact(f) => normalize_name(record_name) == *f,
            NamePattern::Glob { matcher, absolute } => {
                let fqdn = normalize_name(record_name);
                if *absolute {
                    matcher.is_match(&fqdn)
                } else {
                    matcher.is_match(relative_name(&fqdn, zone))
                }
            }
            NamePattern::Invalid => false,
        }
    }

    /// Tek bir somut isim mi (desen degil)?
    pub fn exact(&self) -> Option<&str> {
        match self {
            NamePattern::Exact(f) => Some(f),
            _ => None,
        }
    }
}

/// FQDN'in zone'a goreli hali: apex -> `@`, `www.ornek.com` -> `www`;
/// zone disindaysa sonda noktali mutlak isim.
pub fn relative_name(fqdn: &str, zone: &str) -> String {
    let f = normalize_name(fqdn);
    let z = normalize_name(zone);
    if f == z {
        return "@".into();
    }
    match f.strip_suffix(&format!(".{z}")) {
        Some(sub) if !z.is_empty() => sub.to_string(),
        _ => format!("{f}."),
    }
}

// ---------------------------------------------------------------------------
// Yer tutucular

/// Eslesen kaydin yer tutucu degerleri (`for_each`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatchVars {
    /// `{match.name}`: FQDN (kucuk harf, noktasiz).
    pub name: String,
    /// `{match.sub}`: zone'a goreli isim (apex `@`).
    pub sub: String,
    /// `{match.content}`: normalize icerik.
    pub content: String,
    /// `{match.type}`: buyuk harf tip.
    pub record_type: String,
}

impl MatchVars {
    pub fn from_record(r: &DnsRecord, zone: &str) -> Self {
        let name = normalize_name(&r.name);
        MatchVars {
            sub: relative_name(&name, zone),
            name,
            content: normalize_content(&r.record_type, &r.content),
            record_type: r.record_type.trim().to_ascii_uppercase(),
        }
    }
}

/// Yer tutucu degerleri.
#[derive(Debug, Clone, Default)]
pub struct PlaceholderVars {
    /// `{zone}`
    pub zone: String,
    /// `{match.*}` (sadece for_each)
    pub matched: Option<MatchVars>,
    /// `{old}` (sadece replace content)
    pub old: Option<String>,
    /// `{1}`..`{9}` (sadece regex select'li replace content)
    pub captures: Option<Vec<String>>,
}

impl PlaceholderVars {
    pub fn zone(zone: &str) -> Self {
        PlaceholderVars {
            zone: normalize_name(zone),
            ..Default::default()
        }
    }

    /// Dogrulama icin ornek degerler.
    fn sample() -> Self {
        PlaceholderVars {
            zone: "ornek.com".into(),
            matched: Some(MatchVars {
                name: "www.ornek.com".into(),
                sub: "www".into(),
                content: "1.2.3.4".into(),
                record_type: "A".into(),
            }),
            old: None,
            captures: None,
        }
    }

    fn lookup(&self, key: &str) -> Option<String> {
        match key {
            "zone" => Some(self.zone.clone()),
            "old" => self.old.clone(),
            k if k.starts_with("match.") => {
                let m = self.matched.as_ref()?;
                match k {
                    "match.name" => Some(m.name.clone()),
                    "match.sub" => Some(m.sub.clone()),
                    "match.content" => Some(m.content.clone()),
                    "match.type" => Some(m.record_type.clone()),
                    _ => None,
                }
            }
            k if is_capture_token(k) => {
                let caps = self.captures.as_ref()?;
                let n: usize = k.parse().ok()?;
                Some(caps.get(n - 1).cloned().unwrap_or_default())
            }
            _ => None,
        }
    }
}

/// Eklenen degerin kacislanmasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Escape {
    None,
    /// Regex desenine eklenecek deger (`regex::escape`).
    Regex,
    /// Isim desenine eklenecek deger (`*` `?` `[` literal olsun).
    Glob,
}

fn is_capture_token(k: &str) -> bool {
    k.len() == 1 && matches!(k.as_bytes()[0], b'1'..=b'9')
}

/// Metindeki `{...}` yer tutucu adlari.
fn placeholders_in(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(off) = s[i..].find('{') {
        let start = i + off;
        match s[start + 1..].find(['}', '{']) {
            Some(j) if s.as_bytes()[start + 1 + j] == b'}' => {
                out.push(&s[start + 1..start + 1 + j]);
                i = start + 2 + j;
            }
            Some(j) => i = start + 1 + j,
            None => break,
        }
    }
    out
}

/// Yer tutuculari tek geciste isler (eklenen degerler tekrar islenmez).
/// Bilinmeyen ya da degeri olmayan yer tutucular oldugu gibi kalir.
pub fn render_placeholders(template: &str, vars: &PlaceholderVars, esc: Escape) -> String {
    let mut out = String::with_capacity(template.len());
    let mut i = 0;
    let s = template;
    while let Some(off) = s[i..].find('{') {
        let start = i + off;
        out.push_str(&s[i..start]);
        let rest = &s[start + 1..];
        let end = rest.find(['}', '{']);
        match end {
            Some(j) if rest.as_bytes()[j] == b'}' => {
                let key = &rest[..j];
                match vars.lookup(key) {
                    Some(v) => {
                        out.push_str(&match esc {
                            Escape::None => v,
                            Escape::Regex => regex::escape(&v),
                            Escape::Glob => glob_escape(&v),
                        });
                    }
                    None => {
                        out.push('{');
                        out.push_str(key);
                        out.push('}');
                    }
                }
                i = start + 2 + j;
            }
            _ => {
                out.push('{');
                i = start + 1;
            }
        }
    }
    out.push_str(&s[i..]);
    out
}

fn glob_escape(v: &str) -> String {
    let mut o = String::with_capacity(v.len());
    for c in v.chars() {
        match c {
            '*' | '?' | '[' | ']' | '{' | '}' => {
                o.push('[');
                o.push(c);
                o.push(']');
            }
            c => o.push(c),
        }
    }
    o
}

// ---------------------------------------------------------------------------
// Kosul degerlendirme

/// Kosulun tek zone'daki sonucu.
#[derive(Debug, Clone)]
pub struct CondEval<'r> {
    pub ok: bool,
    /// Insan-okur aciklama, orn. "MX @ any exact \"x\": EVET [x]".
    pub desc: String,
    /// Icerigi eslesen kayitlar (girdi sirasinda) — for_each bunlar uzerinde doner.
    pub hits: Vec<&'r DnsRecord>,
    /// Bulunan kayitlar (aciklamadaki koseli parantez ici).
    pub listed: String,
}

impl Condition {
    /// `records`: zone'daki TUM kayitlar (veya en azindan bu tipteki kayitlar).
    /// Donus: (saglandi_mi, aciklama) — aciklama TUI/log icin, orn. "MX @ = mail.example.net".
    pub fn evaluate(&self, zone_name: &str, records: &[DnsRecord]) -> (bool, String) {
        let e = self.evaluate_detail(zone_name, records);
        (e.ok, e.desc)
    }

    /// [`evaluate`](Self::evaluate) + eslesen kayitlar.
    pub fn evaluate_detail<'r>(&self, zone_name: &str, records: &'r [DnsRecord]) -> CondEval<'r> {
        let vars = PlaceholderVars::zone(zone_name);
        let name = render_placeholders(&self.name, &vars, Escape::Glob);
        let pattern = NamePattern::parse(&name, zone_name);
        let content = self.content.rendered(&vars);
        let found: Vec<&DnsRecord> = records
            .iter()
            .filter(|r| {
                same_type(&r.record_type, &self.record_type) && pattern.matches(&r.name, zone_name)
            })
            .collect();
        let hits: Vec<&DnsRecord> = found
            .iter()
            .copied()
            .filter(|r| content.matches(&r.record_type, &r.content))
            .collect();
        let ok = match self.quantifier {
            Quantifier::Any => !hits.is_empty(),
            Quantifier::All => !found.is_empty() && hits.len() == found.len(),
            Quantifier::None => hits.is_empty(),
        };
        let listed = if found.is_empty() {
            "kayıt yok".to_string()
        } else {
            const MAX: usize = 8;
            let single = pattern.exact().is_some();
            let mut v: Vec<String> = found
                .iter()
                .take(MAX)
                .map(|r| {
                    let c = normalize_content(&r.record_type, &r.content);
                    if single {
                        c
                    } else {
                        format!("{}={c}", relative_name(&r.name, zone_name))
                    }
                })
                .collect();
            if found.len() > MAX {
                v.push(format!("… (+{})", found.len() - MAX));
            }
            v.join(", ")
        };
        let desc = format!(
            "{} {} {} {}: {} [{listed}]",
            self.record_type.to_ascii_uppercase(),
            display_name(&self.name),
            quantifier_name(self.quantifier),
            content.describe(),
            if ok { "EVET" } else { "HAYIR" },
        );
        CondEval {
            ok,
            desc,
            hits,
            listed,
        }
    }
}

/// Goreli ismi FQDN'e cevirir (desen YORUMLANMAZ; somut isimler icin):
/// - `@` veya bos  -> zone
/// - `x.` (sonda nokta) -> `x` (mutlak)
/// - zone'a esit veya `.zone` ile biten -> oldugu gibi
/// - diger -> `x.zone`
///
/// Sonuc kucuk harf, sondaki nokta yok.
pub fn resolve_name(name: &str, zone: &str) -> String {
    let zone = normalize_name(zone);
    let n = name.trim();
    if n.is_empty() || n == "@" {
        return zone;
    }
    if n.ends_with('.') {
        return normalize_name(n);
    }
    let lower = n.to_ascii_lowercase();
    if zone.is_empty() || lower == zone || lower.ends_with(&format!(".{zone}")) {
        return lower;
    }
    format!("{lower}.{zone}")
}

/// `{zone}` yer tutucusunu degistirir.
pub fn render_content(template: &str, zone: &str) -> String {
    render_placeholders(
        template,
        &PlaceholderVars {
            zone: zone.to_string(),
            ..Default::default()
        },
        Escape::None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(t: &str, name: &str, content: &str) -> DnsRecord {
        DnsRecord {
            id: format!("{t}-{name}-{content}"),
            record_type: t.into(),
            name: name.into(),
            content: content.into(),
            ttl: 1,
            proxied: None,
            priority: None,
            comment: None,
            extra: Default::default(),
        }
    }

    #[test]
    fn resolve_name_rules() {
        assert_eq!(resolve_name("@", "Example.COM"), "example.com");
        assert_eq!(resolve_name("", "example.com"), "example.com");
        assert_eq!(resolve_name("_dmarc", "example.com"), "_dmarc.example.com");
        assert_eq!(resolve_name("_DMARC", "example.com."), "_dmarc.example.com");
        assert_eq!(
            resolve_name("mail.example.com", "example.com"),
            "mail.example.com"
        );
        assert_eq!(resolve_name("Example.com", "example.com"), "example.com");
        assert_eq!(resolve_name("other.net.", "example.com"), "other.net");
        // "badexample.com" zone'un alt alani degildir
        assert_eq!(
            resolve_name("badexample.com", "example.com"),
            "badexample.com.example.com"
        );
        assert_eq!(resolve_name("*", "example.com"), "*.example.com");
    }

    #[test]
    fn name_patterns() {
        let z = "ornek.com";
        let m = |p: &str, n: &str| NamePattern::parse(p, z).matches(n, z);
        // @ = apex
        assert!(m("@", "ornek.com"));
        assert!(!m("@", "www.ornek.com"));
        // * = her isim (apex dahil)
        assert!(m("*", "ornek.com"));
        assert!(m("*", "a.b.ornek.com"));
        // goreli tam isim
        assert!(m("www", "WWW.ornek.com."));
        assert!(!m("www", "www2.ornek.com"));
        // glob (goreli)
        assert!(m("*.mail", "a.mail.ornek.com"));
        assert!(!m("*.mail", "mail.ornek.com"));
        assert!(m("srv-*", "srv-1.ornek.com"));
        assert!(!m("srv-*", "web-1.ornek.com"));
        assert!(m("srv-?", "srv-2.ornek.com"));
        // glob (zone ile biten / sonda nokta = mutlak)
        assert!(m("*.ornek.com", "x.ornek.com"));
        assert!(m("*.ornek.com.", "x.ornek.com"));
        assert!(!m("*.baska.net.", "x.ornek.com"));
        // sonda nokta mutlak tam isim
        assert!(m("www.ornek.com.", "www.ornek.com"));
        // literal joker kayit
        assert!(m("[*]", "*.ornek.com"));
        assert!(!m("[*]", "www.ornek.com"));
        assert_eq!(relative_name("ornek.com", z), "@");
        assert_eq!(relative_name("A.B.Ornek.com.", z), "a.b");
        assert_eq!(relative_name("x.baska.net", z), "x.baska.net.");
    }

    #[test]
    fn placeholders_render_single_pass() {
        let vars = PlaceholderVars {
            zone: "ornek.com".into(),
            matched: Some(MatchVars {
                name: "www.ornek.com".into(),
                sub: "www".into(),
                content: "{zone}*1.2".into(),
                record_type: "A".into(),
            }),
            old: Some("eski".into()),
            captures: Some(vec!["g1".into()]),
        };
        let r = |t: &str, e: Escape| render_placeholders(t, &vars, e);
        assert_eq!(r("mx.{zone}", Escape::None), "mx.ornek.com");
        // eklenen deger tekrar islenmez
        assert_eq!(r("{match.content}", Escape::None), "{zone}*1.2");
        assert_eq!(r("{match.sub}-{match.type}", Escape::None), "www-A");
        assert_eq!(r("{match.name}", Escape::None), "www.ornek.com");
        assert_eq!(r("{old}/{1}/{2}", Escape::None), "eski/g1/");
        assert_eq!(r("{bilinmeyen} {", Escape::None), "{bilinmeyen} {");
        assert_eq!(r("{{zone}}", Escape::None), "{ornek.com}");
        assert_eq!(r("{match.content}", Escape::Regex), r"\{zone\}\*1\.2");
        assert_eq!(r("{match.content}", Escape::Glob), "[{]zone[}][*]1.2");
        assert_eq!(render_content("a.{zone}.{x}", "b.com"), "a.b.com.{x}");
        assert_eq!(
            placeholders_in("a {zone} {match.sub} {{x} }"),
            vec!["zone", "match.sub", "x"]
        );
        assert_eq!(strip_placeholders("{match.sub}.x*"), ".x*");
    }

    #[test]
    fn match_expr_modes() {
        let m = MatchExpr::exact("mail.example.net");
        assert!(m.matches("MX", "Mail.Example.NET."));
        assert!(m.matches("mx", "mail.example.net"));
        assert!(!m.matches("MX", "mail2.example.net"));

        let p = MatchExpr {
            mode: MatchMode::Prefix,
            value: "v=DMARC1".into(),
            case_sensitive: false,
        };
        assert!(p.matches("TXT", "\"v=dmarc1; p=none\""));
        assert!(!p.matches("TXT", "\"v=spf1 -all\""));
        let pcs = MatchExpr {
            case_sensitive: true,
            ..p.clone()
        };
        assert!(!pcs.matches("TXT", "v=dmarc1; p=none"));

        let c = MatchExpr {
            mode: MatchMode::Contains,
            value: "p=reject".into(),
            case_sensitive: false,
        };
        assert!(c.matches("TXT", "\"v=DMARC1; \" \"p=REJECT\""));

        let r = MatchExpr {
            mode: MatchMode::Regex,
            value: r"^v=dmarc1;.*p=(none|quarantine)".into(),
            case_sensitive: false,
        };
        assert!(r.matches("TXT", "\"v=DMARC1; p=none\""));
        assert!(!r.matches("TXT", "v=DMARC1; p=reject"));
        assert_eq!(
            r.captures("TXT", "\"v=DMARC1; p=none\""),
            Some(vec!["none".to_string()])
        );
        assert_eq!(r.captures("TXT", "v=spf1"), None);
        assert_eq!(m.captures("MX", "mail.example.net"), None);
        let bad = MatchExpr {
            mode: MatchMode::Regex,
            value: "(".into(),
            case_sensitive: false,
        };
        assert!(!bad.matches("TXT", "("));

        assert!(MatchExpr::default().matches("A", "1.2.3.4"));
        assert_eq!(MatchExpr::default().describe(), "herhangi");
        assert_eq!(m.describe(), "exact \"mail.example.net\"");
    }

    #[test]
    fn zone_selector() {
        let s = ZoneSelector {
            include: vec!["*.com.tr".into(), "Ornek.com".into()],
            exclude: vec!["test.*".into()],
            active_only: true,
        };
        assert!(s.matches("abc.com.tr", "active"));
        assert!(s.matches("ornek.com", "active"));
        assert!(s.matches("ORNEK.COM", "active"));
        assert!(!s.matches("abc.com.tr", "pending"));
        assert!(!s.matches("test.com.tr", "active"));
        assert!(!s.matches("abc.net", "active"));
        let all = ZoneSelector {
            include: vec![],
            exclude: vec![],
            active_only: false,
        };
        assert!(all.matches("x.y", "pending"));
        assert!(ZoneSelector::default().matches("a.b", "active"));
    }

    #[test]
    fn condition_quantifiers() {
        let recs = vec![
            rec("MX", "a.com", "mail.example.net"),
            rec("MX", "a.com", "yedek.mx.net"),
            rec("TXT", "a.com", "x"),
        ];
        let mut c = Condition {
            record_type: "mx".into(),
            name: "@".into(),
            content: MatchExpr::exact("mail.example.net"),
            quantifier: Quantifier::Any,
        };
        let (ok, d) = c.evaluate("a.com", &recs);
        assert!(ok);
        assert!(d.contains("EVET"), "{d}");
        assert!(d.contains("yedek.mx.net"), "{d}");
        c.quantifier = Quantifier::All;
        assert!(!c.evaluate("a.com", &recs).0);
        c.quantifier = Quantifier::None;
        assert!(!c.evaluate("a.com", &recs).0);
        assert!(c.evaluate("b.com", &recs).0);
        c.quantifier = Quantifier::All;
        // kayit yoksa All saglanmaz
        let (ok, d) = c.evaluate("b.com", &recs);
        assert!(!ok);
        assert!(d.contains("kayıt yok"), "{d}");
    }

    #[test]
    fn condition_star_name_lists_names_and_hits() {
        let recs = vec![
            rec("A", "a.com", "1.2.3.4"),
            rec("A", "www.a.com", "1.2.3.4"),
            rec("A", "api.a.com", "9.9.9.9"),
        ];
        let c = Condition {
            record_type: "A".into(),
            name: "*".into(),
            content: MatchExpr::exact("1.2.3.4"),
            quantifier: Quantifier::Any,
        };
        let e = c.evaluate_detail("a.com", &recs);
        assert!(e.ok);
        assert_eq!(e.hits.len(), 2);
        assert!(e.desc.contains("@=1.2.3.4"), "{}", e.desc);
        assert!(e.desc.contains("api=9.9.9.9"), "{}", e.desc);
        // {zone} kosul degerinde
        let c2 = Condition {
            record_type: "CNAME".into(),
            name: "www".into(),
            content: MatchExpr::exact("{zone}"),
            quantifier: Quantifier::Any,
        };
        let recs = vec![rec("CNAME", "www.a.com", "a.com.")];
        assert!(c2.evaluate("a.com", &recs).0);
    }

    fn manifest_path(p: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(p)
    }

    #[test]
    fn load_ornek_job_legacy_normalized() {
        let job = Job::load(&manifest_path("jobs/dmarc-standart.toml")).expect("job yuklenmeli");
        assert_eq!(job.account, "ornek");
        assert_eq!(job.rules.len(), 1);
        let r = &job.rules[0];
        assert!(r.enabled && r.name.is_empty() && r.zones.is_none());
        assert_eq!(r.join, CondJoin::All);
        assert_eq!(r.conditions.len(), 1);
        assert_eq!(r.actions.len(), 1);
        assert!(r.actions[0].summary().starts_with("upsert TXT _dmarc"));
        assert!(!job.labels_rules());
        // TOML roundtrip: hep [[rules]] bicimi yazilir
        let t = job.to_toml().unwrap();
        assert!(t.contains("[[rules]]"), "{t}");
        assert!(t.contains("[[rules.conditions]]"), "{t}");
        assert!(t.contains("[[rules.actions]]"), "{t}");
        assert!(!t.contains("\n[[conditions]]"), "{t}");
        assert!(!t.contains("for_each"), "{t}");
        let back: Job = toml::from_str(&t).unwrap();
        back.validate().unwrap();
        assert_eq!(
            back.rules[0].actions[0].summary(),
            job.rules[0].actions[0].summary()
        );
        assert_eq!(back.to_toml().unwrap(), t);
    }

    #[test]
    fn all_repo_jobs_load_and_roundtrip() {
        let dir = manifest_path("jobs");
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            let j = Job::load(&p).unwrap_or_else(|e| panic!("{}: {e:#}", p.display()));
            let back: Job = toml::from_str(&j.to_toml().unwrap()).unwrap();
            back.validate().unwrap();
            assert_eq!(back.rules.len(), j.rules.len());
            n += 1;
        }
        assert!(n >= 4, "jobs/ altinda en az 4 ornek bekleniyordu");
    }

    #[test]
    fn legacy_and_rules_together_rejected() {
        let src = r#"
name = "x"
account = "p"
[[conditions]]
type = "MX"
[[rules]]
name = "r"
"#;
        let e = toml::from_str::<Job>(src).unwrap_err().to_string();
        assert!(e.contains("birlikte kullanilamaz"), "{e}");
    }

    #[test]
    fn rules_defaults() {
        let src = r#"
name = "x"
account = "p"
[[rules]]
[[rules]]
name = "iki"
enabled = false
match = "any"
zones = { include = ["*.com.tr"] }
"#;
        let j: Job = toml::from_str(src).unwrap();
        j.validate().unwrap();
        assert_eq!(j.rules.len(), 2);
        assert!(j.rules[0].enabled);
        assert_eq!(j.rules[0].join, CondJoin::All);
        assert!(j.rules[0].zones.is_none());
        assert!(!j.rules[1].enabled);
        assert_eq!(j.rules[1].join, CondJoin::Any);
        assert_eq!(j.rules[1].zones.as_ref().unwrap().include, vec!["*.com.tr"]);
        assert!(j.labels_rules());
        assert_eq!(j.rules[1].label(1), "Kural 2 'iki'");
        assert_eq!(j.rules[0].label(0), "Kural 1");
        // kapsam: kural 2 kapali -> sadece job.zones
        assert!(j.in_scope("a.net", "active"));
        let t = j.to_toml().unwrap();
        let back: Job = toml::from_str(&t).unwrap();
        assert_eq!(back.rules[1].zones, j.rules[1].zones);
        assert_eq!(back.rules[1].join, CondJoin::Any);
        assert!(!back.rules[1].enabled);
    }

    #[test]
    fn in_scope_union_of_rule_scopes() {
        let src = r#"
name = "x"
account = "p"
[zones]
include = ["a.com"]
[[rules]]
[[rules]]
zones = { include = ["*.com.tr"] }
"#;
        let j: Job = toml::from_str(src).unwrap();
        assert!(j.in_scope("a.com", "active"));
        assert!(j.in_scope("x.com.tr", "active"));
        assert!(!j.in_scope("b.com", "active"));
    }

    #[test]
    fn load_reports_unknown_field_with_path() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("kotu.toml");
        std::fs::write(&p, "name = \"x\"\naccount = \"y\"\nbilinmeyen = 1\n").unwrap();
        let e = format!("{:#}", Job::load(&p).unwrap_err());
        assert!(e.contains("kotu.toml"), "{e}");
        assert!(e.contains("bilinmeyen"), "{e}");
    }

    #[test]
    fn validate_rejects_dangerous_and_invalid() {
        let src = r#"
name = ""
account = "p"
[zones]
include = ["[bad"]
[[conditions]]
type = "MXX"
content = { mode = "regex", value = "(" }
[[actions]]
kind = "delete"
type = "TXT"
name = "_dmarc"
select = { mode = "any" }
[[actions]]
kind = "upsert"
type = "TXT"
name = "x"
content = "y"
proxied = true
[[actions]]
kind = "replace"
type = "mx"
select = { mode = "exact", value = "" }
content = "a"
ttl = 5
"#;
        let job: Job = toml::from_str(src).unwrap();
        let e = job.validate().unwrap_err().to_string();
        for needle in [
            "`name`: boş olamaz",
            "zones.include: geçersiz desen",
            "Kural 1, Koşul 1: bilinmeyen kayıt tipi `MXX`",
            "Kural 1, Koşul 1: content: regex derlenemedi",
            "Kural 1, Eylem 1: tüm kayıtları silmek/değiştirmek için `select` açıkça belirtilmeli",
            "Kural 1, Eylem 2: `proxied` sadece",
            "Kural 1, Eylem 3: select: `exact` modunda değer (`value`) boş olamaz",
            "Kural 1, Eylem 3: geçersiz ttl 5",
            // Eylem 2: TXT `x`'te select yazılmamış (örtük any) → ilgisiz TXT'leri ezerdi.
            "Kural 1, Eylem 2: TXT/SPF upsert'te `select` açıkça belirtilmeli",
            "geçersiz (9 sorun)",
        ] {
            assert!(e.contains(needle), "'{needle}' bekleniyordu:\n{e}");
        }
        // yapisal liste
        let is = job.issues();
        assert_eq!(is[0].loc, IssueLoc::Name);
        assert!(is
            .iter()
            .any(|i| i.loc == IssueLoc::Action { rule: 1, action: 2 }));
    }

    #[test]
    fn validate_upsert_select_any_guards() {
        let mk_at = |t: &str, name: &str, dup: &str, sel: &str| {
            let src = format!(
                "name = \"x\"\naccount = \"p\"\n[[actions]]\nkind = \"upsert\"\ntype = \"{t}\"\n\
                 name = \"{name}\"\ncontent = \"v\"\non_duplicates = \"{dup}\"\n{sel}"
            );
            toml::from_str::<Job>(&src).unwrap().validate()
        };
        let mk = |t: &str, dup: &str, sel: &str| mk_at(t, "@", dup, sel);
        let any = "select = { mode = \"any\" }";
        // @'da TXT/SPF select YAZILMAMIS (ortuk any): HATA — CLI'da uyari yok, sessizce
        // dogrulama TXT'sini ezerdi (a25dc5c gerilemesi).
        for (t, dup) in [
            ("TXT", "conflict"),
            ("TXT", "update_all"),
            ("txt", "conflict"),
            ("SPF", "conflict"),
        ] {
            let e = mk(t, dup, "").unwrap_err().to_string();
            assert!(e.contains("`select` açıkça belirtilmeli"), "{t}/{dup}: {e}");
            assert!(e.contains("mode = \"any\""), "kaçış kapısı iletide: {e}");
        }
        for name in ["www", "_spf", "x._dmarc", "{match.sub}._domainkey"] {
            let e = mk_at("TXT", name, "conflict", "").unwrap_err().to_string();
            assert!(e.contains("`select` açıkça belirtilmeli"), "{name}: {e}");
        }
        // Acikca yazilmis any serbest (bilincli secim; TUI uyarir).
        assert!(mk("TXT", "conflict", any).is_ok());
        assert!(mk("TXT", "update_all", any).is_ok());
        // Tek amacli adlarda yazilmamis select = any, serbest.
        assert!(mk_at("TXT", "_dmarc", "conflict", "").is_ok());
        assert!(mk_at("TXT", "s1._domainkey", "update_all", "").is_ok());
        // TXT disinda ortuk any serbest.
        assert!(mk("A", "conflict", "").is_ok());
        // collapse + any: @'da (TXT ya da baska tip) HATA kalir — SPF/dogrulama TXT'leri silinirdi.
        let e = mk("TXT", "collapse", any).unwrap_err().to_string();
        assert!(e.contains("collapse ile select=any"), "{e}");
        assert!(e.contains("`_dmarc`"), "serbest adlar iletide: {e}");
        let e = mk("SPF", "collapse", any).unwrap_err().to_string();
        assert!(e.contains("collapse ile select=any"), "{e}");
        let e = mk("A", "collapse", "").unwrap_err().to_string();
        assert!(e.contains("collapse ile select=any"), "{e}");
        assert!(mk("A", "conflict", "").is_ok());
        assert!(mk("A", "update_all", "").is_ok());
        assert!(mk(
            "TXT",
            "collapse",
            "select = { mode = \"prefix\", value = \"v=spf1\" }"
        )
        .is_ok());
        // collapse + any yalniz tek amacli TXT adlarinda serbest
        for name in [
            "_dmarc",
            "_DMARC",
            "_dmarc.posta",
            "_dmarc.{zone}",
            "_mta-sts",
            "_smtp._tls",
            "s1._domainkey",
        ] {
            assert!(
                mk_at("TXT", name, "collapse", "").is_ok(),
                "{name}: {:?}",
                mk_at("TXT", name, "collapse", "")
            );
        }
        for name in ["www", "_spf", "_domainkey", "x._dmarc"] {
            let e = mk_at("TXT", name, "collapse", "").unwrap_err().to_string();
            assert!(e.contains("collapse ile select=any"), "{name}: {e}");
        }
        // Tek amacli ad yalniz TXT/SPF icin: _dmarc'ta A + collapse + any yine HATA
        let e = mk_at("A", "_dmarc", "collapse", "")
            .unwrap_err()
            .to_string();
        assert!(e.contains("collapse ile select=any"), "{e}");
    }

    #[test]
    fn single_purpose_txt_name_table() {
        for (name, want) in [
            ("_dmarc", true),
            ("_DMARC", true),
            (" _dmarc ", true),
            ("_dmarc.posta", true),       // alt alan adi: _dmarc.posta.<zone>
            ("_dmarc.ornek.com.", true),  // mutlak ad
            ("_dmarc.{zone}", true),      // yer tutucu sonda
            ("_dmarc.{match.sub}", true), // her kayit icin: alt alan adinin DMARC'i
            ("[_]dmarc", true),           // kacisli glob literal'e cevrilir
            ("_mta-sts", true),
            ("_mta-sts.posta", true),
            ("_smtp._tls", true),
            ("_smtp._tls.posta", true),
            ("s1._domainkey", true),
            ("google._domainkey.posta", true),
            ("S1._DomainKey.", true),
            ("@", false),
            ("", false),
            ("www", false),
            ("_spf", false),
            ("_smtp", false),
            ("_tls", false),
            ("_domainkey", false),
            ("._domainkey", false),
            ("x._dmarc", false), // DMARC dis rapor yetkisi: ilk etiket degil
            ("a.b._domainkey", false), // cok etiketli secici: temkinli
            ("*._domainkey", false), // desen
            ("[*]._domainkey", false), // literal '*' secici degil
            ("_dmarc*", false),  // desen (upsert'te zaten hata)
            ("{match.sub}", false), // neye genisleyecegi bilinmez
            ("{match.sub}._domainkey", false),
            ("{match.name}", false),
            ("x{zone}._domainkey", false),
            ("_dmarcx", false),
            ("dmarc", false),
        ] {
            assert_eq!(single_purpose_txt_name(name), want, "{name:?}");
        }
    }

    #[test]
    fn validate_delete_any_rejected() {
        let src = r#"
name = "sil"
account = "p"
[[actions]]
kind = "delete"
type = "txt"
select = {}
"#;
        let job: Job = toml::from_str(src).unwrap();
        let e = job.validate().unwrap_err().to_string();
        assert!(e.contains("`select` açıkça belirtilmeli"), "{e}");
    }

    fn v2(rules: &str) -> Result<(), String> {
        let src = format!("name = \"x\"\naccount = \"p\"\n{rules}");
        let j: Job = toml::from_str(&src).map_err(|e| e.to_string())?;
        j.validate().map_err(|e| e.to_string())
    }

    #[test]
    fn validate_for_each_and_placeholders() {
        // gecerli: for_each + {match.sub}
        v2(r#"
[[rules]]
[[rules.conditions]]
type = "A"
name = "*"
content = { mode = "exact", value = "1.2.3.4" }
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "{match.sub}"
content = "ip={match.content} zone={zone}"
select = { mode = "prefix", value = "ip=" }
for_each = 1
"#)
        .unwrap();

        // {match.*} for_each olmadan
        let e = v2(r#"
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "A"
name = "{match.sub}"
content = "1.1.1.1"
"#)
        .unwrap_err();
        assert!(
            e.contains("Kural 1, Eylem 1: `{match.sub}` yer tutucusu yalnızca `for_each` ile"),
            "{e}"
        );

        // for_each indeksi gecersiz, 0, olumsuz kosul
        let e = v2(r#"
[[rules]]
[[rules.conditions]]
type = "A"
quantifier = "none"
[[rules.actions]]
kind = "delete"
type = "A"
select = { mode = "exact", value = "1.1.1.1" }
for_each = 2
[[rules.actions]]
kind = "delete"
type = "A"
select = { mode = "exact", value = "1.1.1.1" }
for_each = 0
[[rules.actions]]
kind = "delete"
type = "A"
select = { mode = "exact", value = "1.1.1.1" }
for_each = 1
"#)
        .unwrap_err();
        assert!(
            e.contains("Kural 1, Eylem 1: `for_each` = 2 geçersiz: bu kuralda 1 koşul var"),
            "{e}"
        );
        assert!(
            e.contains("Kural 1, Eylem 2: `for_each` 1'den başlar"),
            "{e}"
        );
        assert!(
            e.contains("Kural 1, Eylem 3: `for_each` = 1 olumsuz (`none`)"),
            "{e}"
        );

        // bilinmeyen {match.x}, kosulda {match.*}
        let e = v2(r#"
[[rules]]
[[rules.conditions]]
type = "A"
name = "{match.sub}"
[[rules.actions]]
kind = "upsert"
type = "A"
name = "@"
content = "{match.ip}"
for_each = 1
"#)
        .unwrap_err();
        assert!(e.contains("bilinmeyen yer tutucu `{match.ip}`"), "{e}");
        assert!(
            e.contains("Kural 1, Koşul 1: `{match.sub}` yer tutucusu koşullarda kullanılamaz"),
            "{e}"
        );

        // upsert ismi desen olamaz
        let e = v2(r#"
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "A"
name = "srv-*"
content = "1.1.1.1"
"#)
        .unwrap_err();
        assert!(e.contains("upsert'te `name` somut olmalı"), "{e}");
    }

    #[test]
    fn validate_old_and_capture_placeholders() {
        let ok = r#"
[[rules]]
[[rules.actions]]
kind = "replace"
type = "TXT"
name = "@"
select = { mode = "regex", value = "^v=spf1 (.*) ~all$" }
content = "v=spf1 {1} -all ({old})"
"#;
        v2(ok).unwrap();
        let e = v2(&ok.replace("{1}", "{2}")).unwrap_err();
        assert!(
            e.contains("`{2}` geçersiz: select regex'inde 1 yakalama grubu var"),
            "{e}"
        );
        let e = v2(r#"
[[rules]]
[[rules.actions]]
kind = "replace"
type = "A"
select = { mode = "exact", value = "1.1.1.1" }
content = "{1}"
[[rules.actions]]
kind = "upsert"
type = "A"
name = "@"
content = "{old}"
"#)
        .unwrap_err();
        assert!(
            e.contains("Kural 1, Eylem 1: `{1}` yakalama grubu yalnızca select mode=regex"),
            "{e}"
        );
        assert!(
            e.contains("Kural 1, Eylem 2: `{old}` yalnızca replace eyleminin `content`"),
            "{e}"
        );
        // {zone} regex icinde derlenebilir (ornek zone ile)
        v2(r#"
[[rules]]
[[rules.conditions]]
type = "CNAME"
name = "www"
content = { mode = "regex", value = "^{zone}$" }
"#)
        .unwrap();
    }

    #[test]
    fn validate_rule_zones_and_name_globs() {
        let e = v2(r#"
[[rules]]
zones = { include = ["[x"] }
[[rules.conditions]]
type = "A"
name = "[bozuk"
"#)
        .unwrap_err();
        assert!(e.contains("Kural 1, zones.include: geçersiz desen"), "{e}");
        assert!(e.contains("Kural 1, Koşul 1: geçersiz isim deseni"), "{e}");
    }

    #[test]
    fn describe_tr_sentences() {
        let j: Job = toml::from_str(
            r#"
name = "x"
account = "p"
[[rules]]
name = "spf"
[[rules.conditions]]
type = "A"
name = "@"
content = { mode = "exact", value = "1.2.3.4" }
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "@"
content = "v=spf1 include:_spf.ornek.com include:_spf.google.com ~all"
select = { mode = "prefix", value = "v=spf1" }
"#,
        )
        .unwrap();
        let d = j.rules[0].describe_tr();
        assert!(
            d.starts_with("EĞER A kaydı (@) = 1.2.3.4 İSE → TXT @ kaydını \"v=spf1 "),
            "{d}"
        );
        assert!(d.contains("…\""), "{d}");
        assert!(d.contains("\"v=spf1\" ile başlayan"), "{d}");

        let mut r = Rule::new(
            vec![
                Condition {
                    record_type: "mx".into(),
                    name: "*".into(),
                    content: MatchExpr::exact("x"),
                    quantifier: Quantifier::All,
                },
                Condition {
                    record_type: "TXT".into(),
                    name: "_dmarc".into(),
                    content: MatchExpr {
                        mode: MatchMode::Prefix,
                        value: "v=DMARC1".into(),
                        case_sensitive: false,
                    },
                    quantifier: Quantifier::None,
                },
            ],
            vec![],
        );
        r.join = CondJoin::Any;
        r.enabled = false;
        r.zones = Some(ZoneSelector {
            include: vec!["*.com.tr".into()],
            exclude: vec![],
            active_only: true,
        });
        assert_eq!(
            r.describe_tr(),
            "[KAPALI] EĞER tüm MX kayıtları (herhangi bir isim) = x VEYA \"v=DMARC1\" ile başlayan TXT kaydı (_dmarc) YOK İSE → yalnızca rapor (değişiklik yapılmaz) [kapsam: *.com.tr]"
        );
        let del = Action::Delete {
            record_type: "a".into(),
            name: Some("*".into()),
            select: MatchExpr::exact("1.1.1.1"),
            for_each: Some(1),
        };
        assert_eq!(
            del.describe_tr(),
            "A (herhangi bir isim) kayıtlarından değeri 1.1.1.1 olan her birini sil — koşul 1 eşleşmelerinin her biri için"
        );
        assert_eq!(
            Rule::default().describe_tr(),
            "HER ALAN ADINDA → yalnızca rapor (değişiklik yapılmaz)"
        );
    }
}
