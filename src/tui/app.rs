//! Uygulama alan durumu (tek `App`) + arka plan gorevleri.
//!
//! Ekran gecisleri burada DEGIL, `shell.rs` + ekranlarin `Nav` donusleriyle yapilir. `App`
//! ekranlar arasi tek veri yoludur: is duzenleyici `app.job`'u yazar, onizleme okur ve
//! `app.plan/apply`'i kullanir; gecmis `app.start_rollback` cagirir; alan adi ekranlari
//! `app.zone_cache/mx_cache`'i doldurur, duzenleyici okur.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};
use tokio::task::AbortHandle;

use super::plan_view::{PlanView, RollbackCtx};
use super::TuiOptions;
use crate::cf::CfClient;
use crate::config::{AccountProfile, Config};
use crate::engine::{self, ApplyReport, Plan, Progress};
use crate::job::{Job, ZoneSelector};
use crate::journal::{self, Journal};
use crate::model::{Account, DnsRecord, Zone};
use crate::query::{self, RecordSearch, RecordSearchResult, ZoneMx};

pub use super::text::first_line;

/// Bilgi/basari mesajlarinin ekranda kalma suresi (uyari/hata kalicidir).
pub const STATUS_TTL: Duration = Duration::from_secs(8);
/// Tarama ekraninda tutulan son zone sayisi.
const RECENT_CAP: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyState {
    Pending,
    /// Cloudflare'in dondurdugu durum (`active` ...).
    Ok(String),
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct LoadedJob {
    pub job: Job,
    pub path: Option<PathBuf>,
    /// Diske kaydedilmemis degisiklik var mi?
    pub dirty: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusLevel {
    /// `• bilgi` (8 sn)
    Info,
    /// `✓ başarı` (8 sn)
    Success,
    /// `⚠ uyarı` (kalici; yeni eylemle silinir)
    Warn,
    /// `✗ hata` (kalici; yeni eylem ya da Esc ile silinir)
    Error,
}

#[derive(Debug, Clone)]
pub struct Status {
    pub text: String,
    pub level: StatusLevel,
    pub at: Instant,
}

impl Status {
    pub fn is_error(&self) -> bool {
        self.level == StatusLevel::Error
    }
    /// Uyari/hata kalici mi (yeni kullanici eylemiyle silinir)?
    pub fn sticky(&self) -> bool {
        matches!(self.level, StatusLevel::Warn | StatusLevel::Error)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ScanState {
    pub title: String,
    /// Taramanin kullandigi hesap (geri alma "Tekrar dene" ayni hesapla yapilir).
    pub profile: String,
    pub rollback_of: Option<String>,
    pub total: Option<usize>,
    pub done: usize,
    pub matched: usize,
    /// (zone, kosul saglandi mi) — en yeni sonda.
    pub recent: VecDeque<(String, bool)>,
    pub last_message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ApplyState {
    pub plan: Plan,
    pub rollback_of: Option<String>,
    pub total: usize,
    pub done: usize,
    pub ok: usize,
    pub failed: usize,
    /// (plan.items indeksi, ok, mesaj) — gelis sirasiyla.
    pub results: Vec<(usize, bool, String)>,
    pub run_id: Option<String>,
    pub run_dir: Option<PathBuf>,
    pub finished: bool,
    pub error: Option<String>,
    pub last_message: Option<String>,
    /// Kullanici "Güvenli durdur" dedi (cikmadan).
    pub stop_requested: bool,
}

impl ApplyState {
    pub fn new(plan: Plan, rollback_of: Option<String>, total: usize) -> Self {
        ApplyState {
            plan,
            rollback_of,
            total,
            done: 0,
            ok: 0,
            failed: 0,
            results: vec![],
            run_id: None,
            run_dir: None,
            finished: false,
            error: None,
            last_message: None,
            stop_requested: false,
        }
    }

    /// Iptal nedeniyle uygulanmayan kalem sayisi.
    pub fn cancelled(&self) -> usize {
        self.results
            .iter()
            .filter(|(_, ok, m)| !ok && m == engine::CANCELLED_MSG)
            .count()
    }
}

/// D1 alan adi listesi onbellegi (S2/S3 sayaclari kullanir).
#[derive(Debug, Clone)]
pub struct ZoneCache {
    pub profile: String,
    pub account_id: Option<String>,
    pub zones: Vec<Zone>,
    pub at: Instant,
}

/// D1'in MX okumasi (S3 tahmini kullanir).
#[derive(Debug, Clone)]
pub struct MxCache {
    pub profile: String,
    pub account_id: Option<String>,
    pub zones: Vec<ZoneMx>,
    pub at: Instant,
}

/// Arka plan salt okuma sorgusu (A ekranlari).
#[derive(Debug, Clone)]
pub enum QueryKind {
    /// Token'in eristigi Cloudflare hesaplari (`accounts`).
    Accounts,
    /// Alan adi listesi (`zones`), ada gore sirali. `account_id` aynen kullanilir.
    Zones { account_id: Option<String> },
    /// Alan adi listesi + her birinin apex MX'i (`zones --mx`).
    ZonesMx { account_id: Option<String> },
    /// Kayit arama (`records`).
    Records(RecordSearch),
}

#[derive(Debug, Clone)]
pub enum QueryResult {
    Accounts(Vec<Account>),
    Zones(Vec<Zone>),
    ZonesMx(Vec<ZoneMx>),
    Records(RecordSearchResult),
}

/// Arka plan gorevlerinden UI'a gelen mesajlar. `gen`: eski/iptal edilmis gorevleri ayiklamak icin.
#[derive(Debug)]
pub enum BgMsg {
    Verified {
        profile: String,
        result: Result<String, String>,
        /// Basari hesap token'i uc noktasindan mi geldi (`/accounts/{id}/tokens/verify`)?
        via_account: bool,
    },
    Progress {
        gen: u64,
        p: Progress,
    },
    PlanBuilt {
        gen: u64,
        result: Result<Plan, String>,
    },
    RollbackBuilt {
        gen: u64,
        run_id: String,
        result: Result<Box<(Plan, Job)>, String>,
    },
    ApplyStarted {
        gen: u64,
        run_id: String,
        run_dir: PathBuf,
    },
    Applied {
        gen: u64,
        result: Result<(ApplyReport, Option<String>), String>,
    },
    /// Sorgu ilerlemesi (alan adi sayisi).
    QueryProgress {
        gen: u64,
        done: usize,
        total: usize,
    },
    Query {
        gen: u64,
        result: Result<QueryResult, String>,
    },
}

/// Okunmuş kayıtlar (anahtar: profil + Account ID).
#[derive(Clone)]
pub struct RecordCache {
    pub profile: String,
    pub account_id: Option<String>,
    pub zones: Vec<(Zone, Result<Vec<DnsRecord>, String>)>,
    pub at: Instant,
    /// Bütün alan adları hatasız okundu mu?
    pub complete: bool,
}

impl std::fmt::Debug for RecordCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Gizlilik: kayıt içerikleri günlüğe/Debug çıktısına yazılmaz.
        write!(
            f,
            "RecordCache {{ profile: {:?}, zones: {}, complete: {} }}",
            self.profile,
            self.zones.len(),
            self.complete
        )
    }
}

impl RecordCache {
    pub fn age_min(&self) -> u64 {
        self.at.elapsed().as_secs() / 60
    }

    /// `önbellek 2 dk önce` / `⚠ önbellek 22 dk eski`.
    pub fn age_text(&self) -> String {
        let m = self.age_min();
        if m >= 15 {
            format!("⚠ önbellek {m} dk eski")
        } else if m == 0 {
            "önbellek az önce".into()
        } else {
            format!("önbellek {m} dk önce")
        }
    }

    /// Kayıtlar (yalnız başarıyla okunanlar).
    pub fn ok_zones(&self) -> impl Iterator<Item = (&Zone, &[DnsRecord])> {
        self.zones
            .iter()
            .filter_map(|(z, r)| r.as_ref().ok().map(|v| (z, v.as_slice())))
    }
}

pub struct App {
    pub config: Config,
    pub config_path: PathBuf,
    /// Secili Cloudflare hesabi (profil adi).
    pub profile: Option<String>,
    pub verify: HashMap<String, VerifyState>,
    /// Son dogrulama sonucunun geldigi an (H1 "Son test: … · bugün 17:35").
    pub verified_at: HashMap<String, chrono::DateTime<chrono::Utc>>,
    /// Son basarili dogrulama hesap token'i (Account ID) uc noktasiyla mi yapildi?
    pub verified_via_account: HashMap<String, bool>,
    /// H2 secici kipinde (`pick_for_job`) secilen Account ID; E1 `on_show`'da bir kez alir.
    /// `Some(Some(id))` = secildi, `Some(None)` = kisitlama kaldirildi, `None` = secim yok.
    pub picked_account_id: Option<Option<String>>,
    /// Yuklu/onizlenen is (yol + kirli).
    pub job: Option<LoadedJob>,
    /// Son is yukleme/dogrulama hatasi (tam metin).
    pub job_error: Option<String>,
    /// Son onizleme/geri alma taramasinin hatasi (tarama ekrani arkadayken gelirse, ekran
    /// one gelince hata kutusu bununla acilir). Yeni tarama baslayinca silinir.
    pub scan_error: Option<String>,
    pub scan: Option<ScanState>,
    pub plan: Option<PlanView>,
    pub apply: Option<ApplyState>,
    /// O1 "önizleme yaşı".
    pub plan_built_at: Option<Instant>,
    pub zone_cache: Option<ZoneCache>,
    pub mx_cache: Option<MxCache>,
    pub status: Option<Status>,
    /// Her yeni mesajda artar (shell: ekran degisince eski bilgi mesajlarini temizlemek icin).
    pub status_seq: u64,
    pub should_quit: bool,
    /// Iptal istendi; uygulama bitince cikilacak.
    pub quit_after_apply: bool,
    /// Program, suren bir uygulama yarida kesildigi icin mi kapaniyor (cikis kodu 130)?
    /// `APPLY_CANCELLED` ile ayni; testlerde global yerine bu okunur.
    pub exit_cancelled: bool,
    pub ticks: u64,
    pub mouse_enabled: bool,
    pub ascii: bool,
    /// Klavye odagi ekran iceriginde mi (shell her cizimde yazar; `theme_of` okur)?
    pub content_focused: bool,
    /// Bir pencere (modal) acik mi (shell her cizimde yazar)? Aciksa alttaki panel `Idle` cizilir.
    pub modal_open: bool,
    /// P1 `[ İşi düzenle ]` → yigindaki E1'e iletilen odak (E1 `on_show`'da bir kez alir).
    pub editor_focus: Option<super::action::EditorFocus>,
    /// E1 canli deneme icin okunmus kayitlar (YALNIZ bellekte; diske yazilmaz).
    pub record_cache: Option<RecordCache>,
    /// Son tamamlanan kayit okumasinin sonucu (sorgu numarasiyla). Okuma bittiginde E1
    /// yigindaki tepe ekran degilse sonucu buradan alir (kaybolmaz).
    pub last_records: Option<(u64, crate::query::RecordSearchResult)>,
    /// Son fare tiklamasinin, tiklanan hedefin dikdortgenine gore sutunu (metin alaninda imlec).
    pub click_col: Option<u16>,
    /// Sorgu ilerlemesi (done, total) — guncel sorgu icin.
    pub query_progress: Option<(usize, usize)>,
    tx: UnboundedSender<BgMsg>,
    gen: u64,
    task: Option<AbortHandle>,
    apply_running: bool,
    /// Suren uygulamanin iptal bayragi (yeni kalem baslatilmaz).
    apply_cancel: Option<Arc<AtomicBool>>,
    query_gen: u64,
    query_task: Option<AbortHandle>,
    /// Suren sorgunun (profil, account_id) — onbellege yazmak icin.
    query_ctx: Option<(String, Option<String>)>,
    startup_job: Option<PathBuf>,
    startup_profile: Option<String>,
}

/// Panic mesajini JoinError'dan cikarir.
fn join_error_text(e: tokio::task::JoinError) -> String {
    match e.try_into_panic() {
        Ok(p) => {
            let m = p
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| p.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "bilinmeyen panic".into());
            format!("arka plan gorevi coktu: {m}")
        }
        Err(e) => format!("arka plan gorevi hatasi: {e}"),
    }
}

/// Gorevi baslatir; sonucu (hata/panic dahil) `wrap` ile mesaja cevirip gonderir.
/// Iptal edilen (abort) gorevler mesaj uretmez.
pub(crate) fn spawn_watched<T, F, W>(tx: &UnboundedSender<BgMsg>, fut: F, wrap: W) -> AbortHandle
where
    T: Send + 'static,
    F: Future<Output = anyhow::Result<T>> + Send + 'static,
    W: FnOnce(Result<T, String>) -> BgMsg + Send + 'static,
{
    let inner = tokio::spawn(fut);
    let abort = inner.abort_handle();
    let tx = tx.clone();
    tokio::spawn(async move {
        let r = match inner.await {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(e)) => Err(format!("{e:#}")),
            Err(e) if e.is_cancelled() => return,
            Err(e) => Err(join_error_text(e)),
        };
        let _ = tx.send(wrap(r));
    });
    abort
}

/// Job'un TUI'de kullanilacak hali: hesap secili profille degistirilir.
/// account_id onceligi CLI ile aynidir: job.account_id > profil account_id
/// (job'daki hesap kisiti profil degisince DUSMEZ; arayuz uyusmazligi uyari olarak gosterir).
pub fn effective_job(job: &Job, profile: &str, prof: Option<&AccountProfile>) -> Job {
    let mut j = job.clone();
    if j.account_id.is_none() {
        j.account_id = prof.and_then(|p| p.account_id.clone());
    }
    j.account = profile.to_string();
    j
}

/// Profilin kimlik kaynagini (token gostermeden) tarif eder.
/// `config::AccountProfile::auth_source` ile ayni oncelik (tek kaynak).
pub fn auth_source(name: &str, p: &AccountProfile) -> String {
    p.auth_source(name)
}

/// Job dosyasi aranacak dizinler: ./jobs, <config_dir>/cfdns/jobs, <config_path dizini>/jobs.
pub fn job_dirs(config_path: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = vec![];
    // Testler ortamdan (calisma dizinindeki jobs/ ornekleri, kullanici config'i) bagimsiz olsun.
    if cfg!(not(test)) {
        v.push(PathBuf::from("jobs"));
        if let Some(d) = dirs::config_dir() {
            v.push(d.join("cfdns").join("jobs"));
        }
    }
    if let Some(p) = config_path.parent() {
        if !p.as_os_str().is_empty() {
            v.push(p.join("jobs"));
        }
    }
    let mut out: Vec<PathBuf> = vec![];
    for d in v {
        let canon = d.canonicalize().unwrap_or_else(|_| d.clone());
        if !out
            .iter()
            .any(|o| o.canonicalize().unwrap_or_else(|_| o.clone()) == canon)
        {
            out.push(d);
        }
    }
    out
}

pub fn scan_job_files(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = vec![];
    let mut seen: Vec<PathBuf> = vec![];
    for d in dirs {
        let Ok(rd) = std::fs::read_dir(d) else {
            continue;
        };
        let mut files: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "toml"))
            .collect();
        files.sort();
        for f in files {
            let c = f.canonicalize().unwrap_or_else(|_| f.clone());
            if !seen.contains(&c) {
                seen.push(c);
                out.push(f);
            }
        }
    }
    out
}

/// Dosya adi icin sade kisaltma: `DMARC Standart!` -> `dmarc-standart`.
pub fn slug(s: &str) -> String {
    // Türkçe harfler ASCII karşılığına (ş → s, ı → i …): "A taşıma" → "a-tasima".
    let s: String = s
        .chars()
        .map(|c| match c {
            'ç' | 'Ç' => 'c',
            'ğ' | 'Ğ' => 'g',
            'ı' | 'I' | 'İ' => 'i',
            'ö' | 'Ö' => 'o',
            'ş' | 'Ş' => 's',
            'ü' | 'Ü' => 'u',
            c => c,
        })
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let mut out = String::new();
    for c in s.trim_matches('-').chars() {
        if c == '-' && out.ends_with('-') {
            continue;
        }
        out.push(c);
    }
    if out.is_empty() {
        "job".into()
    } else {
        out
    }
}

/// Rollback run'inin job tanimi (CLI ile ayni): kosul/aksiyon yok, ad = plan adi
/// (`rollback-<kaynak job>`). Boylece runs/<rb>/job.toml orijinal degisikligi tasimaz.
pub fn rollback_job(
    plan_job_name: &str,
    run_id: &str,
    profile: &str,
    account_id: Option<String>,
) -> Job {
    Job {
        name: if plan_job_name.trim().is_empty() {
            format!("rollback-{run_id}")
        } else {
            plan_job_name.to_string()
        },
        description: Some(format!("{run_id} run'inin geri alinmasi")),
        account: profile.to_string(),
        account_id,
        zones: ZoneSelector::default(),
        rules: vec![],
    }
}

/// Yeni dosya yazar: dosya varsa hata; ust klasor yoksa olusturulur.
fn write_new_file(path: &Path, content: &str, allow_overwrite: bool) -> Result<(), String> {
    if path.exists() && !allow_overwrite {
        return Err("Bu dosya zaten var; başka bir ad girin.".into());
    }
    if let Some(d) = path.parent() {
        if !d.as_os_str().is_empty() {
            std::fs::create_dir_all(d).map_err(|e| format!("Klasör oluşturulamadı: {e}"))?;
        }
    }
    std::fs::write(path, content).map_err(|e| format!("Dosya yazılamadı: {e}"))
}

impl App {
    pub fn new(opts: TuiOptions) -> (App, UnboundedReceiver<BgMsg>) {
        let (tx, rx) = unbounded_channel();
        let app = App {
            config: opts.config,
            config_path: opts.config_path,
            profile: None,
            verify: HashMap::new(),
            verified_at: HashMap::new(),
            verified_via_account: HashMap::new(),
            picked_account_id: None,
            job: None,
            job_error: None,
            scan_error: None,
            scan: None,
            plan: None,
            apply: None,
            plan_built_at: None,
            zone_cache: None,
            mx_cache: None,
            status: None,
            status_seq: 0,
            exit_cancelled: false,
            content_focused: true,
            modal_open: false,
            editor_focus: None,
            record_cache: None,
            last_records: None,
            should_quit: false,
            quit_after_apply: false,
            ticks: 0,
            mouse_enabled: super::mouse_wanted(),
            ascii: super::theme::detect_ascii(),
            click_col: None,
            query_progress: None,
            tx,
            gen: 0,
            task: None,
            apply_running: false,
            apply_cancel: None,
            query_gen: 0,
            query_task: None,
            query_ctx: None,
            startup_job: opts.job_path,
            startup_profile: opts.profile,
        };
        (app, rx)
    }

    /// Baslangic islemleri (tokio runtime icinde cagrilmali): job yukleme + profil secimi.
    /// Donus: yuklenmeye calisilan baslangic is dosyasi (shell I1'i onunla acar).
    pub fn init(&mut self) -> Option<PathBuf> {
        let startup_job = self.startup_job.take();
        if let Some(p) = &startup_job {
            let _ = self.load_job(p);
        }
        match self.startup_profile.take() {
            Some(name) => {
                if self.config.accounts.contains_key(&name) {
                    self.select_profile(&name);
                } else {
                    self.set_error(format!(
                        "'{name}' adında bir Cloudflare hesabı tanımlı değil. Hesaplar (6) ekranından seçin."
                    ));
                }
            }
            // --job verildi, --profile yok: CLI gibi job'un hesabini kullan.
            None => {
                let acc = self.job.as_ref().map(|j| j.job.account.clone());
                match acc {
                    Some(a) if self.config.accounts.contains_key(&a) => self.select_profile(&a),
                    Some(a) if !a.trim().is_empty() => self.set_warn(format!(
                        "İşin hesabı '{a}' tanımlı değil — Hesaplar (6) ekranından bir hesap seçin."
                    )),
                    _ => {
                        // Tek hesap varsa otomatik sec.
                        if self.config.accounts.len() == 1 {
                            if let Some(n) = self.config.accounts.keys().next().cloned() {
                                self.select_profile(&n);
                            }
                        }
                    }
                }
            }
        }
        startup_job
    }

    pub fn apply_running(&self) -> bool {
        self.apply_running
    }

    /// Test yardimcisi: suren uygulama varmis gibi isaretle.
    #[cfg(test)]
    pub(crate) fn set_apply_running_for_test(&mut self, on: bool) {
        self.apply_running = on;
    }

    /// Guncel plan/uygulama nesli (testler ve C ekranlari icin).
    pub fn gen(&self) -> u64 {
        self.gen
    }

    /// Guncel sorgu nesli.
    pub fn query_gen(&self) -> u64 {
        self.query_gen
    }

    /// Bir sorgu suruyor mu?
    pub fn query_running(&self) -> bool {
        self.query_task.is_some()
    }

    // ---------------------------------------------------------------- mesaj satiri

    fn set_status(&mut self, s: impl Into<String>, level: StatusLevel) {
        self.status_seq = self.status_seq.wrapping_add(1);
        self.status = Some(Status {
            text: s.into(),
            level,
            at: Instant::now(),
        });
    }

    pub fn set_info(&mut self, s: impl Into<String>) {
        self.set_status(s, StatusLevel::Info);
    }

    pub fn set_success(&mut self, s: impl Into<String>) {
        self.set_status(s, StatusLevel::Success);
    }

    pub fn set_warn(&mut self, s: impl Into<String>) {
        self.set_status(s, StatusLevel::Warn);
    }

    pub fn set_error(&mut self, s: impl Into<String>) {
        self.set_status(s, StatusLevel::Error);
    }

    /// Yeni kullanici eylemi: kalici uyari/hata mesaji silinir.
    pub fn clear_sticky_status(&mut self) {
        if self.status.as_ref().is_some_and(Status::sticky) {
            self.status = None;
        }
    }

    pub fn on_tick(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        if self
            .status
            .as_ref()
            .is_some_and(|s| !s.sticky() && s.at.elapsed() >= STATUS_TTL)
        {
            self.status = None;
        }
    }

    // ---------------------------------------------------------------- yardimcilar

    pub fn profile_names(&self) -> Vec<String> {
        self.config.accounts.keys().cloned().collect()
    }

    /// Secili hesabin ayar dosyasindaki Account ID'si.
    pub fn profile_account_id(&self) -> Option<String> {
        let p = self.profile.as_deref()?;
        self.config.accounts.get(p)?.account_id.clone()
    }

    /// Secili hesabin dogrulama durumu.
    pub fn profile_verify(&self) -> Option<&VerifyState> {
        self.verify.get(self.profile.as_deref()?)
    }

    /// Secili hesabin token'i taninan ama etkin olmayan bir durumda mi?
    pub fn token_inactive(&self) -> Option<String> {
        match self.profile_verify() {
            Some(VerifyState::Ok(s)) if !crate::cf::is_active_status(s) => Some(s.clone()),
            _ => None,
        }
    }

    fn client_for(&self, profile: &str) -> Result<CfClient, String> {
        let p = self.config.profile(profile).map_err(|e| format!("{e:#}"))?;
        let auth = p.resolve_auth(profile).map_err(|e| format!("{e:#}"))?;
        CfClient::new(auth).map_err(|e| e.to_string())
    }

    fn next_gen(&mut self) -> u64 {
        self.gen += 1;
        self.gen
    }

    /// Progress olaylarini `gen` etiketiyle ana kanala aktaran gonderici.
    fn progress_sender(&self, gen: u64) -> UnboundedSender<Progress> {
        let (ptx, mut prx) = unbounded_channel::<Progress>();
        let tx = self.tx.clone();
        tokio::spawn(async move {
            while let Some(p) = prx.recv().await {
                if tx.send(BgMsg::Progress { gen, p }).is_err() {
                    break;
                }
            }
        });
        ptx
    }

    /// Is dosyasini `app.job`'a yukler (kirli degil). Hata `job_error`'a da yazilir.
    pub fn load_job(&mut self, path: &Path) -> Result<(), String> {
        match Job::load(path) {
            Ok(job) => {
                self.set_info(format!("İş yüklendi: {} ({})", job.name, path.display()));
                self.job = Some(LoadedJob {
                    job,
                    path: Some(path.to_path_buf()),
                    dirty: false,
                });
                self.job_error = None;
                Ok(())
            }
            Err(e) => {
                let m = format!("{e:#}");
                self.set_error(format!("İş dosyası okunamadı: {}", first_line(&m)));
                self.job_error = Some(format!("{}:\n{m}", path.display()));
                Err(m)
            }
        }
    }

    /// W-KAYIT "Kaydetmeden devam et": yuklu isin kaydedilmemis degisiklikleri atilir.
    /// Dosyasi olan is diskteki haline doner (okunamazsa birakilir); hic kaydedilmemis
    /// (dosyasiz) is tamamen birakilir. Boylece ust cubuktaki `*` kalkar ve ayni soru
    /// bir sonraki gezinmede tekrar sorulmaz.
    pub fn discard_unsaved_job(&mut self) {
        let Some(lj) = self.job.as_ref().filter(|j| j.dirty) else {
            return;
        };
        match lj.path.clone() {
            Some(p) => match Job::load(&p) {
                Ok(job) => {
                    self.job = Some(LoadedJob {
                        job,
                        path: Some(p),
                        dirty: false,
                    });
                }
                Err(_) => self.job = None,
            },
            None => self.job = None,
        }
        self.job_error = None;
    }

    /// Secili profil ile override edilmis aktif job.
    pub fn current_effective_job(&self) -> Option<Job> {
        let lj = self.job.as_ref()?;
        let p = self.profile.as_deref()?;
        Some(effective_job(&lj.job, p, self.config.accounts.get(p)))
    }

    /// Yuklu isin verilen hesapla override edilmis hali (onizlemenin hazirlandigi hesap).
    pub fn effective_job_for(&self, profile: &str) -> Option<Job> {
        let lj = self.job.as_ref()?;
        Some(effective_job(
            &lj.job,
            profile,
            self.config.accounts.get(profile),
        ))
    }

    /// Onizleme (geri alma disi) baska bir hesapla hazirlandiysa: (onizlemenin hesabi, secili).
    /// Bu durumda uygulama yapilmaz; onizleme yenilenmelidir.
    pub fn plan_stale(&self) -> Option<(String, String)> {
        let pv = self.plan.as_ref()?;
        if pv.rollback.is_some() {
            return None;
        }
        let now = self.profile.as_deref()?;
        (pv.plan.profile != now).then(|| (pv.plan.profile.clone(), now.to_string()))
    }

    /// Yuklu isin hesabi secili hesaptan farkliysa (isin hesabi, secili).
    pub fn job_mismatch(&self) -> Option<(String, String)> {
        let j = self.job.as_ref()?;
        let p = self.profile.as_ref()?;
        let a = j.job.account.trim();
        (!a.is_empty() && a != p).then(|| (a.to_string(), p.clone()))
    }

    // ---------------------------------------------------------------- arka plan baslaticilar

    /// Hesabi secer ve dogrular.
    pub fn select_profile(&mut self, name: &str) {
        self.profile = Some(name.to_string());
        self.start_verify(name);
    }

    pub fn start_verify(&mut self, name: &str) {
        let client = match self.client_for(name) {
            Ok(c) => c,
            Err(e) => {
                self.verify
                    .insert(name.to_string(), VerifyState::Failed(e.clone()));
                self.set_error(format!("{name}: {}", first_line(&e)));
                return;
            }
        };
        self.verify.insert(name.to_string(), VerifyState::Pending);
        let profile = name.to_string();
        let acc = self
            .config
            .accounts
            .get(name)
            .and_then(|p| p.account_id.clone());
        spawn_watched(
            &self.tx,
            async move { Ok(client.verify_with_account_via(acc.as_deref()).await?) },
            move |r: Result<(String, bool), String>| BgMsg::Verified {
                profile,
                via_account: r.as_ref().map(|x| x.1).unwrap_or(false),
                result: r.map(|x| x.0),
            },
        );
    }

    /// `app.job` icin onizleme (plan) taramasini baslatir. Basarisizsa mesaj satirina yazar, false.
    pub fn start_plan(&mut self) -> bool {
        let Some(profile) = self.profile.clone() else {
            self.set_error("Önce bir Cloudflare hesabı seçin.");
            return false;
        };
        let Some(job) = self.current_effective_job() else {
            self.set_error("Önce bir iş yükleyin ya da oluşturun.");
            return false;
        };
        if let Err(e) = job.validate() {
            self.set_error(format!(
                "İş tanımı geçersiz: {}",
                first_line(&format!("{e:#}"))
            ));
            self.job_error = Some(format!("{e:#}"));
            return false;
        }
        let client = match self.client_for(&profile) {
            Ok(c) => c,
            Err(e) => {
                self.set_error(first_line(&e).to_string());
                return false;
            }
        };
        self.cancel_task();
        let gen = self.next_gen();
        let ptx = self.progress_sender(gen);
        let conc = self.config.concurrency();
        let title = format!("{} @ {}", job.name, profile);
        let profile_name = profile.clone();
        let abort = spawn_watched(
            &self.tx,
            async move { engine::build_plan(&client, &job, &profile, conc, Some(ptx)).await },
            move |result| BgMsg::PlanBuilt { gen, result },
        );
        self.task = Some(abort);
        self.scan_error = None;
        self.scan = Some(ScanState {
            title,
            profile: profile_name,
            ..Default::default()
        });
        self.plan = None;
        self.plan_built_at = None;
        true
    }

    /// Bir run'in geri alma onizlemesini `profile` hesabiyla baslatir.
    pub fn start_rollback(&mut self, run_id: &str, profile: &str) -> bool {
        let client = match self.client_for(profile) {
            Ok(c) => c,
            Err(e) => {
                self.set_error(format!(
                    "Geri alma için '{profile}' hesabı kullanılamıyor: {}",
                    first_line(&e)
                ));
                return false;
            }
        };
        let root = self.config.log_root();
        let unfinished = journal::load_run_summary(&root, run_id)
            .map(|s| s.finished_at.is_none())
            .unwrap_or(false);
        self.cancel_task();
        let gen = self.next_gen();
        let rid = run_id.to_string();
        let prof = profile.to_string();
        let acc = self
            .config
            .accounts
            .get(profile)
            .and_then(|p| p.account_id.clone());
        let ptx = self.progress_sender(gen);
        let abort = spawn_watched(
            &self.tx,
            async move {
                let plan =
                    engine::build_rollback_plan_with(&client, &root, &rid, &prof, Some(&ptx))
                        .await?;
                let job = rollback_job(&plan.job_name, &rid, &prof, acc);
                Ok(Box::new((plan, job)))
            },
            {
                let run_id = run_id.to_string();
                move |result| BgMsg::RollbackBuilt {
                    gen,
                    run_id,
                    result,
                }
            },
        );
        self.task = Some(abort);
        self.scan_error = None;
        self.scan = Some(ScanState {
            title: format!("{run_id} işleminin geri alınması"),
            profile: profile.to_string(),
            rollback_of: Some(run_id.to_string()),
            last_message: unfinished.then(|| {
                "Bu işlem yarım kalmış: sonucu kaydedilmemiş kalemler şu anki duruma göre hesaplanır (? belirsiz)."
                    .to_string()
            }),
            ..Default::default()
        });
        self.plan = None;
        self.plan_built_at = None;
        if unfinished {
            self.set_warn(format!(
                "{run_id} yarım kalmış bir işlem: '? belirsiz' kalemleri dikkatle inceleyin."
            ));
        }
        true
    }

    /// `app.plan`'deki secili kalemleri uygular (Cloudflare'de DEGISTIRIR).
    pub fn start_apply(&mut self) -> bool {
        let Some(pv) = self.plan.as_ref() else {
            return false;
        };
        let plan = pv.plan.clone();
        let total = pv.selected_count();
        if total == 0 {
            self.set_warn("Uygulamak için en az bir satır seçin.");
            return false;
        }
        let profile = plan.profile.clone();
        if let Some((built, now)) = self.plan_stale() {
            self.set_error(format!(
                "Önizleme '{built}' hesabıyla hazırlandı ama seçili hesap '{now}'. Önce önizlemeyi yenileyin."
            ));
            return false;
        }
        let (job, rollback_of) = match &pv.rollback {
            Some(r) => (r.job.clone(), Some(r.of_run.clone())),
            None => match self.effective_job_for(&profile) {
                Some(j) => (j, None),
                None => {
                    self.set_error("İş tanımı yok; önizleme uygulanamaz.");
                    return false;
                }
            },
        };
        let client = match self.client_for(&profile) {
            Ok(c) => c,
            Err(e) => {
                self.set_error(first_line(&e).to_string());
                return false;
            }
        };
        let root = self.config.log_root();
        let conc = self.config.concurrency();
        let gen = self.next_gen();
        let ptx = self.progress_sender(gen);
        let tx2 = self.tx.clone();
        let plan_task = plan.clone();
        let rb = rollback_of.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        self.apply_cancel = Some(cancel.clone());
        let abort = spawn_watched(
            &self.tx,
            async move {
                let mut journal = Journal::start(&root, &profile, &job, &plan_task, rb.as_deref())?;
                let _ = tx2.send(BgMsg::ApplyStarted {
                    gen,
                    run_id: journal.run_id.clone(),
                    run_dir: journal.run_dir.clone(),
                });
                let rep = engine::apply_plan_cancellable(
                    &client,
                    &plan_task,
                    &mut journal,
                    conc,
                    Some(ptx),
                    &cancel,
                )
                .await?;
                // apply_plan summary.json'u kendisi yazar (journal.finish); yazamazsa Err doner.
                let finish_err: Option<String> = None;
                Ok((rep, finish_err))
            },
            move |result| BgMsg::Applied { gen, result },
        );
        self.task = Some(abort);
        self.exit_cancelled = false;
        super::APPLY_CANCELLED.store(false, Ordering::SeqCst);
        self.apply_running = true;
        self.apply = Some(ApplyState::new(plan, rollback_of, total));
        true
    }

    /// Cikmadan guvenli durdurma: yeni kalem baslatilmaz, ucustakiler tamamlanip kaydedilir.
    pub fn stop_apply(&mut self) {
        if let Some(c) = &self.apply_cancel {
            c.store(true, Ordering::SeqCst);
        }
        self.quit_after_apply = false;
        if let Some(a) = &mut self.apply {
            a.stop_requested = true;
        }
        self.set_info("Durduruluyor: süren istek bitince sonuç gösterilecek.");
    }

    /// Suren uygulamayi guvenli iptal eder: yeni kalem baslatilmaz, ucustaki istekler
    /// tamamlanip loglanir, sonra cikilir.
    pub fn cancel_apply_and_quit(&mut self) {
        if let Some(c) = &self.apply_cancel {
            c.store(true, Ordering::SeqCst);
        }
        self.quit_after_apply = true;
        self.set_warn(
            "Durduruluyor: süren istekler bitince program kapanacak (zorla çıkış: tekrar Ctrl+C).",
        );
    }

    /// Zorla cikis (uygulama suruyorsa iptal olarak isaretlenir).
    pub fn force_quit(&mut self) {
        if self.apply_running {
            self.exit_cancelled = true;
            super::APPLY_CANCELLED.store(true, Ordering::SeqCst);
        }
        self.should_quit = true;
    }

    /// SIGTERM/SIGHUP: uygulama suruyorsa guvenli iptal, degilse cikis.
    pub fn on_terminate_signal(&mut self) {
        if self.apply_running && !self.quit_after_apply {
            self.cancel_apply_and_quit();
        } else {
            self.force_quit();
        }
    }

    /// Plan/rollback taramasini iptal eder (uygulama SURERKEN cagrilmaz).
    pub fn cancel_task(&mut self) {
        if self.apply_running {
            return;
        }
        if let Some(t) = self.task.take() {
            t.abort();
        }
        // Gecikmeli mesajlari gecersiz kil
        self.gen += 1;
        self.scan = None;
    }

    /// Salt okuma sorgusu baslatir (onceki sorgu iptal edilir). Donus: sorgu nesli (0 = baslamadi).
    pub fn start_query(&mut self, q: QueryKind) -> u64 {
        let Some(profile) = self.profile.clone() else {
            self.set_error("Önce bir Cloudflare hesabı seçin.");
            return 0;
        };
        let client = match self.client_for(&profile) {
            Ok(c) => c,
            Err(e) => {
                self.set_error(first_line(&e).to_string());
                return 0;
            }
        };
        self.cancel_query();
        self.query_gen += 1;
        let gen = self.query_gen;
        let conc = self.config.concurrency();
        let tx = self.tx.clone();
        let progress = move |done: usize, total: usize| {
            let _ = tx.send(BgMsg::QueryProgress { gen, done, total });
        };
        self.query_ctx = Some((
            profile,
            match &q {
                QueryKind::Zones { account_id } | QueryKind::ZonesMx { account_id } => {
                    account_id.clone()
                }
                QueryKind::Records(r) => r.account_id.clone(),
                QueryKind::Accounts => None,
            },
        ));
        self.query_progress = None;
        let abort = spawn_watched(
            &self.tx,
            async move {
                Ok(match q {
                    QueryKind::Accounts => QueryResult::Accounts(client.list_accounts().await?),
                    QueryKind::Zones { account_id } => QueryResult::Zones(
                        query::list_zones_sorted(&client, account_id.as_deref()).await?,
                    ),
                    QueryKind::ZonesMx { account_id } => {
                        let zones =
                            query::list_zones_sorted(&client, account_id.as_deref()).await?;
                        QueryResult::ZonesMx(query::zones_mx(&client, &zones, conc, progress).await)
                    }
                    QueryKind::Records(r) => QueryResult::Records(
                        query::search_records(&client, &r, conc, progress).await?,
                    ),
                })
            },
            move |result| BgMsg::Query { gen, result },
        );
        self.query_task = Some(abort);
        gen
    }

    /// Suren sorguyu iptal eder; gec gelen sonuclar yok sayilir.
    pub fn cancel_query(&mut self) {
        if let Some(t) = self.query_task.take() {
            t.abort();
        }
        self.query_gen += 1;
        self.query_progress = None;
    }

    // ---------------------------------------------------------------- dosya islemleri

    /// Hesabi ayar dosyasina yazar (ayni ad varsa uzerine; dogrudan token varsa izin 600).
    pub fn save_config_profile(&mut self, name: &str, p: AccountProfile) -> Result<(), String> {
        let mut cfg = self.config.clone();
        cfg.accounts.insert(name.to_string(), p);
        cfg.save(&self.config_path).map_err(|e| {
            format!(
                "Ayar dosyası kaydedilemedi: {}",
                first_line(&format!("{e:#}"))
            )
        })?;
        self.config = cfg;
        Ok(())
    }

    /// `app.job`'u TOML olarak yazar. Var olan BASKA bir dosyanin uzerine yazilmaz
    /// (isin kendi dosyasi sormadan guncellenir). Klasor yoksa olusturulur.
    pub fn save_job(&mut self, path: &Path) -> Result<(), String> {
        let Some(lj) = &self.job else {
            return Err("Kaydedilecek iş yok.".into());
        };
        let own = lj.path.as_deref() == Some(path);
        let s = lj
            .job
            .to_toml()
            .map_err(|e| format!("İş TOML'a çevrilemedi: {e:#}"))?;
        write_new_file(path, &s, own)?;
        if let Some(lj) = &mut self.job {
            lj.path = Some(path.to_path_buf());
            lj.dirty = false;
        }
        self.set_success(format!("Kaydedildi: {}", path.display()));
        Ok(())
    }

    /// JSON'u YENI dosyaya yazar (var olan dosyanin uzerine yazmaz).
    pub fn write_json_new(&mut self, path: &Path, v: &serde_json::Value) -> Result<(), String> {
        let s = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
        write_new_file(path, &s, false)?;
        self.set_success(format!("Kaydedildi: {}", path.display()));
        Ok(())
    }

    /// Onizlemenin tamami (JSON) — CLI `plan --json` ile ayni bicim.
    pub fn plan_json(&self) -> Option<serde_json::Value> {
        serde_json::to_value(&self.plan.as_ref()?.plan).ok()
    }

    /// Ornek (yorumlu) is dosyasi yazar (CLI `job new --out [--force]`).
    pub fn write_example_job(&mut self, path: &Path, force: bool) -> Result<(), String> {
        write_new_file(path, query::JOB_TEMPLATE, force)?;
        self.set_success(format!("Örnek iş dosyası yazıldı: {}", path.display()));
        Ok(())
    }

    // ---------------------------------------------------------------- arka plan mesajlari

    /// Mesaji isler (durum guncelleme, `gen` filtresi). Donus: mesaj guncel mi (ekrana iletilsin mi)?
    pub fn on_bg(&mut self, msg: &BgMsg) -> bool {
        match msg {
            BgMsg::Verified {
                profile,
                result,
                via_account,
            } => {
                self.verified_via_account
                    .insert(profile.clone(), *via_account && result.is_ok());
                let st = match result {
                    Ok(s) => {
                        if !crate::cf::is_active_status(s) {
                            self.set_warn(format!(
                                "{profile}: token tanınıyor ama etkin değil ('{s}') — önizleme ve uygulama başarısız olur."
                            ));
                        } else {
                            self.set_success(format!("{profile}: bağlantı başarılı ({s})."));
                        }
                        VerifyState::Ok(s.clone())
                    }
                    Err(e) => {
                        self.set_error(format!("{profile} doğrulanamadı: {}", first_line(e)));
                        VerifyState::Failed(e.clone())
                    }
                };
                self.verify.insert(profile.clone(), st);
                self.verified_at.insert(profile.clone(), chrono::Utc::now());
                true
            }
            BgMsg::Progress { gen, p } if *gen == self.gen => {
                self.on_progress(p.clone());
                true
            }
            BgMsg::PlanBuilt { gen, result } if *gen == self.gen => {
                self.task = None;
                self.scan = None;
                match result {
                    Ok(plan) => {
                        self.plan = Some(PlanView::new(plan.clone(), None));
                        self.plan_built_at = Some(Instant::now());
                    }
                    Err(e) => {
                        self.set_error(format!("Önizleme hazırlanamadı: {}", first_line(e)));
                        self.job_error = Some(e.clone());
                        self.scan_error = Some(e.clone());
                    }
                }
                true
            }
            BgMsg::RollbackBuilt {
                gen,
                run_id,
                result,
            } if *gen == self.gen => {
                self.task = None;
                self.scan = None;
                match result {
                    Ok(b) => {
                        let (plan, job) = (b.0.clone(), b.1.clone());
                        self.plan = Some(PlanView::new(
                            plan,
                            Some(RollbackCtx {
                                of_run: run_id.clone(),
                                job,
                            }),
                        ));
                        self.plan_built_at = Some(Instant::now());
                    }
                    Err(e) => {
                        self.set_error(format!(
                            "Geri alma önizlemesi hazırlanamadı: {}",
                            first_line(e)
                        ));
                        self.scan_error = Some(e.clone());
                    }
                }
                true
            }
            BgMsg::ApplyStarted {
                gen,
                run_id,
                run_dir,
            } if *gen == self.gen => {
                if let Some(a) = &mut self.apply {
                    a.run_id = Some(run_id.clone());
                    a.run_dir = Some(run_dir.clone());
                }
                true
            }
            BgMsg::Applied { gen, result } if *gen == self.gen => {
                self.on_applied(result);
                true
            }
            BgMsg::QueryProgress { gen, done, total } if *gen == self.query_gen => {
                self.query_progress = Some((*done, *total));
                true
            }
            BgMsg::Query { gen, result } if *gen == self.query_gen => {
                self.query_task = None;
                self.query_progress = None;
                let ctx = self.query_ctx.take();
                if let (Ok(r), Some((profile, account_id))) = (result, ctx) {
                    match r {
                        QueryResult::Zones(z) => {
                            self.zone_cache = Some(ZoneCache {
                                profile,
                                account_id,
                                zones: z.clone(),
                                at: Instant::now(),
                            })
                        }
                        QueryResult::Records(r) => self.last_records = Some((*gen, r.clone())),
                        QueryResult::ZonesMx(z) => {
                            self.zone_cache = Some(ZoneCache {
                                profile: profile.clone(),
                                account_id: account_id.clone(),
                                zones: z.iter().map(|x| x.zone.clone()).collect(),
                                at: Instant::now(),
                            });
                            self.mx_cache = Some(MxCache {
                                profile,
                                account_id,
                                zones: z.clone(),
                                at: Instant::now(),
                            });
                        }
                        _ => {}
                    }
                }
                true
            }
            // eski gen
            BgMsg::Progress { .. }
            | BgMsg::PlanBuilt { .. }
            | BgMsg::RollbackBuilt { .. }
            | BgMsg::ApplyStarted { .. }
            | BgMsg::Applied { .. }
            | BgMsg::QueryProgress { .. }
            | BgMsg::Query { .. } => false,
        }
    }

    fn on_applied(&mut self, result: &Result<(ApplyReport, Option<String>), String>) {
        self.task = None;
        self.apply_running = false;
        self.apply_cancel = None;
        if let Some(a) = &mut self.apply {
            a.finished = true;
            match result {
                Ok((rep, finish_err)) => {
                    a.ok = rep.ok;
                    a.failed = rep.failed;
                    a.done = a.done.max(rep.results.len());
                    a.run_id = Some(rep.run_id.clone());
                    // Progress kacirilmissa sonuclari rapordan tamamla
                    for r in &rep.results {
                        if !a.results.iter().any(|(i, _, _)| *i == r.index) {
                            a.results.push((r.index, r.ok, r.message.clone()));
                        }
                    }
                    if let Some(fe) = finish_err {
                        a.error = Some(format!("summary.json yazılamadı: {fe}"));
                    }
                }
                Err(e) => a.error = Some(e.clone()),
            }
        }
        let (ok, failed, err, cancelled) = self
            .apply
            .as_ref()
            .map(|a| (a.ok, a.failed, a.error.clone(), a.cancelled()))
            .unwrap_or_default();
        // Cikis kodu 130 yalniz program bu uygulama yarida kesildigi icin kapaniyorsa:
        // uygulama icindeki [ Durdur ] (cikmadan) sonraki kapanislari "yarıda kesildi" yapmaz.
        if cancelled > 0 && self.quit_after_apply {
            self.exit_cancelled = true;
            super::APPLY_CANCELLED.store(true, Ordering::SeqCst);
        }
        match err {
            Some(e) => self.set_error(format!("Uygulama: {}", first_line(&e))),
            None if cancelled > 0 => self.set_warn(format!(
                "Durduruldu: {ok} uygulandı, {} başarısız, {cancelled} uygulanmadı.",
                failed.saturating_sub(cancelled)
            )),
            None if failed > 0 => {
                self.set_warn(format!("Bitti: {ok} başarılı, {failed} başarısız."))
            }
            None => self.set_success(format!("Bitti: {ok} değişiklik uygulandı.")),
        }
        if self.quit_after_apply {
            self.should_quit = true;
        }
    }

    fn on_progress(&mut self, p: Progress) {
        match p {
            Progress::ZonesListed { total } => {
                if let Some(s) = &mut self.scan {
                    s.total = Some(total);
                }
            }
            Progress::ZoneScanned {
                zone,
                done,
                total,
                matched,
            } => {
                if let Some(s) = &mut self.scan {
                    s.done = done;
                    s.total = Some(total);
                    if matched {
                        s.matched += 1;
                    }
                    s.recent.push_back((zone, matched));
                    while s.recent.len() > RECENT_CAP {
                        s.recent.pop_front();
                    }
                }
            }
            Progress::ApplyStarted { total } => {
                if let Some(a) = &mut self.apply {
                    a.total = total;
                }
            }
            Progress::ItemApplied {
                index,
                done,
                total,
                ok,
                message,
            } => {
                if let Some(a) = &mut self.apply {
                    // Applied'dan sonra gelen gec olay ya da tekrar: sayaclari bozmasin.
                    if a.finished || a.results.iter().any(|(i, _, _)| *i == index) {
                        return;
                    }
                    a.done = done;
                    a.total = total;
                    if ok {
                        a.ok += 1;
                    } else {
                        a.failed += 1;
                    }
                    a.results.push((index, ok, message));
                }
            }
            Progress::Message(m) => {
                if let Some(a) = &mut self.apply {
                    if !a.finished {
                        a.last_message = Some(m);
                        return;
                    }
                }
                if let Some(s) = &mut self.scan {
                    s.last_message = Some(m);
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::plan_view::tests::sample_plan;
    use crate::tui::testkit::test_app;

    /// Başarılı hesap testi sonuç iletisi yazar ("test ediliyor…" ekranda kalmaz).
    #[test]
    fn verify_success_sets_result_message() {
        let mut a = test_app();
        a.set_info("'ornek' test ediliyor…");
        a.on_bg(&BgMsg::Verified {
            profile: "ornek".into(),
            result: Ok("active".into()),
            via_account: false,
        });
        let st = a.status.as_ref().unwrap().text.clone();
        assert!(st.contains("bağlantı başarılı"), "{st}");
    }

    fn applied(gen: u64, results: Vec<(usize, bool, &str)>) -> BgMsg {
        let ok = results.iter().filter(|r| r.1).count();
        let failed = results.len() - ok;
        BgMsg::Applied {
            gen,
            result: Ok((
                ApplyReport {
                    run_id: "r".into(),
                    results: results
                        .into_iter()
                        .map(|(index, ok, m)| engine::ItemResult {
                            index,
                            ok,
                            message: m.into(),
                            result: None,
                        })
                        .collect(),
                    ok,
                    failed,
                },
                None,
            )),
        }
    }

    #[test]
    fn late_item_progress_after_applied_is_ignored() {
        let mut app = test_app();
        app.gen = 3;
        app.apply = Some(ApplyState::new(sample_plan(), None, 1));
        app.apply_running = true;
        assert!(app.on_bg(&applied(3, vec![(0, true, "ok")])));
        app.on_bg(&BgMsg::Progress {
            gen: 3,
            p: Progress::ItemApplied {
                index: 0,
                done: 1,
                total: 1,
                ok: true,
                message: "ok".into(),
            },
        });
        let a = app.apply.as_ref().unwrap();
        assert_eq!((a.ok, a.failed, a.results.len()), (1, 0, 1));
        assert!(!app.apply_running());
    }

    #[test]
    fn cancelled_apply_quits_when_requested_and_marks_cancel() {
        let mut app = test_app();
        app.gen = 7;
        app.apply_running = true;
        app.apply = Some(ApplyState::new(sample_plan(), None, 2));
        app.cancel_apply_and_quit();
        assert!(app.quit_after_apply && !app.should_quit);
        app.on_bg(&applied(
            7,
            vec![(0, true, "ok"), (1, false, engine::CANCELLED_MSG)],
        ));
        assert!(app.should_quit);
        assert!(app.exit_cancelled);
        assert!(crate::tui::apply_was_cancelled());
        assert_eq!(app.apply.as_ref().unwrap().cancelled(), 1);
    }

    #[test]
    fn stop_apply_does_not_quit() {
        let mut app = test_app();
        app.gen = 2;
        app.apply_running = true;
        app.apply = Some(ApplyState::new(sample_plan(), None, 2));
        app.stop_apply();
        assert!(!app.quit_after_apply);
        assert!(app.apply.as_ref().unwrap().stop_requested);
        app.on_bg(&applied(
            2,
            vec![(0, true, "ok"), (1, false, engine::CANCELLED_MSG)],
        ));
        assert!(!app.should_quit, "Durdur (cikmadan) programi kapatmamali");
        assert!(app.apply.as_ref().unwrap().finished);
        // Sonraki (bosta) kapanis "yarıda kesildi" / cikis kodu 130 olmamali.
        assert!(!app.exit_cancelled);
    }

    #[test]
    fn stale_progress_ignored_and_status_expires() {
        let mut app = test_app();
        app.scan = Some(ScanState::default());
        app.gen = 5;
        assert!(!app.on_bg(&BgMsg::Progress {
            gen: 4,
            p: Progress::ZonesListed { total: 9 },
        }));
        assert_eq!(app.scan.as_ref().unwrap().total, None);
        app.on_bg(&BgMsg::Progress {
            gen: 5,
            p: Progress::ZoneScanned {
                zone: "a.com".into(),
                done: 1,
                total: 9,
                matched: true,
            },
        });
        let s = app.scan.as_ref().unwrap();
        assert_eq!(
            (s.done, s.total, s.matched, s.recent.len()),
            (1, Some(9), 1, 1)
        );

        // Bilgi 8 sn sonra silinir; hata kalicidir (yeni eylemle silinir).
        app.set_info("x");
        app.status.as_mut().unwrap().at = Instant::now() - STATUS_TTL - Duration::from_millis(1);
        app.on_tick();
        assert!(app.status.is_none());
        app.set_error("y");
        app.status.as_mut().unwrap().at = Instant::now() - STATUS_TTL - Duration::from_millis(1);
        app.on_tick();
        assert!(app.status.is_some());
        app.clear_sticky_status();
        assert!(app.status.is_none());
    }

    #[test]
    fn scan_cancel_invalidates_late_results() {
        let mut app = test_app();
        app.scan = Some(ScanState::default());
        let g = app.gen;
        app.cancel_task();
        assert!(app.scan.is_none());
        assert!(app.gen > g);
        // eski gen'li sonuc yok sayilir
        assert!(!app.on_bg(&BgMsg::PlanBuilt {
            gen: g,
            result: Ok(sample_plan()),
        }));
        assert!(app.plan.is_none());
        // guncel gen'li sonuc plani kurar
        let g2 = app.gen;
        assert!(app.on_bg(&BgMsg::PlanBuilt {
            gen: g2,
            result: Ok(sample_plan()),
        }));
        assert_eq!(app.plan.as_ref().unwrap().selected_count(), 3);
        assert!(app.plan_built_at.is_some());
    }

    #[test]
    fn query_gen_filters_and_fills_cache() {
        let mut app = test_app();
        app.query_gen = 4;
        app.query_ctx = Some(("ornek".into(), None));
        let z = Zone {
            id: "z1".into(),
            name: "a.com".into(),
            status: "active".into(),
            account: None,
        };
        assert!(!app.on_bg(&BgMsg::Query {
            gen: 3,
            result: Ok(QueryResult::Zones(vec![z.clone()])),
        }));
        assert!(app.zone_cache.is_none());
        assert!(app.on_bg(&BgMsg::QueryProgress {
            gen: 4,
            done: 1,
            total: 2
        }));
        assert_eq!(app.query_progress, Some((1, 2)));
        assert!(app.on_bg(&BgMsg::Query {
            gen: 4,
            result: Ok(QueryResult::Zones(vec![z])),
        }));
        let c = app.zone_cache.as_ref().unwrap();
        assert_eq!((c.profile.as_str(), c.zones.len()), ("ornek", 1));
        app.cancel_query();
        assert_eq!(app.query_gen(), 5);
    }

    #[test]
    fn effective_job_overrides_account() {
        let mut j = Job {
            name: "x".into(),
            description: None,
            account: "eski".into(),
            account_id: Some("acc-eski".into()),
            zones: ZoneSelector::default(),
            rules: vec![],
        };
        let prof = AccountProfile {
            account_id: Some("acc-yeni".into()),
            ..Default::default()
        };
        // CLI ile ayni: job.account_id > profil account_id (kisit profil degisince dusmez).
        let e = effective_job(&j, "yeni", Some(&prof));
        assert_eq!(e.account, "yeni");
        assert_eq!(e.account_id.as_deref(), Some("acc-eski"));
        let e2 = effective_job(&j, "eski", Some(&prof));
        assert_eq!(e2.account_id.as_deref(), Some("acc-eski"));
        // Job'da account_id yoksa profilinki; profilde de yoksa None.
        j.account_id = None;
        let e3 = effective_job(&j, "yeni", Some(&prof));
        assert_eq!(e3.account_id.as_deref(), Some("acc-yeni"));
        let e4 = effective_job(&j, "yeni", Some(&AccountProfile::default()));
        assert_eq!(e4.account_id, None);
        assert!(!auth_source("ornek-hesap", &AccountProfile::default()).contains("***"));
        assert!(
            auth_source("ornek-hesap-tui-test", &AccountProfile::default())
                .contains("CF_API_TOKEN_ORNEK_HESAP_TUI_TEST")
        );
        let secret = AccountProfile {
            api_token: Some("SIRRR".into()),
            ..Default::default()
        };
        assert!(!auth_source("p", &secret).contains("SIRRR"));
    }

    #[test]
    fn job_files_found() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.toml"), "").unwrap();
        std::fs::write(dir.path().join("a.toml"), "").unwrap();
        std::fs::write(dir.path().join("c.txt"), "").unwrap();
        let files = scan_job_files(&[dir.path().to_path_buf(), dir.path().to_path_buf()]);
        let names: Vec<_> = files
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap())
            .collect();
        assert_eq!(names, vec!["a.toml", "b.toml"]);
        assert_eq!(slug("DMARC Standart!"), "dmarc-standart");
        assert_eq!(slug("a  b"), "a-b");
        assert_eq!(slug("!!"), "job");
    }

    #[test]
    fn file_writes_never_overwrite_foreign_files() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = test_app();
        app.job = Some(LoadedJob {
            job: rollback_job("x", "r", "ornek", None),
            path: None,
            dirty: true,
        });
        let p = dir.path().join("jobs").join("x.toml");
        app.save_job(&p).unwrap();
        assert!(!app.job.as_ref().unwrap().dirty);
        // Isin kendi dosyasi sormadan guncellenir
        app.save_job(&p).unwrap();
        // Baska var olan dosya: reddedilir
        let other = dir.path().join("baska.toml");
        std::fs::write(&other, "").unwrap();
        assert!(app.save_job(&other).unwrap_err().contains("zaten var"));
        // JSON: yeni dosya
        let jp = dir.path().join("plan.json");
        app.write_json_new(&jp, &serde_json::json!({"a": 1}))
            .unwrap();
        assert!(app.write_json_new(&jp, &serde_json::json!({})).is_err());
        // Ornek is: force ile uzerine yazar
        let ex = dir.path().join("ornek.toml");
        app.write_example_job(&ex, false).unwrap();
        assert!(app.write_example_job(&ex, false).is_err());
        app.write_example_job(&ex, true).unwrap();
        Job::load(&ex).unwrap();
    }

    #[test]
    fn job_mismatch_detected() {
        let mut app = test_app();
        assert!(app.job_mismatch().is_none());
        app.profile = Some("ornek".into());
        app.job = Some(LoadedJob {
            job: rollback_job("x", "r", "musteri-x", None),
            path: None,
            dirty: false,
        });
        assert_eq!(
            app.job_mismatch(),
            Some(("musteri-x".to_string(), "ornek".to_string()))
        );
    }

    #[tokio::test]
    async fn spawn_watched_reports_errors_panics_and_skips_abort() {
        let (tx, mut rx) = unbounded_channel();
        let wrap = |result: Result<String, String>| BgMsg::Verified {
            profile: "p".into(),
            result,
            via_account: false,
        };
        spawn_watched(&tx, async { Ok("active".to_string()) }, wrap);
        spawn_watched(
            &tx,
            async { Err::<String, _>(anyhow::anyhow!("401 yetkisiz")) },
            wrap,
        );
        spawn_watched(&tx, async { panic!("bum") }, wrap);
        let ab = spawn_watched(
            &tx,
            async {
                tokio::time::sleep(Duration::from_secs(60)).await;
                Ok("gec".to_string())
            },
            wrap,
        );
        ab.abort();
        let mut got = vec![];
        for _ in 0..3 {
            match tokio::time::timeout(Duration::from_secs(5), rx.recv())
                .await
                .unwrap()
                .unwrap()
            {
                BgMsg::Verified { result, .. } => got.push(result),
                other => panic!("{other:?}"),
            }
        }
        got.sort_by_key(|r| format!("{r:?}"));
        assert!(got.contains(&Ok("active".to_string())));
        assert!(got.iter().any(|r| matches!(r, Err(e) if e.contains("401"))));
        assert!(got
            .iter()
            .any(|r| matches!(r, Err(e) if e.contains("coktu") && e.contains("bum"))));
        // iptal edilen gorev mesaj uretmez
        assert!(tokio::time::timeout(Duration::from_millis(200), rx.recv())
            .await
            .is_err());
    }

    #[test]
    fn startup_job_selects_job_account() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("acc.toml");
        std::fs::write(
            &path,
            "name = \"acc\"\naccount = \"ornek\"\naccount_id = \"acc1\"\n",
        )
        .unwrap();
        let mut cfg = Config::default();
        for (n, id) in [("musteri-x", "acc-mx"), ("ornek", "acc1")] {
            cfg.accounts.insert(
                n.into(),
                AccountProfile {
                    api_token_env: Some(format!("CF_TOKEN_TEST_{}", n.replace('-', "_"))),
                    account_id: Some(id.into()),
                    ..Default::default()
                },
            );
        }
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let (mut app, _rx) = App::new(TuiOptions {
                config: cfg,
                config_path: dir.path().join("config.toml"),
                job_path: Some(path.clone()),
                profile: None,
            });
            assert_eq!(app.init(), Some(path.clone()));
            // Alfabetik ilk profil (musteri-x) degil, job'un hesabi secilir.
            assert_eq!(app.profile.as_deref(), Some("ornek"));
            // Baska hesaba gecince effective job: job'daki account_id korunur (CLI kurali).
            app.profile = Some("musteri-x".into());
            let e = app.current_effective_job().unwrap();
            assert_eq!(e.account, "musteri-x");
            assert_eq!(e.account_id.as_deref(), Some("acc1"));
            assert!(app.job_mismatch().is_some());
        });
    }
}
