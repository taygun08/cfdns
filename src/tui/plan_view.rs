//! Önizleme (plan) ekranının saf durumu: sekme (filtre), seçim, arama, kural süzgeci, imleç.
//!
//! - Geri alma kipinde (`rollback: Some`) sonucu kaydedilmemiş (`belirsiz kalem`) kalemler
//!   `new()`'de SEÇİLMEMİŞ gelir.
//! - "Görünenleri seç (+)" / "Hiçbiri (-)" yalnızca GÖRÜNEN değişiklik satırlarını etkiler
//!   (`select_visible_changes` / `select_none_visible`).
//! - Ekranlar etiket için `text::kind_label_tr` + `kind_glyph` kullanır; `kind_label` teknik
//!   ayrıntı (JSON) metni içindir.

use crate::engine::{ItemKind, Plan, PlanItem};
use crate::job::Job;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanFilter {
    /// Sadece Create/Update/Delete ("Değişecekler").
    Changes,
    /// Conflict + Error ("Çakışma/Hata").
    Problems,
    /// Hepsi ("Tümü"; CLI `plan --all`).
    All,
    /// ZoneReport listesi ("Alan adları").
    Zones,
    /// Kural başına özet ("Kurallar"; geri alma kipinde yok).
    Rules,
}

impl PlanFilter {
    pub const ALL: [PlanFilter; 5] = [
        PlanFilter::Changes,
        PlanFilter::Problems,
        PlanFilter::All,
        PlanFilter::Zones,
        PlanFilter::Rules,
    ];

    /// Sekme adı (sayısız).
    pub fn label(self) -> &'static str {
        match self {
            PlanFilter::Changes => "Değişecekler",
            PlanFilter::Problems => "Çakışma/Hata",
            PlanFilter::All => "Tümü",
            PlanFilter::Zones => "Alan adları",
            PlanFilter::Rules => "Kurallar",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|f| *f == self).unwrap_or(0)
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    pub fn accepts(self, k: ItemKind) -> bool {
        match self {
            PlanFilter::Changes => k.is_change(),
            PlanFilter::Problems => matches!(k, ItemKind::Conflict | ItemKind::Error),
            PlanFilter::All => true,
            PlanFilter::Zones | PlanFilter::Rules => false,
        }
    }

    /// Plan kalemlerini listeleyen sekme mi (Değişecekler, Çakışma/Hata, Tümü)?
    pub fn is_items(self) -> bool {
        matches!(
            self,
            PlanFilter::Changes | PlanFilter::Problems | PlanFilter::All
        )
    }
}

/// Rollback modunda plan (uygulamada `Journal::start(.., rollback_of=Some)`).
#[derive(Debug, Clone)]
pub struct RollbackCtx {
    pub of_run: String,
    pub job: Job,
}

#[derive(Debug, Clone)]
pub struct PlanView {
    pub plan: Plan,
    pub filter: PlanFilter,
    /// Gorunur satirlar icindeki imlec.
    pub cursor: usize,
    /// Alan adinda arama (kucuk harf duyarsiz).
    pub search: String,
    /// Detay paneli kaydirmasi (eski arayuz; P1 kendi kaydirmasini tutar).
    pub detail: Option<u16>,
    pub rollback: Option<RollbackCtx>,
    /// "Alan adları" sekmesinde yalnızca koşulu sağlayanlar mı?
    pub zones_matched_only: bool,
    /// Kural süzgeci (0 tabanlı kural): kalem sekmelerinde (Değişecekler, Çakışma/Hata, Tümü)
    /// yalnız o kuralın kalemleri görünür. Okunamayan alan adı (`Error`) kalemleri her zaman
    /// görünür (kurala değil alan adına aittir).
    pub rule_filter: Option<usize>,
    /// Önizlenen iş (kural adları, kapsam, kapalı kurallar). P1 `on_show`'da etkin işten
    /// doldurur; geri alma kipinde `None` (kural öğeleri gizlenir).
    pub job: Option<Job>,
}

impl PlanView {
    pub fn new(mut plan: Plan, rollback: Option<RollbackCtx>) -> Self {
        if rollback.is_some() {
            // Belirsiz kalemler varsayilan olarak SECILI GELMEZ.
            for it in &mut plan.items {
                if it.note.contains("belirsiz kalem") {
                    it.selected = false;
                }
            }
        }
        let mut v = PlanView {
            plan,
            filter: PlanFilter::Changes,
            cursor: 0,
            search: String::new(),
            detail: None,
            rollback,
            zones_matched_only: true,
            rule_filter: None,
            job: None,
        };
        // Degisiklik yoksa: yalniz cakisma/hata varsa o sekme, degilse "Tümü".
        if v.visible_items().is_empty() {
            v.filter = if v.plan.items.is_empty() {
                PlanFilter::Zones
            } else if v
                .plan
                .items
                .iter()
                .all(|i| matches!(i.kind, ItemKind::Conflict | ItemKind::Error))
            {
                PlanFilter::Problems
            } else {
                PlanFilter::All
            };
        }
        if v.filter == PlanFilter::Zones && v.visible_zones().is_empty() {
            v.zones_matched_only = false;
        }
        v
    }

    /// Ekrandaki sekmeler (geri alma kipinde "Kurallar" yok).
    pub fn tabs(&self) -> Vec<PlanFilter> {
        PlanFilter::ALL
            .into_iter()
            .filter(|f| *f != PlanFilter::Rules || self.rollback.is_none())
            .collect()
    }

    /// Sonraki/önceki sekme (görünen sekmeler arasında döner).
    pub fn step_filter(&self, fwd: bool) -> PlanFilter {
        let t = self.tabs();
        let i = t.iter().position(|f| *f == self.filter).unwrap_or(0);
        let n = t.len();
        t[if fwd { (i + 1) % n } else { (i + n - 1) % n }]
    }

    /// Kural öğeleri (Kural sütunu, süzgeç, Kurallar sekmesi) gösterilsin mi?
    pub fn shows_rules(&self) -> bool {
        self.rollback.is_none()
    }

    /// Plandaki kural sayısı (iş biliniyorsa onun kural sayısı).
    pub fn rule_count(&self) -> usize {
        if self.rollback.is_some() {
            return 0;
        }
        crate::tui::rules_view::rule_count(&self.plan, self.job.as_ref())
    }

    /// Birden çok kural var mı (süzgeç ve kural sütunları bunda anlamlı)?
    pub fn multi_rule(&self) -> bool {
        self.rule_count() > 1
    }

    fn search_ok(&self, zone: &str) -> bool {
        self.search.is_empty() || zone.to_lowercase().contains(&self.search.to_lowercase())
    }

    fn rule_ok(&self, it: &PlanItem) -> bool {
        match self.rule_filter {
            None => true,
            Some(r) => it.kind == ItemKind::Error || crate::tui::rules_view::item_rule(it) == r,
        }
    }

    /// Filtre + arama + kural süzgecine uyan plan.items indeksleri.
    pub fn visible_items(&self) -> Vec<usize> {
        self.plan
            .items
            .iter()
            .enumerate()
            .filter(|(_, it)| {
                self.filter.accepts(it.kind) && self.search_ok(&it.zone_name) && self.rule_ok(it)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Aramaya (ve "yalnızca koşulu sağlayanlar" kutusuna) uyan plan.zones indeksleri.
    pub fn visible_zones(&self) -> Vec<usize> {
        self.plan
            .zones
            .iter()
            .enumerate()
            .filter(|(_, z)| {
                self.search_ok(&z.zone.name)
                    && (!self.zones_matched_only || z.matched || z.error.is_some())
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn visible_len(&self) -> usize {
        match self.filter {
            PlanFilter::Zones => self.visible_zones().len(),
            PlanFilter::Rules => self.rule_count(),
            _ => self.visible_items().len(),
        }
    }

    /// Filtreden bagimsiz, aramasiz sekme sayilari (sekme etiketleri).
    pub fn tab_count(&self, f: PlanFilter) -> usize {
        match f {
            PlanFilter::Zones => self.plan.zones.len(),
            PlanFilter::Rules => self.rule_count(),
            f => self.plan.items.iter().filter(|i| f.accepts(i.kind)).count(),
        }
    }

    pub fn change_count(&self) -> usize {
        self.tab_count(PlanFilter::Changes)
    }

    pub fn current_item(&self) -> Option<usize> {
        if !self.filter.is_items() {
            return None;
        }
        self.visible_items().get(self.cursor).copied()
    }

    pub fn current_zone(&self) -> Option<usize> {
        if self.filter != PlanFilter::Zones {
            return None;
        }
        self.visible_zones().get(self.cursor).copied()
    }

    /// "Kurallar" sekmesinde imleçteki kural (0 tabanlı).
    pub fn current_rule(&self) -> Option<usize> {
        (self.filter == PlanFilter::Rules && self.cursor < self.rule_count()).then_some(self.cursor)
    }

    fn clamp(&mut self) {
        let n = self.visible_len();
        self.cursor = if n == 0 { 0 } else { self.cursor.min(n - 1) };
    }

    pub fn move_cursor(&mut self, delta: isize) {
        let n = self.visible_len();
        if n == 0 {
            self.cursor = 0;
            return;
        }
        let c = self.cursor as isize + delta;
        self.cursor = c.clamp(0, n as isize - 1) as usize;
    }

    pub fn home(&mut self) {
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.cursor = self.visible_len().saturating_sub(1);
    }

    pub fn set_filter(&mut self, f: PlanFilter) {
        let f = if f == PlanFilter::Rules && self.rollback.is_some() {
            PlanFilter::Changes
        } else {
            f
        };
        self.filter = f;
        self.cursor = 0;
        self.detail = None;
    }

    pub fn set_search(&mut self, s: &str) {
        self.search = s.trim().to_string();
        self.cursor = 0;
        self.clamp();
    }

    /// Kural süzgecini ayarlar (`None` = hepsi); imleç başa döner.
    pub fn set_rule_filter(&mut self, r: Option<usize>) {
        self.rule_filter = r.filter(|_| self.rollback.is_none());
        self.cursor = 0;
        self.clamp();
    }

    pub fn set_zones_matched_only(&mut self, on: bool) {
        self.zones_matched_only = on;
        self.clamp();
    }

    /// Imleci verilen plan kalemine goturur (gorunurse). Donus: bulundu mu.
    pub fn focus_item(&mut self, item: usize) -> bool {
        if let Some(p) = self.visible_items().iter().position(|i| *i == item) {
            self.cursor = p;
            return true;
        }
        false
    }

    /// Imlecteki kalemin secimini degistirir. Sadece degisiklik kalemleri (is_change) secilebilir.
    /// Ok(yeni_durum) ya da Err(aciklama).
    pub fn toggle_current(&mut self) -> Result<bool, String> {
        let Some(i) = self.current_item() else {
            return Err("Seçilebilir satır yok.".into());
        };
        toggle_item(&mut self.plan.items[i])
    }

    /// Tum degisiklik kalemlerini secer (filtreden bagimsiz). Donus: secili sayi.
    pub fn select_all_changes(&mut self) -> usize {
        for it in &mut self.plan.items {
            it.selected = it.kind.is_change();
        }
        self.selected_count()
    }

    pub fn select_none(&mut self) {
        for it in &mut self.plan.items {
            it.selected = false;
        }
    }

    /// "Görünenleri seç (+)": yalnizca GORUNEN degisiklik satirlarini secer. Donus: kac satir.
    pub fn select_visible_changes(&mut self) -> usize {
        let vis = self.visible_items();
        let mut n = 0;
        for i in vis {
            let it = &mut self.plan.items[i];
            if it.kind.is_change() {
                it.selected = true;
                n += 1;
            }
        }
        n
    }

    /// "Hiçbiri (-)": yalnizca GORUNEN satirlarin secimini kaldirir. Donus: kac satir.
    pub fn select_none_visible(&mut self) -> usize {
        let vis = self.visible_items();
        let mut n = 0;
        for i in vis {
            let it = &mut self.plan.items[i];
            if it.kind.is_change() {
                it.selected = false;
                n += 1;
            }
        }
        n
    }

    pub fn selected_count(&self) -> usize {
        self.plan.selected_changes().count()
    }

    /// P1 → düzenleyici odağı: (kural, eylem). Kalem sekmelerinde imleçteki kalemin kuralı ve
    /// eylemi; "Kurallar" sekmesinde imleçteki kural; aksi halde kural süzgeci; yoksa `None`.
    /// Geri alma kipinde her zaman `None`.
    pub fn edit_focus(&self) -> Option<(usize, Option<usize>)> {
        if self.rollback.is_some() {
            return None;
        }
        if let Some(i) = self.current_item() {
            let it = &self.plan.items[i];
            if it.kind != ItemKind::Error {
                return Some((crate::tui::rules_view::item_rule(it), it.action_index));
            }
        }
        if let Some(r) = self.current_rule() {
            return Some((r, None));
        }
        self.rule_filter.map(|r| (r, None))
    }
}

/// Tek kalemin secimini degistirir (is_change degilse hata).
pub fn toggle_item(it: &mut PlanItem) -> Result<bool, String> {
    if !it.kind.is_change() {
        return Err("Bu satır uygulanamaz: yalnızca eklenecek, güncellenecek ve silinecek satırlar seçilebilir.".into());
    }
    it.selected = !it.selected;
    Ok(it.selected)
}

/// Uygulama onayi: kullanici tam olarak "evet" yazmali (bas/son bosluk ve buyuk harf tolere edilir).
pub fn confirm_ok(input: &str) -> bool {
    input.trim().to_lowercase() == "evet"
}

/// Teknik ayrinti metnindeki tur adi (Turkce, simgesiz).
pub fn kind_label(k: ItemKind) -> &'static str {
    crate::tui::text::kind_label_tr(k)
}

/// (tip, isim) — after > before; zone seviyesi kalemlerde bos.
pub fn record_label(it: &PlanItem) -> String {
    if let Some(a) = &it.after {
        format!("{} {}", a.record_type, a.name)
    } else if let Some(b) = &it.before {
        format!("{} {}", b.record_type, b.name)
    } else {
        String::new()
    }
}

/// "eski -> yeni" ozeti; degisiklik olmayan kalemlerde not.
pub fn change_text(it: &PlanItem) -> String {
    // Normalize gosterim: TXT tirnaklari/parcalari kaldirilir, eski/yeni ayni bicimde.
    let old_s = it
        .before
        .as_ref()
        .map(|b| crate::model::normalize_content(&b.record_type, &b.content));
    let new_s = it
        .after
        .as_ref()
        .map(|a| crate::model::normalize_content(&a.record_type, &a.content));
    let old = old_s.as_deref();
    let new = new_s.as_deref();
    match it.kind {
        ItemKind::Create => format!("(yok) → {}", new.unwrap_or("?")),
        ItemKind::Update => format!("{} → {}", old.unwrap_or("?"), new.unwrap_or("?")),
        ItemKind::Delete => format!("{} → (silinecek)", old.unwrap_or("?")),
        ItemKind::NoChange => match old {
            Some(o) => format!("= {o}"),
            None => it.note.clone(),
        },
        _ => it.note.clone(),
    }
}

/// Teknik ayrinti metni (P2 `[ Teknik (JSON) ]`): not + once/sonra pretty JSON.
pub fn detail_text(it: &PlanItem) -> String {
    let pretty = |v: Option<String>| v.unwrap_or_else(|| "(yok)".into());
    let before = pretty(
        it.before
            .as_ref()
            .and_then(|b| serde_json::to_string_pretty(b).ok()),
    );
    let after = pretty(
        it.after
            .as_ref()
            .and_then(|a| serde_json::to_string_pretty(a).ok()),
    );
    format!(
        "Alan adı : {} ({})\nİşlem    : {}\nKayıt    : {}\nKayıt ID : {}\nDeğişiklik: {}\nSeçili   : {}\nMotor notu: {}\n\n--- ÖNCE (before) ---\n{}\n\n--- SONRA (after) ---\n{}",
        it.zone_name,
        it.zone_id,
        kind_label(it.kind),
        record_label(it),
        it.record_id.as_deref().unwrap_or("-"),
        it.action_index.map(|i| format!("#{}", i + 1)).unwrap_or_else(|| "-".into()),
        if it.selected { "evet" } else { "hayır" },
        it.note,
        before,
        after
    )
}

/// Karakter sayisina gore kisaltir (Core `text::truncate`).
pub use crate::tui::text::truncate;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::engine::ZoneReport;
    use crate::model::{DnsRecord, RecordPayload, Zone};

    fn zone(n: &str, matched: bool) -> ZoneReport {
        ZoneReport {
            zone: Zone {
                id: format!("id-{n}"),
                name: n.into(),
                status: "active".into(),
                account: None,
            },
            matched,
            details: vec![format!(
                "MX @ any exact mail.example.net: {}",
                if matched { "EVET" } else { "HAYIR" }
            )],
            error: None,
            rules: vec![],
        }
    }

    fn rec(zone: &str, content: &str) -> DnsRecord {
        DnsRecord {
            id: format!("r-{zone}"),
            record_type: "TXT".into(),
            name: format!("_dmarc.{zone}"),
            content: content.into(),
            ttl: 1,
            proxied: None,
            priority: None,
            comment: None,
            extra: Default::default(),
        }
    }

    fn payload(zone: &str, content: &str) -> RecordPayload {
        RecordPayload {
            record_type: "TXT".into(),
            name: format!("_dmarc.{zone}"),
            content: content.into(),
            ttl: 1,
            proxied: None,
            priority: None,
            comment: None,
        }
    }

    fn item(zone: &str, kind: ItemKind) -> PlanItem {
        let new = "\"v=DMARC1; p=none; sp=none; adkim=r; aspf=r\"";
        let (before, after) = match kind {
            ItemKind::Create => (None, Some(payload(zone, new))),
            ItemKind::Update => (
                Some(rec(zone, "v=DMARC1; p=reject")),
                Some(payload(zone, new)),
            ),
            ItemKind::Delete => (Some(rec(zone, "v=DMARC1; p=quarantine")), None),
            ItemKind::NoChange => (Some(rec(zone, new)), None),
            _ => (None, None),
        };
        PlanItem {
            zone_id: format!("id-{zone}"),
            zone_name: zone.into(),
            rule_index: Some(0),
            action_index: Some(0),
            kind,
            record_id: before.as_ref().map(|b: &DnsRecord| b.id.clone()),
            before,
            after,
            note: match kind {
                ItemKind::Conflict => "2 DMARC kaydi var".into(),
                ItemKind::Error => "HTTP 500".into(),
                _ => String::new(),
            },
            selected: kind.is_change(),
            select: None,
            unmatched: vec![],
        }
    }

    /// Elle olusturulmus ornek plan (testler ve render smoke testi icin).
    pub(crate) fn sample_plan() -> Plan {
        Plan {
            job_name: "mx-dmarc".into(),
            profile: "ornek".into(),
            created_at: chrono::Utc::now(),
            zones: vec![
                zone("alfa.com.tr", true),
                zone("beta.com", true),
                zone("gama.net", true),
                zone("delta.org", true),
                zone("psi.io", true),
                zone("zeta.com", false),
            ],
            items: vec![
                item("alfa.com.tr", ItemKind::Create),
                item("beta.com", ItemKind::Update),
                item("gama.net", ItemKind::NoChange),
                item("delta.org", ItemKind::Conflict),
                item("psi.io", ItemKind::Error),
                item("beta.com", ItemKind::Delete),
                item("zeta.com", ItemKind::Skip),
            ],
        }
    }

    /// Standart DMARC isi (jobs/dmarc-standart.toml ile ayni kosul/aksiyon).
    pub(crate) fn dmarc_job() -> Job {
        toml::from_str(
            r#"
name = "dmarc-standart"
account = "ornek"
[zones]
include = ["*"]
active_only = true
[[conditions]]
type = "MX"
name = "@"
quantifier = "any"
content = { mode = "exact", value = "mail.example.net" }
[[actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "v=DMARC1; p=none; sp=none; adkim=r; aspf=r"
select = { mode = "prefix", value = "v=DMARC1" }
on_missing = "create"
on_duplicates = "conflict"
"#,
        )
        .unwrap()
    }

    fn mx_zone(n: &str, mx: &str) -> ZoneReport {
        let ok = mx == "mail.example.net";
        ZoneReport {
            zone: Zone {
                id: format!("id-{n}"),
                name: n.into(),
                status: "active".into(),
                account: None,
            },
            matched: ok,
            details: vec![format!(
                "MX @ any exact \"mail.example.net\": {} [{mx}]",
                if ok { "EVET" } else { "HAYIR" }
            )],
            error: None,
            rules: vec![],
        }
    }

    /// Spesifikasyon mockup'larindaki DMARC senaryosu: alpha +, beta ~ (p: reject → none),
    /// zeta ~ (rua kaybi), gamma ! (2 DMARC), delta = ; akdeniz/bilgi kosulu saglamiyor.
    pub(crate) fn dmarc_plan() -> Plan {
        let new = "\"v=DMARC1; p=none; sp=none; adkim=r; aspf=r\"";
        let mut zeta_rec = rec(
            "zeta.com",
            "\"v=DMARC1; p=quarantine; rua=mailto:d@zeta.com\"",
        );
        zeta_rec.ttl = 3600;
        zeta_rec.id = "9f3e0000c21a".into();
        let mut zeta_after = payload("zeta.com", new);
        zeta_after.ttl = 3600;
        let mut zeta = item("zeta.com", ItemKind::Update);
        zeta.record_id = Some(zeta_rec.id.clone());
        zeta.before = Some(zeta_rec);
        zeta.after = Some(zeta_after);
        let mut gamma = item("gamma.com.tr", ItemKind::Conflict);
        gamma.before = Some(rec("gamma.com.tr", "v=DMARC1; p=reject"));
        gamma.note = "DMARC: 2 eslesen kayit var [v=DMARC1; p=reject | v=DMARC1; p=none; rua=mailto:x@gamma.com.tr]; on_duplicates=conflict: dokunulmadi".into();
        Plan {
            job_name: "dmarc-standart".into(),
            profile: "ornek".into(),
            created_at: chrono::Utc::now(),
            zones: vec![
                mx_zone("akdeniz.org", "mx.google.com"),
                mx_zone("alpha.com.tr", "mail.example.net"),
                mx_zone("beta.com", "mail.example.net"),
                mx_zone("bilgi.net", "mx.google.com"),
                mx_zone("delta.net", "mail.example.net"),
                mx_zone("gamma.com.tr", "mail.example.net"),
                mx_zone("zeta.com", "mail.example.net"),
            ],
            items: vec![
                item("alpha.com.tr", ItemKind::Create),
                item("beta.com", ItemKind::Update),
                item("delta.net", ItemKind::NoChange),
                gamma,
                zeta,
            ],
        }
    }

    /// F-KURAL (§7.2) kayıtları: (alan adı, durum, kayıtlar).
    pub(crate) fn f_kural() -> Vec<(Zone, Vec<DnsRecord>)> {
        let r = |z: &str, id: &str, t: &str, n: &str, c: &str| DnsRecord {
            id: id.into(),
            record_type: t.into(),
            name: if n == "@" {
                z.to_string()
            } else {
                format!("{n}.{z}")
            },
            content: c.into(),
            ttl: 1,
            proxied: (t == "A").then_some(false),
            priority: (t == "MX").then_some(10),
            comment: None,
            extra: Default::default(),
        };
        let zone = |n: &str, st: &str| Zone {
            id: format!("id-{n}"),
            name: n.into(),
            status: st.into(),
            account: None,
        };
        let mut spf = r(
            "ornek.com.tr",
            "o2",
            "TXT",
            "@",
            "\"v=spf1 ip4:192.0.2.1 -all\"",
        );
        spf.comment = Some("eski".into());
        vec![
            (
                zone("alpha.com.tr", "active"),
                vec![
                    r("alpha.com.tr", "a1", "A", "@", "203.0.113.10"),
                    r("alpha.com.tr", "a2", "A", "www", "203.0.113.10"),
                    r("alpha.com.tr", "a3", "MX", "@", "mail.example.net"),
                    r(
                        "alpha.com.tr",
                        "a4",
                        "TXT",
                        "@",
                        "\"v=spf1 ip4:203.0.113.10 -all\"",
                    ),
                ],
            ),
            (
                zone("beta.com", "active"),
                vec![
                    r("beta.com", "b1", "A", "@", "198.51.100.20"),
                    r("beta.com", "b2", "A", "www", "203.0.113.10"),
                ],
            ),
            (
                zone("ornek.com.tr", "active"),
                vec![
                    r("ornek.com.tr", "o1", "A", "@", "203.0.113.10"),
                    spf,
                    r(
                        "ornek.com.tr",
                        "o3",
                        "TXT",
                        "@",
                        "\"google-site-verification=abc\"",
                    ),
                ],
            ),
            (
                zone("delta.org", "active"),
                vec![r("delta.org", "d1", "A", "@", "192.0.2.50")],
            ),
            (
                zone("eta.com", "pending"),
                vec![r("eta.com", "e1", "A", "@", "203.0.113.10")],
            ),
        ]
    }

    /// Çok kurallı örnek iş ("ip-ve-spf"): 1 A taşıma (koşulsuz DEĞİŞTİR), 2 A'ya göre SPF
    /// (kapsam: ornek.com.tr; AYARLA), 3 Eski IP işaretle (for_each AYARLA), 4 MX yoksa (kapalı,
    /// yalnızca rapor).
    pub(crate) fn rules_job() -> Job {
        toml::from_str(
            r#"
name = "ip-ve-spf"
account = "ornek"
[zones]
include = ["*"]

[[rules]]
name = "A taşıma"
[[rules.actions]]
kind = "replace"
type = "A"
name = "*"
select = { mode = "exact", value = "203.0.113.10" }
content = "198.51.100.20"

[[rules]]
name = "A'ya göre SPF"
zones = { include = ["ornek.com.tr"] }
[[rules.conditions]]
type = "A"
name = "@"
content = { mode = "exact", value = "203.0.113.10" }
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "@"
content = "v=spf1 ip4:203.0.113.10 include:_spf.google.com -all"
select = { mode = "prefix", value = "v=spf1" }

[[rules]]
name = "Eski IP işaretle"
[[rules.conditions]]
type = "A"
name = "*"
content = { mode = "exact", value = "203.0.113.10" }
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "{match.sub}"
content = "tasinacak-ip=203.0.113.10 zone={zone}"
select = { mode = "prefix", value = "tasinacak-ip=" }
for_each = 1

[[rules]]
name = "MX yoksa"
enabled = false
[[rules.conditions]]
type = "MX"
name = "@"
quantifier = "none"
"#,
        )
        .unwrap()
    }

    /// `rules_job` + F-KURAL ile motorun saf `plan_zone`'u (build_plan'in kapsam süzgeciyle).
    pub(crate) fn rules_plan() -> Plan {
        plan_for(&rules_job())
    }

    /// Verilen iş + F-KURAL ile plan (build_plan ile aynı kapsam süzgeci ve sıra).
    pub(crate) fn plan_for(job: &Job) -> Plan {
        let mut zones = vec![];
        let mut items = vec![];
        for (z, recs) in f_kural() {
            if !job.in_scope(&z.name, &z.status) {
                continue;
            }
            let (rep, its) = crate::engine::plan_zone(job, &z, &recs);
            zones.push(rep);
            items.extend(its);
        }
        Plan {
            job_name: job.name.clone(),
            profile: "ornek".into(),
            created_at: chrono::Utc::now(),
            zones,
            items,
        }
    }

    #[test]
    fn rules_fixture_is_valid_and_cross() {
        let j = rules_job();
        assert!(j.issues().is_empty(), "{:?}", j.issues());
        let p = rules_plan();
        assert_eq!(p.zones.len(), 4, "pending eta.com kapsam dışı");
        let rules: Vec<Option<usize>> = p
            .items
            .iter()
            .filter(|i| i.kind.is_change())
            .map(|i| i.rule_index)
            .collect();
        assert!(rules.contains(&Some(0)) && rules.contains(&Some(1)) && rules.contains(&Some(2)));
    }

    #[test]
    fn rule_filter_and_rules_tab() {
        let mut v = PlanView::new(rules_plan(), None);
        v.job = Some(rules_job());
        assert_eq!(v.rule_count(), 4);
        assert!(v.multi_rule());
        assert_eq!(v.tab_count(PlanFilter::Rules), 4);
        let all = v.visible_items().len();
        v.set_rule_filter(Some(1));
        let only: Vec<usize> = v.visible_items();
        assert!(!only.is_empty() && only.len() < all);
        assert!(only.iter().all(|i| v.plan.items[*i].rule_index == Some(1)));
        // Tümü sekmesinde de süzer
        v.set_filter(PlanFilter::All);
        assert!(v
            .visible_items()
            .iter()
            .all(|i| v.plan.items[*i].rule_index == Some(1)));
        v.set_rule_filter(None);
        v.set_filter(PlanFilter::Rules);
        assert_eq!(v.visible_len(), 4);
        v.move_cursor(2);
        assert_eq!(v.current_rule(), Some(2));
        assert_eq!(v.edit_focus(), Some((2, None)));
        // Geri alma kipinde Kurallar sekmesi yok, süzgeç kurulmaz
        let mut r = PlanView::new(
            rules_plan(),
            Some(RollbackCtx {
                of_run: "r".into(),
                job: rules_job(),
            }),
        );
        assert!(!r.tabs().contains(&PlanFilter::Rules));
        r.set_rule_filter(Some(1));
        assert_eq!(r.rule_filter, None);
        r.set_filter(PlanFilter::Rules);
        assert_eq!(r.filter, PlanFilter::Changes);
        assert_eq!(r.edit_focus(), None);
        assert_eq!(r.step_filter(false), PlanFilter::Zones);
    }

    #[test]
    fn toggle_only_changes() {
        let mut v = PlanView::new(sample_plan(), None);
        v.set_filter(PlanFilter::All);
        assert_eq!(v.selected_count(), 3);
        // 0: Create -> toggle olur
        assert_eq!(v.toggle_current(), Ok(false));
        assert_eq!(v.selected_count(), 2);
        // 2: NoChange -> hata, secim degismez
        v.move_cursor(2);
        assert!(v
            .toggle_current()
            .unwrap_err()
            .starts_with("Bu satır uygulanamaz"));
        assert!(!v.plan.items[2].selected);
        // 3: Conflict, 4: Error -> hata
        v.move_cursor(1);
        assert!(v.toggle_current().is_err());
        v.move_cursor(1);
        assert!(v.toggle_current().is_err());
        assert_eq!(v.selected_count(), 2);
        v.select_none();
        assert_eq!(v.selected_count(), 0);
        assert_eq!(v.select_all_changes(), 3);
        // select_all non-change kalemleri secmez
        assert!(v
            .plan
            .items
            .iter()
            .filter(|i| !i.kind.is_change())
            .all(|i| !i.selected));
    }

    #[test]
    fn visible_select_affects_only_visible_rows() {
        let mut v = PlanView::new(sample_plan(), None);
        v.select_none();
        v.set_search("beta");
        // Gorunenler: beta Update + beta Delete
        assert_eq!(v.select_visible_changes(), 2);
        assert_eq!(v.selected_count(), 2);
        assert!(!v.plan.items[0].selected, "gizli alfa secilmemeli");
        v.set_search("");
        assert_eq!(v.select_visible_changes(), 3);
        v.set_search("alfa");
        assert_eq!(v.select_none_visible(), 1);
        assert_eq!(v.selected_count(), 2, "gizli beta satirlari secili kalir");
        // Cakisma sekmesinde (+) hicbir seyi secmez
        v.set_search("");
        v.set_filter(PlanFilter::Problems);
        v.select_none();
        assert_eq!(v.select_visible_changes(), 0);
    }

    #[test]
    fn rollback_uncertain_items_start_unselected() {
        let mut p = sample_plan();
        p.items[0].note =
            "rollback (belirsiz kalem: sonucu loglanmamis, canli durumla degerlendirildi): x"
                .into();
        p.items[1].note = "rollback: y".into();
        let ctx = RollbackCtx {
            of_run: "r".into(),
            job: dmarc_job(),
        };
        let v = PlanView::new(p.clone(), Some(ctx));
        assert!(!v.plan.items[0].selected);
        assert!(v.plan.items[1].selected);
        // normal kipte dokunulmaz
        let v = PlanView::new(p, None);
        assert!(v.plan.items[0].selected);
    }

    #[test]
    fn filters_and_search() {
        let mut v = PlanView::new(sample_plan(), None);
        assert_eq!(v.filter, PlanFilter::Changes);
        assert_eq!(v.visible_items(), vec![0, 1, 5]);
        v.set_filter(v.filter.next());
        assert_eq!(v.filter, PlanFilter::Problems);
        assert_eq!(v.visible_items(), vec![3, 4]);
        v.set_filter(v.filter.next());
        assert_eq!(v.visible_items().len(), 7);
        v.set_search("BETA");
        assert_eq!(v.visible_items(), vec![1, 5]);
        v.set_filter(v.filter.next());
        assert_eq!(v.filter, PlanFilter::Zones);
        assert_eq!(v.visible_zones(), vec![1]);
        assert_eq!(v.current_item(), None);
        assert_eq!(v.current_zone(), Some(1));
        v.set_search("");
        // "Yalnızca koşulu sağlayanlar": zeta.com (saglamayan) gizli
        assert_eq!(v.visible_len(), 5);
        v.set_zones_matched_only(false);
        assert_eq!(v.visible_len(), 6);
        v.end();
        assert_eq!(v.cursor, 5);
        v.move_cursor(10);
        assert_eq!(v.cursor, 5);
        v.move_cursor(-100);
        assert_eq!(v.cursor, 0);
        assert_eq!(v.filter.next(), PlanFilter::Rules);
        assert_eq!(v.step_filter(true), PlanFilter::Rules);
        assert_eq!(v.tab_count(PlanFilter::Zones), 6);
        assert_eq!(v.tab_count(PlanFilter::Problems), 2);
        assert!(v.focus_item(3) || v.filter == PlanFilter::Zones);
    }

    #[test]
    fn empty_change_plan_opens_all() {
        let mut p = sample_plan();
        p.items.retain(|i| !i.kind.is_change());
        let v = PlanView::new(p, None);
        assert_eq!(v.filter, PlanFilter::All);
        // Yalniz cakisma/hata: "Çakışma/Hata" sekmesi
        let mut p = sample_plan();
        p.items
            .retain(|i| matches!(i.kind, ItemKind::Conflict | ItemKind::Error));
        assert_eq!(PlanView::new(p, None).filter, PlanFilter::Problems);
        // Hic kalem yok: alan adlari (saglayan yoksa hepsi gorunur)
        let mut p = sample_plan();
        p.items.clear();
        for z in &mut p.zones {
            z.matched = false;
        }
        let v = PlanView::new(p, None);
        assert_eq!(v.filter, PlanFilter::Zones);
        assert!(!v.zones_matched_only);
    }

    #[test]
    fn confirm_requires_evet() {
        assert!(confirm_ok("evet"));
        assert!(confirm_ok("  EVET "));
        assert!(!confirm_ok(""));
        assert!(!confirm_ok("e"));
        assert!(!confirm_ok("yes"));
        assert!(!confirm_ok("evet!"));
    }

    #[test]
    fn texts() {
        let p = sample_plan();
        assert!(change_text(&p.items[1]).contains("p=reject"));
        assert!(change_text(&p.items[5]).ends_with("(silinecek)"));
        assert_eq!(record_label(&p.items[0]), "TXT _dmarc.alfa.com.tr");
        let d = detail_text(&p.items[1]);
        assert!(d.contains("ÖNCE") && d.contains("\"content\""));
        assert!(d.contains("Güncellenecek"));
        assert_eq!(truncate("abcdef", 4), "abc…");
        assert_eq!(truncate("şğ", 4), "şğ");
        assert_eq!(PlanFilter::Problems.label(), "Çakışma/Hata");
    }
}
