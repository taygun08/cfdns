//! Canlı deneme (§3.9): okunmuş kayıtlarla motorun SAF `plan_zone` fonksiyonu yerelde çalışır.
//! Ağa çıkılmaz, DNS değişmez, hiçbir şey diske yazılmaz.
//!
//! - [`RecordCache`]: yalnızca bellekte (`App.record_cache`; E1'den çıkıp dönünce aynı hesap
//!   için yeniden kullanılır). `Debug` çıktısı kayıt içeriğini YAZMAZ.
//! - [`run`]: seçili alan adları için `plan_zone`; "Bu kural" görünümü `rule_index == n`
//!   kalemlerini süzer, "Tüm kurallar" kurallar arası çakışmayı da gösterir. Kapalı kural
//!   denenirken geçici olarak açılır (önizlemede çalışmaz).
//! - Sonuçlar `build_plan` ile AYNIDIR (aynı kayıtlarla; test `live_equals_build_plan`).

use std::collections::BTreeSet;

use crate::engine::{plan_zone, ItemKind, PlanItem};
use crate::job::Job;
use crate::model::{normalize_name, DnsRecord, Zone};
use crate::tui::text::plan_text::rule_why_tr;

pub use crate::tui::app::RecordCache;

/// Bir alan adının bu kural için sonucu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Kural bu alan adında uydu.
    Yes,
    No,
    /// Kural kapsamı dışında.
    OutOfScope,
    /// Okunamadı.
    Error(String),
}

/// Canlı tablo satırı.
#[derive(Debug, Clone)]
pub struct LiveRow {
    pub zone: String,
    pub outcome: Outcome,
    /// Kalem (varsa).
    pub item: Option<PlanItem>,
    /// "neden?" satırı (`ZoneReport.details`'ten).
    pub why: String,
}

/// Deneme sonucu.
#[derive(Debug, Clone, Default)]
pub struct LiveResult {
    pub rows: Vec<LiveRow>,
    pub zones: usize,
    pub matched: usize,
    pub create: usize,
    pub update: usize,
    pub delete: usize,
    pub conflict: usize,
    pub items: Vec<PlanItem>,
    /// Kapalı kural geçici olarak açıldı.
    pub temp_enabled: bool,
}

impl LiveResult {
    /// `+ 4 eklenecek · ~ 1 güncellenecek · ! 0 çakışma`
    pub fn counts_text(&self) -> String {
        let mut v = vec![];
        if self.create > 0 {
            v.push(format!("+ {} eklenecek", self.create));
        }
        if self.update > 0 {
            v.push(format!("~ {} güncellenecek", self.update));
        }
        if self.delete > 0 {
            v.push(format!("- {} SİLİNECEK", self.delete));
        }
        if self.conflict > 0 {
            v.push(format!("! {} çakışma", self.conflict));
        }
        if v.is_empty() {
            "değişiklik yok".into()
        } else {
            v.join(" · ")
        }
    }
}

/// Kapsam dışı satırlar bu sayıdan fazlaysa tek özet satırına toplanır.
const OUT_OF_SCOPE_ROWS: usize = 5;

/// Canlı deneme. `rule`: None = tüm kurallar; Some(i) = yalnız bu kural.
/// `only`: yalnızca bu alan adları (None = hepsi).
pub fn run(
    job: &Job,
    rule: Option<usize>,
    cache: &RecordCache,
    only: Option<&BTreeSet<String>>,
) -> LiveResult {
    let mut job = job.clone();
    let mut res = LiveResult::default();
    // Kural yoksa denenecek bir şey yok (motor "kuralsız iş = her alan adı" sayar; burada
    // "eşleşti" göstermek yanıltıcı olur).
    if job.rules.is_empty() {
        return res;
    }
    let mut out_rows: Vec<LiveRow> = vec![];
    if let Some(i) = rule {
        if let Some(r) = job.rules.get_mut(i) {
            if !r.enabled {
                r.enabled = true;
                res.temp_enabled = true;
            }
        }
    }
    let mut zones: Vec<(&Zone, &Result<Vec<DnsRecord>, String>)> =
        cache.zones.iter().map(|(z, r)| (z, r)).collect();
    zones.sort_by_key(|(z, _)| (normalize_name(&z.name), z.id.clone()));
    for (z, recs) in zones {
        if only.is_some_and(|o| !o.contains(&z.name)) {
            continue;
        }
        // build_plan ile aynı: işin kapsamında olmayan alan adı taranmaz.
        if !job.in_scope(&z.name, &z.status) {
            if let Some(i) = rule {
                if job.rules.get(i).is_some() {
                    out_rows.push(LiveRow {
                        zone: z.name.clone(),
                        outcome: Outcome::OutOfScope,
                        item: None,
                        why: String::new(),
                    });
                }
            }
            continue;
        }
        let recs = match recs {
            Ok(r) => r,
            Err(e) => {
                res.rows.push(LiveRow {
                    zone: z.name.clone(),
                    outcome: Outcome::Error(e.clone()),
                    item: None,
                    why: e.clone(),
                });
                continue;
            }
        };
        let (rep, items) = plan_zone(&job, z, recs);
        res.zones += 1;
        let items: Vec<PlanItem> = items
            .into_iter()
            .filter(|it| {
                rule.is_none()
                    || it.rule_index == rule
                    || (it.rule_index.is_none() && rule == Some(0))
            })
            .collect();
        // Kural sonucu: motorun yapısal kural raporundan (metin aranmaz).
        let (outcome, why) = match rule {
            Some(i) => match rep.rules.get(i) {
                Some(rr) => match rr.matched {
                    Some(true) => (Outcome::Yes, rule_why_tr(&job, rr)),
                    Some(false) => (Outcome::No, rule_why_tr(&job, rr)),
                    None => (Outcome::OutOfScope, String::new()),
                },
                None => (Outcome::No, String::new()),
            },
            None => {
                let why = if job.rules.len() == 1 {
                    rep.rules
                        .first()
                        .map(|rr| rule_why_tr(&job, rr))
                        .unwrap_or_default()
                } else {
                    rep.rules
                        .iter()
                        .filter_map(|rr| {
                            let r = job.rules.get(rr.index)?;
                            Some(format!(
                                "{}: {}",
                                r.label(rr.index),
                                match rr.matched {
                                    Some(true) => "EVET",
                                    Some(false) => "HAYIR",
                                    None => "atlandı",
                                }
                            ))
                        })
                        .collect::<Vec<_>>()
                        .join(" · ")
                };
                (
                    if rep.matched {
                        Outcome::Yes
                    } else {
                        Outcome::No
                    },
                    why,
                )
            }
        };
        if outcome == Outcome::OutOfScope {
            out_rows.push(LiveRow {
                zone: z.name.clone(),
                outcome,
                item: None,
                why,
            });
            continue;
        }
        if outcome == Outcome::Yes {
            res.matched += 1;
        }
        let shown: Vec<&PlanItem> = items
            .iter()
            .filter(|it| it.kind != ItemKind::NoChange || rule.is_some())
            .collect();
        if shown.is_empty() {
            res.rows.push(LiveRow {
                zone: z.name.clone(),
                outcome,
                item: None,
                why,
            });
        } else {
            for it in shown {
                res.rows.push(LiveRow {
                    zone: z.name.clone(),
                    outcome: outcome.clone(),
                    item: Some((*it).clone()),
                    why: why.clone(),
                });
            }
        }
        for it in &items {
            match it.kind {
                ItemKind::Create => res.create += 1,
                ItemKind::Update => res.update += 1,
                ItemKind::Delete => res.delete += 1,
                ItemKind::Conflict => res.conflict += 1,
                _ => {}
            }
        }
        res.items.extend(items);
    }
    // Kapsamdaki sonuçlar üstte; kapsam dışı satırlar en sonda (çoksa tek özet satırı).
    if out_rows.len() > OUT_OF_SCOPE_ROWS {
        res.rows.push(LiveRow {
            zone: format!("+ {} alan adı", out_rows.len()),
            outcome: Outcome::OutOfScope,
            item: None,
            why: out_rows
                .iter()
                .map(|r| r.zone.as_str())
                .collect::<Vec<_>>()
                .join(", "),
        });
    } else {
        res.rows.extend(out_rows);
    }
    res
}
