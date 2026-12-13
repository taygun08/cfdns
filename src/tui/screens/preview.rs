//! P1 — Önizleme (sekmeler: Değişecekler / Çakışma-Hata / Tümü / Alan adları / Kurallar; geri
//! alma kipi R1). Spesifikasyon v2 §4.8, R1 §4.13.
//!
//! Yerleşim (80x24, içerik 17 satır; uyarı şeridi varken 16):
//! - 0: sekme satırı (`tabs::render_row`, sayılı).
//! - Ana panel (`panel`, odakta `Thick`): üst kenarda `[ Ara… (/) ]`, 1. iç satır araç çubuğu
//!   (seçim düğmeleri, `Kural [hepsi ▾]` süzgeci, uyarı düğmesi), altında `table` (başlık,
//!   `▶`, onay sütunu, kenarda kaydırma çubuğu, alt kenarda `1-5 / 7`).
//! - Ayrıntı paneli: imleçteki satırın ÖNCE/SONRA'sı, `Neden: Kural n 'ad' · E1 …` satırı; alan
//!   adında kural kural "neden?", kuralda cümle + uyduğu alan adları. 120x40 ve üstünde (`Wide`)
//!   ayrıntı paneli sağda tam yükseklikte durur.
//!
//! Durum `app.plan` (`PlanView`: sekme/arama/kural süzgeci/imleç/seçim). Bu ekran hiçbir şeyi
//! DEĞİŞTİRMEZ; `[ Uygula… ]` yalnızca O1 onay ekranını açar. Geri alma kipinde (R1) Kural
//! sütunu, süzgeci ve sekmesi gizlenir; davranış v1 ile aynıdır.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::engine::{ItemKind, PlanItem};
use crate::job::Job;
use crate::tui::action::{
    Action, EditorFocus, EditorStart, FilePurpose, ModalKind, Nav, ScanPurpose, Target,
};
use crate::tui::app::{slug, App};
use crate::tui::hit::{ButtonId, FieldId, HitMap, HitTarget, ListId, ScrollId};
use crate::tui::input::TextInput;
use crate::tui::modals::file::spec as file_spec;
use crate::tui::modals::theme_of;
use crate::tui::plan_view::{PlanFilter, PlanView};
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::text::plan_text::{
    self, after_value, before_value, conflict_explanation_tr, first_condition_tr, item_lost_parts,
    item_note_job_tr, item_rule, item_title_tr, meta_line_tr, nearest_mx, op_label, parse_run_id,
    per_rule_counts, plan_summary_tr, rollback_summary_tr, rule_label, rule_outcomes,
    rule_reason_tr, scale_sentence_rules_tr, scale_sentence_tr, short_label, zone_detail_tr,
    RuleOutcome,
};
use crate::tui::text::{fmt_time_tr, item_record, truncate, wrap_text};
use crate::tui::theme::{BorderKind, Theme};
use crate::tui::widgets::before_after::BeforeAfter;
use crate::tui::widgets::panel::{self, Panel};
use crate::tui::widgets::select::{self, SelectEvent, SelectState};
use crate::tui::widgets::table::{self, Column, ListCursor, ListEvent, ScrollbarAt, TableSpec};
use crate::tui::widgets::tabs::{self, BorderTabs};
use crate::tui::widgets::{
    button_bar, empty, field, radio, scrollbar, size_class, width_of, SizeClass,
};

const LIST: ListId = ListId("p1.list");
const TABS: ListId = ListId("p1.tabs");
const PANEL: ScrollId = ScrollId("p1.panel");
const SEARCH: FieldId = FieldId("p1.search");
const ZONES_ONLY: FieldId = FieldId("p1.zones_only");
const RULE_SEL: FieldId = FieldId("p1.rule");
const B_SEARCH: ButtonId = ButtonId("p1.search");
const B_SELALL: ButtonId = ButtonId("p1.selall");
const B_SELNONE: ButtonId = ButtonId("p1.selnone");
const B_WARN: ButtonId = ButtonId("p1.warn");
const B_FIX: ButtonId = ButtonId("p1.fix");
const B_ZONESTAB: ButtonId = ButtonId("p1.zonestab");
const B_CLEAR: ButtonId = ButtonId("p1.clearsearch");

/// Kalem sekmeleri (normal kip): Kural sütunu var.
const COLS_ITEMS: [Column; 5] = [
    Column::new("İşlem", Constraint::Length(15)),
    Column::new("Alan adı", Constraint::Length(16)),
    Column::new("Kayıt", Constraint::Length(12)),
    Column::new("Kural", Constraint::Length(5)),
    Column::new("Not", Constraint::Fill(1)),
];
/// Kalem sekmeleri (geri alma kipi): Kural sütunu yok.
const COLS_ITEMS_RB: [Column; 4] = [
    Column::new("İşlem", Constraint::Length(15)),
    Column::new("Alan adı", Constraint::Length(16)),
    Column::new("Kayıt", Constraint::Length(12)),
    Column::new("Not", Constraint::Fill(1)),
];
/// Alan adları (tek kural / geri alma).
const COLS_ZONES: [Column; 3] = [
    Column::new("Alan adı", Constraint::Length(20)),
    Column::new("Koşul", Constraint::Length(14)),
    Column::new("Sonuç", Constraint::Fill(1)),
];
/// Kural sütun başlıkları (en çok 4; fazlası `…`).
const RULE_HEADS: [&str; 4] = ["K1", "K2", "K3", "K4"];
/// Kurallar sekmesi.
const COLS_RULES: [Column; 8] = [
    Column::new("#", Constraint::Length(2)),
    Column::new("Kural", Constraint::Length(18)),
    Column::new("Uydu", Constraint::Length(5)),
    Column::new("+ Ekle", Constraint::Length(6)),
    Column::new("~ Günc.", Constraint::Length(7)),
    Column::new("- Sil", Constraint::Length(5)),
    Column::new("! Çak.", Constraint::Length(6)),
    Column::new("Durum", Constraint::Fill(1)),
];

/// Önizleme ekranının odak öğeleri (içerik içinde Tab sırası).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PFocus {
    List,
    Tabs,
    SearchBtn,
    Search,
    SelAll,
    SelNone,
    RuleFilter,
    Warn,
    ZonesOnly,
    ClearSearch,
    Fix,
    ZonesTab,
}

/// P1 ekran durumu (plan durumu `app.plan`'dedir).
pub struct Preview {
    lc: ListCursor,
    focus: PFocus,
    search: Option<TextInput>,
    panel_scroll: u16,
    panel_key: Option<(PlanFilter, usize)>,
    /// Arama alanının son çizimdeki iç genişliği (fare ile imleç konumu).
    search_w: u16,
    /// "Koşulu sağlayan yok" ekranından "Alan adları sekmesi" ile çıkıldı.
    no_match_dismissed: bool,
    /// `Kural [hepsi ▾]` süzgeci (0 = hepsi, i+1 = kural i).
    rule_sel: SelectState,
    /// Son çizimde uyarı düğmesi sığdı mı (sığmadıysa odaklanmaz).
    warn_drawn: bool,
    /// Son çizimde süzgeç kutusunun yeri (açık liste bunun altına açılır).
    rule_box: Option<Rect>,
}

/// P1 — önizleme.
pub fn new() -> Box<dyn Screen> {
    Box::new(Preview {
        lc: ListCursor::default(),
        focus: PFocus::List,
        search: None,
        panel_scroll: 0,
        panel_key: None,
        search_w: 11,
        no_match_dismissed: false,
        rule_sel: SelectState::new(vec!["hepsi".into()], 0),
        warn_drawn: false,
        rule_box: None,
    })
}

/// Önizlemenin genel durumu (bilgi satırları ve düğmeler buna göre).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    NoPlan,
    /// Hiçbir alan adı koşulu sağlamadı (hata da yok).
    NoMatch,
    /// Eşleşme var, değişiklik/çakışma/hata yok.
    NoChange,
    Normal,
}

fn mode_of(pv: Option<&PlanView>, dismissed: bool) -> Mode {
    let Some(pv) = pv else { return Mode::NoPlan };
    if pv.rollback.is_some() {
        return Mode::Normal;
    }
    let c = plan_text::summary_counts(&pv.plan, false);
    let changes = c.create + c.update + c.delete;
    if c.zones_matched == 0 && c.error_zones == 0 && !dismissed {
        Mode::NoMatch
    } else if changes == 0 && c.conflict_zones == 0 && c.error_zones == 0 && c.zones_matched > 0 {
        Mode::NoChange
    } else {
        Mode::Normal
    }
}

/// Uzun özet cümlesini iki bilgi satırına yerleştirir (1. satır ≤ 77, 2. satır girintili ≤ 79).
pub(crate) fn fit_two(l1: &str, l2: &str) -> [String; 2] {
    const W1: usize = 77;
    const W2: usize = 77;
    if l1.chars().count() <= W1 {
        let b = if l2.is_empty() {
            String::new()
        } else {
            format!("  {}", truncate(l2, W2))
        };
        return [l1.to_string(), b];
    }
    let parts = wrap_text(l1, W1);
    let first = parts.first().cloned().unwrap_or_default();
    let mut rest = parts[1..].join(" ");
    if !l2.is_empty() {
        rest.push(' ');
        rest.push_str(l2);
    }
    [first, format!("  {}", truncate(&rest, W2))]
}

/// Geri alma şeridi: `↺ GERİ ALMA: dmarc-standart (bugün 17:38) işleminin tersi`.
pub(crate) fn rollback_strip(app: &App, of_run: &str) -> String {
    let g = theme_of(app).g;
    let what = match parse_run_id(of_run) {
        Some((t, job)) => format!("{job} ({})", fmt_time_tr(&t)),
        None => of_run.to_string(),
    };
    format!("{} GERİ ALMA: {what} işleminin tersi", g.rollback)
}

/// Kalemin işi (açıklamalar için): normal kipte önizlenen iş, geri almada yok.
fn job_for(app: &App, pv: &PlanView) -> Option<Job> {
    if pv.rollback.is_some() {
        None
    } else {
        pv.job.clone().or_else(|| app.current_effective_job())
    }
}

/// İlk etiket kayıplı (Update) kalem.
fn first_lossy(pv: &PlanView) -> Option<usize> {
    pv.plan
        .items
        .iter()
        .position(|it| item_lost_parts(it).is_some_and(|lp| lp.has_loss()))
}

fn lossy_count(pv: &PlanView) -> usize {
    pv.plan
        .items
        .iter()
        .filter(|it| item_lost_parts(it).is_some_and(|lp| lp.has_loss()))
        .count()
}

/// Alan adının kalem sayıları: [create, update, delete, nochange, skip, conflict, error].
fn zone_kind_counts(pv: &PlanView, zone: &str) -> [usize; 7] {
    let mut c = [0usize; 7];
    for it in pv.plan.items.iter().filter(|i| i.zone_name == zone) {
        let k = match it.kind {
            ItemKind::Create => 0,
            ItemKind::Update => 1,
            ItemKind::Delete => 2,
            ItemKind::NoChange => 3,
            ItemKind::Skip => 4,
            ItemKind::Conflict => 5,
            ItemKind::Error => 6,
        };
        c[k] += 1;
    }
    c
}

/// "Alan adları" sekmesi satırının sonuç sütunu. `compact`: çok kurallı tabloda kısa biçim
/// (`~ 2, + 2`, `! çakışma`).
fn zone_result(pv: &PlanView, zone: &str, ascii: bool, compact: bool) -> String {
    let c = zone_kind_counts(pv, zone);
    let gl = |k| crate::tui::text::kind_glyph(k, ascii);
    let mut v = vec![];
    let words = [
        (0, ItemKind::Create, "eklenecek"),
        (1, ItemKind::Update, "güncellenecek"),
        (2, ItemKind::Delete, "SİLİNECEK"),
    ];
    for (i, k, w) in words {
        if c[i] > 0 {
            v.push(if compact {
                format!("{} {}", gl(k), c[i])
            } else {
                format!("{} {} {w}", gl(k), c[i])
            });
        }
    }
    if c[5] > 0 {
        v.push(if compact {
            format!("{} çakışma", gl(ItemKind::Conflict))
        } else {
            format!("{} çakışma — dokunulmayacak", gl(ItemKind::Conflict))
        });
    }
    if c[6] > 0 {
        v.push(format!("{} hata", gl(ItemKind::Error)));
    }
    if v.is_empty() && c[3] > 0 {
        v.push(format!("{} zaten doğru", gl(ItemKind::NoChange)));
    }
    if v.is_empty() && c[4] > 0 {
        v.push(format!("{} atlandı", gl(ItemKind::Skip)));
    }
    v.join(", ")
}

/// Süzgeç seçenekleri: `hepsi`, `1 A taşıma`, `2`, …
fn rule_options(pv: &PlanView) -> Vec<String> {
    let mut v = vec!["hepsi".to_string()];
    for i in 0..pv.rule_count() {
        v.push(truncate(&short_label(pv.job.as_ref(), i), 18));
    }
    v
}

impl Preview {
    fn rollback(app: &App) -> bool {
        app.plan.as_ref().is_some_and(|p| p.rollback.is_some())
    }

    fn mode(&self, app: &App) -> Mode {
        mode_of(app.plan.as_ref(), self.no_match_dismissed)
    }

    /// Önizlenen işi `PlanView`'a koyar (kural adları, kapsam, kapalı kurallar) ve kural
    /// süzgecinin seçeneklerini günceller. Geri alma kipinde iş tutulmaz.
    fn sync(&mut self, app: &mut App) {
        let job = match app.plan.as_ref() {
            Some(pv) if pv.rollback.is_none() && pv.job.is_none() => app
                .plan
                .as_ref()
                .and_then(|p| app.effective_job_for(&p.plan.profile))
                .or_else(|| app.current_effective_job()),
            _ => None,
        };
        let Some(pv) = app.plan.as_mut() else { return };
        if job.is_some() {
            pv.job = job;
        }
        let opts = rule_options(pv);
        if opts != self.rule_sel.options {
            let sel = pv.rule_filter.map(|r| r + 1).unwrap_or(0);
            self.rule_sel = SelectState::new(opts, sel);
        }
    }

    /// Bu durumdaki içerik odak öğeleri (Tab sırası).
    fn focusables(&self, app: &App) -> Vec<PFocus> {
        let Some(pv) = app.plan.as_ref() else {
            return vec![];
        };
        if self.mode(app) == Mode::NoMatch {
            let mut v = vec![];
            if self.fix_value(app).is_some() {
                v.push(PFocus::Fix);
            }
            v.push(PFocus::ZonesTab);
            return v;
        }
        let mut v = vec![PFocus::List, PFocus::Tabs];
        if pv.filter == PlanFilter::Rules {
            return v;
        }
        v.push(if self.search.is_some() {
            PFocus::Search
        } else {
            PFocus::SearchBtn
        });
        let rule_filter = pv.shows_rules() && pv.multi_rule();
        match pv.filter {
            PlanFilter::Changes | PlanFilter::All => {
                v.push(PFocus::SelAll);
                v.push(PFocus::SelNone);
                if rule_filter {
                    v.push(PFocus::RuleFilter);
                }
                if pv.rollback.is_none() && lossy_count(pv) > 0 && self.warn_drawn {
                    v.push(PFocus::Warn);
                }
            }
            PlanFilter::Problems if rule_filter => v.push(PFocus::RuleFilter),
            PlanFilter::Zones => v.push(PFocus::ZonesOnly),
            _ => {}
        }
        if pv.visible_len() == 0 && !pv.search.is_empty() {
            v.push(PFocus::ClearSearch);
        }
        v
    }

    /// "Koşulu … olarak düzelt" önerisi (yalnız normal kipte, ilk koşul MX iken).
    fn fix_value(&self, app: &App) -> Option<(String, usize)> {
        let pv = app.plan.as_ref()?;
        if pv.rollback.is_some() {
            return None;
        }
        let job = app.job.as_ref()?;
        nearest_mx(&job.job, &pv.plan)
    }

    fn set_filter(&mut self, app: &mut App, f: PlanFilter) {
        if let Some(pv) = app.plan.as_mut() {
            pv.set_filter(f);
            self.lc = ListCursor::default();
            self.panel_scroll = 0;
            if f == PlanFilter::Rules {
                self.search = None;
            }
        }
    }

    /// Kural süzgecini ayarlar (`None` = hepsi) ve mesaj satırına yazar.
    fn set_rule_filter(&mut self, app: &mut App, r: Option<usize>) {
        let Some(pv) = app.plan.as_mut() else { return };
        pv.set_rule_filter(r);
        self.rule_sel.selected = pv.rule_filter.map(|r| r + 1).unwrap_or(0);
        self.lc = ListCursor::default();
        self.panel_scroll = 0;
        let msg = match pv.rule_filter {
            Some(r) => format!(
                "Yalnız {} gösteriliyor; kaldırmak için Kural [hepsi].",
                rule_label(pv.job.as_ref(), r)
            ),
            None => "Kural süzgeci kaldırıldı: bütün kuralların satırları görünüyor.".into(),
        };
        app.set_info(msg);
    }

    /// Kurallar sekmesinde Enter / `[ Bu kuralın değişiklikleri ]`: Değişecekler o kurala süzülür.
    fn filter_to_current_rule(&mut self, app: &mut App) -> Nav {
        let Some(r) = app.plan.as_ref().and_then(|p| p.current_rule()) else {
            return Nav::Stay;
        };
        self.set_filter(app, PlanFilter::Changes);
        self.set_rule_filter(app, Some(r));
        self.focus = PFocus::List;
        Nav::Stay
    }

    fn search_message(app: &mut App) {
        let Some(pv) = app.plan.as_ref() else { return };
        if pv.search.is_empty() {
            return;
        }
        let total = if pv.filter == PlanFilter::Zones {
            pv.plan.zones.len()
        } else {
            pv.tab_count(pv.filter)
        };
        let msg = format!(
            "Arama: '{}' — {}/{} gösteriliyor (seçili {}, gizlenenler dahil)",
            pv.search,
            pv.visible_len(),
            total,
            pv.selected_count()
        );
        app.set_info(msg);
    }

    fn open_search(&mut self, app: &App) {
        if app
            .plan
            .as_ref()
            .is_some_and(|p| p.filter == PlanFilter::Rules)
        {
            return;
        }
        if self.search.is_none() {
            self.search = Some(TextInput::new(""));
        }
        self.focus = PFocus::Search;
    }

    fn clear_search(&mut self, app: &mut App) {
        self.search = None;
        if let Some(pv) = app.plan.as_mut() {
            pv.set_search("");
        }
        self.focus = PFocus::List;
    }

    fn select_visible(&mut self, app: &mut App, on: bool) -> Nav {
        let Some(pv) = app.plan.as_mut() else {
            return Nav::Stay;
        };
        if !matches!(pv.filter, PlanFilter::Changes | PlanFilter::All) {
            return Nav::Stay;
        }
        if on {
            let n = pv.select_visible_changes();
            let s = pv.selected_count();
            app.set_info(format!(
                "Görünen {n} değişiklik seçildi (toplam seçili: {s})."
            ));
        } else {
            let n = pv.select_none_visible();
            let s = pv.selected_count();
            app.set_info(format!(
                "Görünen {n} satırın seçimi kaldırıldı (toplam seçili: {s})."
            ));
        }
        Nav::Stay
    }

    fn goto_warning(&mut self, app: &mut App) -> Nav {
        let Some(pv) = app.plan.as_mut() else {
            return Nav::Stay;
        };
        let Some(i) = first_lossy(pv) else {
            return Nav::Stay;
        };
        if !pv.focus_item(i) {
            pv.set_search("");
            pv.set_rule_filter(None);
            self.rule_sel.selected = 0;
            self.search = None;
            pv.set_filter(PlanFilter::Changes);
            pv.focus_item(i);
        }
        self.focus = PFocus::List;
        self.panel_scroll = 0;
        app.set_info("Etiket kaybı olan ilk satıra gidildi; ayrıntı aşağıdaki panelde.");
        Nav::Stay
    }

    fn toggle_current(app: &mut App) {
        let Some(pv) = app.plan.as_mut() else { return };
        if !pv.filter.is_items() {
            return;
        }
        if let Err(e) = pv.toggle_current() {
            app.set_warn(e);
        }
    }

    fn open_detail(app: &App) -> Nav {
        match app.plan.as_ref().and_then(|p| p.current_item()) {
            Some(item) => Nav::Push(Target::Detail { item }),
            None => Nav::Stay,
        }
    }

    /// Aynı işle (ya da aynı geri almayla) taramayı yeniden başlatır.
    fn refresh(app: &mut App) -> Nav {
        let rb = app.plan.as_ref().and_then(|p| {
            p.rollback
                .as_ref()
                .map(|r| (r.of_run.clone(), p.plan.profile.clone()))
        });
        match rb {
            Some((run, profile)) => {
                if app.start_rollback(&run, &profile) {
                    Nav::Replace(Target::Scan(ScanPurpose::Rollback))
                } else {
                    Nav::Stay
                }
            }
            None => {
                if app.start_plan() {
                    Nav::Replace(Target::Scan(ScanPurpose::Plan))
                } else {
                    Nav::Stay
                }
            }
        }
    }

    fn fix_condition(&mut self, app: &mut App) -> Nav {
        let Some((v, _)) = self.fix_value(app) else {
            return Nav::Stay;
        };
        if let Some(j) = app.job.as_mut() {
            if let Some(c) = j
                .job
                .rules
                .first_mut()
                .and_then(|r| r.conditions.first_mut())
            {
                c.content.value = v.clone();
                j.dirty = true;
            }
        }
        app.set_info(format!(
            "Koşul '{v}' olarak düzeltildi (iş kaydedilmedi). Önizleme yeniden hazırlanıyor."
        ));
        if app.start_plan() {
            Nav::Replace(Target::Scan(ScanPurpose::Plan))
        } else {
            Nav::Stay
        }
    }

    fn json_target(app: &App) -> Nav {
        let Some(pv) = app.plan.as_ref() else {
            return Nav::Stay;
        };
        let name = slug(&pv.plan.job_name);
        let t = chrono::Local::now().format("%Y%m%d-%H%M");
        Nav::Modal(ModalKind::File(file_spec(
            FilePurpose::ExportPlan,
            format!("plan-{name}-{t}.json"),
            None,
        )))
    }

    fn back(&mut self, app: &mut App) -> Nav {
        if self.search.is_some() {
            self.clear_search(app);
            return Nav::Stay;
        }
        // Önizleme atılır (zararsız, yeniden üretilebilir); sorulmaz.
        app.plan = None;
        app.plan_built_at = None;
        Nav::Pop
    }

    /// `[ İşi düzenle ]`: önizleme atılır, düzenleyici seçili satırın kuralına ve eylemine
    /// odaklanarak açılır (`PlanView::edit_focus`); odak mesaj satırında da söylenir.
    fn edit(app: &mut App) -> Nav {
        let focus = app.plan.as_ref().and_then(|p| p.edit_focus());
        app.plan = None;
        app.plan_built_at = None;
        if let Some((r, a)) = focus {
            let at = match a {
                Some(a) => format!("Kural {} › E{}", r + 1, a + 1),
                None => format!("Kural {}", r + 1),
            };
            app.set_info(format!("Önizlemede seçili satırın kaynağı: {at}."));
        }
        Nav::Replace(Target::Editor(EditorStart::EditLoaded {
            focus: focus.map(|(rule, action)| EditorFocus { rule, action }),
        }))
    }

    fn press(&mut self, id: ButtonId, app: &mut App) -> Nav {
        match id.0 {
            "apply" => {
                if let Some((built, now)) = app.plan_stale() {
                    app.set_warn(format!(
                        "Önizleme '{built}' hesabıyla hazırlandı, seçili hesap '{now}'. Önce [ Önizlemeyi yenile ]."
                    ));
                    Nav::Stay
                } else if app.plan.as_ref().is_some_and(|p| p.selected_count() > 0) {
                    Nav::Push(Target::ConfirmApply)
                } else {
                    app.set_warn("Uygulamak için en az bir satır seçin.");
                    Nav::Stay
                }
            }
            "detail" => Self::open_detail(app),
            "json" => Self::json_target(app),
            "edit" => Self::edit(app),
            "refresh" => Self::refresh(app),
            "back" => self.back(app),
            "home" => Nav::Home,
            "zones" => Nav::Push(Target::Zones),
            "rulechanges" => self.filter_to_current_rule(app),
            "p1.search" => {
                self.open_search(app);
                Nav::Stay
            }
            "p1.selall" => self.select_visible(app, true),
            "p1.selnone" => self.select_visible(app, false),
            "p1.warn" => self.goto_warning(app),
            "p1.fix" => self.fix_condition(app),
            "p1.zonestab" => {
                self.no_match_dismissed = true;
                self.set_filter(app, PlanFilter::Zones);
                if let Some(pv) = app.plan.as_mut() {
                    pv.set_zones_matched_only(false);
                }
                self.focus = PFocus::List;
                Nav::Stay
            }
            "p1.clearsearch" => {
                self.clear_search(app);
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }

    fn focus_press(&mut self, app: &mut App) -> Nav {
        let id = match self.focus {
            PFocus::SearchBtn => B_SEARCH,
            PFocus::SelAll => B_SELALL,
            PFocus::SelNone => B_SELNONE,
            PFocus::Warn => B_WARN,
            PFocus::Fix => B_FIX,
            PFocus::ZonesTab => B_ZONESTAB,
            PFocus::ClearSearch => B_CLEAR,
            PFocus::RuleFilter => {
                self.rule_sel.open();
                return Nav::Stay;
            }
            PFocus::ZonesOnly => {
                if let Some(pv) = app.plan.as_mut() {
                    let on = !pv.zones_matched_only;
                    pv.set_zones_matched_only(on);
                }
                return Nav::Stay;
            }
            _ => return Nav::Stay,
        };
        self.press(id, app)
    }

    fn cycle(&mut self, app: &App, fwd: bool) -> Nav {
        let v = self.focusables(app);
        let Some(i) = v.iter().position(|f| *f == self.focus) else {
            return match v.first() {
                Some(f) => {
                    self.focus = *f;
                    Nav::Stay
                }
                None => Nav::Ignored,
            };
        };
        let j = if fwd { i + 1 } else { i.wrapping_sub(1) };
        match v.get(j) {
            Some(f) => {
                self.focus = *f;
                Nav::Stay
            }
            None => Nav::Ignored,
        }
    }

    fn list_event(&mut self, act: &Action, app: &mut App) -> Option<Nav> {
        let pv = app.plan.as_mut()?;
        let len = pv.visible_len();
        let filter = pv.filter;
        self.lc.cursor = pv.cursor;
        let ev = self.lc.handle(act, LIST, len);
        pv.cursor = self.lc.cursor;
        match ev {
            ListEvent::None => None,
            ListEvent::Moved => {
                self.focus = PFocus::List;
                Some(Nav::Stay)
            }
            ListEvent::Scrolled => Some(Nav::Stay),
            ListEvent::Toggle(i) => {
                self.focus = PFocus::List;
                pv.cursor = i;
                if filter == PlanFilter::Rules {
                    app.set_info("Kurallar sekmesinde işaretlenecek satır yok; Enter o kuralın değişikliklerini gösterir.");
                } else {
                    Self::toggle_current(app);
                }
                Some(Nav::Stay)
            }
            ListEvent::Activate(i) => {
                self.focus = PFocus::List;
                pv.cursor = i;
                if filter == PlanFilter::Rules {
                    return Some(self.filter_to_current_rule(app));
                }
                Some(Self::open_detail(app))
            }
        }
    }

    // ------------------------------------------------------------------ çizim

    fn render_no_plan(f: &mut Frame, area: Rect, theme: &Theme, hits: &mut HitMap) {
        let inner = panel::render(f, area, theme, hits, 0, &Panel::new("Önizleme"));
        empty::render(
            f,
            inner,
            theme,
            hits,
            0,
            "Gösterilecek bir önizleme yok. Önizleme durdurulmuş ya da henüz hazırlanmamış olabilir. [ Geri ] ile dönüp önizlemeyi yeniden başlatın. Hiçbir şey değişmedi.",
            &[],
        );
    }

    fn render_no_match(&self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let g = theme.g;
        let Some(pv) = app.plan.as_ref() else { return };
        let job = app.job.as_ref().map(|j| &j.job);
        let multi = job.is_some_and(|j| j.rules.len() > 1);
        let title = if multi {
            "Hiçbir kural uymadı"
        } else {
            "Koşulu sağlayan alan adı yok"
        };
        let inner = panel::render(f, area, &theme, hits, 0, &Panel::new(title).focused(true));
        let w = inner.width as usize;
        let mut lines: Vec<Line> = vec![];
        if multi {
            lines.push(Line::raw("Kurallar:"));
            for (i, r) in job
                .map(|j| j.rules.as_slice())
                .unwrap_or(&[])
                .iter()
                .enumerate()
                .take(3)
            {
                lines.push(Line::raw(truncate(
                    &format!("  {}: {}", r.label(i), r.describe_tr()),
                    w,
                )));
            }
        } else if let Some(c) = job.and_then(first_condition_tr) {
            lines.push(Line::raw(truncate(&format!("Koşul: {c}"), w)));
        } else {
            lines.push(Line::raw("Koşul: (işte koşul yok)"));
        }
        lines.push(Line::raw(""));
        lines.push(Line::styled("Olası nedenler:", theme.bold()));
        if pv.plan.zones.is_empty() {
            let inc = job.map(|j| j.zones.include.join(", ")).unwrap_or_default();
            lines.push(Line::raw(format!(
                " {} İşteki alan adı seçimi ({inc}) hiçbir alan adına uymadı.",
                g.bullet
            )));
        }
        lines.push(Line::raw(format!(
            " {} Değer yanlış yazılmış olabilir (Türkçe karakter? sonda nokta?).",
            g.bullet
        )));
        let fix = self.fix_value(app);
        if let Some((v, n)) = &fix {
            lines.push(Line::raw(format!(
                "   En yakın gerçek MX: {v}  ({n} alan adında)"
            )));
        }
        if job.is_none_or(|j| j.zones.active_only) {
            lines.push(Line::raw(format!(
                " {} Alan adları \"bekleyen\" durumda olabilir; şu an yalnız etkinler taranıyor.",
                g.bullet
            )));
        }
        lines.push(Line::raw(format!(
            " {} Doğru Cloudflare hesabında olmayabilirsiniz (şu an: {}).",
            g.bullet, pv.plan.profile
        )));
        let bottom = inner.y + inner.height;
        // Düğmeler için son satır ayrılır.
        let room = inner.height.saturating_sub(2) as usize;
        let mut y = inner.y;
        for l in lines.into_iter().take(room) {
            f.buffer_mut().set_line(inner.x, y, &l, inner.width);
            y += 1;
        }
        let y = (y + 1).min(bottom.saturating_sub(1));
        if y >= inner.y && y < bottom {
            let mut x = inner.x;
            let end = inner.x + inner.width;
            if let Some((v, _)) = &fix {
                let w = button_bar::render_inline(
                    f,
                    x,
                    y,
                    end.saturating_sub(x),
                    &theme,
                    hits,
                    0,
                    B_FIX,
                    &format!("Koşulu \"{v}\" olarak düzelt"),
                    self.focus == PFocus::Fix,
                    true,
                );
                x += w + 2;
            }
            button_bar::render_inline(
                f,
                x,
                y,
                end.saturating_sub(x),
                &theme,
                hits,
                0,
                B_ZONESTAB,
                "Alan adları sekmesi",
                self.focus == PFocus::ZonesTab,
                true,
            );
        }
    }

    /// Ayrıntı paneli: başlık + satırlar (`width`: iç genişlik).
    fn panel(
        &self,
        app: &App,
        pv: &PlanView,
        theme: &Theme,
        width: usize,
    ) -> (String, Vec<Line<'static>>) {
        let ascii = app.ascii;
        let rb = pv.rollback.is_some();
        let job = job_for(app, pv);
        let wrap = |out: &mut Vec<Line<'static>>, s: &str, st: Style| {
            for p in wrap_text(s, width.max(10)) {
                out.push(Line::styled(p, st));
            }
        };
        match pv.filter {
            PlanFilter::Zones => {
                let Some(zi) = pv.current_zone() else {
                    return (String::new(), vec![]);
                };
                let z = &pv.plan.zones[zi];
                let mut lines = vec![];
                for l in zone_detail_tr(z, job.as_ref()) {
                    wrap(&mut lines, &l, theme.base());
                }
                let title = if pv.multi_rule() {
                    format!("{} · neden?", z.zone.name)
                } else {
                    format!("{} · Koşul ayrıntısı", z.zone.name)
                };
                return (title, lines);
            }
            PlanFilter::Rules => {
                let Some(ri) = pv.current_rule() else {
                    return (String::new(), vec![]);
                };
                let mut lines = vec![];
                let rule = job.as_ref().and_then(|j| j.rules.get(ri));
                match rule {
                    Some(r) => {
                        wrap(&mut lines, &r.describe_tr(), theme.base());
                        let names: Vec<String> = pv
                            .plan
                            .zones
                            .iter()
                            .filter(|z| {
                                job.as_ref().is_some_and(|j| {
                                    rule_outcomes(j, z).get(ri) == Some(&RuleOutcome::Yes)
                                })
                            })
                            .map(|z| z.zone.name.clone())
                            .collect();
                        let s = if !r.enabled {
                            "Kapalı: önizlemede atlandı, hiçbir alan adına bakılmadı.".to_string()
                        } else if names.is_empty() {
                            "Uyduğu alan adı yok.".to_string()
                        } else {
                            let shown: Vec<&str> =
                                names.iter().take(6).map(String::as_str).collect();
                            let more = names.len().saturating_sub(6);
                            let more = if more > 0 {
                                format!(" ve {more} alan adı daha")
                            } else {
                                String::new()
                            };
                            format!(
                                "Uyduğu alan adları ({}): {}{more}",
                                names.len(),
                                shown.join(", ")
                            )
                        };
                        wrap(&mut lines, &s, theme.base());
                        if r.actions.is_empty() {
                            wrap(
                                &mut lines,
                                "Eylemi yok: yalnızca rapor (hiçbir kayıt değişmez).",
                                theme.dim(),
                            );
                        }
                    }
                    None => wrap(
                        &mut lines,
                        "Bu kuralın tanımı önizlemede yok (iş değişmiş olabilir).",
                        theme.dim(),
                    ),
                }
                return (rule_label(job.as_ref(), ri), lines);
            }
            _ => {}
        }
        let Some(ii) = pv.current_item() else {
            return (String::new(), vec![]);
        };
        let it = &pv.plan.items[ii];
        let title = item_title_tr(it, rb, ascii);
        let mut out: Vec<Line<'static>> = vec![];
        let reason = (!rb).then(|| rule_reason_tr(it, job.as_ref())).flatten();
        match it.kind {
            ItemKind::Create | ItemKind::Update | ItemKind::Delete => {
                let before = match it.kind {
                    ItemKind::Create => "(yok, yeni eklenecek)".to_string(),
                    _ => before_value(it).unwrap_or_else(|| "?".into()),
                };
                let after = match it.kind {
                    ItemKind::Delete => "(kayıt silinecek)".to_string(),
                    _ => after_value(it).unwrap_or_else(|| "?".into()),
                };
                let mut ba = BeforeAfter::new(before, after);
                if rb {
                    ba.labels = ("ŞU AN".into(), "GERİ ALINCA".into());
                }
                let lp = item_lost_parts(it);
                if let Some(lp) = &lp {
                    // Geri almada kalkan etiketler uyarı değil (asıl değere dönülüyor).
                    if !rb {
                        ba.warnings = lp.warnings();
                    }
                }
                // BeforeAfter kendi 1 boşluk girintisini yazar; panel zaten dolgulu.
                for l in ba.lines(theme, width + 1) {
                    out.push(strip_lead(l));
                }
                if let Some(r) = &reason {
                    wrap(&mut out, &format!("Neden: {r}"), theme.base());
                }
                if !rb
                    && matches!(
                        it.kind,
                        ItemKind::Create | ItemKind::Update | ItemKind::NoChange
                    )
                {
                    if let Some(l) = plan_text::unmatched_line_tr(it) {
                        wrap(&mut out, &format!("{} {l}", theme.g.warn), theme.warn());
                    }
                }
                if let Some(t) = lp.as_ref().filter(|_| rb).and_then(|l| l.rollback_info()) {
                    wrap(&mut out, &format!("{} {t}", theme.g.info), theme.base());
                }
                if rb && plan_text::is_uncertain(it) {
                    wrap(
                        &mut out,
                        "? Bu işlemin sonucu kaydedilmemişti; şu anki duruma göre hesaplandı.",
                        theme.uncertain(),
                    );
                }
                if let Some(lp) = &lp {
                    if rb && lp.parse_ok && (lp.dmarc || lp.spf) && !lp.has_loss() {
                        wrap(
                            &mut out,
                            &format!(
                                "{} Etiket kaybı yok (geri alma asıl etiketleri geri getiriyor).",
                                theme.g.ok
                            ),
                            theme.ok(),
                        );
                    }
                    for i in lp.infos(theme.g.info) {
                        wrap(&mut out, &i, theme.base());
                    }
                    if let Some(c) = lp.change_line() {
                        wrap(&mut out, &c, theme.base());
                    }
                }
                if it.kind == ItemKind::Delete {
                    wrap(
                        &mut out,
                        "- Bu kayıt tamamen kaldırılacak. Geri alma ile yeniden oluşturulabilir.",
                        theme.danger(),
                    );
                }
                wrap(&mut out, &meta_line_tr(it), theme.base());
            }
            ItemKind::NoChange => {
                wrap(
                    &mut out,
                    "Değişiklik yok: kayıt zaten bu değerde.",
                    theme.base(),
                );
                if let Some(v) = before_value(it) {
                    wrap(&mut out, &format!("Değer: {v}"), theme.base());
                }
                if let Some(r) = &reason {
                    wrap(&mut out, &format!("Neden: {r}"), theme.base());
                }
                if it.before.is_some() {
                    wrap(&mut out, &meta_line_tr(it), theme.base());
                }
            }
            _ => {
                let expl = conflict_explanation_tr(it, job.as_ref());
                for (i, l) in expl.iter().enumerate() {
                    wrap(&mut out, l, theme.base());
                    if i == 0 {
                        if let Some(r) = &reason {
                            wrap(&mut out, &format!("Kaynak: {r}."), theme.base());
                        }
                    }
                }
                if it.kind == ItemKind::Conflict && it.note.contains("onlendi") {
                    wrap(
                        &mut out,
                        "İki eylem aynı kaydı hedeflerse ikincisi burada görünür; kurallar alan adının İLK hâline bakar.",
                        theme.dim(),
                    );
                }
            }
        }
        (title, out)
    }

    /// Kalem tablosu satırları.
    fn item_rows(
        pv: &PlanView,
        theme: &Theme,
        ascii: bool,
        job: Option<&Job>,
    ) -> (Vec<Vec<Line<'static>>>, Vec<Style>, Vec<Option<bool>>) {
        let rb = pv.rollback.is_some();
        let mut rows = vec![];
        let mut styles = vec![];
        let mut checks = vec![];
        for ii in pv.visible_items() {
            let it: &PlanItem = &pv.plan.items[ii];
            let st = if rb && plan_text::is_uncertain(it) {
                theme.uncertain()
            } else {
                theme.kind(it.kind)
            };
            let mut cells: Vec<Line<'static>> = vec![
                Line::raw(op_label(it.kind, ascii)),
                Line::raw(truncate(&it.zone_name, 16)),
                Line::raw(truncate(&item_record(it), 12)),
            ];
            if !rb {
                cells.push(Line::raw(if it.kind == ItemKind::Error {
                    "—".to_string()
                } else {
                    (item_rule(it) + 1).to_string()
                }));
            }
            cells.push(Line::raw(item_note_job_tr(it, rb, job)));
            rows.push(cells);
            styles.push(st);
            checks.push(it.kind.is_change().then_some(it.selected));
        }
        (rows, styles, checks)
    }

    /// Araç çubuğu (ana panelin ilk iç satırı). Süzgeç açılır listesi en son çizilmeli
    /// (katman 1, tablonun üstüne açılır); bu yüzden ayrı çağrılır.
    fn render_toolbar(&mut self, f: &mut Frame, r: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let g = theme.g;
        let Some(pv) = app.plan.as_ref() else { return };
        let rb = pv.rollback.is_some();
        let rule_filter = pv.shows_rules() && pv.multi_rule();
        let end = r.x + r.width;
        self.warn_drawn = false;
        match pv.filter {
            PlanFilter::Changes | PlanFilter::All => {
                let head = format!("Seçili {}/{} ", pv.selected_count(), pv.change_count());
                f.buffer_mut().set_span(
                    r.x,
                    r.y,
                    &Span::styled(head.clone(), theme.bold()),
                    r.width,
                );
                let mut x = r.x + width_of(&head);
                x += button_bar::render_inline(
                    f,
                    x,
                    r.y,
                    end.saturating_sub(x),
                    &theme,
                    hits,
                    0,
                    B_SELALL,
                    "Görünenleri seç (+)",
                    self.focus == PFocus::SelAll,
                    true,
                ) + 1;
                x += button_bar::render_inline(
                    f,
                    x,
                    r.y,
                    end.saturating_sub(x),
                    &theme,
                    hits,
                    0,
                    B_SELNONE,
                    "Hiçbiri (-)",
                    self.focus == PFocus::SelNone,
                    true,
                ) + 1;
                if rule_filter {
                    x = self.render_rule_select(f, x, r, &theme, hits);
                }
                let n = if rb { 0 } else { lossy_count(pv) };
                if n > 0 {
                    let long = format!("{} {n} uyarı", g.warn);
                    let short = format!("{} {n}", g.warn);
                    let room = end.saturating_sub(x + 1);
                    let lbl = if width_of(&long) + 4 <= room {
                        Some(long)
                    } else if width_of(&short) + 4 <= room {
                        Some(short)
                    } else {
                        None
                    };
                    if let Some(lbl) = lbl {
                        let bw = width_of(&lbl) + 4;
                        button_bar::render_inline(
                            f,
                            end.saturating_sub(bw),
                            r.y,
                            bw,
                            &theme,
                            hits,
                            0,
                            B_WARN,
                            &lbl,
                            self.focus == PFocus::Warn,
                            true,
                        );
                        self.warn_drawn = true;
                    }
                }
            }
            PlanFilter::Problems => {
                let txt = "Bu sekmedekiler UYGULANMAZ; yalnızca bilginiz için.";
                f.buffer_mut()
                    .set_span(r.x, r.y, &Span::styled(txt, theme.bold()), r.width);
                if rule_filter {
                    let w = 6 + self.select_width() + 5;
                    let x = end.saturating_sub(w).max(r.x + width_of(txt) + 1);
                    self.render_rule_select(f, x, r, &theme, hits);
                }
            }
            PlanFilter::Zones => {
                let m = pv.plan.zones.iter().filter(|z| z.matched).count();
                let lbl = if pv.multi_rule() {
                    format!("Yalnızca en az bir kuralın uyduğu alan adları ({m})")
                } else {
                    format!("Yalnızca koşulu sağlayanlar ({m})")
                };
                radio::render_checkbox(
                    f,
                    r,
                    &theme,
                    hits,
                    0,
                    ZONES_ONLY,
                    &lbl,
                    pv.zones_matched_only,
                    self.focus == PFocus::ZonesOnly,
                    true,
                );
            }
            PlanFilter::Rules => {
                f.buffer_mut().set_span(
                    r.x,
                    r.y,
                    &Span::styled(
                        "Enter: Değişecekler o kurala süzülür. Kurallar alan adının İLK hâline bakar.",
                        theme.dim(),
                    ),
                    r.width,
                );
            }
        }
    }

    /// Süzgeç kutusunun değer genişliği.
    fn select_width(&self) -> u16 {
        width_of(self.rule_sel.value().unwrap_or("hepsi")).clamp(5, 18)
    }

    /// `Kural [ hepsi ▾]` kutusu (açık liste ayrıca, en son: [`Self::render_rule_list`]).
    /// Donus: sonraki x.
    fn render_rule_select(
        &mut self,
        f: &mut Frame,
        x: u16,
        r: Rect,
        theme: &Theme,
        hits: &mut HitMap,
    ) -> u16 {
        let end = r.x + r.width;
        // Yer darsa değer `…` ile kısalır (süzgeç her zaman görünür kalmalı).
        let w = self.select_width().min(end.saturating_sub(x + 11));
        if w < 4 {
            return x;
        }
        f.buffer_mut().set_span(x, r.y, &Span::raw("Kural "), 6);
        let mut closed = self.rule_sel.clone();
        closed.open = false;
        let w = select::render(
            f,
            Rect::new(x + 6, r.y, end.saturating_sub(x + 6), 1),
            theme,
            hits,
            RULE_SEL,
            &closed,
            w,
            self.focus == PFocus::RuleFilter && !self.rule_sel.open,
            true,
        );
        self.rule_box = Some(Rect::new(x + 6, r.y, w, 1));
        x + 6 + w + 1
    }

    /// Açık süzgeç listesi: kutunun altında katman 1 penceresi (dışarı tık kapatır), seçenekler
    /// kısaltılmadan (`widgets::popup` + `widgets::list`).
    fn render_rule_list(&self, f: &mut Frame, theme: &Theme, hits: &mut HitMap) {
        let (true, Some(anchor)) = (self.rule_sel.open, self.rule_box) else {
            return;
        };
        let opts = self.rule_sel.filtered();
        let w = opts
            .iter()
            .map(|(_, o)| width_of(o))
            .max()
            .unwrap_or(5)
            .max(12)
            + 6;
        let h = (opts.len().max(1) as u16 + 2).min(10);
        let title = if self.rule_sel.filter.is_empty() {
            "Kural süzgeci".to_string()
        } else {
            format!("Süz: {}", self.rule_sel.filter)
        };
        let pin = crate::tui::widgets::popup::render(
            f,
            f.area(),
            theme,
            hits,
            1,
            &crate::tui::widgets::popup::PopupSpec {
                title: &title,
                w,
                h,
                kind: BorderKind::Focus,
                place: crate::tui::widgets::popup::Place::Below(anchor),
                ..Default::default()
            },
        );
        let items: Vec<crate::tui::widgets::list::Entry> = opts
            .iter()
            .map(|(_, o)| crate::tui::widgets::list::Entry::new(o.to_string()))
            .collect();
        if items.is_empty() {
            f.buffer_mut().set_span(
                pin.x,
                pin.y,
                &Span::styled("(eşleşen kural yok)", theme.dim()),
                pin.width,
            );
            return;
        }
        let mut cur = ListCursor {
            cursor: self.rule_sel.cursor,
            ..Default::default()
        };
        crate::tui::widgets::list::list(
            f,
            pin,
            theme,
            hits,
            1,
            ListId(RULE_SEL.0),
            &items,
            &mut cur,
            true,
        );
    }

    /// Üst kenardaki arama düğmesi / alanı.
    fn render_search(
        &mut self,
        f: &mut Frame,
        outer: Rect,
        title_w: u16,
        theme: &Theme,
        hits: &mut HitMap,
    ) {
        let end = outer.x + outer.width.saturating_sub(2);
        let min_x = outer.x + title_w + 2;
        match &self.search {
            Some(inp) => {
                let inner = 11u16.min(end.saturating_sub(min_x + 5 + 4)).max(3);
                let total = 5 + inner + 4;
                if end < min_x + total {
                    return;
                }
                let fx = end - total;
                self.search_w = inner;
                f.buffer_mut().set_span(fx, outer.y, &Span::raw("Ara: "), 5);
                field::render_input(
                    f,
                    Rect::new(fx + 5, outer.y, inner + 4, 1),
                    theme,
                    hits,
                    0,
                    SEARCH,
                    inp,
                    inner,
                    self.focus == PFocus::Search,
                    true,
                );
            }
            None => {
                let lbl = format!("Ara{} (/)", theme.g.ellipsis);
                let bw = width_of(&lbl) + 4;
                if end < min_x + bw {
                    return;
                }
                button_bar::render_inline(
                    f,
                    end - bw,
                    outer.y,
                    bw,
                    theme,
                    hits,
                    0,
                    B_SEARCH,
                    &lbl,
                    self.focus == PFocus::SearchBtn,
                    true,
                );
            }
        }
    }

    fn render_main(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let ascii = app.ascii;
        let Some(pv) = app.plan.as_ref() else { return };
        let rb = pv.rollback.is_some();
        let job = job_for(app, pv);
        let [tab_r, body] =
            Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(area);
        // --- sekme satırı
        let tabs_list = pv.tabs();
        let titles: Vec<String> = tabs_list
            .iter()
            .map(|t| format!("{} {}", t.label(), pv.tab_count(*t)))
            .collect();
        let sel = tabs_list.iter().position(|t| *t == pv.filter).unwrap_or(0);
        tabs::render_row(
            f,
            tab_r,
            &theme,
            hits,
            0,
            &BorderTabs::new(TABS, titles, sel).focused(self.focus == PFocus::Tabs),
        );
        // --- ayrıntı içeriği (yerleşimden önce: kısa ise liste büyür)
        let key = (pv.filter, pv.cursor);
        if self.panel_key != Some(key) {
            self.panel_key = Some(key);
            self.panel_scroll = 0;
        }
        let wide = size_class(f.area()) == SizeClass::Wide;
        let det_w = if wide {
            (body.width * 2 / 5).max(40)
        } else {
            body.width
        };
        let (dtitle, dlines) = self.panel(app, pv, &theme, det_w.saturating_sub(4) as usize);
        let (main_r, det_r) = if wide {
            let [m, d] =
                Layout::horizontal([Constraint::Fill(1), Constraint::Length(det_w)]).areas(body);
            (m, (!dtitle.is_empty()).then_some(d))
        } else {
            let rest = body.height;
            let n_rows = pv.visible_len().max(1) as u16;
            // Dar ekran: tablo önce (ayrıntı paneli sığmazsa en az 4 satıra iner ve kaydırılır);
            // tablo kısaysa artan yükseklik ayrıntıya kalır.
            let det_full = if dtitle.is_empty() {
                0
            } else {
                dlines.len() as u16 + 2
            };
            let det_cap = det_full.min(6);
            let min_main = (4 + n_rows.min(3)).min(rest);
            let main_h = if 4 + n_rows + det_full <= rest {
                rest - det_full
            } else {
                (4 + n_rows).min(rest.saturating_sub(det_cap)).max(min_main)
            };
            let det_h = rest.saturating_sub(main_h);
            let main_r = Rect::new(body.x, body.y, body.width, main_h);
            let det = (det_h >= 3).then(|| Rect::new(body.x, body.y + main_h, body.width, det_h));
            (if det.is_none() { body } else { main_r }, det)
        };
        // --- ana panel
        let title = if rb {
            format!("Geri alma: {}", pv.filter.label())
        } else {
            pv.filter.label().to_string()
        };
        let kind = if self.rule_sel.open {
            BorderKind::Idle
        } else {
            BorderKind::Focus
        };
        let inner = panel::render(f, main_r, &theme, hits, 0, &Panel::new(&title).kind(kind));
        if pv.filter != PlanFilter::Rules {
            let tw = width_of(&panel::title_text(&theme, kind, &title));
            self.render_search(f, main_r, tw, &theme, hits);
        }
        let list_r = Rect::new(
            inner.x,
            inner.y + 1,
            inner.width,
            inner.height.saturating_sub(1),
        );
        let focused = self.focus == PFocus::List && !self.rule_sel.open;
        self.lc.cursor = pv.cursor;
        let len = pv.visible_len();
        if len == 0 && pv.filter != PlanFilter::Rules {
            let txt = if !pv.search.is_empty() {
                format!("'{}' ile eşleşen satır yok.", pv.search)
            } else if pv.rule_filter.is_some() && pv.filter.is_items() {
                "Bu kuralın bu sekmede satırı yok. Kural [hepsi] ile süzgeci kaldırabilirsiniz."
                    .into()
            } else {
                match pv.filter {
                    PlanFilter::Changes => "Bu sekmede satır yok: uygulanacak değişiklik bulunmadı. Diğer sekmelere bakın.".into(),
                    PlanFilter::Problems => "Çakışma ya da okunamayan alan adı yok.".into(),
                    PlanFilter::All => "Önizlemede satır yok.".into(),
                    _ => "Koşulu sağlayan alan adı yok. Üstteki kutuyu kaldırıp hepsini görebilirsiniz.".into(),
                }
            };
            let btns: Vec<(ButtonId, &str)> = if pv.search.is_empty() {
                vec![]
            } else {
                vec![(B_CLEAR, "Aramayı temizle")]
            };
            empty::render(f, list_r, &theme, hits, 0, &txt, &btns);
        } else {
            let zone_cols: Vec<Column>;
            let spec = match pv.filter {
                PlanFilter::Zones => {
                    let multi = !rb && pv.multi_rule() && job.is_some();
                    let n_rules = job.as_ref().map(|j| j.rules.len()).unwrap_or(0);
                    let shown = if n_rules > 4 { 3 } else { n_rules };
                    zone_cols = if multi {
                        let mut v = vec![Column::new("Alan adı", Constraint::Length(18))];
                        for h in RULE_HEADS.iter().take(shown) {
                            v.push(Column::new(h, Constraint::Length(5)));
                        }
                        if n_rules > 4 {
                            v.push(Column::new("…", Constraint::Length(7)));
                        }
                        v.push(Column::new("Sonuç", Constraint::Fill(1)));
                        v
                    } else {
                        COLS_ZONES.to_vec()
                    };
                    let mut rows = vec![];
                    let mut styles = vec![];
                    for zi in pv.visible_zones() {
                        let z = &pv.plan.zones[zi];
                        let st = if z.error.is_some() {
                            theme.danger()
                        } else if z.matched {
                            theme.base()
                        } else {
                            theme.dim()
                        };
                        let res = if z.error.is_some() {
                            format!("{} hata", theme.g.err)
                        } else if z.matched {
                            zone_result(pv, &z.zone.name, ascii, multi)
                        } else {
                            "—".into()
                        };
                        let mut cells = vec![Line::raw(truncate(
                            &z.zone.name,
                            if multi { 18 } else { 20 },
                        ))];
                        if let (true, Some(j)) = (multi, job.as_ref()) {
                            let outs = rule_outcomes(j, z);
                            for o in outs.iter().take(shown) {
                                cells.push(Line::raw(o.cell(ascii)));
                            }
                            if n_rules > 4 {
                                let yes = outs
                                    .iter()
                                    .skip(shown)
                                    .filter(|o| **o == RuleOutcome::Yes)
                                    .count();
                                cells.push(Line::raw(format!("+{} EVET", yes)));
                            }
                        } else {
                            let (gl, cond) = if z.error.is_some() {
                                (theme.g.err, "okunamadı")
                            } else if z.matched {
                                (theme.g.ok, "sağlandı")
                            } else {
                                (theme.g.mid, "sağlanmadı")
                            };
                            cells.push(Line::raw(format!("{gl} {cond}")));
                        }
                        cells.push(Line::raw(res));
                        rows.push(cells);
                        styles.push(st);
                    }
                    TableSpec {
                        list: LIST,
                        columns: &zone_cols,
                        rows,
                        row_style: styles,
                        focused,
                        scrollbar: ScrollbarAt::Border(main_r),
                        ..Default::default()
                    }
                }
                PlanFilter::Rules => {
                    let counts = per_rule_counts(&pv.plan, job.as_ref(), false);
                    let mut rows = vec![];
                    let mut styles = vec![];
                    for (i, c) in counts.iter().enumerate() {
                        let rule = job.as_ref().and_then(|j| j.rules.get(i));
                        let enabled = rule.is_none_or(|r| r.enabled);
                        let name = rule
                            .map(|r| r.name.trim().to_string())
                            .filter(|n| !n.is_empty())
                            .unwrap_or_else(|| "Adsız kural".into());
                        let num = |n: usize| {
                            if enabled {
                                n.to_string()
                            } else {
                                "—".into()
                            }
                        };
                        let status = if !enabled {
                            format!("{} kapalı", theme.g.off)
                        } else if c.conflict > 0 {
                            format!("{} çakışma", theme.g.warn)
                        } else if c.matched == 0 {
                            "uyan yok".into()
                        } else if rule.is_some_and(|r| r.actions.is_empty()) {
                            "yalnızca rapor".into()
                        } else {
                            theme.g.ok.to_string()
                        };
                        rows.push(vec![
                            Line::raw((i + 1).to_string()),
                            Line::raw(truncate(&name, 18)),
                            Line::raw(num(c.matched)),
                            Line::raw(num(c.create)),
                            Line::raw(num(c.update)),
                            Line::raw(num(c.delete)),
                            Line::raw(num(c.conflict)),
                            Line::raw(status),
                        ]);
                        styles.push(if enabled { theme.base() } else { theme.dim() });
                    }
                    TableSpec {
                        list: LIST,
                        columns: &COLS_RULES,
                        rows,
                        row_style: styles,
                        focused,
                        scrollbar: ScrollbarAt::Border(main_r),
                        empty: Some("Bu işte kural yok."),
                        ..Default::default()
                    }
                }
                _ => {
                    let (rows, styles, checks) = Self::item_rows(pv, &theme, ascii, job.as_ref());
                    let check = (pv.filter != PlanFilter::Problems).then_some(checks);
                    TableSpec {
                        list: LIST,
                        columns: if rb { &COLS_ITEMS_RB } else { &COLS_ITEMS },
                        rows,
                        row_style: styles,
                        check,
                        focused,
                        scrollbar: ScrollbarAt::Border(main_r),
                        ..Default::default()
                    }
                }
            };
            table::render(f, list_r, &theme, hits, 0, &spec, &mut self.lc);
            panel::bottom_right(
                f,
                main_r,
                Line::raw(scrollbar::position_text(
                    len,
                    self.lc.offset,
                    self.lc.view_h,
                )),
            );
        }
        // --- ayrıntı paneli
        if let Some(dr) = det_r {
            let dinner = panel::render(f, dr, &theme, hits, 0, &Panel::new(&dtitle));
            hits.add(dinner, 0, HitTarget::Scroll(PANEL));
            let view = dinner.height as usize;
            let max = dlines.len().saturating_sub(view) as u16;
            self.panel_scroll = self.panel_scroll.min(max);
            let start = self.panel_scroll as usize;
            for (i, l) in dlines.iter().skip(start).take(view).enumerate() {
                f.buffer_mut()
                    .set_line(dinner.x, dinner.y + i as u16, l, dinner.width);
            }
            if dlines.len() > view {
                scrollbar::render(f, dr, &theme, hits, 0, PANEL, dlines.len(), start, view);
                panel::bottom_right(
                    f,
                    dr,
                    Line::raw(scrollbar::position_text(dlines.len(), start, view)),
                );
            }
        }
        // --- araç çubuğu, en son açık süzgeç listesi (katman 1, tablonun üstünde)
        self.rule_box = None;
        if inner.height > 0 {
            self.render_toolbar(f, Rect::new(inner.x, inner.y, inner.width, 1), app, hits);
        }
        self.render_rule_list(f, &theme, hits);
    }
}

/// `BeforeAfter` satırının baştaki tek boşluğunu kaldırır (panel zaten iç dolgulu).
fn strip_lead(mut l: Line<'static>) -> Line<'static> {
    if let Some(first) = l.spans.first_mut() {
        if let Some(rest) = first.content.strip_prefix(' ') {
            first.content = rest.to_string().into();
        }
    }
    l
}

impl Screen for Preview {
    fn id(&self) -> ScreenId {
        ScreenId::Preview
    }

    fn step(&self, app: &App) -> StepLine {
        StepLine::flow(2, Safety::NoChangeShort).rollback(Self::rollback(app))
    }

    fn info(&self, app: &App) -> [String; 2] {
        let Some(pv) = app.plan.as_ref() else {
            return [
                "Gösterilecek bir önizleme yok.".into(),
                "→ Şimdi: [ Geri ] ile dönün ve önizlemeyi yeniden başlatın.".into(),
            ];
        };
        if pv.rollback.is_some() {
            let (mut a, b) = rollback_summary_tr(&pv.plan);
            // Seçilmeyen kalemler (varsayılan: '? belirsiz') özet cümlesinde açıkça söylenir:
            // "12 eklenen kayıt SİLİNECEK" yazıp 4'üne dokunmamak yanıltıcı olur.
            let sel = pv.selected_count();
            let total = pv.change_count();
            if sel != total && a.ends_with('.') {
                let unsel: Vec<&crate::engine::PlanItem> = pv
                    .plan
                    .items
                    .iter()
                    .filter(|i| i.kind.is_change() && !i.selected)
                    .collect();
                let unsure = unsel
                    .iter()
                    .filter(|i| i.note.contains("belirsiz kalem"))
                    .count();
                a.pop();
                if unsure > 0 && unsure == unsel.len() {
                    a.push_str(&format!(
                        " (seçili: {sel}; {unsure} belirsiz kalem seçilmedi, dokunulmayacak)."
                    ));
                } else {
                    a.push_str(&format!(
                        " (seçili: {sel}; {} seçilmedi, dokunulmayacak).",
                        total - sel
                    ));
                }
            }
            return fit_two(&a, &b);
        }
        match self.mode(app) {
            Mode::NoMatch => [
                plan_summary_tr(&pv.plan).0,
                "→ Şimdi: aşağıdaki olası nedenlere bakın.".into(),
            ],
            Mode::NoChange => [
                plan_summary_tr(&pv.plan).0,
                "→ Şimdi: yapılacak bir şey yok. [ Ana menü ] ile dönebilirsiniz.".into(),
            ],
            _ if pv.filter == PlanFilter::Zones && pv.multi_rule() => {
                let off = if app.ascii { "o" } else { "○" };
                [
                    scale_sentence_rules_tr(&pv.plan),
                    format!("→ \"—\" = kural bu alan adını kapsamıyor · \"{off}\" = kural kapalı."),
                ]
            }
            _ if pv.filter == PlanFilter::Zones => [
                scale_sentence_tr(&pv.plan),
                "  Her alan adının neden seçildiğini ya da seçilmediğini burada görürsünüz.".into(),
            ],
            _ if pv.filter == PlanFilter::Rules => {
                // Özet iki satıra taşarsa ikinci satır özete kalır (kırpılmaz).
                let [a, x] = fit_two(&plan_summary_tr(&pv.plan).0, "");
                [
                    a,
                    if x.trim().is_empty() {
                        "→ Şimdi: bir kurala Enter: Değişecekler o kurala süzülür.".into()
                    } else {
                        x
                    },
                ]
            }
            _ => {
                let (mut a, b) = plan_summary_tr(&pv.plan);
                let sel = pv.selected_count();
                if sel != pv.change_count() && a.ends_with('.') {
                    a.pop();
                    a.push_str(&format!(" (seçili: {sel})."));
                }
                if pv.filter == PlanFilter::Problems {
                    let [x, y] = fit_two(&a, "");
                    return [
                        x,
                        if y.trim().is_empty() {
                            "→ Şimdi: bu sekmedekiler UYGULANMAZ; nedenini okuyup gerekirse işi düzenleyin."
                                .into()
                        } else {
                            y
                        },
                    ];
                }
                if b.is_empty() {
                    // Özet sığmazsa ikinci satıra kayar (silme sayısı asla kırpılmaz).
                    let [x, y] = fit_two(&a, "");
                    return [
                        x,
                        if y.trim().is_empty() {
                            "→ Şimdi: satırları kontrol edin; uygunsa [ Uygula… ] ile onaya geçin."
                                .into()
                        } else {
                            y
                        },
                    ];
                }
                fit_two(&a, &b)
            }
        }
    }

    fn warnings(&self, app: &App) -> Vec<String> {
        if let Some((built, now)) = app.plan_stale() {
            return vec![format!(
                "Önizleme '{built}' hesabıyla hazırlandı, seçili hesap '{now}': [ Önizlemeyi yenile ]"
            )];
        }
        match app.plan.as_ref().and_then(|p| p.rollback.as_ref()) {
            Some(r) => vec![rollback_strip(app, &r.of_run)],
            None => vec![],
        }
    }

    fn buttons(&self, app: &App) -> Vec<ButtonSpec> {
        let Some(pv) = app.plan.as_ref() else {
            return vec![ButtonSpec::new("back", "Geri").primary()];
        };
        let sel = pv.selected_count();
        let apply_lbl = if pv.rollback.is_some() {
            "Geri almayı uygula…"
        } else {
            "Uygula…"
        };
        let stale = app.plan_stale().is_some();
        let apply = ButtonSpec::new("apply", apply_lbl)
            .key('A')
            .danger()
            .enabled_if(
                sel > 0 && !stale,
                if stale {
                    "Önizleme başka hesapla hazırlandı; önce [ Önizlemeyi yenile ]"
                } else {
                    "Uygulamak için en az bir satır seçin"
                },
            );
        let has_item = pv.current_item().is_some();
        let detail = ButtonSpec::new("detail", "Ayrıntı")
            .key('D')
            .enabled_if(has_item, "Önce listeden bir satır seçin");
        let json = ButtonSpec::new("json", "JSON…").key('J');
        let edit = ButtonSpec::new("edit", "İşi düzenle")
            .key('E')
            .enabled_if(app.job.is_some(), "Düzenlenecek iş yok");
        let refresh = ButtonSpec::new("refresh", "Önizlemeyi yenile").key('Y');
        if pv.rollback.is_some() {
            let back = ButtonSpec::new("back", "Vazgeç");
            return match pv.filter {
                PlanFilter::Problems => vec![refresh.primary(), detail, json, back],
                PlanFilter::Zones => vec![back.primary(), apply, json],
                _ => vec![apply.primary(), detail, json, back],
            };
        }
        let back = ButtonSpec::new("back", "Geri");
        if stale {
            return vec![refresh.primary(), apply, edit, back];
        }
        match self.mode(app) {
            Mode::NoMatch => vec![
                edit.primary(),
                ButtonSpec::new("zones", "Alan adlarım"),
                back,
            ],
            Mode::NoChange if pv.filter != PlanFilter::Rules => vec![
                ButtonSpec::new("home", "Ana menü").primary(),
                apply,
                detail,
                json,
                edit,
            ],
            _ => match pv.filter {
                PlanFilter::Problems => vec![edit.primary(), refresh, detail, back],
                PlanFilter::Zones => vec![back.primary(), apply, edit, json],
                PlanFilter::Rules => vec![
                    ButtonSpec::new("rulechanges", "Bu kuralın değişiklikleri")
                        .primary()
                        .enabled_if(pv.current_rule().is_some(), "Önce bir kural seçin"),
                    edit,
                    back,
                ],
                _ => vec![apply.primary(), detail, json, edit, back],
            },
        }
    }

    fn inline_buttons(&self, app: &App) -> Vec<ButtonSpec> {
        let Some(pv) = app.plan.as_ref() else {
            return vec![];
        };
        if self.mode(app) == Mode::NoMatch {
            return vec![];
        }
        let mut v = vec![];
        if pv.filter != PlanFilter::Rules && self.search.is_none() {
            v.push(ButtonSpec {
                id: B_SEARCH,
                ..ButtonSpec::new("", "Ara…").key('/')
            });
        }
        if matches!(pv.filter, PlanFilter::Changes | PlanFilter::All) {
            v.push(ButtonSpec {
                id: B_SELALL,
                ..ButtonSpec::new("", "Görünenleri seç").key('+')
            });
            v.push(ButtonSpec {
                id: B_SELNONE,
                ..ButtonSpec::new("", "Hiçbiri").key('-')
            });
        }
        v
    }

    fn context(&self, app: &App) -> Option<String> {
        let pv = app.plan.as_ref()?;
        let r = pv.rule_filter.filter(|_| pv.filter.is_items())?;
        Some(format!("Süzgeç: {}", rule_label(pv.job.as_ref(), r)))
    }

    fn idle_message(&self, app: &App) -> Option<String> {
        match self.mode(app) {
            Mode::NoPlan => None,
            Mode::NoMatch => Some(
                "Bu ekranda hiçbir şey değişmez. Koşulu düzeltip yeniden önizleyebilirsiniz."
                    .into(),
            ),
            _ => match app.plan.as_ref().map(|p| p.filter) {
                Some(PlanFilter::Rules) => Some(
                    "Kural süzgeci Değişecekler, Çakışma/Hata ve Tümü sekmelerinde durur.".into(),
                ),
                Some(PlanFilter::Zones) => {
                    Some("Ayrıntı: alan adının kural kural sonucu (aşağıdaki panel).".into())
                }
                _ => Some(
                    "Space ya da kutuya tık: seç/kaldır · Enter ya da ikinci tık: tam ayrıntı"
                        .into(),
                ),
            },
        }
    }

    fn key_hint(&self, app: &App) -> Option<String> {
        if self.mode(app) == Mode::NoMatch {
            return Some(" Tab düğmeler · Enter seç · Esc geri · F1 yardım".into());
        }
        if app
            .plan
            .as_ref()
            .is_some_and(|p| p.filter == PlanFilter::Rules)
        {
            return Some(" ↑↓ hareket · ←→ sekme · Enter süz · Esc geri · F1 yardım".into());
        }
        Some(" ↑↓ hareket · ←→ sekme · Space işaretle · Enter ayrıntı · / ara · Esc geri".into())
    }

    fn focus_in_text(&self) -> bool {
        self.focus == PFocus::Search && self.search.is_some()
    }

    fn captures_typing(&self) -> bool {
        self.rule_sel.open
    }

    fn on_show(&mut self, app: &mut App) -> Nav {
        // "Tekrar önizle" (U2) bu ekrana dönüp taramayı başlatmış olabilir.
        if app.plan.is_none() {
            if let Some(s) = &app.scan {
                let p = if s.rollback_of.is_some() {
                    ScanPurpose::Rollback
                } else {
                    ScanPurpose::Plan
                };
                return Nav::Replace(Target::Scan(p));
            }
        }
        self.sync(app);
        Nav::Stay
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        if let Some(pv) = app.plan.as_ref() {
            let opts = rule_options(pv);
            if opts != self.rule_sel.options {
                let sel = pv.rule_filter.map(|r| r + 1).unwrap_or(0);
                self.rule_sel = SelectState::new(opts, sel);
            }
        }
        match self.mode(app) {
            Mode::NoPlan => Self::render_no_plan(f, area, &theme, hits),
            Mode::NoMatch => self.render_no_match(f, area, app, hits),
            _ => self.render_main(f, area, app, hits),
        }
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        if app.plan.is_none() {
            return match act {
                Action::Press(ButtonId("back")) | Action::Back => Nav::Pop,
                Action::Tick => Nav::Stay,
                _ => Nav::Ignored,
            };
        }
        self.sync(app);
        // Açık kural süzgeci listesi eylemleri önce alır; dışarı tık kapatır.
        if self.rule_sel.open {
            let outside = matches!(
                act,
                Action::Click { target, .. }
                    if !matches!(target, HitTarget::Row { list, .. } if *list == ListId(RULE_SEL.0))
                        && *target != HitTarget::Field(RULE_SEL)
            );
            if outside || matches!(act, Action::Press(_)) {
                self.rule_sel.open = false;
            } else if !matches!(act, Action::Tick) {
                match self.rule_sel.handle(act, RULE_SEL) {
                    SelectEvent::Changed => {
                        let r = self.rule_sel.selected.checked_sub(1);
                        self.set_rule_filter(app, r);
                        self.focus = PFocus::RuleFilter;
                        return Nav::Stay;
                    }
                    _ => return Nav::Stay,
                }
            }
        }
        let no_match = self.mode(app) == Mode::NoMatch;
        if no_match && !matches!(self.focus, PFocus::Fix | PFocus::ZonesTab) {
            self.focus = if self.fix_value(app).is_some() {
                PFocus::Fix
            } else {
                PFocus::ZonesTab
            };
        }
        // Arama alanı odaktayken
        if self.focus_in_text() {
            match act {
                Action::Input(k) => {
                    if let Some(inp) = self.search.as_mut() {
                        if inp.handle_key(*k) {
                            let v = inp.value().to_string();
                            if let Some(pv) = app.plan.as_mut() {
                                pv.set_search(&v);
                            }
                            Self::search_message(app);
                        }
                    }
                    return Nav::Stay;
                }
                Action::Paste(s) => {
                    if let Some(inp) = self.search.as_mut() {
                        inp.paste(s);
                        let v = inp.value().to_string();
                        if let Some(pv) = app.plan.as_mut() {
                            pv.set_search(&v);
                        }
                        Self::search_message(app);
                    }
                    return Nav::Stay;
                }
                Action::Activate => {
                    self.focus = PFocus::List;
                    if self.search.as_ref().is_some_and(|s| s.is_blank()) {
                        self.search = None;
                    }
                    return Nav::Stay;
                }
                Action::Back => {
                    self.clear_search(app);
                    return Nav::Stay;
                }
                Action::Up | Action::Down | Action::PageUp | Action::PageDown => {
                    self.focus = PFocus::List;
                }
                _ => {}
            }
        }
        match act {
            Action::Tick => Nav::Stay,
            Action::Press(id) => self.press(*id, app),
            Action::Back => self.back(app),
            Action::FocusNext => self.cycle(app, true),
            Action::FocusPrev => self.cycle(app, false),
            Action::FocusEnter { from_end } => {
                let v = self.focusables(app);
                let f = if *from_end { v.last() } else { v.first() };
                match f {
                    Some(f) => {
                        self.focus = *f;
                        Nav::Stay
                    }
                    None => Nav::Ignored,
                }
            }
            Action::Input(k) => {
                if no_match {
                    return Nav::Stay;
                }
                match k.code {
                    crossterm::event::KeyCode::Char('/') => {
                        self.open_search(app);
                        Nav::Stay
                    }
                    crossterm::event::KeyCode::Char('+') => self.select_visible(app, true),
                    crossterm::event::KeyCode::Char('-') => self.select_visible(app, false),
                    _ => Nav::Stay,
                }
            }
            Action::Left | Action::Right if !no_match => {
                if let Some(pv) = app.plan.as_ref() {
                    let f = pv.step_filter(matches!(act, Action::Right));
                    self.set_filter(app, f);
                }
                Nav::Stay
            }
            Action::Click {
                target: HitTarget::Tab { group, index },
                ..
            } if *group == TABS => {
                let f = app
                    .plan
                    .as_ref()
                    .and_then(|p| p.tabs().get(*index).copied());
                if let Some(f) = f {
                    self.set_filter(app, f);
                }
                self.focus = PFocus::Tabs;
                Nav::Stay
            }
            Action::Click {
                target: HitTarget::Field(id),
                ..
            } if *id == SEARCH => {
                self.focus = PFocus::Search;
                if let (Some(inp), Some(c)) = (self.search.as_mut(), app.click_col) {
                    inp.click_at(c as usize, self.search_w as usize);
                }
                Nav::Stay
            }
            Action::Click {
                target: HitTarget::Field(id),
                ..
            } if *id == RULE_SEL => {
                self.focus = PFocus::RuleFilter;
                self.rule_sel.handle(act, RULE_SEL);
                Nav::Stay
            }
            Action::Click {
                target: HitTarget::Toggle(id),
                ..
            } if *id == ZONES_ONLY => {
                self.focus = PFocus::ZonesOnly;
                if let Some(pv) = app.plan.as_mut() {
                    let on = !pv.zones_matched_only;
                    pv.set_zones_matched_only(on);
                }
                Nav::Stay
            }
            Action::Scroll {
                target: Some(t),
                lines,
            } if *t == PANEL => {
                let v = self.panel_scroll as i32 + *lines as i32;
                self.panel_scroll = v.max(0) as u16;
                Nav::Stay
            }
            Action::Toggle | Action::Activate => match self.focus {
                PFocus::List => {
                    if let Some(n) = self.list_event(act, app) {
                        return n;
                    }
                    Nav::Stay
                }
                PFocus::Tabs => Nav::Stay,
                _ => self.focus_press(app),
            },
            _ => {
                if no_match {
                    return Nav::Ignored;
                }
                match self.list_event(act, app) {
                    Some(n) => n,
                    None => Nav::Ignored,
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::app::LoadedJob;
    use crate::tui::plan_view::tests::{dmarc_job, dmarc_plan, rules_job, rules_plan, sample_plan};
    use crate::tui::plan_view::RollbackCtx;
    use crate::tui::shell::Tui;
    use crate::tui::testkit::*;
    use crossterm::event::{KeyCode, MouseButton, MouseEventKind};

    /// Etiketi tamponda ALTTAN aramaya başlayarak bulur (bilgi satırlarındaki aynı metni değil,
    /// düğme çubuğunu/pencereyi tıklamak için) ve Down+Up gönderir.
    pub(crate) fn click_last(t: &mut Tui, label: &str) -> bool {
        let b = render(t, 80, 24);
        for y in (0..b.area.height).rev() {
            let r = row(&b, y);
            if let Some(i) = r.find(label) {
                let x = r[..i].chars().count() as u16 + label.chars().count() as u16 / 2;
                let k = MouseButton::Left;
                mouse(t, MouseEventKind::Down(k), x, y);
                mouse(t, MouseEventKind::Up(k), x, y);
                return true;
            }
        }
        false
    }

    fn down(t: &mut Tui, x: u16, y: u16) {
        mouse(t, MouseEventKind::Down(MouseButton::Left), x, y);
        mouse(t, MouseEventKind::Up(MouseButton::Left), x, y);
    }

    /// Değişmezler + arama/seçim kalıntısını temizle (`/`, `+`, `-` tuşları gönderilir).
    fn inv(t: &mut Tui) {
        let sel: Vec<bool> = t
            .app
            .plan
            .as_ref()
            .map(|p| p.plan.items.iter().map(|i| i.selected).collect())
            .unwrap_or_default();
        let filter = t.app.plan.as_ref().map(|p| p.filter);
        assert_invariants(t);
        if t.stack.last().is_some_and(|s| s.focus_in_text()) {
            key(t, KeyCode::Esc);
        }
        if let Some(p) = t.app.plan.as_mut() {
            for (it, s) in p.plan.items.iter_mut().zip(sel) {
                it.selected = s;
            }
            if let Some(f) = filter {
                p.filter = f;
            }
        }
    }

    pub(crate) fn tui_with_plan(plan: crate::engine::Plan) -> Tui {
        let mut t = test_tui();
        t.app.job = Some(LoadedJob {
            job: dmarc_job(),
            path: None,
            dirty: false,
        });
        t.app.plan = Some(PlanView::new(plan, None));
        push(&mut t, Target::Preview);
        t
    }

    /// Çok kurallı iş (F-KURAL, `rules_job`) önizlemesi.
    pub(crate) fn tui_rules() -> Tui {
        let mut t = test_tui();
        t.app.job = Some(LoadedJob {
            job: rules_job(),
            path: None,
            dirty: false,
        });
        t.app.plan = Some(PlanView::new(rules_plan(), None));
        push(&mut t, Target::Preview);
        t
    }

    fn pv(t: &Tui) -> &PlanView {
        t.app.plan.as_ref().unwrap()
    }

    #[test]
    fn plan_screen_renders_80x24() {
        let mut t = tui_with_plan(dmarc_plan());
        inv(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(row(&b, 1).contains("Adım 2/4"), "{s}");
        assert!(row(&b, 1).contains("● Önizle"), "{s}");
        assert!(row(&b, 1).contains("Hiçbir şey değişmez"), "{s}");
        assert!(
            row(&b, 2).contains(
                "3 alan adında değişiklik yapılacak: 1 kayıt eklenecek, 2 kayıt güncellenecek."
            ),
            "{s}"
        );
        assert!(
            row(&b, 3).contains("1 alan adında çakışma var, ona dokunulmayacak. 1'i zaten iyi."),
            "{s}"
        );
        // satir 4: sekmeler (secili ters renk), 5: odak paneli + Ara, 6: arac cubugu, 7: baslik
        let tabs = row(&b, 4);
        for l in [
            "Değişecekler 3",
            "Çakışma/Hata 1",
            "Tümü 5",
            "Alan adları 7",
            "Kurallar 1",
        ] {
            assert!(tabs.contains(l), "{l}: {s}");
        }
        let (x, _) = find(&b, "Değişecekler 3").unwrap();
        assert!(b[(x, 4)]
            .modifier
            .contains(ratatui::style::Modifier::UNDERLINED | ratatui::style::Modifier::BOLD));
        assert!(row(&b, 5).starts_with("┏▶ Değişecekler"), "{s}");
        assert!(row(&b, 5).contains("[ Ara… (/) ]"), "{s}");
        assert!(row(&b, 6).contains("Seçili 3/3"), "{s}");
        assert!(row(&b, 6).contains("[ Görünenleri seç (+) ]"), "{s}");
        assert!(row(&b, 6).contains("[ Hiçbiri (-) ]"), "{s}");
        assert!(row(&b, 6).contains("⚠ 1 uyarı"), "{s}");
        assert!(
            !row(&b, 6).contains("Kural ["),
            "tek kurallı işte süzgeç yok: {s}"
        );
        assert!(
            row(&b, 7).contains("Seç İşlem") && row(&b, 7).contains("Kural Not"),
            "{s}"
        );
        assert!(
            s.contains("▶ [x] + Eklenecek     alpha.com.tr     TXT _dmarc   1"),
            "{s}"
        );
        assert!(
            s.contains("[x] ~ Güncellenecek beta.com         TXT _dmarc   1     p: reject → none"),
            "{s}"
        );
        assert!(s.contains("⚠ etiket kaybı"), "{s}");
        assert!(s.contains("1-3 / 3 ┛"), "{s}");
        // ayrinti paneli: imlecteki satir (alpha, Create)
        assert!(
            s.contains("╭ alpha.com.tr · TXT _dmarc.alpha.com.tr · + eklenecek"),
            "{s}"
        );
        assert!(s.contains("ÖNCE : (yok, yeni eklenecek)"), "{s}");
        assert!(
            s.contains("SONRA: v=DMARC1; p=none; sp=none; adkim=r; aspf=r"),
            "{s}"
        );
        assert!(
            s.contains("Neden: Kural 1 · E1 AYARLA · seçim: \"v=DMARC1\" ile başlayan"),
            "{s}"
        );
        assert!(row(&b, 22).contains("[ Uygula… (A) ]"), "{s}");
        assert!(row(&b, 22).contains("[ İşi düzenle (E) ]"), "{s}");
        // zeta satirina in: rua kaybi uyarisi panelde (panel kayar)
        key(&mut t, KeyCode::End);
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("ÖNCE : v=DMARC1; p=quarantine; rua=mailto:d@zeta.com"),
            "{s}"
        );
        assert!(
            s.contains("⚠ Dikkat: eski kayıttaki rua=mailto:d@zeta.com yeni kayıtta yok"),
            "{s}"
        );
        assert!(s.contains("raporları artık bu adrese gitmeyecek)."), "{s}");
        assert!(
            s.contains("ℹ Politika gevşiyor: p=quarantine → p=none"),
            "{s}"
        );
        assert!(s.contains("1-7 / 8 ╯"), "panel konumu: {s}");
        // tekerlek: son satir (TTL) gorunur
        let (x, y) = find(&render(&mut t, 80, 24), "ÖNCE : v=DMARC1").unwrap();
        mouse(&mut t, MouseEventKind::ScrollDown, x, y);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("TTL: 3600 (korunur)"), "{s}");
        assert!(s.contains("2-8 / 8"), "{s}");
    }

    #[test]
    fn preview_snapshots_120x40_side_panel() {
        let mut t = tui_rules();
        let b = render(&mut t, 120, 40);
        let s = text(&b);
        // Wide: ayrinti paneli sagda, ayni satirda
        let r5 = row(&b, 5);
        assert!(r5.starts_with("┏▶ Değişecekler"), "{s}");
        assert!(r5.contains("╭ alpha.com.tr · A alpha.com.tr"), "{s}");
        assert!(r5.contains("[ Ara… (/) ]"), "{s}");
        assert!(s.contains("Kural [ hepsi ▾]"), "{s}");
        assert!(s.contains("1-9 / 9"), "tum satirlar gorunur: {s}");
        assert!(s.contains("Neden: Kural 1 'A taşıma' · E1 DEĞİŞTİR"), "{s}");
        for tab in 0..5 {
            let s = text(&render(&mut t, 120, 40));
            assert_eq!(s.matches('┏').count(), 1, "{s}");
            assert!(!s.contains("Toplu DNS Aracı │ Hesap") || s.lines().count() == 40);
            if tab < 4 {
                key(&mut t, KeyCode::Right);
            }
        }
    }

    #[test]
    fn tabs_problems_zones_and_large_window() {
        let mut t = tui_with_plan(dmarc_plan());
        assert!(click_label(&mut t, "Çakışma/Hata 1"));
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert_eq!(pv(&t).filter, PlanFilter::Problems);
        assert!(row(&b, 5).starts_with("┏▶ Çakışma/Hata"), "{s}");
        assert!(s.contains("Bu sekmedekiler UYGULANMAZ"), "{s}");
        assert!(
            row(&b, 7).contains("İşlem") && !row(&b, 7).contains("Seç"),
            "kutu sutunu yok: {s}"
        );
        assert!(
            s.contains("! Çakışma") && s.contains("2 DMARC kaydı var"),
            "{s}"
        );
        assert!(s.contains("gamma.com.tr · Neden dokunulmuyor?"), "{s}");
        assert!(
            s.contains("\"v=DMARC1\" ile başlayan 2 ayrı _dmarc kaydı var"),
            "{s}"
        );
        assert!(s.contains("Kaynak: Kural 1 · E1 AYARLA"), "{s}");
        assert!(
            row(&b, 22).contains("[ İşi düzenle (E) ]")
                && row(&b, 22).contains("[ Önizlemeyi yenile (Y) ]")
        );
        inv(&mut t);
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Kayıt 1: v=DMARC1; p=reject"),
            "panel kayar: {s}"
        );
        // Alan adlari sekmesi (← → ile)
        key(&mut t, KeyCode::Right);
        key(&mut t, KeyCode::Right);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert_eq!(pv(&t).filter, PlanFilter::Zones);
        assert!(row(&b, 5).starts_with("┏▶ Alan adları"), "{s}");
        assert!(
            row(&b, 2).contains("7 alan adına bakıldı: 5'i koşulu sağladı, 2'si sağlamadı"),
            "{s}"
        );
        assert!(s.contains("[x] Yalnızca koşulu sağlayanlar (5)"), "{s}");
        assert!(
            s.contains("alpha.com.tr") && s.contains("✓ sağlandı") && s.contains("+ 1 eklenecek"),
            "{s}"
        );
        assert!(!s.contains("akdeniz.org"), "saglamayanlar gizli\n{s}");
        assert!(
            s.contains("Koşul 1 (@ MX en az biri tam olarak mail.example.net): EVET"),
            "{s}"
        );
        inv(&mut t);
        assert!(click_label(&mut t, "[x] Yalnızca"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("akdeniz.org") && s.contains("sağlanmadı"), "{s}");
        // Tumu sekmesi
        key(&mut t, KeyCode::Left);
        let b = render(&mut t, 80, 24);
        assert_eq!(pv(&t).filter, PlanFilter::All);
        assert!(text(&b).contains("= Zaten doğru"));
        // buyuk pencere
        let b = render(&mut t, 120, 40);
        assert!(text(&b).contains("Tümü 5"));
    }

    #[test]
    fn rollback_plan_and_small_terminal_do_not_panic() {
        let mut p = dmarc_plan();
        p.items.retain(|i| i.kind.is_change());
        p.items[0].kind = ItemKind::Delete;
        p.items[0].before = Some(crate::model::DnsRecord {
            id: "x".into(),
            record_type: "TXT".into(),
            name: "_dmarc.alpha.com.tr".into(),
            content: "v=DMARC1; p=none".into(),
            ttl: 1,
            proxied: None,
            priority: None,
            comment: None,
            extra: Default::default(),
        });
        p.items[0].after = None;
        p.items[1].note =
            "rollback (belirsiz kalem: sonucu loglanmamis, canli durumla degerlendirildi): x"
                .into();
        let mut t = test_tui();
        t.app.plan = Some(PlanView::new(
            p,
            Some(RollbackCtx {
                of_run: "20261211T143818Z-dmarc-standart".into(),
                job: dmarc_job(),
            }),
        ));
        push(&mut t, Target::Preview);
        inv(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            row(&b, 1).contains("GERİ ALMA") && row(&b, 1).contains("Adım 2/4"),
            "{s}"
        );
        assert!(s.contains("eski hâle dönülecek"), "{s}");
        assert!(s.contains("GERİ ALMA: dmarc-standart ("), "{s}");
        assert!(s.contains("┏▶ Geri alma: Değişecekler"), "{s}");
        assert!(
            s.contains("- SİLİNECEK") && s.contains("bu işlemde eklenmişti"),
            "{s}"
        );
        assert!(s.contains("? belirsiz"), "{s}");
        assert!(s.contains("[ Geri almayı uygula… (A) ]"), "{s}");
        assert!(!s.contains("İşi düzenle"), "{s}");
        // belirsiz kalem secili gelmez
        assert!(s.contains("Seçili 2/3"), "{s}");
        // zeta (Update): SU AN / GERI ALINCA
        key(&mut t, KeyCode::End);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("ŞU AN") && s.contains("GERİ ALINCA"), "{s}");
        for (w, h) in [(20, 6), (40, 10), (79, 23), (200, 60), (120, 40)] {
            let _ = render(&mut t, w, h);
        }
    }

    #[test]
    fn r1_hides_rule_ui() {
        let mut t = test_tui();
        t.app.job = Some(LoadedJob {
            job: rules_job(),
            path: None,
            dirty: false,
        });
        t.app.plan = Some(PlanView::new(
            rules_plan(),
            Some(RollbackCtx {
                of_run: "20261211T143818Z-ip-ve-spf".into(),
                job: rules_job(),
            }),
        ));
        push(&mut t, Target::Preview);
        assert!(pv(&t).job.is_none(), "geri almada iş tutulmaz");
        inv(&mut t);
        for _ in 0..5 {
            let b = render(&mut t, 80, 24);
            let s = text(&b);
            assert!(!s.contains("Kurallar "), "Kurallar sekmesi yok: {s}");
            assert!(!s.contains("Kural ["), "süzgeç yok: {s}");
            assert!(!s.contains("Kural Not") && !s.contains("K1"), "{s}");
            assert!(!s.contains("Neden: Kural"), "{s}");
            key(&mut t, KeyCode::Right);
            assert_ne!(pv(&t).filter, PlanFilter::Rules);
        }
        let _ = render(&mut t, 120, 40);
    }

    #[test]
    fn p1_rule_column_and_filter() {
        let mut t = tui_rules();
        inv(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(row(&b, 4).contains("Kurallar 4"), "{s}");
        assert!(row(&b, 6).contains("Kural [ hepsi ▾]"), "{s}");
        assert!(
            s.contains("+ Eklenecek     alpha.com.tr     TXT www      3     her kayıt: www"),
            "for_each notu: {s}"
        );
        let all_changes = pv(&t).visible_items().len();
        // Fareyle süzgeci aç, "2 A'ya göre SPF"yi seç
        assert!(click_label(&mut t, "hepsi ▾"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("2 A'ya göre SPF"), "{s}");
        assert_eq!(
            s.matches('┏').count(),
            1,
            "liste açıkken tek odak paneli: {s}"
        );
        assert!(t.stack.last().unwrap().captures_typing());
        assert!(click_label(&mut t, "2 A'ya göre SPF"));
        assert_eq!(pv(&t).rule_filter, Some(1));
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(row(&b, 6).contains("Kural [ 2 A'ya göre S… ▾]"), "{s}");
        assert_eq!(
            t.stack.last().unwrap().context(&t.app).as_deref(),
            Some("Süzgeç: Kural 2 'A'ya göre SPF'")
        );
        let vis = pv(&t).visible_items();
        assert!(vis.len() < all_changes && !vis.is_empty());
        assert!(vis
            .iter()
            .all(|i| pv(&t).plan.items[*i].rule_index == Some(1)));
        assert!(s.contains("ornek.com.tr     TXT @        2"), "{s}");
        // Tümü sekmesinde de süzgeç durur
        assert!(click_label(&mut t, "Tümü 10"));
        assert!(pv(&t)
            .visible_items()
            .iter()
            .all(|i| pv(&t).plan.items[*i].rule_index == Some(1)));
        // Süzgeç kaldırılınca bütün satırlar geri gelir (klavye yolu: p1_rule_filter_keyboard)
        let mut p = t.app.plan.take().unwrap();
        p.set_rule_filter(None);
        p.set_filter(PlanFilter::Changes);
        t.app.plan = Some(p);
        assert_eq!(pv(&t).visible_items().len(), all_changes);
        // ASCII + invarianlar süzgeçli durumda
        inv(&mut t);
    }

    #[test]
    fn p1_rule_filter_keyboard() {
        let mut t = tui_rules();
        // icerik odagi: liste → Tab ile süzgece (Liste, Sekmeler, Ara, +, -, Kural)
        let sc = t.stack.last_mut().unwrap();
        for _ in 0..5 {
            sc.on_action(&Action::FocusNext, &mut t.app);
        }
        sc.on_action(&Action::Activate, &mut t.app);
        assert!(sc.captures_typing(), "Enter açılır listeyi açar");
        sc.on_action(&Action::Down, &mut t.app);
        sc.on_action(&Action::Down, &mut t.app);
        sc.on_action(&Action::Down, &mut t.app);
        sc.on_action(&Action::Activate, &mut t.app);
        assert!(!sc.captures_typing());
        assert_eq!(t.app.plan.as_ref().unwrap().rule_filter, Some(2));
        // yazarak süz: "hep" + Enter = hepsi
        let sc = t.stack.last_mut().unwrap();
        sc.on_action(&Action::Activate, &mut t.app);
        for c in "hep".chars() {
            sc.on_action(
                &Action::Input(crossterm::event::KeyEvent::new(
                    KeyCode::Char(c),
                    crossterm::event::KeyModifiers::NONE,
                )),
                &mut t.app,
            );
        }
        sc.on_action(&Action::Activate, &mut t.app);
        assert_eq!(t.app.plan.as_ref().unwrap().rule_filter, None);
        // Esc açık listeyi kapatır, önizleme yerinde
        let sc = t.stack.last_mut().unwrap();
        sc.on_action(&Action::Activate, &mut t.app);
        sc.on_action(&Action::Back, &mut t.app);
        assert!(!sc.captures_typing());
        assert!(t.app.plan.is_some());
    }

    #[test]
    fn p1_domains_rule_columns() {
        let mut t = tui_rules();
        assert!(click_label(&mut t, "Alan adları 4"));
        inv(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            row(&b, 2)
                .contains("4 alan adına bakıldı: 4'ünde en az bir kural uydu, 0'ında hiçbiri."),
            "{s}"
        );
        assert!(s.contains("\"—\" = kural bu alan adını kapsamıyor"), "{s}");
        assert!(
            s.contains("Alan adı           K1    K2    K3    K4    Sonuç"),
            "{s}"
        );
        assert!(
            s.contains("alpha.com.tr       EVET  —     EVET  ○     + 2, ~ 2"),
            "{s}"
        );
        assert!(s.contains("ornek.com.tr       EVET  EVET  EVET  ○"), "{s}");
        assert!(s.contains("delta.org          EVET  —     HAYIR ○"), "{s}");
        assert!(
            s.contains("[x] Yalnızca en az bir kuralın uyduğu alan adları (4)"),
            "{s}"
        );
        // ayrinti: ZoneReport.details birebir
        assert!(s.contains("╭ alpha.com.tr · neden?"), "{s}");
        assert!(
            s.contains("Kural 2 'A'ya göre SPF': kapsam dışı (atlandı)"),
            "{s}"
        );
        // Türkçe kural/koşul satırları; panel kaydırılır (dar ekranda tablo önce)
        assert!(s.contains("K1: herhangi bir addaki A kayıtlarından"), "{s}");
        assert!(s.contains("1-6 / 9"), "{s}");
        let pv = t.app.plan.as_ref().unwrap();
        let z = pv
            .plan
            .zones
            .iter()
            .find(|z| z.zone.name == "alpha.com.tr")
            .unwrap();
        let lines = zone_detail_tr(z, t.app.job.as_ref().map(|j| &j.job));
        assert!(
            lines
                .iter()
                .any(|l| l == "Kural 4 'MX yoksa': KAPALI (atlandı)"),
            "{lines:?}"
        );
        // 4'ten fazla kural: ilk 3 sütun + "…"
        let mut j = rules_job();
        let extra = j.rules[0].clone();
        j.rules.push(crate::job::Rule {
            name: "Beşinci".into(),
            ..extra
        });
        let plan = crate::tui::plan_view::tests::plan_for(&j);
        let mut t = test_tui();
        t.app.job = Some(LoadedJob {
            job: j,
            path: None,
            dirty: false,
        });
        t.app.plan = Some(PlanView::new(plan, None));
        push(&mut t, Target::Preview);
        assert!(click_label(&mut t, "Alan adları 4"));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Alan adı           K1    K2    K3    …       Sonuç"),
            "{s}"
        );
        assert!(
            s.contains("alpha.com.tr       EVET  —     EVET  +1 EVET"),
            "{s}"
        );
        assert!(!s.contains("K4"), "{s}");
        let _ = render(&mut t, 120, 40);
    }

    #[test]
    fn p1_rules_tab_counts() {
        let mut t = tui_rules();
        assert!(click_label(&mut t, "Kurallar 4"));
        inv(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(row(&b, 5).starts_with("┏▶ Kurallar"), "{s}");
        assert!(
            !row(&b, 5).contains("Ara…"),
            "Kurallar sekmesinde arama yok: {s}"
        );
        assert!(
            s.contains("#  Kural              Uydu  + Ekle ~ Günc. - Sil ! Çak. Durum"),
            "{s}"
        );
        assert!(
            s.contains("▶ 1  A taşıma           4     0      4       0     0      ✓"),
            "{s}"
        );
        assert!(
            s.contains("2  A'ya göre SPF      1     0      1       0     0      ✓"),
            "{s}"
        );
        assert!(
            s.contains("3  Eski IP işaretle   3     4      0       0     0      ✓"),
            "{s}"
        );
        assert!(
            s.contains("4  MX yoksa           —     —      —       —     —      ○ kapalı"),
            "{s}"
        );
        assert!(s.contains("╭ Kural 1 'A taşıma'"), "{s}");
        assert!(
            s.contains("Uyduğu alan adları (4): alpha.com.tr, beta.com"),
            "{s}"
        );
        assert!(row(&b, 22).contains("[ Bu kuralın değişiklikleri ]"), "{s}");
        // sayilar per_rule_counts ile ayni
        let counts = per_rule_counts(&pv(&t).plan, pv(&t).job.as_ref(), false);
        assert_eq!(counts[2].create, 4);
        assert_eq!(counts[0].update, 4);
        // Space: isaretlenecek bir sey yok
        key(&mut t, KeyCode::Down);
        ch(&mut t, ' ');
        assert!(t
            .app
            .status
            .as_ref()
            .unwrap()
            .text
            .contains("işaretlenecek satır yok"));
        // 3. kurala in, Enter: Degisecekler o kurala suzulur
        key(&mut t, KeyCode::Down);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Uyduğu alan adları (3)"), "{s}");
        key(&mut t, KeyCode::Enter);
        assert_eq!(pv(&t).filter, PlanFilter::Changes);
        assert_eq!(pv(&t).rule_filter, Some(2));
        assert_eq!(pv(&t).visible_items().len(), 4);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Kural [ 3 Eski IP işa… ▾]"), "{s}");
        assert!(t
            .app
            .status
            .as_ref()
            .unwrap()
            .text
            .contains("Yalnız Kural 3 'Eski IP işaretle' gösteriliyor; kaldırmak için"));
        // Fareyle: Kurallar sekmesine dön, kurala çift tık
        assert!(click_label(&mut t, "Kurallar 4"));
        let b = render(&mut t, 80, 24);
        let (x, y) = find(&b, "A'ya göre SPF      1").unwrap();
        down(&mut t, x, y);
        down(&mut t, x, y);
        assert_eq!(pv(&t).rule_filter, Some(1));
        assert_eq!(pv(&t).filter, PlanFilter::Changes);
        let _ = render(&mut t, 120, 40);
    }

    #[test]
    fn edit_from_preview_focus() {
        let mut t = tui_rules();
        // alpha TXT www (kural 3, E1) satirina in
        let i = pv(&t)
            .visible_items()
            .iter()
            .position(|i| pv(&t).plan.items[*i].rule_index == Some(2))
            .unwrap();
        for _ in 0..i {
            key(&mut t, KeyCode::Down);
        }
        assert_eq!(pv(&t).edit_focus(), Some((2, Some(0))));
        ch(&mut t, 'e');
        assert!(t.top_id() == Some(ScreenId::Editor));
        assert!(t.app.plan.is_none(), "önizleme atılır");
        assert!(
            t.app.status.as_ref().unwrap().text.contains("Kural 3 › E1"),
            "{:?}",
            t.app.status
        );
        // Kurallar sekmesinden: yalnız kural
        let mut t = tui_rules();
        assert!(click_label(&mut t, "Kurallar 4"));
        key(&mut t, KeyCode::Down);
        assert_eq!(pv(&t).edit_focus(), Some((1, None)));
    }

    #[test]
    fn legacy_plan_rule_one() {
        // v1 plan.json: rule_index / select alanlari yok.
        let mut v = serde_json::to_value(dmarc_plan()).unwrap();
        for it in v["items"].as_array_mut().unwrap() {
            let o = it.as_object_mut().unwrap();
            o.remove("rule_index");
            o.remove("select");
        }
        let p: crate::engine::Plan = serde_json::from_value(v).unwrap();
        assert!(p
            .items
            .iter()
            .all(|i| i.rule_index.is_none() && i.select.is_none()));
        let mut t = tui_with_plan(p);
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("▶ [x] + Eklenecek     alpha.com.tr     TXT _dmarc   1"),
            "{s}"
        );
        assert!(
            s.contains("Neden: Kural 1 · E1 AYARLA · seçim: \"v=DMARC1\" ile başlayan"),
            "{s}"
        );
        assert!(s.contains("Kurallar 1"), "{s}");
        assert!(click_label(&mut t, "Kurallar 1"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("1  Adsız kural        5     1      2"), "{s}");
    }

    #[test]
    fn plan_keys_toggle_and_filter() {
        let mut t = tui_with_plan(sample_plan());
        // Space: ilk satirin secimi kalkar
        ch(&mut t, ' ');
        assert_eq!(pv(&t).selected_count(), 2);
        // + / - yalniz gorunenler (kenar dugmesi kisayolu)
        ch(&mut t, '-');
        assert_eq!(pv(&t).selected_count(), 0);
        ch(&mut t, '+');
        assert_eq!(pv(&t).selected_count(), 3);
        // / arama: beta
        ch(&mut t, '/');
        for c in "beta".chars() {
            ch(&mut t, c);
        }
        assert_eq!(pv(&t).visible_items(), vec![1, 5]);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Ara: [ beta"), "{s}");
        assert!(s.contains("Arama: 'beta' — 2/3 gösteriliyor"), "{s}");
        key(&mut t, KeyCode::Enter); // aramadan listeye
        ch(&mut t, '-');
        assert_eq!(pv(&t).selected_count(), 1, "gizli alfa secili kalir");
        // Esc once aramayi temizler, ekran yerinde
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Preview));
        assert!(pv(&t).search.is_empty());
        // sekme: → Cakisma/Hata ; secilemeyen satirda Space uyari
        key(&mut t, KeyCode::Right);
        assert_eq!(pv(&t).filter, PlanFilter::Problems);
        ch(&mut t, ' ');
        assert!(t
            .app
            .status
            .as_ref()
            .unwrap()
            .text
            .starts_with("Bu satır uygulanamaz"));
        // Problems sekmesinde + / - dugmesi yok, secim degismez
        let before = pv(&t).selected_count();
        ch(&mut t, '+');
        assert_eq!(pv(&t).selected_count(), before);
        // Enter: ayrinti (P2)
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.top_id(), Some(ScreenId::Detail));
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Preview));
        // Esc: onizleme atilir, geri
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        assert!(t.app.plan.is_none());
    }

    #[test]
    fn apply_requires_selection() {
        let mut t = tui_with_plan(sample_plan());
        ch(&mut t, '-');
        let b = render(&mut t, 80, 24);
        assert!(row(&b, 22).contains("‹Uygula… (A)›"), "{}", row(&b, 22));
        ch(&mut t, 'a');
        assert_eq!(t.top_id(), Some(ScreenId::Preview));
        assert!(t
            .app
            .status
            .as_ref()
            .unwrap()
            .text
            .contains("en az bir satır seçin"));
        ch(&mut t, '+');
        ch(&mut t, 'a');
        assert_eq!(t.top_id(), Some(ScreenId::ConfirmApply));
    }

    #[test]
    fn mouse_rows_checks_and_detail() {
        let mut t = tui_with_plan(dmarc_plan());
        // kutuya tik: secim kalkar
        let b = render(&mut t, 80, 24);
        let (x, y) = find(&b, "[x] + Eklenecek").unwrap();
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), x + 1, y);
        assert_eq!(pv(&t).selected_count(), 2);
        // beta satirina tik: imlec; ikinci tik: P2
        let (_, y) = find(&b, "beta.com         TXT").unwrap();
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), 30, y);
        assert_eq!(pv(&t).cursor, 1);
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), 30, y);
        assert_eq!(t.top_id(), Some(ScreenId::Detail));
        key(&mut t, KeyCode::Esc);
        // uyari dugmesi: etiket kayipli satira gider
        assert!(click_label(&mut t, "1 uyarı"));
        assert_eq!(pv(&t).current_item(), Some(4));
        // Ara dugmesi (ust kenar) arama alanini acar
        assert!(click_label(&mut t, "[ Ara… (/) ]"));
        assert!(t.stack.last().unwrap().focus_in_text());
        key(&mut t, KeyCode::Esc);
        // JSON dugmesi W-DOSYA acar
        assert!(click_label(&mut t, "[ JSON… (J) ]"));
        assert_eq!(t.modal_id(), Some("file"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("plan-dmarc-standart-"), "{s}");
    }

    #[test]
    fn empty_states_no_match_and_no_change() {
        // Kosulu saglayan yok: maıl.example.net yazim hatasi
        let mut p = dmarc_plan();
        for z in &mut p.zones {
            z.matched = false;
            for d in &mut z.details {
                *d = d.replace("EVET", "HAYIR");
            }
        }
        p.items.clear();
        let mut t = tui_with_plan(p);
        t.app.job.as_mut().unwrap().job.rules[0].conditions[0]
            .content
            .value = "maıl.example.net".into();
        inv(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            row(&b, 2).contains("7 alan adı tarandı ama hiçbiri koşulu sağlamadı."),
            "{s}"
        );
        assert!(s.contains("┏▶ Koşulu sağlayan alan adı yok"), "{s}");
        assert!(
            s.contains("En yakın gerçek MX: mail.example.net  (5 alan adında)"),
            "{s}"
        );
        assert!(
            s.contains("[ Koşulu \"mail.example.net\" olarak düzelt ]"),
            "{s}"
        );
        assert!(s.contains("şu an: ornek"), "{s}");
        assert!(row(&b, 22).contains("[ Alan adlarım ]"), "{s}");
        // Alan adlari sekmesi dugmesi: tum alan adlari gorunur
        assert!(click_label(&mut t, "[ Alan adları sekmesi ]"));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("┏▶ Alan adları") && s.contains("akdeniz.org"),
            "{s}"
        );
        // Degisiklik yok: hepsi zaten dogru
        let mut p = dmarc_plan();
        p.items.retain(|i| i.kind == ItemKind::NoChange);
        let mut t = tui_with_plan(p);
        inv(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(s.contains("Değişiklik gerekmiyor"), "{s}");
        assert!(
            s.contains("[ Ana menü ]") && s.contains("‹Uygula… (A)›"),
            "{s}"
        );
        assert!(s.contains("┏▶ Tümü"), "{s}");
        // Onizleme yok
        let mut t = test_tui();
        push(&mut t, Target::Preview);
        inv(&mut t);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Gösterilecek bir önizleme yok"), "{s}");
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
    }

    #[test]
    fn multi_rule_no_match_lists_rules() {
        let mut p = rules_plan();
        p.items.clear();
        for z in &mut p.zones {
            z.matched = false;
        }
        let mut t = test_tui();
        t.app.job = Some(LoadedJob {
            job: rules_job(),
            path: None,
            dirty: false,
        });
        t.app.plan = Some(PlanView::new(p, None));
        push(&mut t, Target::Preview);
        inv(&mut t);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("┏▶ Hiçbir kural uymadı"), "{s}");
        assert!(s.contains("Kural 1 'A taşıma': HER ALAN ADINDA"), "{s}");
        let _ = render(&mut t, 120, 40);
    }

    #[test]
    fn edit_and_refresh_buttons() {
        let mut t = tui_with_plan(dmarc_plan());
        ch(&mut t, 'e');
        assert!(t.top_id() == Some(ScreenId::Editor));
        assert!(t.app.plan.is_none(), "onizleme atilir");
        // Onizlemeyi yenile: token yokken baslamaz, mesaj yazilir; ekran yerinde
        let mut t = tui_with_plan(dmarc_plan());
        key(&mut t, KeyCode::Right);
        ch(&mut t, 'y');
        assert_eq!(t.top_id(), Some(ScreenId::Preview));
        assert!(t.app.status.as_ref().unwrap().is_error());
    }

    #[test]
    fn replan_from_result_returns_to_scan() {
        // U2 "Tekrar önizle": tarama başlamış, plan atılmış → P1 tepeye gelince P0'a geçer.
        let mut t = test_tui();
        t.app.scan = Some(crate::tui::app::ScanState::default());
        push(&mut t, Target::Preview);
        assert_eq!(t.top_id(), Some(ScreenId::Scan));
        assert_eq!(t.stack.len(), 2);
    }

    #[test]
    fn every_tab_80x24_and_120x40_invariants() {
        for mk in [tui_rules as fn() -> Tui, || tui_with_plan(dmarc_plan())] {
            let mut t = mk();
            let n = pv(&t).tabs().len();
            for _ in 0..n {
                inv(&mut t);
                for (w, h) in [(80, 24), (120, 40), (100, 30)] {
                    let b = render(&mut t, w, h);
                    let s = text(&b);
                    assert_eq!(s.matches('┏').count(), 1, "{w}x{h}: {s}");
                    // icerik satir butcesi: son 3 satir mesaj/dugme/ipucu
                    assert!(row(&b, h - 2).contains('['), "{w}x{h} dugme cubugu: {s}");
                }
                key(&mut t, KeyCode::Right);
            }
        }
    }

    #[test]
    fn fit_two_wraps_long_summary() {
        let [a, b] = fit_two(&"x ".repeat(50), "son");
        assert!(a.chars().count() <= 77);
        assert!(b.starts_with("  ") && b.ends_with("son"), "{b}");
        let [a, b] = fit_two("kısa", "");
        assert_eq!((a.as_str(), b.as_str()), ("kısa", ""));
    }
}
