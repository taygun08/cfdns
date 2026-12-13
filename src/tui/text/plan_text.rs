//! Önizleme metinleri. Spesifikasyon §4.7: `plan_summary_tr`, `lost_parts`,
//! `conflict_explanation_tr`, `result_reason_tr`, `zone_detail_tr`, `nearest_mx` (+ ekranların
//! kullandığı kısa notlar). Saf fonksiyonlar, tablo testli. Türkçe ek: Core `text::ek_i`.
//!
//! Hiçbir fonksiyon "sorun yok" demez: etiket kaybı analizi yalnızca tavsiyedir, uygulamayı
//! engellemez ve ayrıştırılamayan değerde kullanıcıyı kendi kontrolüne yönlendirir.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::engine::{
    ItemKind, Plan, PlanItem, RuleReport, ZoneReport, CANCELLED_MSG, UNCERTAIN_MARK,
};
use crate::job::{Action, Job, MatchExpr, MatchMode, OnDuplicates};
use crate::model::normalize_content;
use crate::tui::text::{first_line, fold_tr, levenshtein, truncate, with_ek_i};

// ------------------------------------------------------------------ özet cümleleri

/// Plan sayımları (özet cümleleri ve O1 için).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SummaryCounts {
    /// Değişiklik kalemi olan farklı alan adı.
    pub zones_changed: usize,
    pub create: usize,
    pub update: usize,
    pub delete: usize,
    /// Çakışma olan farklı alan adı.
    pub conflict_zones: usize,
    /// Çakışma kalemi.
    pub conflict_items: usize,
    /// Okunamayan (hata) alan adı.
    pub error_zones: usize,
    /// Yalnız "zaten doğru" kalemi olan alan adı.
    pub ok_zones: usize,
    pub skip: usize,
    pub zones_total: usize,
    pub zones_matched: usize,
}

/// `only_selected`: yalnız seçili değişiklik kalemleri sayılır (O1); aksi halde tümü (P1).
pub fn summary_counts(plan: &Plan, only_selected: bool) -> SummaryCounts {
    let mut c = SummaryCounts {
        zones_total: plan.zones.len(),
        zones_matched: plan.zones.iter().filter(|z| z.matched).count(),
        ..Default::default()
    };
    let mut changed = BTreeSet::new();
    let mut conflict = BTreeSet::new();
    let mut error = BTreeSet::new();
    let mut kinds: BTreeMap<&str, Vec<ItemKind>> = BTreeMap::new();
    for it in &plan.items {
        kinds.entry(&it.zone_name).or_default().push(it.kind);
        match it.kind {
            k if k.is_change() => {
                if only_selected && !it.selected {
                    continue;
                }
                changed.insert(it.zone_name.as_str());
                match k {
                    ItemKind::Create => c.create += 1,
                    ItemKind::Update => c.update += 1,
                    _ => c.delete += 1,
                }
            }
            ItemKind::Conflict => {
                conflict.insert(it.zone_name.as_str());
                c.conflict_items += 1;
            }
            ItemKind::Error => {
                error.insert(it.zone_name.as_str());
            }
            ItemKind::Skip => c.skip += 1,
            _ => {}
        }
    }
    for z in &plan.zones {
        if z.error.is_some() {
            error.insert(z.zone.name.as_str());
        }
    }
    c.zones_changed = changed.len();
    c.conflict_zones = conflict.len();
    c.error_zones = error.len();
    c.ok_zones = kinds
        .values()
        .filter(|v| !v.is_empty() && v.iter().all(|k| *k == ItemKind::NoChange))
        .count();
    c
}

fn changes_phrase(c: &SummaryCounts) -> String {
    let mut parts = vec![];
    // En riskli bilgi önce: dar ekranda satır kırpılsa da silme sayısı görünür.
    if c.delete > 0 {
        parts.push(format!("{} kayıt SİLİNECEK", c.delete));
    }
    if c.create > 0 {
        parts.push(format!("{} kayıt eklenecek", c.create));
    }
    if c.update > 0 {
        parts.push(format!("{} kayıt güncellenecek", c.update));
    }
    parts.join(", ")
}

fn untouched_sentences(c: &SummaryCounts) -> Vec<String> {
    let mut v = vec![];
    if c.conflict_zones > 0 {
        v.push(format!(
            "{} alan adında çakışma var, {} dokunulmayacak.",
            c.conflict_zones,
            if c.conflict_zones == 1 {
                "ona"
            } else {
                "onlara"
            }
        ));
    }
    if c.error_zones > 0 {
        v.push(format!(
            "{} alan adı okunamadı (hata), dokunulmayacak.",
            c.error_zones
        ));
    }
    if c.ok_zones > 0 {
        v.push(format!("{} zaten iyi.", with_ek_i(c.ok_zones as u64)));
    }
    if c.skip > 0 {
        v.push(format!("{} kayıt ayara göre atlandı.", c.skip));
    }
    v
}

/// Önizleme özeti (2 satır). Değişiklik/eşleşme yoksa ilgili tek cümle.
pub fn plan_summary_tr(plan: &Plan) -> (String, String) {
    let c = summary_counts(plan, false);
    let changes = c.create + c.update + c.delete;
    if c.zones_matched == 0 && c.error_zones == 0 {
        return (
            format!(
                "{} alan adı tarandı ama hiçbiri koşulu sağlamadı. Yapılacak değişiklik yok.",
                c.zones_total
            ),
            String::new(),
        );
    }
    if changes == 0 {
        if c.conflict_zones > 0 || c.error_zones > 0 {
            let mut l1 = "Değiştirilebilecek kayıt yok;".to_string();
            if c.conflict_zones > 0 {
                l1.push_str(&format!(
                    " {} alan adında çakışma var, elle bakılmalı.",
                    c.conflict_zones
                ));
            }
            if c.error_zones > 0 {
                l1.push_str(&format!(" {} alan adı okunamadı (hata).", c.error_zones));
            }
            let mut rest = vec![];
            if c.ok_zones > 0 {
                rest.push(format!("{} zaten iyi.", with_ek_i(c.ok_zones as u64)));
            }
            return (l1, rest.join(" "));
        }
        return (
            format!(
                "Değişiklik gerekmiyor: koşulu sağlayan {} alan adının hepsi zaten doğru.",
                c.zones_matched
            ),
            String::new(),
        );
    }
    (
        format!(
            "{} alan adında değişiklik yapılacak: {}.",
            c.zones_changed,
            changes_phrase(&c)
        ),
        untouched_sentences(&c).join(" "),
    )
}

/// Geri alma önizlemesinin özeti (Create = silinmiş kaydı geri ekleme, Delete = eklenmişi silme).
pub fn rollback_summary_tr(plan: &Plan) -> (String, String) {
    let c = summary_counts(plan, false);
    let mut parts = vec![];
    if c.create > 0 {
        parts.push(format!("{} silinen kayıt geri eklenecek", c.create));
    }
    if c.update > 0 {
        parts.push(format!("{} kayıt eski değerine döndürülecek", c.update));
    }
    if c.delete > 0 {
        parts.push(format!("{} eklenen kayıt SİLİNECEK", c.delete));
    }
    let l1 = if parts.is_empty() {
        "Geri alınacak bir değişiklik yok: kayıtlar zaten eski hâlinde ya da artık yok.".to_string()
    } else {
        format!(
            "{} alan adında eski hâle dönülecek: {}.",
            c.zones_changed,
            parts.join(", ")
        )
    };
    let mut l2 = if c.conflict_items == 0 {
        "Sonradan değişmiş kayıt yok.".to_string()
    } else {
        format!(
            "{} kayıt sonradan değişmiş; onlara dokunulmayacak.",
            c.conflict_items
        )
    };
    if c.error_zones > 0 {
        l2.push_str(&format!(
            " {} alan adı okunamadı (hata), dokunulmayacak.",
            c.error_zones
        ));
    }
    (l1, l2)
}

/// "Alan adları" sekmesinin ölçek cümlesi.
pub fn scale_sentence_tr(plan: &Plan) -> String {
    let n = plan.zones.len();
    let m = plan.zones.iter().filter(|z| z.matched).count();
    format!(
        "{n} alan adına bakıldı: {} koşulu sağladı, {} sağlamadı (dokunulmaz).",
        with_ek_i(m as u64),
        with_ek_i((n - m) as u64)
    )
}

// ------------------------------------------------------------------ etiket kaybı

/// Güncellemede eski ve yeni değerin parça karşılaştırması (yalnız tavsiye).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LostParts {
    /// Eskide olup yenide olmayan parçalar (`rua=mailto:…`, `include:…`).
    pub removed: Vec<String>,
    /// (anahtar, eski, yeni) — DMARC'ta `p`, SPF'te `all`.
    pub changed: Vec<(String, String, String)>,
    /// Yenide eklenen parçalar (`sp=none`).
    pub added: Vec<String>,
    /// false: değer ayrıştırılamadı (kullanıcı kendisi kontrol etmeli).
    pub parse_ok: bool,
    pub dmarc: bool,
    pub spf: bool,
}

fn parse_dmarc(s: &str) -> Option<Vec<(String, String)>> {
    let mut out = vec![];
    for part in s.split(';') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let (k, v) = p.split_once('=')?;
        out.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
    }
    let first = out.first()?;
    (first.0 == "v" && first.1.eq_ignore_ascii_case("DMARC1")).then_some(out)
}

/// SPF terimi: (mekanizma anahtarı küçük harf, niteleyici, ham).
fn parse_spf(s: &str) -> Option<Vec<(String, char, String)>> {
    let mut it = s.split_whitespace();
    if !it.next()?.eq_ignore_ascii_case("v=spf1") {
        return None;
    }
    Some(
        it.map(|t| {
            let (q, m) = match t.chars().next() {
                Some(c @ ('+' | '-' | '~' | '?')) => (c, &t[1..]),
                _ => ('+', t),
            };
            (m.to_ascii_lowercase(), q, t.to_string())
        })
        .collect(),
    )
}

fn policy_rank(v: &str) -> u8 {
    match v.to_ascii_lowercase().as_str() {
        "reject" => 2,
        "quarantine" => 1,
        _ => 0,
    }
}

/// `before`/`after` ham içerik (TXT tırnakları vb. burada normalize edilir).
pub fn lost_parts(rtype: &str, before: &str, after: &str) -> LostParts {
    let b = normalize_content(rtype, before);
    let a = normalize_content(rtype, after);
    let txt = matches!(rtype.to_ascii_uppercase().as_str(), "TXT" | "SPF");
    let mut lp = LostParts {
        parse_ok: true,
        ..Default::default()
    };
    if !txt || a == b {
        return lp;
    }
    if let (Some(old), Some(new)) = (parse_dmarc(&b), parse_dmarc(&a)) {
        lp.dmarc = true;
        let newmap: HashMap<&str, &str> =
            new.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let oldmap: HashMap<&str, &str> =
            old.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        for (k, v) in &old {
            match newmap.get(k.as_str()) {
                None => lp.removed.push(format!("{k}={v}")),
                Some(nv) if !nv.eq_ignore_ascii_case(v) => {
                    lp.changed.push((k.clone(), v.clone(), nv.to_string()))
                }
                _ => {}
            }
        }
        for (k, v) in &new {
            if !oldmap.contains_key(k.as_str()) {
                lp.added.push(format!("{k}={v}"));
            }
        }
        return lp;
    }
    if let (Some(old), Some(new)) = (parse_spf(&b), parse_spf(&a)) {
        lp.spf = true;
        for (m, q, raw) in &old {
            match new.iter().find(|(nm, _, _)| nm == m) {
                None => lp.removed.push(raw.clone()),
                Some((_, nq, nraw)) if nq != q => {
                    lp.changed.push((m.clone(), raw.clone(), nraw.clone()))
                }
                _ => {}
            }
        }
        for (m, _, raw) in &new {
            if !old.iter().any(|(om, _, _)| om == m) {
                lp.added.push(raw.clone());
            }
        }
        return lp;
    }
    lp.parse_ok = false;
    lp
}

impl LostParts {
    pub fn has_loss(&self) -> bool {
        !self.removed.is_empty()
    }

    /// Uyarı satırları (simgesiz; ekran `⚠ ` ekler).
    pub fn warnings(&self) -> Vec<String> {
        self.removed
            .iter()
            .map(|r| {
                let extra = if self.dmarc {
                    let k = r.split('=').next().unwrap_or("");
                    if k == "rua" || k == "ruf" {
                        " (DMARC raporları artık bu adrese gitmeyecek)."
                    } else {
                        ""
                    }
                } else if self.spf {
                    " (bu sunuculardan giden e-postalar reddedilebilir)."
                } else {
                    ""
                };
                format!("Dikkat: eski kayıttaki {r} yeni kayıtta yok{extra}")
            })
            .collect()
    }

    /// Geri almada kalkan etiketler: uyarı değil bilgi (istenen şey asıl değere dönmek).
    /// Ekrandaki "ŞU AN / GERİ ALINCA" terimleriyle yazılır. Kayıp yoksa None.
    pub fn rollback_info(&self) -> Option<String> {
        (!self.removed.is_empty()).then(|| {
            format!(
                "Geri alınca şu an olan {} kalkacak (kayıt işlemden önceki asıl değerine dönüyor).",
                self.removed.join(", ")
            )
        })
    }

    /// Bilgi satırları: politika gevşemesi, ayrıştırılamama.
    pub fn infos(&self, info_glyph: &str) -> Vec<String> {
        let mut v = vec![];
        if !self.parse_ok {
            v.push(format!(
                "{info_glyph} Otomatik karşılaştırma yapılamadı; iki değeri kendiniz kontrol edin."
            ));
        }
        if self.dmarc {
            for (k, o, n) in &self.changed {
                if (k == "p" || k == "sp") && policy_rank(n) < policy_rank(o) {
                    v.push(format!("{info_glyph} Politika gevşiyor: {k}={o} → {k}={n}"));
                }
            }
        }
        v
    }

    /// `Değişen: p=quarantine → p=none · Eklenen: sp=none, adkim=r, aspf=r` (boşsa None).
    pub fn change_line(&self) -> Option<String> {
        let mut parts = vec![];
        if !self.changed.is_empty() {
            let c: Vec<String> = self
                .changed
                .iter()
                .map(|(k, o, n)| {
                    if self.dmarc {
                        format!("{k}={o} → {k}={n}")
                    } else {
                        format!("{o} → {n}")
                    }
                })
                .collect();
            parts.push(format!("Değişen: {}", c.join(", ")));
        }
        if !self.added.is_empty() {
            parts.push(format!("Eklenen: {}", self.added.join(", ")));
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// DMARC'ta kayıp yokken politika değişimi: (eski, yeni).
    pub fn policy_change(&self) -> Option<(String, String)> {
        if !self.dmarc || self.has_loss() {
            return None;
        }
        self.changed
            .iter()
            .find(|(k, _, _)| k == "p")
            .map(|(_, o, n)| (o.clone(), n.clone()))
    }
}

/// Plan kaleminin etiket kaybı analizi (yalnız Update).
pub fn item_lost_parts(it: &PlanItem) -> Option<LostParts> {
    if it.kind != ItemKind::Update {
        return None;
    }
    let (b, a) = (it.before.as_ref()?, it.after.as_ref()?);
    Some(lost_parts(&b.record_type, &b.content, &a.content))
}

// ------------------------------------------------------------------ kalem notları

/// Geri alma kipinde sonucu kaydedilmemiş (belirsiz) kalem mi?
pub fn is_uncertain(it: &PlanItem) -> bool {
    it.note.contains("belirsiz kalem")
}

/// `[a | b]` parçasındaki değerler.
fn bracket_list(note: &str) -> Option<Vec<String>> {
    let s = note.find('[')?;
    let e = note[s..].find(']')? + s;
    let v: Vec<String> = note[s + 1..e]
        .split(" | ")
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .collect();
    (!v.is_empty()).then_some(v)
}

/// Çakışma notundaki eşleşen kayıt sayısı ve etiketi (`DMARC`, `TXT x.com`).
fn conflict_count(note: &str) -> Option<(String, usize)> {
    let i = note.find(" eslesen kayit var")?;
    let head = &note[..i];
    let (label, n) = head.rsplit_once(": ")?;
    Some((label.to_string(), n.trim().parse().ok()?))
}

/// Kalem "ikinci v=ETIKET kaydı" emniyetiyle mi durduruldu? (Create yerine Conflict.)
pub fn is_second_tag_conflict(it: &PlanItem) -> bool {
    it.kind == ItemKind::Conflict && it.note.contains("secimine uymadi")
}

/// Kalem, bir kaydı yeni bir `v=ETIKET`'e çevireceği ve adda aynı etiketli başka kayıt
/// kalacağı için mi durduruldu? (Update yerine Conflict.)
pub fn is_tag_clash_conflict(it: &PlanItem) -> bool {
    it.kind == ItemKind::Conflict && it.note.contains("kaydi olusurdu")
}

/// Kalem, aynı adda CNAME (örn. devredilmiş DMARC) olduğu için mi eklenmedi?
pub fn is_cname_block_conflict(it: &PlanItem) -> bool {
    it.kind == ItemKind::Conflict && it.note.contains("adinda CNAME var")
}

/// CNAME engeli notundaki hedef (`-> hedef;`).
fn cname_target(note: &str) -> Option<&str> {
    let s = note.find("(-> ")? + 4;
    let e = note[s..].find(';')? + s;
    Some(&note[s..e])
}

/// Kalemin yeni değerindeki `v=ETIKET` (`v=DMARC1`).
fn item_tag(it: &PlanItem) -> Option<String> {
    it.after
        .as_ref()
        .and_then(|a| crate::job::txt_tag(&a.content))
}

/// Ekleme (ya da emniyetle durdurulan ekleme) kaleminde: aynı ad+tipte seçime uymayan mevcut
/// kayıtlar. `Bu adda 1 TXT kaydı var ama "hangisi" seçimine uymadı: v=DMARC1; p=quarantine`.
/// Önizleme "(yok)" yazıp yanıltmasın diye gösterilir; yoksa `None`.
pub fn unmatched_line_tr(it: &PlanItem) -> Option<String> {
    if it.unmatched.is_empty() {
        return None;
    }
    // Güncelleme: seçime uymayan aynı etiketli kayıt adda KALIR (örn. ikinci v=DMARC1).
    if matches!(it.kind, ItemKind::Update | ItemKind::NoChange) {
        let tag = it
            .after
            .as_ref()
            .map(|a| a.content.as_str())
            .or(it.before.as_ref().map(|b| b.content.as_str()))
            .and_then(crate::job::txt_tag)
            .unwrap_or_else(|| "aynı etiketli".into());
        let n = it.unmatched.len();
        let shown: Vec<String> = it
            .unmatched
            .iter()
            .take(3)
            .map(|c| truncate(c, 60))
            .collect();
        let what = if it.kind == ItemKind::Update {
            "güncelleme uygulansa da"
        } else {
            "bu kayıt doğru olsa da"
        };
        return Some(format!(
            "Bu adda \"hangisi\" seçimine uymayan {n} {tag} kaydı daha var: {} — {what} adda birden fazla {tag} kalır ({}).",
            shown.join(" | "),
            proto_invalid_tr(&tag)
        ));
    }
    if !matches!(it.kind, ItemKind::Create | ItemKind::Conflict) {
        return None;
    }
    let t = it
        .after
        .as_ref()
        .map(|a| a.record_type.to_ascii_uppercase())
        .unwrap_or_else(|| "aynı tipte".into());
    let n = it.unmatched.len();
    let shown: Vec<String> = it
        .unmatched
        .iter()
        .take(3)
        .map(|c| truncate(c, 60))
        .collect();
    let more = if n > 3 {
        format!(" ve {} kayıt daha", n - 3)
    } else {
        String::new()
    };
    let tail = match (it.kind, n) {
        (ItemKind::Create, 1) => " — yeni kayıt onun YANINA eklenir",
        (ItemKind::Create, _) => " — yeni kayıt bunların YANINA eklenir",
        _ => "",
    };
    Some(format!(
        "Bu adda {n} {t} kaydı var ama \"hangisi\" seçimine uymadı: {}{more}{tail}",
        shown.join(" | ")
    ))
}

/// `DMARC geçersiz olur`, `SPF geçersiz olur`, `ikisi de geçersiz olabilir`.
fn proto_invalid_tr(tag: &str) -> String {
    match tag.to_ascii_lowercase().as_str() {
        "v=dmarc1" => "DMARC geçersiz olur".into(),
        "v=spf1" => "SPF geçersiz olur".into(),
        "v=dkim1" => "DKIM geçersiz olabilir".into(),
        _ => "ikisi de geçersiz olabilir".into(),
    }
}

/// P1 "Not" sütunu (kısa). `rollback`: geri alma kipi.
pub fn item_note_tr(it: &PlanItem, rollback: bool) -> String {
    if rollback && is_uncertain(it) {
        return "? belirsiz".into();
    }
    match it.kind {
        ItemKind::Update | ItemKind::NoChange if !rollback && !it.unmatched.is_empty() => {
            let tag = it
                .after
                .as_ref()
                .map(|a| a.content.as_str())
                .or(it.before.as_ref().map(|b| b.content.as_str()))
                .and_then(crate::job::txt_tag)
                .unwrap_or_default();
            format!("⚠ adda {} {tag} daha var", it.unmatched.len())
        }
        ItemKind::Update => {
            if rollback {
                return "eski değere döner".into();
            }
            match item_lost_parts(it) {
                Some(lp) if lp.has_loss() => "⚠ etiket kaybı".into(),
                Some(lp) => match lp.policy_change() {
                    Some((o, n)) => format!("p: {o} → {n}"),
                    None => String::new(),
                },
                None => String::new(),
            }
        }
        ItemKind::Create if rollback => "silinmişti, geri eklenecek".into(),
        ItemKind::Delete if rollback => "bu işlemde eklenmişti".into(),
        ItemKind::Create if !it.unmatched.is_empty() => {
            let t = it
                .after
                .as_ref()
                .map(|a| a.record_type.to_ascii_uppercase())
                .unwrap_or_default();
            format!("⚠ adda {} {t} daha var", it.unmatched.len())
        }
        ItemKind::Delete if it.note.contains("(collapse, fazla kayit)") => {
            "teke indir: fazla kayıt".into()
        }
        ItemKind::Create | ItemKind::Delete => String::new(),
        ItemKind::NoChange if it.note.contains("secimine uymadi ama icerigi ayni") => {
            "zaten doğru (seçim dışı)".into()
        }
        ItemKind::NoChange => String::new(),
        ItemKind::Skip => {
            if it.note.contains("on_missing=skip") {
                "kayıt yok, ayar gereği".into()
            } else if it.note.contains("zaten silinmis") {
                "zaten silinmiş".into()
            } else {
                "uygun kayıt yok".into()
            }
        }
        ItemKind::Conflict => {
            if is_cname_block_conflict(it) {
                "adda CNAME var".into()
            } else if is_second_tag_conflict(it) || is_tag_clash_conflict(it) {
                match item_tag(it) {
                    Some(tag) => format!("adda zaten {tag} var"),
                    None => "adda zaten kayıt var".into(),
                }
            } else if let Some((label, n)) = conflict_count(&it.note) {
                if label == "DMARC" {
                    format!("{n} DMARC kaydı var")
                } else {
                    format!("{n} uygun kayıt var")
                }
            } else if it.note.contains("degismis") {
                "sonradan değişmiş".into()
            } else if it.note.contains("artik yok") {
                "kayıt artık yok".into()
            } else if it.note.contains("baska kayit olusmus") {
                "yerine başka kayıt var".into()
            } else if it.note.contains("onlendi") {
                "başka değişiklikle çakışıyor".into()
            } else {
                "elle bakılmalı".into()
            }
        }
        ItemKind::Error => "okunamadı".into(),
    }
}

/// Seçim ifadesinin Türkçesi: `"v=DMARC1" ile başlayan`, `tam olarak "x" olan`, …
pub fn select_phrase_tr(m: &MatchExpr) -> String {
    let v = &m.value;
    let cs = if m.case_sensitive && m.mode != MatchMode::Any {
        " (büyük/küçük harf duyarlı)"
    } else {
        ""
    };
    match m.mode {
        MatchMode::Any => "tüm".into(),
        MatchMode::Exact => format!("tam olarak \"{v}\" olan{cs}"),
        MatchMode::Prefix => format!("\"{v}\" ile başlayan{cs}"),
        MatchMode::Contains => format!("\"{v}\" içeren{cs}"),
        MatchMode::Regex => format!("/{v}/ düzenli ifadesine uyan{cs}"),
    }
}

fn action_select(a: &Action) -> &MatchExpr {
    a.select()
}

/// Kalemin "neden" satırı (P2): `Koşul 1 sağlandı · Değişiklik 1 (seçim: "v=DMARC1" ile başlayan)`.
pub fn reason_line_tr(it: &PlanItem, job: Option<&Job>, rollback: bool) -> String {
    if rollback {
        return if is_uncertain(it) {
            "Bu işlemin sonucu kaydedilmemişti; şu anki duruma göre hesaplandı.".into()
        } else {
            "Geri alma: işlemde yapılan değişikliğin tersi.".into()
        };
    }
    let conds = job
        .and_then(|j| j.rules.get(it.rule_index.unwrap_or(0)))
        .map(|r| r.conditions.len())
        .unwrap_or(0);
    let cond = match conds {
        0 => "Koşul yok (tüm alan adları)".to_string(),
        1 => "Koşul 1 sağlandı".to_string(),
        n => format!("{n} koşulun hepsi sağlandı"),
    };
    let Some(ai) = it.action_index else {
        return cond;
    };
    let sel = job
        .and_then(|j| j.action_at(it.rule_index, ai))
        .map(action_select)
        .filter(|m| m.mode != MatchMode::Any)
        .map(|m| format!(" (seçim: {})", select_phrase_tr(m)))
        .unwrap_or_default();
    format!("{cond} · Değişiklik {}{sel}", ai + 1)
}

/// Çakışma/hata/atlama açıklaması (P1 paneli, P2). `job`: kalemin işi (geri almada None).
pub fn conflict_explanation_tr(it: &PlanItem, job: Option<&Job>) -> Vec<String> {
    let note = it.note.as_str();
    match it.kind {
        ItemKind::Error => vec![format!(
            "Bu alan adı okunamadı: {}. Ona dokunulmayacak. [ Önizlemeyi yenile ] ile tekrar deneyin.",
            first_line(strip_rollback(note)).trim_end_matches('.')
        )],
        ItemKind::Conflict if is_second_tag_conflict(it) => {
            let tag = item_tag(it).unwrap_or_else(|| "aynı etiketli".into());
            let proto = match tag.to_ascii_lowercase().as_str() {
                "v=dmarc1" => "DMARC'ı",
                "v=spf1" => "SPF'i",
                "v=dkim1" => "DKIM'i",
                _ => "kaydı",
            };
            let action = job.and_then(|j| it.action_index.and_then(|i| j.action_at(it.rule_index, i)));
            let sel = it
                .select
                .as_ref()
                .or_else(|| action.map(action_select))
                .map(|m| format!(" ({})", select_phrase_tr(m)))
                .unwrap_or_default();
            let mut v = vec![format!(
                "Bu adda zaten bir {tag} kaydı var ama \"hangisi\" seçimine{sel} uymadı. İkinci bir {tag} kaydı {proto} geçersiz kılar; bu yüzden EKLENMEYECEK."
            )];
            if note.contains("zaten istenen degerde") {
                v.push("Mevcut kaydın içeriği zaten istenen değerde; yalnız TTL/proxy/not farklı.".into());
            }
            for (i, c) in it.unmatched.iter().enumerate() {
                v.push(format!("  Mevcut kayıt {}: {c}", i + 1));
            }
            let same = it
                .unmatched
                .iter()
                .filter(|c| {
                    crate::job::txt_tag(c).is_some_and(|x| x.eq_ignore_ascii_case(&tag))
                })
                .count();
            if same > 1 {
                v.push(format!(
                    "Ne yapabilirsiniz: işte \"hangisi\"ni \"{tag}\" ile başlayan yapın; bu adda {same} {tag} kaydı olduğu için ayrıca \"Birden fazlaysa → İlkini güncelle, diğerlerini sil\" seçin ya da fazlalığı Cloudflare panelinden silin."
                ));
            } else {
                v.push(format!(
                    "Ne yapabilirsiniz: işte \"hangisi\"ni \"{tag}\" ile başlayan yapın; mevcut kayıt güncellenir."
                ));
            }
            v
        }
        ItemKind::Conflict if is_cname_block_conflict(it) => {
            let name = it
                .after
                .as_ref()
                .map(|a| crate::tui::text::short_name(&a.name, &it.zone_name))
                .unwrap_or_else(|| "bu ad".into());
            let to = cname_target(note).unwrap_or("başka bir ad");
            vec![
                format!(
                    "{name} adında bir CNAME kaydı var (→ {to}); kayıt büyük olasılıkla başka bir sağlayıcıya devredilmiş. Aynı adda CNAME ile başka kayıt bulunamaz; bu yüzden EKLENMEYECEK."
                ),
                "Ne yapabilirsiniz: devri bırakmak istiyorsanız CNAME'i Cloudflare panelinden silip önizlemeyi yenileyin; devir bilerek yapıldıysa bu alan adını işin kapsamından çıkarın.".into(),
            ]
        }
        ItemKind::Conflict if is_tag_clash_conflict(it) => {
            let tag = item_tag(it).unwrap_or_else(|| "aynı etiketli".into());
            vec![
                format!(
                    "Bu değişiklik bu ada bir {tag} kaydı yazacaktı ama bu adda (önizleme sonunda) başka bir {tag} kaydı da olacak. Aynı adda iki {tag} kaydı olursa {}; bu yüzden DOKUNULMAYACAK.",
                    proto_invalid_tr(&tag)
                ),
                format!(
                    "Ne yapabilirsiniz: bu ada {tag} yazan eylemleri teke indirin; örneğin AYARLA'nın \"hangisi\"ni mevcut kaydı da kapsayacak şekilde (\"{tag}\" içeren) seçin ve öteki eylemi kaldırın."
                ),
                format!("Teknik not: {note}"),
            ]
        }
        ItemKind::Conflict => {
            if let Some((label, n)) = conflict_count(note) {
                let action = job.and_then(|j| it.action_index.and_then(|i| j.action_at(it.rule_index, i)));
                let sel = action
                    .map(action_select)
                    .filter(|m| m.mode != MatchMode::Any)
                    .map(|m| format!("{} ", select_phrase_tr(m)))
                    .unwrap_or_default();
                let what = it
                    .before
                    .as_ref()
                    .map(|b| crate::tui::text::short_name(&b.name, &it.zone_name))
                    .unwrap_or_else(|| label.clone());
                let mut v = vec![format!(
                    "Bu alan adında {sel}{n} ayrı {what} kaydı var. Hangisinin güncelleneceği belirsiz olduğu için DOKUNULMAYACAK."
                )];
                match bracket_list(note) {
                    Some(list) => {
                        for (i, r) in list.iter().enumerate() {
                            v.push(format!("  Kayıt {}: {r}", i + 1));
                        }
                    }
                    None => v.push(format!("Teknik not: {note}")),
                }
                let dup = action.and_then(|a| match a {
                    Action::Upsert { on_duplicates, .. } => Some(*on_duplicates),
                    _ => None,
                });
                if dup.is_none() || dup == Some(OnDuplicates::Conflict) {
                    v.push("Ne yapabilirsiniz: Cloudflare panelinden fazlalığı silip önizlemeyi yenileyin ya da işte \"Birden fazlaysa → İlkini güncelle, diğerlerini sil\" seçin.".into());
                } else {
                    v.push("Ne yapabilirsiniz: Cloudflare panelinden fazlalığı silip önizlemeyi yenileyin.".into());
                }
                v
            } else if note.contains("degismis") || note.contains("baska kayit olusmus") {
                let mut v = vec![
                    "İşlemden sonra elle değiştirilmiş; üzerine yazılmaz, elle bakılmalı.".into(),
                ];
                if let Some(b) = &it.before {
                    v.push(format!(
                        "  Şu anki değer: {}",
                        normalize_content(&b.record_type, &b.content)
                    ));
                }
                v
            } else if note.contains("artik yok") {
                vec!["Kayıt artık Cloudflare'de yok; geri alınamaz. Elle bakılmalı.".into()]
            } else if note.contains("onlendi") {
                vec![
                    "Bu kayda işteki başka bir değişiklik zaten dokunuyor; aynı kayıt iki kez değiştirilmesin diye bu satır uygulanmayacak.".into(),
                    format!("Teknik not: {note}"),
                ]
            } else {
                vec![
                    "Program karar veremedi; bu satıra dokunulmayacak, elle bakılmalı.".into(),
                    format!("Teknik not: {note}"),
                ]
            }
        }
        ItemKind::Skip => {
            let mut v = vec![if note.contains("on_missing=skip") {
                "Kayıt yok ve işte \"kayıt yoksa: dokunma (atla)\" seçili; bu yüzden atlandı.".to_string()
            } else if note.contains("zaten silinmis") {
                "Kayıt zaten silinmiş; yapılacak bir şey yok.".to_string()
            } else {
                "Değiştirilecek ya da silinecek uygun kayıt bulunamadı; atlandı.".to_string()
            }];
            v.push(format!("Teknik not: {note}"));
            v
        }
        _ => vec![],
    }
}

fn strip_rollback(note: &str) -> &str {
    if note.starts_with("rollback") {
        note.split_once("): ")
            .map(|(_, r)| r)
            .or_else(|| note.strip_prefix("rollback: "))
            .unwrap_or(note)
    } else {
        note
    }
}

// ------------------------------------------------------------------ sonuç

/// U2 başarısız satır nedeni (sade dil).
pub fn result_reason_tr(message: &str) -> String {
    if message == CANCELLED_MSG {
        "durduruldu — uygulanmadı".into()
    } else if message.starts_with("drift:") {
        "kayıt önizlemeden sonra değişmiş; dokunulmadı — önizlemeyi yenileyip tekrar deneyin".into()
    } else if message.contains(UNCERTAIN_MARK) {
        "Cloudflare yanıtı alınamadı, sonuç doğrulanamadı — Geçmiş'ten kontrol edin".into()
    } else {
        format!("başarısız: {}", first_line(message))
    }
}

/// Başarılı satırın fiili: `eklendi`, `güncellendi (p=reject → p=none)`, `silindi`.
pub fn result_done_tr(it: &PlanItem) -> String {
    match it.kind {
        ItemKind::Create => "eklendi".into(),
        ItemKind::Delete => "silindi".into(),
        ItemKind::Update => match item_lost_parts(it).and_then(|lp| lp.policy_change()) {
            Some((o, n)) => format!("güncellendi (p={o} → p={n})"),
            None => "güncellendi".into(),
        },
        _ => "tamam".into(),
    }
}

// ------------------------------------------------------------------ alan adı ayrıntısı

/// Motor koşul ayrıntısı: (tip, ad, niceleyici, eşleşme tanımı, sonuç, bulunanlar).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetailParts {
    pub rtype: String,
    pub name: String,
    pub quantifier: String,
    pub desc: String,
    pub ok: bool,
    /// `None`: `kayit yok`.
    pub found: Option<Vec<String>>,
}

/// `"<tip> <ad> <quantifier> <tanım>: EVET|HAYIR [<bulunanlar>]"` ayrıştırması.
pub fn parse_detail(d: &str) -> Option<DetailParts> {
    let d = d.trim();
    let (head, found) = if d.ends_with(']') {
        let i = d.rfind(" [")?;
        (&d[..i], Some(&d[i + 2..d.len() - 1]))
    } else {
        (d, None)
    };
    let (left, res) = head.rsplit_once(": ")?;
    let ok = match res.trim() {
        "EVET" => true,
        "HAYIR" => false,
        _ => return None,
    };
    let mut it = left.splitn(4, ' ');
    let rtype = it.next()?.to_string();
    let name = it.next()?.to_string();
    let quantifier = it.next()?.to_string();
    if !matches!(quantifier.as_str(), "any" | "all" | "none") {
        return None;
    }
    let desc = it.next()?.to_string();
    let found = match found {
        None => Some(vec![]),
        Some("kayit yok") | Some("kayıt yok") => None,
        Some(f) => Some(f.split(", ").map(str::to_string).collect()),
    };
    Some(DetailParts {
        rtype,
        name,
        quantifier,
        desc,
        ok,
        found,
    })
}

/// `exact "x"` → `tam olarak x`, `prefix "x"` → `x ile başlar`, `herhangi` → `fark etmez`.
fn desc_tr(desc: &str) -> String {
    let unq = |s: &str| s.trim().trim_matches('"').to_string();
    let (core, cs) = match desc.strip_suffix(" (harf duyarli)") {
        Some(c) => (c, " (harf duyarlı)"),
        None => (desc, ""),
    };
    let s = if core == "herhangi" {
        "fark etmez".to_string()
    } else if let Some(v) = core.strip_prefix("exact ") {
        format!("tam olarak {}", unq(v))
    } else if let Some(v) = core.strip_prefix("prefix ") {
        format!("{} ile başlar", unq(v))
    } else if let Some(v) = core.strip_prefix("contains ") {
        format!("{} içerir", unq(v))
    } else if let Some(v) = core.strip_prefix("regex ") {
        format!("düzenli ifade {v}")
    } else {
        core.to_string()
    };
    format!("{s}{cs}")
}

/// Kısa koşul tanımı: `@ MX en az biri tam olarak mail.example.net`.
pub fn condition_short_tr(p: &DetailParts) -> String {
    let q = match p.quantifier.as_str() {
        "all" => "hepsi",
        "none" => "hiçbiri",
        _ => "en az biri",
    };
    if p.desc == "herhangi" {
        return match p.quantifier.as_str() {
            "none" => format!("{} {} kaydı olmasın", p.name, p.rtype),
            _ => format!("{} {} kaydı olsun", p.name, p.rtype),
        };
    }
    format!("{} {} {q} {}", p.name, p.rtype, desc_tr(&p.desc))
}

fn status_tr(s: &str) -> String {
    match s {
        "active" => "etkin (active)".into(),
        "pending" => "bekliyor (pending — kurulumu bitmemiş)".into(),
        "initializing" => "hazırlanıyor (initializing)".into(),
        "moved" => "taşındı (moved)".into(),
        other => other.to_string(),
    }
}

/// Koşulun Türkçe cümlesi (kural cümlesiyle aynı dil):
/// `@ adlı MX kayıtlarından en az biri tam olarak x`, `_dmarc adında hiç TXT kaydı yok`.
pub fn cond_phrase_tr(c: &crate::job::Condition) -> String {
    use crate::job::Quantifier;
    use crate::tui::text::rule_text::{match_text, quant_text};
    let t = c.record_type.trim().to_ascii_uppercase();
    let n = c.name.trim();
    let all = n == "*";
    let n = if n.is_empty() { "@" } else { n };
    let named = if all {
        "herhangi bir addaki".to_string()
    } else {
        format!("{n} adlı")
    };
    let m = match_text(c.content.mode, &c.content.value, c.content.case_sensitive);
    match (c.quantifier, c.content.mode) {
        (Quantifier::None, MatchMode::Any) if all => format!("hiçbir adda {t} kaydı yok"),
        (Quantifier::None, MatchMode::Any) => format!("{n} adında hiç {t} kaydı yok"),
        (Quantifier::None, _) => format!("{named} {t} kayıtlarından hiçbiri {m} değil"),
        (_, MatchMode::Any) if all => format!("herhangi bir adda {t} kaydı var"),
        (_, MatchMode::Any) => format!("{n} adında en az bir {t} kaydı var"),
        (q, _) => format!("{named} {t} kayıtlarından {} {m}", quant_text(q)),
    }
}

fn found_tr(f: &str) -> String {
    if f == "kayıt yok" || f == "kayit yok" || f.is_empty() {
        "(kayıt yok)".into()
    } else {
        f.to_string()
    }
}

/// Kuralın bir alan adındaki sonucu, Türkçe satırlar (önizleme "neden?" paneli).
pub fn rule_report_lines(job: &Job, rr: &RuleReport) -> Vec<String> {
    let Some(r) = job.rules.get(rr.index) else {
        return vec![];
    };
    let head = r.label(rr.index);
    let Some(ok) = rr.matched else {
        let why = match rr.skipped.as_deref() {
            Some("kapalı") => "KAPALI",
            Some(x) => x,
            None => "atlandı",
        };
        return vec![format!("{head}: {why} (atlandı)")];
    };
    let mut v = vec![format!("{head}: {}", if ok { "EVET" } else { "HAYIR" })];
    if r.conditions.is_empty() {
        v.push("  koşul yok: kapsamdaki her alan adı".into());
    }
    let join = match r.join {
        crate::job::CondJoin::All => "VE",
        crate::job::CondJoin::Any => "VEYA",
    };
    for (ci, (c, cr)) in r.conditions.iter().zip(&rr.conditions).enumerate() {
        let pre = if ci == 0 {
            "  ".to_string()
        } else {
            format!("  {join} ")
        };
        v.push(format!(
            "{pre}K{}: {} → {}",
            ci + 1,
            cond_phrase_tr(c),
            if cr.ok { "EVET" } else { "HAYIR" }
        ));
        v.push(format!("      bulunan: {}", found_tr(&cr.found)));
    }
    v
}

/// Kuralın sonucu tek satır (canlı deneme "neden?"):
/// `K1: @ adlı A kayıtlarından en az biri tam olarak 1.2.3.4 → EVET (bulunan: 1.2.3.4)`.
pub fn rule_why_tr(job: &Job, rr: &RuleReport) -> String {
    let Some(r) = job.rules.get(rr.index) else {
        return String::new();
    };
    if rr.matched.is_none() {
        return rr.skipped.clone().unwrap_or_else(|| "atlandı".into());
    }
    if r.conditions.is_empty() {
        return "koşul yok: kapsamdaki her alan adı".into();
    }
    let join = match r.join {
        crate::job::CondJoin::All => " VE ",
        crate::job::CondJoin::Any => " VEYA ",
    };
    r.conditions
        .iter()
        .zip(&rr.conditions)
        .enumerate()
        .map(|(ci, (c, cr))| {
            format!(
                "K{}: {} → {} (bulunan: {})",
                ci + 1,
                cond_phrase_tr(c),
                if cr.ok { "EVET" } else { "HAYIR" },
                found_tr(&cr.found).trim_matches(|c| c == '(' || c == ')')
            )
        })
        .collect::<Vec<_>>()
        .join(join)
}

/// "Alan adları" sekmesi paneli: durum + kural/koşul satırları (Türkçe). Yeni planlarda
/// yapısal kural sonucu (`ZoneReport.rules`) ve işin koşulları kullanılır; eski plan
/// dosyalarında motor metni ayrıştırılır, ayrıştırılamazsa ham metin.
pub fn zone_detail_tr(z: &ZoneReport, job: Option<&Job>) -> Vec<String> {
    let mut v = vec![format!("Durum: {}", status_tr(&z.zone.status))];
    if let Some(e) = &z.error {
        v.push(format!(
            "Okunamadı: {}. Bu alan adına dokunulmayacak.",
            first_line(e)
        ));
    }
    if let Some(j) = job.filter(|j| !z.rules.is_empty() && j.rules.len() == z.rules.len()) {
        for rr in &z.rules {
            v.extend(rule_report_lines(j, rr));
        }
        return v;
    }
    // Eski metin: "Kural 2 'ad': EVET — A @ any …: EVET [..] VE …" → başlık + koşullar.
    let mut flat: Vec<String> = vec![];
    for d in &z.details {
        let split = d
            .split_once(": EVET — ")
            .map(|(h, r)| (h, "EVET", r))
            .or_else(|| d.split_once(": HAYIR — ").map(|(h, r)| (h, "HAYIR", r)));
        match split {
            Some((h, res, rest)) if h.starts_with("Kural ") => {
                flat.push(format!("{h}: {res}"));
                for part in rest.split(" VEYA ").flat_map(|p| p.split(" VE ")) {
                    flat.push(part.to_string());
                }
            }
            _ => flat.push(d.clone()),
        }
    }
    let mut k = 0;
    for d in &flat {
        match parse_detail(d) {
            Some(p) => {
                k += 1;
                v.push(format!(
                    "Koşul {} ({}): {}",
                    k,
                    condition_short_tr(&p),
                    if p.ok { "EVET" } else { "HAYIR" }
                ));
                match &p.found {
                    None => v.push(format!("  bulunan {}: (yok)", p.rtype)),
                    Some(f) if f.is_empty() => {}
                    Some(f) => v.push(format!("  bulunan {}: {}", p.rtype, f.join(", "))),
                }
            }
            None => {
                if d.starts_with("Kural ") {
                    k = 0;
                }
                v.push(d.clone())
            }
        }
    }
    if z.details.is_empty() && z.error.is_none() {
        v.push(if z.matched {
            "Koşul yok: işteki tüm alan adları seçilir.".into()
        } else {
            "Koşul sağlanmadı.".into()
        });
    }
    v
}

/// Eski ui.rs `zone_detail`: alan adı raporunun ham çok satırlı metni (teknik görünüm).
pub fn zone_detail_raw(z: &ZoneReport) -> String {
    let mut s = format!(
        "Alan adı: {} ({})\nDurum   : {}\nKoşul   : {}\n",
        z.zone.name,
        z.zone.id,
        z.zone.status,
        if z.matched {
            "sağlandı"
        } else {
            "sağlanmadı"
        }
    );
    if let Some(e) = &z.error {
        s.push_str(&format!("Hata    : {e}\n"));
    }
    s.push_str("\nKoşullar:\n");
    for d in &z.details {
        s.push_str(&format!("  - {d}\n"));
    }
    s
}

/// "Koşulu sağlayan yok" ekranı için: ilk koşulun bulunan değerlerinden `value`'ya en yakın
/// gerçek değer ve kaç alan adında görüldüğü. Önce `fold_tr` eşitliği, yoksa Levenshtein ≤ 2;
/// en sık görülen kazanır. Değerin kendisi (birebir) yakın sayılmaz.
pub fn nearest_value(value: &str, plan: &Plan) -> Option<(String, usize)> {
    let target = fold_tr(value);
    if target.is_empty() {
        return None;
    }
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for z in &plan.zones {
        let Some(p) = z.details.first().and_then(|d| parse_detail(d)) else {
            continue;
        };
        let mut per_zone = BTreeSet::new();
        for f in p.found.unwrap_or_default() {
            let f = f.trim().to_string();
            if !f.is_empty() {
                per_zone.insert(f);
            }
        }
        for f in per_zone {
            *seen.entry(f).or_default() += 1;
        }
    }
    let pick = |pred: &dyn Fn(&str) -> bool| {
        seen.iter()
            .filter(|(k, _)| k.as_str() != value.trim() && pred(k))
            .max_by_key(|(_, n)| **n)
            .map(|(k, n)| (k.clone(), *n))
    };
    pick(&|k: &str| fold_tr(k) == target)
        .or_else(|| pick(&|k: &str| levenshtein(&fold_tr(k), &target) <= 2))
}

/// `nearest_value`, yalnız ilk koşul `MX` iken (spesifikasyon: "En yakın gerçek MX").
pub fn nearest_mx(job: &Job, plan: &Plan) -> Option<(String, usize)> {
    let c = job.primary_conditions().first()?;
    if !c.record_type.eq_ignore_ascii_case("MX") || c.content.mode == MatchMode::Any {
        return None;
    }
    nearest_value(&c.content.value, plan)
}

/// İlk koşulun kısa Türkçe tanımı (boş durum ekranı): `@ MX kayıtlarından en az biri tam olarak "x"`.
pub fn first_condition_tr(job: &Job) -> Option<String> {
    let c = job.primary_conditions().first()?;
    let q = match c.quantifier {
        crate::job::Quantifier::All => "hepsi",
        crate::job::Quantifier::None => "hiçbiri",
        crate::job::Quantifier::Any => "en az biri",
    };
    let v = &c.content.value;
    let m = match c.content.mode {
        MatchMode::Any => return Some(format!("{} {} kaydı olsun", c.name, c.record_type)),
        MatchMode::Exact => format!("tam olarak \"{v}\""),
        MatchMode::Prefix => format!("\"{v}\" ile başlar"),
        MatchMode::Contains => format!("\"{v}\" içerir"),
        MatchMode::Regex => format!("düzenli ifade /{v}/"),
    };
    Some(format!(
        "{} {} kayıtlarından {q} {m}",
        c.name,
        c.record_type.to_ascii_uppercase()
    ))
}

// ------------------------------------------------------------------ küçük yardımcılar

/// TTL gösterimi: 1 = otomatik.
pub fn ttl_tr(ttl: u32) -> String {
    if ttl == 1 {
        "otomatik".into()
    } else {
        ttl.to_string()
    }
}

/// Proxy (turuncu bulut) gösterimi.
pub fn proxied_tr(p: Option<bool>) -> String {
    match p {
        Some(true) => "açık".into(),
        Some(false) => "kapalı".into(),
        None => "—".into(),
    }
}

/// `20261211T143818Z-dmarc-standart` → (zaman, iş adı).
pub fn parse_run_id(run_id: &str) -> Option<(chrono::DateTime<chrono::Utc>, String)> {
    let (ts, job) = run_id.split_once('-')?;
    let t = chrono::NaiveDateTime::parse_from_str(ts, "%Y%m%dT%H%M%SZ").ok()?;
    Some((t.and_utc(), job.to_string()))
}

/// İşlem etiketi (simge + metin): `+ Eklenecek`, `~ Güncellenecek`, `- SİLİNECEK` …
pub fn op_label(k: ItemKind, ascii: bool) -> String {
    format!(
        "{} {}",
        crate::tui::text::kind_glyph(k, ascii),
        crate::tui::text::kind_label_tr(k)
    )
}

/// Kalemin tam kayıt adı: `TXT _dmarc.zeta.com` (after > before; yoksa boş).
pub fn record_full(it: &PlanItem) -> String {
    if let Some(a) = &it.after {
        format!("{} {}", a.record_type, a.name)
    } else if let Some(b) = &it.before {
        format!("{} {}", b.record_type, b.name)
    } else {
        String::new()
    }
}

/// Panel başlığı: `zeta.com · TXT _dmarc.zeta.com · ~ güncellenecek`.
pub fn item_title_tr(it: &PlanItem, rollback: bool, ascii: bool) -> String {
    let what = match it.kind {
        ItemKind::Conflict | ItemKind::Error => {
            return format!("{} · Neden dokunulmuyor?", it.zone_name)
        }
        ItemKind::Update if rollback => "eski değere dönecek".to_string(),
        ItemKind::Delete if rollback => format!(
            "{} SİLİNECEK (bu işlemde eklenmişti)",
            crate::tui::text::kind_glyph(ItemKind::Delete, ascii)
        ),
        ItemKind::Create if rollback => format!(
            "{} geri eklenecek",
            crate::tui::text::kind_glyph(ItemKind::Create, ascii)
        ),
        ItemKind::Delete => op_label(it.kind, ascii),
        k => format!(
            "{} {}",
            crate::tui::text::kind_glyph(k, ascii),
            crate::tui::text::kind_label_tr(k).to_lowercase()
        ),
    };
    let rec = record_full(it);
    if rec.is_empty() {
        format!("{} · {what}", it.zone_name)
    } else {
        format!("{} · {rec} · {what}", it.zone_name)
    }
}

/// `TTL: 3600 (korunur) · Proxy: — · Öncelik: — · Not: —`
pub fn meta_line_tr(it: &PlanItem) -> String {
    let b = it.before.as_ref();
    let a = it.after.as_ref();
    let pair = |o: Option<String>, n: Option<String>| -> String {
        match (o, n) {
            (Some(o), Some(n)) if o == n => {
                if o == "—" {
                    o
                } else {
                    format!("{o} (korunur)")
                }
            }
            (Some(o), Some(n)) => format!("{o} → {n}"),
            (Some(o), None) | (None, Some(o)) => o,
            (None, None) => "—".into(),
        }
    };
    let opt_s = |s: &Option<String>| match s.as_deref().map(str::trim) {
        Some(x) if !x.is_empty() => x.to_string(),
        _ => "—".to_string(),
    };
    let ttl = pair(b.map(|b| ttl_tr(b.ttl)), a.map(|a| ttl_tr(a.ttl)));
    let px = pair(
        b.map(|b| proxied_tr(b.proxied)),
        a.map(|a| proxied_tr(a.proxied)),
    );
    let pr = pair(
        b.map(|b| b.priority.map(|p| p.to_string()).unwrap_or("—".into())),
        a.map(|a| a.priority.map(|p| p.to_string()).unwrap_or("—".into())),
    );
    let cm = pair(b.map(|b| opt_s(&b.comment)), a.map(|a| opt_s(&a.comment)));
    format!("TTL: {ttl} · Proxy: {px} · Öncelik: {pr} · Not: {cm}")
}

/// Kalemin önceki/sonraki değeri (normalize; TXT tırnakları kaldırılmış).
pub fn before_value(it: &PlanItem) -> Option<String> {
    it.before
        .as_ref()
        .map(|b| normalize_content(&b.record_type, &b.content))
}

pub fn after_value(it: &PlanItem) -> Option<String> {
    it.after
        .as_ref()
        .map(|a| normalize_content(&a.record_type, &a.content))
}

// ------------------------------------------------------------------ kurallar
//
// Kural yardımcıları: ekranlar bunları `crate::tui::rules_view` üzerinden kullanır (§6.3).
// Hepsi saf; motor değişikliği gerektirmez (§5.4).

/// Bir kuralın bir alan adındaki sonucu (P1 "Alan adları" sekmesinin kural sütunları).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleOutcome {
    /// Koşullar sağlandı (`EVET`).
    Yes,
    /// Koşullar sağlanmadı (`HAYIR`).
    No,
    /// Kural bu alan adını kapsamıyor (`—`).
    OutOfScope,
    /// Kural kapalı (`○`).
    Disabled,
    /// Alan adı okunamadı / rapor satırı yok (`?`).
    Unknown,
}

impl RuleOutcome {
    /// Hücre metni (renk tek bilgi taşıyıcı değil: her durum bir sözcük ya da simge).
    pub fn cell(self, ascii: bool) -> &'static str {
        match self {
            RuleOutcome::Yes => "EVET",
            RuleOutcome::No => "HAYIR",
            RuleOutcome::OutOfScope => "—",
            RuleOutcome::Disabled => {
                if ascii {
                    "o"
                } else {
                    "○"
                }
            }
            RuleOutcome::Unknown => "?",
        }
    }
}

/// Alan adının kural bazlı sonuçları (`job.rules` sırasıyla).
///
/// - Kapalı ve kapsam dışı durumlar `Rule`/`ZoneSelector`'den HESAPLANIR.
/// - EVET/HAYIR, `Rule::label(i)` önekiyle `ZoneReport.details`'ten okunur.
/// - Tek ve adsız kurallı işte (motor kural etiketi yazmaz) sonuç `matched`'dir.
/// - Okunamayan alan adında etkin ve kapsamdaki kurallar `Unknown`.
pub fn rule_outcomes(job: &Job, z: &ZoneReport) -> Vec<RuleOutcome> {
    let labelled = job.labels_rules();
    let structured = z.rules.len() == job.rules.len() && !z.rules.is_empty();
    job.rules
        .iter()
        .enumerate()
        .map(|(i, r)| {
            if !r.enabled {
                return RuleOutcome::Disabled;
            }
            if !r.scope(job).matches(&z.zone.name, &z.zone.status) {
                return RuleOutcome::OutOfScope;
            }
            if z.error.is_some() {
                return RuleOutcome::Unknown;
            }
            if structured {
                return match z.rules[i].matched {
                    Some(true) => RuleOutcome::Yes,
                    Some(false) => RuleOutcome::No,
                    None => RuleOutcome::Unknown,
                };
            }
            if !labelled {
                return if z.matched {
                    RuleOutcome::Yes
                } else {
                    RuleOutcome::No
                };
            }
            let head = format!("{}: ", r.label(i));
            match z.details.iter().find_map(|d| d.strip_prefix(&head)) {
                Some(rest) if rest.starts_with("EVET") => RuleOutcome::Yes,
                Some(rest) if rest.starts_with("HAYIR") => RuleOutcome::No,
                _ => RuleOutcome::Unknown,
            }
        })
        .collect()
}

/// Kalemin kuralı (0 tabanlı). Eski plan/journal kalemlerinde (`rule_index` yok) 0 = Kural 1.
pub fn item_rule(it: &PlanItem) -> usize {
    it.rule_index.unwrap_or(0)
}

/// Kısa kural etiketi (sütun, süzgeç): `1 A taşıma` ya da adsızsa `1`.
pub fn short_label(job: Option<&Job>, ri: usize) -> String {
    match job.and_then(|j| j.rules.get(ri)).map(|r| r.name.trim()) {
        Some(n) if !n.is_empty() => format!("{} {n}", ri + 1),
        _ => (ri + 1).to_string(),
    }
}

/// Tam kural etiketi: `Kural 2 'A taşıma'` (iş yoksa `Kural 2`).
pub fn rule_label(job: Option<&Job>, ri: usize) -> String {
    match job.and_then(|j| j.rules.get(ri)) {
        Some(r) => r.label(ri),
        None => format!("Kural {}", ri + 1),
    }
}

/// Plandaki kural sayısı: iş varsa kural sayısı, yoksa kalemlerdeki en büyük `rule_index` + 1.
pub fn rule_count(plan: &Plan, job: Option<&Job>) -> usize {
    let from_items = plan
        .items
        .iter()
        .filter(|i| i.kind != ItemKind::Error)
        .map(|i| item_rule(i) + 1)
        .max()
        .unwrap_or(0);
    job.map(|j| j.rules.len()).unwrap_or(0).max(from_items)
}

/// Kural başına sayılar (P1 Kurallar sekmesi, O1 kırılımı, U2 özeti).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleCounts {
    /// Kuralın uyduğu (EVET) alan adı sayısı.
    pub matched: usize,
    pub create: usize,
    pub update: usize,
    pub delete: usize,
    pub conflict: usize,
    pub skip: usize,
    pub no_change: usize,
}

impl RuleCounts {
    pub fn changes(&self) -> usize {
        self.create + self.update + self.delete
    }
}

/// Kural başına sayılar. `only_selected`: yalnız seçili değişiklik kalemleri (O1).
/// `matched` iş biliniyorsa `rule_outcomes`'tan, bilinmiyorsa kalemi olan alan adlarından.
pub fn per_rule_counts(plan: &Plan, job: Option<&Job>, only_selected: bool) -> Vec<RuleCounts> {
    let n = rule_count(plan, job);
    let mut v = vec![RuleCounts::default(); n];
    for it in &plan.items {
        if it.kind == ItemKind::Error {
            continue;
        }
        let Some(c) = v.get_mut(item_rule(it)) else {
            continue;
        };
        match it.kind {
            k if k.is_change() && only_selected && !it.selected => {}
            ItemKind::Create => c.create += 1,
            ItemKind::Update => c.update += 1,
            ItemKind::Delete => c.delete += 1,
            ItemKind::Conflict => c.conflict += 1,
            ItemKind::Skip => c.skip += 1,
            ItemKind::NoChange => c.no_change += 1,
            ItemKind::Error => {}
        }
    }
    match job {
        Some(j) => {
            for z in &plan.zones {
                for (i, o) in rule_outcomes(j, z).into_iter().enumerate() {
                    if o == RuleOutcome::Yes {
                        if let Some(c) = v.get_mut(i) {
                            c.matched += 1;
                        }
                    }
                }
            }
        }
        None => {
            for (i, c) in v.iter_mut().enumerate() {
                let zones: BTreeSet<&str> = plan
                    .items
                    .iter()
                    .filter(|it| it.kind != ItemKind::Error && item_rule(it) == i)
                    .map(|it| it.zone_name.as_str())
                    .collect();
                c.matched = zones.len();
            }
        }
    }
    v
}

/// Eylem türünün ekrandaki adı: `AYARLA` / `DEĞİŞTİR` / `SİL`.
pub fn action_kind_tr(a: &Action) -> &'static str {
    match a {
        Action::Upsert { .. } => "AYARLA",
        Action::Replace { .. } => "DEĞİŞTİR",
        Action::Delete { .. } => "SİL",
    }
}

/// Kalemin kaynağı: `Kural 1 'A taşıma' · E1 DEĞİŞTİR · seçim: tam olarak "x" olan · her kayıt: www`.
/// Okunamayan alan adı (`Error`) kalemlerinde `None`. Seçim önce kalemin render edilmiş
/// `select`'inden (for_each yer tutucuları çözülmüş), yoksa işteki eylemden okunur.
pub fn rule_reason_tr(it: &PlanItem, job: Option<&Job>) -> Option<String> {
    if it.kind == ItemKind::Error {
        return None;
    }
    let ri = item_rule(it);
    let mut s = rule_label(job, ri);
    let Some(ai) = it.action_index else {
        return Some(s);
    };
    let action = job.and_then(|j| j.action_at(Some(ri), ai));
    s.push_str(&format!(" · E{}", ai + 1));
    if let Some(a) = action {
        s.push_str(&format!(" {}", action_kind_tr(a)));
    }
    let sel = it.select.as_ref().or(action.map(|a| a.select()));
    if let Some(m) = sel.filter(|m| m.mode != MatchMode::Any) {
        s.push_str(&format!(" · seçim: {}", select_phrase_tr(m)));
    }
    if let (Some(Action::Upsert { on_duplicates, .. }), ItemKind::Conflict) = (action, it.kind) {
        let d = match on_duplicates {
            OnDuplicates::Conflict => "çakışma say",
            OnDuplicates::Collapse => "ilkini güncelle, diğerlerini SİL",
            OnDuplicates::UpdateAll => "hepsini güncelle",
        };
        s.push_str(&format!(" · birden çoksa: {d}"));
    }
    if action.is_some_and(|a| a.for_each().is_some()) {
        if let Some(n) = for_each_name(it) {
            s.push_str(&format!(" · her kayıt: {n}"));
        }
    }
    Some(s)
}

/// for_each kaleminin kayıt adı (zone'a göreli).
fn for_each_name(it: &PlanItem) -> Option<String> {
    let n = it
        .after
        .as_ref()
        .map(|a| a.name.as_str())
        .or(it.before.as_ref().map(|b| b.name.as_str()))?;
    Some(crate::tui::text::short_name(n, &it.zone_name))
}

/// P1 "Not" sütunu, iş bilgisiyle: `item_note_tr` boşsa ve eylem for_each ise `her kayıt: www`.
pub fn item_note_job_tr(it: &PlanItem, rollback: bool, job: Option<&Job>) -> String {
    let n = item_note_tr(it, rollback);
    if !n.is_empty() || rollback || !it.kind.is_change() {
        return n;
    }
    let fe = job
        .and_then(|j| it.action_index.and_then(|a| j.action_at(it.rule_index, a)))
        .is_some_and(|a| a.for_each().is_some());
    match (fe, for_each_name(it)) {
        (true, Some(name)) => format!("her kayıt: {name}"),
        _ => n,
    }
}

/// Çok kurallı işte "Alan adları" sekmesinin ölçek cümlesi.
pub fn scale_sentence_rules_tr(plan: &Plan) -> String {
    let n = plan.zones.len();
    let m = plan.zones.iter().filter(|z| z.matched).count();
    format!(
        "{n} alan adına bakıldı: {} en az bir kural uydu, {} hiçbiri.",
        locative(m as u64),
        locative((n - m) as u64)
    )
}

/// Bulunma eki: `4'ünde`, `62'sinde`, `0'ında`, `9'unda`.
fn locative(n: u64) -> String {
    let e = with_ek_i(n);
    let back = e.ends_with('ı') || e.ends_with('u');
    format!("{e}{}", if back { "nda" } else { "nde" })
}

/// O1 kural kırılımı (3'ten fazla kuralda tek satır): `1 'A taşıma' 3 · 2 1 · 3 'Eski IP' 1`.
/// Yalnız değişikliği olan kurallar yazılır.
pub fn rule_breakdown_line(counts: &[RuleCounts], job: Option<&Job>) -> String {
    counts
        .iter()
        .enumerate()
        .filter(|(_, c)| c.changes() > 0)
        .map(|(i, c)| {
            let name = job
                .and_then(|j| j.rules.get(i))
                .map(|r| r.name.trim())
                .filter(|n| !n.is_empty());
            match name {
                Some(n) => format!("{} '{}' {}", i + 1, truncate(n, 10), c.changes()),
                None => format!("{} {}", i + 1, c.changes()),
            }
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::plan_view::tests::{dmarc_plan, sample_plan};

    /// Silme sayısı özetin başında: dar ekranda satır kırpılsa da görünür.
    #[test]
    fn delete_count_comes_first() {
        let c = SummaryCounts {
            create: 2,
            update: 4,
            delete: 1,
            ..Default::default()
        };
        assert!(changes_phrase(&c).starts_with("1 kayıt SİLİNECEK"));
    }

    #[test]
    fn summary_normal_and_counts() {
        let p = dmarc_plan();
        let (a, b) = plan_summary_tr(&p);
        assert_eq!(
            a,
            "3 alan adında değişiklik yapılacak: 1 kayıt eklenecek, 2 kayıt güncellenecek."
        );
        assert_eq!(
            b,
            "1 alan adında çakışma var, ona dokunulmayacak. 1'i zaten iyi."
        );
        // eski ornek: hata + silme + atlama
        let (a, b) = plan_summary_tr(&sample_plan());
        assert!(a.starts_with("2 alan adında değişiklik yapılacak:"), "{a}");
        assert!(a.contains("1 kayıt SİLİNECEK"), "{a}");
        assert!(b.contains("1 alan adı okunamadı (hata)"), "{b}");
        assert!(b.contains("1 kayıt ayara göre atlandı."), "{b}");
        assert!(b.contains("onlara") || b.contains("ona"), "{b}");
    }

    #[test]
    fn summary_same_zone_multi_action() {
        // Ayni alan adinda iki aksiyon: alan adi bir kez, kayit iki kez sayilir.
        let mut p = dmarc_plan();
        let mut extra = p.items[0].clone();
        extra.action_index = Some(1);
        p.items.push(extra);
        let (a, _) = plan_summary_tr(&p);
        assert!(
            a.starts_with("3 alan adında değişiklik yapılacak: 2 kayıt eklenecek"),
            "{a}"
        );
    }

    #[test]
    fn summary_no_change_no_match_problems_and_rollback() {
        let mut p = dmarc_plan();
        p.items.retain(|i| i.kind == ItemKind::NoChange);
        assert_eq!(
            plan_summary_tr(&p).0,
            "Değişiklik gerekmiyor: koşulu sağlayan 5 alan adının hepsi zaten doğru."
        );
        let mut p = dmarc_plan();
        for z in &mut p.zones {
            z.matched = false;
        }
        p.items.clear();
        assert_eq!(
            plan_summary_tr(&p).0,
            "7 alan adı tarandı ama hiçbiri koşulu sağlamadı. Yapılacak değişiklik yok."
        );
        let mut p = dmarc_plan();
        p.items.retain(|i| i.kind == ItemKind::Conflict);
        assert_eq!(
            plan_summary_tr(&p).0,
            "Değiştirilebilecek kayıt yok; 1 alan adında çakışma var, elle bakılmalı."
        );
        // geri alma
        let mut p = dmarc_plan();
        p.items.retain(|i| i.kind.is_change());
        p.items[0].kind = ItemKind::Delete;
        let (a, b) = rollback_summary_tr(&p);
        assert_eq!(
            a,
            "3 alan adında eski hâle dönülecek: 2 kayıt eski değerine döndürülecek, 1 eklenen kayıt SİLİNECEK."
        );
        assert_eq!(b, "Sonradan değişmiş kayıt yok.");
        p.items[1].kind = ItemKind::Conflict;
        assert_eq!(
            rollback_summary_tr(&p).1,
            "1 kayıt sonradan değişmiş; onlara dokunulmayacak."
        );
        assert_eq!(
            scale_sentence_tr(&dmarc_plan()),
            "7 alan adına bakıldı: 5'i koşulu sağladı, 2'si sağlamadı (dokunulmaz)."
        );
    }

    #[test]
    fn lost_parts_dmarc() {
        let lp = lost_parts(
            "TXT",
            "\"v=DMARC1; p=quarantine; rua=mailto:d@zeta.com; ruf=mailto:f@zeta.com\"",
            "\"v=DMARC1; p=none; sp=none; adkim=r; aspf=r\"",
        );
        assert!(lp.dmarc && lp.parse_ok);
        assert_eq!(
            lp.removed,
            vec!["rua=mailto:d@zeta.com", "ruf=mailto:f@zeta.com"]
        );
        assert_eq!(
            lp.changed,
            vec![("p".into(), "quarantine".into(), "none".into())]
        );
        assert_eq!(lp.added, vec!["sp=none", "adkim=r", "aspf=r"]);
        let w = lp.warnings();
        assert_eq!(
            w[0],
            "Dikkat: eski kayıttaki rua=mailto:d@zeta.com yeni kayıtta yok (DMARC raporları artık bu adrese gitmeyecek)."
        );
        assert_eq!(
            lp.change_line().unwrap(),
            "Değişen: p=quarantine → p=none · Eklenen: sp=none, adkim=r, aspf=r"
        );
        assert!(lp.infos("ℹ")[0].contains("Politika gevşiyor: p=quarantine → p=none"));
        assert!(
            lp.policy_change().is_none(),
            "kayip varken politika notu yok"
        );
        // yalniz politika
        let lp = lost_parts("TXT", "v=DMARC1; p=reject", "v=DMARC1; p=none; sp=none");
        assert_eq!(lp.policy_change(), Some(("reject".into(), "none".into())));
        assert!(!lp.has_loss());
        // esit deger: hicbir sey yazilmaz
        let lp = lost_parts("TXT", "\"v=DMARC1; p=none\"", "v=DMARC1; p=none");
        assert_eq!(lp.removed.len() + lp.changed.len() + lp.added.len(), 0);
        assert!(lp.parse_ok && lp.warnings().is_empty() && lp.change_line().is_none());
    }

    #[test]
    fn lost_parts_spf_and_unparsable() {
        let lp = lost_parts(
            "TXT",
            "v=spf1 include:_spf.google.com include:mail.x.com ~all",
            "v=spf1 include:_spf.google.com -all",
        );
        assert!(lp.spf);
        assert_eq!(lp.removed, vec!["include:mail.x.com"]);
        assert_eq!(
            lp.changed,
            vec![("all".into(), "~all".into(), "-all".into())]
        );
        assert!(lp.warnings()[0].contains("reddedilebilir"));
        assert_eq!(lp.change_line().unwrap(), "Değişen: ~all → -all");
        // ayristirilamaz TXT
        let lp = lost_parts("TXT", "google-site-verification=abc", "baska bir sey");
        assert!(!lp.parse_ok);
        assert!(lp.infos("ℹ")[0].contains("Otomatik karşılaştırma yapılamadı"));
        // TXT olmayan: analiz yok, sorun da denmez
        let lp = lost_parts("A", "1.1.1.1", "2.2.2.2");
        assert!(lp.parse_ok && lp.warnings().is_empty() && lp.infos("i").is_empty());
    }

    #[test]
    fn notes_and_reasons() {
        let p = dmarc_plan();
        let notes: Vec<String> = p.items.iter().map(|i| item_note_tr(i, false)).collect();
        assert!(notes.contains(&"⚠ etiket kaybı".to_string()), "{notes:?}");
        assert!(notes.contains(&"p: reject → none".to_string()), "{notes:?}");
        assert!(
            notes.contains(&"2 DMARC kaydı var".to_string()),
            "{notes:?}"
        );
        assert_eq!(result_reason_tr(CANCELLED_MSG), "durduruldu — uygulanmadı");
        assert!(result_reason_tr("drift: kayit plandan sonra degismis")
            .starts_with("kayıt önizlemeden sonra değişmiş"));
        assert!(
            result_reason_tr("guncelleme sonucu bilinmiyor [belirsiz]: zaman asimi")
                .starts_with("Cloudflare yanıtı alınamadı")
        );
        assert_eq!(
            result_reason_tr("guncelleme basarisiz: HTTP 500\nayrinti"),
            "başarısız: guncelleme basarisiz: HTTP 500"
        );
        let beta = p.items.iter().find(|i| i.zone_name == "beta.com").unwrap();
        assert_eq!(result_done_tr(beta), "güncellendi (p=reject → p=none)");
        // geri alma notlari
        let mut u = beta.clone();
        u.note = "rollback (belirsiz kalem: sonucu loglanmamis, canli durumla degerlendirildi): x"
            .into();
        assert!(is_uncertain(&u));
        assert_eq!(item_note_tr(&u, true), "? belirsiz");
        u.note = "rollback: x".into();
        assert_eq!(item_note_tr(&u, true), "eski değere döner");
    }

    #[test]
    fn conflict_explanation_lists_records() {
        let p = dmarc_plan();
        let g = p
            .items
            .iter()
            .find(|i| i.kind == ItemKind::Conflict)
            .unwrap();
        let job = crate::tui::plan_view::tests::dmarc_job();
        let v = conflict_explanation_tr(g, Some(&job));
        assert_eq!(
            v[0],
            "Bu alan adında \"v=DMARC1\" ile başlayan 2 ayrı _dmarc kaydı var. Hangisinin güncelleneceği belirsiz olduğu için DOKUNULMAYACAK."
        );
        assert_eq!(v[1], "  Kayıt 1: v=DMARC1; p=reject");
        assert!(v[2].contains("rua=mailto:x@gamma.com.tr"));
        assert!(v[3].starts_with("Ne yapabilirsiniz"));
        // ayristirilamayan not
        let mut g2 = g.clone();
        g2.note = "garip motor notu".into();
        let v = conflict_explanation_tr(&g2, None);
        assert!(
            v.iter().any(|l| l == "Teknik not: garip motor notu"),
            "{v:?}"
        );
        let mut e = g.clone();
        e.kind = ItemKind::Error;
        e.note = "DNS kayitlari okunamadi: HTTP 500".into();
        assert!(conflict_explanation_tr(&e, None)[0]
            .starts_with("Bu alan adı okunamadı: DNS kayitlari okunamadi: HTTP 500."));
        assert_eq!(
            reason_line_tr(
                p.items.iter().find(|i| i.zone_name == "zeta.com").unwrap(),
                Some(&job),
                false
            ),
            "Koşul 1 sağlandı · Değişiklik 1 (seçim: \"v=DMARC1\" ile başlayan)"
        );
    }

    /// Regresyon: `_dmarc`'ta CNAME engeli, "teke indir" silme notu ve DMARC
    /// olmayan TXT'nin çakışma notunda "DMARC" diye anılmaması.
    #[test]
    fn collapse_delete_cname_and_non_dmarc_notes() {
        use crate::engine::plan_zone;
        use crate::model::{DnsRecord, Zone};
        let job = Job::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("jobs/dmarc-standart.toml"),
        )
        .unwrap();
        let rec = |id: &str, t: &str, n: &str, c: &str| DnsRecord {
            id: id.into(),
            record_type: t.into(),
            name: n.into(),
            content: c.into(),
            ttl: 1,
            proxied: None,
            priority: if t == "MX" { Some(10) } else { None },
            comment: None,
            extra: Default::default(),
        };
        let z = Zone {
            id: "z".into(),
            name: "zeta.com".into(),
            status: "active".into(),
            account: None,
        };
        let mx = rec("m", "MX", "zeta.com", "mail.example.net");
        // CNAME engeli
        let (_, items) = plan_zone(
            &job,
            &z,
            &[
                mx.clone(),
                rec("c", "CNAME", "_dmarc.zeta.com", "zeta.com.dmarc.vendor.net"),
            ],
        );
        assert_eq!(items.len(), 1);
        assert_eq!(item_note_tr(&items[0], false), "adda CNAME var");
        let v = conflict_explanation_tr(&items[0], Some(&job));
        assert_eq!(
            v[0],
            "_dmarc adında bir CNAME kaydı var (→ zeta.com.dmarc.vendor.net); kayıt büyük olasılıkla başka bir sağlayıcıya devredilmiş. Aynı adda CNAME ile başka kayıt bulunamaz; bu yüzden EKLENMEYECEK."
        );
        assert!(v[1].starts_with("Ne yapabilirsiniz"), "{v:?}");
        // teke indir: silinen satırın notu
        let recs = [
            mx.clone(),
            rec("d", "TXT", "_dmarc.zeta.com", "\"v=DMARC1; p=reject\""),
            rec("t", "TXT", "_dmarc.zeta.com", "\"baska-dogrulama=1\""),
        ];
        let (_, items) = plan_zone(&job, &z, &recs);
        let del = items.iter().find(|i| i.kind == ItemKind::Delete).unwrap();
        assert_eq!(item_note_tr(del, false), "teke indir: fazla kayıt");
        // çakışma say: DMARC olmayan kayıt varken "2 DMARC kaydı" denmez
        let mut j2 = job.clone();
        if let Action::Upsert { on_duplicates, .. } = &mut j2.rules[0].actions[0] {
            *on_duplicates = OnDuplicates::Conflict;
        }
        let (_, items) = plan_zone(&j2, &z, &recs);
        assert_eq!(item_note_tr(&items[0], false), "2 uygun kayıt var");
    }

    #[test]
    fn zone_detail_and_nearest_mx() {
        let p = dmarc_plan();
        let gz = p
            .zones
            .iter()
            .find(|z| z.zone.name == "gamma.com.tr")
            .unwrap();
        let v = zone_detail_tr(gz, None);
        assert_eq!(v[0], "Durum: etkin (active)");
        assert_eq!(
            v[1],
            "Koşul 1 (@ MX en az biri tam olarak mail.example.net): EVET"
        );
        assert_eq!(v[2], "  bulunan MX: mail.example.net");
        let raw = ZoneReport {
            details: vec!["anlasilmaz".into()],
            ..gz.clone()
        };
        assert_eq!(zone_detail_tr(&raw, None)[1], "anlasilmaz");
        assert!(zone_detail_raw(gz).contains("Koşullar:"));
        // maıl.example.net (Turkce ı) -> mail.example.net
        let mut job = crate::tui::plan_view::tests::dmarc_job();
        job.rules[0].conditions[0].content.value = "maıl.example.net".into();
        assert_eq!(
            nearest_mx(&job, &p),
            Some(("mail.example.net".to_string(), 5))
        );
        job.rules[0].conditions[0].content.value = "mail.example.ne".into();
        assert_eq!(nearest_mx(&job, &p).unwrap().0, "mail.example.net");
        job.rules[0].conditions[0].content.value = "tamamen-baska.example".into();
        assert_eq!(nearest_mx(&job, &p), None);
        assert_eq!(
            first_condition_tr(&crate::tui::plan_view::tests::dmarc_job()).unwrap(),
            "@ MX kayıtlarından en az biri tam olarak \"mail.example.net\""
        );
        let (t, j) = parse_run_id("20261211T143818Z-dmarc-standart").unwrap();
        assert_eq!(j, "dmarc-standart");
        assert_eq!(t.format("%H%M").to_string(), "1438");
        assert_eq!(ttl_tr(1), "otomatik");
        assert_eq!(proxied_tr(Some(true)), "açık");
    }

    #[test]
    fn rollback_lost_parts_are_info_in_rollback_terms() {
        let lp = lost_parts(
            "TXT",
            "v=DMARC1; p=none; sp=none; adkim=r; aspf=r",
            "v=DMARC1; p=reject",
        );
        let t = lp.rollback_info().unwrap();
        assert!(t.starts_with("Geri alınca şu an olan sp=none"), "{t}");
        assert!(!t.contains("eski kayıttaki"), "{t}");
    }

    #[test]
    fn rules_view_outcomes() {
        use crate::tui::plan_view::tests::{dmarc_job, rules_job, rules_plan};
        let job = rules_job();
        let plan = rules_plan();
        let z = |n: &str| plan.zones.iter().find(|z| z.zone.name == n).unwrap();
        use RuleOutcome::*;
        // etiketli: kapsam dışı ve kapalı hesaplanır, EVET/HAYIR details'ten
        assert_eq!(
            rule_outcomes(&job, z("alpha.com.tr")),
            vec![Yes, OutOfScope, Yes, Disabled]
        );
        assert_eq!(
            rule_outcomes(&job, z("ornek.com.tr")),
            vec![Yes, Yes, Yes, Disabled]
        );
        assert_eq!(
            rule_outcomes(&job, z("delta.org")),
            vec![Yes, OutOfScope, No, Disabled]
        );
        // okunamayan alan adı
        let mut e = z("beta.com").clone();
        e.error = Some("HTTP 500".into());
        assert_eq!(rule_outcomes(&job, &e)[0], Unknown);
        // tek ve adsız kurallı iş (eski biçim): matched
        let d = dmarc_job();
        let mut r = z("beta.com").clone();
        r.matched = false;
        assert_eq!(rule_outcomes(&d, &r), vec![No]);
        r.matched = true;
        assert_eq!(rule_outcomes(&d, &r), vec![Yes]);
        assert_eq!(Disabled.cell(true), "o");
        assert_eq!(OutOfScope.cell(false), "—");
    }

    #[test]
    fn rules_view_counts_labels_and_reason() {
        use crate::tui::plan_view::tests::{dmarc_plan, rules_job, rules_plan};
        let job = rules_job();
        let plan = rules_plan();
        assert_eq!(rule_count(&plan, Some(&job)), 4);
        assert_eq!(rule_count(&dmarc_plan(), None), 1);
        let c = per_rule_counts(&plan, Some(&job), false);
        assert_eq!(c.len(), 4);
        assert_eq!((c[0].matched, c[0].update, c[0].create), (4, 4, 0));
        assert_eq!((c[1].matched, c[1].update), (1, 1));
        assert_eq!((c[2].matched, c[2].create), (3, 4));
        assert_eq!(c[3], RuleCounts::default());
        // iş bilinmiyorsa uyduğu alan adı kalemlerden
        let c = per_rule_counts(&plan, None, false);
        assert_eq!(c.len(), 3);
        assert_eq!(c[2].matched, 3);
        // yalnız seçililer
        let mut p2 = plan.clone();
        for it in p2.items.iter_mut() {
            it.selected = false;
        }
        assert_eq!(per_rule_counts(&p2, Some(&job), true)[0].changes(), 0);
        assert_eq!(short_label(Some(&job), 1), "2 A'ya göre SPF");
        assert_eq!(short_label(None, 1), "2");
        assert_eq!(rule_label(Some(&job), 0), "Kural 1 'A taşıma'");
        assert_eq!(rule_label(None, 4), "Kural 5");
        // Neden: for_each + render edilmiş select
        let fe = plan
            .items
            .iter()
            .find(|i| i.rule_index == Some(2) && i.zone_name == "beta.com")
            .unwrap();
        assert_eq!(
            rule_reason_tr(fe, Some(&job)).unwrap(),
            "Kural 3 'Eski IP işaretle' · E1 AYARLA · seçim: \"tasinacak-ip=\" ile başlayan · her kayıt: www"
        );
        assert_eq!(item_note_job_tr(fe, false, Some(&job)), "her kayıt: www");
        assert_eq!(item_note_job_tr(fe, false, None), "");
        let r1 = plan.items.iter().find(|i| i.rule_index == Some(0)).unwrap();
        assert_eq!(
            rule_reason_tr(r1, Some(&job)).unwrap(),
            "Kural 1 'A taşıma' · E1 DEĞİŞTİR · seçim: tam olarak \"203.0.113.10\" olan"
        );
        assert!(scale_sentence_rules_tr(&plan).contains("4'ünde en az bir kural uydu, 0'ında"));
        assert_eq!(
            rule_breakdown_line(&per_rule_counts(&plan, Some(&job), false), Some(&job)),
            "1 'A taşıma' 4 · 2 'A'ya göre…' 1 · 3 'Eski IP i…' 4"
        );
    }
}
