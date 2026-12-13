//! `JobDraft` v2 — kural düzenleyicinin (E1) taslağı. Spesifikasyon §3, §6.4.
//!
//! - `JobDraft { rules: Vec<RuleDraft> }`; her kural kapsam (isteğe bağlı), koşullar ve eylemler.
//! - Taslak **geçersiz değer tutabilir** (boş değer, sayı olmayan TTL, bozuk regex): hiçbir alan
//!   kilitlenmez. `to_job()` kesin kararı verir (`check()` hataları + `Job::issues()`).
//! - `from_job` eski biçimli dosyayı da okur (motor `rules[0]`'a taşır).
//! - `check()` saf fonksiyondur: parça düzeyinde hata (`✗`), uyarı (`⚠`), bilgi ve öneri
//!   düğmeleri ([`Fix`]) üretir; motorun iletisi (`IssueLoc`) TUI'nin bilmediği satırlarda da
//!   görünür (ikinci katman, §3.8).
//! - Parça kimlikleri ([`ChipId`]) cümle görünümü, tablo görünümü, pencereler ve yürüyüş
//!   tarafından ortak kullanılır.

use std::collections::BTreeSet;

use crate::job::{
    is_known_record_type, is_wildcard_misuse, select_covers_tag, single_purpose_txt_name, txt_tag,
    wildcard_misuse_text, Action, CondJoin, Condition, IssueLoc, Job, MatchExpr, MatchMode,
    OnDuplicates, OnMissing, Quantifier, Rule, ZoneSelector,
};

// ---------------------------------------------------------------------------
// Kimlikler
// ---------------------------------------------------------------------------

/// Koşul satırının parçaları.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CondField {
    Type,
    Name,
    Quant,
    Value,
}

/// Eylem satırının parçaları (ek ayarlar dahil).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ActField {
    Repeat,
    Kind,
    Type,
    Name,
    Content,
    Select,
    Missing,
    Dup,
    Ttl,
    Proxied,
    Priority,
    Comment,
}

/// İş sekmesinin parçaları.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum JobField {
    Name,
    Account,
    AccountId,
    Scope,
    Description,
}

/// Parça kimliği (bir kural içinde; İş parçaları kuraldan bağımsız).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ChipId {
    /// `EĞER [kapsam]`
    Scope,
    /// `[VE]/[VEYA]` (2. koşuldan itibaren; hepsi aynı alan)
    Join(usize),
    Cond(usize, CondField),
    Act(usize, ActField),
    /// Satır sonundaki `[…]` menüsü.
    Menu(RowRef),
    /// `[+ Koşul ekle]` (koşul yokken satır içi).
    AddCond,
    /// `[+ Eylem ekle]` (eylem yokken satır içi).
    AddAct,
    /// Kural adı (panel başlığı / Tablo görünümü).
    RuleName,
    /// Kural açık/kapalı.
    Enabled,
    Job(JobField),
}

/// Sorunun ya da parçanın satırı.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RowRef {
    Job,
    Scope,
    Cond(usize),
    Act(usize),
    /// Kartın tamamı (kural düzeyinde uyarı).
    Rule,
}

impl ChipId {
    /// Parçanın satırı.
    pub fn row(self) -> RowRef {
        match self {
            ChipId::Scope => RowRef::Scope,
            ChipId::Join(c) => RowRef::Cond(c),
            ChipId::Cond(c, _) => RowRef::Cond(c),
            ChipId::Act(a, _) => RowRef::Act(a),
            ChipId::Menu(r) => r,
            ChipId::AddCond => RowRef::Scope,
            ChipId::AddAct => RowRef::Rule,
            ChipId::RuleName | ChipId::Enabled => RowRef::Rule,
            ChipId::Job(_) => RowRef::Job,
        }
    }
}

/// Sorun düzeyi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Error,
    Warn,
    Info,
}

/// Öneri / düzeltme düğmesi (`[ Öneri: … ]`). Uygulanınca taslak değişir (geri alınabilir).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fix {
    /// AYARLA'da "hangisi" = `"<önek>" ile başlayan`.
    SelectPrefix { act: usize, prefix: String },
    /// "hangisi" = "değeri ne olursa" (her değer; `select = any`'nin serbest olduğu yerde).
    SelectAny { act: usize },
    /// Koşul değeri = "değeri ne olursa" (herhangi).
    CondAny { cond: usize },
    /// `for_each` ayarla (`None` = alan adı başına bir kez).
    ForEach { act: usize, cond: Option<usize> },
    /// AYARLA adında desen: "her kayıt için" + `{match.sub}`.
    ForEachSub { act: usize },
    /// Proxy ayarını kaldır.
    RemoveProxied { act: usize },
    /// Başka bir kurala git (0 tabanlı).
    GotoRule(usize),
}

impl Fix {
    pub fn label(&self) -> String {
        match self {
            Fix::SelectPrefix { prefix, .. } => format!("Öneri: \"{prefix}\" ile başlayan"),
            Fix::SelectAny { .. } => "Öneri: fark etmez".into(),
            Fix::CondAny { .. } => "Öneri: herhangi (değeri ne olursa)".into(),
            Fix::ForEach { cond: None, .. } => "Bir kez yap".into(),
            Fix::ForEach { cond: Some(c), .. } => format!("K{} için aç", c + 1),
            Fix::ForEachSub { .. } => "\"her kayıt için\" + {match.sub} yap".into(),
            Fix::RemoveProxied { .. } => "Proxy'yi kaldır".into(),
            Fix::GotoRule(r) => format!("Kural {}'e git", r + 1),
        }
    }

    /// Kurala uygular; `GotoRule` taslağı değiştirmez (false).
    pub fn apply(&self, r: &mut RuleDraft) -> bool {
        match self {
            Fix::SelectPrefix { act, prefix } => {
                if let Some(a) = r.acts.get_mut(*act) {
                    a.sel_mode = MatchMode::Prefix;
                    a.sel_value = prefix.clone();
                    a.sel_set = true;
                    return true;
                }
                false
            }
            Fix::SelectAny { act } => {
                if let Some(a) = r.acts.get_mut(*act) {
                    a.sel_mode = MatchMode::Any;
                    a.sel_value.clear();
                    a.sel_set = true;
                    return true;
                }
                false
            }
            Fix::CondAny { cond } => {
                if let Some(c) = r.conds.get_mut(*cond) {
                    c.mode = MatchMode::Any;
                    c.value.clear();
                    return true;
                }
                false
            }
            Fix::ForEach { act, cond } => {
                if let Some(a) = r.acts.get_mut(*act) {
                    a.for_each = cond.map(|c| c + 1);
                    return true;
                }
                false
            }
            Fix::ForEachSub { act } => {
                if r.conds.is_empty() {
                    return false;
                }
                if let Some(a) = r.acts.get_mut(*act) {
                    a.for_each = Some(1);
                    a.name = "{match.sub}".into();
                    return true;
                }
                false
            }
            Fix::RemoveProxied { act } => {
                if let Some(a) = r.acts.get_mut(*act) {
                    a.proxied = None;
                    return true;
                }
                false
            }
            Fix::GotoRule(_) => false,
        }
    }
}

/// Taslak sorunu (§3.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftIssue {
    /// 0 tabanlı kural (İş düzeyindeyse None).
    pub rule: Option<usize>,
    pub row: RowRef,
    pub chip: Option<ChipId>,
    pub level: Level,
    /// `✗ `/`⚠ ` öneki olmadan ileti.
    pub msg: String,
    /// Öneri düğmeleri (spesifikasyondaki `fix: Option<Fix>`'in genellemesi: "for_each geçersiz"
    /// satırında iki düğme vardır).
    pub fixes: Vec<Fix>,
}

impl DraftIssue {
    fn new(
        rule: Option<usize>,
        row: RowRef,
        chip: Option<ChipId>,
        level: Level,
        msg: impl Into<String>,
    ) -> Self {
        DraftIssue {
            rule,
            row,
            chip,
            level,
            msg: msg.into(),
            fixes: vec![],
        }
    }
    fn fix(mut self, f: Fix) -> Self {
        self.fixes.push(f);
        self
    }
    pub fn is_error(&self) -> bool {
        self.level == Level::Error
    }
}

// ---------------------------------------------------------------------------
// Taslak türleri
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActKind {
    Upsert,
    Replace,
    Delete,
}

impl ActKind {
    pub const ALL: [ActKind; 3] = [ActKind::Upsert, ActKind::Replace, ActKind::Delete];

    /// Teknik ad (TOML `kind`).
    pub fn label(self) -> &'static str {
        match self {
            ActKind::Upsert => "upsert",
            ActKind::Replace => "replace",
            ActKind::Delete => "delete",
        }
    }

    /// Ekrandaki ad (§3.1).
    pub fn label_tr(self) -> &'static str {
        match self {
            ActKind::Upsert => "AYARLA",
            ActKind::Replace => "DEĞİŞTİR",
            ActKind::Delete => "SİL",
        }
    }

    pub fn of(a: &Action) -> ActKind {
        match a {
            Action::Upsert { .. } => ActKind::Upsert,
            Action::Replace { .. } => ActKind::Replace,
            Action::Delete { .. } => ActKind::Delete,
        }
    }
}

/// Alan adı kapsamı (`ZoneSelector`'ün taslağı).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneDraft {
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub active_only: bool,
}

impl Default for ZoneDraft {
    fn default() -> Self {
        ZoneDraft::from_sel(&ZoneSelector::default())
    }
}

impl ZoneDraft {
    pub fn from_sel(z: &ZoneSelector) -> Self {
        ZoneDraft {
            include: z.include.clone(),
            exclude: z.exclude.clone(),
            active_only: z.active_only,
        }
    }

    pub fn to_sel(&self) -> ZoneSelector {
        let mut include: Vec<String> = self
            .include
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if include.is_empty() && self.include.is_empty() {
            include = vec!["*".into()];
        }
        ZoneSelector {
            include,
            exclude: self
                .exclude
                .iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            active_only: self.active_only,
        }
    }

    /// Tüm alan adları mı (`*`, hariç yok)?
    pub fn is_all(&self) -> bool {
        (self.include.is_empty() || self.include.iter().any(|g| g.trim() == "*"))
            && self.exclude.is_empty()
    }

    /// Yalnız somut adlar (desen yok) mı?
    pub fn concrete_names(&self) -> Option<Vec<String>> {
        if self.include.is_empty()
            || self
                .include
                .iter()
                .any(|g| g.contains(['*', '?', '[', '{']))
        {
            return None;
        }
        Some(self.include.iter().map(|s| s.trim().to_string()).collect())
    }
}

/// Koşul taslağı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CondDraft {
    pub rtype: String,
    pub name: String,
    pub quant: Quantifier,
    pub mode: MatchMode,
    pub value: String,
    pub case: bool,
    /// Boş zorunlu parçanın ipucu (`? eski IP`); başlangıç noktası verir.
    pub value_hint: String,
    pub type_hint: String,
}

impl Default for CondDraft {
    fn default() -> Self {
        CondDraft {
            rtype: "A".into(),
            name: "@".into(),
            quant: Quantifier::Any,
            mode: MatchMode::Exact,
            value: String::new(),
            case: false,
            value_hint: "değer".into(),
            type_hint: "tip".into(),
        }
    }
}

impl CondDraft {
    pub fn from_cond(c: &Condition) -> Self {
        CondDraft {
            rtype: c.record_type.clone(),
            name: c.name.clone(),
            quant: c.quantifier,
            mode: c.content.mode,
            value: c.content.value.clone(),
            case: c.content.case_sensitive,
            ..Default::default()
        }
    }

    pub fn to_cond(&self) -> Condition {
        Condition {
            record_type: self.rtype.trim().to_ascii_uppercase(),
            name: self.name.trim().to_string(),
            content: MatchExpr {
                mode: self.mode,
                value: if self.mode == MatchMode::Any {
                    String::new()
                } else if self.mode == MatchMode::Regex {
                    self.value.clone()
                } else {
                    self.value.trim().to_string()
                },
                case_sensitive: self.case,
            },
            quantifier: self.quant,
        }
    }

    pub fn select(&self) -> MatchExpr {
        self.to_cond().content
    }
}

/// `for_each` gösterdiği koşul silindi (geçersiz; `✗` ile gösterilir).
pub const FOR_EACH_LOST: usize = 0;

/// Eylem taslağı. Tür değişince bütün alanlar korunur (kullanılmayanlar soluk durur).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActDraft {
    pub kind: ActKind,
    pub rtype: String,
    /// AYARLA: somut ad (boş = eksik). DEĞİŞTİR/SİL: boş = "her ad".
    pub name: String,
    pub content: String,
    pub sel_mode: MatchMode,
    pub sel_value: String,
    pub sel_case: bool,
    /// "Hangisi" bilerek seçildi mi (pencere, F2 önerisi, şablon ya da dosyada açıkça yazılmış
    /// `select`)? Yeni eylemin varsayılanı da "fark etmez" olduğundan, AYARLA'da TXT + tek amaçlı
    /// olmayan ad (`@` …) + seçilmemiş "fark etmez" HATA (iş dosyasında yazılmamış `select` gibi);
    /// bilerek seçilmişse yalnız ⚠ uyarı.
    pub sel_set: bool,
    pub on_missing: OnMissing,
    pub on_dup: OnDuplicates,
    /// Metin: sayı olmayan değer de tutulur (geçersiz → `✗`).
    pub ttl: String,
    pub proxied: Option<bool>,
    pub priority: String,
    pub comment: String,
    /// 1 tabanlı koşul no.
    pub for_each: Option<usize>,
    pub content_hint: String,
    pub sel_hint: String,
    pub type_hint: String,
}

impl Default for ActDraft {
    fn default() -> Self {
        ActDraft {
            kind: ActKind::Upsert,
            rtype: "A".into(),
            name: "@".into(),
            content: String::new(),
            sel_mode: MatchMode::Any,
            sel_value: String::new(),
            sel_case: false,
            sel_set: false,
            on_missing: OnMissing::Create,
            on_dup: OnDuplicates::Conflict,
            ttl: String::new(),
            proxied: None,
            priority: String::new(),
            comment: String::new(),
            for_each: None,
            content_hint: "yeni değer".into(),
            sel_hint: "seçin".into(),
            type_hint: "tip".into(),
        }
    }
}

impl ActDraft {
    pub fn from_action(a: &Action) -> Self {
        let mut d = ActDraft {
            kind: ActKind::of(a),
            rtype: a.record_type().to_string(),
            for_each: a.for_each(),
            ..Default::default()
        };
        let s = a.select();
        d.sel_mode = s.mode;
        d.sel_value = s.value.clone();
        d.sel_case = s.case_sensitive;
        d.sel_set = !matches!(a, Action::Upsert { select: None, .. });
        match a {
            Action::Upsert {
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
                d.name = name.clone();
                d.content = content.clone();
                d.on_missing = *on_missing;
                d.on_dup = *on_duplicates;
                d.ttl = ttl.map(|t| t.to_string()).unwrap_or_default();
                d.proxied = *proxied;
                d.priority = priority.map(|p| p.to_string()).unwrap_or_default();
                d.comment = comment.clone().unwrap_or_default();
            }
            Action::Replace {
                name, content, ttl, ..
            } => {
                d.name = name.clone().unwrap_or_default();
                d.content = content.clone();
                d.ttl = ttl.map(|t| t.to_string()).unwrap_or_default();
            }
            Action::Delete { name, .. } => {
                d.name = name.clone().unwrap_or_default();
            }
        }
        d
    }

    pub fn select(&self) -> MatchExpr {
        MatchExpr {
            mode: self.sel_mode,
            value: match self.sel_mode {
                MatchMode::Any => String::new(),
                MatchMode::Regex => self.sel_value.clone(),
                _ => self.sel_value.trim().to_string(),
            },
            case_sensitive: self.sel_case,
        }
    }

    #[allow(clippy::result_unit_err)]
    pub fn ttl_value(&self) -> Result<Option<u32>, ()> {
        let t = self.ttl.trim();
        if t.is_empty() {
            return Ok(None);
        }
        t.parse::<u32>().map(Some).map_err(|_| ())
    }

    #[allow(clippy::result_unit_err)]
    pub fn priority_value(&self) -> Result<Option<u16>, ()> {
        let t = self.priority.trim();
        if t.is_empty() {
            return Ok(None);
        }
        t.parse::<u16>().map(Some).map_err(|_| ())
    }

    /// Motor eylemi; çevrilemeyen sayılar (TTL, öncelik) atılır (lenient).
    pub fn to_action(&self) -> Action {
        let rtype = self.rtype.trim().to_ascii_uppercase();
        let ttl = self.ttl_value().ok().flatten();
        let opt_name = {
            let n = self.name.trim();
            (!n.is_empty()).then(|| n.to_string())
        };
        match self.kind {
            ActKind::Upsert => Action::Upsert {
                record_type: rtype,
                name: self.name.trim().to_string(),
                content: self.content.clone(),
                // Seçilmemiş "fark etmez" (TXT, tek amaçlı olmayan ad) dosyaya yazılmaz: iş
                // dosyasında da yazılmamış `select` olarak kalır ve motor doğrulaması reddeder.
                select: (self.sel_set
                    || self.sel_mode != MatchMode::Any
                    || !self.is_txt()
                    || single_purpose_txt_name(&self.name))
                .then(|| self.select()),
                on_missing: self.on_missing,
                on_duplicates: self.on_dup,
                ttl,
                proxied: self.proxied,
                priority: self.priority_value().ok().flatten(),
                comment: {
                    let c = self.comment.trim();
                    (!c.is_empty()).then(|| c.to_string())
                },
                for_each: self.for_each,
            },
            ActKind::Replace => Action::Replace {
                record_type: rtype,
                name: opt_name,
                select: self.select(),
                content: self.content.clone(),
                ttl,
                for_each: self.for_each,
            },
            ActKind::Delete => Action::Delete {
                record_type: rtype,
                name: opt_name,
                select: self.select(),
                for_each: self.for_each,
            },
        }
    }

    /// TXT/SPF tipi mi?
    pub fn is_txt(&self) -> bool {
        matches!(
            self.rtype.trim().to_ascii_uppercase().as_str(),
            "TXT" | "SPF"
        )
    }
}

/// Kural taslağı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleDraft {
    pub name: String,
    pub enabled: bool,
    pub join: CondJoin,
    /// None = işin kapsamı.
    pub zones: Option<ZoneDraft>,
    pub conds: Vec<CondDraft>,
    pub acts: Vec<ActDraft>,
}

impl Default for RuleDraft {
    fn default() -> Self {
        RuleDraft {
            name: String::new(),
            enabled: true,
            join: CondJoin::All,
            zones: None,
            conds: vec![],
            acts: vec![],
        }
    }
}

impl RuleDraft {
    pub fn from_rule(r: &Rule) -> Self {
        RuleDraft {
            name: r.name.clone(),
            enabled: r.enabled,
            join: r.join,
            zones: r.zones.as_ref().map(ZoneDraft::from_sel),
            conds: r.conditions.iter().map(CondDraft::from_cond).collect(),
            acts: r.actions.iter().map(ActDraft::from_action).collect(),
        }
    }

    pub fn to_rule(&self) -> Rule {
        Rule {
            name: self.name.trim().to_string(),
            enabled: self.enabled,
            join: self.join,
            zones: self.zones.as_ref().map(ZoneDraft::to_sel),
            conditions: self.conds.iter().map(CondDraft::to_cond).collect(),
            actions: self.acts.iter().map(ActDraft::to_action).collect(),
        }
    }

    /// Ekrandaki ad (`Adsız kural`).
    pub fn display_name(&self) -> String {
        let n = self.name.trim();
        if n.is_empty() {
            "Adsız kural".into()
        } else {
            n.to_string()
        }
    }

    /// Koşulu taşır; `for_each` referansları güncellenir. Dönüş: yeni konum.
    pub fn move_cond(&mut self, i: usize, up: bool) -> Option<usize> {
        let j = if up { i.checked_sub(1)? } else { i + 1 };
        if j >= self.conds.len() || i >= self.conds.len() {
            return None;
        }
        self.conds.swap(i, j);
        for a in &mut self.acts {
            a.for_each = a.for_each.map(|k| {
                if k == i + 1 {
                    j + 1
                } else if k == j + 1 {
                    i + 1
                } else {
                    k
                }
            });
        }
        Some(j)
    }

    /// Koşulu siler; `for_each` referansları kayar. Silinen koşulu gösteren referans
    /// [`FOR_EACH_LOST`] olur (`✗` + öneri ile gösterilir; sessizce BAŞKA koşula kaymaz).
    pub fn remove_cond(&mut self, i: usize) {
        if i >= self.conds.len() {
            return;
        }
        self.conds.remove(i);
        for a in &mut self.acts {
            if let Some(k) = a.for_each {
                if k == i + 1 {
                    a.for_each = Some(FOR_EACH_LOST);
                } else if k > i + 1 {
                    a.for_each = Some(k - 1);
                }
            }
        }
    }

    /// Koşulu kopyalar (hemen altına); sonraki koşulları gösteren `for_each` referansları kayar.
    pub fn duplicate_cond(&mut self, i: usize) {
        let Some(x) = self.conds.get(i).cloned() else {
            return;
        };
        self.conds.insert(i + 1, x);
        for a in &mut self.acts {
            if let Some(k) = a.for_each {
                if k > i + 1 {
                    a.for_each = Some(k + 1);
                }
            }
        }
    }

    /// Eylemi kopyalar (hemen altına).
    pub fn duplicate_act(&mut self, i: usize) {
        if let Some(x) = self.acts.get(i).cloned() {
            self.acts.insert(i + 1, x);
        }
    }

    pub fn move_act(&mut self, i: usize, up: bool) -> Option<usize> {
        let j = if up { i.checked_sub(1)? } else { i + 1 };
        if j >= self.acts.len() || i >= self.acts.len() {
            return None;
        }
        self.acts.swap(i, j);
        Some(j)
    }
}

/// İş taslağı.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobDraft {
    pub name: String,
    pub description: String,
    /// İşin hesabı (None = seçili hesap).
    pub account: Option<String>,
    pub account_id: String,
    pub zones: ZoneDraft,
    pub rules: Vec<RuleDraft>,
}

impl Default for JobDraft {
    fn default() -> Self {
        JobDraft {
            name: "yeni-is".into(),
            description: String::new(),
            account: None,
            account_id: String::new(),
            zones: ZoneDraft::default(),
            rules: vec![],
        }
    }
}

/// Doğrulama bağlamı.
#[derive(Debug, Clone, Default)]
pub struct CheckCtx {
    /// Bilinen alan adları (ad, durum) — `app.zone_cache`. Varsa sayılar ve "listede yok" uyarısı.
    pub zones: Option<Vec<(String, String)>>,
}

impl JobDraft {
    pub fn from_job(job: &Job) -> Self {
        JobDraft {
            name: job.name.clone(),
            description: job.description.clone().unwrap_or_default(),
            account: Some(job.account.clone()).filter(|a| !a.trim().is_empty()),
            account_id: job.account_id.clone().unwrap_or_default(),
            zones: ZoneDraft::from_sel(&job.zones),
            rules: job.rules.iter().map(RuleDraft::from_rule).collect(),
        }
    }

    /// Her durumda bir `Job` (geçersiz alanlar olduğu gibi; çevrilemeyen sayılar atılır).
    pub fn to_job_lenient(&self, account: &str) -> Job {
        let acc = self
            .account
            .clone()
            .filter(|a| !a.trim().is_empty())
            .unwrap_or_else(|| account.to_string());
        Job {
            name: self.name.trim().to_string(),
            description: {
                let d = self.description.trim();
                (!d.is_empty()).then(|| d.to_string())
            },
            account: acc,
            account_id: {
                let a = self.account_id.trim();
                (!a.is_empty()).then(|| a.to_string())
            },
            zones: self.zones.to_sel(),
            rules: self.rules.iter().map(RuleDraft::to_rule).collect(),
        }
    }

    /// Geçerli `Job` ya da hatalar (TUI denetimi + motor).
    pub fn to_job(&self, account: &str) -> Result<Job, Vec<DraftIssue>> {
        let errs: Vec<DraftIssue> = check(self, &CheckCtx::default())
            .into_iter()
            .filter(|i| i.is_error())
            .collect();
        if errs.is_empty() {
            Ok(self.to_job_lenient(account))
        } else {
            Err(errs)
        }
    }

    /// Kirlilik izi (kaydedilen hâl ile karşılaştırılır).
    pub fn fingerprint(&self) -> String {
        format!("{self:?}")
    }

    /// Kural sayısı / kapalı kural sayısı.
    pub fn counts(&self) -> (usize, usize) {
        (
            self.rules.len(),
            self.rules.iter().filter(|r| !r.enabled).count(),
        )
    }
}

// ---------------------------------------------------------------------------
// Yardımcılar
// ---------------------------------------------------------------------------

/// Metindeki `{…}` yer tutucuları.
pub fn placeholders(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut rest = s;
    while let Some(i) = rest.find('{') {
        let after = &rest[i + 1..];
        match after.find('}') {
            Some(j) => {
                let tok = &after[..j];
                if !tok.is_empty() && !tok.contains('{') && !tok.contains(' ') {
                    out.push(tok.to_string());
                }
                rest = &after[j + 1..];
            }
            None => break,
        }
    }
    out
}

fn is_capture(tok: &str) -> bool {
    tok.len() == 1 && tok.as_bytes()[0].is_ascii_digit() && tok != "0"
}

/// Yer tutucular çıkarılmış ad (desen denetimi için).
fn strip_ph(s: &str) -> String {
    let mut out = s.to_string();
    for p in placeholders(s) {
        out = out.replace(&format!("{{{p}}}"), "x");
    }
    out
}

/// "hangisi"ne yalnızca `*` yazıldığında (tam/başla/içer) önerilecek düzeltme ve ileti sonu:
/// TXT AYARLA'da `"v=ETIKET" ile başlayan` (yoksa değerin başı), diğer AYARLA'da "her değer";
/// DEĞİŞTİR/SİL'de "her kayıt" kabul edilmez (öneri yok).
pub fn star_select_fix(ai: usize, a: &ActDraft) -> (String, Option<Fix>) {
    match a.kind {
        // `_dmarc` gibi tek amaçlı adlarda "her değer" doğal seçim.
        ActKind::Upsert if a.is_txt() && single_purpose_txt_name(&a.name) => (
            "\"fark etmez\" seçin (bu addaki her TXT aynı işin kaydıdır).".into(),
            Some(Fix::SelectAny { act: ai }),
        ),
        ActKind::Upsert if a.is_txt() => match suggest_prefix(&a.content) {
            Some(p) => (
                format!("\"{p}\" ile başlayan seçin."),
                Some(Fix::SelectPrefix { act: ai, prefix: p }),
            ),
            None => (
                "kaydın başını yazıp (örn. v=spf1) \"… ile başlayan\" seçin.".into(),
                None,
            ),
        },
        // "diğerlerini SİL" + "her değer" yasak (aynı adlı tüm kayıtlar silinir): öneri yok.
        ActKind::Upsert if a.on_dup == OnDuplicates::Collapse => (
            "\"Birden fazlaysa\"yı \"diğerlerini SİL\" dışına alıp \"değeri ne olursa\" seçin ya da değeri açıkça yazın.".into(),
            None,
        ),
        ActKind::Upsert => (
            "\"değeri ne olursa\" (her değer) seçin.".into(),
            Some(Fix::SelectAny { act: ai }),
        ),
        ActKind::Replace | ActKind::Delete => (
            "değeri açıkça yazın; DEĞİŞTİR/SİL'de \"her kayıt\" kabul edilmez.".into(),
            None,
        ),
    }
}

/// TXT AYARLA'da yeni değer `v=ETIKET` ile başlıyor ama "hangisi" bu etiketi kapsamıyorsa etiket
/// (uyarı: mevcut kayıt seçilmez, ikinci bir `v=ETIKET` kaydı eklenmeye çalışılır).
pub fn uncovered_tag(a: &ActDraft) -> Option<String> {
    if a.kind != ActKind::Upsert || !a.is_txt() || a.sel_mode == MatchMode::Any {
        return None;
    }
    // "kayıt yoksa: atla" iken hiçbir şey eklenmez: ikinci kayıt riski yok (dar seçim meşru).
    if a.on_missing != OnMissing::Create {
        return None;
    }
    if a.sel_value.trim().is_empty() || is_wildcard_misuse(&a.select()) {
        return None;
    }
    let tag = txt_tag(&a.content)?;
    (!select_covers_tag(&a.select(), &tag)).then_some(tag)
}

/// TXT değerinden "hangisi" önerisi (§3.7): `v=ETIKET` (`v=spf1`, `v=DMARC1`, `v=DKIM1` …)
/// ya da ilk `=`'e kadar.
pub fn suggest_prefix(content: &str) -> Option<String> {
    let c = content.trim().trim_matches('"');
    if c.is_empty() {
        return None;
    }
    if let Some(tag) = txt_tag(c) {
        return Some(tag);
    }
    let lower = c.to_ascii_lowercase();
    if lower.starts_with("v=spf1") {
        return Some("v=spf1".into());
    }
    if lower.starts_with("v=dmarc1") {
        return Some("v=DMARC1".into());
    }
    let i = c.find('=')?;
    let p = &c[..=i];
    (!p.contains('{') && !p.trim().is_empty()).then(|| p.to_string())
}

/// Ad bir desen mi (`*`, `?`, `[`)? `[*]` (joker kaydın kendisi) desen değildir.
pub fn is_glob_name(n: &str) -> bool {
    let n = n.trim();
    if n == "[*]" {
        return false;
    }
    n.contains(['*', '?', '['])
}

fn glob_ok(g: &str) -> Result<(), String> {
    globset::GlobBuilder::new(g.trim())
        .build()
        .map(|_| ())
        .map_err(|e| {
            let s = e.to_string();
            if s.contains("unclosed") {
                "'[' kapanmamış".into()
            } else {
                s
            }
        })
}

fn regex_ok(m: MatchMode, v: &str, case: bool) -> Result<(), String> {
    if m != MatchMode::Regex || v.is_empty() {
        return Ok(());
    }
    let p = if case {
        v.to_string()
    } else {
        format!("(?i){v}")
    };
    // Yer tutucular örnek değerle (motorla aynı) — `{zone}` vb. regex'i bozmasın.
    let p = p.replace("{zone}", "ornek.com");
    regex::Regex::new(&p)
        .map(|_| ())
        .map_err(|e| crate::tui::text::regex_error_tr(&e))
}

fn regex_groups(v: &str) -> Option<usize> {
    regex::Regex::new(&v.replace("{zone}", "ornek.com"))
        .ok()
        .map(|r| r.captures_len().saturating_sub(1))
}

fn proxiable(t: &str) -> bool {
    matches!(
        t.trim().to_ascii_uppercase().as_str(),
        "A" | "AAAA" | "CNAME"
    )
}

/// İki ad deseni kesişebilir mi (statik, kaba)?
fn names_overlap(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    if a.is_empty() || b.is_empty() || a == "*" || b == "*" {
        return true;
    }
    if a.contains('{') || b.contains('{') || is_glob_name(a) || is_glob_name(b) {
        return true;
    }
    a.eq_ignore_ascii_case(b)
}

fn scopes_overlap(job: &ZoneDraft, a: &Option<ZoneDraft>, b: &Option<ZoneDraft>) -> bool {
    let sa = a.as_ref().unwrap_or(job);
    let sb = b.as_ref().unwrap_or(job);
    match (sa.concrete_names(), sb.concrete_names()) {
        (Some(x), Some(y)) => x
            .iter()
            .any(|n| y.iter().any(|m| n.eq_ignore_ascii_case(m))),
        _ => true,
    }
}

/// Kapsamdaki (bilinen) alan adı sayısı.
pub fn scope_count(z: &ZoneDraft, zones: &[(String, String)]) -> usize {
    let sel = z.to_sel();
    zones.iter().filter(|(n, s)| sel.matches(n, s)).count()
}

// ---------------------------------------------------------------------------
// Doğrulama (§3.8, birinci katman + motor)
// ---------------------------------------------------------------------------

/// Saf doğrulama. Sıra: iş, sonra kurallar (kapsam, koşullar, eylemler, kart uyarıları).
pub fn check(d: &JobDraft, ctx: &CheckCtx) -> Vec<DraftIssue> {
    let mut v: Vec<DraftIssue> = vec![];
    // İş
    if d.name.trim().is_empty() {
        v.push(DraftIssue::new(
            None,
            RowRef::Job,
            Some(ChipId::Job(JobField::Name)),
            Level::Error,
            "İş adı boş: kısa bir ad yazın (geçmişte bu adla görünür).",
        ));
    }
    check_scope(&d.zones, None, ctx, &mut v);
    for (ri, r) in d.rules.iter().enumerate() {
        check_rule(d, ri, r, ctx, &mut v);
    }
    // Kurallar arası uyarılar
    cross_rule_warnings(d, &mut v);
    // Motor (ikinci katman): TUI'nin hata vermediği satırlarda motor iletisi görünür.
    let job = d.to_job_lenient("x");
    for is in job.issues() {
        let (rule, row) = match is.loc {
            IssueLoc::Name | IssueLoc::Account | IssueLoc::AccountId => (None, RowRef::Job),
            IssueLoc::Zones { .. } => (None, RowRef::Job),
            IssueLoc::Rule { rule } => (Some(rule - 1), RowRef::Rule),
            IssueLoc::RuleZones { rule, .. } => (Some(rule - 1), RowRef::Scope),
            IssueLoc::Condition { rule, cond } => (Some(rule - 1), RowRef::Cond(cond - 1)),
            IssueLoc::Action { rule, action } => (Some(rule - 1), RowRef::Act(action - 1)),
        };
        let covered = v
            .iter()
            .any(|x| x.is_error() && x.rule == rule && x.row == row);
        if !covered {
            v.push(DraftIssue::new(
                rule,
                row,
                None,
                Level::Error,
                crate::tui::text::engine_text_tr(&is.message),
            ));
        }
    }
    v
}

fn check_scope(z: &ZoneDraft, rule: Option<usize>, ctx: &CheckCtx, v: &mut Vec<DraftIssue>) {
    let (row, chip) = match rule {
        Some(_) => (RowRef::Scope, ChipId::Scope),
        None => (RowRef::Job, ChipId::Job(JobField::Scope)),
    };
    let globs: Vec<&String> = z.include.iter().chain(z.exclude.iter()).collect();
    let mut bad = false;
    for g in globs {
        if g.trim().is_empty() {
            continue;
        }
        if let Err(e) = glob_ok(g) {
            bad = true;
            v.push(DraftIssue::new(
                rule,
                row,
                Some(chip),
                Level::Error,
                format!("Geçersiz desen: {e}."),
            ));
        }
    }
    if bad {
        return;
    }
    let inc_empty = z.include.iter().all(|s| s.trim().is_empty()) && !z.include.is_empty();
    if inc_empty {
        v.push(DraftIssue::new(
            rule,
            row,
            Some(chip),
            Level::Error,
            "Kural hiçbir alan adına bakmıyor.",
        ));
        return;
    }
    if let Some(zones) = &ctx.zones {
        if scope_count(z, zones) == 0 && !zones.is_empty() && (rule.is_some() || !z.is_all()) {
            v.push(DraftIssue::new(
                rule,
                row,
                Some(chip),
                Level::Warn,
                "Kapsamda bilinen hiçbir alan adı yok; kural hiçbir alan adına bakmayacak.",
            ));
        }
        for n in z
            .include
            .iter()
            .filter(|g| !g.contains(['*', '?', '[', '{']))
        {
            let n = n.trim();
            if !n.is_empty() && !zones.iter().any(|(z, _)| z.eq_ignore_ascii_case(n)) {
                v.push(DraftIssue::new(
                    rule,
                    row,
                    Some(chip),
                    Level::Warn,
                    format!("\"{n}\" alan adlarınız arasında yok (yazım?). Desen olarak kalır."),
                ));
            }
        }
    }
}

fn check_rule(d: &JobDraft, ri: usize, r: &RuleDraft, ctx: &CheckCtx, v: &mut Vec<DraftIssue>) {
    let rule = Some(ri);
    if let Some(z) = &r.zones {
        check_scope(z, rule, ctx, v);
    }
    for (ci, c) in r.conds.iter().enumerate() {
        let k = ci + 1;
        let row = RowRef::Cond(ci);
        if c.rtype.trim().is_empty() {
            v.push(DraftIssue::new(
                rule,
                row,
                Some(ChipId::Cond(ci, CondField::Type)),
                Level::Error,
                format!("K{k} kayıt tipi boş: bir tip seçin (A, TXT, MX…)."),
            ));
        } else if !is_known_record_type(&c.rtype) {
            v.push(DraftIssue::new(
                rule,
                row,
                Some(ChipId::Cond(ci, CondField::Type)),
                Level::Error,
                format!("\"{}\" bilinen bir kayıt tipi değil.", c.rtype.trim()),
            ));
        }
        if c.name.trim().is_empty() {
            v.push(DraftIssue::new(
                rule,
                row,
                Some(ChipId::Cond(ci, CondField::Name)),
                Level::Error,
                format!("K{k} kayıt adı boş: @ (alan adının kendisi), * ya da bir ad yazın."),
            ));
        } else if is_glob_name(&c.name) {
            let n = c.name.trim().trim_end_matches('.');
            if n != "*" {
                if let Err(e) = glob_ok(n) {
                    v.push(DraftIssue::new(
                        rule,
                        row,
                        Some(ChipId::Cond(ci, CondField::Name)),
                        Level::Error,
                        format!("Geçersiz ad deseni: {e}."),
                    ));
                }
            }
        }
        if c.mode != MatchMode::Any && c.value.trim().is_empty() {
            v.push(DraftIssue::new(
                rule,
                row,
                Some(ChipId::Cond(ci, CondField::Value)),
                Level::Error,
                format!("K{k} değeri boş: yazın ya da \"değeri ne olursa\" seçin."),
            ));
        } else if let Err(e) = regex_ok(c.mode, &c.value, c.case) {
            v.push(DraftIssue::new(
                rule,
                row,
                Some(ChipId::Cond(ci, CondField::Value)),
                Level::Error,
                format!("Düzenli ifade hatalı: {e}."),
            ));
        } else if is_wildcard_misuse(&c.select()) {
            v.push(
                DraftIssue::new(
                    rule,
                    row,
                    Some(ChipId::Cond(ci, CondField::Value)),
                    Level::Error,
                    format!(
                        "K{k} değeri: {} Her kaydı kastettiyseniz \"değeri ne olursa\" (herhangi) seçin.",
                        wildcard_misuse_text(&c.select())
                    ),
                )
                .fix(Fix::CondAny { cond: ci }),
            );
        }
        for tok in placeholders(&c.value)
            .into_iter()
            .chain(placeholders(&c.name))
        {
            if tok.starts_with("match.") || tok == "old" || is_capture(&tok) {
                v.push(DraftIssue::new(
                    rule,
                    row,
                    Some(ChipId::Cond(ci, CondField::Value)),
                    Level::Error,
                    format!("{{{tok}}} koşullarda kullanılamaz; yalnızca eylemlerde."),
                ));
            }
        }
    }
    for (ai, a) in r.acts.iter().enumerate() {
        check_act(r, ri, ai, a, v);
    }
    // Kart uyarıları
    if r.conds.is_empty() && r.acts.is_empty() {
        v.push(DraftIssue::new(
            rule,
            RowRef::Rule,
            None,
            Level::Warn,
            "Kural boş: kapsamdaki her alan adı \"uydu\" sayılır. Koşul ya da eylem ekleyin.",
        ));
    } else if r.conds.is_empty()
        && r.acts
            .iter()
            .any(|a| a.kind == ActKind::Upsert && a.on_missing == OnMissing::Create)
    {
        let scope = r.zones.as_ref().unwrap_or(&d.zones);
        let what = match &ctx.zones {
            Some(z) => format!("{} alan adının", scope_count(scope, z)),
            None => "alan adlarının".into(),
        };
        v.push(DraftIssue::new(
            rule,
            RowRef::Rule,
            None,
            Level::Warn,
            format!("Kural koşulsuz: kapsamdaki {what} hepsinde çalışır."),
        ));
    }
    if !r.enabled {
        v.push(DraftIssue::new(
            rule,
            RowRef::Rule,
            None,
            Level::Info,
            "○ kapalı: önizlemede ve uygulamada atlanır",
        ));
    }
}

fn check_act(r: &RuleDraft, ri: usize, ai: usize, a: &ActDraft, v: &mut Vec<DraftIssue>) {
    let rule = Some(ri);
    let row = RowRef::Act(ai);
    let chip = |f| Some(ChipId::Act(ai, f));
    let e = ai + 1;
    if a.rtype.trim().is_empty() {
        v.push(DraftIssue::new(
            rule,
            row,
            chip(ActField::Type),
            Level::Error,
            format!("E{e} kayıt tipi boş: bir tip seçin."),
        ));
    } else if !is_known_record_type(&a.rtype) {
        v.push(DraftIssue::new(
            rule,
            row,
            chip(ActField::Type),
            Level::Error,
            format!("\"{}\" bilinen bir kayıt tipi değil.", a.rtype.trim()),
        ));
    }
    // for_each
    if let Some(k) = a.for_each {
        if k == FOR_EACH_LOST || k > r.conds.len() {
            let msg = if k == FOR_EACH_LOST {
                format!("E{e} \"her kayıt\" ayarı silinen bir koşulu gösteriyordu: yeni koşulu seçin ya da kapatın.")
            } else {
                format!(
                    "\"K{k}{} her kaydı\" seçili ama bu kuralda {} koşul var.",
                    crate::tui::text::ek_in(k as u64),
                    r.conds.len()
                )
            };
            let mut is = DraftIssue::new(rule, row, chip(ActField::Repeat), Level::Error, msg).fix(
                Fix::ForEach {
                    act: ai,
                    cond: None,
                },
            );
            if !r.conds.is_empty() {
                is = is.fix(Fix::ForEach {
                    act: ai,
                    cond: Some(r.conds.len() - 1),
                });
            }
            v.push(is);
        } else if r.conds[k - 1].quant == Quantifier::None {
            v.push(
                DraftIssue::new(
                    rule,
                    row,
                    chip(ActField::Repeat),
                    Level::Error,
                    format!("K{k} olumsuz (\"hiçbiri\") bir koşul; eşleşen kayıt üretmez."),
                )
                .fix(Fix::ForEach {
                    act: ai,
                    cond: None,
                }),
            );
        }
    }
    // Yer tutucular
    let groups = if a.sel_mode == MatchMode::Regex {
        regex_groups(&a.sel_value)
    } else {
        None
    };
    let fields: [(ActField, &str); 3] = [
        (ActField::Name, a.name.as_str()),
        (ActField::Content, a.content.as_str()),
        (ActField::Select, a.sel_value.as_str()),
    ];
    let mut match_reported = false;
    for (f, text) in fields {
        if f == ActField::Content && a.kind == ActKind::Delete {
            continue;
        }
        for tok in placeholders(text) {
            if let Some(rest) = tok.strip_prefix("match.") {
                if !["name", "sub", "content", "type"].contains(&rest) {
                    v.push(DraftIssue::new(
                        rule,
                        row,
                        chip(f),
                        Level::Error,
                        format!("Bilinmeyen yer tutucu {{{tok}}}."),
                    ));
                } else if a.for_each.is_none() && !match_reported {
                    match_reported = true;
                    let mut is = DraftIssue::new(
                        rule,
                        row,
                        chip(f),
                        Level::Error,
                        format!("{{{tok}}} yalnızca \"her kayıt için\" açıkken çalışır."),
                    );
                    if !r.conds.is_empty() {
                        is = is.fix(Fix::ForEach {
                            act: ai,
                            cond: Some(0),
                        });
                    }
                    v.push(is);
                }
            } else if tok == "old" {
                if !(a.kind == ActKind::Replace && f == ActField::Content) {
                    v.push(DraftIssue::new(
                        rule,
                        row,
                        chip(f),
                        Level::Error,
                        "{old} yalnızca DEĞİŞTİR'de anlamlı (kaydın eski değeri).",
                    ));
                }
            } else if is_capture(&tok) {
                let n: usize = tok.parse().unwrap_or(0);
                let ok = a.kind == ActKind::Replace
                    && f == ActField::Content
                    && groups.is_some_and(|g| n <= g);
                if !ok {
                    v.push(DraftIssue::new(
                        rule,
                        row,
                        chip(f),
                        Level::Error,
                        format!(
                            "{{{n}}} için seçim düzenli ifade olmalı ve en az {n} grup içermeli."
                        ),
                    ));
                }
            }
        }
    }
    // Seçim
    if a.sel_mode != MatchMode::Any && a.sel_value.trim().is_empty() {
        v.push(DraftIssue::new(
            rule,
            row,
            chip(ActField::Select),
            Level::Error,
            format!("E{e} seçimi boş: hangi kayıtlar? Bir değer yazın."),
        ));
    } else if let Err(err) = regex_ok(a.sel_mode, &a.sel_value, a.sel_case) {
        v.push(DraftIssue::new(
            rule,
            row,
            chip(ActField::Select),
            Level::Error,
            format!("Düzenli ifade hatalı: {err}."),
        ));
    } else if is_wildcard_misuse(&a.select()) {
        let (hint, fix) = star_select_fix(ai, a);
        let mut is = DraftIssue::new(
            rule,
            row,
            chip(ActField::Select),
            Level::Error,
            format!(
                "Hangisi: {} Her kaydı kastettiyseniz {hint}",
                wildcard_misuse_text(&a.select())
            ),
        );
        if let Some(f) = fix {
            is = is.fix(f);
        }
        v.push(is);
    } else if let Some(tag) = uncovered_tag(a) {
        v.push(
            DraftIssue::new(
                rule,
                row,
                chip(ActField::Select),
                Level::Warn,
                format!(
                    "\"Hangisi\" ({}) yeni değerdeki \"{tag}\" etiketini kapsamıyor: bu adda başka bir \
                     {tag} kaydı varsa güncellenmez, ikinci bir {tag} kaydı eklenmeye çalışılır (önizlemede \
                     çakışma olur). \"{tag}\" ile başlayan seçin.",
                    crate::tui::text::rule_text::match_text(a.sel_mode, &a.sel_value, a.sel_case)
                ),
            )
            .fix(Fix::SelectPrefix {
                act: ai,
                prefix: tag,
            }),
        );
    }
    match a.kind {
        ActKind::Upsert => {
            if a.name.trim().is_empty() {
                v.push(DraftIssue::new(
                    rule,
                    row,
                    chip(ActField::Name),
                    Level::Error,
                    format!("E{e} kayıt adı boş: @ (alan adının kendisi) ya da bir ad yazın."),
                ));
            } else if is_glob_name(&strip_ph(&a.name)) {
                let mut is = DraftIssue::new(
                    rule,
                    row,
                    chip(ActField::Name),
                    Level::Error,
                    "AYARLA'da ad tek bir kayıt olmalı; desen olamaz. Desen için DEĞİŞTİR/SİL ya da \
                     \"her kayıt için\" + {match.sub} kullanın. Adı tam olarak \"*\" olan kayıt için [*] yazın.",
                );
                if !r.conds.is_empty() {
                    is = is.fix(Fix::ForEachSub { act: ai });
                }
                v.push(is);
            }
            if a.content.trim().is_empty() {
                v.push(DraftIssue::new(
                    rule,
                    row,
                    chip(ActField::Content),
                    Level::Error,
                    format!("E{e} yeni değeri boş: kaydın getirileceği değeri yazın."),
                ));
            }
            let single = a.is_txt() && single_purpose_txt_name(&a.name);
            if a.sel_mode == MatchMode::Any && a.is_txt() && !single {
                // Seçilmemiş (varsayılan) "fark etmez" hata: sessizce doğrulama TXT'lerini ezerdi.
                // Bilerek seçilmişse uyarı (engellemez).
                let mut is = if a.sel_set {
                    DraftIssue::new(
                        rule,
                        row,
                        chip(ActField::Select),
                        Level::Warn,
                        "\"Fark etmez\": bu addaki TÜM TXT'ler (SPF, doğrulama kayıtları …) yeni değere getirilir; \
                         yalnız birini kastettiyseniz \"hangisi\"ni daraltın.",
                    )
                } else {
                    DraftIssue::new(
                        rule,
                        row,
                        chip(ActField::Select),
                        Level::Error,
                        "TXT'de \"hangisi\" seçilmeli; yoksa aynı addaki doğrulama TXT'leri de değişir \
                         (hepsini kastediyorsanız \"fark etmez\"i bilerek seçin).",
                    )
                };
                if let Some(p) = suggest_prefix(&a.content) {
                    is = is.fix(Fix::SelectPrefix { act: ai, prefix: p });
                }
                v.push(is);
            }
            if a.sel_mode == MatchMode::Any && a.on_dup == OnDuplicates::Collapse && !single {
                v.push(DraftIssue::new(
                    rule,
                    row,
                    chip(ActField::Dup),
                    Level::Error,
                    "\"diğerlerini SİL\" + \"değeri ne olursa\" aynı adlı tüm kayıtları siler; seçimi daraltın.",
                ));
            }
            if a.proxied.is_some() && !proxiable(&a.rtype) {
                v.push(
                    DraftIssue::new(
                        rule,
                        row,
                        chip(ActField::Proxied),
                        Level::Error,
                        "Proxy yalnız A, AAAA ve CNAME kayıtlarında olur.",
                    )
                    .fix(Fix::RemoveProxied { act: ai }),
                );
            }
            if a.priority_value().is_err() {
                v.push(DraftIssue::new(
                    rule,
                    row,
                    chip(ActField::Priority),
                    Level::Error,
                    "Öncelik 0–65535 arası bir sayı olmalı.",
                ));
            }
        }
        ActKind::Replace | ActKind::Delete => {
            if a.sel_mode == MatchMode::Any {
                v.push(DraftIssue::new(
                    rule,
                    row,
                    chip(ActField::Select),
                    Level::Error,
                    "Hangi kayıtlar? \"değeri ne olursa\" aynı addaki TÜM kayıtları değiştirir/siler.",
                ));
            }
            let n = a.name.trim().trim_end_matches('.');
            if is_glob_name(n) && n != "*" {
                if let Err(err) = glob_ok(&strip_ph(n)) {
                    v.push(DraftIssue::new(
                        rule,
                        row,
                        chip(ActField::Name),
                        Level::Error,
                        format!("Geçersiz ad deseni: {err}."),
                    ));
                }
            }
            if a.kind == ActKind::Replace && a.content.trim().is_empty() {
                v.push(DraftIssue::new(
                    rule,
                    row,
                    chip(ActField::Content),
                    Level::Error,
                    format!("E{e} yeni değeri boş: kayıtların getirileceği değeri yazın."),
                ));
            }
        }
    }
    if a.kind != ActKind::Delete {
        match a.ttl_value() {
            Err(()) => v.push(DraftIssue::new(
                rule,
                row,
                chip(ActField::Ttl),
                Level::Error,
                "TTL 1 (otomatik) ya da 30–86400 arası olmalı.",
            )),
            Ok(Some(t)) if t != 1 && !(30..=86400).contains(&t) => v.push(DraftIssue::new(
                rule,
                row,
                chip(ActField::Ttl),
                Level::Error,
                "TTL 1 (otomatik) ya da 30–86400 arası olmalı.",
            )),
            _ => {}
        }
    }
}

fn cross_rule_warnings(d: &JobDraft, v: &mut Vec<DraftIssue>) {
    let n = d.rules.len();
    for i in 0..n {
        for j in (i + 1)..n {
            let (ri, rj) = (&d.rules[i], &d.rules[j]);
            if !ri.enabled || !rj.enabled || !scopes_overlap(&d.zones, &ri.zones, &rj.zones) {
                continue;
            }
            // İki eylem aynı kayda dokunabilir
            'outer: for (ai, a) in ri.acts.iter().enumerate() {
                for (bj, b) in rj.acts.iter().enumerate() {
                    if crate::job::same_type(&a.rtype, &b.rtype)
                        && !a.rtype.trim().is_empty()
                        && names_overlap(&a.name, &b.name)
                    {
                        v.push(
                            DraftIssue::new(
                                Some(j),
                                RowRef::Rule,
                                None,
                                Level::Warn,
                                format!(
                                    "Kural {} E{} ile Kural {} E{} aynı {} kayıtlarına dokunabilir; ikincisi önizlemede çakışma olur.",
                                    i + 1,
                                    ai + 1,
                                    j + 1,
                                    bj + 1,
                                    a.rtype.trim().to_ascii_uppercase()
                                ),
                            )
                            .fix(Fix::GotoRule(i)),
                        );
                        break 'outer;
                    }
                }
            }
            // Sonraki kural öncekinin değiştirdiği kayda bakıyor
            'outer2: for a in &ri.acts {
                for c in &rj.conds {
                    if crate::job::same_type(&a.rtype, &c.rtype)
                        && !a.rtype.trim().is_empty()
                        && names_overlap(&a.name, &c.name)
                    {
                        v.push(DraftIssue::new(
                            Some(j),
                            RowRef::Rule,
                            None,
                            Level::Warn,
                            format!(
                                "Kural {}, Kural {}{} değiştirdiği {} kayıtlarına bakıyor; her kural İLK duruma göre değerlendirilir.",
                                j + 1,
                                i + 1,
                                crate::tui::text::ek_in(i as u64 + 1),
                                a.rtype.trim().to_ascii_uppercase()
                            ),
                        ));
                        break 'outer2;
                    }
                }
            }
        }
    }
}

/// Kuralın sorunları (sayaç ve şerit için).
pub fn rule_errors(issues: &[DraftIssue], rule: usize) -> usize {
    issues
        .iter()
        .filter(|i| i.rule == Some(rule) && i.is_error())
        .count()
}

/// İlk hatalı yerin kısa adı: `Kural 2, E1 "hangisi"`.
pub fn issue_place(i: &DraftIssue) -> String {
    let rule = i.rule.map(|r| format!("Kural {}", r + 1));
    let row = match i.row {
        RowRef::Job => Some("İş".to_string()),
        RowRef::Scope => Some("kapsam".into()),
        RowRef::Cond(c) => Some(format!("K{}", c + 1)),
        RowRef::Act(a) => Some(format!("E{}", a + 1)),
        RowRef::Rule => None,
    };
    let field = i.chip.and_then(|c| match c {
        ChipId::Cond(_, CondField::Value) => Some("değer"),
        ChipId::Cond(_, CondField::Type) | ChipId::Act(_, ActField::Type) => Some("tip"),
        ChipId::Cond(_, CondField::Name) | ChipId::Act(_, ActField::Name) => Some("ad"),
        ChipId::Act(_, ActField::Select) => Some("hangisi"),
        ChipId::Act(_, ActField::Content) => Some("yeni değer"),
        ChipId::Act(_, ActField::Ttl) => Some("TTL"),
        ChipId::Act(_, ActField::Repeat) => Some("tekrar"),
        _ => None,
    });
    let mut parts: Vec<String> = rule.into_iter().chain(row).collect();
    if let Some(f) = field {
        let last = parts.pop().unwrap_or_default();
        parts.push(format!("{last} \"{f}\""));
    }
    parts.join(", ")
}

/// Kayıt tiplerinin kümesi (taslakta geçen; öneri sıralaması için).
pub fn used_types(d: &JobDraft) -> BTreeSet<String> {
    d.rules
        .iter()
        .flat_map(|r| {
            r.conds
                .iter()
                .map(|c| c.rtype.clone())
                .chain(r.acts.iter().map(|a| a.rtype.clone()))
        })
        .map(|t| t.trim().to_ascii_uppercase())
        .filter(|t| !t.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(name: &str) -> Job {
        Job::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("jobs")
                .join(name),
        )
        .unwrap()
    }

    #[test]
    fn roundtrip_examples_equal_jobs() {
        for f in [
            "dmarc-standart.toml",
            "ornek-a-kaydi-degistir.toml",
            "ornek-capraz-kural.toml",
            "ornek-her-eslesme.toml",
        ] {
            let j = load(f);
            let d = JobDraft::from_job(&j);
            let back = d
                .to_job(&j.account)
                .unwrap_or_else(|e| panic!("{f}: {e:?}"));
            assert_eq!(
                j.to_toml().unwrap(),
                back.to_toml().unwrap(),
                "{f} gidiş-dönüş"
            );
        }
    }

    #[test]
    fn draft_holds_invalid_values() {
        let mut d = JobDraft::default();
        let mut r = RuleDraft::default();
        r.acts.push(ActDraft {
            ttl: "beş".into(),
            content: "1.2.3.4".into(),
            ..Default::default()
        });
        d.rules.push(r);
        let errs = d.to_job("x").unwrap_err();
        assert!(errs.iter().any(|e| e.msg.contains("TTL")), "{errs:?}");
        // Lenient: sayı olmayan TTL atılır
        let j = d.to_job_lenient("x");
        assert!(matches!(
            j.rules[0].actions[0],
            Action::Upsert { ttl: None, .. }
        ));
    }

    #[test]
    fn suggest_prefix_table() {
        assert_eq!(
            suggest_prefix("v=spf1 ip4:1.2.3.4 -all").as_deref(),
            Some("v=spf1")
        );
        assert_eq!(
            suggest_prefix("v=DMARC1; p=none").as_deref(),
            Some("v=DMARC1")
        );
        assert_eq!(
            suggest_prefix("tasinacak-ip={match.content} zone={zone}").as_deref(),
            Some("tasinacak-ip=")
        );
        assert_eq!(suggest_prefix("merhaba"), None);
    }

    #[test]
    fn move_and_remove_cond_renumbers_for_each() {
        let mut r = RuleDraft {
            conds: vec![
                CondDraft::default(),
                CondDraft {
                    rtype: "MX".into(),
                    ..Default::default()
                },
            ],
            acts: vec![ActDraft {
                for_each: Some(2),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(r.move_cond(1, true), Some(0));
        assert_eq!(r.acts[0].for_each, Some(1));
        assert_eq!(r.conds[0].rtype, "MX");
        r.remove_cond(1);
        assert_eq!(r.acts[0].for_each, Some(1));
        r.remove_cond(0);
        // Silinen koşulu gösteren referans başka koşula kaymaz: ✗ + öneri
        assert_eq!(r.acts[0].for_each, Some(FOR_EACH_LOST));
        let d = JobDraft {
            rules: vec![r],
            ..Default::default()
        };
        let is = check(&d, &CheckCtx::default());
        let e = is
            .iter()
            .find(|i| i.chip == Some(ChipId::Act(0, ActField::Repeat)))
            .expect("for_each hatası");
        assert!(e.msg.contains("silinen bir koşulu"), "{}", e.msg);
        assert!(e.fixes.contains(&Fix::ForEach { act: 0, cond: None }));
    }

    /// Ortadaki koşul silinince ya da koşul kopyalanınca `for_each` sessizce başka koşula kaymaz.
    #[test]
    fn remove_or_copy_cond_never_retargets_for_each() {
        let two = || RuleDraft {
            conds: vec![
                CondDraft::default(),
                CondDraft {
                    rtype: "MX".into(),
                    ..Default::default()
                },
            ],
            acts: vec![ActDraft {
                for_each: Some(1),
                ..Default::default()
            }],
            ..Default::default()
        };
        // A) K1 silinir: eski K2 (MX) artık K1, ama E1 onu göstermez → ✗
        let mut r = two();
        r.remove_cond(0);
        assert_eq!(r.acts[0].for_each, Some(FOR_EACH_LOST));
        let d = JobDraft {
            rules: vec![r],
            ..Default::default()
        };
        assert!(check(&d, &CheckCtx::default())
            .iter()
            .any(|i| i.chip == Some(ChipId::Act(0, ActField::Repeat)) && i.is_error()));
        // B) for_each=2 (MX); K1 kopyalanır → referans K3'e (MX) kayar
        let mut r = two();
        r.acts[0].for_each = Some(2);
        r.duplicate_cond(0);
        assert_eq!(r.conds[2].rtype, "MX");
        assert_eq!(r.acts[0].for_each, Some(3));
    }
}
