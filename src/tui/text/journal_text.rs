//! Günlük (journal) metinleri.
//!
//! - [`entry_record`] (eski ui.rs), [`phase_tr`]
//! - [`merge_intent_outcome`]: niyet (Intent) ve sonuç (Done/Failed) kayıtlarını tek satırda
//!   birleştirir. Anahtar `engine::rollback_candidates` ile aynı mantıktadır (run + alan adı +
//!   tür + önceki kayıt kimliği + istenen kayıt); motor değişmez, mantık burada yeniden yazılır.
//! - Geçmiş ekranlarının sade Türkçe cümleleri: işlem durumu, sonuç cümlesi, mesaj çevirisi.
//!
//! Tüm fonksiyonlar saftır (dosya okumaz) ve tablo testlidir.

use std::collections::{HashMap, VecDeque};

use chrono::{DateTime, Timelike, Utc};

use crate::engine::{ItemKind, CANCELLED_MSG, UNCERTAIN_MARK};
use crate::journal::{ChangeEntry, Phase, RunSummary};
use crate::model::{normalize_content, normalize_name, DnsRecord, RecordPayload};
use crate::tui::text::{first_line, fmt_time_tr, kind_label_tr, short_name};
use crate::tui::theme::Glyphs;

/// `TXT _dmarc` (istenen > sonra > önce).
pub fn entry_record(e: &ChangeEntry) -> String {
    let (t, n) = if let Some(r) = &e.requested {
        (r.record_type.clone(), r.name.clone())
    } else if let Some(a) = &e.after {
        (a.record_type.clone(), a.name.clone())
    } else if let Some(b) = &e.before {
        (b.record_type.clone(), b.name.clone())
    } else {
        return String::new();
    };
    format!("{t} {}", short_name(&n, &e.zone_name))
}

/// Kaydın tam adıyla: `TXT _dmarc.zeta.com`.
pub fn entry_record_full(e: &ChangeEntry) -> String {
    let (t, n) = if let Some(r) = &e.requested {
        (r.record_type.as_str(), r.name.as_str())
    } else if let Some(a) = &e.after {
        (a.record_type.as_str(), a.name.as_str())
    } else if let Some(b) = &e.before {
        (b.record_type.as_str(), b.name.as_str())
    } else {
        return String::new();
    };
    format!("{t} {}", n.trim_end_matches('.'))
}

/// Günlük aşamasının Türkçesi: başlatıldı / tamamlandı / başarısız.
pub fn phase_tr(p: Phase) -> &'static str {
    match p {
        Phase::Intent => "başlatıldı",
        Phase::Done => "tamamlandı",
        Phase::Failed => "başarısız",
    }
}

/// Aşama simgesi (renk tek bilgi taşıyıcı olmasın diye metinle birlikte yazılır).
pub fn phase_glyph(p: Phase, g: &Glyphs) -> &'static str {
    match p {
        Phase::Intent => g.ellipsis,
        Phase::Done => g.ok,
        Phase::Failed => g.err,
    }
}

/// Değişiklik türünün geçmiş ekranlarındaki adı (simge + metin): `+ Ekleme`, `~ Güncelleme`,
/// `- Silme`. Diğer türler (günlüğe normalde yazılmaz) `kind_label_tr` ile.
pub fn kind_action_tr(k: ItemKind) -> String {
    match k {
        ItemKind::Create => "+ Ekleme".into(),
        ItemKind::Update => "~ Güncelleme".into(),
        ItemKind::Delete => "- Silme".into(),
        other => kind_label_tr(other).into(),
    }
}

// ------------------------------------------------------------------ niyet + sonuç

/// Birleştirilmiş satırın sonucu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// `done` kaydı var.
    Done,
    /// `failed` kaydı var.
    Failed,
    /// Yalnız niyet var: işlem yarıda kesildi, sonuç bilinmiyor.
    Unknown,
}

/// Sonucun simge + metni: `✓ tamamlandı`, `✗ başarısız`, `? sonucu bilinmiyor`.
pub fn outcome_tr(o: Outcome, g: &Glyphs) -> String {
    match o {
        Outcome::Done => format!("{} tamamlandı", g.ok),
        Outcome::Failed => format!("{} başarısız", g.err),
        Outcome::Unknown => "? sonucu bilinmiyor".into(),
    }
}

/// Sonucun yalnız simgesi: `✓`, `✗`, `?`.
pub fn outcome_glyph(o: Outcome, g: &Glyphs) -> &'static str {
    match o {
        Outcome::Done => g.ok,
        Outcome::Failed => g.err,
        Outcome::Unknown => "?",
    }
}

/// Niyet ve (varsa) sonucu tek satır.
#[derive(Debug, Clone)]
pub struct MergedChange {
    pub intent: Option<ChangeEntry>,
    pub outcome: Option<ChangeEntry>,
}

impl MergedChange {
    pub fn result(&self) -> Outcome {
        match self.outcome.as_ref().map(|e| e.phase) {
            Some(Phase::Done) => Outcome::Done,
            Some(Phase::Failed) => Outcome::Failed,
            _ => Outcome::Unknown,
        }
    }

    /// Satırı temsil eden kayıt (sonuç varsa sonuç, yoksa niyet).
    pub fn main(&self) -> &ChangeEntry {
        self.outcome
            .as_ref()
            .or(self.intent.as_ref())
            .expect("MergedChange bos olamaz")
    }

    /// Satırın zamanı: niyet (işlemin başladığı an), yoksa sonuç.
    pub fn ts(&self) -> DateTime<Utc> {
        self.intent.as_ref().unwrap_or_else(|| self.main()).ts
    }

    pub fn before(&self) -> Option<&DnsRecord> {
        self.intent
            .as_ref()
            .and_then(|e| e.before.as_ref())
            .or_else(|| self.outcome.as_ref().and_then(|e| e.before.as_ref()))
    }

    pub fn requested(&self) -> Option<&RecordPayload> {
        self.intent
            .as_ref()
            .and_then(|e| e.requested.as_ref())
            .or_else(|| self.outcome.as_ref().and_then(|e| e.requested.as_ref()))
    }

    /// Cloudflare'in döndürdüğü son hal (yalnız `done`).
    pub fn after(&self) -> Option<&DnsRecord> {
        self.outcome.as_ref().and_then(|e| e.after.as_ref())
    }

    /// Ham kayıtlar (niyet, sonuç) — "Teknik (JSON)" için.
    pub fn raw(&self) -> Vec<&ChangeEntry> {
        self.intent.iter().chain(self.outcome.iter()).collect()
    }
}

type MergeKey = (
    String,
    String,
    &'static str,
    Option<String>,
    Option<(String, String, String)>,
);

fn payload_key(p: &RecordPayload) -> (String, String, String) {
    (
        p.record_type.trim().to_ascii_uppercase(),
        normalize_name(&p.name),
        normalize_content(&p.record_type, &p.content),
    )
}

fn merge_key(e: &ChangeEntry) -> MergeKey {
    (
        e.run_id.clone(),
        e.zone_id.clone(),
        crate::journal::kind_label(e.kind),
        e.before.as_ref().map(|b| b.id.clone()),
        e.requested.as_ref().map(payload_key),
    )
}

/// Niyet (`intent`) ve sonuç (`done`/`failed`) kayıtlarını birleştirir. Aynı run + alan adı +
/// tür + önceki kayıt + istenen kayıt anahtarındaki sonuç, henüz eşleşmemiş **ilk** niyete
/// bağlanır. Sonucu olmayan niyet [`Outcome::Unknown`] olur; niyeti olmayan sonuç (örn. günlüğün
/// son N satırı kesildiğinde) tek başına satırdır. Sıra: niyetin (yoksa sonucun) günlükteki sırası.
pub fn merge_intent_outcome(entries: &[ChangeEntry]) -> Vec<MergedChange> {
    let mut out: Vec<MergedChange> = Vec::new();
    let mut open: HashMap<MergeKey, VecDeque<usize>> = HashMap::new();
    for e in entries {
        match e.phase {
            Phase::Intent => {
                open.entry(merge_key(e)).or_default().push_back(out.len());
                out.push(MergedChange {
                    intent: Some(e.clone()),
                    outcome: None,
                });
            }
            Phase::Done | Phase::Failed => {
                match open.get_mut(&merge_key(e)).and_then(|q| q.pop_front()) {
                    Some(i) => out[i].outcome = Some(e.clone()),
                    None => out.push(MergedChange {
                        intent: None,
                        outcome: Some(e.clone()),
                    }),
                }
            }
        }
    }
    out
}

// ------------------------------------------------------------------ mesajlar

/// Motor mesajının sade Türkçesi (aşamaya göre). Ham metin ayrıntıda "Teknik not" olarak durur.
pub fn message_tr(e: &ChangeEntry) -> String {
    let m = e.message.trim();
    match e.phase {
        Phase::Intent => "başlatıldı (sonucun yazılması bekleniyordu)".into(),
        Phase::Done => "uygulandı".into(),
        Phase::Failed => {
            if m.contains(UNCERTAIN_MARK) {
                "Cloudflare yanıtı alınamadı; sonuç doğrulanamadı (belirsiz)".into()
            } else if m == CANCELLED_MSG || m.starts_with("iptal edildi") {
                "durduruldu — uygulanmadı".into()
            } else if m.starts_with("drift") {
                "kayıt önizlemeden sonra elle değiştirilmiş; dokunulmadı".into()
            } else if m.starts_with("journal'a yazilamadi") {
                "günlüğe yazılamadı; değişiklik uygulanmadı".into()
            } else {
                format!("başarısız: {}", first_line(m))
            }
        }
    }
}

/// Birleştirilmiş satırın mesajı: sonuç varsa onun, yoksa "işlem yarıda kesildi".
pub fn merged_message_tr(m: &MergedChange) -> String {
    match &m.outcome {
        Some(o) => message_tr(o),
        None => "sonucu bilinmiyor — işlem yarıda kesildi; geri alma önizlemesinde \"? belirsiz\" olarak görünür".into(),
    }
}

// ------------------------------------------------------------------ işlemler (runs)

/// İşlemin durum sütunu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    /// Bitti, 0 hata.
    Ok,
    /// Bitti, hatalı kalem var.
    Failed,
    /// Yarım kaldı (`finished_at == None`).
    Unfinished,
    /// Geri alma işlemi (`rollback_of` dolu).
    Rollback,
    /// Kullanıcı durdurdu: kalan kalemler başlatılmadı (hata değil).
    Stopped,
}

/// Durdurulan işlemde başlatılmayan kalem sayısı. Motor başlatılmayan kalemleri özetteki
/// `failed` sayısına katar; gerçek hatalar `changes.jsonl`'de `failed` kaydı olanlardır.
pub fn cancelled_in_run(root: &std::path::Path, s: &RunSummary) -> usize {
    if s.failed == 0 || s.finished_at.is_none() {
        return 0;
    }
    let Ok((changes, _)) = crate::journal::load_run_changes_lenient(root, &s.run_id) else {
        return 0;
    };
    // Günlük özetle tutarlı değilse (eksik/eski kayıt) tahmin yapılmaz.
    let done = changes.iter().filter(|e| e.phase == Phase::Done).count();
    if done != s.ok {
        return 0;
    }
    let real = changes.iter().filter(|e| e.phase == Phase::Failed).count();
    s.failed.saturating_sub(real)
}

/// Özetleri ekrana uygun hâle getirir: başlatılmayan (durdurma nedeniyle) kalemler `failed`
/// sayısından çıkarılır. Dönüş: işlem no → başlatılmayan kalem sayısı (yalnız > 0 olanlar).
pub fn split_cancelled(root: &std::path::Path, runs: &mut [RunSummary]) -> HashMap<String, usize> {
    let mut m = HashMap::new();
    for r in runs.iter_mut() {
        let c = cancelled_in_run(root, r);
        if c > 0 {
            r.failed -= c;
            m.insert(r.run_id.clone(), c);
        }
    }
    m
}

/// `run_state` + durdurulma bilgisi (`cancelled` > 0: ■ durduruldu).
pub fn run_state_c(s: &RunSummary, cancelled: usize) -> RunState {
    if s.finished_at.is_some() && cancelled > 0 {
        RunState::Stopped
    } else {
        run_state(s)
    }
}

/// Öncelik: yarım > geri alma > hatalı > başarılı.
pub fn run_state(s: &RunSummary) -> RunState {
    if s.finished_at.is_none() {
        RunState::Unfinished
    } else if s.rollback_of.is_some() {
        RunState::Rollback
    } else if s.failed > 0 {
        RunState::Failed
    } else {
        RunState::Ok
    }
}

pub fn run_state_glyph(st: RunState, g: &Glyphs) -> &'static str {
    match st {
        RunState::Ok => g.ok,
        RunState::Failed => g.err,
        RunState::Unfinished => g.warn,
        RunState::Rollback => g.rollback,
        RunState::Stopped => "■",
    }
}

/// İş sütunu: geri alma işlemlerinde `(geri alma)`.
pub fn run_job_label(s: &RunSummary) -> String {
    if s.rollback_of.is_some() {
        "(geri alma)".into()
    } else {
        s.job_name.clone()
    }
}

/// İç iş adını ekranda okunur yapar: `rollback-rollback-dmarc-standart` →
/// `geri alma ×2: dmarc-standart`, `rollback-dmarc-standart` → `geri alma: dmarc-standart`.
pub fn job_display_name(name: &str) -> String {
    let mut n = 0;
    let mut base = name;
    while let Some(rest) = base.strip_prefix("rollback-") {
        n += 1;
        base = rest;
    }
    match n {
        0 => name.to_string(),
        1 => format!("geri alma: {base}"),
        k => format!("geri alma ×{k}: {base}"),
    }
}

/// Sonuç sütunu: `✓3 ✗0`.
pub fn run_result_short(s: &RunSummary, g: &Glyphs) -> String {
    format!("{}{} {}{}", g.ok, s.ok, g.err, s.failed)
}

/// Sonuç sütunu + başlatılmayanlar: `✓44 ✗0 ■22`.
pub fn run_result_short_c(s: &RunSummary, g: &Glyphs, cancelled: usize) -> String {
    let base = run_result_short(s, g);
    if cancelled > 0 {
        format!("{base} ■{cancelled}")
    } else {
        base
    }
}

/// `run_sentence` + durdurulma: "44 değişiklik uygulandı, 0 başarısız; işlem durduruldu, 22
/// değişiklik uygulanmadı."
pub fn run_sentence_c(
    s: &RunSummary,
    rolled_back_at: Option<&DateTime<Utc>>,
    cancelled: usize,
) -> String {
    let out = run_sentence(s, rolled_back_at);
    if cancelled == 0 || s.finished_at.is_none() {
        return out;
    }
    let head = format!("{} değişiklik uygulandı, {} başarısız.", s.ok, s.failed);
    out.replacen(
        &head,
        &format!(
            "{} değişiklik uygulandı, {} başarısız; işlem durduruldu, {cancelled} değişiklik uygulanmadı (hata değil).",
            s.ok, s.failed
        ),
        1,
    )
}

/// Türkçe bulunma eki (-da/-de/-ta/-te) — sayının son okunuşuna göre.
/// Örnek: 1'de, 3'te, 6'da, 10'da, 20'de, 40'ta, 0'da.
pub fn ek_da(n: u64) -> &'static str {
    if n == 0 {
        return "'da"; // sıfır
    }
    let d = n % 10;
    if d != 0 {
        return match d {
            1 | 2 | 7 | 8 => "'de", // bir, iki, yedi, sekiz
            3..=5 => "'te",         // üç, dört, beş
            _ => "'da",             // altı, dokuz
        };
    }
    match (n / 10) % 10 {
        1 | 3 | 6 | 9 => "'da", // on, otuz, altmış, doksan
        2 | 5 | 7 | 8 => "'de", // yirmi, elli, yetmiş, seksen
        4 => "'ta",             // kırk
        _ => "'de",             // yüz, bin
    }
}

/// `bugün 17:36'da` (yerel saat; dakika 00 ise saatin okunuşu esas alınır).
pub fn time_with_da(t: &DateTime<Utc>) -> String {
    let lt = t.with_timezone(&chrono::Local);
    let m = lt.minute() as u64;
    let n = if m == 0 { lt.hour() as u64 } else { m };
    format!("{}{}", fmt_time_tr(t), ek_da(n))
}

/// G1 panelinin ilk cümlesi.
/// - `rolled_back_at`: bu işlemi geri alan başka bir işlemin başlangıcı (varsa).
pub fn run_sentence(s: &RunSummary, rolled_back_at: Option<&DateTime<Utc>>) -> String {
    let mut out = if s.finished_at.is_none() {
        format!(
            "{} değişiklik uygulandı, {} başarısız; işlem YARIM kaldı (program kesilmiş ya da durdurulmuş).",
            s.ok, s.failed
        )
    } else {
        format!("{} değişiklik uygulandı, {} başarısız.", s.ok, s.failed)
    };
    match rolled_back_at {
        Some(t) => out.push_str(&format!(" Bu işlem {} geri alındı.", time_with_da(t))),
        None if s.rollback_of.is_none() => out.push_str(" Henüz geri alınmadı."),
        None => {}
    }
    out
}

/// Geri alma işleminin kaynağını anlatan satır: `bugün 17:38 dmarc-standart işleminin geri
/// alınması`. Kaynak listede yoksa işlem no ile.
pub fn rollback_source_line(src_id: &str, src: Option<&RunSummary>) -> String {
    match src {
        Some(r) => format!(
            "{} {} işleminin geri alınması.",
            fmt_time_tr(&r.started_at),
            job_display_name(&r.job_name)
        ),
        None => format!("{src_id} işleminin geri alınması."),
    }
}

/// `kaynak işlem no -> onu geri alan işlemin başlangıcı` (en yeni geri alma).
/// `runs` yeni → eski sıralıdır (`journal::list_runs`).
pub fn rolled_back_map(runs: &[RunSummary]) -> HashMap<String, DateTime<Utc>> {
    let mut m = HashMap::new();
    for r in runs {
        if let Some(src) = &r.rollback_of {
            m.entry(src.clone()).or_insert(r.started_at);
        }
    }
    m
}

/// Bu işlemin geri alınacak bir şeyi olabilir mi? Bitmiş ve hiç başarılı kalemi olmayan işlemde
/// hayır (yarım kalmışta belirsiz kalemler olabileceğinden evet).
pub fn has_rollback_candidates(s: &RunSummary) -> bool {
    s.finished_at.is_none() || s.ok > 0
}

/// Yolu `~` ile kısaltır (ev dizini altındaysa).
pub fn tilde(p: &std::path::Path) -> String {
    if let Some(home) = dirs::home_dir() {
        if let Ok(rest) = p.strip_prefix(&home) {
            return format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display());
        }
    }
    p.display().to_string()
}

/// Kayıt değerinin tek satırlık hali (TXT parçaları birleştirilir).
pub fn content_line(record_type: &str, content: &str) -> String {
    normalize_content(record_type, content).replace(['\n', '\r'], " ")
}

/// Kaydın TTL/Proxy/Öncelik/Not satırı: `TTL: 3600 · Proxy: — · Öncelik: — · Not: —`.
pub fn record_meta(
    ttl: u32,
    proxied: Option<bool>,
    priority: Option<u16>,
    comment: Option<&str>,
) -> String {
    let ttl = if ttl == 1 {
        "otomatik".to_string()
    } else {
        ttl.to_string()
    };
    let proxy = match proxied {
        Some(true) => "açık",
        Some(false) => "kapalı",
        None => "—",
    };
    let prio = priority
        .map(|p| p.to_string())
        .unwrap_or_else(|| "—".into());
    let note = comment
        .filter(|c| !c.trim().is_empty())
        .map(|c| format!("\"{c}\""))
        .unwrap_or_else(|| "—".into());
    format!("TTL: {ttl} · Proxy: {proxy} · Öncelik: {prio} · Not: {note}")
}

/// Birleştirilmiş satırın tam ayrıntısı (pencere için satırlar; sarılmamış).
pub fn merged_detail_lines(m: &MergedChange, g: &Glyphs) -> Vec<String> {
    let e = m.main();
    let mut v = vec![
        format!("Alan adı : {}", e.zone_name),
        format!("Kayıt    : {}", entry_record_full(e)),
        format!("İşlem    : {}", kind_action_tr(e.kind)),
        format!("Sonuç    : {}", outcome_tr(m.result(), g)),
        format!("Zaman    : {}", crate::tui::text::fmt_datetime_tr(&m.ts())),
        String::new(),
    ];
    match m.before() {
        Some(b) => {
            v.push(format!(
                "ÖNCE    : {}",
                content_line(&b.record_type, &b.content)
            ));
            v.push(format!(
                "          {}",
                record_meta(b.ttl, b.proxied, b.priority, b.comment.as_deref())
            ));
        }
        None => v.push("ÖNCE    : (yoktu, yeni eklendi)".into()),
    }
    match (e.kind, m.requested()) {
        (ItemKind::Delete, _) => v.push("İSTENEN : (kayıt silinecekti)".into()),
        (_, Some(r)) => {
            v.push(format!(
                "İSTENEN : {}",
                content_line(&r.record_type, &r.content)
            ));
            v.push(format!(
                "          {}",
                record_meta(r.ttl, r.proxied, r.priority, r.comment.as_deref())
            ));
        }
        (_, None) => v.push("İSTENEN : —".into()),
    }
    match (m.result(), m.after()) {
        (Outcome::Done, Some(a)) => {
            v.push(format!(
                "SONRA   : {}  (Cloudflare yanıtı)",
                content_line(&a.record_type, &a.content)
            ));
            v.push(format!(
                "          {}",
                record_meta(a.ttl, a.proxied, a.priority, a.comment.as_deref())
            ));
        }
        (Outcome::Done, None) if e.kind == ItemKind::Delete => {
            v.push("SONRA   : (kayıt silindi)".into())
        }
        (Outcome::Done, None) => v.push("SONRA   : —".into()),
        (Outcome::Failed, _) => v.push("SONRA   : (değişmedi — başarısız)".into()),
        (Outcome::Unknown, _) => {
            v.push("SONRA   : bilinmiyor (işlem yarıda kesildi; Cloudflare'de kontrol edin)".into())
        }
    }
    v.push(format!("Mesaj   : {}", merged_message_tr(m)));
    for r in m.raw() {
        if !r.message.trim().is_empty() {
            v.push(format!(
                "Teknik not ({}): {}",
                phase_tr(r.phase),
                r.message.trim()
            ));
        }
    }
    v.push(format!(
        "Kayıt ID: {}",
        e.record_id
            .as_deref()
            .or(m.after().map(|a| a.id.as_str()))
            .unwrap_or("—")
    ));
    v
}

// ====================================================================== kural bilgisi (v2)

/// Bir işlemin kural bilgisi: run klasöründeki `plan.json` (kalemlerin `rule_index`'i) ve
/// `job.toml` (kural adları). Eski işlemlerde `rule_index` yoktur (→ `Kural 1`); `plan.json`
/// hiç yoksa gruplama yapılmaz.
#[derive(Debug, Clone, Default)]
pub struct RunRules {
    pub plan: Option<crate::engine::Plan>,
    pub job: Option<crate::job::Job>,
}

impl RunRules {
    /// Run klasöründen okur (okunamayan dosya `None` olur; hata yükseltilmez).
    pub fn load(root: &std::path::Path, run_id: &str) -> RunRules {
        let plan = crate::journal::load_run_plan(root, run_id).ok();
        let job = crate::journal::run_dir(root, run_id).ok().and_then(|d| {
            std::fs::read_to_string(d.join("job.toml"))
                .ok()
                .and_then(|t| toml::from_str::<crate::job::Job>(&t).ok())
                .or_else(|| {
                    std::fs::read(d.join("job.json"))
                        .ok()
                        .and_then(|b| serde_json::from_slice(&b).ok())
                })
        });
        RunRules { plan, job }
    }

    /// Günlük kaydının plan kalemi (alan adı + tür + kayıt kimliği; yeni kayıtta tip + ad).
    pub fn item_of(&self, e: &ChangeEntry) -> Option<&crate::engine::PlanItem> {
        entry_plan_item(self.plan.as_ref()?, e)
    }

    /// Günlük kaydının kural indeksi (0 tabanlı). Plan yoksa ya da kalem bulunamazsa `None`.
    pub fn rule_of(&self, e: &ChangeEntry) -> Option<usize> {
        self.item_of(e).map(|i| i.rule_index.unwrap_or(0))
    }

    /// `Kural 2 'A taşıma'` (iş tanımı yoksa `Kural 2`).
    pub fn label(&self, i: usize) -> String {
        rule_label(self.job.as_ref(), i)
    }

    /// Kalemin kural + eylem cümlesi: `Kural 1 'A taşıma' · E1 DEĞİŞTİR`.
    pub fn why(&self, e: &ChangeEntry) -> Option<String> {
        let item = self.item_of(e)?;
        let r = item.rule_index.unwrap_or(0);
        let mut s = self.label(r);
        if let Some(a) = item.action_index {
            s.push_str(&format!(" · E{}", a + 1));
            if let Some(act) = self
                .job
                .as_ref()
                .and_then(|j| j.action_at(item.rule_index, a))
            {
                s.push_str(&format!(" {}", action_word_tr(act)));
            }
        }
        Some(s)
    }
}

/// Kural etiketi: iş tanımındaki adla (`Kural 2 'A taşıma'`), yoksa `Kural 2`.
pub use crate::tui::rules_view::rule_label;

/// Eylem türünün ekrandaki adı: AYARLA / DEĞİŞTİR / SİL.
pub fn action_word_tr(a: &crate::job::Action) -> &'static str {
    match a {
        crate::job::Action::Upsert { .. } => "AYARLA",
        crate::job::Action::Replace { .. } => "DEĞİŞTİR",
        crate::job::Action::Delete { .. } => "SİL",
    }
}

/// Günlük kaydını uygulanan planın kalemiyle eşleştirir: aynı alan adı ve tür; kayıt kimliği
/// varsa o, yoksa (yeni kayıt) istenen tip + ad.
pub fn entry_plan_item<'a>(
    plan: &'a crate::engine::Plan,
    e: &ChangeEntry,
) -> Option<&'a crate::engine::PlanItem> {
    let same_rec = |it: &crate::engine::PlanItem| match (&e.record_id, &it.record_id) {
        (Some(a), Some(b)) => a == b,
        _ => match (&e.requested, &it.after) {
            (Some(r), Some(a)) => {
                r.record_type.eq_ignore_ascii_case(&a.record_type)
                    && normalize_name(&r.name) == normalize_name(&a.name)
            }
            _ => false,
        },
    };
    plan.items.iter().find(|it| {
        it.kind == e.kind
            && (it.zone_id == e.zone_id || it.zone_name == e.zone_name)
            && same_rec(it)
    })
}

/// Birleştirilmiş satırları kurala göre gruplar (kural sırasıyla; eşleşmeyenler en sonda
/// `None` grubunda). Her grup: (kural indeksi, satır indeksleri — günlük sırasıyla).
pub fn group_by_rule(
    merged: &[MergedChange],
    rules: &RunRules,
) -> Vec<(Option<usize>, Vec<usize>)> {
    let mut out: Vec<(Option<usize>, Vec<usize>)> = vec![];
    for (i, m) in merged.iter().enumerate() {
        let r = rules.rule_of(m.main());
        match out.iter_mut().find(|(k, _)| *k == r) {
            Some((_, v)) => v.push(i),
            None => out.push((r, vec![i])),
        }
    }
    out.sort_by_key(|(k, _)| k.unwrap_or(usize::MAX));
    out
}

/// "Kurallar" satırı: kural başına başarılı değişiklik sayısı,
/// ör. `1 'A taşıma' 3 · 2 'A'ya göre SPF' 1`. Kural bilgisi yoksa `None`.
pub fn rules_done_line(merged: &[MergedChange], rules: &RunRules) -> Option<String> {
    rules.plan.as_ref()?;
    let groups = group_by_rule(merged, rules);
    let parts: Vec<String> = groups
        .iter()
        .filter_map(|(k, v)| {
            let k = (*k)?;
            let done = v
                .iter()
                .filter(|&&i| merged[i].result() == Outcome::Done)
                .count();
            let l = rules.label(k);
            let l = l.strip_prefix("Kural ").unwrap_or(&l).to_string();
            Some(format!("{l} {done}"))
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use chrono::TimeZone;

    pub fn rec(id: &str, t: &str, name: &str, content: &str) -> DnsRecord {
        DnsRecord {
            id: id.into(),
            record_type: t.into(),
            name: name.into(),
            content: content.into(),
            ttl: 3600,
            proxied: None,
            priority: None,
            comment: None,
            extra: Default::default(),
        }
    }

    pub fn payload(t: &str, name: &str, content: &str) -> RecordPayload {
        RecordPayload {
            record_type: t.into(),
            name: name.into(),
            content: content.into(),
            ttl: 3600,
            proxied: None,
            priority: None,
            comment: None,
        }
    }

    /// Örnek günlük kaydı (`zone` için `_dmarc` TXT güncellemesi).
    pub fn entry(run: &str, zone: &str, kind: ItemKind, phase: Phase, msg: &str) -> ChangeEntry {
        let name = format!("_dmarc.{zone}");
        ChangeEntry {
            ts: Utc.with_ymd_and_hms(2026, 12, 11, 14, 38, 18).unwrap(),
            run_id: run.into(),
            profile: "ornek".into(),
            job_name: "dmarc-standart".into(),
            zone_id: format!("z-{zone}"),
            zone_name: zone.into(),
            kind,
            phase,
            record_id: (kind != ItemKind::Create).then(|| format!("r-{zone}")),
            before: (kind != ItemKind::Create).then(|| {
                rec(
                    &format!("r-{zone}"),
                    "TXT",
                    &name,
                    "v=DMARC1; p=quarantine; rua=mailto:d@x",
                )
            }),
            requested: (kind != ItemKind::Delete)
                .then(|| payload("TXT", &name, "v=DMARC1; p=none; sp=none; adkim=r; aspf=r")),
            after: (phase == Phase::Done && kind != ItemKind::Delete).then(|| {
                rec(
                    &format!("r-{zone}"),
                    "TXT",
                    &name,
                    "v=DMARC1; p=none; sp=none; adkim=r; aspf=r",
                )
            }),
            message: msg.into(),
        }
    }

    pub fn summary(id: &str, job: &str, finished: bool, ok: usize, failed: usize) -> RunSummary {
        RunSummary {
            run_id: id.into(),
            profile: "ornek".into(),
            job_name: job.into(),
            started_at: Utc.with_ymd_and_hms(2026, 12, 11, 14, 38, 18).unwrap(),
            finished_at: finished.then(|| Utc.with_ymd_and_hms(2026, 12, 11, 14, 38, 19).unwrap()),
            ok,
            failed,
            rollback_of: None,
        }
    }

    #[test]
    fn entry_record_and_phase() {
        let e = entry(
            "r1",
            "zeta.com",
            ItemKind::Update,
            Phase::Done,
            "uygulandi: x",
        );
        assert_eq!(entry_record(&e), "TXT _dmarc");
        assert_eq!(entry_record_full(&e), "TXT _dmarc.zeta.com");
        assert_eq!(phase_tr(Phase::Intent), "başlatıldı");
        assert_eq!(phase_tr(Phase::Done), "tamamlandı");
        assert_eq!(phase_tr(Phase::Failed), "başarısız");
        assert_eq!(kind_action_tr(ItemKind::Create), "+ Ekleme");
        assert_eq!(kind_action_tr(ItemKind::Update), "~ Güncelleme");
        assert_eq!(kind_action_tr(ItemKind::Delete), "- Silme");
    }

    #[test]
    fn merge_pairs_intent_with_outcome_and_marks_unknown() {
        let u = ItemKind::Update;
        let entries = vec![
            entry("r1", "a.com", u, Phase::Intent, "niyet: x"),
            entry("r1", "a.com", u, Phase::Done, "uygulandi: x"),
            entry("r1", "b.com", u, Phase::Intent, "niyet: x"),
            entry("r1", "c.com", u, Phase::Intent, "niyet: x"),
            entry("r1", "c.com", u, Phase::Failed, "HTTP 500"),
            // ayni anahtar, farkli run: birlesmez
            entry("r2", "a.com", u, Phase::Done, "uygulandi: y"),
        ];
        let m = merge_intent_outcome(&entries);
        assert_eq!(m.len(), 4);
        assert_eq!(m[0].result(), Outcome::Done);
        assert!(m[0].intent.is_some() && m[0].outcome.is_some());
        assert_eq!(m[1].result(), Outcome::Unknown);
        assert_eq!(m[1].main().zone_name, "b.com");
        assert_eq!(m[2].result(), Outcome::Failed);
        assert_eq!(merged_message_tr(&m[2]), "başarısız: HTTP 500");
        assert!(m[3].intent.is_none());
        assert_eq!(m[3].main().run_id, "r2");
        assert!(merged_message_tr(&m[1]).contains("sonucu bilinmiyor"));
        let g = &Glyphs::UNICODE;
        assert_eq!(outcome_tr(Outcome::Unknown, g), "? sonucu bilinmiyor");
        assert_eq!(outcome_glyph(Outcome::Done, g), "✓");
    }

    #[test]
    fn merge_two_identical_intents_one_outcome() {
        let c = ItemKind::Create;
        let entries = vec![
            entry("r1", "a.com", c, Phase::Intent, ""),
            entry("r1", "a.com", c, Phase::Intent, ""),
            entry("r1", "a.com", c, Phase::Done, ""),
        ];
        let m = merge_intent_outcome(&entries);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].result(), Outcome::Done);
        assert_eq!(m[1].result(), Outcome::Unknown);
    }

    #[test]
    fn messages_in_plain_turkish() {
        let f = |msg: &str| message_tr(&entry("r", "a.com", ItemKind::Update, Phase::Failed, msg));
        assert!(
            f(&format!("guncelleme sonucu bilinmiyor {UNCERTAIN_MARK}: x"))
                .contains("doğrulanamadı")
        );
        assert_eq!(f(CANCELLED_MSG), "durduruldu — uygulanmadı");
        assert!(f("drift: kayit plandan sonra degismis").contains("elle değiştirilmiş"));
        assert_eq!(f("HTTP 403\nayrinti"), "başarısız: HTTP 403");
        let d = entry(
            "r",
            "a.com",
            ItemKind::Update,
            Phase::Done,
            "uygulandi: upsert",
        );
        assert_eq!(message_tr(&d), "uygulandı");
    }

    #[test]
    fn run_states_and_sentences() {
        let g = &Glyphs::UNICODE;
        let ok = summary("r1", "dmarc-standart", true, 3, 0);
        assert_eq!(run_state(&ok), RunState::Ok);
        assert_eq!(run_state_glyph(run_state(&ok), g), "✓");
        assert_eq!(run_result_short(&ok, g), "✓3 ✗0");
        assert_eq!(
            run_sentence(&ok, None),
            "3 değişiklik uygulandı, 0 başarısız. Henüz geri alınmadı."
        );
        let bad = summary("r2", "spf", true, 5, 1);
        assert_eq!(run_state(&bad), RunState::Failed);
        let half = summary("r3", "spf", false, 5, 1);
        assert_eq!(run_state(&half), RunState::Unfinished);
        assert!(run_sentence(&half, None).contains("YARIM"));
        let mut rb = summary("r4", "dmarc-standart", true, 3, 0);
        rb.rollback_of = Some("r1".into());
        assert_eq!(run_state(&rb), RunState::Rollback);
        assert_eq!(run_job_label(&rb), "(geri alma)");
        assert!(!run_sentence(&rb, None).contains("Henüz"));
        let t = Utc.with_ymd_and_hms(2026, 12, 11, 14, 36, 0).unwrap();
        let s = run_sentence(&ok, Some(&t));
        assert!(s.contains("geri alındı") && s.contains("'da"), "{s}");
        let map = rolled_back_map(&[rb.clone(), ok.clone()]);
        assert_eq!(map.get("r1"), Some(&rb.started_at));
        assert!(rollback_source_line("r1", Some(&ok))
            .contains("dmarc-standart işleminin geri alınması"));
        assert!(has_rollback_candidates(&ok));
        assert!(!has_rollback_candidates(&summary("r5", "x", true, 0, 2)));
        assert!(has_rollback_candidates(&summary("r6", "x", false, 0, 0)));
    }

    #[test]
    fn locative_suffix_table() {
        let cases = [
            (0, "'da"),
            (1, "'de"),
            (2, "'de"),
            (3, "'te"),
            (4, "'te"),
            (5, "'te"),
            (6, "'da"),
            (7, "'de"),
            (8, "'de"),
            (9, "'da"),
            (10, "'da"),
            (20, "'de"),
            (30, "'da"),
            (36, "'da"),
            (40, "'ta"),
            (50, "'de"),
        ];
        for (n, want) in cases {
            assert_eq!(ek_da(n), want, "{n}");
        }
    }

    #[test]
    fn detail_lines_cover_before_requested_after() {
        let g = &Glyphs::UNICODE;
        let m = merge_intent_outcome(&[
            entry(
                "r1",
                "zeta.com",
                ItemKind::Update,
                Phase::Intent,
                "niyet: x",
            ),
            entry(
                "r1",
                "zeta.com",
                ItemKind::Update,
                Phase::Done,
                "uygulandi: x",
            ),
        ]);
        let l = merged_detail_lines(&m[0], g).join("\n");
        assert!(l.contains("ÖNCE    : v=DMARC1; p=quarantine"), "{l}");
        assert!(l.contains("İSTENEN : v=DMARC1; p=none"), "{l}");
        assert!(l.contains("(Cloudflare yanıtı)"), "{l}");
        assert!(l.contains("Mesaj   : uygulandı"), "{l}");
        assert!(l.contains("TTL: 3600"), "{l}");
        assert_eq!(
            record_meta(1, Some(true), Some(10), Some("x")),
            "TTL: otomatik · Proxy: açık · Öncelik: 10 · Not: \"x\""
        );
    }

    #[test]
    fn job_display_name_hides_rollback_chain() {
        assert_eq!(job_display_name("dmarc-standart"), "dmarc-standart");
        assert_eq!(job_display_name("rollback-yeni-is"), "geri alma: yeni-is");
        assert_eq!(
            job_display_name("rollback-rollback-rollback-yeni-is"),
            "geri alma ×3: yeni-is"
        );
    }

    pub fn plan_item(
        zone: &str,
        kind: ItemKind,
        rule: Option<usize>,
        action: usize,
    ) -> crate::engine::PlanItem {
        crate::engine::PlanItem {
            zone_id: format!("z-{zone}"),
            zone_name: zone.into(),
            rule_index: rule,
            action_index: Some(action),
            kind,
            record_id: (kind != ItemKind::Create).then(|| format!("r-{zone}")),
            before: None,
            after: (kind != ItemKind::Delete)
                .then(|| payload("TXT", &format!("_dmarc.{zone}"), "v=DMARC1; p=none")),
            note: String::new(),
            selected: true,
            select: None,
            unmatched: vec![],
        }
    }

    pub fn plan_of(items: Vec<crate::engine::PlanItem>) -> crate::engine::Plan {
        crate::engine::Plan {
            job_name: "x".into(),
            profile: "ornek".into(),
            created_at: Utc.with_ymd_and_hms(2026, 12, 11, 14, 38, 0).unwrap(),
            zones: vec![],
            items,
        }
    }

    #[test]
    fn entries_map_to_rules_and_group() {
        let u = ItemKind::Update;
        let c = ItemKind::Create;
        let job: crate::job::Job = toml::from_str(
            r#"
name = "x"
account = "ornek"
[zones]
include = ["*"]
[[rules]]
name = "A taşıma"
[[rules.actions]]
kind = "replace"
type = "TXT"
select = { mode = "any" }
content = "x"
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "@"
content = "y"
"#,
        )
        .unwrap();
        let rules = RunRules {
            plan: Some(plan_of(vec![
                plan_item("a.com", u, Some(0), 0),
                plan_item("b.com", c, Some(1), 0),
            ])),
            job: Some(job),
        };
        let entries = vec![
            entry("r1", "b.com", c, Phase::Intent, "niyet"),
            entry("r1", "b.com", c, Phase::Done, "uygulandi"),
            entry("r1", "a.com", u, Phase::Intent, "niyet"),
            entry("r1", "a.com", u, Phase::Done, "uygulandi"),
            entry("r1", "zz.com", u, Phase::Done, "uygulandi"),
        ];
        let m = merge_intent_outcome(&entries);
        assert_eq!(rules.rule_of(m[0].main()), Some(1));
        assert_eq!(rules.rule_of(m[1].main()), Some(0));
        assert_eq!(rules.rule_of(m[2].main()), None);
        let g = group_by_rule(&m, &rules);
        assert_eq!(
            g,
            vec![(Some(0), vec![1]), (Some(1), vec![0]), (None, vec![2])]
        );
        assert_eq!(rules.label(0), "Kural 1 'A taşıma'");
        assert_eq!(rules.label(1), "Kural 2");
        assert_eq!(
            rules.why(m[1].main()).as_deref(),
            Some("Kural 1 'A taşıma' · E1 DEĞİŞTİR")
        );
        assert_eq!(
            rules.why(m[0].main()).as_deref(),
            Some("Kural 2 · E1 AYARLA")
        );
        assert_eq!(
            rules_done_line(&m, &rules).as_deref(),
            Some("1 'A taşıma' 1 · 2 1")
        );
        // Eski plan (rule_index yok) → Kural 1; plan yok → gruplama yok
        let old = RunRules {
            plan: Some(plan_of(vec![plan_item("a.com", u, None, 0)])),
            job: None,
        };
        assert_eq!(old.rule_of(m[1].main()), Some(0));
        assert_eq!(old.label(0), "Kural 1");
        let none = RunRules::default();
        assert_eq!(none.rule_of(m[1].main()), None);
        assert!(rules_done_line(&m, &none).is_none());
    }
}
