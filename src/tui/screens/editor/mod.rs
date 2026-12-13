//! E1 — İş düzenleyici (serbest kural düzenleyici). Spesifikasyon §3.
//!
//! v1 sihirbazının (S1–S5) yerini alan TEK ekran. İş = sıralı kurallar; kural = EĞER (kapsam,
//! koşullar) İSE (eylemler). Hiçbir alan kilitli değildir: başlangıç noktaları yalnızca bir kural
//! ekler, her parça sonradan değişir, geçersiz değer de taslakta tutulur (`✗`).
//!
//! - Yerleşim (§3.3): `Narrow` kural şeridi + kural paneli + canlı özet; `Medium` solda Kurallar
//!   tablosu; `Wide` üç sütun + altta Canlı deneme paneli.
//! - Görünümler: Cümle ([`sentence_view`]), Tablo ([`table_view`]), Canlı ([`live_view`]),
//!   TOML ([`toml_view`]); İş sekmesi ([`job_tab`]).
//! - Pencereler ([`popups`]) ekranın kendi durumudur; yürüyüş (§3.7) boş parçaların pencerelerini
//!   sırayla açar.
//! - Doğrulama iki katmanlı: `draft::check()` (parça düzeyi, öneri düğmeleri) + `Job::issues()`.
//! - Canlı deneme ([`live`]) yalnızca okunmuş kayıtlarla ve izinle (W-ONBELLEK); ağa yazan istek
//!   yoktur, önbellek diske yazılmaz.
//!
//! Giriş: `Target::Editor(EditorStart)`. Ctrl+Z/Y → [`Editor::undo`]/[`Editor::redo`], Alt+↑↓ →
//! [`Editor::move_focused`], F5 → Cümle ⇄ Canlı; hepsinin görünür karşılıkları da vardır (İş
//! sekmesi `[Taslakta geri]`/`[İleri]`, `[↑][↓]`, satır menüsü, `Canlı` sekmesi).

pub mod forms;
pub mod job_tab;
pub mod live;
pub mod live_view;
pub mod popups;
pub mod sentence_view;
pub mod state;
pub mod suggest;
pub mod table_view;
#[cfg(test)]
pub mod tests;
pub mod toml_view;

use std::collections::BTreeSet;
use std::path::PathBuf;

use ratatui::layout::Rect;
use ratatui::Frame;

use crate::job::{Job, MatchMode, OnDuplicates, OnMissing, Quantifier};
use crate::tui::action::{
    Action, AskSpec, EditorStart, FilePurpose, FileSpec, ModalKind, Nav, Prefill, ScanPurpose,
    Target,
};
use crate::tui::app::{slug, App, BgMsg, LoadedJob, QueryKind, QueryResult};
use crate::tui::draft::{
    self, check, ActDraft, ActField, ActKind, CheckCtx, ChipId, CondDraft, CondField, DraftIssue,
    Fix, JobDraft, JobField, Level, RowRef, RuleDraft,
};
use crate::tui::hit::{ButtonId, FieldId, HitMap, HitTarget, ListId};
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::templates::{self, StartPoint};
use crate::tui::text::rule_text::{self, SentCtx, Sentence, FIX_IDS};
use crate::tui::widgets::check_list::ListCursor;
use crate::tui::widgets::sentence::{ChipState, Piece};
use crate::tui::widgets::SizeClass;

use live::{LiveResult, RecordCache};
use popups::choice::{Choice, ChoiceTarget, Item};
use popups::consent::{ConsentPop, C_ALL, C_LATER, C_SCOPE};
use popups::scope::ScopePop;
use popups::settings::SettingsPop;
use popups::text::{StarFix, Sugg, TextKind, TextPop, TextTarget};
use popups::{PopResult, Popup};
use state::{act_walk_after_kind, needs_select_after_content, Focus, Undo, View};

// ---------------------------------------------------------------------- kimlikler

pub const STRIP: ListId = ListId("ed.strip");
pub const VIEWS: ListId = ListId("ed.views");
pub const START: ListId = ListId("ed.start");
pub const RULES: ListId = ListId("ed.rules");
pub const LEFT: ListId = ListId("ed.left");
pub const LIVE: ListId = ListId("ed.live");
pub const LIVE_VIEW: ListId = ListId("ed.live.view");
pub const TOML: ListId = ListId("ed.toml");
pub const TCOND: ListId = ListId("ed.tcond");
pub const TACT: ListId = ListId("ed.tact");
pub const SENT: FieldId = FieldId("ed.sent");
pub const JOBSENT: FieldId = FieldId("ed.jobsent");
pub const TOPSENT: FieldId = FieldId("ed.topsent");
pub const TITLE: FieldId = FieldId("ed.title");

pub const B_PREVIEW: ButtonId = ButtonId("ed.preview");
pub const B_SAVE: ButtonId = ButtonId("ed.save");
pub const B_ADD: ButtonId = ButtonId("ed.addrule");
pub const B_ADD_TAB: ButtonId = ButtonId("ed.addrule.tab");
pub const B_START: ButtonId = ButtonId("ed.startpoint");
pub const B_BACK: ButtonId = ButtonId("ed.back");
pub const B_INSERT: ButtonId = ButtonId("ed.insert");

pub const E_COND: ButtonId = ButtonId("ed.e.cond");
pub const E_ACT: ButtonId = ButtonId("ed.e.act");
pub const E_COPY: ButtonId = ButtonId("ed.e.copy");
pub const E_DEL: ButtonId = ButtonId("ed.e.del");
pub const E_UP: ButtonId = ButtonId("ed.e.up");
pub const E_DOWN: ButtonId = ButtonId("ed.e.down");
pub const E_TOGGLE: ButtonId = ButtonId("ed.e.toggle");
pub const E_SAVEAS: ButtonId = ButtonId("ed.e.saveas");
pub const E_EXAMPLE: ButtonId = ButtonId("ed.e.example");
pub const E_UNDO: ButtonId = ButtonId("ed.e.undo");
pub const E_REDO: ButtonId = ButtonId("ed.e.redo");
pub const E_READ: ButtonId = ButtonId("ed.e.read");
pub const E_ALLRULES: ButtonId = ButtonId("ed.e.allrules");
pub const E_TOMLALL: ButtonId = ButtonId("ed.e.tomlall");
pub const E_STOP: ButtonId = ButtonId("ed.e.stop");
pub const E_ZONES: ButtonId = ButtonId("ed.e.zones");
pub const S_PICK_ACCID: ButtonId = ButtonId("ed.s.pickaccid");
pub const S_READ: ButtonId = ButtonId("ed.s.read");

/// Yeni değer penceresindeki "her kayıt için" önerisi (Tamam'dan sonra mesajla).
const MSG_POPUP: &str = "Tamam yalnızca taslağı değiştirir; DNS'e dokunmaz.";

/// İş adı penceresinden sonra devam edilecek akış.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterName {
    Save,
    Preview,
}

/// Varsayılan (hiç verilmemiş) iş adı mı?
fn default_job_name(n: &str) -> bool {
    let n = n.trim();
    n.is_empty() || n == "yeni-is"
}

/// Kayıt önbelleği okuma adımı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheStep {
    Idle,
    Zones { gen: u64, scope_only: bool },
    Records { gen: u64, scope_only: bool },
}

/// Son çizimin geometrisi (fare ve ↑↓ parça gezintisi).
#[derive(Debug, Clone, Default)]
pub struct Geo {
    /// (parça, mutlak dikdörtgen) — görünür parçalar.
    pub chips: Vec<(ChipId, Rect)>,
    /// Kural panelinin iç alanı.
    pub inner: Rect,
    /// İçerik alanı (pencereler buraya yerleşir).
    pub content: Rect,
    /// Panel taşıyor mu (hata satırları yalnız odaktaki satırda)?
    pub overflow: bool,
    /// Son çizimde cümle hangi satırla kısıtlandı (taşmada); öneri düğmeleri aynı cümleyi kurar.
    pub only_row: Option<RowRef>,
    pub size: Option<SizeClass>,
}

/// E1 ekranı.
pub struct Editor {
    start: Option<EditorStart>,
    pub draft: JobDraft,
    saved_fp: String,
    pub path: Option<PathBuf>,
    pub is_new: bool,
    base_dirty: bool,
    committed: Option<String>,
    /// 0 = İş sekmesi; i+1 = kural i.
    pub tab: usize,
    pub view: View,
    pub focus: Focus,
    pub popup: Option<Popup>,
    /// Yürüyüş: sırayla açılacak parçalar (`walk_rule` kuralında).
    pub walk: Vec<ChipId>,
    walk_rule: usize,
    /// Yeni eylem yürüyüşü (tür seçildikten sonra adımlar eklenir).
    walk_new_act: Option<usize>,
    pub undo: Undo,
    pub issues: Vec<DraftIssue>,
    issues_key: String,
    pub start_cur: ListCursor,
    pub rules_cur: ListCursor,
    pub left_cur: ListCursor,
    pub scroll: u16,
    pub toml_cur: ListCursor,
    pub toml_all: bool,
    /// Tablo görünümü: (satır, sütun); satırlar önce koşullar sonra eylemler.
    pub tcell: (usize, usize),
    pub tcond_cur: ListCursor,
    pub tact_cur: ListCursor,
    pub live_all: bool,
    pub live_cur: ListCursor,
    pub live_only: Option<BTreeSet<String>>,
    live_key: String,
    /// Son canlı deneme sonuçları (anahtar → sonuç): kurallar arasında gezinmek yeniden
    /// hesaplatmaz.
    live_memo: Vec<(String, LiveResult)>,
    pub live_res: Option<LiveResult>,
    pub cache: Option<RecordCache>,
    pub cache_step: CacheStep,
    /// İzin verildikten sonra açılacak pencere (öneri isteği).
    after_cache: Option<(usize, ChipId)>,
    last_type: String,
    pub geo: Geo,
    /// Tüm ayarlar'dan açılan pencere kapanınca Tüm ayarlar yeniden açılır.
    reopen_settings: Option<(usize, RowRef, usize)>,
    pending_account_change: bool,
    awaiting_pick: Option<Option<String>>,
    zones_q: u64,
    /// `+ Koşul`/`+ Eylem` ile eklenen satırın ilk penceresi açık: Vazgeç eklemeyi geri alır.
    walk_added: bool,
    /// Açılan W-DOSYA işi kaydetmek için mi (örnek dosya yazmak değil)?
    pending_file_save: bool,
    /// İş adı sorulduktan sonra yapılacak iş.
    after_name: Option<AfterName>,
    /// Son çizimde kabuk penceresi (W-DOSYA, W-KAYIT …) açık ya da odak düğme çubuğundaydı:
    /// panel odak kenarı (`┏`) çizilmez (ekranda tek odak).
    shell_overlay: bool,
}

/// E1'i başlatır (`New` = başlangıç noktası listesi ya da ön dolu kural; `EditLoaded` /
/// `CopyLoaded` = `app.job`).
pub fn new(start: EditorStart) -> Box<dyn Screen> {
    Box::new(Editor::new(start))
}

impl Editor {
    pub fn new(start: EditorStart) -> Self {
        let draft = JobDraft::default();
        Editor {
            is_new: matches!(start, EditorStart::New { .. }),
            start: Some(start),
            saved_fp: draft.fingerprint(),
            draft,
            path: None,
            base_dirty: false,
            committed: None,
            tab: 0,
            view: View::Sentence,
            focus: Focus::Body,
            popup: None,
            walk: vec![],
            walk_rule: 0,
            walk_new_act: None,
            undo: Undo::default(),
            issues: vec![],
            issues_key: String::new(),
            start_cur: ListCursor::default(),
            rules_cur: ListCursor::default(),
            left_cur: ListCursor::default(),
            scroll: 0,
            toml_cur: ListCursor::default(),
            toml_all: false,
            tcell: (0, 1),
            tcond_cur: ListCursor::default(),
            tact_cur: ListCursor::default(),
            live_all: false,
            live_cur: ListCursor::default(),
            live_only: None,
            live_key: String::new(),
            live_memo: vec![],
            live_res: None,
            cache: None,
            cache_step: CacheStep::Idle,
            after_cache: None,
            last_type: "A".into(),
            geo: Geo::default(),
            reopen_settings: None,
            pending_account_change: false,
            awaiting_pick: None,
            zones_q: 0,
            walk_added: false,
            pending_file_save: false,
            after_name: None,
            shell_overlay: false,
        }
    }

    // ------------------------------------------------------------------ başlangıç

    fn init(&mut self, app: &mut App) {
        let Some(start) = self.start.take() else {
            return;
        };
        app.editor_focus = None;
        match start {
            EditorStart::New { start, prefill } => {
                self.draft = JobDraft {
                    account: app.profile.clone(),
                    ..Default::default()
                };
                self.saved_fp = self.draft.fingerprint();
                self.is_new = true;
                if prefill.dmarc_mx.is_some() {
                    self.add_rule(StartPoint::Dmarc, &prefill, app);
                } else if prefill.condition.is_some() || start != StartPoint::Blank {
                    self.add_rule(start, &prefill, app);
                } else {
                    // Başlangıç noktası listesi; ilk seçenek "Boş kural".
                    self.tab = 0;
                    self.focus = Focus::Body;
                    self.start_cur = ListCursor::default();
                }
            }
            EditorStart::EditLoaded { .. } | EditorStart::CopyLoaded => {
                let copy = matches!(start, EditorStart::CopyLoaded);
                let focus = match &start {
                    EditorStart::EditLoaded { focus } => *focus,
                    _ => None,
                };
                match app.job.clone() {
                    Some(lj) => {
                        self.load_job(&lj.job);
                        let legacy = lj
                            .path
                            .as_ref()
                            .and_then(|p| std::fs::read_to_string(p).ok())
                            .is_some_and(|s| is_legacy_toml(&s));
                        if copy {
                            self.draft.name = format!("{}-kopya", lj.job.name);
                            self.path = None;
                            self.base_dirty = true;
                        } else {
                            self.path = lj.path.clone();
                            self.base_dirty = lj.dirty || lj.path.is_none();
                            self.committed = toml_of(&lj.job);
                        }
                        self.is_new = false;
                        if legacy {
                            app.set_info("Bu iş eski biçimde; Kural 1 olarak açıldı. Kaydedince [[rules]] biçiminde yazılır, önizleme aynı kalır.");
                        }
                        // Odak: P1'in seçtiği kural/eylem, yoksa ilk kural (varsa).
                        match focus {
                            Some(f) if f.rule < self.draft.rules.len() => {
                                self.focus_on(f.rule, f.action)
                            }
                            _ if !self.draft.rules.is_empty() => self.goto_tab(1),
                            _ => {}
                        }
                    }
                    None => {
                        self.draft = JobDraft {
                            account: app.profile.clone(),
                            ..Default::default()
                        };
                        self.saved_fp = self.draft.fingerprint();
                        self.is_new = true;
                        app.set_info("Yüklü bir iş yok; boş bir iş taslağı açıldı.");
                    }
                }
            }
        }
    }

    /// Bu oturumda aynı hesap ve Account ID ile okunmuş kayıtları (`app.record_cache`) alır;
    /// canlı deneme yeniden okuma izni sormadan çalışır. Önbellek yalnızca bellektedir.
    fn adopt_cache(&mut self, app: &App) {
        if self.cache.is_some() {
            return;
        }
        if let Some(c) = &app.record_cache {
            if app.profile.as_deref() == Some(c.profile.as_str())
                && self.effective_account_id(app) == c.account_id
            {
                self.cache = Some(c.clone());
            }
        }
    }

    fn load_job(&mut self, job: &Job) {
        self.draft = JobDraft::from_job(job);
        self.saved_fp = self.draft.fingerprint();
        self.undo = Undo::default();
        self.issues_key.clear();
    }

    /// P1'den gelen odak (`EditorStart::EditLoaded{focus}` ya da yığındaki E1'e dönüşte
    /// `app.editor_focus`).
    pub fn focus_on(&mut self, rule: usize, action: Option<usize>) {
        if rule < self.draft.rules.len() {
            self.goto_tab(rule + 1);
            // Odaklanan parça görünsün: Cümle görünümü.
            if action.is_some() {
                self.view = View::Sentence;
            }
            if let Some(a) = action {
                if a < self.draft.rules[rule].acts.len() {
                    self.focus = Focus::Chip(ChipId::Act(a, ActField::Kind));
                }
            }
        }
    }

    // ------------------------------------------------------------------ yardımcılar

    /// Panel odağı çizilebilir mi? (E1 penceresi ya da kabuk penceresi açık değil, odak içerikte.)
    pub fn panel_active(&self) -> bool {
        self.popup.is_none() && !self.shell_overlay
    }

    /// Seçili kural (İş sekmesinde None).
    pub fn rule_idx(&self) -> Option<usize> {
        self.tab
            .checked_sub(1)
            .filter(|i| *i < self.draft.rules.len())
    }

    pub fn account(&self, app: &App) -> String {
        self.draft
            .account
            .clone()
            .or_else(|| app.profile.clone())
            .unwrap_or_default()
    }

    pub fn display_name(&self) -> String {
        if self.is_new && self.path.is_none() && self.draft.name == "yeni-is" {
            "(yeni)".into()
        } else {
            self.draft.name.clone()
        }
    }

    /// Önbellekteki (seçili hesap + Account ID) alan adı listesi: (ad, durum).
    pub fn known_zones(&self, app: &App) -> Option<Vec<(String, String)>> {
        let c = app.zone_cache.as_ref()?;
        let p = app.profile.as_deref()?;
        (c.profile == p && c.account_id == self.effective_account_id(app)).then(|| {
            c.zones
                .iter()
                .map(|z| (z.name.clone(), z.status.clone()))
                .collect()
        })
    }

    pub fn effective_account_id(&self, app: &App) -> Option<String> {
        let own = self.draft.account_id.trim();
        if !own.is_empty() {
            return Some(own.to_string());
        }
        app.profile_account_id()
    }

    fn ctx(&self, app: &App) -> CheckCtx {
        CheckCtx {
            zones: self.known_zones(app),
        }
    }

    /// Sorunları (taslak değiştiyse) yeniden hesaplar.
    pub fn refresh_issues(&mut self, app: &App) {
        let key = format!("{}|{}", self.draft.fingerprint(), app.zone_cache.is_some());
        if key != self.issues_key {
            self.issues = check(&self.draft, &self.ctx(app));
            self.issues_key = key;
        }
    }

    pub fn errors(&self) -> Vec<&DraftIssue> {
        self.issues.iter().filter(|i| i.is_error()).collect()
    }

    /// Taslağı değiştirir (öncesi geri yığınına).
    pub fn edit(&mut self, f: impl FnOnce(&mut JobDraft)) {
        let before = self.draft.clone();
        f(&mut self.draft);
        if self.draft != before {
            self.undo.push(before);
            self.issues_key.clear();
        }
    }

    fn edit_rule(&mut self, ri: usize, f: impl FnOnce(&mut RuleDraft)) {
        self.edit(|d| {
            if let Some(r) = d.rules.get_mut(ri) {
                f(r);
            }
        });
    }

    /// İş sekmesinin kapsam metni (`tüm etkin alan adları · 66`).
    pub fn job_scope_text(&self, app: &App) -> String {
        let z = &self.draft.zones;
        let base = if z.is_all() {
            if z.active_only {
                "tüm etkin alan adları".to_string()
            } else {
                "tüm alan adları".to_string()
            }
        } else {
            rule_text::scope_text(Some(z))
        };
        match self.known_zones(app) {
            Some(zs) => format!("{base} · {}", draft::scope_count(z, &zs)),
            None => base,
        }
    }

    /// Kuralın cümlesi.
    pub fn sentence_for(
        &self,
        ri: usize,
        focus: Option<ChipId>,
        only_row: Option<RowRef>,
        job_scope: &str,
    ) -> Sentence {
        let r = &self.draft.rules[ri];
        let example_zone = self.example_zone(ri);
        rule_text::sentence(
            r,
            &SentCtx {
                rule_index: ri,
                focus,
                issues: &self.issues,
                job_scope: job_scope.to_string(),
                only_row,
                example_zone,
                meaning: true,
            },
        )
    }

    /// Örnek alan adı: kuralın kapsamındaki ilk somut ad ya da önbellekteki ilk ad.
    pub fn example_zone(&self, ri: usize) -> Option<String> {
        let r = self.draft.rules.get(ri)?;
        let z = r.zones.as_ref().unwrap_or(&self.draft.zones);
        if let Some(n) = z.concrete_names().and_then(|v| v.into_iter().next()) {
            return Some(n);
        }
        let sel = z.to_sel();
        self.cache.as_ref().and_then(|c| {
            c.zones
                .iter()
                .find(|(zz, _)| sel.matches(&zz.name, &zz.status))
                .map(|(zz, _)| zz.name.clone())
        })
    }

    /// Kuralın parçaları (okuma sırasıyla).
    pub fn chips_of(&self, ri: usize) -> Vec<ChipId> {
        self.sentence_for(ri, None, None, "").chips
    }

    /// Boş zorunlu parçalar.
    fn empty_chips(&self, ri: usize) -> Vec<ChipId> {
        let s = self.sentence_for(ri, None, None, "");
        let mut out = vec![];
        for p in &s.pieces {
            if let Piece::Chip { index, state, .. } = p {
                if *state == ChipState::Empty {
                    if let Some(c) = s.chips.get(*index) {
                        out.push(*c);
                    }
                }
            }
        }
        out
    }

    fn goto_tab(&mut self, tab: usize) {
        let n = self.draft.rules.len();
        self.tab = tab.min(n);
        self.scroll = 0;
        self.toml_cur = ListCursor::default();
        self.live_cur = ListCursor::default();
        self.tcell = (0, 1);
        self.left_cur.cursor = self.tab;
        self.rules_cur.cursor = self.tab.saturating_sub(1);
        if self.tab == 0 {
            self.focus = Focus::Body;
        } else {
            let ri = self.tab - 1;
            self.focus = Focus::Chip(self.chips_of(ri).first().copied().unwrap_or(ChipId::Scope));
            if self.view == View::Live && self.wide() {
                self.view = View::Sentence;
            }
        }
    }

    fn wide(&self) -> bool {
        self.geo.size == Some(SizeClass::Wide)
    }

    /// Görünümler (Wide'da Canlı ayrı paneldir).
    pub fn views(&self) -> Vec<View> {
        if self.wide() {
            vec![View::Sentence, View::Table, View::Toml]
        } else {
            vec![View::Sentence, View::Table, View::Live, View::Toml]
        }
    }

    // ------------------------------------------------------------------ kural ekleme

    /// Başlangıç noktasından kural ekler (seçili kuralın altına) ve yürüyüşü başlatır.
    pub fn add_rule(&mut self, sp: StartPoint, prefill: &Prefill, app: &mut App) -> Nav {
        let (rule, walk) = templates::rule(sp, prefill);
        // Seçili kural hiç doldurulmamışsa (boş kural) yenisi eklenmez, o kural doldurulur.
        let blank = self
            .rule_idx()
            .filter(|&i| self.draft.rules[i] == RuleDraft::default());
        let at = match blank {
            Some(i) => i,
            None => self
                .rule_idx()
                .map(|i| i + 1)
                .unwrap_or(self.draft.rules.len()),
        };
        self.reset_transient();
        self.edit(|d| {
            if blank.is_some() {
                d.rules[at] = rule;
            } else {
                d.rules.insert(at, rule);
            }
        });
        self.goto_tab(at + 1);
        self.view = View::Sentence;
        let (title, _) = templates::title(sp);
        app.set_info(format!(
            "Kural {} eklendi ({title}). Her parçası değiştirilebilir; DNS'e dokunulmadı.",
            at + 1
        ));
        if walk.is_empty() {
            self.focus = Focus::Chip(ChipId::Scope);
            return Nav::Stay;
        }
        self.start_walk(at, walk, app)
    }

    /// Kural dizinine bağlı bekleyen durumlar (Tüm ayarlar'a dönüş, okuma sonrası pencere,
    /// yürüyüş): kurallar silinince/taşınınca ya da geri/ileri alınınca geçersizdir.
    fn reset_transient(&mut self) {
        self.reopen_settings = None;
        self.after_cache = None;
        self.walk_added = false;
        self.end_walk();
    }

    fn duplicate_rule(&mut self, ri: usize, app: &mut App) {
        let mut r = self.draft.rules[ri].clone();
        r.name = format!("{} (kopya)", r.display_name());
        self.edit(|d| d.rules.insert(ri + 1, r));
        self.goto_tab(ri + 2);
        app.set_info(format!("Kural {} kopyalandı → Kural {}.", ri + 1, ri + 2));
    }

    fn delete_rule(&mut self, ri: usize, app: &mut App) {
        self.reset_transient();
        self.edit(|d| {
            d.rules.remove(ri);
        });
        let n = self.draft.rules.len();
        self.goto_tab(if n == 0 { 0 } else { (ri + 1).min(n) });
        app.set_info(format!(
            "Kural {} silindi. Ctrl+Z ya da İş sekmesindeki [Taslakta geri] ile geri getirebilirsiniz.",
            ri + 1
        ));
    }

    fn move_rule(&mut self, ri: usize, up: bool, app: &mut App) {
        let j = if up { ri.checked_sub(1) } else { Some(ri + 1) };
        let Some(j) = j.filter(|j| *j < self.draft.rules.len()) else {
            return;
        };
        self.reset_transient();
        self.edit(|d| d.rules.swap(ri, j));
        self.goto_tab(j + 1);
        app.set_info(format!(
            "Kural {} artık Kural {}. Sıra önemli: iki kural aynı kaydı hedeflerse ikincisi çakışma olur.",
            ri + 1,
            j + 1
        ));
    }

    /// Satırı (koşul/eylem) taşır; `for_each` referansları güncellenir.
    fn move_row(&mut self, ri: usize, row: RowRef, up: bool, app: &mut App) {
        match row {
            RowRef::Cond(c) => {
                let mut moved = None;
                let fe_before: Vec<Option<usize>> = self.draft.rules[ri]
                    .acts
                    .iter()
                    .map(|a| a.for_each)
                    .collect();
                self.edit_rule(ri, |r| moved = r.move_cond(c, up));
                if let Some(j) = moved {
                    let fe_after: Vec<Option<usize>> = self.draft.rules[ri]
                        .acts
                        .iter()
                        .map(|a| a.for_each)
                        .collect();
                    let note = if fe_before != fe_after {
                        let e = fe_after.iter().position(|x| x.is_some()).unwrap_or(0);
                        format!(
                            "; E{}{} \"her kayıt\" ayarı da güncellendi",
                            e + 1,
                            crate::tui::text::ek_in(e as u64 + 1)
                        )
                    } else {
                        String::new()
                    };
                    app.set_info(format!("K{} artık K{}{note}.", c + 1, j + 1));
                    self.focus = Focus::Chip(ChipId::Menu(RowRef::Cond(j)));
                }
            }
            RowRef::Act(a) => {
                let mut moved = None;
                self.edit_rule(ri, |r| moved = r.move_act(a, up));
                if let Some(j) = moved {
                    app.set_info(format!("E{} artık E{}.", a + 1, j + 1));
                    self.focus = Focus::Chip(ChipId::Menu(RowRef::Act(j)));
                }
            }
            _ => self.move_rule(ri, up, app),
        }
    }

    /// Alt+↑↓: odak şeritteyse kural, satırdaysa satır taşınır.
    pub fn move_focused(&mut self, up: bool, app: &mut App) {
        let Some(ri) = self.rule_idx() else { return };
        match self.focus {
            Focus::Chip(c) => self.move_row(ri, c.row(), up, app),
            // Tablo gövdesi: seçili koşul/eylem satırı taşınır (kural değil).
            Focus::Body if self.view == View::Table => {
                let nc = self.draft.rules[ri].conds.len();
                let row = self.tcell.0;
                let rr = if row < nc {
                    RowRef::Cond(row)
                } else {
                    RowRef::Act(row - nc)
                };
                self.move_row(ri, rr, up, app);
                let nc = self.draft.rules[ri].conds.len();
                self.tcell.0 = match self.focus {
                    Focus::Chip(ChipId::Menu(RowRef::Cond(j))) => j,
                    Focus::Chip(ChipId::Menu(RowRef::Act(j))) => nc + j,
                    _ => row,
                };
                self.focus = Focus::Body;
            }
            _ => self.move_rule(ri, up, app),
        }
    }

    pub fn undo(&mut self, app: &mut App) {
        self.reset_transient();
        match self.undo.undo(&self.draft) {
            Some(d) => {
                self.draft = d;
                self.issues_key.clear();
                self.goto_tab(self.tab);
                app.set_info("Taslakta bir adım geri alındı (DNS'e dokunulmadı).");
            }
            None => app.set_warn("Taslakta geri alınacak adım yok."),
        }
    }

    pub fn redo(&mut self, app: &mut App) {
        self.reset_transient();
        match self.undo.redo(&self.draft) {
            Some(d) => {
                self.draft = d;
                self.issues_key.clear();
                self.goto_tab(self.tab);
                app.set_info("Taslakta bir adım ileri alındı.");
            }
            None => app.set_warn("İleri alınacak adım yok."),
        }
    }

    fn add_cond(&mut self, ri: usize, app: &mut App) -> Nav {
        let t = self.last_type.clone();
        let mut ci = 0;
        self.edit_rule(ri, |r| {
            r.conds.push(CondDraft {
                rtype: t,
                ..Default::default()
            });
            ci = r.conds.len() - 1;
        });
        self.walk_added = true;
        self.start_walk(
            ri,
            vec![
                ChipId::Cond(ci, CondField::Type),
                ChipId::Cond(ci, CondField::Name),
                ChipId::Cond(ci, CondField::Value),
            ],
            app,
        )
    }

    fn add_act(&mut self, ri: usize, app: &mut App) -> Nav {
        let t = self.last_type.clone();
        let mut ai = 0;
        let mut renamed = false;
        self.edit_rule(ri, |r| {
            // "Yalnız bul (rapor)" başlangıcının adı, kural artık kayıt değiştirecekse kalmaz.
            if r.acts.is_empty() && r.name == templates::REPORT_NAME {
                r.name.clear();
                renamed = true;
            }
            r.acts.push(ActDraft {
                rtype: t,
                ..Default::default()
            });
            ai = r.acts.len() - 1;
        });
        if renamed {
            app.set_info(format!(
                "Kural artık kayıt değiştirecek: '{}' adı kaldırıldı. Başlığa Enter ile ad verebilirsiniz.",
                templates::REPORT_NAME
            ));
        }
        self.walk_new_act = Some(ai);
        self.walk_added = true;
        self.start_walk(ri, vec![ChipId::Act(ai, ActField::Kind)], app)
    }

    // ------------------------------------------------------------------ yürüyüş

    fn start_walk(&mut self, ri: usize, walk: Vec<ChipId>, app: &mut App) -> Nav {
        self.walk = walk;
        self.walk_rule = ri;
        self.walk_next(app)
    }

    fn walk_next(&mut self, app: &mut App) -> Nav {
        if self.walk.is_empty() {
            self.walk_new_act = None;
            return Nav::Stay;
        }
        let c = self.walk.remove(0);
        self.focus = Focus::Chip(c);
        self.open_chip(self.walk_rule, c, app)
    }

    pub fn walking(&self) -> bool {
        !self.walk.is_empty() || self.walk_new_act.is_some()
    }

    fn end_walk(&mut self) {
        self.walk.clear();
        self.walk_new_act = None;
    }

    /// Tamam sonrası: yürüyüşteyse sonraki pencere; değilse odak sonraki boş parçaya.
    fn after_ok(&mut self, ri: usize, chip: ChipId, app: &mut App) -> Nav {
        self.walk_added = false;
        if self.reopen_settings.is_some() {
            return self.reopen_settings_popup(app);
        }
        let in_walk = self.walk_rule == ri && (self.walking() || self.focus == Focus::Chip(chip));
        if in_walk && self.walk_new_act.is_some() {
            if let ChipId::Act(ai, f) = chip {
                let a = self.draft.rules[ri].acts[ai].clone();
                match f {
                    ActField::Kind => {
                        // AYARLA'da ad `@`; DEĞİŞTİR/SİL'de `her ad` (yalnız yeni satırda).
                        if a.kind != ActKind::Upsert && a.name == "@" {
                            self.draft.rules[ri].acts[ai].name.clear();
                        }
                        self.walk = act_walk_after_kind(ai, &self.draft.rules[ri].acts[ai]);
                    }
                    ActField::Content if needs_select_after_content(&a) => {
                        self.walk.push(ChipId::Act(ai, ActField::Select));
                    }
                    _ => {}
                }
            }
        }
        if in_walk && !self.walk.is_empty() {
            return self.walk_next(app);
        }
        self.end_walk();
        self.focus_next_empty(ri, chip);
        Nav::Stay
    }

    fn focus_next_empty(&mut self, ri: usize, from: ChipId) {
        let chips = self.chips_of(ri);
        let empty = self.empty_chips(ri);
        let pos = chips.iter().position(|c| *c == from).unwrap_or(0);
        let next = chips
            .iter()
            .skip(pos + 1)
            .chain(chips.iter().take(pos + 1))
            .find(|c| empty.contains(c))
            .copied()
            .or_else(|| chips.iter().find(|c| **c == ChipId::AddCond).copied())
            .or_else(|| chips.iter().find(|c| **c == ChipId::AddAct).copied());
        self.focus = Focus::Chip(next.unwrap_or(from));
    }

    // ------------------------------------------------------------------ pencereler

    fn zone_list_for_popup(&mut self, app: &mut App) -> (Option<Vec<(String, String)>>, bool) {
        let z = self.known_zones(app);
        if z.is_none() {
            let loading = self.ensure_zones(app);
            return (None, loading);
        }
        (z, false)
    }

    /// Alan adı listesi önbellekte yoksa okur (bir kez). Dönüş: okunuyor mu.
    fn ensure_zones(&mut self, app: &mut App) -> bool {
        if self.zones_q != 0 {
            return true;
        }
        if app.profile.is_none() || app.query_running() {
            return false;
        }
        if matches!(
            app.profile_verify(),
            Some(crate::tui::app::VerifyState::Failed(_))
        ) {
            return false;
        }
        let gen = app.start_query(QueryKind::Zones {
            account_id: self.effective_account_id(app),
        });
        self.zones_q = gen;
        gen != 0
    }

    /// Parçanın penceresini açar (ya da `[+ …]`, `[● Açık]` gibi doğrudan eylemi yapar).
    pub fn open_chip(&mut self, ri: usize, chip: ChipId, app: &mut App) -> Nav {
        let anchor = self
            .geo
            .chips
            .iter()
            .find(|(c, _)| *c == chip)
            .map(|(_, r)| *r);
        let Some(rule) = self.draft.rules.get(ri).cloned() else {
            return Nav::Stay;
        };
        let k = |ci: usize| format!("Kural {} · K{}", ri + 1, ci + 1);
        let e = |ai: usize| format!("Kural {} · E{}", ri + 1, ai + 1);
        let target = TextTarget::Chip { rule: ri, chip };
        let pop = match chip {
            ChipId::AddCond => return self.add_cond(ri, app),
            ChipId::AddAct => return self.add_act(ri, app),
            ChipId::Enabled => {
                self.toggle_rule(ri, app);
                return Nav::Stay;
            }
            ChipId::Job(f) => return self.open_job_field(f, app),
            ChipId::RuleName => {
                let mut p = TextPop::new(
                    TextTarget::RuleName(ri),
                    TextKind::Plain,
                    format!("Kural {} · Ad", ri + 1),
                    &rule.name,
                );
                p.label = "Ad".into();
                p.lead = vec!["Plan notlarında ve geçmişte görünür (boş olabilir).".into()];
                Popup::Text(p)
            }
            ChipId::Scope => {
                let (zones, loading) = self.zone_list_for_popup(app);
                let mut p = ScopePop::new(Some(ri), rule.zones.as_ref(), zones);
                p.default_text = self.job_scope_text(app);
                p.loading = loading;
                Popup::Scope(p)
            }
            ChipId::Join(_) => {
                let mut c = Choice::new(
                    ChoiceTarget::Chip { rule: ri, chip },
                    format!("Kural {} · Koşullar nasıl birleşsin?", ri + 1),
                    vec![
                        Item::new("VE", "koşulların HEPSİ sağlanmalı"),
                        Item::new("VEYA", "koşullardan EN AZ BİRİ yeterli"),
                    ],
                    usize::from(rule.join == crate::job::CondJoin::Any),
                );
                c.notes = vec![
                    "Bir kuralda tek bağlaç olur: değiştirince bu kuraldaki tüm".into(),
                    "bağlaçlar birlikte değişir. Karışık mantık için kuralı".into(),
                    "kopyalayın: iki ayrı kural = \"ya bu ya şu\".".into(),
                ];
                c.anchor = anchor;
                Popup::Choice(c)
            }
            ChipId::Cond(ci, f) => {
                let Some(c) = rule.conds.get(ci).cloned() else {
                    return Nav::Stay;
                };
                match f {
                    CondField::Type => Popup::Text(self.type_popup(
                        target,
                        format!("{} · Kayıt tipi", k(ci)),
                        &c.rtype,
                    )),
                    CondField::Name => Popup::Text(self.name_popup(
                        target,
                        format!("{} · Kayıt adı", k(ci)),
                        &c.name,
                        &c.rtype,
                        false,
                    )),
                    CondField::Quant => {
                        let mut ch = Choice::new(
                            ChoiceTarget::Chip { rule: ri, chip },
                            format!("{} · Kaç kayıt uymalı?", k(ci)),
                            vec![
                                Item::new("en az biri", "uyuyorsa                 (varsayılan)"),
                                Item::new("hepsi", "uyuyorsa (en az bir kayıt olmalı)"),
                                Item::new("hiçbiri", "uymuyorsa ya da hiç kayıt yoksa (olumsuz)"),
                            ],
                            match c.quant {
                                Quantifier::Any => 0,
                                Quantifier::All => 1,
                                Quantifier::None => 2,
                            },
                        );
                        ch.lead = Some(format!(
                            "{} {} kayıtlarından …",
                            rule_text::named(c.name.trim()),
                            c.rtype.trim().to_ascii_uppercase()
                        ));
                        ch.anchor = anchor;
                        Popup::Choice(ch)
                    }
                    CondField::Value => {
                        let mut p = TextPop::new(
                            target,
                            TextKind::Value,
                            format!("{} · Değer", k(ci)),
                            &c.value,
                        );
                        p.mode = c.mode;
                        p.case = c.case;
                        p.label = "Değer".into();
                        p.star_fix = Some(StarFix {
                            mode: MatchMode::Any,
                            value: String::new(),
                            label: "herhangi (değeri ne olursa)".into(),
                        });
                        p.sugg = self.value_suggestions(ri, &c.rtype, &c.name, None);
                        Popup::Text(p)
                    }
                }
            }
            ChipId::Act(ai, f) => {
                let Some(a) = rule.acts.get(ai).cloned() else {
                    return Nav::Stay;
                };
                match f {
                    ActField::Kind => {
                        let mut ch = Choice::new(
                            ChoiceTarget::Chip { rule: ri, chip },
                            format!("{} · Eylem türü", e(ai)),
                            vec![
                                Item::new("AYARLA", "kaydı bu değere getir; yoksa ekle (upsert)"),
                                Item::new(
                                    "DEĞİŞTİR",
                                    "seçilen kayıtların değerini değiştir (replace)",
                                ),
                                Item::new("SİL", "seçilen kayıtları sil (delete)").danger(),
                            ],
                            ActKind::ALL.iter().position(|x| *x == a.kind).unwrap_or(0),
                        );
                        ch.lead = Some("Ne yapılsın?".into());
                        ch.notes = vec![
                            "Tür değişince tip, ad, değer ve seçim KORUNUR; yeni türde".into(),
                            "kullanılmayanlar \"Tüm ayarlar\"da soluk durur, silinmez.".into(),
                        ];
                        ch.anchor = anchor;
                        Popup::Choice(ch)
                    }
                    ActField::Type => Popup::Text(self.type_popup(
                        target,
                        format!("{} · Kayıt tipi", e(ai)),
                        &a.rtype,
                    )),
                    ActField::Name => Popup::Text(self.name_popup(
                        target,
                        format!("{} · Kayıt adı", e(ai)),
                        &a.name,
                        &a.rtype,
                        a.kind != ActKind::Upsert,
                    )),
                    ActField::Content => Popup::Text(self.content_popup(ri, ai, &a, e(ai))),
                    ActField::Select => Popup::Text(self.select_popup(ri, ai, &rule, &a, e(ai))),
                    ActField::Missing => {
                        let mut ch = Choice::new(
                            ChoiceTarget::Chip { rule: ri, chip },
                            format!("{} · Kayıt yoksa", e(ai)),
                            vec![
                                Item::new("ekle", "kayıt yoksa yeni kayıt oluşturulur"),
                                Item::new("dokunma", "kayıt yoksa hiçbir şey yapılmaz"),
                            ],
                            usize::from(a.on_missing == OnMissing::Skip),
                        );
                        ch.anchor = anchor;
                        Popup::Choice(ch)
                    }
                    ActField::Dup => {
                        let mut ch = Choice::new(
                            ChoiceTarget::Chip { rule: ri, chip },
                            format!("{} · Birden çok kayıt uyarsa", e(ai)),
                            vec![
                                Item::new("çakışma say", "dokunma, önizlemede ! göster (önerilen)"),
                                Item::new(
                                    "ilkini güncelle, diğerlerini SİL",
                                    "tekil kayıtlar (DMARC) için",
                                )
                                .danger(),
                                Item::new("hepsini güncelle", "hepsi aynı değere getirilir"),
                            ],
                            match a.on_dup {
                                OnDuplicates::Conflict => 0,
                                OnDuplicates::Collapse => 1,
                                OnDuplicates::UpdateAll => 2,
                            },
                        );
                        ch.anchor = anchor;
                        Popup::Choice(ch)
                    }
                    ActField::Repeat => {
                        let mut items = vec![Item::new("Alan adı başına bir kez", "(varsayılan)")];
                        for (i, c) in rule.conds.iter().enumerate() {
                            items.push(Item::new(
                                format!(
                                    "K{}{} bulduğu HER kayıt için",
                                    i + 1,
                                    crate::tui::text::ek_in(i as u64 + 1)
                                ),
                                crate::tui::text::truncate(
                                    &format!(
                                        "{} adlı {} · {}",
                                        c.name.trim(),
                                        c.rtype.trim().to_ascii_uppercase(),
                                        rule_text::match_text(c.mode, &c.value, c.case)
                                    ),
                                    34,
                                ),
                            ));
                        }
                        let sel = a.for_each.filter(|k| *k <= rule.conds.len()).unwrap_or(0);
                        let mut ch = Choice::new(
                            ChoiceTarget::Chip { rule: ri, chip },
                            format!("{} · Kaç kez uygulansın?", e(ai)),
                            items,
                            sel,
                        );
                        ch.notes = vec![
                            "Açıkken ad ve değerde kullanılabilir: {match.sub} {match.name}".into(),
                            "{match.content} {match.type}. Örn. ad [{match.sub}] → www, mail, @"
                                .into(),
                        ];
                        ch.anchor = anchor;
                        Popup::Choice(ch)
                    }
                    ActField::Ttl => {
                        let mut p = TextPop::new(
                            target,
                            TextKind::Plain,
                            format!("{} · TTL", e(ai)),
                            &a.ttl,
                        );
                        p.label = "TTL (sn)".into();
                        p.sugg = vec![
                            Sugg::value("", "boş: değişmez (yeni kayıtta otomatik)"),
                            Sugg::value("1", "otomatik"),
                            Sugg::value("300", "5 dakika"),
                            Sugg::value("3600", "1 saat"),
                        ];
                        Popup::Text(p)
                    }
                    ActField::Priority => {
                        let mut p = TextPop::new(
                            target,
                            TextKind::Plain,
                            format!("{} · Öncelik", e(ai)),
                            &a.priority,
                        );
                        p.label = "Öncelik".into();
                        p.lead = vec![
                            "Yalnız MX/SRV/URI kayıtlarında anlamlıdır; boş = değişmez.".into()
                        ];
                        Popup::Text(p)
                    }
                    ActField::Comment => {
                        let mut p = TextPop::new(
                            target,
                            TextKind::Plain,
                            format!("{} · Not (yorum)", e(ai)),
                            &a.comment,
                        );
                        p.label = "Not".into();
                        p.lead = vec!["Cloudflare'de kaydın yorumu olur; boş = değişmez.".into()];
                        Popup::Text(p)
                    }
                    ActField::Proxied => {
                        let mut ch = Choice::new(
                            ChoiceTarget::Chip { rule: ri, chip },
                            format!("{} · Proxy (turuncu bulut)", e(ai)),
                            vec![
                                Item::new("değişmez", "mevcut ayar korunur"),
                                Item::new("açık", "Cloudflare üzerinden (yalnız A/AAAA/CNAME)"),
                                Item::new("kapalı", "yalnız DNS"),
                            ],
                            match a.proxied {
                                None => 0,
                                Some(true) => 1,
                                Some(false) => 2,
                            },
                        );
                        ch.anchor = anchor;
                        Popup::Choice(ch)
                    }
                }
            }
            ChipId::Menu(row) => {
                let label = match row {
                    RowRef::Cond(c) => format!("Kural {} · K{}", ri + 1, c + 1),
                    RowRef::Act(a) => format!("Kural {} · E{}", ri + 1, a + 1),
                    _ => format!("Kural {}", ri + 1),
                };
                let mut ch = Choice::new(
                    ChoiceTarget::Menu { rule: ri, row },
                    label,
                    vec![
                        Item::new("Tüm ayarlar…", ""),
                        Item::new("Yukarı taşı", ""),
                        Item::new("Aşağı taşı", ""),
                        Item::new("Kopyala", ""),
                        Item::new("Sil", "").danger(),
                    ],
                    0,
                );
                ch.foot = "Esc kapat";
                ch.anchor = anchor;
                Popup::Choice(ch)
            }
        };
        self.popup = Some(pop);
        Nav::Stay
    }

    fn type_popup(&self, target: TextTarget, title: String, cur: &str) -> TextPop {
        let mut p = TextPop::new(
            target,
            TextKind::Type,
            title,
            &cur.trim().to_ascii_uppercase(),
        );
        p.label = "Tip".into();
        p.lead = vec!["Listede olmayan tipi de yazabilirsiniz.".into()];
        let summary = self.cache.as_ref().map(suggest::Summary::build);
        let count = |t: &str| {
            summary
                .as_ref()
                .map(|s| format!("hesapta {} alan adı", s.type_zones(t)))
                .unwrap_or_default()
        };
        let fixed = [
            ("A", "IPv4 adresi"),
            ("AAAA", "IPv6 adresi"),
            ("CNAME", "takma ad"),
            ("MX", "e-posta sunucusu"),
            ("TXT", "metin (SPF, DMARC, doğrulama)"),
            ("NS", "ad sunucusu"),
            ("SRV", "servis"),
            ("CAA", "sertifika yetkisi"),
            ("PTR", "ters kayıt"),
            ("HTTPS", "HTTPS servis"),
        ];
        p.sugg = fixed
            .iter()
            .map(|(t, d)| {
                let c = count(t);
                Sugg {
                    value: t.to_string(),
                    label: t.to_string(),
                    detail: if c.is_empty() {
                        d.to_string()
                    } else {
                        format!("{d:<22} {c}")
                    },
                    ..Default::default()
                }
            })
            .collect();
        p.max_sugg = 7;
        p
    }

    fn name_popup(
        &self,
        target: TextTarget,
        title: String,
        cur: &str,
        rtype: &str,
        allow_all: bool,
    ) -> TextPop {
        let mut p = TextPop::new(target, TextKind::Name, title, cur);
        p.label = "Ad".into();
        p.lead = vec!["Yazın ya da listeden seçin:".into()];
        let summary = self.cache.as_ref().map(suggest::Summary::build);
        let cnt = |sub: &str| {
            summary
                .as_ref()
                .map(|s| s.sub_zones(rtype, sub))
                .filter(|n| *n > 0)
                .map(|n| format!("hesapta {n} alan adı"))
                .unwrap_or_default()
        };
        // "Her ad" TEK seçenektir: DEĞİŞTİR/SİL'de boş ad, koşulda `*` (ikisi aynı anlam).
        // AYARLA (upsert) somut ad ister: desen önerilmez.
        let mut v = vec![];
        let upsert = matches!(
            target,
            TextTarget::Chip {
                chip: ChipId::Act(..),
                ..
            }
        ) && !allow_all;
        if allow_all {
            let mut s = Sugg::value("", "alan adındaki TÜM adlar (@ dahil)");
            s.label = "her ad".into();
            v.push(s);
        } else if !upsert {
            let mut s = Sugg::value("*", "alan adındaki TÜM adlar (@ dahil)");
            s.label = "her ad".into();
            v.push(s);
        }
        let patterns: &[(&str, &str)] = &[
            ("*.mail", "\"mail\" ile biten alt adlar (desen)"),
            ("srv-*", "\"srv-\" ile başlayan adlar (desen)"),
        ];
        let base: &[(&str, &str)] = &[
            ("@", "alan adının kendisi"),
            ("www", "www.<alan adı>"),
            ("_dmarc", "_dmarc.<alan adı>"),
            ("ad.com.", "sonda nokta: tam ad, alan adı eklenmez"),
            ("[*]", "adı tam olarak \"*\" olan kayıt (joker kayıt)"),
        ];
        let mut list: Vec<(&str, &str)> = base.to_vec();
        if !upsert {
            list.splice(3..3, patterns.iter().copied());
        }
        for (n, d) in list {
            let c = cnt(n);
            v.push(Sugg::value(
                n,
                if c.is_empty() {
                    d.to_string()
                } else {
                    format!("{d} · {c}")
                },
            ));
        }
        if let Some(s) = &summary {
            for (sub, z) in s.top_subs(rtype, 4) {
                if !v.iter().any(|x| x.value == sub) {
                    v.push(Sugg::value(sub.clone(), format!("hesapta {z} alan adı")));
                }
            }
        }
        p.sugg = v;
        p
    }

    fn content_popup(&self, ri: usize, ai: usize, a: &ActDraft, prefix: String) -> TextPop {
        let target = TextTarget::Chip {
            rule: ri,
            chip: ChipId::Act(ai, ActField::Content),
        };
        let mut p = TextPop::new(
            target,
            TextKind::Content,
            format!("{prefix} · Yeni değer"),
            &a.content,
        );
        p.lead = vec!["Yer tutucu: { yazın ya da ↑↓ ile seçip Enter (imlecin olduğu yere).".into()];
        let mut v = vec![Sugg::header("Yer tutucular")];
        for (tok, what, when) in rule_text::PLACEHOLDERS {
            let ok = rule_text::placeholder_ok(tok, a);
            let mut s = Sugg::value(
                tok,
                format!(
                    "{what:<28} {}",
                    match ok {
                        Ok(()) => format!("{} kullanılabilir", "✓"),
                        Err(_) => when.to_string(),
                    }
                ),
            );
            s.muted = ok.is_err();
            v.push(s);
        }
        if a.rtype.trim().eq_ignore_ascii_case("TXT") && a.name.trim() == "_dmarc" {
            v.push(Sugg::header("DMARC politikası"));
            for pol in ["none", "quarantine", "reject"] {
                let val = templates::set_dmarc_policy(
                    if a.content.trim().is_empty() {
                        templates::DMARC_VALUE
                    } else {
                        &a.content
                    },
                    pol,
                );
                let mut s = Sugg::value(val, "");
                s.label = format!("p={pol}");
                v.push(s);
            }
        }
        p.sugg = v;
        p.max_sugg = 9;
        let _ = ri;
        p
    }

    fn select_popup(
        &self,
        ri: usize,
        ai: usize,
        rule: &RuleDraft,
        a: &ActDraft,
        prefix: String,
    ) -> TextPop {
        let target = TextTarget::Chip {
            rule: ri,
            chip: ChipId::Act(ai, ActField::Select),
        };
        let title = if a.kind == ActKind::Upsert {
            format!("{prefix} · Hangisi (dokunulacak kayıt)")
        } else {
            format!("{prefix} · Seçim (hangi kayıtlar)")
        };
        let mut sugg = vec![];
        // Önerilen değer: TXT değerinden önek; DEĞİŞTİR/SİL'de aynı tipteki koşulun değeri.
        let mut pre: Option<(MatchMode, String, String)> = None;
        if a.kind == ActKind::Upsert && a.is_txt() {
            if let Some(px) = draft::suggest_prefix(&a.content) {
                pre = Some((
                    MatchMode::Prefix,
                    px.clone(),
                    format!("\"{px}\" ile başlayan (değerden)"),
                ));
            }
        }
        for (i, c) in rule.conds.iter().enumerate() {
            if crate::job::same_type(&c.rtype, &a.rtype)
                && c.mode != MatchMode::Any
                && !c.value.trim().is_empty()
            {
                let lbl = format!(
                    "{} (K{}'deki değer)",
                    rule_text::match_text(c.mode, &c.value, c.case),
                    i + 1
                );
                if pre.is_none() && a.kind != ActKind::Upsert {
                    pre = Some((c.mode, c.value.clone(), lbl.clone()));
                }
                sugg.push(Sugg {
                    mode: Some(c.mode),
                    ..Sugg::value(c.value.clone(), lbl)
                });
            }
        }
        // Bilerek seçilmiş "fark etmez" (ya da `_dmarc` gibi tek amaçlı TXT adında "fark etmez")
        // pencerede korunur; öneri listede kalır.
        let keep_any = a.sel_mode == MatchMode::Any
            && (a.sel_set
                || a.kind != ActKind::Upsert
                || !a.is_txt()
                || crate::job::single_purpose_txt_name(&a.name));
        let (mode, value) = if keep_any && a.kind == ActKind::Upsert {
            (MatchMode::Any, String::new())
        } else if a.sel_mode == MatchMode::Any
            || (a.sel_mode != MatchMode::Any && a.sel_value.trim().is_empty())
        {
            match &pre {
                Some((m, v, _)) => (*m, v.clone()),
                None => (
                    if a.sel_mode == MatchMode::Any && a.kind != ActKind::Upsert {
                        MatchMode::Exact
                    } else if a.sel_mode == MatchMode::Any && a.is_txt() {
                        MatchMode::Prefix
                    } else {
                        a.sel_mode
                    },
                    a.sel_value.clone(),
                ),
            }
        } else {
            (a.sel_mode, a.sel_value.clone())
        };
        if let Some((m, v, lbl)) = &pre {
            if !sugg.iter().any(|s| s.value == *v) {
                sugg.insert(
                    0,
                    Sugg {
                        mode: Some(*m),
                        ..Sugg::value(v.clone(), lbl.clone())
                    },
                );
            }
        }
        let mut p = TextPop::new(target, TextKind::Select, title, &value);
        p.mode = mode;
        p.case = a.sel_case;
        p.label = "Değer".into();
        // `*` tuzağı: F2'nin önerisi (TXT'de "v=ETIKET" ile başlayan; `_dmarc` gibi tek amaçlı
        // adlarda ve diğer AYARLA'da "fark etmez").
        let (hint, fix) = draft::star_select_fix(ai, a);
        p.star_fix = fix.and_then(|f| match f {
            draft::Fix::SelectPrefix { prefix, .. } => Some(StarFix {
                mode: MatchMode::Prefix,
                label: format!("\"{prefix}\" ile başlayan"),
                value: prefix,
            }),
            draft::Fix::SelectAny { .. } => Some(StarFix {
                mode: MatchMode::Any,
                value: String::new(),
                label: "fark etmez".into(),
            }),
            _ => None,
        });
        p.star_hint = format!("Her kaydı kastettiyseniz {hint}");
        let mut cache_sugg = self.value_suggestions(ri, &a.rtype, &a.name, Some(&sugg));
        sugg.append(&mut cache_sugg);
        p.sugg = sugg;
        p
    }

    /// Önbellekten değer önerileri (`bu kapsamda` / `tüm hesapta`); önbellek yoksa okuma düğmesi.
    fn value_suggestions(
        &self,
        ri: usize,
        rtype: &str,
        name: &str,
        existing: Option<&Vec<Sugg>>,
    ) -> Vec<Sugg> {
        let Some(c) = &self.cache else {
            return vec![Sugg {
                label: "Öneriler için kayıtlar okunmadı. [ Kayıtları oku… ]".into(),
                button: Some(S_READ),
                ..Default::default()
            }];
        };
        let r = &self.draft.rules[ri];
        let scope = r.zones.as_ref().unwrap_or(&self.draft.zones).to_sel();
        let name = if name.trim().is_empty() { "*" } else { name };
        let mut out = vec![];
        let mut seen: BTreeSet<String> = existing
            .map(|v| v.iter().map(|s| s.value.clone()).collect())
            .unwrap_or_default();
        let ins = suggest::values(c, rtype, name, Some(&scope), 3);
        if !ins.is_empty() {
            out.push(Sugg::header("Öneriler: bu kapsamda"));
            for v in ins {
                seen.insert(v.content.clone());
                let names: Vec<String> = v.names.iter().take(2).cloned().collect();
                let more = if v.names.len() > 2 { ", …" } else { "" };
                out.push(Sugg {
                    mode: Some(MatchMode::Exact),
                    ..Sugg::value(
                        v.content.clone(),
                        format!(
                            "{} alan adı · {} kayıt · {}{more}",
                            v.zones.len(),
                            v.records,
                            names.join(", ")
                        ),
                    )
                });
            }
        }
        let all = suggest::values(c, rtype, name, None, 4);
        let rest: Vec<_> = all
            .into_iter()
            .filter(|v| !seen.contains(&v.content))
            .collect();
        if !rest.is_empty() {
            out.push(Sugg::header("Tüm hesapta"));
            for v in rest {
                out.push(Sugg {
                    mode: Some(MatchMode::Exact),
                    ..Sugg::value(
                        v.content.clone(),
                        format!("{} alan adı · {} kayıt", v.zones.len(), v.records),
                    )
                });
            }
        }
        out
    }

    fn open_job_field(&mut self, f: JobField, app: &mut App) -> Nav {
        let target = TextTarget::Job(f);
        let pop = match f {
            JobField::Name => {
                let mut p = TextPop::new(target, TextKind::Plain, "İş · Ad", &self.draft.name);
                p.label = "İş adı".into();
                p.lead = vec!["Geçmişte ve günlükte bu adla görünür.".into()];
                Popup::Text(p)
            }
            JobField::Description => {
                let mut p = TextPop::new(
                    target,
                    TextKind::Plain,
                    "İş · Açıklama",
                    &self.draft.description,
                );
                p.label = "Açıklama".into();
                Popup::Text(p)
            }
            JobField::AccountId => {
                let mut p = TextPop::new(
                    target,
                    TextKind::Plain,
                    "İş · Account ID",
                    &self.draft.account_id,
                );
                p.label = "Account ID".into();
                p.lead = vec![
                    "Boş: hesabınki kullanılır. Token birden çok hesaba erişiyorsa kısıtlar."
                        .into(),
                ];
                p.sugg = vec![Sugg {
                    label: "Listeden seç… (Erişilen hesaplar)".into(),
                    button: Some(S_PICK_ACCID),
                    ..Default::default()
                }];
                Popup::Text(p)
            }
            JobField::Account => {
                self.pending_account_change = true;
                return Nav::Push(Target::Accounts);
            }
            JobField::Scope => {
                let (zones, loading) = self.zone_list_for_popup(app);
                let mut p = ScopePop::new(None, Some(&self.draft.zones.clone()), zones);
                p.loading = loading;
                Popup::Scope(p)
            }
        };
        self.popup = Some(pop);
        Nav::Stay
    }

    fn open_settings(&mut self, ri: usize, row: RowRef, cursor: usize) {
        let Some(rule) = self.draft.rules.get(ri) else {
            return;
        };
        let rows = match row {
            RowRef::Cond(c) => match rule.conds.get(c) {
                Some(cd) => forms::cond_rows(ri, c, cd, &self.issues),
                None => return,
            },
            RowRef::Act(a) => match rule.acts.get(a) {
                Some(ad) => forms::act_rows(ri, a, ad, &self.issues),
                None => return,
            },
            _ => return,
        };
        let mut foot = vec![];
        if let (RowRef::Cond(c), Some(cache)) = (row, &self.cache) {
            if let (Some(cd), Some(z)) = (rule.conds.get(c), self.example_zone(ri)) {
                let names = suggest::names_in_zone(cache, &z, &cd.rtype, &cd.name);
                foot.push(format!(
                    "{z}'de uyan adlar: {}",
                    if names.is_empty() {
                        "—".into()
                    } else {
                        names.join(", ")
                    }
                ));
            }
        }
        let mut p = SettingsPop {
            rule: ri,
            row,
            title: forms::title(ri, row),
            rows,
            cur: ListCursor::default(),
            foot,
        };
        p.cur.cursor = cursor;
        self.popup = Some(Popup::Settings(p));
    }

    fn reopen_settings_popup(&mut self, _app: &mut App) -> Nav {
        if let Some((ri, row, cur)) = self.reopen_settings.take() {
            self.open_settings(ri, row, cur);
        }
        Nav::Stay
    }

    fn open_start_popup(&mut self) {
        let mut items: Vec<Item> = templates::ALL
            .iter()
            .map(|s| {
                let (t, d) = templates::title(*s);
                Item::new(t, d)
            })
            .collect();
        if let Some(ri) = self.rule_idx() {
            items.push(Item::new(
                "Seçili kuralı çoğalt",
                format!(
                    "Kural {}{} kopyası",
                    ri + 1,
                    crate::tui::text::ek_in(ri as u64 + 1)
                ),
            ));
        }
        let mut c = Choice::new(
            ChoiceTarget::Start,
            "Kural ekle · başlangıç noktası",
            items,
            0,
        );
        c.notes = vec!["ℹ Yeni kural, seçili kuralın altına eklenir.".into()];
        c.foot = "Enter ekle · Esc vazgeç";
        self.popup = Some(Popup::Choice(c));
    }

    fn open_consent(&mut self, app: &App) {
        let zones = self.known_zones(app);
        let total = zones.as_ref().map(|z| z.len());
        let job = self.draft.to_job_lenient(&self.account(app));
        let in_scope = zones.map(|z| z.iter().filter(|(n, s)| job.in_scope(n, s)).count());
        self.popup = Some(Popup::Consent(ConsentPop::new(total, in_scope)));
    }

    /// Pencere eylemi.
    fn popup_action(&mut self, act: &Action, app: &mut App) -> Nav {
        let Some(p) = self.popup.as_mut() else {
            return Nav::Stay;
        };
        let r = p.handle(act);
        match r {
            PopResult::Stay => Nav::Stay,
            PopResult::Cancel => {
                self.popup = None;
                self.end_walk();
                self.after_name = None;
                // Yeni satırın ilk penceresinde Vazgeç: ekleme geri alınır (yarım satır kalmaz).
                if std::mem::take(&mut self.walk_added) {
                    if let Some(prev) = self.undo.drop_last() {
                        self.draft = prev;
                        self.issues_key.clear();
                        if let Some(ri) = self.rule_idx() {
                            let first = self.chips_of(ri).first().copied().unwrap_or(ChipId::Scope);
                            self.focus = Focus::Chip(first);
                        }
                        app.set_info("Ekleme iptal edildi; taslak değişmedi.");
                    }
                }
                if self.reopen_settings.is_some() {
                    return self.reopen_settings_popup(app);
                }
                Nav::Stay
            }
            PopResult::Done => {
                let p = self.popup.take().unwrap();
                self.popup_done(p, app)
            }
            PopResult::Button(b) => {
                let p = self.popup.take().unwrap();
                self.popup_button(p, b, app)
            }
        }
    }

    fn popup_button(&mut self, p: Popup, b: ButtonId, app: &mut App) -> Nav {
        match b {
            S_READ => {
                if let Popup::Text(tp) = &p {
                    if let TextTarget::Chip { rule, chip } = tp.target {
                        self.after_cache = Some((rule, chip));
                    }
                    // Yazılmış değer kaybolmasın: okuma öncesi taslağa yazılır (okuma bitince
                    // pencere bu değerle yeniden açılır).
                    if !tp.input.value().trim().is_empty() {
                        self.apply_text(tp, app);
                    }
                }
                self.reopen_settings = None;
                self.walk_added = false;
                self.end_walk();
                self.open_consent(app);
                Nav::Stay
            }
            S_PICK_ACCID => {
                self.awaiting_pick = Some(self.to_job_opt(app).and_then(|j| j.account_id));
                self.commit_to_app(app);
                Nav::Push(Target::CfAccounts { pick_for_job: true })
            }
            C_ALL | C_SCOPE => {
                self.reopen_settings = None;
                self.start_cache(app, b == C_SCOPE);
                Nav::Stay
            }
            C_LATER => {
                self.reopen_settings = None;
                self.after_cache = None;
                app.set_info("Kayıtlar okunmadı; öneriler ve canlı deneme kapalı.");
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }

    fn to_job_opt(&self, app: &App) -> Option<Job> {
        Some(self.draft.to_job_lenient(&self.account(app)))
    }

    /// Tamam: pencerenin durumunu taslağa uygular.
    fn popup_done(&mut self, p: Popup, app: &mut App) -> Nav {
        match p {
            Popup::Text(tp) => self.text_done(tp, app),
            Popup::Choice(c) => self.choice_done(c, app),
            Popup::Scope(sp) => {
                let res = sp.result();
                match sp.rule {
                    Some(ri) => {
                        self.edit_rule(ri, |r| r.zones = res);
                        self.after_ok(ri, ChipId::Scope, app)
                    }
                    None => {
                        let z = res.unwrap_or_default();
                        self.edit(|d| d.zones = z);
                        Nav::Stay
                    }
                }
            }
            Popup::Settings(sp) => {
                let Some(chip) = sp.selected_chip() else {
                    return Nav::Stay;
                };
                self.reopen_settings = Some((sp.rule, sp.row, sp.cur.cursor));
                self.open_chip(sp.rule, chip, app)
            }
            Popup::Consent(_) => Nav::Stay,
        }
    }

    fn text_done(&mut self, tp: TextPop, app: &mut App) -> Nav {
        if let TextTarget::Chip { rule: ri, chip } = tp.target {
            self.apply_text(&tp, app);
            return self.after_ok(ri, chip, app);
        }
        let v = tp.input.value().to_string();
        match tp.target {
            TextTarget::Job(f) => {
                if f == JobField::Name && default_job_name(&v) && self.after_name.is_some() {
                    app.set_warn("İşe bir ad verin (geçmişte ve işlem numarasında görünür).");
                    self.after_name = None;
                    return Nav::Stay;
                }
                self.edit(|d| match f {
                    JobField::Name => d.name = v.trim().to_string(),
                    JobField::Description => d.description = v.trim().to_string(),
                    JobField::AccountId => d.account_id = v.trim().to_string(),
                    _ => {}
                });
                if f == JobField::AccountId {
                    self.check_cache_account(app);
                }
                match (f, self.after_name.take()) {
                    (JobField::Name, Some(AfterName::Save)) => self.save(app, false),
                    (JobField::Name, Some(AfterName::Preview)) => self.preview(app),
                    _ => Nav::Stay,
                }
            }
            TextTarget::RuleName(ri) => {
                self.edit_rule(ri, |r| r.name = v.trim().to_string());
                Nav::Stay
            }
            TextTarget::LiveZones => {
                self.set_live_zones(&v, app);
                Nav::Stay
            }
            TextTarget::Chip { .. } => Nav::Stay,
        }
    }

    /// Metin penceresinin değerini parçaya yazar (Tamam ya da okuma öncesi).
    fn apply_text(&mut self, tp: &TextPop, app: &mut App) {
        let v = tp.input.value().to_string();
        if let TextTarget::Chip { rule: ri, chip } = tp.target {
            {
                let mut msg = None;
                match chip {
                    ChipId::Cond(ci, f) => {
                        let up = v.trim().to_ascii_uppercase();
                        if f == CondField::Type && !up.is_empty() {
                            self.last_type = up.clone();
                        }
                        self.edit_rule(ri, |r| {
                            if let Some(c) = r.conds.get_mut(ci) {
                                match f {
                                    CondField::Type => c.rtype = up,
                                    CondField::Name => c.name = v.trim().to_string(),
                                    CondField::Value => {
                                        c.mode = tp.mode;
                                        c.value = if tp.mode == MatchMode::Regex {
                                            v.clone()
                                        } else {
                                            v.trim().to_string()
                                        };
                                        c.case = tp.case;
                                    }
                                    CondField::Quant => {}
                                }
                            }
                        });
                    }
                    ChipId::Act(ai, f) => {
                        let up = v.trim().to_ascii_uppercase();
                        if f == ActField::Type && !up.is_empty() {
                            self.last_type = up.clone();
                        }
                        let single_cond = self.draft.rules[ri].conds.len() == 1;
                        self.edit_rule(ri, |r| {
                            if let Some(a) = r.acts.get_mut(ai) {
                                match f {
                                    ActField::Type => a.rtype = up,
                                    ActField::Name => a.name = v.trim().to_string(),
                                    ActField::Content => a.content = v.clone(),
                                    ActField::Select => {
                                        a.sel_mode = tp.mode;
                                        a.sel_value = match tp.mode {
                                            MatchMode::Any => String::new(),
                                            MatchMode::Regex => v.clone(),
                                            _ => v.trim().to_string(),
                                        };
                                        a.sel_case = tp.case;
                                        a.sel_set = true;
                                    }
                                    ActField::Ttl => a.ttl = v.trim().to_string(),
                                    ActField::Priority => a.priority = v.trim().to_string(),
                                    ActField::Comment => a.comment = v.trim().to_string(),
                                    _ => {}
                                }
                                // Listeden {match.*} seçildiyse ve tek koşul varsa: "her kayıt
                                // için" açılır ve SÖYLENİR (§3.6).
                                if tp.inserted_match && a.for_each.is_none() && single_cond {
                                    a.for_each = Some(1);
                                    msg = Some(format!("E{}: \"K1'in bulduğu HER kayıt için\" açıldı ({{match.*}} kullanıldığı için).", ai + 1));
                                }
                            }
                        });
                    }
                    _ => {}
                }
                if let Some(m) = msg {
                    app.set_info(m);
                }
            }
        }
    }

    fn choice_done(&mut self, c: Choice, app: &mut App) -> Nav {
        let i = c.selected();
        match c.target {
            ChoiceTarget::Start => {
                if i < templates::ALL.len() {
                    self.add_rule(templates::ALL[i], &Prefill::default(), app)
                } else if let Some(ri) = self.rule_idx() {
                    self.duplicate_rule(ri, app);
                    Nav::Stay
                } else {
                    Nav::Stay
                }
            }
            ChoiceTarget::Menu { rule: ri, row } => match i {
                0 => {
                    self.open_settings(ri, row, 0);
                    Nav::Stay
                }
                1 | 2 => {
                    self.move_row(ri, row, i == 1, app);
                    Nav::Stay
                }
                3 => {
                    self.edit_rule(ri, |r| match row {
                        RowRef::Cond(c) => r.duplicate_cond(c),
                        RowRef::Act(a) => r.duplicate_act(a),
                        _ => {}
                    });
                    app.set_info(
                        "Satır kopyalandı (altına). \"Her kayıt\" ayarları aynı koşulları göstermeye devam eder.",
                    );
                    Nav::Stay
                }
                _ => {
                    match row {
                        RowRef::Cond(ci) => {
                            self.edit_rule(ri, |r| r.remove_cond(ci));
                            app.set_info(format!(
                                "K{} silindi. Ctrl+Z ya da [Taslakta geri] (İş sekmesi) ile geri getirebilirsiniz.",
                                ci + 1
                            ));
                        }
                        RowRef::Act(ai) => {
                            self.edit_rule(ri, |r| {
                                r.acts.remove(ai);
                            });
                            app.set_info(format!(
                                "E{} silindi. Ctrl+Z ya da [Taslakta geri] (İş sekmesi) ile geri getirebilirsiniz.",
                                ai + 1
                            ));
                        }
                        _ => {}
                    }
                    let first = self.chips_of(ri).first().copied().unwrap_or(ChipId::Scope);
                    self.focus = Focus::Chip(first);
                    Nav::Stay
                }
            },
            ChoiceTarget::Chip { rule: ri, chip } => {
                self.edit_rule(ri, |r| match chip {
                    ChipId::Join(_) => {
                        r.join = if i == 1 {
                            crate::job::CondJoin::Any
                        } else {
                            crate::job::CondJoin::All
                        }
                    }
                    ChipId::Cond(ci, CondField::Quant) => {
                        if let Some(c) = r.conds.get_mut(ci) {
                            c.quant =
                                [Quantifier::Any, Quantifier::All, Quantifier::None][i.min(2)];
                        }
                    }
                    ChipId::Act(ai, f) => {
                        if let Some(a) = r.acts.get_mut(ai) {
                            match f {
                                ActField::Kind => a.kind = ActKind::ALL[i.min(2)],
                                ActField::Missing => {
                                    a.on_missing = if i == 1 {
                                        OnMissing::Skip
                                    } else {
                                        OnMissing::Create
                                    }
                                }
                                ActField::Dup => {
                                    a.on_dup = [
                                        OnDuplicates::Conflict,
                                        OnDuplicates::Collapse,
                                        OnDuplicates::UpdateAll,
                                    ][i.min(2)]
                                }
                                ActField::Repeat => a.for_each = (i > 0).then_some(i),
                                ActField::Proxied => {
                                    a.proxied = [None, Some(true), Some(false)][i.min(2)]
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                });
                self.after_ok(ri, chip, app)
            }
        }
    }

    fn toggle_rule(&mut self, ri: usize, app: &mut App) {
        self.edit_rule(ri, |r| r.enabled = !r.enabled);
        let on = self.draft.rules[ri].enabled;
        app.set_info(if on {
            format!("Kural {} açıldı.", ri + 1)
        } else {
            format!(
                "Kural {} kapatıldı: önizlemede ve uygulamada atlanır.",
                ri + 1
            )
        });
    }

    fn apply_fix(&mut self, n: usize, app: &mut App) -> Nav {
        let Some(ri) = self.rule_idx() else {
            return Nav::Stay;
        };
        let s = self.sentence_for(ri, None, self.only_row(), "");
        let Some(fix) = s.fixes.get(n).cloned() else {
            return Nav::Stay;
        };
        if let Fix::GotoRule(r) = fix {
            self.goto_tab(r + 1);
            return Nav::Stay;
        }
        let mut ok = false;
        self.edit_rule(ri, |r| ok = fix.apply(r));
        if ok {
            app.set_info(format!("Öneri uygulandı: {}.", fix.label()));
        }
        Nav::Stay
    }

    /// Panel taşıyorsa yalnız odaktaki satırın hata satırları açık.
    pub fn only_row(&self) -> Option<RowRef> {
        if !self.geo.overflow {
            return None;
        }
        self.geo.only_row
    }

    // ------------------------------------------------------------------ önbellek

    fn start_cache(&mut self, app: &mut App, scope_only: bool) {
        if app.profile.is_none() {
            app.set_error("Önce bir Cloudflare hesabı seçin.");
            return;
        }
        if self.known_zones(app).is_some() {
            self.start_records(app, scope_only);
        } else {
            let gen = app.start_query(QueryKind::Zones {
                account_id: self.effective_account_id(app),
            });
            self.cache_step = if gen == 0 {
                CacheStep::Idle
            } else {
                CacheStep::Zones { gen, scope_only }
            };
        }
    }

    fn start_records(&mut self, app: &mut App, scope_only: bool) {
        let zones_filter = if scope_only {
            let job = self.draft.to_job_lenient(&self.account(app));
            let names: Vec<String> = self
                .known_zones(app)
                .unwrap_or_default()
                .into_iter()
                .filter(|(n, s)| job.in_scope(n, s))
                .map(|(n, _)| n)
                .collect();
            if names.is_empty() {
                app.set_warn("Kapsamda okunacak alan adı yok.");
                self.cache_step = CacheStep::Idle;
                return;
            }
            Some(names.join(","))
        } else {
            None
        };
        let gen = app.start_query(QueryKind::Records(crate::query::RecordSearch {
            record_type: String::new(),
            name: None,
            zones: zones_filter,
            content_contains: None,
            account_id: self.effective_account_id(app),
        }));
        self.cache_step = if gen == 0 {
            CacheStep::Idle
        } else {
            CacheStep::Records { gen, scope_only }
        };
    }

    /// E1 tepede değilken biten okumanın sonucunu alır; iptal edilmiş okumayı bırakır
    /// ("okunuyor" durumunda takılı kalmaz).
    fn recover_query(&mut self, app: &mut App) {
        let done = |app: &App, gen: u64| app.query_gen() != gen || !app.query_running();
        match self.cache_step {
            CacheStep::Records { gen, scope_only } => {
                if app.last_records.as_ref().is_some_and(|(g, _)| *g == gen) {
                    let (_, r) = app.last_records.take().unwrap();
                    self.cache_step = CacheStep::Idle;
                    self.fill_cache(app, &r, scope_only);
                } else if done(app, gen) {
                    self.cache_step = CacheStep::Idle;
                    self.after_cache = None;
                    app.set_warn("Kayıt okuma tamamlanamadı (başka bir sorgu başladı); [Kayıtları oku…] ile yeniden okuyun.");
                }
            }
            CacheStep::Zones { gen, scope_only } => {
                if app.query_gen() == gen && !app.query_running() && self.known_zones(app).is_some()
                {
                    self.start_records(app, scope_only);
                } else if done(app, gen) {
                    self.cache_step = CacheStep::Idle;
                    self.after_cache = None;
                    app.set_warn(
                        "Alan adı listesi okunamadı; [Kayıtları oku…] ile yeniden deneyin.",
                    );
                }
            }
            CacheStep::Idle => {}
        }
        if self.zones_q != 0 && done(app, self.zones_q) {
            self.zones_q = 0;
            let zones = self.known_zones(app);
            if let Some(Popup::Scope(p)) = &mut self.popup {
                p.loading = false;
                if zones.is_some() {
                    let cur = p.result();
                    let mut np = ScopePop::new(p.rule, cur.as_ref(), zones);
                    np.default_text = p.default_text.clone();
                    np.use_default = p.use_default;
                    np.search = p.search.clone();
                    np.focus = p.focus;
                    *p = np;
                }
            }
        }
    }

    /// Süren kayıt okumasını durdurur (varsa).
    fn stop_reading(&mut self, app: &mut App, msg: &str) {
        if self.cache_step != CacheStep::Idle {
            app.cancel_query();
            self.cache_step = CacheStep::Idle;
            self.after_cache = None;
            app.set_info(msg);
        }
    }

    /// Önbellek seçili hesaba (profil + Account ID) ait değilse bırakılır.
    fn check_cache_account(&mut self, app: &mut App) {
        let Some(c) = &self.cache else { return };
        let same = app.profile.as_deref() == Some(c.profile.as_str())
            && self.effective_account_id(app) == c.account_id;
        if !same {
            self.cache = None;
            self.live_res = None;
            self.live_key.clear();
            self.live_only = None;
            app.set_warn(
                "Hesap değişti: okunmuş kayıtlar bırakıldı; [Kayıtları oku…] ile yeniden okuyun.",
            );
        }
    }

    /// Okuma sonucu → önbellek (alan adları `app.zone_cache`'ten).
    fn fill_cache(
        &mut self,
        app: &mut App,
        r: &crate::query::RecordSearchResult,
        scope_only: bool,
    ) {
        let Some(zc) = app.zone_cache.as_ref() else {
            return;
        };
        let job = self.draft.to_job_lenient(&self.account(app));
        let mut zones = vec![];
        for z in &zc.zones {
            if scope_only && !job.in_scope(&z.name, &z.status) {
                continue;
            }
            let err = r
                .errors
                .iter()
                .find(|e| e.starts_with(&format!("{}:", z.name)))
                .cloned();
            let recs: Vec<crate::model::DnsRecord> = r
                .found
                .iter()
                .filter(|(zn, _)| *zn == z.name)
                .map(|(_, rec)| rec.clone())
                .collect();
            zones.push((
                z.clone(),
                match err {
                    Some(e) => Err(e),
                    None => Ok(recs),
                },
            ));
        }
        self.cache = Some(RecordCache {
            profile: app.profile.clone().unwrap_or_default(),
            account_id: self.effective_account_id(app),
            complete: r.errors.is_empty(),
            zones,
            at: std::time::Instant::now(),
        });
        self.live_key.clear();
        app.record_cache = self.cache.clone();
        app.set_success(format!(
            "{} alan adının kayıtları okundu (yalnızca okundu; bellekte, diske yazılmadı).",
            self.cache.as_ref().map(|c| c.zones.len()).unwrap_or(0)
        ));
        if let Some((ri, chip)) = self.after_cache.take() {
            if self.popup.is_some() {
                // Açık pencere ezilmez (yazılan metin kaybolmasın).
                app.set_info("Kayıtlar okundu; öneriler hazır: parçada Enter ile açın.");
            } else if ri < self.draft.rules.len() {
                self.focus = Focus::Chip(chip);
                let _ = self.open_chip(ri, chip, app);
            }
        }
    }

    /// `[Alan adı seç…]`: canlı denemenin alan adları (okunmuş kayıtlar içinden).
    fn open_live_zones(&mut self) {
        let Some(c) = &self.cache else { return };
        let now = self
            .live_only
            .as_ref()
            .map(|z| z.iter().cloned().collect::<Vec<_>>().join(", "))
            .unwrap_or_default();
        let mut p = TextPop::new(
            TextTarget::LiveZones,
            TextKind::Plain,
            "Canlı deneme · Alan adları",
            &now,
        );
        p.label = "Alan adları".into();
        p.lead = vec![
            "Virgülle ayırın; * desen olur (örn. ornek.com.tr, *.org).".into(),
            "Boş bırakırsanız kapsamdaki bütün okunmuş alan adları denenir.".into(),
        ];
        p.sugg = c
            .zones
            .iter()
            .map(|(z, r)| {
                Sugg::value(
                    z.name.clone(),
                    match r {
                        Ok(v) => format!("{} kayıt", v.len()),
                        Err(_) => "okunamadı".into(),
                    },
                )
            })
            .collect();
        self.popup = Some(Popup::Text(p));
    }

    /// Alan adı listesini (virgüllü, glob) okunmuş alan adlarına çevirir; boş = hepsi.
    fn set_live_zones(&mut self, v: &str, app: &mut App) {
        let pats: Vec<String> = v
            .split(',')
            .map(|p| p.trim().to_ascii_lowercase())
            .filter(|p| !p.is_empty())
            .collect();
        self.live_key.clear();
        if pats.is_empty() {
            self.live_only = None;
            app.set_info("Canlı deneme kapsamdaki bütün okunmuş alan adlarında.");
            return;
        }
        let sel = crate::job::ZoneSelector {
            include: pats,
            exclude: vec![],
            active_only: false,
        };
        let set: BTreeSet<String> = self
            .cache
            .as_ref()
            .map(|c| {
                c.zones
                    .iter()
                    .filter(|(z, _)| sel.matches(&z.name, &z.status))
                    .map(|(z, _)| z.name.clone())
                    .collect()
            })
            .unwrap_or_default();
        if set.is_empty() {
            app.set_warn("Okunmuş alan adlarından hiçbiri bu desene uymuyor; seçim değişmedi.");
            return;
        }
        app.set_info(format!(
            "Canlı deneme yalnızca seçtiğiniz {} alan adında.",
            set.len()
        ));
        self.live_only = Some(set);
    }

    /// Canlı deneme sonucunu (gerekirse) yeniden hesaplar.
    pub fn refresh_live(&mut self, app: &App) {
        let Some(c) = &self.cache else {
            self.live_res = None;
            return;
        };
        let rule = if self.live_all { None } else { self.rule_idx() };
        let key = format!(
            "{}|{:?}|{:?}|{:?}",
            self.draft.fingerprint(),
            rule,
            c.at,
            self.live_only
        );
        if key == self.live_key {
            return;
        }
        self.live_key = key;
        if self
            .errors()
            .iter()
            .any(|e| rule.is_none() || e.rule == rule || e.rule.is_none())
        {
            self.live_res = None;
            return;
        }
        if let Some((_, r)) = self.live_memo.iter().find(|(k, _)| *k == self.live_key) {
            self.live_res = Some(r.clone());
            return;
        }
        let job = self.draft.to_job_lenient(&self.account(app));
        let res = live::run(&job, rule, c, self.live_only.as_ref());
        self.live_memo.push((self.live_key.clone(), res.clone()));
        if self.live_memo.len() > 8 {
            self.live_memo.remove(0);
        }
        self.live_res = Some(res);
    }

    // ------------------------------------------------------------------ app.job ile bağ

    /// Taslağı `app.job`'a yazar (geçersiz olsa da; kaydetme/önizleme öncesi).
    pub fn commit_to_app(&mut self, app: &mut App) {
        let job = self.draft.to_job_lenient(&self.account(app));
        self.committed = toml_of(&job);
        app.job = Some(LoadedJob {
            job,
            path: self.path.clone(),
            dirty: self.is_dirty(),
        });
    }

    pub fn is_dirty(&self) -> bool {
        self.draft.fingerprint() != self.saved_fp || self.base_dirty || self.path.is_none()
    }

    /// Başka ekranda `app.job` değişmişse taslağa alır.
    fn sync_from_app(&mut self, app: &mut App) {
        let Some(lj) = app.job.as_ref() else { return };
        let Some(prev) = &self.committed else { return };
        let now = toml_of(&lj.job);
        if now.as_ref() == Some(prev) {
            return;
        }
        let job = lj.job.clone();
        self.path = lj.path.clone();
        self.base_dirty = lj.dirty;
        let before = self.draft.clone();
        self.draft = JobDraft::from_job(&job);
        self.undo.push(before);
        self.committed = now;
        self.issues_key.clear();
        self.goto_tab(self.tab);
        app.set_info("İş başka bir ekranda değiştirildi; taslak güncellendi.");
    }

    fn preview(&mut self, app: &mut App) -> Nav {
        self.refresh_issues(app);
        if let Some(e) = self.errors().first() {
            app.set_warn(format!(
                "{} sorun var: {}. Önce düzeltin.",
                self.errors().len(),
                draft::issue_place(e)
            ));
            return Nav::Stay;
        }
        if default_job_name(&self.draft.name) {
            return self.ask_name(AfterName::Preview);
        }
        self.commit_to_app(app);
        preview_flow(app)
    }

    /// İş adı verilmemişse sorar (geçmişte ve işlem numarasında görünür); sonra `then`.
    fn ask_name(&mut self, then: AfterName) -> Nav {
        let suggested = self
            .draft
            .rules
            .iter()
            .map(|r| r.name.trim())
            .find(|n| !n.is_empty())
            .map(slug)
            .filter(|s| !default_job_name(s))
            .unwrap_or_default();
        let mut p = TextPop::new(
            TextTarget::Job(JobField::Name),
            TextKind::Plain,
            "İş · Ad",
            &suggested,
        );
        p.label = "İş adı".into();
        p.lead = vec![
            "İşe kısa bir ad verin; geçmişte ve işlem numarasında bu ad görünür.".into(),
            "Örn. a-kaydi-tasi, dmarc-ekle. Sonra İş sekmesinden değişir.".into(),
        ];
        self.after_name = Some(then);
        self.popup = Some(Popup::Text(p));
        Nav::Stay
    }

    fn save(&mut self, app: &mut App, save_as: bool) -> Nav {
        self.refresh_issues(app);
        let invalid = !self.errors().is_empty();
        if invalid && !save_as {
            app.set_warn("Önce sorunları düzeltin (ya da İş sekmesinde [Farklı kaydet…]).");
            return Nav::Stay;
        }
        if !invalid && default_job_name(&self.draft.name) && self.path.is_none() {
            return self.ask_name(AfterName::Save);
        }
        if invalid {
            return Nav::Modal(ModalKind::Ask(AskSpec {
                id: "ed.saveinvalid",
                title: "Geçersiz iş".into(),
                lines: vec![
                    "Bu iş geçersiz; önizlenemez. Yine de kaydedilsin mi?".into(),
                    "Dosya *.taslak.toml adıyla yazılır; sayı olmayan TTL gibi".into(),
                    "çevrilemeyen değerler dosyaya yazılmaz.".into(),
                ],
                safe: (ButtonId("ed.saveinvalid.no"), "Vazgeç".into()),
                danger: (
                    ButtonId("ed.saveinvalid.yes"),
                    "Taslak olarak kaydet".into(),
                ),
            }));
        }
        self.commit_to_app(app);
        match (&self.path, save_as) {
            (Some(p), false) => {
                let p = p.clone();
                match app.save_job(&p) {
                    Ok(()) => self.after_saved(app),
                    Err(e) => app.set_error(e),
                }
                Nav::Stay
            }
            _ => {
                self.pending_file_save = true;
                Nav::Modal(ModalKind::File(FileSpec {
                    purpose: FilePurpose::SaveJob,
                    suggested: format!("jobs/{}.toml", slug(&self.draft.name)),
                    then: None,
                }))
            }
        }
    }

    fn after_saved(&mut self, app: &mut App) {
        if let Some(lj) = &app.job {
            self.path = lj.path.clone();
            self.committed = toml_of(&lj.job);
        }
        self.saved_fp = self.draft.fingerprint();
        self.base_dirty = false;
        self.is_new = false;
    }

    fn on_modal_answer(&mut self, modal: &'static str, b: ButtonId, app: &mut App) -> Nav {
        match (modal, b.0) {
            // W-DOSYA her amaç için "ok" döner: yalnız iş kaydıysa kaydedildi sayılır (örnek
            // dosya yazmak kaydedilmemiş değişiklik korumasını silmez).
            ("file", "ok") => {
                if std::mem::take(&mut self.pending_file_save) {
                    self.after_saved(app);
                }
                Nav::Stay
            }
            ("ed.saveinvalid", "ed.saveinvalid.yes") => {
                self.commit_to_app(app);
                self.pending_file_save = true;
                Nav::Modal(ModalKind::File(FileSpec {
                    purpose: FilePurpose::SaveJob,
                    suggested: format!("jobs/{}.taslak.toml", slug(&self.draft.name)),
                    then: None,
                }))
            }
            ("wiz.token", "wiz.token.accounts") => Nav::Push(Target::Accounts),
            ("wiz.token", "wiz.token.try") => start_preview(app),
            _ => Nav::Stay,
        }
    }

    // ------------------------------------------------------------------ odak

    /// Tab sırası.
    pub fn focus_order(&self) -> Vec<Focus> {
        let mut v = vec![Focus::Strip];
        match self.rule_idx() {
            None => {
                if self.draft.rules.is_empty() {
                    v.push(Focus::Body);
                } else {
                    for f in job_tab::JOB_CHIPS {
                        v.push(Focus::Chip(ChipId::Job(f)));
                    }
                    v.push(Focus::Body);
                }
            }
            Some(ri) => {
                v.push(Focus::Title);
                v.push(Focus::Views);
                match self.view {
                    View::Sentence => {
                        for c in self.chips_of(ri) {
                            v.push(Focus::Chip(c));
                        }
                    }
                    View::Table => {
                        for c in table_view::TOP_CHIPS {
                            v.push(Focus::Chip(c));
                        }
                        v.push(Focus::Body);
                    }
                    View::Live | View::Toml => v.push(Focus::Body),
                }
            }
        }
        let mut edges = self.edges();
        if self.wide() && self.rule_idx().is_some() && self.view != View::Live {
            edges.extend(self.live_edges());
        }
        for b in edges {
            if b.enabled {
                v.push(Focus::Edge(b.id));
            }
        }
        v
    }

    fn cycle_focus(&mut self, fwd: bool) -> Nav {
        let o = self.focus_order();
        let i = o.iter().position(|f| *f == self.focus);
        let next = match (i, fwd) {
            (Some(i), true) if i + 1 < o.len() => o[i + 1],
            (Some(_), true) => return Nav::Ignored,
            (Some(0), false) => return Nav::Ignored,
            (Some(i), false) => o[i - 1],
            (None, _) => o[0],
        };
        self.focus = next;
        Nav::Stay
    }

    /// Paneldeki parçalar arasında ←→ (okuma sırası).
    fn chip_step(&mut self, d: isize) {
        let Some(ri) = self.rule_idx() else { return };
        let Focus::Chip(c) = self.focus else { return };
        let chips = match self.view {
            View::Table => table_view::TOP_CHIPS.to_vec(),
            _ => self.chips_of(ri),
        };
        if let Some(i) = chips.iter().position(|x| *x == c) {
            let j = (i as isize + d).clamp(0, chips.len() as isize - 1) as usize;
            self.focus = Focus::Chip(chips[j]);
        }
    }

    /// ↑↓: üst/alt satırda sütunca en yakın parça (son çizimin geometrisi).
    fn chip_vertical(&mut self, down: bool) {
        let Focus::Chip(c) = self.focus else { return };
        let Some((_, r)) = self.geo.chips.iter().find(|(x, _)| *x == c).copied() else {
            self.chip_step(if down { 1 } else { -1 });
            return;
        };
        let cands = self
            .geo
            .chips
            .iter()
            .filter(|(_, q)| if down { q.y > r.y } else { q.y < r.y });
        let best = cands.min_by_key(|(_, q)| {
            let dy = q.y.abs_diff(r.y) as u32;
            let dx = (q.x + q.width / 2).abs_diff(r.x + r.width / 2) as u32;
            dy * 1000 + dx
        });
        if let Some((x, _)) = best {
            self.focus = Focus::Chip(*x);
        } else if !down {
            self.focus = Focus::Views;
        }
    }

    // ------------------------------------------------------------------ düğmeler

    /// Panelin alt kenar düğmeleri.
    pub fn edges(&self) -> Vec<ButtonSpec> {
        let mk = |id: ButtonId, label: &str| ButtonSpec {
            id,
            ..ButtonSpec::new("", label)
        };
        match self.rule_idx() {
            None if self.draft.rules.is_empty() => vec![],
            None => vec![
                mk(E_SAVEAS, "Farklı kaydet…"),
                mk(E_EXAMPLE, "Örnek dosya yaz…"),
                mk(E_UNDO, "Taslakta geri")
                    .enabled_if(self.undo.can_undo(), "Taslakta geri alınacak adım yok."),
                mk(E_REDO, "İleri").enabled_if(self.undo.can_redo(), "İleri alınacak adım yok."),
            ],
            Some(ri) => match self.view {
                View::Live => self.live_edges(),
                View::Toml => vec![mk(
                    E_TOMLALL,
                    if self.toml_all {
                        "Bu kural"
                    } else {
                        "Tüm işin TOML'u"
                    },
                )],
                _ => {
                    let n = self.draft.rules.len();
                    let on = self.draft.rules[ri].enabled;
                    vec![
                        mk(E_COND, "+ Koşul"),
                        mk(E_ACT, "+ Eylem"),
                        mk(E_COPY, "Kopyala"),
                        mk(E_DEL, "Sil").danger(),
                        mk(E_UP, "↑").enabled_if(ri > 0, "Kural zaten en üstte."),
                        mk(E_DOWN, "↓").enabled_if(ri + 1 < n, "Kural zaten en altta."),
                        mk(E_TOGGLE, if on { "● Açık" } else { "○ Kapalı" }),
                    ]
                }
            },
        }
    }

    /// Canlı deneme düğmeleri: Narrow/Medium'da Canlı sekmesinin, Wide'da alttaki Canlı deneme
    /// panelinin alt kenarında (`Y` her iki yerde de aynı düğmedir).
    pub fn live_edges(&self) -> Vec<ButtonSpec> {
        let mk = |id: ButtonId, label: &str| ButtonSpec {
            id,
            ..ButtonSpec::new("", label)
        };
        let read = if self.cache.is_some() {
            mk(E_READ, "Yenile").key('Y')
        } else {
            mk(E_READ, "Kayıtları oku…").key('Y')
        };
        if self.reading() {
            // Okuma sürerken: klavye (D, Tab) ve fareyle durdurulur; her yerleşimde.
            return vec![
                mk(E_STOP, "Durdur").key('D'),
                read.enabled_if(false, "Okuma sürüyor; önce [Durdur (D)]."),
            ];
        }
        let pick = match &self.live_only {
            Some(z) => format!("Alan adı seç… ({})", z.len()),
            None => "Alan adı seç…".into(),
        };
        vec![
            read,
            mk(E_ZONES, &pick).enabled_if(
                self.cache.is_some(),
                "Önce kayıtları okuyun: [Kayıtları oku… (Y)].",
            ),
            mk(
                E_ALLRULES,
                if self.live_all {
                    "Bu kural"
                } else {
                    "Tüm kurallar"
                },
            ),
        ]
    }

    fn press_edge(&mut self, b: ButtonId, app: &mut App) -> Nav {
        let ri = self.rule_idx();
        match (b, ri) {
            (E_COND, Some(ri)) => self.add_cond(ri, app),
            (E_ACT, Some(ri)) => self.add_act(ri, app),
            (E_COPY, Some(ri)) => {
                self.duplicate_rule(ri, app);
                Nav::Stay
            }
            (E_DEL, Some(ri)) => {
                self.delete_rule(ri, app);
                Nav::Stay
            }
            (E_UP, Some(ri)) | (E_DOWN, Some(ri)) => {
                self.move_rule(ri, b == E_UP, app);
                self.focus = Focus::Edge(b);
                Nav::Stay
            }
            (E_TOGGLE, Some(ri)) => {
                self.toggle_rule(ri, app);
                Nav::Stay
            }
            (E_READ, _) => {
                self.open_consent(app);
                Nav::Stay
            }
            (E_ALLRULES, _) => {
                self.live_all = !self.live_all;
                Nav::Stay
            }
            (E_ZONES, _) => {
                self.open_live_zones();
                Nav::Stay
            }
            (E_TOMLALL, _) => {
                self.toml_all = !self.toml_all;
                self.toml_cur = ListCursor::default();
                Nav::Stay
            }
            (E_STOP, _) => {
                self.stop_reading(app, "Kayıt okuma durduruldu; okunanlar kullanılmaz.");
                Nav::Stay
            }
            (E_SAVEAS, _) => self.save(app, true),
            (E_EXAMPLE, _) => {
                self.pending_file_save = false;
                Nav::Modal(ModalKind::File(FileSpec {
                    purpose: FilePurpose::ExampleJob,
                    suggested: "jobs/ornek.toml".into(),
                    then: None,
                }))
            }
            (E_UNDO, _) => {
                self.undo(app);
                Nav::Stay
            }
            (E_REDO, _) => {
                self.redo(app);
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }

    // ------------------------------------------------------------------ eylemler

    fn handle(&mut self, act: &Action, app: &mut App) -> Nav {
        if let Action::ModalAnswer { modal, button } = act {
            return self.on_modal_answer(modal, *button, app);
        }
        if matches!(act, Action::Tick) {
            return Nav::Stay;
        }
        if self.popup.is_some() {
            return self.popup_action(act, app);
        }
        self.refresh_issues(app);
        // Genel
        match act {
            // Esc: E1'den geri (kaydedilmemişse Shell W-KAYIT sorar). Süren kayıt okuması
            // durdurulur (E1'den çıkınca arka planda sürmez).
            Action::Back => {
                self.stop_reading(app, "Kayıt okuma durduruldu (düzenleyiciden çıkıldı).");
                return Nav::Ignored;
            }
            Action::Move { up } => {
                self.move_focused(*up, app);
                return Nav::Stay;
            }
            Action::Undo => {
                self.undo(app);
                return Nav::Stay;
            }
            Action::Redo => {
                self.redo(app);
                return Nav::Stay;
            }
            // F5: Cümle ⇄ Canlı (Wide'da canlı panel hep görünür; odak kural paneline döner).
            Action::FKey(5) if self.rule_idx().is_some() => {
                if self.wide() {
                    self.focus = Focus::Body;
                } else if self.view == View::Live {
                    self.view = View::Sentence;
                    let ri = self.rule_idx().unwrap_or(0);
                    self.focus =
                        Focus::Chip(self.chips_of(ri).first().copied().unwrap_or(ChipId::Scope));
                } else {
                    // Canlı sekmesinde odak tabloya geçer (görünmeyen parçada kalmaz).
                    self.view = View::Live;
                    self.focus = Focus::Body;
                }
                return Nav::Stay;
            }
            Action::Press(b) => {
                if let Some(n) = FIX_IDS.iter().position(|x| x == b) {
                    return self.apply_fix(n, app);
                }
                return match *b {
                    B_PREVIEW => self.preview(app),
                    B_SAVE => self.save(app, false),
                    // + Kural: başlangıç listesi ("Boş kural" önceden seçili; Enter ile eklenir).
                    B_ADD | B_ADD_TAB => {
                        self.open_start_popup();
                        Nav::Stay
                    }
                    B_START => {
                        self.open_start_popup();
                        Nav::Stay
                    }
                    B_BACK => {
                        self.stop_reading(app, "Kayıt okuma durduruldu (düzenleyiciden çıkıldı).");
                        Nav::Pop
                    }
                    B_INSERT => {
                        let sp =
                            templates::ALL[self.start_cur.cursor.min(templates::ALL.len() - 1)];
                        self.add_rule(sp, &Prefill::default(), app)
                    }
                    b => self.press_edge(b, app),
                };
            }
            Action::FocusNext => return self.cycle_focus(true),
            Action::FocusPrev => return self.cycle_focus(false),
            Action::FocusEnter { from_end } => {
                let o = self.focus_order();
                if !o.contains(&self.focus) || *from_end {
                    self.focus = if *from_end { *o.last().unwrap() } else { o[0] };
                }
                return Nav::Stay;
            }
            Action::Click { target, repeat } => return self.click(*target, *repeat, app),
            Action::Scroll { target, lines } => {
                self.scroll_by(*target, *lines);
                return Nav::Stay;
            }
            Action::PageUp | Action::PageDown
                if !(self.focus == Focus::Body
                    && matches!(self.view, View::Toml | View::Live)
                    && self.rule_idx().is_some()) =>
            {
                let n = self.draft.rules.len();
                let t = if matches!(act, Action::PageUp) {
                    self.tab.saturating_sub(1)
                } else {
                    (self.tab + 1).min(n)
                };
                self.goto_tab(t);
                return Nav::Stay;
            }
            _ => {}
        }
        // Odak, görünümde olmayan bir parçada kaldıysa (ör. görünüm değişti) gövdeye alınır.
        if let Focus::Chip(c) = self.focus {
            if self.rule_idx().is_some()
                && matches!(self.view, View::Live | View::Toml)
                && !matches!(c, ChipId::Job(_))
            {
                self.focus = Focus::Body;
            }
        }
        match self.focus {
            Focus::Strip => self.strip_action(act, app),
            Focus::Title => match act {
                Action::Activate => match self.rule_idx() {
                    Some(ri) => self.open_chip(ri, ChipId::RuleName, app),
                    None => Nav::Stay,
                },
                Action::Down | Action::Right => {
                    self.focus = Focus::Views;
                    Nav::Stay
                }
                Action::Up | Action::Left => {
                    self.focus = Focus::Strip;
                    Nav::Stay
                }
                _ => Nav::Stay,
            },
            Focus::Views => {
                let vs = self.views();
                let i = vs.iter().position(|v| *v == self.view).unwrap_or(0);
                match act {
                    Action::Left => self.view = vs[(i + vs.len() - 1) % vs.len()],
                    Action::Right => self.view = vs[(i + 1) % vs.len()],
                    Action::Activate | Action::Down => {
                        let o = self.focus_order();
                        if let Some(p) = o.iter().position(|f| *f == Focus::Views) {
                            if let Some(n) = o.get(p + 1) {
                                self.focus = *n;
                            }
                        }
                    }
                    Action::Up => self.focus = Focus::Strip,
                    _ => {}
                }
                Nav::Stay
            }
            Focus::Chip(c) => self.chip_action(c, act, app),
            Focus::Body => self.body_action(act, app),
            Focus::Edge(b) => {
                let edges: Vec<ButtonId> = self
                    .edges()
                    .iter()
                    .filter(|e| e.enabled)
                    .map(|e| e.id)
                    .collect();
                let i = edges.iter().position(|x| *x == b).unwrap_or(0);
                match act {
                    Action::Left if i > 0 => self.focus = Focus::Edge(edges[i - 1]),
                    Action::Right if i + 1 < edges.len() => self.focus = Focus::Edge(edges[i + 1]),
                    Action::Activate | Action::Toggle => return self.press_edge(b, app),
                    Action::Up => {
                        let o = self.focus_order();
                        if let Some(p) = o.iter().position(|f| matches!(f, Focus::Edge(_))) {
                            if p > 0 {
                                self.focus = o[p - 1];
                            }
                        }
                    }
                    _ => {}
                }
                Nav::Stay
            }
        }
    }

    fn strip_action(&mut self, act: &Action, app: &mut App) -> Nav {
        let n = self.draft.rules.len();
        match act {
            Action::Left => {
                self.goto_tab(self.tab.saturating_sub(1));
                self.focus = Focus::Strip;
            }
            Action::Right => {
                self.goto_tab((self.tab + 1).min(n));
                self.focus = Focus::Strip;
            }
            Action::Up => {
                if self.geo.size != Some(SizeClass::Narrow) {
                    self.goto_tab(self.tab.saturating_sub(1));
                    self.focus = Focus::Strip;
                }
            }
            Action::Down => {
                if self.geo.size != Some(SizeClass::Narrow) && self.tab < n {
                    self.goto_tab(self.tab + 1);
                    self.focus = Focus::Strip;
                } else {
                    return self.cycle_focus(true);
                }
            }
            Action::Activate => return self.cycle_focus(true),
            Action::Toggle => {
                if let Some(ri) = self.rule_idx() {
                    self.toggle_rule(ri, app);
                }
            }
            Action::Home => self.goto_tab(0),
            Action::End => self.goto_tab(n),
            _ => {}
        }
        Nav::Stay
    }

    fn chip_action(&mut self, c: ChipId, act: &Action, app: &mut App) -> Nav {
        let ri = self.rule_idx();
        // Tablo: başlık parçalarından ↓ satırlara iner (←→ parçalar arasında kalır).
        if self.view == View::Table && matches!(act, Action::Down) && ri.is_some() {
            self.focus = Focus::Body;
            self.tcell.0 = 0;
            return Nav::Stay;
        }
        match act {
            Action::Left => self.chip_step(-1),
            Action::Right => self.chip_step(1),
            Action::Up => self.chip_vertical(false),
            Action::Down => self.chip_vertical(true),
            Action::Home => {
                if let Some(ri) = ri {
                    if let Some(f) = self.chips_of(ri).first() {
                        self.focus = Focus::Chip(*f);
                    }
                }
            }
            Action::End => {
                if let Some(ri) = ri {
                    if let Some(f) = self.chips_of(ri).last() {
                        self.focus = Focus::Chip(*f);
                    }
                }
            }
            Action::Activate => {
                return match (c, ri) {
                    (ChipId::Job(f), _) => self.open_job_field(f, app),
                    (_, Some(ri)) => self.open_chip(ri, c, app),
                    _ => Nav::Stay,
                };
            }
            Action::Toggle => {
                if let (ChipId::Enabled, Some(ri)) = (c, ri) {
                    self.toggle_rule(ri, app);
                }
            }
            _ => {}
        }
        Nav::Stay
    }

    fn body_action(&mut self, act: &Action, app: &mut App) -> Nav {
        let Some(ri) = self.rule_idx() else {
            if self.draft.rules.is_empty() {
                let n = templates::ALL.len();
                return match self.start_cur.handle(act, START, n) {
                    crate::tui::widgets::check_list::ListEvent::Activate(i) => {
                        self.add_rule(templates::ALL[i], &Prefill::default(), app)
                    }
                    _ => Nav::Stay,
                };
            }
            let n = self.draft.rules.len();
            return match self.rules_cur.handle(act, RULES, n) {
                crate::tui::widgets::check_list::ListEvent::Activate(i) => {
                    self.goto_tab(i + 1);
                    Nav::Stay
                }
                crate::tui::widgets::check_list::ListEvent::Toggle(i) => {
                    self.toggle_rule(i, app);
                    Nav::Stay
                }
                _ => {
                    if matches!(act, Action::Up) && self.rules_cur.cursor == 0 {
                        self.focus = Focus::Chip(ChipId::Job(JobField::Description));
                    }
                    Nav::Stay
                }
            };
        };
        match self.view {
            View::Table => self.table_action(ri, act, app),
            View::Live => {
                let n = self.live_res.as_ref().map(|r| r.rows.len()).unwrap_or(0);
                self.live_cur.handle(act, LIVE, n);
                if matches!(act, Action::Left | Action::Right) {
                    self.live_all = !self.live_all;
                }
                Nav::Stay
            }
            View::Toml => {
                let n = self.toml_lines(app).len();
                self.toml_cur.handle(act, TOML, n);
                Nav::Stay
            }
            View::Sentence => Nav::Stay,
        }
    }

    fn click(&mut self, target: HitTarget, repeat: bool, app: &mut App) -> Nav {
        match target {
            HitTarget::Tab { group, index } if group == STRIP => {
                let n = self.draft.rules.len();
                if index > n {
                    self.open_start_popup();
                    return Nav::Stay;
                }
                if index == self.tab && self.focus == Focus::Strip {
                    return self.cycle_focus(true);
                }
                self.goto_tab(index);
                self.focus = Focus::Strip;
                Nav::Stay
            }
            HitTarget::Tab { group, index } if group == VIEWS => {
                if let Some(v) = self.views().get(index) {
                    self.view = *v;
                    self.focus = Focus::Views;
                }
                Nav::Stay
            }
            HitTarget::Tab { group, index } if group == LIVE_VIEW => {
                self.live_all = index == 1;
                Nav::Stay
            }
            HitTarget::Chip { group, index } if group == SENT || group == TOPSENT => {
                let Some(ri) = self.rule_idx() else {
                    return Nav::Stay;
                };
                let chips: Vec<ChipId> = if group == TOPSENT {
                    table_view::TOP_CHIPS.to_vec()
                } else {
                    self.geo_sentence_chips(ri)
                };
                let Some(c) = chips.get(index).copied() else {
                    return Nav::Stay;
                };
                self.focus = Focus::Chip(c);
                self.end_walk();
                self.open_chip(ri, c, app)
            }
            HitTarget::Chip { group, index } if group == JOBSENT => {
                let Some(f) = job_tab::JOB_CHIPS.get(index).copied() else {
                    return Nav::Stay;
                };
                self.focus = Focus::Chip(ChipId::Job(f));
                self.open_job_field(f, app)
            }
            HitTarget::Chip { group, .. } if group == TITLE => {
                self.focus = Focus::Title;
                match self.rule_idx() {
                    Some(ri) => self.open_chip(ri, ChipId::RuleName, app),
                    None => Nav::Stay,
                }
            }
            HitTarget::Row { list, index } if list == START => {
                self.focus = Focus::Body;
                let again = repeat && self.start_cur.cursor == index;
                self.start_cur.cursor = index.min(templates::ALL.len() - 1);
                if again {
                    return self.add_rule(
                        templates::ALL[self.start_cur.cursor],
                        &Prefill::default(),
                        app,
                    );
                }
                Nav::Stay
            }
            HitTarget::Row { list, index } if list == RULES => {
                self.focus = Focus::Body;
                let again = repeat && self.rules_cur.cursor == index;
                self.rules_cur.cursor = index;
                if again {
                    self.goto_tab(index + 1);
                }
                Nav::Stay
            }
            HitTarget::Row { list, index } if list == LEFT => {
                if index == self.tab && self.focus == Focus::Strip {
                    return self.cycle_focus(true);
                }
                self.goto_tab(index);
                self.focus = Focus::Strip;
                Nav::Stay
            }
            HitTarget::Row { list, index } if list == LIVE => {
                self.focus = Focus::Body;
                self.live_cur.cursor = index;
                Nav::Stay
            }
            HitTarget::Row { list, index } if list == TCOND || list == TACT => {
                let ri = match self.rule_idx() {
                    Some(r) => r,
                    None => return Nav::Stay,
                };
                let nc = self.draft.rules[ri].conds.len();
                let row = if list == TCOND { index } else { nc + index };
                let again = repeat && self.tcell.0 == row;
                self.tcell.0 = row;
                self.focus = Focus::Body;
                if again {
                    return self.table_open(ri, app);
                }
                Nav::Stay
            }
            HitTarget::Row { list, index } if list == TOML => {
                self.focus = Focus::Body;
                self.toml_cur.cursor = index;
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }

    fn geo_sentence_chips(&self, ri: usize) -> Vec<ChipId> {
        self.sentence_for(ri, None, self.only_row(), "").chips
    }

    fn scroll_by(&mut self, target: Option<crate::tui::hit::ScrollId>, lines: i16) {
        match target {
            Some(id) if id == TOML.scroll_id() => {
                let c = self.toml_cur.cursor as i32 + lines as i32;
                self.toml_cur.cursor = c.max(0) as usize;
            }
            Some(id) if id == LIVE.scroll_id() => {
                let n = self.live_res.as_ref().map(|r| r.rows.len()).unwrap_or(0);
                self.live_cur.scroll(lines, n);
            }
            Some(id) if id == START.scroll_id() => {
                self.start_cur.scroll(lines, templates::ALL.len())
            }
            Some(id) if id == RULES.scroll_id() => {
                self.rules_cur.scroll(lines, self.draft.rules.len())
            }
            _ => {
                let s = self.scroll as i32 + lines as i32;
                self.scroll = s.max(0) as u16;
            }
        }
    }
}

// ---------------------------------------------------------------------- Screen

impl Screen for Editor {
    fn id(&self) -> ScreenId {
        ScreenId::Editor
    }

    fn step(&self, _app: &App) -> StepLine {
        StepLine::flow(1, Safety::NoChangeShort)
    }

    fn info(&self, app: &App) -> [String; 2] {
        let fit = |s: String, m: usize| crate::tui::text::truncate(&s, m);
        let (a, b) = self.info_lines(app);
        [fit(a, 77), fit(b, 79)]
    }

    fn warnings(&self, app: &App) -> Vec<String> {
        let mut v = vec![];
        let acc = self.account(app);
        if let Some(p) = &app.profile {
            if !acc.is_empty() && &acc != p {
                let core = app.job_mismatch();
                if core != Some((acc.clone(), p.clone())) {
                    v.push(format!(
                        "Bu iş '{acc}' hesabı için yazılmış; seçili hesap '{p}'"
                    ));
                }
            }
        }
        v
    }

    fn buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        let errs = self.errors();
        let reason = errs
            .first()
            .map(|e| {
                format!(
                    "{} sorun var: {}. Önce düzeltin.",
                    errs.len(),
                    draft::issue_place(e)
                )
            })
            .unwrap_or_default();
        let popup = self.popup.is_some();
        let pop_reason = "Önce açık pencereyi kapatın (Enter Tamam · Esc Vazgeç).";
        let gate = |b: ButtonSpec| {
            if popup {
                b.enabled_if(false, pop_reason)
            } else {
                b
            }
        };
        if self.draft.rules.is_empty() {
            return vec![
                gate(ButtonSpec::new(B_INSERT.0, "Ekle").primary()),
                gate(
                    ButtonSpec::new(B_PREVIEW.0, "Önizle")
                        .key('P')
                        .enabled_if(false, "Önce bir kural ekleyin."),
                ),
                gate(
                    ButtonSpec::new(B_SAVE.0, "Kaydet")
                        .key('S')
                        .enabled_if(false, "Önce bir kural ekleyin."),
                ),
                gate(ButtonSpec::new(B_BACK.0, "Geri")),
            ];
        }
        vec![
            gate(
                ButtonSpec::new(B_PREVIEW.0, "Önizle")
                    .key('P')
                    .primary()
                    .enabled_if(errs.is_empty(), reason.clone()),
            ),
            gate(
                ButtonSpec::new(B_SAVE.0, "Kaydet")
                    .key('S')
                    .enabled_if(errs.is_empty(), reason),
            ),
            gate(ButtonSpec::new(B_ADD.0, "+ Kural").key('N')),
            gate(ButtonSpec::new(B_START.0, "Başlangıç…").key('B')),
            gate(ButtonSpec::new(B_BACK.0, "Geri")),
        ]
    }

    fn inline_buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        if self.popup.is_some() {
            return vec![];
        }
        let mut v = self.edges();
        // Wide: Canlı deneme ayrı paneldir; düğmeleri (ve `Y` kısayolu) onun kenarındadır.
        if self.wide() && self.rule_idx().is_some() && self.view != View::Live {
            v.extend(self.live_edges());
        }
        if self.draft.rules.is_empty() {
            v.push(ButtonSpec {
                id: B_ADD_TAB,
                ..ButtonSpec::new("", "+ Kural").key('N')
            });
        }
        v
    }

    fn context(&self, _app: &App) -> Option<String> {
        let ri = self.rule_idx()?;
        let mut s = format!("Kural {}/{}", ri + 1, self.draft.rules.len());
        if let Focus::Chip(c) = self.focus {
            match c.row() {
                RowRef::Cond(i) => s.push_str(&format!(" · K{}", i + 1)),
                RowRef::Act(i) => s.push_str(&format!(" · E{}", i + 1)),
                _ => {}
            }
        }
        let n = draft::rule_errors(&self.issues, ri);
        if n > 0 {
            s.push_str(&format!(" · ✗ {n}"));
        }
        Some(s)
    }

    fn idle_message(&self, _app: &App) -> Option<String> {
        if self.popup.is_some() {
            return Some(MSG_POPUP.into());
        }
        if self.draft.rules.is_empty() {
            let (t, d) = templates::title(templates::ALL[self.start_cur.cursor.min(8)]);
            return Some(format!("{t}: {d}."));
        }
        Some(match self.focus {
            Focus::Chip(c) => chip_help(c),
            Focus::Strip => {
                "Kurallar sırayla değerlendirilir; hepsi alan adının İLK haline bakar.".into()
            }
            Focus::Title => "Kural adı plan notlarında görünür; Enter ile değiştirin.".into(),
            _ => match self.view {
                View::Live => {
                    "Bu sekmede hiçbir şey değişmez; sonuçlar okunmuş kayıtlara göredir.".into()
                }
                View::Toml => "Kaydedince dosya hep [[rules]] biçiminde yazılır.".into(),
                _ => match &self.path {
                    Some(p) => format!("Kaydet: {} dosyasına yazar. DNS'e dokunmaz.", p.display()),
                    None => "Kaydet: iş tanımını jobs/ klasörüne yazar. DNS'e dokunmaz.".into(),
                },
            },
        })
    }

    fn key_hint(&self, _app: &App) -> Option<String> {
        if let Some(p) = &self.popup {
            return Some(p.hint());
        }
        Some(match (self.rule_idx(), self.focus) {
            (None, _) if self.draft.rules.is_empty() => {
                " ↑↓ hareket · Enter ekle · Tab sonraki · Esc geri · F1 yardım".into()
            }
            (None, _) => {
                " ↑↓ kural · Enter git · Space aç/kapa · Tab sonraki · Esc geri · F1".into()
            }
            (Some(_), Focus::Strip) => {
                " ←→ kural · Enter gir · Space aç/kapa · Alt+↑↓ taşı · Ctrl+Z geri · F1".into()
            }
            (Some(_), Focus::Body) if self.view == View::Table => {
                " ↑↓ satır · ←→ hücre · Enter düzenle · PgUp/PgDn kural · F1".into()
            }
            (Some(_), Focus::Body) if self.view == View::Toml => {
                " ↑↓ PgUp/PgDn kaydır · Tab sonraki · Esc geri · F1 yardım".into()
            }
            (Some(_), Focus::Body) if self.view == View::Live => {
                " ↑↓ satır · ←→ görünüm · Y yenile · F5 Cümle · Tab sonraki · F1".into()
            }
            (Some(_), _) if self.view == View::Live => {
                " Tab sonraki · Y oku/yenile · F5 Cümle · Ctrl+Z geri · Esc geri · F1".into()
            }
            _ => " ←→ parça · Enter düzenle · Alt+↑↓ taşı · Ctrl+Z geri · F5 canlı · F1".into(),
        })
    }

    fn focus_in_text(&self) -> bool {
        self.popup.as_ref().is_some_and(|p| p.in_text())
    }

    fn captures_typing(&self) -> bool {
        self.popup.is_some()
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        self.render_all(f, area, app, hits);
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        if self.start.is_some() {
            self.init(app);
        }
        let nav = self.handle(act, app);
        // Shell açıklama satırlarını içerikten ÖNCE çizer: sorunlar burada tazelenir.
        self.refresh_issues(app);
        nav
    }

    fn on_show(&mut self, app: &mut App) -> Nav {
        self.issues_key.clear();
        if self.start.is_some() {
            self.init(app);
            self.adopt_cache(app);
            self.refresh_issues(app);
            return if self.popup.is_none() && self.walking() {
                self.walk_next(app)
            } else {
                Nav::Stay
            };
        }
        // Bu ekran tepede değilken biten/iptal edilen okumalar
        self.recover_query(app);
        // Hesaplar ekranından dönüş
        if let Some(p) = app.profile.clone() {
            let follow = self.pending_account_change || self.is_new;
            if follow && self.draft.account.as_deref() != Some(p.as_str()) {
                self.edit(|d| d.account = Some(p.clone()));
                app.set_info(format!("İşin hesabı: {p}"));
            }
        }
        self.pending_account_change = false;
        if let Some(before) = self.awaiting_pick.take() {
            if let Some(v) = crate::tui::screens::accounts::kit::take_picked_account_id(app) {
                self.edit(|d| d.account_id = v.clone().unwrap_or_default());
                app.set_info(if v.is_some() {
                    "Account ID listeden seçildi."
                } else {
                    "Account ID kısıtı kaldırıldı (hesabınki kullanılır)."
                });
                self.check_cache_account(app);
                return Nav::Stay;
            }
            if let Some(lj) = &app.job {
                if lj.job.account_id != before {
                    let v = lj.job.account_id.clone().unwrap_or_default();
                    self.edit(|d| d.account_id = v);
                    self.committed = toml_of(&lj.job);
                    app.set_info("Account ID listeden seçildi.");
                    self.check_cache_account(app);
                    return Nav::Stay;
                }
            }
        }
        self.check_cache_account(app);
        self.sync_from_app(app);
        // P1 `[ İşi düzenle ]` yığındaki bu E1'e döndü: seçilen kurala/eyleme odaklan.
        if let Some(f) = app.editor_focus.take() {
            self.popup = None;
            self.walk.clear();
            self.focus_on(f.rule, f.action);
        }
        self.refresh_issues(app);
        Nav::Stay
    }

    fn on_bg(&mut self, msg: &BgMsg, app: &mut App) -> Nav {
        if let BgMsg::Query { gen, result } = msg {
            if *gen == self.zones_q && self.zones_q != 0 {
                self.zones_q = 0;
                let zones = self.known_zones(app);
                if let Some(Popup::Scope(p)) = &mut self.popup {
                    p.loading = false;
                    if zones.is_some() {
                        let cur = p.result();
                        let rule = p.rule;
                        let mut np = ScopePop::new(rule, cur.as_ref(), zones);
                        np.default_text = p.default_text.clone();
                        np.use_default = p.use_default;
                        np.search = p.search.clone();
                        np.focus = p.focus;
                        *p = np;
                    }
                }
            }
            match self.cache_step {
                CacheStep::Zones { gen: g, scope_only } if g == *gen => match result {
                    Ok(QueryResult::Zones(_)) => self.start_records(app, scope_only),
                    _ => {
                        self.cache_step = CacheStep::Idle;
                        app.set_error(
                            "Alan adı listesi okunamadı; öneriler ve canlı deneme kapalı.",
                        );
                    }
                },
                CacheStep::Records { gen: g, scope_only } if g == *gen => {
                    self.cache_step = CacheStep::Idle;
                    app.last_records = None;
                    match result {
                        Ok(QueryResult::Records(r)) => self.fill_cache(app, r, scope_only),
                        Err(e) => app.set_error(format!(
                            "Kayıtlar okunamadı: {}",
                            crate::tui::text::first_line(e)
                        )),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Nav::Stay
    }

    fn unsaved(&self, _app: &App) -> Option<String> {
        if self.start.is_some() {
            return None;
        }
        // Hiç kural eklenmemiş yeni iş "kaydedilmemiş" sayılmaz.
        if self.is_new && self.draft.rules.is_empty() && self.draft.fingerprint() == self.saved_fp {
            return None;
        }
        self.is_dirty().then(|| self.draft.name.clone())
    }

    fn commit_draft(&mut self, app: &mut App) {
        if self.start.is_some() {
            return;
        }
        self.commit_to_app(app);
    }

    fn draft_errors(&self, app: &App) -> usize {
        if self.start.is_some() {
            return 0;
        }
        check(&self.draft, &self.ctx(app))
            .iter()
            .filter(|i| i.is_error())
            .count()
    }
}

impl Editor {
    fn info_lines(&self, app: &App) -> (String, String) {
        let _ = app;
        if self.draft.rules.is_empty() {
            return (
                "İş = sıralı kurallar. Kural = EĞER (kapsam, koşullar) İSE (eylemler).".into(),
                "→ Şimdi: boş bir kuralla başlayın ya da bir başlangıç noktası seçin.".into(),
            );
        }
        if let Some(p) = &self.popup {
            return match p {
                Popup::Consent(_) => (
                    "Kayıtlar yalnızca OKUNUR, bellekte tutulur; DNS'e dokunulmaz.".into(),
                    "→ Şimdi: okunacak alan adlarını seçin ya da [ Şimdi değil ].".into(),
                ),
                Popup::Choice(_) => (
                    "Hiçbir alan kilitli değildir; her seçim sonradan değişir.".into(),
                    format!(
                        "→ Şimdi: {}: ↑↓ ile seçin, Enter Tamam, Esc Vazgeç.",
                        p.title()
                    ),
                ),
                _ => (
                    "Hiçbir alan kilitli değildir; listede olmayan değer de yazılabilir.".into(),
                    format!(
                        "→ Şimdi: {}: yazın ya da seçin; Enter Tamam, Esc Vazgeç.",
                        p.title()
                    ),
                ),
            };
        }
        let Some(ri) = self.rule_idx() else {
            return (
                "İş ayarları ve kuralların özeti. Kurallar yukarıdan aşağı değerlendirilir.".into(),
                "→ Şimdi: bir kurala gidin (Enter) ya da işin varsayılan kapsamını seçin.".into(),
            );
        };
        match self.view {
            View::Live => (
                "Canlı deneme: okunmuş kayıtlarla kural YERELDE denenir. DNS değişmez.".into(),
                if self.cache.is_none() {
                    "→ Şimdi: [Kayıtları oku…] ile kayıtları bir kez okuyun (yalnızca okur).".into()
                } else {
                    "→ Şimdi: sonucu inceleyin; Cümle sekmesinde değiştirdikçe burası yenilenir."
                        .into()
                },
            ),
            View::Toml => (
                "Bu kuralın dosyaya yazılacak hali (salt okunur). Düzenleme Cümle'den.".into(),
                "→ Şimdi: kaydırarak inceleyin. Metin seçmek için Shift + fare.".into(),
            ),
            View::Table => (
                "Tablo görünümü: aynı kural, sütunlar halinde. Değişiklikler ortaktır.".into(),
                "→ Şimdi: ↑↓ satır, ←→ hücre, Enter düzenle.".into(),
            ),
            View::Sentence => {
                let (n, off) = self.draft.counts();
                let first = if off > 0 {
                    format!(
                        "{n} kural, {off}'i kapalı. Kapalı kural önizlemede ve uygulamada atlanır."
                    )
                } else {
                    "Kurallar sırayla değerlendirilir; hepsi alan adının İLK haline bakar.".into()
                };
                let second = match self
                    .errors()
                    .into_iter()
                    .find(|e| e.rule == Some(ri))
                    .or_else(|| self.errors().into_iter().next())
                {
                    Some(e) => format!(
                        "→ Şimdi: {} eksik/hatalı: parçada Enter ya da öneriyi alın.",
                        draft::issue_place(e)
                    ),
                    None => "→ Şimdi: [ Önizle ] ile neyin değişeceğini görün.".into(),
                };
                (first, second)
            }
        }
    }
}

/// Odaktaki parçanın kısa açıklaması (mesaj satırı).
pub fn chip_help(c: ChipId) -> String {
    match c {
        ChipId::Scope => "Kapsam: bu kural hangi alan adlarına bakar (boş = işin kapsamı).".into(),
        ChipId::Join(_) => "Bağlaç: koşulların hepsi mi (VE), biri mi (VEYA) yeterli.".into(),
        ChipId::Cond(i, CondField::Type) => {
            format!("K{} › Tip: hangi tür kayda bakılır (A, MX, TXT…).", i + 1)
        }
        ChipId::Cond(i, CondField::Name) => format!(
            "K{} › Ad: @ alan adının kendisi, * her ad, desen de olur.",
            i + 1
        ),
        ChipId::Cond(i, CondField::Quant) => format!(
            "K{} › Kaç kayıt: en az biri / hepsi / hiçbiri (olumsuz).",
            i + 1
        ),
        ChipId::Cond(i, CondField::Value) => format!(
            "K{} › Değer: kaydın içeriği bununla karşılaştırılır.",
            i + 1
        ),
        ChipId::Act(i, ActField::Repeat) => format!(
            "E{} › Tekrar: eylem, koşulun bulduğu her kayıt için ayrı uygulanır.",
            i + 1
        ),
        ChipId::Act(i, ActField::Kind) => format!(
            "E{} › Tür: AYARLA / DEĞİŞTİR / SİL; alanlar korunur.",
            i + 1
        ),
        ChipId::Act(i, ActField::Select) => format!(
            "E{} › Hangisi: dokunulacak mevcut kayıt(lar)ı seçer.",
            i + 1
        ),
        ChipId::Act(i, ActField::Content) => format!(
            "E{} › Yeni değer: {{zone}} gibi yer tutucular kullanılabilir.",
            i + 1
        ),
        ChipId::Act(i, _) => format!(
            "E{}: Enter ile değiştirin; [Tüm ayarlar…] satır menüsünde.",
            i + 1
        ),
        ChipId::Menu(_) => "Satır menüsü: Tüm ayarlar, taşı, kopyala, sil.".into(),
        ChipId::AddCond => "Koşul ekle: yalnızca koşulu sağlayan alan adlarında çalışır.".into(),
        ChipId::AddAct => "Eylem ekle: kural yalnızca rapor ediyorsa eylemsiz kalabilir.".into(),
        ChipId::RuleName => "Kural adı plan notlarında görünür.".into(),
        ChipId::Enabled => "Kapalı kural önizlemede ve uygulamada atlanır.".into(),
        ChipId::Job(JobField::Scope) => {
            "Kapsam: kendi kapsamı olmayan kurallar bu alan adlarına bakar.".into()
        }
        ChipId::Job(_) => "İş ayarı: Enter ile değiştirin.".into(),
    }
}

/// Eski biçimli dosya mı (en üstte `[[conditions]]`/`[[actions]]`)?
pub fn is_legacy_toml(s: &str) -> bool {
    s.lines().any(|l| {
        let l = l.trim_start();
        l.starts_with("[[conditions]]") || l.starts_with("[[actions]]")
    })
}

/// `app.job` hazırken önizleme akışı: hesap uyuşmazlığı → W-UYUSMAZ; token etkin değil →
/// W-SOR; aksi halde tarama + P0. (I1 de kullanır.)
pub fn preview_flow(app: &mut App) -> Nav {
    if let Some((job_account, selected)) = app.job_mismatch() {
        return Nav::Modal(ModalKind::Mismatch {
            job_account,
            selected,
            then: Box::new(Nav::Push(Target::Scan(ScanPurpose::Plan))),
        });
    }
    if let Some(st) = app.token_inactive() {
        return Nav::Modal(ModalKind::Ask(AskSpec {
            id: "wiz.token",
            title: "Token etkin değil".into(),
            lines: vec![
                format!("Seçili hesabın token'ı tanınıyor ama etkin değil ('{st}')."),
                "Önizleme büyük olasılıkla başarısız olur.".into(),
            ],
            safe: (ButtonId("wiz.token.accounts"), "Hesaplara git".into()),
            danger: (ButtonId("wiz.token.try"), "Yine de dene".into()),
        }));
    }
    start_preview(app)
}

/// `app.start_plan()` + P0.
pub fn start_preview(app: &mut App) -> Nav {
    if app.start_plan() {
        Nav::Push(Target::Scan(ScanPurpose::Plan))
    } else {
        Nav::Stay
    }
}

pub fn toml_of(j: &Job) -> Option<String> {
    j.to_toml().ok()
}

/// Seviye kısayolu (testler).
pub fn level_errors(is: &[DraftIssue]) -> usize {
    is.iter().filter(|i| i.level == Level::Error).count()
}
