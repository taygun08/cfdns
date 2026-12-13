//! Plan (dry-run) uretimi, uygulama ve rollback.
//!
//! Akis: `build_plan` -> (TUI/CLI'da inceleme, `selected` duzenleme) -> `apply_plan`.
//! `apply_plan` her degisikligi uygulamadan ONCE ve SONRA `Journal`a yazar.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use futures::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;

use crate::cf::{CfClient, CfError, RecordQuery};
use crate::job::{
    glob_literal, render_placeholders, resolve_name, same_type, Action, CondEval, CondJoin, Escape,
    Job, MatchExpr, MatchVars, NamePattern, OnDuplicates, OnMissing, PlaceholderVars, Rule,
};
use crate::journal::{load_run_changes, load_run_plan, ChangeEntry, Journal, Phase};
use crate::model::{
    normalize_content, normalize_name, quote_txt, quote_txt_literal, DnsRecord, RecordPayload, Zone,
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Create,
    Update,
    Delete,
    /// Zaten istenen durumda.
    NoChange,
    /// Bilerek atlandi (orn. on_missing=skip).
    Skip,
    /// Belirsizlik — insan karari gerekir (orn. birden fazla DMARC kaydi).
    Conflict,
    /// Zone taranirken hata.
    Error,
}

impl ItemKind {
    /// Uygulanabilir (API cagrisi gerektiren) tur mu?
    pub fn is_change(self) -> bool {
        matches!(self, ItemKind::Create | ItemKind::Update | ItemKind::Delete)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanItem {
    pub zone_id: String,
    pub zone_name: String,
    /// `job.rules` indeksi (Error/rollback kalemlerinde None). Eski plan/journal
    /// dosyalarinda alan yoktur: None -> kural 0 kabul edilir.
    #[serde(default)]
    pub rule_index: Option<usize>,
    /// Kural icindeki eylem indeksi (Error/zone-seviyesi kalemlerde None).
    pub action_index: Option<usize>,
    pub kind: ItemKind,
    /// Update/Delete icin hedef kayit id'si.
    pub record_id: Option<String>,
    /// Mevcut durum (Update/Delete/NoChange icin).
    pub before: Option<DnsRecord>,
    /// Hedef durum (Create/Update icin).
    pub after: Option<RecordPayload>,
    /// Insan-okur aciklama.
    pub note: String,
    /// Uygulanacak mi? Varsayilan: `kind.is_change()`.
    pub selected: bool,
    /// Eylemin bu ornek icin render edilmis `select`'i. Apply'daki Create on-kontrolu
    /// bunu kullanir; eski kayitlarda None ise run'in job.toml'una bakilir.
    #[serde(default)]
    pub select: Option<MatchExpr>,
    /// Upsert Create (ve "ikinci v=ETIKET" Conflict) kalemlerinde: hedef adda ayni tipte olup
    /// `select`'e UYMAYAN mevcut kayitlarin normalize icerikleri. Onizleme "(yok)" yazip
    /// kullaniciyi yaniltmasin diye gosterilir. Eski plan dosyalarinda yoktur (bos).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unmatched: Vec<String>,
}

/// Kosul degerlendirme sonucu — eslesmeyen zone'lar da raporlanir.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZoneReport {
    pub zone: Zone,
    /// En az bir kural saglandi (kural yoksa true).
    pub matched: bool,
    /// Tek adsiz kurallik islerde kosul basina aciklama (orn. "MX @ any exact
    /// \"mail.example.net\": EVET [mail.example.net]"); aksi halde kural basina
    /// (orn. "Kural 2 'A tasima': EVET — A @ any exact \"1.2.3.4\": EVET [1.2.3.4]").
    pub details: Vec<String>,
    pub error: Option<String>,
    /// Kural bazli yapisal sonuc (TUI bunu kullanir; metin aramaz). Eski plan
    /// dosyalarinda yoktur (bos).
    #[serde(default)]
    pub rules: Vec<RuleReport>,
}

/// Tek kuralin tek zone'daki sonucu.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuleReport {
    /// 0 tabanli kural sirasi.
    pub index: usize,
    /// `Some(true)` saglandi, `Some(false)` saglanmadi, `None` atlandi (kapali / kapsam disi).
    pub matched: Option<bool>,
    /// Atlanma nedeni ("kapalı" / "kapsam dışı").
    #[serde(default)]
    pub skipped: Option<String>,
    /// Kosul basina sonuc (kural sirasinda).
    #[serde(default)]
    pub conditions: Vec<CondReport>,
}

/// Tek kosulun sonucu.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CondReport {
    pub ok: bool,
    /// Bulunan kayitlar ("@=1.2.3.4, www=5.6.7.8" ya da "kayıt yok").
    pub found: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub job_name: String,
    pub profile: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub zones: Vec<ZoneReport>,
    pub items: Vec<PlanItem>,
}

impl Plan {
    pub fn selected_changes(&self) -> impl Iterator<Item = (usize, &PlanItem)> {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.selected && i.kind.is_change())
    }

    /// (create, update, delete, nochange, skip, conflict, error) sayilari.
    pub fn counts(&self) -> PlanCounts {
        let mut c = PlanCounts::default();
        for i in &self.items {
            match i.kind {
                ItemKind::Create => c.create += 1,
                ItemKind::Update => c.update += 1,
                ItemKind::Delete => c.delete += 1,
                ItemKind::NoChange => c.no_change += 1,
                ItemKind::Skip => c.skip += 1,
                ItemKind::Conflict => c.conflict += 1,
                ItemKind::Error => c.error += 1,
            }
        }
        c.zones_total = self.zones.len();
        c.zones_matched = self.zones.iter().filter(|z| z.matched).count();
        c
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlanCounts {
    pub zones_total: usize,
    pub zones_matched: usize,
    pub create: usize,
    pub update: usize,
    pub delete: usize,
    pub no_change: usize,
    pub skip: usize,
    pub conflict: usize,
    pub error: usize,
}

/// TUI ilerleme olaylari.
#[derive(Debug, Clone)]
pub enum Progress {
    ZonesListed {
        total: usize,
    },
    ZoneScanned {
        zone: String,
        done: usize,
        total: usize,
        matched: bool,
    },
    ApplyStarted {
        total: usize,
    },
    ItemApplied {
        index: usize,
        done: usize,
        total: usize,
        ok: bool,
        message: String,
    },
    Message(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemResult {
    /// `plan.items` indeksi.
    pub index: usize,
    pub ok: bool,
    pub message: String,
    /// API'nin dondurdugu son hal (Create/Update).
    pub result: Option<DnsRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyReport {
    pub run_id: String,
    pub results: Vec<ItemResult>,
    pub ok: usize,
    pub failed: usize,
}

/// Zone'lari listeler, kurallarin kapsamlarinin birlesimiyle suzer (`Job::in_scope`),
/// her zone'un kayitlarini BIR KEZ okur, kurallari degerlendirir ve plan kalemleri uretir.
/// Hicbir yazma islemi yapmaz.
/// Zone basina kayit okuma `concurrency` ile paralellestirilir.
pub async fn build_plan(
    client: &CfClient,
    job: &Job,
    profile: &str,
    concurrency: usize,
    progress: Option<UnboundedSender<Progress>>,
) -> anyhow::Result<Plan> {
    let all = client
        .list_zones(job.account_id.as_deref())
        .await
        .map_err(|e| anyhow::anyhow!("zone listesi alinamadi: {e}"))?;
    let mut zones: Vec<Zone> = all
        .into_iter()
        .filter(|z| job.in_scope(&z.name, &z.status))
        .collect();
    zones.sort_by_key(zone_key);
    let total = zones.len();
    send(progress.as_ref(), Progress::ZonesListed { total });

    let mut scanned = futures::stream::iter(zones.into_iter().map(|zone| async move {
        let res = client
            .list_dns_records(&zone.id, &RecordQuery::default())
            .await;
        (zone, res)
    }))
    .buffer_unordered(concurrency.max(1));

    let mut per_zone: Vec<(ZoneReport, Vec<PlanItem>)> = Vec::with_capacity(total);
    let mut done = 0;
    while let Some((zone, res)) = scanned.next().await {
        done += 1;
        let (report, items) = match res {
            Ok(records) => plan_zone(job, &zone, &records),
            Err(e) => zone_error(&zone, format!("DNS kayitlari okunamadi: {e}")),
        };
        send(
            progress.as_ref(),
            Progress::ZoneScanned {
                zone: zone.name.clone(),
                done,
                total,
                matched: report.matched,
            },
        );
        per_zone.push((report, items));
    }
    drop(scanned);

    // Deterministik cikti: zone adina gore sirala (kalemler zone icinde aksiyon sirasinda).
    per_zone.sort_by_key(|(r, _)| zone_key(&r.zone));
    let mut zones_out = Vec::with_capacity(per_zone.len());
    let mut items = Vec::new();
    for (r, i) in per_zone {
        zones_out.push(r);
        items.extend(i);
    }
    Ok(Plan {
        job_name: job.name.clone(),
        profile: profile.to_string(),
        created_at: chrono::Utc::now(),
        zones: zones_out,
        items,
    })
}

fn zone_key(z: &Zone) -> (String, String) {
    (normalize_name(&z.name), z.id.clone())
}

fn send(progress: Option<&UnboundedSender<Progress>>, ev: Progress) {
    if let Some(tx) = progress {
        let _ = tx.send(ev);
    }
}

/// Zone okunamadiginda: rapor + tek Error kalemi.
fn zone_error(zone: &Zone, msg: String) -> (ZoneReport, Vec<PlanItem>) {
    let report = ZoneReport {
        zone: zone.clone(),
        matched: false,
        details: vec![],
        error: Some(msg.clone()),
        rules: vec![],
    };
    let item = PlanItem {
        zone_id: zone.id.clone(),
        zone_name: zone.name.clone(),
        rule_index: None,
        action_index: None,
        kind: ItemKind::Error,
        record_id: None,
        before: None,
        after: None,
        note: msg,
        selected: false,
        select: None,
        unmatched: vec![],
    };
    (report, vec![item])
}

/// Saf fonksiyon: tek zone icin kurallarin degerlendirilmesi (test edilebilirlik icin).
/// `records`: zone'un TUM DNS kayitlari.
///
/// - Kurallar sirayla, hepsi AYNI ilk duruma (`records`) gore degerlendirilir: bir kuralin
///   planladigi degisiklik sonraki kuralin kosulunu etkilemez.
/// - Kapali (`enabled=false`) ya da kapsami (`rule.zones`, yoksa `job.zones`) uymayan kural atlanir.
/// - Kosullar `match` ile VE/VEYA birlesir; kosulsuz kural her zone'da saglanir.
/// - `for_each = k` olan eylem k. kosulun eslestirdigi her kayit icin ayri orneklenir
///   (ayni sonuca render edilen ornekler tekillestirilir).
/// - Iki eylem (ayni ya da farkli kuraldan) ayni kaydi hedeflerse ikincisi Conflict olur.
///
/// Rapor: `matched` = en az bir kural saglandi (kural yoksa true). `details`: tek adsiz
/// kurallik islerde kosul basina satir (eski bicim), aksi halde kural basina satir.
pub fn plan_zone(job: &Job, zone: &Zone, records: &[DnsRecord]) -> (ZoneReport, Vec<PlanItem>) {
    let labelled = job.labels_rules();
    let mut p = ZonePlanner {
        zone,
        records,
        labelled,
        items: Vec::new(),
        claimed: HashMap::new(),
        created: HashMap::new(),
        creates: Vec::new(),
        projected: HashMap::new(),
        cur: (0, 0, 0),
        prefix: String::new(),
        cur_select: None,
    };
    let mut details = Vec::new();
    let mut rule_reports = Vec::with_capacity(job.rules.len());
    let mut matched = job.rules.is_empty();
    for (ri, rule) in job.rules.iter().enumerate() {
        let label = rule.label(ri);
        if !rule.enabled {
            if labelled {
                details.push(format!("{label}: KAPALI (atlandı)"));
            }
            rule_reports.push(RuleReport {
                index: ri,
                matched: None,
                skipped: Some("kapalı".into()),
                conditions: vec![],
            });
            continue;
        }
        if !rule.scope(job).matches(&zone.name, &zone.status) {
            if labelled {
                details.push(format!("{label}: kapsam dışı (atlandı)"));
            }
            rule_reports.push(RuleReport {
                index: ri,
                matched: None,
                skipped: Some("kapsam dışı".into()),
                conditions: vec![],
            });
            continue;
        }
        let evals: Vec<CondEval> = rule
            .conditions
            .iter()
            .map(|c| c.evaluate_detail(&zone.name, records))
            .collect();
        let ok = evals.is_empty()
            || match rule.join {
                CondJoin::All => evals.iter().all(|e| e.ok),
                CondJoin::Any => evals.iter().any(|e| e.ok),
            };
        rule_reports.push(RuleReport {
            index: ri,
            matched: Some(ok),
            skipped: None,
            conditions: evals
                .iter()
                .map(|e| CondReport {
                    ok: e.ok,
                    found: e.listed.clone(),
                })
                .collect(),
        });
        if labelled {
            let body = if evals.is_empty() {
                "koşul yok (her alan adı)".to_string()
            } else {
                let sep = match rule.join {
                    CondJoin::All => " VE ",
                    CondJoin::Any => " VEYA ",
                };
                evals
                    .iter()
                    .map(|e| e.desc.as_str())
                    .collect::<Vec<_>>()
                    .join(sep)
            };
            let res = if ok { "EVET" } else { "HAYIR" };
            details.push(format!("{label}: {res} — {body}"));
        } else {
            details.extend(evals.iter().map(|e| e.desc.clone()));
        }
        if ok {
            matched = true;
            p.prefix = if labelled {
                format!("{label} — ")
            } else {
                String::new()
            };
            p.rule(ri, rule, &evals);
        }
    }
    let report = ZoneReport {
        zone: zone.clone(),
        matched,
        details,
        error: None,
        rules: rule_reports,
    };
    (report, p.items)
}

/// Upsert/Replace'te action'da acikca verilen ozellikler.
#[derive(Default)]
struct Overrides {
    ttl: Option<u32>,
    proxied: Option<bool>,
    priority: Option<u16>,
    comment: Option<String>,
}

/// Plan kaleminin kaynagi: (kural, eylem, for_each ornegi).
type Origin = (usize, usize, usize);

struct ZonePlanner<'a> {
    zone: &'a Zone,
    records: &'a [DnsRecord],
    /// Notlarda kural etiketi / kural numarasi kullanilsin mi?
    labelled: bool,
    items: Vec<PlanItem>,
    /// kayit id -> (onu hedefleyen kaynak, tur)
    claimed: HashMap<String, (Origin, ItemKind)>,
    /// (tip, isim, normalize icerik) -> olusturan kaynak
    created: HashMap<(String, String, String), Origin>,
    /// Planlanan Create'ler: (kaynak, tip, fqdn, ham icerik) — ayni yere (select'e uyan)
    /// ikinci bir Create'i yakalamak icin.
    creates: Vec<(Origin, String, String, String)>,
    /// Bu planda degisecek mevcut kayitlarin plan sonundaki normalize icerigi
    /// (kayit id -> Some(yeni icerik) Update, None Delete). "Ikinci v=ETIKET" emniyeti
    /// mevcut icerige degil, planlanan son duruma bakar.
    projected: HashMap<String, Option<String>>,
    /// Su an planlanan eylem ornegi.
    cur: Origin,
    /// Not oneki (orn. "Kural 2 'A tasima' — ").
    prefix: String,
    /// Su anki eylemin render edilmis select'i (PlanItem.select).
    cur_select: Option<MatchExpr>,
}

/// Eylemin bir ornek icin render edilmis alanlari (tekillestirme anahtari).
#[derive(Debug)]
struct Rendered {
    name: Option<String>,
    content: Option<String>,
    select: MatchExpr,
}

/// Render edilmis isimde `{match.sub}`'in apex degeri ("@") bilesik isimde kaldiysa
/// apex'e indirger: `_meta.@` -> `_meta`, `@.` -> `@`.
fn fix_apex(n: String) -> String {
    let t = n.trim();
    if t == "@" {
        return n;
    }
    if let Some(x) = t.strip_suffix(".@") {
        return x.to_string();
    }
    n
}

fn render_action(action: &Action, vars: &PlaceholderVars) -> Rendered {
    let r = |s: &str, e: Escape| fix_apex(render_placeholders(s, vars, e));
    // for_each'li replace/delete'te isim verilmezse eylem eslesen kaydin adiyla sinirlanir
    // (zone geneline yayilmaz).
    let default_name = || {
        vars.matched
            .as_ref()
            .map(|_| r("{match.name}.", Escape::Glob))
    };
    match action {
        Action::Upsert {
            name,
            content,
            select,
            ..
        } => Rendered {
            name: Some(r(name, Escape::None)),
            content: Some(render_placeholders(content, vars, Escape::None)),
            select: select
                .as_ref()
                .unwrap_or(&crate::job::ANY_MATCH)
                .rendered(vars),
        },
        Action::Replace {
            name,
            content,
            select,
            ..
        } => Rendered {
            name: name
                .as_deref()
                .map(|n| r(n, Escape::Glob))
                .or_else(default_name),
            content: Some(render_placeholders(content, vars, Escape::None)),
            select: select.rendered(vars),
        },
        Action::Delete { name, select, .. } => Rendered {
            name: name
                .as_deref()
                .map(|n| r(n, Escape::Glob))
                .or_else(default_name),
            content: None,
            select: select.rendered(vars),
        },
    }
}

impl<'a> ZonePlanner<'a> {
    /// Tek kuralin eylemleri (kosullar saglanmis).
    fn rule(&mut self, ri: usize, rule: &Rule, evals: &[CondEval<'a>]) {
        for (ai, action) in rule.actions.iter().enumerate() {
            match action.for_each() {
                None => {
                    self.cur = (ri, ai, 0);
                    self.action(action, &PlaceholderVars::zone(&self.zone.name));
                }
                Some(k) => {
                    let ev = evals.get(k.wrapping_sub(1));
                    if ev.is_some_and(|e| !e.ok) {
                        // VEYA'li kuralda saglanmayan kosulun kismi eslesmeleri kullanilmaz.
                        self.cur = (ri, ai, 0);
                        self.cur_select = Some(action.select().clone());
                        self.push(
                            ItemKind::Skip,
                            None,
                            None,
                            format!(
                                "for_each: kosul {k} saglanmadi; {} uygulanmadi",
                                action.kind_name()
                            ),
                        );
                        continue;
                    }
                    let hits: Vec<&DnsRecord> = ev.map(|e| e.hits.clone()).unwrap_or_default();
                    let mut seen: HashSet<String> = HashSet::new();
                    let mut inst = 0;
                    for r in hits {
                        let vars = PlaceholderVars {
                            matched: Some(MatchVars::from_record(r, &self.zone.name)),
                            ..PlaceholderVars::zone(&self.zone.name)
                        };
                        let key = format!("{:?}", render_action(action, &vars));
                        if !seen.insert(key) {
                            continue; // ayni sonuca render edilen ornek: tekillestir
                        }
                        self.cur = (ri, ai, inst);
                        inst += 1;
                        self.action(action, &vars);
                    }
                    if inst == 0 {
                        self.cur = (ri, ai, 0);
                        self.cur_select = Some(action.select().clone());
                        self.push(
                            ItemKind::Skip,
                            None,
                            None,
                            format!(
                                "for_each: kosul {k} icin eslesen kayit yok; {} uygulanmadi",
                                action.kind_name()
                            ),
                        );
                    }
                }
            }
        }
    }

    fn action(&mut self, action: &Action, vars: &PlaceholderVars) {
        let rd = render_action(action, vars);
        self.cur_select = Some(rd.select.clone());
        match action {
            Action::Upsert { .. } => self.upsert(action, rd),
            Action::Replace { .. } => self.replace(action, rd, vars),
            Action::Delete { .. } => self.delete(action, rd),
        }
    }

    /// (tip, opsiyonel isim deseni) altindaki kayitlar (girdi sirasinda).
    fn records_at(&self, t: &str, pattern: Option<&NamePattern>) -> Vec<&'a DnsRecord> {
        let zone = &self.zone.name;
        self.records
            .iter()
            .filter(|r| same_type(&r.record_type, t))
            .filter(|r| pattern.is_none_or(|p| p.matches(&r.name, zone)))
            .collect()
    }

    /// Onceki kaynagin insan-okur tanimi (cakisma notlari).
    fn origin_desc(&self, prev: Origin) -> String {
        if prev.0 == self.cur.0 && prev.1 == self.cur.1 {
            "ayni eylemin baska bir eslesmesi".into()
        } else if !self.labelled {
            format!("#{} numarali aksiyon", prev.1 + 1)
        } else {
            format!("Kural {} eylem #{}", prev.0 + 1, prev.1 + 1)
        }
    }

    /// Kalem ekler; ayni kaydi/ayni olusturmayi onceki bir eylem (ornegi) hedeflemisse Conflict yapar.
    fn push(
        &mut self,
        mut kind: ItemKind,
        before: Option<&DnsRecord>,
        after: Option<RecordPayload>,
        note: String,
    ) {
        let cur = self.cur;
        let mut note = format!("{}{note}", self.prefix);
        // Emniyet: Update kaydi yeni bir `v=ETIKET`'e ceviriyorsa ve adda (plan sonunda) ayni
        // etiketli baska kayit kalacaksa (mevcut, baska eylemin Create'i ya da Update'i) Conflict.
        if kind == ItemKind::Update {
            if let (Some(b), Some(a)) = (before, &after) {
                if let Some(msg) = self.update_tag_clash(b, a) {
                    kind = ItemKind::Conflict;
                    note = format!("{note} — {msg}");
                }
            }
        }
        if let Some(b) = before {
            match self.claimed.get(&b.id) {
                Some(&(prev, prev_kind))
                    if prev != cur
                        && !(prev_kind == ItemKind::NoChange && kind == ItemKind::NoChange) =>
                {
                    kind = ItemKind::Conflict;
                    note = format!(
                        "{note} — kayit {} tarafindan zaten hedeflendi; cift degisiklik onlendi",
                        self.origin_desc(prev)
                    );
                }
                Some(_) => {}
                None => {
                    self.claimed.insert(b.id.clone(), (cur, kind));
                    match (kind, &after) {
                        (ItemKind::Update, Some(a)) => {
                            self.projected.insert(
                                b.id.clone(),
                                Some(normalize_content(&a.record_type, &a.content)),
                            );
                        }
                        (ItemKind::Delete, _) => {
                            self.projected.insert(b.id.clone(), None);
                        }
                        _ => {}
                    }
                }
            }
        }
        if kind == ItemKind::Create {
            if let Some(a) = &after {
                let key = (
                    a.record_type.to_ascii_uppercase(),
                    normalize_name(&a.name),
                    normalize_content(&a.record_type, &a.content),
                );
                match self.created.get(&key) {
                    Some(&prev) if prev != cur => {
                        kind = ItemKind::Conflict;
                        note = format!(
                            "{note} — ayni kayit {} tarafindan zaten olusturuluyor; cift olusturma onlendi",
                            self.origin_desc(prev)
                        );
                    }
                    Some(_) => {}
                    None => {
                        self.created.insert(key, cur);
                    }
                }
            }
        }
        self.items.push(PlanItem {
            zone_id: self.zone.id.clone(),
            zone_name: self.zone.name.clone(),
            rule_index: Some(cur.0),
            action_index: Some(cur.1),
            kind,
            record_id: before.map(|b| b.id.clone()),
            before: before.cloned(),
            after,
            note,
            selected: kind.is_change(),
            select: self.cur_select.clone(),
            unmatched: vec![],
        });
    }

    /// Son eklenen kaleme "ayni adda select'e uymayan kayitlar" listesini yazar.
    fn set_unmatched(&mut self, unmatched: Vec<String>) {
        if let Some(last) = self.items.last_mut() {
            last.unmatched = unmatched;
        }
    }

    /// Tek mevcut kayit icin: hedefle ayniysa NoChange, degilse Update.
    fn update_or_keep(&mut self, t: &str, before: &DnsRecord, content: &str, ov: &Overrides) {
        let label = record_label(t, &normalize_name(&before.name));
        let old = normalize_content(t, &before.content);
        let new = normalize_content(t, content);
        let diffs = meta_diffs(before, ov);
        if old == new && diffs.is_empty() {
            self.push(
                ItemKind::NoChange,
                Some(before),
                None,
                format!("{label} zaten istenen durumda: {old}"),
            );
            return;
        }
        let mut p = RecordPayload::from_record(before);
        p.content = content.to_string();
        if let Some(x) = ov.ttl {
            p.ttl = x;
        }
        if ov.proxied.is_some() {
            p.proxied = ov.proxied;
        }
        if ov.priority.is_some() {
            p.priority = ov.priority;
        }
        if ov.comment.is_some() {
            p.comment = ov.comment.clone();
        }
        let mut note = if old != new {
            format!("{label} guncellenecek: {old} -> {new}")
        } else {
            format!("{label} guncellenecek")
        };
        if !diffs.is_empty() {
            note.push_str(&format!(" ({})", diffs.join(", ")));
        }
        self.push(ItemKind::Update, Some(before), Some(p), note);
    }

    /// (tip, ad) altinda plan SONUNDA `tag` (kucuk harf `v=dmarc1`) etiketini tasiyacak kayitlar:
    /// bu planda silinmeyen mevcut kayitlar (planlanan yeni icerikleriyle; `except` haric) ve
    /// planlanan Create'ler.
    fn tag_holders(&self, t: &str, fqdn: &str, tag: &str, except: Option<&str>) -> Vec<TagHolder> {
        let exact = NamePattern::Exact(fqdn.to_string());
        let mut v = Vec::new();
        for r in self.records_at(t, Some(&exact)) {
            if except == Some(r.id.as_str()) {
                continue;
            }
            let (content, by) = match self.projected.get(&r.id) {
                Some(None) => continue,
                Some(Some(c)) => (c.clone(), self.claimed.get(&r.id).map(|(o, _)| *o)),
                None => (normalize_content(t, &r.content), None),
            };
            if txt_version_tag(&content).as_deref() == Some(tag) {
                v.push(TagHolder {
                    id: Some(r.id.clone()),
                    content,
                    by,
                });
            }
        }
        for (o, ct, cf, cc) in &self.creates {
            let content = normalize_content(ct, cc);
            if ct == t && cf == fqdn && txt_version_tag(&content).as_deref() == Some(tag) {
                v.push(TagHolder {
                    id: None,
                    content,
                    by: Some(*o),
                });
            }
        }
        v
    }

    /// Update bir TXT/SPF kaydini yeni bir `v=ETIKET`'e ceviriyorsa ve adda (plan sonunda) ayni
    /// etiketli baska bir kayit kalacaksa cakisma notu (ikinci v=DMARC1 / v=spf1 olusmasin).
    fn update_tag_clash(&self, before: &DnsRecord, after: &RecordPayload) -> Option<String> {
        let t = before.record_type.trim().to_ascii_uppercase();
        if t != "TXT" && t != "SPF" {
            return None;
        }
        let new = normalize_content(&t, &after.content);
        let tag = txt_version_tag(&new)?;
        if txt_version_tag(&normalize_content(&t, &before.content)).as_deref() == Some(&tag) {
            return None; // etiket zaten vardi: yeni bir kopya uretmez
        }
        let fqdn = normalize_name(&before.name);
        let h = self
            .tag_holders(&t, &fqdn, &tag, Some(&before.id))
            .into_iter()
            .next()?;
        let shown = crate::job::txt_tag(&new).unwrap_or(tag);
        let who = match h.by {
            Some(o) if h.id.is_none() => {
                format!("{} bu adda {shown} kaydi olusturuyor", self.origin_desc(o))
            }
            Some(o) => format!(
                "{} bu adda baska bir kaydi {shown}'e ceviriyor",
                self.origin_desc(o)
            ),
            None => format!("bu adda zaten bir {shown} kaydi var"),
        };
        Some(format!(
            "{who} ({}); bu degisiklikle ikinci {shown} kaydi olusurdu ({}); dokunulmadi",
            short_content(&h.content, 60),
            tag_invalid_text(&shown)
        ))
    }
}

/// "ikinci v=ETIKET" notlarinda: `DMARC'i gecersiz kilar`.
fn tag_invalid_text(shown: &str) -> String {
    match tag_protocol(shown) {
        Some(p) => format!("{p}'i gecersiz kilar"),
        None => "ikisini de gecersiz kilar".into(),
    }
}

/// Bir adda (plan sonunda) ayni `v=ETIKET`'i tasiyacak kayit.
struct TagHolder {
    /// Mevcut kayit id'si (planlanan Create'te None).
    id: Option<String>,
    /// Plan sonundaki normalize icerik.
    content: String,
    /// Bu planda olusturuluyor/degistiriliyorsa kaynagi.
    by: Option<Origin>,
}

/// Upsert'in mevcut kayitta degistirecegi ozellikler (icerik disi).
fn meta_diffs(before: &DnsRecord, ov: &Overrides) -> Vec<String> {
    let mut diffs: Vec<String> = Vec::new();
    if let Some(x) = ov.ttl.filter(|x| *x != before.ttl) {
        diffs.push(format!("ttl {} -> {x}", before.ttl));
    }
    if let Some(x) = ov.proxied.filter(|x| Some(*x) != before.proxied) {
        diffs.push(format!(
            "proxied {} -> {x}",
            before.proxied.unwrap_or(false)
        ));
    }
    if let Some(x) = ov.priority.filter(|x| Some(*x) != before.priority) {
        let old_p = before
            .priority
            .map(|p| p.to_string())
            .unwrap_or_else(|| "-".into());
        diffs.push(format!("priority {old_p} -> {x}"));
    }
    if let Some(c) = ov
        .comment
        .as_ref()
        .filter(|c| Some(*c) != before.comment.as_ref())
    {
        diffs.push(format!("yorum -> \"{c}\""));
    }
    diffs
}

impl ZonePlanner<'_> {
    fn upsert(&mut self, action: &Action, rd: Rendered) {
        let Action::Upsert {
            record_type,
            content: template,
            on_missing,
            on_duplicates,
            ttl,
            proxied,
            priority,
            comment,
            ..
        } = action
        else {
            return;
        };
        let t = record_type.trim().to_ascii_uppercase();
        // Upsert ismi somuttur: desen olarak YORUMLANMAZ (kacisli "[*]" literal "*" olur).
        let raw_name = rd.name.as_deref().unwrap_or("@");
        let lit = glob_literal(raw_name).unwrap_or_else(|| raw_name.to_string());
        let fqdn = resolve_name(&lit, &self.zone.name);
        let zone_n = normalize_name(&self.zone.name);
        let rendered = rd.content.as_deref().unwrap_or("");
        let content = write_rendered(&t, template, rendered);
        let target = normalize_content(&t, &content);
        let label = record_label(&t, &fqdn);
        let select = rd.select;
        if lit.trim() != "@" && fqdn.split('.').any(|l| l == "@") {
            self.push(
                ItemKind::Conflict,
                None,
                None,
                format!("{t} {lit}: isim gecersiz ('@' yalniz basina kullanilabilir); dokunulmadi"),
            );
            return;
        }
        if fqdn != zone_n && !fqdn.ends_with(&format!(".{zone_n}")) {
            self.push(
                ItemKind::Conflict,
                None,
                None,
                format!("{label}: isim alan adi ({zone_n}) disinda; dokunulmadi"),
            );
            return;
        }
        let exact = NamePattern::Exact(fqdn.clone());
        let owned: Vec<&DnsRecord> = self
            .records_at(&t, Some(&exact))
            .into_iter()
            .filter(|r| select.matches(&t, &r.content))
            .collect();
        let ov = Overrides {
            ttl: *ttl,
            proxied: *proxied,
            priority: *priority,
            comment: comment.clone(),
        };

        let owned_ids: HashSet<String> = owned.iter().map(|r| r.id.clone()).collect();
        let start = self.items.len();
        match owned.len() {
            0 => match on_missing {
                OnMissing::Create => {
                    // Ayni ad+tipte select'e UYMAYAN mevcut kayitlar (onizlemede "(yok)" yaniltmasin).
                    // Bu planda silinecek kayitlar listelenmez (yeni kayit onlarin yanina eklenmez).
                    let unmatched: Vec<String> = self
                        .records_at(&t, Some(&exact))
                        .into_iter()
                        .filter(|r| !select.matches(&t, &r.content))
                        .filter(|r| !matches!(self.projected.get(&r.id), Some(None)))
                        .map(|r| normalize_content(&t, &r.content))
                        .collect();
                    let p = RecordPayload {
                        record_type: t.clone(),
                        name: fqdn.clone(),
                        content: content.clone(),
                        ttl: ttl.unwrap_or(1),
                        proxied: *proxied,
                        priority: if t == "MX" {
                            priority.or(Some(10))
                        } else {
                            *priority
                        },
                        comment: comment.clone(),
                    };
                    // Ayni tam adda CNAME varsa (orn. devredilmis DMARC: `_dmarc CNAME
                    // x.dmarc.saglayici.net`) baska tipte kayit eklenemez (DNS/Cloudflare reddeder):
                    // plan "1 ekleme" diye yaniltmasin. Bu planda (onceki eylemce) silinecek CNAME
                    // engel sayilmaz: ayni addaki silmeler eklemelerden once uygulanir (CNAME -> A
                    // gecisi); silme basarisiz olursa Cloudflare eklemeyi zaten reddeder.
                    if t != "CNAME" {
                        let cname = self
                            .records_at("CNAME", Some(&exact))
                            .into_iter()
                            .find(|r| !matches!(self.projected.get(&r.id), Some(None)));
                        if let Some(c) = cname {
                            let to = short_content(&normalize_content("CNAME", &c.content), 60);
                            self.push(
                                ItemKind::Conflict,
                                None,
                                Some(p),
                                format!(
                                    "{label} olusturulamaz: {fqdn} adinda CNAME var (-> {to}; devredilmis kayit olabilir); \
                                     ayni adda CNAME ile baska kayit bulunamaz; dokunulmadi"
                                ),
                            );
                            self.set_unmatched(unmatched);
                            return;
                        }
                    }
                    // Emniyet: yeni icerik `v=ETIKET` ile basliyor ve adda (plan sonunda) ayni
                    // etiketli bir kayit kalacaksa (select'e uymayan mevcut kayit, baska eylemin
                    // Update'i ya da Create'i) ikinci bir v=DMARC1 / v=spf1 kaydi OLUSTURULMAZ:
                    // Conflict. Bu planda silinecek kayitlar sayilmaz; silme secilmez ya da
                    // basarisiz olursa apply on kontrolu Create'i durdurur. Her zaman acik.
                    let my_tag = (t == "TXT" || t == "SPF")
                        .then(|| txt_version_tag(&target))
                        .flatten();
                    if let Some(tag) = &my_tag {
                        let holders = self.tag_holders(&t, &fqdn, tag, None);
                        if let Some(h) = holders.first() {
                            let shown = crate::job::txt_tag(&target).unwrap_or_else(|| tag.clone());
                            let invalid = tag_invalid_text(&shown);
                            let old = short_content(&h.content, 60);
                            // Tek mevcut kayit, bu planda dokunulmuyor ve zaten istenen durumda:
                            // ekleme gerekmez (select'e uymasa da) -> NoChange.
                            let same = holders.len() == 1 && h.by.is_none() && h.content == target;
                            let rec =
                                h.id.as_ref()
                                    .and_then(|id| self.records.iter().find(|r| &r.id == id));
                            if let (true, Some(r)) = (same, rec) {
                                let diffs = meta_diffs(r, &ov);
                                if diffs.is_empty() {
                                    self.push(
                                        ItemKind::NoChange,
                                        Some(r),
                                        None,
                                        format!(
                                            "{label} zaten istenen durumda: {target} (mevcut kayit 'hangisi' secimine uymadi ama icerigi ayni; eklenmeyecek)"
                                        ),
                                    );
                                    return;
                                }
                            }
                            let note = match h.by {
                                Some(o) if h.id.is_none() => format!(
                                    "{label} olusturulacakti ({target}) — ayni yere {} zaten {shown} kaydi olusturuyor; cift olusturma onlendi",
                                    self.origin_desc(o)
                                ),
                                Some(o) => format!(
                                    "{label}: {} bu adda bir kaydi {shown}'e ceviriyor ({old}); bu degisiklikle ikinci {shown} kaydi olusurdu ({invalid}); dokunulmadi",
                                    self.origin_desc(o)
                                ),
                                None => {
                                    let same_note = if same {
                                        " Mevcut kaydin icerigi zaten istenen degerde; yalniz ttl/proxied/yorum farkli."
                                            .to_string()
                                    } else {
                                        String::new()
                                    };
                                    format!(
                                        "{label}: Bu adda zaten bir {shown} kaydi var ({old}) ama 'hangisi' secimine uymadi; \
                                         ikinci {shown} kaydi {invalid}. 'Hangisi'ni '{shown} ile baslayan' yapin.{same_note}"
                                    )
                                }
                            };
                            self.push(ItemKind::Conflict, None, Some(p), note);
                            self.set_unmatched(unmatched);
                            return;
                        }
                    }
                    // Ayni yere (select'e uyan) baska bir eylem zaten Create planladiysa ikincisi
                    // Conflict.
                    let cur = self.cur;
                    let prev = self
                        .creates
                        .iter()
                        .find(|(o, pt, pf, pc)| {
                            *o != cur && *pt == t && *pf == fqdn && select.matches(&t, pc)
                        })
                        .map(|(o, ..)| *o);
                    if let Some(prev) = prev {
                        let by = self.origin_desc(prev);
                        self.push(
                            ItemKind::Conflict,
                            None,
                            Some(p),
                            format!(
                                "{label} olusturulacakti ({target}) — ayni yere {by} zaten olusturuyor; cift olusturma onlendi"
                            ),
                        );
                        self.set_unmatched(unmatched);
                        return;
                    }
                    self.push(
                        ItemKind::Create,
                        None,
                        Some(p),
                        format!("{label} olusturulacak: {target}"),
                    );
                    self.set_unmatched(unmatched);
                    if self
                        .items
                        .last()
                        .is_some_and(|i| i.kind == ItemKind::Create)
                    {
                        self.creates
                            .push((cur, t.clone(), fqdn.clone(), content.clone()));
                    }
                }
                OnMissing::Skip => self.push(
                    ItemKind::Skip,
                    None,
                    None,
                    format!("{label} yok; on_missing=skip: atlandi"),
                ),
            },
            1 => self.update_or_keep(&t, owned[0], &content, &ov),
            n => match on_duplicates {
                OnDuplicates::Conflict => {
                    let list = owned
                        .iter()
                        .map(|r| normalize_content(&t, &r.content))
                        .collect::<Vec<_>>()
                        .join(" | ");
                    // Diger eylemler de bu kayitlara dokunmasin.
                    for r in &owned[1..] {
                        self.claimed
                            .entry(r.id.clone())
                            .or_insert((self.cur, ItemKind::Conflict));
                    }
                    // `_dmarc`'ta "fark etmez" ile DMARC olmayan TXT de eslesir: hepsi DMARC
                    // degilse "N DMARC kaydi" denmez.
                    let clabel = if owned.iter().all(|r| label_fits(&label, &t, &r.content)) {
                        label.clone()
                    } else {
                        format!("{t} {fqdn}")
                    };
                    self.push(
                        ItemKind::Conflict,
                        Some(owned[0]),
                        None,
                        format!("{clabel}: {n} eslesen kayit var [{list}]; on_duplicates=conflict: dokunulmadi"),
                    );
                }
                OnDuplicates::Collapse => {
                    // Kalacak kayit: once zaten istenen icerikteki, sonra hedefle ayni `v=ETIKET`'i
                    // tasiyan (orn. `_dmarc`'ta select=any iken bir DMARC kaydi), yoksa ilki.
                    // Etiketsiz bir kayit (`eski-not`) secilip v=DMARC1'e cevrilseydi adda henuz
                    // silinmemis DMARC kaydi yuzunden Update "ikinci DMARC" cakismasina duser,
                    // silmeler ise yine planlanir ve adda hic DMARC kalmazdi.
                    let my_tag = (t == "TXT" || t == "SPF")
                        .then(|| txt_version_tag(&target))
                        .flatten();
                    let keep = owned
                        .iter()
                        .position(|r| normalize_content(&t, &r.content) == target)
                        .or_else(|| {
                            let tag = my_tag.as_deref()?;
                            owned.iter().position(|r| {
                                txt_version_tag(&normalize_content(&t, &r.content)).as_deref()
                                    == Some(tag)
                            })
                        })
                        .unwrap_or(0);
                    self.update_or_keep(&t, owned[keep], &content, &ov);
                    for (i, r) in owned.iter().enumerate() {
                        if i != keep {
                            let old = normalize_content(&t, &r.content);
                            let dlabel = if label_fits(&label, &t, &r.content) {
                                label.clone()
                            } else {
                                format!("{t} {fqdn}")
                            };
                            self.push(
                                ItemKind::Delete,
                                Some(r),
                                None,
                                format!("{dlabel} silinecek (collapse, fazla kayit): {old}"),
                            );
                        }
                    }
                }
                OnDuplicates::UpdateAll => {
                    for r in owned {
                        self.update_or_keep(&t, r, &content, &ov);
                    }
                }
            },
        }
        self.warn_other_tag_holders(&t, &fqdn, &target, &owned_ids, start);
    }

    /// Upsert Update/NoChange kalemlerinde: adda `hangisi`ne uymayan ve plan sonunda ayni
    /// `v=ETIKET`'i tasiyacak baska kayit kaliyorsa (orn. ikinci bir v=DMARC1) bunu kaleme
    /// `unmatched` + not uyarisi olarak yazar: guncelleme uygulansa da adda iki DMARC kalir.
    fn warn_other_tag_holders(
        &mut self,
        t: &str,
        fqdn: &str,
        target: &str,
        owned: &HashSet<String>,
        start: usize,
    ) {
        if t != "TXT" && t != "SPF" {
            return;
        }
        let Some(tag) = txt_version_tag(target) else {
            return;
        };
        let rest: Vec<String> = self
            .tag_holders(t, fqdn, &tag, None)
            .into_iter()
            .filter(|h| h.id.as_ref().is_none_or(|id| !owned.contains(id)))
            .map(|h| h.content)
            .collect();
        if rest.is_empty() {
            return;
        }
        let shown = crate::job::txt_tag(target).unwrap_or(tag);
        let list = rest
            .iter()
            .map(|c| short_content(c, 60))
            .collect::<Vec<_>>()
            .join(" | ");
        let n = rest.len();
        for it in &mut self.items[start..] {
            if matches!(it.kind, ItemKind::Update | ItemKind::NoChange) {
                it.unmatched = rest.clone();
                it.note.push_str(&format!(
                    " — UYARI: bu adda 'hangisi' secimine uymayan {n} {shown} kaydi daha var ({list}); \
                     uygulansa da adda birden fazla {shown} kalir ({})",
                    tag_invalid_text(&shown)
                ));
            }
        }
    }

    /// Bos/yer tutuculu isim desenini not icin gosterir.
    fn where_desc(&self, name: Option<&str>) -> String {
        match name {
            None => "(tum zone)".into(),
            Some(n) => match NamePattern::parse(n, &self.zone.name) {
                NamePattern::Exact(f) => f,
                _ => n.trim().to_string(),
            },
        }
    }

    fn replace(&mut self, action: &Action, rd: Rendered, vars: &PlaceholderVars) {
        let Action::Replace {
            record_type,
            content: template,
            ttl,
            ..
        } = action
        else {
            return;
        };
        let t = record_type.trim().to_ascii_uppercase();
        let pattern = rd
            .name
            .as_deref()
            .map(|n| NamePattern::parse(n, &self.zone.name));
        let select = rd.select;
        let hits: Vec<&DnsRecord> = self
            .records_at(&t, pattern.as_ref())
            .into_iter()
            .filter(|r| select.matches(&t, &r.content))
            .collect();
        if hits.is_empty() {
            let where_ = self.where_desc(rd.name.as_deref());
            self.push(
                ItemKind::Skip,
                None,
                None,
                format!(
                    "{t} {where_} [{}]: degistirilecek kayit yok",
                    select.describe()
                ),
            );
            return;
        }
        let ov = Overrides {
            ttl: *ttl,
            ..Default::default()
        };
        for r in hits {
            // {old} ve {1}..{9} kayit basina; tek geciste (eklenen degerler tekrar islenmez).
            let rv = PlaceholderVars {
                old: Some(normalize_content(&t, &r.content)),
                captures: select.captures(&t, &r.content),
                ..vars.clone()
            };
            let rendered = render_placeholders(template, &rv, Escape::None);
            if rendered.trim().is_empty() {
                let label = record_label(&t, &normalize_name(&r.name));
                self.push(
                    ItemKind::Conflict,
                    Some(r),
                    None,
                    format!("{label}: yeni icerik bos olurdu (yer tutucular bos); dokunulmadi"),
                );
                continue;
            }
            let content = write_rendered(&t, template, &rendered);
            self.update_or_keep(&t, r, &content, &ov);
        }
    }

    fn delete(&mut self, action: &Action, rd: Rendered) {
        let Action::Delete { record_type, .. } = action else {
            return;
        };
        let t = record_type.trim().to_ascii_uppercase();
        let pattern = rd
            .name
            .as_deref()
            .map(|n| NamePattern::parse(n, &self.zone.name));
        let select = rd.select;
        let hits: Vec<&DnsRecord> = self
            .records_at(&t, pattern.as_ref())
            .into_iter()
            .filter(|r| select.matches(&t, &r.content))
            .collect();
        if hits.is_empty() {
            let where_ = self.where_desc(rd.name.as_deref());
            self.push(
                ItemKind::Skip,
                None,
                None,
                format!("{t} {where_} [{}]: silinecek kayit yok", select.describe()),
            );
            return;
        }
        for r in hits {
            let label = record_label(&t, &normalize_name(&r.name));
            let old = normalize_content(&t, &r.content);
            self.push(
                ItemKind::Delete,
                Some(r),
                None,
                format!("{label} silinecek: {old}"),
            );
        }
    }
}

/// Insan-okur kayit etiketi: `_dmarc.*` TXT icin "DMARC", digerleri "TIP isim".
fn record_label(t: &str, fqdn: &str) -> String {
    if t.eq_ignore_ascii_case("TXT") && fqdn.starts_with("_dmarc.") {
        "DMARC".into()
    } else {
        format!("{} {fqdn}", t.to_ascii_uppercase())
    }
}

/// `record_label` "DMARC" ise mevcut kayit gercekten `v=DMARC1` mi? (`_dmarc`'ta "fark etmez"
/// ile DMARC olmayan bir TXT de secilebilir; onu "DMARC" diye anmayiz.) Diger etiketler hep uyar.
fn label_fits(label: &str, t: &str, content: &str) -> bool {
    label != "DMARC"
        || crate::job::txt_tag(&normalize_content(t, content))
            .is_some_and(|x| x.eq_ignore_ascii_case("v=DMARC1"))
}

/// API'ye yazilacak icerik: TXT/SPF tirnaklanir, digerleri kirpilir.
fn write_content(t: &str, content: &str) -> String {
    if t.eq_ignore_ascii_case("TXT") || t.eq_ignore_ascii_case("SPF") {
        quote_txt(content)
    } else {
        content.trim().to_string()
    }
}

/// Yer tutuculu sablondan uretilen icerigi yazar: TXT/SPF'de eklenen deger (`{old}`,
/// `{match.content}`, `{1}`..) tirnakla baslasa bile tek metin olarak tirnaklanir
/// (sablonun kendisi tirnakli yazilmadiysa).
fn write_rendered(t: &str, template: &str, rendered: &str) -> String {
    let txt = t.eq_ignore_ascii_case("TXT") || t.eq_ignore_ascii_case("SPF");
    if txt && rendered != template && !template.trim_start().starts_with('"') {
        quote_txt_literal(rendered)
    } else {
        write_content(t, rendered)
    }
}

/// (tip, isim, normalize icerik) — drift ve esitlik kontrolu icin.
fn basic_key(t: &str, name: &str, content: &str) -> (String, String, String) {
    (
        t.trim().to_ascii_uppercase(),
        normalize_name(name),
        normalize_content(t, content),
    )
}

fn record_key(r: &DnsRecord) -> (String, String, String) {
    basic_key(&r.record_type, &r.name, &r.content)
}

fn payload_key(p: &RecordPayload) -> (String, String, String) {
    basic_key(&p.record_type, &p.name, &p.content)
}

/// Uzun icerigi not icin kisaltir (karakter sinirinda).
fn short_content(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let head: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{head}…")
    }
}

/// `v=ETIKET`'in protokol adi (notlarda): `v=DMARC1` -> DMARC, `v=spf1` -> SPF.
fn tag_protocol(tag: &str) -> Option<&'static str> {
    Some(match tag.to_ascii_lowercase().as_str() {
        "v=dmarc1" => "DMARC",
        "v=spf1" => "SPF",
        "v=dkim1" => "DKIM",
        "v=stsv1" => "MTA-STS",
        "v=tlsrptv1" => "TLS-RPT",
        "v=bimi1" => "BIMI",
        _ => return None,
    })
}

/// TXT icerigindeki `v=XXX` etiketi (kucuk harf), orn. `v=dmarc1`, `v=spf1`.
fn txt_version_tag(normalized: &str) -> Option<String> {
    let first = normalized
        .split(|c: char| c == ';' || c.is_whitespace())
        .next()?
        .trim()
        .to_ascii_lowercase();
    (first.starts_with("v=") && first.len() > 2).then_some(first)
}

// ---------------------------------------------------------------------------
// Uygulama

/// Sonucu kesin olmayan (yanit alinamamis, dogrulanamamis) basarisiz kalemlerin
/// mesajina eklenen isaret. Rollback bu kalemleri canli durumla tekrar degerlendirir.
pub const UNCERTAIN_MARK: &str = "[belirsiz]";

struct EntryMeta {
    run_id: String,
    profile: String,
    job_name: String,
}

struct ApplyState<'j> {
    journal: &'j mut Journal,
    done: usize,
}

struct ApplyCtx<'c, 'j> {
    client: &'c CfClient,
    meta: EntryMeta,
    state: Mutex<ApplyState<'j>>,
    progress: Option<&'c UnboundedSender<Progress>>,
    total: usize,
    cancel: &'c AtomicBool,
    /// [kural][eylem] -> Upsert select (run'in job.toml'undan; `PlanItem.select` olmayan
    /// eski plan kalemlerinde Create on kontrolu icin).
    selects: Vec<Vec<Option<MatchExpr>>>,
}

impl ApplyCtx<'_, '_> {
    fn entry(
        &self,
        item: &PlanItem,
        phase: Phase,
        after: Option<DnsRecord>,
        message: String,
    ) -> ChangeEntry {
        let record_id = item
            .record_id
            .clone()
            .or_else(|| after.as_ref().map(|a| a.id.clone()));
        ChangeEntry {
            ts: chrono::Utc::now(),
            run_id: self.meta.run_id.clone(),
            profile: self.meta.profile.clone(),
            job_name: self.meta.job_name.clone(),
            zone_id: item.zone_id.clone(),
            zone_name: item.zone_name.clone(),
            kind: item.kind,
            phase,
            record_id,
            before: item.before.clone(),
            requested: item.after.clone(),
            after,
            message,
        }
    }

    /// Journal'a seri yazim (kilit await boyunca tutulmaz).
    fn record(&self, entry: &ChangeEntry) -> anyhow::Result<()> {
        let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
        g.journal.record(entry)
    }

    fn finish_item(
        &self,
        index: usize,
        ok: bool,
        message: String,
        result: Option<DnsRecord>,
    ) -> ItemResult {
        let done = {
            let mut g = self.state.lock().unwrap_or_else(|p| p.into_inner());
            g.done += 1;
            g.done
        };
        send(
            self.progress,
            Progress::ItemApplied {
                index,
                done,
                total: self.total,
                ok,
                message: message.clone(),
            },
        );
        ItemResult {
            index,
            ok,
            message,
            result,
        }
    }

    /// Create on kontrolu icin select: once kalemin kendi (render edilmis) select'i,
    /// yoksa (eski plan) run'in job.toml'undaki eylemin select'i.
    fn select_for<'s>(&'s self, item: &'s PlanItem) -> Option<&'s MatchExpr> {
        if item.select.is_some() {
            return item.select.as_ref();
        }
        let ai = item.action_index?;
        self.selects
            .get(item.rule_index.unwrap_or(0))
            .and_then(|r| r.get(ai))
            .and_then(|s| s.as_ref())
    }
}

/// Secili degisiklikleri uygular. Her kalem icin journal'a sonuc yazar.
/// Uygulamadan hemen once hedef kaydi tekrar okuyup `before` ile karsilastirir
/// (drift varsa kalemi atlar ve hata olarak raporlar).
pub async fn apply_plan(
    client: &CfClient,
    plan: &Plan,
    journal: &mut Journal,
    concurrency: usize,
    progress: Option<UnboundedSender<Progress>>,
) -> anyhow::Result<ApplyReport> {
    let never = AtomicBool::new(false);
    apply_plan_cancellable(client, plan, journal, concurrency, progress, &never).await
}

/// Iptal edilen kalemlerin mesaji (journal'a yazilmaz; API cagrisi yapilmamistir).
pub const CANCELLED_MSG: &str = "iptal edildi — uygulanmadi";

/// `apply_plan` + guvenli iptal: `cancel` true olunca yeni kalem baslatilmaz,
/// ucustaki istekler tamamlanir, sonuclari ve run ozeti yazilir.
/// Iptal nedeniyle baslatilmayan kalemler `ok=false`, mesaj [`CANCELLED_MSG`] ile raporlanir.
///
/// Ayni (zone, isim) altindaki kalemler plan sirasiyla SERI uygulanir (orn. CNAME sil +
/// A olustur ya da rollback'te ters sira); farkli isimler `concurrency` ile paralel.
pub async fn apply_plan_cancellable(
    client: &CfClient,
    plan: &Plan,
    journal: &mut Journal,
    concurrency: usize,
    progress: Option<UnboundedSender<Progress>>,
    cancel: &AtomicBool,
) -> anyhow::Result<ApplyReport> {
    let changes: Vec<(usize, &PlanItem)> = plan.selected_changes().collect();
    let total = changes.len();
    send(progress.as_ref(), Progress::ApplyStarted { total });

    let selects = load_run_selects(&journal.run_dir);
    let meta = EntryMeta {
        run_id: journal.run_id.clone(),
        profile: journal.profile().to_string(),
        job_name: journal.job_name().to_string(),
    };
    let ctx = ApplyCtx {
        client,
        meta,
        state: Mutex::new(ApplyState { journal, done: 0 }),
        progress: progress.as_ref(),
        total,
        cancel,
        selects,
    };

    // (zone, isim) gruplari — ilk gorulme sirasi korunur.
    let mut groups: Vec<Vec<(usize, &PlanItem)>> = Vec::new();
    let mut gidx: HashMap<(String, String), usize> = HashMap::new();
    for (index, item) in changes {
        let key = (item.zone_id.clone(), item_name(item));
        let gi = *gidx.entry(key).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[gi].push((index, item));
    }

    // Not: closure yerine dongu — closure'li map future'i Send olmaktan cikariyor (HRTB).
    let mut futs = Vec::with_capacity(groups.len());
    for g in groups {
        futs.push(apply_group(&ctx, g));
    }
    let nested: Vec<Vec<ItemResult>> = futures::stream::iter(futs)
        .buffer_unordered(concurrency.max(1))
        .collect()
        .await;
    let mut results: Vec<ItemResult> = nested.into_iter().flatten().collect();
    results.sort_by_key(|r| r.index);

    let ok = results.iter().filter(|r| r.ok).count();
    let failed = results.len() - ok;
    let run_id = ctx.meta.run_id.clone();
    let state = ctx.state.into_inner().unwrap_or_else(|p| p.into_inner());
    state.journal.finish(ok, failed).map_err(|e| {
        anyhow::anyhow!(
            "degisiklikler uygulandi (basarili {ok}, hatali {failed}) ancak run ozeti yazilamadi ({run_id}): {e:#}"
        )
    })?;
    Ok(ApplyReport {
        run_id,
        results,
        ok,
        failed,
    })
}

/// Kalemin hedefledigi isim (kucuk harf, noktasiz).
fn item_name(item: &PlanItem) -> String {
    item.after
        .as_ref()
        .map(|a| a.name.as_str())
        .or(item.before.as_ref().map(|b| b.name.as_str()))
        .map(normalize_name)
        .unwrap_or_default()
}

/// Run dizinindeki job tanimindan [kural][eylem] basina Upsert `select`'leri
/// (eski bicim job.toml'lar yuklenirken tek kurala normalize edilir).
fn load_run_selects(run_dir: &std::path::Path) -> Vec<Vec<Option<MatchExpr>>> {
    let job: Option<Job> = std::fs::read_to_string(run_dir.join("job.toml"))
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .or_else(|| {
            std::fs::read(run_dir.join("job.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
        });
    job.map(|j| {
        j.rules
            .iter()
            .map(|r| {
                r.actions
                    .iter()
                    .map(|a| match a {
                        Action::Upsert { .. } => Some(a.select().clone()),
                        _ => None,
                    })
                    .collect()
            })
            .collect()
    })
    .unwrap_or_default()
}

async fn apply_group(ctx: &ApplyCtx<'_, '_>, group: Vec<(usize, &PlanItem)>) -> Vec<ItemResult> {
    let mut out = Vec::with_capacity(group.len());
    for (index, item) in group {
        if ctx.cancel.load(Ordering::SeqCst) {
            out.push(ctx.finish_item(index, false, CANCELLED_MSG.into(), None));
            continue;
        }
        out.push(apply_one(ctx, index, item).await);
    }
    out
}

async fn apply_one(ctx: &ApplyCtx<'_, '_>, index: usize, item: &PlanItem) -> ItemResult {
    // 1) Niyet kaydi — yazilamazsa API cagrisi yapilmaz.
    let intent = ctx.entry(item, Phase::Intent, None, format!("niyet: {}", item.note));
    if let Err(e) = ctx.record(&intent) {
        return ctx.finish_item(
            index,
            false,
            format!("journal'a yazilamadi, uygulanmadi: {e:#}"),
            None,
        );
    }

    // 2) Drift / var-mi kontrolu, 3) API cagrisi.
    let outcome = match precheck(ctx.client, item, ctx.select_for(item)).await {
        Ok(()) => execute(ctx.client, item).await,
        Err(m) => Err(m),
    };

    // 4) Sonuc kaydi.
    let (ok, mut message, result, entry) = match outcome {
        Ok(applied) => {
            let mut msg = format!("uygulandi: {}", item.note);
            if let Some(n) = &applied.note {
                msg.push_str(&format!(" ({n})"));
            }
            let entry = ctx.entry(item, Phase::Done, applied.rec.clone(), msg.clone());
            (true, msg, applied.rec, entry)
        }
        Err(m) => {
            let entry = ctx.entry(item, Phase::Failed, None, m.clone());
            (false, m, None, entry)
        }
    };
    if let Err(e) = ctx.record(&entry) {
        message.push_str(&format!(" — UYARI: sonuc journal'a yazilamadi: {e:#}"));
        send(
            ctx.progress,
            Progress::Message(format!(
                "UYARI: journal yazim hatasi ({}): {e:#}",
                item.zone_name
            )),
        );
    }
    ctx.finish_item(index, ok, message, result)
}

/// Yorum karsilastirmasi: None ile bos metin ayni.
fn norm_comment(c: &Option<String>) -> Option<&str> {
    c.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

/// Icerik disindaki ozellikler (ttl/proxied/priority/yorum) ayni mi?
fn same_meta(a: &DnsRecord, b: &DnsRecord) -> bool {
    a.ttl == b.ttl
        && a.proxied.unwrap_or(false) == b.proxied.unwrap_or(false)
        && a.priority == b.priority
        && norm_comment(&a.comment) == norm_comment(&b.comment)
}

/// Uygulama oncesi guvenlik kontrolu. Err = uygulanmaz (mesaj).
async fn precheck(
    client: &CfClient,
    item: &PlanItem,
    select: Option<&MatchExpr>,
) -> Result<(), String> {
    match item.kind {
        ItemKind::Update | ItemKind::Delete => {
            let rid = item
                .record_id
                .as_deref()
                .ok_or_else(|| "plan kaleminde record_id yok — uygulanmadi".to_string())?;
            let before = item
                .before
                .as_ref()
                .ok_or_else(|| "plan kaleminde onceki hal yok — uygulanmadi".to_string())?;
            match client.get_dns_record(&item.zone_id, rid).await {
                Err(e) => Err(format!("hedef kayit okunamadi, uygulanmadi: {e}")),
                Ok(None) => Err("drift: hedef kayit artik yok — uygulanmadi".into()),
                Ok(Some(cur)) if record_key(&cur) != record_key(before) => Err(format!(
                    "drift: kayit plandan sonra degismis ({} {} '{}' -> '{}') — uygulanmadi",
                    cur.record_type,
                    cur.name,
                    normalize_content(&before.record_type, &before.content),
                    normalize_content(&cur.record_type, &cur.content),
                )),
                Ok(Some(cur)) if !same_meta(&cur, before) => Err(format!(
                    "drift: kaydin ttl/proxied/priority/yorum alanlari plandan sonra degismis \
                     (ttl {} -> {}, yorum {:?} -> {:?}) — uygulanmadi; plani yenileyin",
                    before.ttl,
                    cur.ttl,
                    norm_comment(&before.comment).unwrap_or(""),
                    norm_comment(&cur.comment).unwrap_or(""),
                )),
                Ok(Some(_)) => update_tag_precheck(client, item, before, rid).await,
            }
        }
        ItemKind::Create => {
            let p = item
                .after
                .as_ref()
                .ok_or_else(|| "plan kaleminde hedef kayit yok — uygulanmadi".to_string())?;
            let q = RecordQuery {
                record_type: Some(p.record_type.clone()),
                name: Some(normalize_name(&p.name)),
            };
            let existing = client
                .list_dns_records(&item.zone_id, &q)
                .await
                .map_err(|e| format!("mevcut kayitlar okunamadi, uygulanmadi: {e}"))?;
            let want = payload_key(p);
            let same_place: Vec<&DnsRecord> = existing
                .iter()
                .filter(|r| {
                    same_type(&r.record_type, &p.record_type) && normalize_name(&r.name) == want.1
                })
                .collect();
            if same_place.iter().any(|r| record_key(r) == want) {
                return Err("ayni kayit zaten mevcut — uygulanmadi".into());
            }
            if want.0 == "CNAME" && !same_place.is_empty() {
                return Err("ayni isimde CNAME zaten mevcut — uygulanmadi".into());
            }
            // Is tanimindan gelen olusturmalarda: plandan sonra aksiyonun `select`'ine
            // uyan bir kayit olusmussa (plan yenilense Update olurdu) cift kayit uretme.
            if let Some(sel) = select {
                if let Some(r) = same_place.iter().find(|r| sel.matches(&want.0, &r.content)) {
                    return Err(format!(
                        "drift: plandan sonra ayni isimde secime ({}) uyan kayit olusmus ('{}') — uygulanmadi",
                        sel.describe(),
                        normalize_content(&r.record_type, &r.content)
                    ));
                }
            }
            // Ek guvence: ayni isimde ayni etiketli (`v=DMARC1` gibi) kayit varsa ikinci kayit
            // olusturulmaz. (Plandan sonra olusmus olabilir ya da plandaki silme secilmemis /
            // basarisiz olmus olabilir.)
            if item.action_index.is_some() && (want.0 == "TXT" || want.0 == "SPF") {
                if let Some(tag) = txt_version_tag(&want.2) {
                    if let Some(r) = same_place.iter().find(|r| {
                        txt_version_tag(&normalize_content(&r.record_type, &r.content)).as_deref()
                            == Some(tag.as_str())
                    }) {
                        let shown = crate::job::txt_tag(&want.2).unwrap_or(tag);
                        return Err(format!(
                            "ayni isimde zaten bir {shown} kaydi var ('{}'); ikinci {shown} kaydi olusturulmadi — uygulanmadi",
                            normalize_content(&r.record_type, &r.content)
                        ));
                    }
                }
            }
            Ok(())
        }
        _ => Err("uygulanabilir bir kalem degil".into()),
    }
}

/// Update on kontrolu (drift yok): TXT/SPF kaydi yeni bir `v=ETIKET`'e cevriliyorsa ve ayni
/// isimde o etiketli baska bir kayit (simdi) varsa uygulanmaz — ikinci v=DMARC1 olusmasin.
async fn update_tag_precheck(
    client: &CfClient,
    item: &PlanItem,
    before: &DnsRecord,
    rid: &str,
) -> Result<(), String> {
    // Geri alma kalemleri (eylemsiz) kendi kurallariyla hesaplanir (Create guvencesi gibi).
    let (Some(a), Some(_)) = (item.after.as_ref(), item.action_index) else {
        return Ok(());
    };
    let t = before.record_type.trim().to_ascii_uppercase();
    if t != "TXT" && t != "SPF" {
        return Ok(());
    }
    let new = normalize_content(&t, &a.content);
    let Some(tag) = txt_version_tag(&new) else {
        return Ok(());
    };
    if txt_version_tag(&normalize_content(&t, &before.content)).as_deref() == Some(tag.as_str()) {
        return Ok(());
    }
    let name = normalize_name(&before.name);
    let q = RecordQuery {
        record_type: Some(t.clone()),
        name: Some(name.clone()),
    };
    let existing = client
        .list_dns_records(&item.zone_id, &q)
        .await
        .map_err(|e| format!("mevcut kayitlar okunamadi, uygulanmadi: {e}"))?;
    let clash = existing.iter().find(|r| {
        r.id != rid
            && same_type(&r.record_type, &t)
            && normalize_name(&r.name) == name
            && txt_version_tag(&normalize_content(&r.record_type, &r.content)).as_deref()
                == Some(tag.as_str())
    });
    match clash {
        Some(r) => {
            let shown = crate::job::txt_tag(&new).unwrap_or(tag);
            Err(format!(
                "ayni isimde zaten bir {shown} kaydi var ('{}'); bu guncellemeyle ikinci {shown} kaydi olusurdu — uygulanmadi",
                normalize_content(&r.record_type, &r.content)
            ))
        }
        None => Ok(()),
    }
}

/// Basarili uygulama sonucu.
struct Applied {
    rec: Option<DnsRecord>,
    /// Ek aciklama (orn. "yanit alinamadi; sonuc dogrulandi").
    note: Option<String>,
}

impl Applied {
    fn plain(rec: Option<DnsRecord>) -> Self {
        Applied { rec, note: None }
    }
}

/// Hata, istegin sunucuda islenip islenmedigini belirsiz birakiyor mu?
/// (yanit alinamadi / 5xx / 2xx ama govde okunamadi)
fn is_uncertain(e: &CfError) -> bool {
    match e {
        CfError::Http(_) | CfError::Decode(_) => true,
        CfError::Api { status, .. } => *status >= 500,
    }
}

/// Kayit payload'a uyuyor mu (icerik + ttl + verilmisse diger alanlar)?
fn matches_payload(r: &DnsRecord, p: &RecordPayload) -> bool {
    record_key(r) == payload_key(p)
        && r.ttl == p.ttl
        && p.priority.is_none_or(|x| r.priority == Some(x))
        && p.proxied.is_none_or(|x| r.proxied.unwrap_or(false) == x)
        && (p.comment.is_none() || norm_comment(&r.comment) == norm_comment(&p.comment))
}

async fn find_by_payload(
    client: &CfClient,
    zone_id: &str,
    p: &RecordPayload,
) -> Result<Option<DnsRecord>, CfError> {
    let q = RecordQuery {
        record_type: Some(p.record_type.clone()),
        name: Some(normalize_name(&p.name)),
    };
    let want = payload_key(p);
    Ok(client
        .list_dns_records(zone_id, &q)
        .await?
        .into_iter()
        .find(|r| record_key(r) == want))
}

async fn execute(client: &CfClient, item: &PlanItem) -> Result<Applied, String> {
    let missing = |what: &str| format!("plan kaleminde {what} yok");
    match item.kind {
        ItemKind::Create => {
            let p = item.after.as_ref().ok_or_else(|| missing("hedef kayit"))?;
            match client.create_dns_record(&item.zone_id, p).await {
                Ok(r) => Ok(Applied::plain(Some(r))),
                // POST tekrar denenmez; kaydin olusup olusmadigini listeleyerek dogrula.
                Err(e) if is_uncertain(&e) => match find_by_payload(client, &item.zone_id, p).await {
                    Ok(Some(r)) => Ok(Applied {
                        rec: Some(r),
                        note: Some(format!("yanit alinamadi ({e}); kaydin olustugu dogrulandi")),
                    }),
                    Ok(None) => Err(format!(
                        "olusturma basarisiz {UNCERTAIN_MARK}: {e} (dogrulamada kayit gorunmedi)"
                    )),
                    Err(e2) => Err(format!(
                        "olusturma sonucu bilinmiyor {UNCERTAIN_MARK}: {e}; dogrulama okunamadi: {e2}"
                    )),
                },
                Err(e) => Err(format!("olusturma basarisiz: {e}")),
            }
        }
        ItemKind::Update => {
            let rid = item
                .record_id
                .as_deref()
                .ok_or_else(|| missing("record_id"))?;
            let p = item.after.as_ref().ok_or_else(|| missing("hedef kayit"))?;
            match client.update_dns_record(&item.zone_id, rid, p).await {
                Ok(r) => Ok(Applied::plain(Some(r))),
                Err(e) if is_uncertain(&e) => match client.get_dns_record(&item.zone_id, rid).await {
                    Ok(Some(cur)) if matches_payload(&cur, p) => Ok(Applied {
                        rec: Some(cur),
                        note: Some(format!("yanit alinamadi ({e}); guncellendigi dogrulandi")),
                    }),
                    Ok(Some(cur))
                        if item
                            .before
                            .as_ref()
                            .is_some_and(|b| record_key(&cur) == record_key(b) && same_meta(&cur, b)) =>
                    {
                        Err(format!("guncelleme basarisiz: {e} (kayit degismemis)"))
                    }
                    Ok(_) => Err(format!(
                        "guncelleme sonucu bilinmiyor {UNCERTAIN_MARK}: {e}"
                    )),
                    Err(e2) => Err(format!(
                        "guncelleme sonucu bilinmiyor {UNCERTAIN_MARK}: {e}; dogrulama okunamadi: {e2}"
                    )),
                },
                Err(e) => Err(format!("guncelleme basarisiz: {e}")),
            }
        }
        ItemKind::Delete => {
            let rid = item
                .record_id
                .as_deref()
                .ok_or_else(|| missing("record_id"))?;
            match client.delete_dns_record(&item.zone_id, rid).await {
                Ok(()) => Ok(Applied::plain(None)),
                Err(e) if is_uncertain(&e) => match client.get_dns_record(&item.zone_id, rid).await
                {
                    Ok(None) => Ok(Applied {
                        rec: None,
                        note: Some(format!("yanit alinamadi ({e}); silindigi dogrulandi")),
                    }),
                    Ok(Some(_)) => Err(format!("silme basarisiz: {e} (kayit hala mevcut)")),
                    Err(e2) => Err(format!(
                        "silme sonucu bilinmiyor {UNCERTAIN_MARK}: {e}; dogrulama okunamadi: {e2}"
                    )),
                },
                Err(e) => Err(format!("silme basarisiz: {e}")),
            }
        }
        _ => Err("uygulanabilir bir kalem degil".into()),
    }
}

// ---------------------------------------------------------------------------
// Rollback

/// Journal kaydini plan kalemine baglayan anahtar (Intent ile Done/Failed ayni kalem).
type EntryKey = (
    String,
    &'static str,
    Option<String>,
    Option<(String, String, String)>,
);

fn entry_key(e: &ChangeEntry) -> EntryKey {
    (
        e.zone_id.clone(),
        crate::journal::kind_label(e.kind),
        e.before.as_ref().map(|b| b.id.clone()),
        e.requested.as_ref().map(payload_key),
    )
}

/// Rollback'e girecek kalemler (journal sirasinda) ve sonucu belirsiz mi:
/// - `Done` kayitlari,
/// - sonucu hic yazilmamis `Intent`'ler (yarida kesilen apply),
/// - [`UNCERTAIN_MARK`] tasiyan `Failed` kayitlari (yanit alinamadi, dogrulanamadi).
pub fn rollback_candidates(entries: &[ChangeEntry]) -> Vec<(&ChangeEntry, bool)> {
    let applicable = |e: &ChangeEntry| {
        matches!(
            e.kind,
            ItemKind::Create | ItemKind::Update | ItemKind::Delete
        )
    };
    let mut outcomes: HashMap<EntryKey, usize> = HashMap::new();
    for e in entries.iter().filter(|e| applicable(e)) {
        if e.phase != Phase::Intent {
            *outcomes.entry(entry_key(e)).or_default() += 1;
        }
    }
    let mut out = Vec::new();
    for e in entries.iter().filter(|e| applicable(e)) {
        match e.phase {
            Phase::Done => out.push((e, false)),
            Phase::Failed if e.message.contains(UNCERTAIN_MARK) => out.push((e, true)),
            Phase::Failed => {}
            Phase::Intent => match outcomes.get_mut(&entry_key(e)) {
                Some(n) if *n > 0 => *n -= 1,
                _ => out.push((e, true)),
            },
        }
    }
    out
}

/// Gecmis bir run'in basarili degisikliklerinin tersini iceren bir Plan uretir
/// (create->delete, update->eski hale update, delete->yeniden create).
/// Mevcut durum run sonrasi halden farkliysa (drift) kalem Conflict olur.
/// Sonucu belirsiz kalemler (yarida kalan apply, yanit alinamayan istek) canli
/// durumla degerlendirilir ve notlarinda "belirsiz" yazar.
pub async fn build_rollback_plan(
    client: &CfClient,
    journal_root: &std::path::Path,
    run_id: &str,
    profile: &str,
) -> anyhow::Result<Plan> {
    build_rollback_plan_with(client, journal_root, run_id, profile, None).await
}

/// [`build_rollback_plan`] + ilerleme: `ZonesListed{total}` = geri alınacak kayıt sayısı,
/// her kayıt okununca `ZoneScanned{zone: "<alan adı> <TİP> <ad>", done, total}`.
pub async fn build_rollback_plan_with(
    client: &CfClient,
    journal_root: &std::path::Path,
    run_id: &str,
    profile: &str,
    progress: Option<&UnboundedSender<Progress>>,
) -> anyhow::Result<Plan> {
    let entries = load_run_changes(journal_root, run_id)?;
    let cands = rollback_candidates(&entries);
    let total = cands.len();
    send(progress, Progress::ZonesListed { total });

    // Run'in bildigi icerikler: plandaki onceki/hedef haller + journal'a yazilanlar.
    // (collapse'te kalan kayit ya da run oncesi zaten var olan kopya "yabanci" sayilmaz.)
    let mut written: HashSet<(String, String, String)> = HashSet::new();
    for (e, _) in &cands {
        if let Some(a) = &e.after {
            written.insert(record_key(a));
        }
        if let Some(r) = &e.requested {
            written.insert(payload_key(r));
        }
    }
    if let Ok(src_plan) = load_run_plan(journal_root, run_id) {
        for it in &src_plan.items {
            if let Some(b) = &it.before {
                written.insert(record_key(b));
            }
            if let Some(a) = &it.after {
                written.insert(payload_key(a));
            }
        }
    }

    let src_job = entries
        .first()
        .map(|e| e.job_name.clone())
        .unwrap_or_else(|| run_id.to_string());

    let mut zones: BTreeMap<String, Zone> = BTreeMap::new();
    let mut items: Vec<PlanItem> = Vec::with_capacity(cands.len());
    // Bu rollback planinin silecegi kayit id'leri: ayni run'da silinip ayni icerikle
    // yeniden olusturulan kayit "zaten mevcut" sayilmamali (o da silinecek).
    let mut doomed: HashSet<String> = HashSet::new();
    // Degisiklik kalemlerinin hedefledigi id'ler: ikinci kalem Conflict olur.
    let mut touched: HashSet<String> = HashSet::new();
    // En son degisiklik ilk geri alinir.
    for (e, uncertain) in cands.iter().rev() {
        zones.entry(e.zone_id.clone()).or_insert_with(|| Zone {
            id: e.zone_id.clone(),
            name: e.zone_name.clone(),
            status: "active".into(),
            account: None,
        });
        let (mut kind, record_id, before, after, mut note) = match e.kind {
            ItemKind::Create => rollback_create(client, e).await,
            ItemKind::Update => rollback_update(client, e).await,
            _ => rollback_delete(client, e, &written, &doomed).await,
        };
        if kind == ItemKind::Delete {
            if let Some(id) = &record_id {
                doomed.insert(id.clone());
            }
        }
        let shown = before
            .as_ref()
            .map(|b| format!("{} {}", b.record_type, normalize_name(&b.name)))
            .or_else(|| {
                e.requested
                    .as_ref()
                    .map(|r| format!("{} {}", r.record_type, normalize_name(&r.name)))
            })
            .unwrap_or_default();
        send(
            progress,
            Progress::ZoneScanned {
                zone: format!("{} {shown}", e.zone_name),
                done: items.len() + 1,
                total,
                matched: kind.is_change(),
            },
        );
        if kind.is_change() {
            if let Some(id) = &record_id {
                if !touched.insert(id.clone()) {
                    kind = ItemKind::Conflict;
                    note =
                        format!("{note} — ayni kayit bu geri almada zaten hedeflendi; dokunulmadi");
                }
            }
        }
        let note = if *uncertain {
            format!("rollback (belirsiz kalem: sonucu loglanmamis, canli durumla degerlendirildi): {note}")
        } else {
            format!("rollback: {note}")
        };
        items.push(PlanItem {
            zone_id: e.zone_id.clone(),
            zone_name: e.zone_name.clone(),
            rule_index: None,
            action_index: None,
            kind,
            record_id,
            before,
            after,
            note,
            selected: kind.is_change(),
            select: None,
            unmatched: vec![],
        });
    }

    let mut zone_reports: Vec<ZoneReport> = zones
        .into_values()
        .map(|zone| ZoneReport {
            zone,
            matched: true,
            details: vec![format!("rollback: run {run_id}")],
            error: None,
            rules: vec![],
        })
        .collect();
    zone_reports.sort_by_key(|r| zone_key(&r.zone));

    Ok(Plan {
        job_name: format!("rollback-{src_job}"),
        profile: profile.to_string(),
        created_at: chrono::Utc::now(),
        zones: zone_reports,
        items,
    })
}

type RbItem = (
    ItemKind,
    Option<String>,
    Option<DnsRecord>,
    Option<RecordPayload>,
    String,
);

fn rb_simple(kind: ItemKind, note: String) -> RbItem {
    (kind, None, None, None, note)
}

/// Olusturulan kaydi sil.
async fn rollback_create(client: &CfClient, e: &ChangeEntry) -> RbItem {
    let id = e
        .after
        .as_ref()
        .map(|a| a.id.clone())
        .or_else(|| e.record_id.clone());
    let Some(id) = id else {
        // Sonucu loglanmamis olusturma: istenen icerikle eslesen kaydi ara.
        let Some(req) = e.requested.as_ref() else {
            return rb_simple(
                ItemKind::Error,
                "journal kaydinda olusturulan kaydin id'si / istenen hali yok".into(),
            );
        };
        return match find_by_payload(client, &e.zone_id, req).await {
            Err(err) => rb_simple(ItemKind::Error, format!("mevcut kayitlar okunamadi: {err}")),
            Ok(None) => rb_simple(
                ItemKind::Skip,
                format!(
                    "olusturma uygulanmamis gorunuyor ({} {} yok)",
                    req.record_type,
                    normalize_name(&req.name)
                ),
            ),
            Ok(Some(cur)) => {
                let label = record_label(&cur.record_type, &normalize_name(&cur.name));
                let now = normalize_content(&cur.record_type, &cur.content);
                (
                    ItemKind::Delete,
                    Some(cur.id.clone()),
                    Some(cur),
                    None,
                    format!("olusturulmus gorunen {label} silinecek: {now}"),
                )
            }
        };
    };
    let expected = e
        .after
        .as_ref()
        .map(record_key)
        .or_else(|| e.requested.as_ref().map(payload_key));
    match client.get_dns_record(&e.zone_id, &id).await {
        Err(err) => (
            ItemKind::Error,
            Some(id),
            None,
            None,
            format!("kayit okunamadi: {err}"),
        ),
        Ok(None) => (
            ItemKind::Skip,
            Some(id),
            None,
            None,
            "olusturulan kayit zaten silinmis".into(),
        ),
        Ok(Some(cur)) => {
            let label = record_label(&cur.record_type, &normalize_name(&cur.name));
            let now = normalize_content(&cur.record_type, &cur.content);
            if expected.is_some_and(|k| k != record_key(&cur)) {
                (
                    ItemKind::Conflict,
                    Some(id),
                    Some(cur),
                    None,
                    format!("{label} run'dan sonra degismis ('{now}'); silinmedi"),
                )
            } else {
                (
                    ItemKind::Delete,
                    Some(id),
                    Some(cur),
                    None,
                    format!("olusturulan {label} silinecek: {now}"),
                )
            }
        }
    }
}

/// Guncellenen kaydi onceki haline getir.
async fn rollback_update(client: &CfClient, e: &ChangeEntry) -> RbItem {
    let (Some(orig), Some(id)) = (
        e.before.as_ref(),
        e.record_id
            .clone()
            .or_else(|| e.before.as_ref().map(|b| b.id.clone())),
    ) else {
        return rb_simple(
            ItemKind::Error,
            "journal kaydinda onceki hal/kayit id'si yok".into(),
        );
    };
    let label = record_label(&orig.record_type, &normalize_name(&orig.name));
    let expected = e
        .after
        .as_ref()
        .map(record_key)
        .or_else(|| e.requested.as_ref().map(payload_key));
    match client.get_dns_record(&e.zone_id, &id).await {
        Err(err) => (
            ItemKind::Error,
            Some(id),
            None,
            None,
            format!("kayit okunamadi: {err}"),
        ),
        Ok(None) => (
            ItemKind::Conflict,
            Some(id),
            None,
            None,
            format!("{label} artik yok; geri alinamadi"),
        ),
        Ok(Some(cur)) => {
            let old = normalize_content(&orig.record_type, &orig.content);
            let now = normalize_content(&cur.record_type, &cur.content);
            let full_eq = record_key(&cur) == record_key(orig) && same_meta(&cur, orig);
            if full_eq {
                (
                    ItemKind::NoChange,
                    Some(id),
                    Some(cur),
                    None,
                    format!("{label} zaten onceki halinde: {old}"),
                )
            } else if expected.is_some_and(|k| k == record_key(&cur)) {
                let mut p = RecordPayload::from_record(orig);
                // PATCH'te gonderilmeyen alan degismez: run'in ekledigi yorumu acikca temizle.
                if p.comment.is_none() && norm_comment(&cur.comment).is_some() {
                    p.comment = Some(String::new());
                }
                (
                    ItemKind::Update,
                    Some(id),
                    Some(cur),
                    Some(p),
                    format!("{label} geri alinacak: {now} -> {old}"),
                )
            } else {
                (
                    ItemKind::Conflict,
                    Some(id),
                    Some(cur),
                    None,
                    format!("{label} run'dan sonra degismis ('{now}'); geri alinmadi"),
                )
            }
        }
    }
}

/// Silinen kaydi yeniden olustur.
/// `written`: ayni run'in yazdigi icerikler (bunlar "yabanci kayit" sayilmaz).
async fn rollback_delete(
    client: &CfClient,
    e: &ChangeEntry,
    written: &HashSet<(String, String, String)>,
    doomed: &HashSet<String>,
) -> RbItem {
    let Some(orig) = e.before.as_ref() else {
        return rb_simple(
            ItemKind::Error,
            "journal kaydinda silinen kaydin onceki hali yok".into(),
        );
    };
    let label = record_label(&orig.record_type, &normalize_name(&orig.name));
    let old = normalize_content(&orig.record_type, &orig.content);
    let q = RecordQuery {
        record_type: Some(orig.record_type.clone()),
        name: Some(normalize_name(&orig.name)),
    };
    match client.list_dns_records(&e.zone_id, &q).await {
        Err(err) => rb_simple(ItemKind::Error, format!("mevcut kayitlar okunamadi: {err}")),
        Ok(existing) => {
            let t = orig.record_type.trim().to_ascii_uppercase();
            let same_place: Vec<&DnsRecord> = existing
                .iter()
                .filter(|r| {
                    same_type(&r.record_type, &t)
                        && normalize_name(&r.name) == normalize_name(&orig.name)
                        && !doomed.contains(&r.id)
                })
                .collect();
            if let Some(r) = same_place
                .iter()
                .find(|r| record_key(r) == record_key(orig))
            {
                return (
                    ItemKind::NoChange,
                    Some(r.id.clone()),
                    Some((*r).clone()),
                    None,
                    format!("{label} zaten mevcut: {old}"),
                );
            }
            // Silinen kaydin yerine baska (run disi) tekil kayit gelmisse cift kayit uretme.
            let foreign = |r: &&&DnsRecord| !written.contains(&record_key(r));
            let clash = if t == "CNAME" {
                same_place.iter().find(foreign)
            } else if t == "TXT" || t == "SPF" {
                txt_version_tag(&old).and_then(|tag| {
                    same_place.iter().filter(foreign).find(|r| {
                        txt_version_tag(&normalize_content(&r.record_type, &r.content)).as_deref()
                            == Some(tag.as_str())
                    })
                })
            } else {
                None
            };
            if let Some(r) = clash {
                let now = normalize_content(&r.record_type, &r.content);
                return (
                    ItemKind::Conflict,
                    Some(r.id.clone()),
                    Some((*r).clone()),
                    None,
                    format!(
                        "silinen {label} yerine baska kayit olusmus ('{now}'); cift kayit olusturulmadi"
                    ),
                );
            }
            (
                ItemKind::Create,
                None,
                None,
                Some(RecordPayload::from_record(orig)),
                format!("silinen {label} yeniden olusturulacak: {old}"),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_tag() {
        assert_eq!(
            txt_version_tag("v=DMARC1; p=none").as_deref(),
            Some("v=dmarc1")
        );
        assert_eq!(
            txt_version_tag("v=spf1 include:x -all").as_deref(),
            Some("v=spf1")
        );
        assert_eq!(txt_version_tag("google-site-verification=abc"), None);
        assert_eq!(txt_version_tag("v="), None);
    }

    #[test]
    fn labels_and_content() {
        assert_eq!(record_label("txt", "_dmarc.a.com"), "DMARC");
        assert_eq!(record_label("MX", "a.com"), "MX a.com");
        assert_eq!(
            write_content("TXT", "v=DMARC1; p=none"),
            "\"v=DMARC1; p=none\""
        );
        assert_eq!(write_content("MX", " mx.a.com "), "mx.a.com");
    }

    // Derleme zamani kontrolu: TUI'nin tokio::spawn edebilmesi icin future'lar Send olmali.
    #[allow(dead_code, unreachable_code, clippy::diverging_sub_expression)]
    fn futures_are_send(c: &CfClient, j: &Job, p: &Plan, jr: &mut Journal) {
        fn is_send<T: Send>(_: &T) {}
        is_send(&build_plan(c, j, "p", 1, None));
        is_send(&apply_plan(c, p, jr, 1, None));
        let never = AtomicBool::new(false);
        is_send(&apply_plan_cancellable(c, p, jr, 1, None, &never));
        is_send(&build_rollback_plan(c, std::path::Path::new("."), "r", "p"));
    }
}
