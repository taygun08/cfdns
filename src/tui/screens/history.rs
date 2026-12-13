//! G1 — Geçmiş ve geri alma (sekmeler: İşlemler / Tüm değişiklik günlüğü)
//! (v2 §4.13: sekme satırı, `Table` + kaydırma çubuğu, ayrıntı paneli; işlem ayrıntısında
//! "Kurallar" satırı ve başarı göstergesi, günlükte kalemin kuralı).
//!
//! v1 davranışı (§3.D G1):
//! - "İşlemler": `journal::list_runs` (yeni → eski). Durum `✓ ✗ ⚠ ↺`, yarım kalan `yarım kaldı`,
//!   geri alma işlemi `(geri alma)`, geri alınmış işlem panelde `Bu işlem … geri alındı.`
//! - "Tüm değişiklik günlüğü" (CLI `log -n`): `journal::tail_changes(root, n)`, n=50,
//!   `[ 50 daha ]`; niyet + sonuç tek satır (`merge_intent_outcome`).
//! - `[ Ayrıntı (D) ]` / `[ İşleme git (D) ]` → G2, `[ Geri al… (R) ]` → G3, `[ Yenile (Y) ]`.
//! - Boş geçmişte `[ Yeni iş: kural yaz ]` → iş düzenleyici (Boş kural).

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use ratatui::layout::{Constraint, Rect};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::journal::{self, RunSummary};
use crate::tui::action::{Action, EditorStart, ModalKind, Nav, Prefill, StartPoint, Target};
use crate::tui::app::App;
use crate::tui::hit::{ButtonId, HitMap, HitTarget, ListId};
use crate::tui::modals::theme_of;
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::text::journal_text::{
    content_line, entry_record, has_rollback_candidates, merge_intent_outcome, merged_message_tr,
    outcome_glyph, outcome_tr, rollback_source_line, rolled_back_map, rules_done_line,
    run_job_label, run_result_short_c, run_sentence_c, run_state_c, run_state_glyph,
    split_cancelled, tilde, MergedChange, Outcome, RunRules, RunState,
};
use crate::tui::text::{first_line, fmt_datetime_tr, fmt_time_tr, kind_glyph, truncate, wrap_text};
use crate::tui::theme::Theme;
use crate::tui::widgets::button_bar::render_inline;
use crate::tui::widgets::check_list::{ListCursor, ListEvent};
use crate::tui::widgets::table::{self, Column, TableSpec};
use crate::tui::widgets::{empty, gauge, panel, scrollbar, tabs};

const TABS: ListId = ListId("hist.tabs");
const RUNS: ListId = ListId("hist.runs");
const LOG: ListId = ListId("hist.log");
const NEW: ButtonId = ButtonId("hist.new");
/// Günlük sekmesinde ilk ve her `[ 50 daha ]`'da yüklenen kayıt sayısı.
pub const LOG_STEP: usize = 50;

/// G1. `select_run`: seçili gelecek işlem; `log_tab`: "Tüm değişiklik günlüğü" sekmesi açık.
pub fn new(select_run: Option<String>, log_tab: bool) -> Box<dyn Screen> {
    Box::new(History::new(select_run, log_tab))
}

pub struct History {
    /// 0 = İşlemler, 1 = Tüm değişiklik günlüğü.
    tab: usize,
    select_run: Option<String>,
    runs: Result<Vec<RunSummary>, String>,
    rolled: HashMap<String, DateTime<Utc>>,
    /// Durdurulan işlemler: işlem no → başlatılmayan kalem sayısı (özetteki `failed`'den
    /// çıkarıldı; "başarısız" değil "uygulanmadı" gösterilir).
    stopped: HashMap<String, usize>,
    run_cur: ListCursor,
    log_n: usize,
    /// Okunan ham kayıt sayısı (`[ 50 daha ]` gerekli mi?).
    log_raw: usize,
    log: Result<Vec<MergedChange>, String>,
    log_cur: ListCursor,
    /// Boş durumda satır içi `[ Yeni iş: kural yaz ]` odakta.
    new_focus: bool,
    loaded: bool,
    /// İşlem başına kural bilgisi (plan.json + job.toml) — gerektikçe okunur.
    rules: HashMap<String, RunRules>,
    /// İşlem başına "Kurallar" satırı (kural başına başarılı değişiklik).
    rules_line: HashMap<String, Option<String>>,
}

impl History {
    pub fn new(select_run: Option<String>, log_tab: bool) -> Self {
        History {
            tab: usize::from(log_tab),
            select_run,
            runs: Ok(vec![]),
            rolled: HashMap::new(),
            stopped: HashMap::new(),
            run_cur: ListCursor::default(),
            log_n: LOG_STEP,
            log_raw: 0,
            log: Ok(vec![]),
            log_cur: ListCursor::default(),
            new_focus: false,
            loaded: false,
            rules: HashMap::new(),
            rules_line: HashMap::new(),
        }
    }

    /// İşlemin kural bilgisi (önbellekli). Geri alma işlemlerinde boş.
    fn run_rules(&mut self, app: &App, run_id: &str) -> &RunRules {
        if !self.rules.contains_key(run_id) {
            let rb = self
                .runs_list()
                .iter()
                .any(|r| r.run_id == run_id && r.rollback_of.is_some());
            let rr = if rb {
                RunRules::default()
            } else {
                RunRules::load(&app.config.log_root(), run_id)
            };
            self.rules.insert(run_id.to_string(), rr);
        }
        &self.rules[run_id]
    }

    /// "Kurallar : 1 'A taşıma' 3 · 2 …" (önbellekli; kural bilgisi yoksa `None`).
    fn rules_line_of(&mut self, app: &App, run_id: &str) -> Option<String> {
        if let Some(v) = self.rules_line.get(run_id) {
            return v.clone();
        }
        let root = app.config.log_root();
        let merged = journal::load_run_changes_lenient(&root, run_id)
            .map(|(e, _)| merge_intent_outcome(&e))
            .unwrap_or_default();
        let line = rules_done_line(&merged, self.run_rules(app, run_id));
        self.rules_line.insert(run_id.to_string(), line.clone());
        line
    }

    pub fn tab(&self) -> usize {
        self.tab
    }

    pub fn log_n(&self) -> usize {
        self.log_n
    }

    fn runs_list(&self) -> &[RunSummary] {
        self.runs.as_deref().unwrap_or(&[])
    }

    fn log_list(&self) -> &[MergedChange] {
        self.log.as_deref().unwrap_or(&[])
    }

    /// Seçili işlem (İşlemler sekmesi).
    pub fn selected_run(&self) -> Option<&RunSummary> {
        self.runs_list().get(self.run_cur.cursor)
    }

    fn selected_log(&self) -> Option<&MergedChange> {
        self.log_list().get(self.log_cur.cursor)
    }

    /// Geçmişi (ve günlüğü) yeniden okur; seçili işlem korunur.
    pub fn reload(&mut self, app: &App) {
        let root = app.config.log_root();
        let keep = self
            .select_run
            .take()
            .or_else(|| self.selected_run().map(|r| r.run_id.clone()));
        self.runs = journal::list_runs(&root).map_err(|e| format!("{e:#}"));
        self.stopped = match &mut self.runs {
            Ok(v) => split_cancelled(&root, v),
            Err(_) => HashMap::new(),
        };
        self.rolled = rolled_back_map(self.runs_list());
        if let Some(id) = keep {
            if let Some(i) = self.runs_list().iter().position(|r| r.run_id == id) {
                self.run_cur.cursor = i;
                self.run_cur.ensure_visible();
            }
        }
        self.run_cur.clamp(self.runs_list().len());
        self.rules.clear();
        self.rules_line.clear();
        self.reload_log(app, false);
        self.loaded = true;
    }

    /// Günlük sekmesini okur. `keep_pos`: `[ 50 daha ]` sonrası imleç aynı kayıtta kalsın.
    fn reload_log(&mut self, app: &App, keep_pos: bool) {
        let root = app.config.log_root();
        let old_len = self.log_list().len();
        let first = !self.loaded;
        match journal::tail_changes(&root, self.log_n) {
            Ok(entries) => {
                self.log_raw = entries.len();
                self.log = Ok(merge_intent_outcome(&entries));
            }
            Err(e) => {
                self.log_raw = 0;
                self.log = Err(format!("{e:#}"));
            }
        }
        let len = self.log_list().len();
        if first || old_len == 0 {
            // En yeni altta: imleç son satırda başlar.
            self.log_cur.cursor = len.saturating_sub(1);
        } else if keep_pos {
            self.log_cur.cursor += len.saturating_sub(old_len);
        }
        self.log_cur.clamp(len);
        self.log_cur.ensure_visible();
    }

    fn rollback_runs(&self) -> HashSet<&str> {
        self.runs_list()
            .iter()
            .filter(|r| r.rollback_of.is_some())
            .map(|r| r.run_id.as_str())
            .collect()
    }

    fn set_tab(&mut self, t: usize) {
        self.tab = t % 2;
        self.new_focus = false;
    }

    fn is_empty_view(&self) -> bool {
        match self.tab {
            0 => self.runs_list().is_empty(),
            _ => self.log_list().is_empty(),
        }
    }

    fn open_detail(&self) -> Nav {
        let id = match self.tab {
            0 => self.selected_run().map(|r| r.run_id.clone()),
            _ => self.selected_log().map(|m| m.main().run_id.clone()),
        };
        match id {
            Some(run_id) => Nav::Push(Target::RunDetail { run_id }),
            None => Nav::Stay,
        }
    }

    fn new_job() -> Nav {
        Nav::Push(Target::Editor(EditorStart::New {
            start: StartPoint::Blank,
            prefill: Prefill::default(),
        }))
    }

    // ------------------------------------------------------------ çizim

    fn draw_tabs(&self, f: &mut Frame, area: Rect, theme: &Theme, hits: &mut HitMap) {
        let labels = vec![
            format!("İşlemler {}", self.runs_list().len()),
            "Tüm değişiklik günlüğü".to_string(),
        ];
        // Ekranda ters renkli tek öğe: odak tabloda, seçili sekme altı çizili kalın.
        tabs::render_row(
            f,
            area,
            theme,
            hits,
            0,
            &tabs::BorderTabs::new(TABS, labels, self.tab).focused(false),
        );
        if self.tab == 1 {
            let t = format!("Son {} kayıt", self.log_n);
            let w = crate::tui::widgets::width_of(&t);
            let x = (area.x + area.width).saturating_sub(w + 1);
            f.buffer_mut()
                .set_span(x, area.y, &Span::styled(t, theme.dim()), w);
        }
    }

    fn draw_empty(
        &self,
        f: &mut Frame,
        area: Rect,
        theme: &Theme,
        hits: &mut HitMap,
        text: &str,
        with_new: bool,
    ) {
        let title = if self.tab == 0 {
            "İşlemler"
        } else {
            "Günlük"
        };
        let area = panel::render(f, area, theme, hits, 0, &panel::Panel::new(title));
        let used = empty::render(f, area, theme, hits, 0, text, &[]);
        if with_new && used < area.height {
            render_inline(
                f,
                area.x + 2,
                area.y + used,
                area.width.saturating_sub(2),
                theme,
                hits,
                0,
                NEW,
                "Yeni iş: kural yaz",
                self.new_focus,
                true,
            );
        }
    }

    fn panel_lines_run(&self, app: &App, r: &RunSummary, width: usize) -> Vec<Line<'static>> {
        let theme = theme_of(app);
        let mut out: Vec<Line> = vec![];
        let st = if r.finished_at.is_none() {
            theme.warn()
        } else {
            theme.base()
        };
        let cancelled = self.stopped.get(&r.run_id).copied().unwrap_or(0);
        let mut sentence = run_sentence_c(r, self.rolled.get(&r.run_id), cancelled);
        if r.finished_at.is_none() {
            sentence = format!("{} {sentence}", theme.g.warn);
        }
        for l in wrap_text(&sentence, width) {
            out.push(Line::styled(l, st));
        }
        if let Some(src) = &r.rollback_of {
            let srcs = self.runs_list().iter().find(|x| &x.run_id == src);
            out.push(Line::raw(format!(
                "{} {}",
                theme.g.rollback,
                rollback_source_line(src, srcs)
            )));
        }
        out.push(Line::raw(format!("İşlem no : {}", r.run_id)));
        let fin = match &r.finished_at {
            Some(t) => fmt_datetime_tr(t),
            None => "— (yarım kaldı)".into(),
        };
        out.push(Line::raw(format!(
            "Başladı  : {} {} Bitti: {fin}",
            fmt_datetime_tr(&r.started_at),
            theme.g.mid
        )));
        out.push(Line::raw(format!("Hesap    : {}", r.profile)));
        let dir = app.config.log_root().join("runs").join(&r.run_id);
        out.push(Line::raw(format!(
            "Klasör   : {}",
            crate::tui::text::trunc_left(&tilde(&dir), width.saturating_sub(11))
        )));
        out
    }

    fn render_runs(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let g = theme.g;
        let body = Rect::new(
            area.x,
            area.y + 1,
            area.width,
            area.height.saturating_sub(1),
        );
        if let Err(e) = &self.runs {
            let text = format!(
                "{} Geçmiş okunamadı: {}\nKlasör: {}\nNe yapabilirsiniz: klasörün var ve okunabilir olduğunu kontrol edip [ Yenile ]'ye basın. Hiçbir şey değişmedi.",
                g.err,
                first_line(e),
                tilde(&app.config.log_root())
            );
            self.draw_empty(f, body, &theme, hits, &text, false);
            return;
        }
        if self.runs_list().is_empty() {
            self.draw_empty(
                f,
                body,
                &theme,
                hits,
                "Henüz hiçbir değişiklik uygulanmadı. Değişiklikler uygulandıkça burada görünür ve buradan geri alınabilir.",
                true,
            );
            return;
        }
        const COLS: [Column; 5] = [
            Column::new("Durum", Constraint::Length(6)),
            Column::new("Tarih", Constraint::Length(13)),
            Column::new("İş", Constraint::Length(17)),
            Column::new("Hesap", Constraint::Length(12)),
            Column::new("Sonuç", Constraint::Fill(1)),
        ];
        let mut rows: Vec<Vec<Line>> = vec![];
        let mut styles = vec![];
        for r in self.runs_list() {
            let cancelled = self.stopped.get(&r.run_id).copied().unwrap_or(0);
            let st = run_state_c(r, cancelled);
            let mut res = run_result_short_c(r, g, cancelled);
            if st == RunState::Unfinished {
                res.push_str("  yarım kaldı");
            }
            if st == RunState::Stopped {
                res.push_str("  durduruldu");
            }
            rows.push(vec![
                Line::raw(run_state_glyph(st, g)),
                Line::raw(fmt_time_tr(&r.started_at)),
                Line::raw(run_job_label(r)),
                Line::raw(r.profile.clone()),
                Line::raw(res),
            ]);
            styles.push(match st {
                RunState::Unfinished => theme.warn(),
                RunState::Failed => theme.danger(),
                _ => theme.base(),
            });
        }
        let sel = self.selected_run().cloned();
        let inner_w = area.width.saturating_sub(4) as usize;
        let mut detail: Vec<Line> = vec![];
        if let Some(r) = &sel {
            // Kural kırılımı (yalnız v2 plan/iş bilgisi olan işlemlerde).
            if let Some(rl) = self.rules_line_of(app, &r.run_id) {
                detail.push(Line::from(vec![
                    Span::styled("Kurallar : ", theme.bold()),
                    Span::raw(rl),
                ]));
            }
            let mut rest = self.panel_lines_run(app, r, inner_w);
            // Başarı göstergesi için ilk satır ayrılır.
            detail.splice(0..0, std::iter::once(Line::raw("")));
            detail.append(&mut rest);
        }
        let n = rows.len();
        // Yükseklik: tablo en az 3 satır; ayrıntı paneli kalanı.
        let min_list = (n.min(3) as u16) + 3;
        let detail_h = if detail.is_empty() {
            0
        } else {
            (detail.len() as u16 + 2).min(body.height.saturating_sub(min_list))
        };
        let la = Rect::new(
            body.x,
            body.y,
            body.width,
            (n as u16 + 3).clamp(min_list, body.height - detail_h),
        );
        let inner = panel::render(
            f,
            la,
            &theme,
            hits,
            0,
            &panel::Panel::new("İşlemler").focused(super::accounts::kit::content_focus(app)),
        );
        table::render(
            f,
            inner,
            &theme,
            hits,
            0,
            &TableSpec {
                list: RUNS,
                columns: &COLS,
                rows,
                row_style: styles,
                focused: super::accounts::kit::content_focus(app),
                scrollbar: table::ScrollbarAt::Border(la),
                ..Default::default()
            },
            &mut self.run_cur,
        );
        panel::bottom_right(
            f,
            la,
            Line::raw(scrollbar::position_text(
                n,
                self.run_cur.offset,
                self.run_cur.view_h,
            )),
        );
        if let (Some(r), true) = (&sel, detail_h >= 3) {
            let title = format!(
                "{} {} {}",
                run_job_label(r),
                g.mid,
                fmt_time_tr(&r.started_at)
            );
            let pa = Rect::new(body.x, la.y + la.height, body.width, detail_h);
            let pin = panel::render(f, pa, &theme, hits, 0, &panel::Panel::new(&title));
            super::accounts::kit::put_lines(f, pin, &detail);
            // İlk satır: başarı oranı (sayıyla).
            let cancelled = self.stopped.get(&r.run_id).copied().unwrap_or(0);
            let total = r.ok + r.failed;
            let label = if r.failed == 0 && cancelled == 0 {
                "başarılı".to_string()
            } else {
                format!("başarılı · {} başarısız", r.failed)
            };
            if pin.height > 0 {
                gauge::line(
                    f,
                    Rect::new(pin.x, pin.y, pin.width.min(60), 1),
                    &theme,
                    r.ok,
                    total.max(r.ok),
                    &label,
                );
            }
        }
    }

    fn render_log(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let g = theme.g;
        let body = Rect::new(
            area.x,
            area.y + 1,
            area.width,
            area.height.saturating_sub(1),
        );
        let log_path = journal::changes_log_path(&app.config.log_root());
        if let Err(e) = &self.log {
            let text = format!(
                "{} Değişiklik günlüğü okunamadı: {}\nDosya: {}\nNe yapabilirsiniz: dosyanın okunabilir olduğunu kontrol edip [ Yenile ]'ye basın. Hiçbir şey değişmedi.",
                g.err,
                first_line(e),
                tilde(&log_path)
            );
            self.draw_empty(f, body, &theme, hits, &text, false);
            return;
        }
        if self.log_list().is_empty() {
            self.draw_empty(
                f,
                body,
                &theme,
                hits,
                "Değişiklik günlüğü boş. Değişiklikler uygulandıkça burada kalem kalem (en yeni altta) görünür.",
                true,
            );
            return;
        }
        const COLS: [Column; 5] = [
            Column::new("Zaman", Constraint::Length(11)),
            Column::new("İş", Constraint::Length(13)),
            Column::new("Alan adı", Constraint::Length(14)),
            Column::new("İşlem", Constraint::Length(13)),
            Column::new("Sonuç", Constraint::Fill(1)),
        ];
        let rb = self.rollback_runs();
        let mut rows: Vec<Vec<Line>> = vec![];
        let mut styles = vec![];
        for m in self.log_list() {
            let e = m.main();
            let job = if rb.contains(e.run_id.as_str()) {
                "(geri alma)".to_string()
            } else {
                e.job_name.clone()
            };
            let res = match m.result() {
                Outcome::Unknown => outcome_tr(Outcome::Unknown, g),
                o => outcome_glyph(o, g).to_string(),
            };
            rows.push(vec![
                Line::raw(fmt_time_tr(&m.ts())),
                Line::raw(job),
                Line::raw(e.zone_name.clone()),
                Line::raw(format!(
                    "{} {}",
                    kind_glyph(e.kind, theme.ascii),
                    entry_record(e)
                )),
                Line::raw(res),
            ]);
            styles.push(match m.result() {
                Outcome::Failed => theme.danger(),
                Outcome::Unknown => theme.uncertain(),
                Outcome::Done => theme.base(),
            });
        }
        let n = rows.len();
        let w = area.width.saturating_sub(4) as usize;
        let mut lines: Vec<String> = vec![];
        let mut title = String::new();
        if let Some(m) = self.selected_log().cloned() {
            let e = m.main();
            let before = m
                .before()
                .map(|b| content_line(&b.record_type, &b.content))
                .unwrap_or_else(|| "(yoktu, yeni eklendi)".into());
            let after = match (m.result(), e.kind) {
                (Outcome::Done, crate::engine::ItemKind::Delete) => "(kayıt silindi)".into(),
                (Outcome::Failed, _) => "(değişmedi — başarısız)".into(),
                (Outcome::Unknown, _) => "bilinmiyor (işlem yarıda kesildi)".into(),
                (_, _) => m
                    .after()
                    .map(|a| content_line(&a.record_type, &a.content))
                    .or_else(|| {
                        m.requested()
                            .map(|r| content_line(&r.record_type, &r.content))
                    })
                    .unwrap_or_else(|| "—".into()),
            };
            lines.push(format!("ÖNCE : {before}"));
            lines.push(format!("SONRA: {after}"));
            lines.push(format!("Sonuç: {}", merged_message_tr(&m)));
            if let Some(why) = self.run_rules(app, &e.run_id).why(e) {
                lines.push(format!("Kural: {why}"));
            }
            lines.push(format!("Dosya: {}", tilde(&log_path)));
            title = format!("{} {} {}", e.zone_name, g.mid, entry_record(e));
        }
        let min_list = (n.min(3) as u16) + 3;
        let detail_h = if lines.is_empty() {
            0
        } else {
            (lines.len() as u16 + 2).min(body.height.saturating_sub(min_list))
        };
        let la = Rect::new(
            body.x,
            body.y,
            body.width,
            (n as u16 + 3).clamp(min_list, body.height - detail_h),
        );
        let inner = panel::render(
            f,
            la,
            &theme,
            hits,
            0,
            &panel::Panel::new("Günlük").focused(super::accounts::kit::content_focus(app)),
        );
        table::render(
            f,
            inner,
            &theme,
            hits,
            0,
            &TableSpec {
                list: LOG,
                columns: &COLS,
                rows,
                row_style: styles,
                focused: super::accounts::kit::content_focus(app),
                scrollbar: table::ScrollbarAt::Border(la),
                ..Default::default()
            },
            &mut self.log_cur,
        );
        panel::bottom_right(
            f,
            la,
            Line::raw(scrollbar::position_text(
                n,
                self.log_cur.offset,
                self.log_cur.view_h,
            )),
        );
        if detail_h >= 3 {
            let pa = Rect::new(body.x, la.y + la.height, body.width, detail_h);
            let pin = panel::render(f, pa, &theme, hits, 0, &panel::Panel::new(&title));
            let ls: Vec<Line> = lines.iter().map(|l| Line::raw(truncate(l, w))).collect();
            super::accounts::kit::put_lines(f, pin, &ls);
        }
    }
}

impl Screen for History {
    fn id(&self) -> ScreenId {
        ScreenId::History
    }

    fn step(&self, _app: &App) -> StepLine {
        if self.tab == 0 {
            StepLine::from_menu("Geçmiş ve geri alma", Safety::NoChange)
        } else {
            StepLine::from_menu("Tüm değişiklik günlüğü", Safety::NoChange).with_crumb(
                "Geçmiş",
                Target::History {
                    select_run: None,
                    log_tab: false,
                },
            )
        }
    }

    fn info(&self, _app: &App) -> [String; 2] {
        match (self.tab, self.is_empty_view()) {
            (0, false) => [
                "Bu programla yapılan her işlem (en yeni üstte). Geri alma önce önizler.".into(),
                "→ Şimdi: bir işlem seçin; [ Ayrıntı ] ne değiştiğini, [ Geri al… ] tersini."
                    .into(),
            ],
            (0, true) => [
                "Bu programla yapılan her işlem burada listelenir; buradan geri alınabilir.".into(),
                "→ Şimdi: henüz işlem yok. [ Yeni iş: kural yaz ] ile başlayın.".into(),
            ],
            (_, false) => [
                "Tüm işlemlerdeki değişiklikler, kalem başına tek satır (en yeni altta).".into(),
                "→ Şimdi: tekerlek ya da ↑↓ ile kaydırın; [ 50 daha ] eski kayıtları yükler."
                    .into(),
            ],
            (_, true) => [
                "Tüm işlemlerdeki değişiklikler, kalem başına tek satır (en yeni altta).".into(),
                "→ Şimdi: günlük boş. ←→ ile İşlemler sekmesine dönebilirsiniz.".into(),
            ],
        }
    }

    fn buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        if self.tab == 0 {
            let sel = self.selected_run();
            let can_rb = sel.is_some_and(has_rollback_candidates);
            vec![
                ButtonSpec::new("hist.detail", "Ayrıntı")
                    .key('D')
                    .primary()
                    .enabled_if(sel.is_some(), "Önce bir işlem seçin (liste boş)."),
                ButtonSpec::new("hist.rollback", "Geri al…")
                    .key('R')
                    .enabled_if(
                        can_rb,
                        if sel.is_none() {
                            "Önce bir işlem seçin (liste boş)."
                        } else {
                            "Bu işlemde başarılı değişiklik yok; geri alınacak bir şey yok."
                        },
                    ),
                ButtonSpec::new("hist.refresh", "Yenile").key('Y'),
                ButtonSpec::new("hist.back", "Geri"),
            ]
        } else {
            vec![
                ButtonSpec::new("hist.goto", "İşleme git")
                    .key('D')
                    .primary()
                    .enabled_if(
                        self.selected_log().is_some(),
                        "Önce bir kayıt seçin (günlük boş).",
                    ),
                ButtonSpec::new("hist.more", "50 daha").enabled_if(
                    self.log_raw >= self.log_n && self.log.is_ok(),
                    "Daha eski kayıt yok; günlüğün tamamı gösteriliyor.",
                ),
                ButtonSpec::new("hist.refresh", "Yenile").key('Y'),
                ButtonSpec::new("hist.back", "Geri"),
            ]
        }
    }

    fn idle_message(&self, _app: &App) -> Option<String> {
        Some(if self.tab == 0 {
            "Geri alma önce bir önizleme gösterir; onaylamadan hiçbir şey değişmez.".into()
        } else {
            "Bu liste changes.log dosyasının okunur halidir; hiçbir şey değişmez.".into()
        })
    }

    fn key_hint(&self, _app: &App) -> Option<String> {
        Some(if self.tab == 0 {
            " ↑↓ hareket · Enter ayrıntı · ←→ sekme · Tab sonraki · Esc geri · F1 yardım".into()
        } else {
            " ↑↓ hareket · Enter işleme git · ←→ sekme · Esc geri · F1 yardım".into()
        })
    }

    fn on_show(&mut self, app: &mut App) -> Nav {
        self.reload(app);
        Nav::Stay
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        if !self.loaded {
            self.reload(app);
        }
        if area.height < 3 {
            return;
        }
        let theme = theme_of(app);
        self.draw_tabs(f, Rect::new(area.x, area.y, area.width, 1), &theme, hits);
        if self.tab == 0 {
            self.render_runs(f, area, app, hits);
        } else {
            self.render_log(f, area, app, hits);
        }
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        match act {
            Action::Left | Action::Right => {
                let fwd = matches!(act, Action::Right);
                self.set_tab(tabs::step(self.tab, 2, fwd));
                return Nav::Stay;
            }
            Action::Click {
                target: HitTarget::Tab { group, index },
                ..
            } if *group == TABS => {
                self.set_tab(*index);
                return Nav::Stay;
            }
            Action::Press(ButtonId("hist.detail")) | Action::Press(ButtonId("hist.goto")) => {
                return self.open_detail();
            }
            Action::Press(ButtonId("hist.rollback")) => {
                return match self.selected_run() {
                    Some(r) => Nav::Modal(ModalKind::RollbackStart {
                        run_id: r.run_id.clone(),
                    }),
                    None => Nav::Stay,
                };
            }
            Action::Press(ButtonId("hist.refresh")) => {
                self.reload(app);
                app.set_info("Geçmiş yeniden okundu.");
                return Nav::Stay;
            }
            Action::Press(ButtonId("hist.more")) => {
                self.log_n += LOG_STEP;
                self.reload_log(app, true);
                app.set_info(format!("Son {} kayıt gösteriliyor.", self.log_n));
                return Nav::Stay;
            }
            Action::Press(ButtonId("hist.back")) => return Nav::Pop,
            Action::Press(b) if *b == NEW => return Self::new_job(),
            Action::FocusEnter { .. } => {
                if !self.is_empty_view() {
                    self.new_focus = false;
                    return Nav::Stay;
                }
                let has_new = match self.tab {
                    0 => self.runs.is_ok(),
                    _ => self.log.is_ok(),
                };
                self.new_focus = has_new;
                return if has_new { Nav::Stay } else { Nav::Ignored };
            }
            Action::FocusNext | Action::FocusPrev => {
                self.new_focus = false;
                return Nav::Ignored;
            }
            Action::Activate if self.new_focus => return Self::new_job(),
            Action::Input(_) | Action::Tick | Action::ModalAnswer { .. } => return Nav::Stay,
            _ => {}
        }
        // Liste
        let (list, len) = match self.tab {
            0 => (RUNS, self.runs_list().len()),
            _ => (LOG, self.log_list().len()),
        };
        let cur = if self.tab == 0 {
            &mut self.run_cur
        } else {
            &mut self.log_cur
        };
        match cur.handle(act, list, len) {
            ListEvent::Activate(_) => self.open_detail(),
            ListEvent::None => match act {
                Action::Toggle => Nav::Stay,
                _ => Nav::Ignored,
            },
            _ => Nav::Stay,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::engine::ItemKind;
    use crate::journal::{ChangeEntry, Phase};
    use crate::tui::shell::Tui;
    use crate::tui::testkit::{self, assert_invariants, ch, click_label, key, push, render, text};
    use crate::tui::text::journal_text::tests::{entry, summary};
    use crossterm::event::KeyCode;
    use std::path::Path;

    /// Geçmiş klasörüne işlem yazar (summary.json + changes.jsonl + global changes.jsonl).
    pub fn write_run(root: &Path, s: &RunSummary, entries: &[ChangeEntry]) {
        let dir = root.join("runs").join(&s.run_id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("summary.json"),
            serde_json::to_vec_pretty(s).unwrap(),
        )
        .unwrap();
        let lines: String = entries
            .iter()
            .map(|e| serde_json::to_string(e).unwrap() + "\n")
            .collect();
        std::fs::write(dir.join("changes.jsonl"), &lines).unwrap();
        use std::io::Write;
        let mut g = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(root.join("changes.jsonl"))
            .unwrap();
        g.write_all(lines.as_bytes()).unwrap();
    }

    /// 4 işlemli örnek geçmiş: başarılı (geri alınmış), geri alma, yarım, hatalı.
    pub fn sample_history(root: &Path) {
        use chrono::TimeZone;
        let t = |h, m| Utc.with_ymd_and_hms(2026, 12, 10, h, m, 0).unwrap();
        let u = ItemKind::Update;
        let mut half = summary("20261210T091200Z-spf-guncelle", "spf-guncelle", false, 5, 1);
        half.started_at = t(9, 12);
        half.profile = "musteri-x".into();
        write_run(
            root,
            &half,
            &[
                entry(&half.run_id, "a.com", u, Phase::Intent, "niyet: x"),
                entry(&half.run_id, "a.com", u, Phase::Done, "uygulandi: x"),
                entry(&half.run_id, "b.com", u, Phase::Intent, "niyet: x"),
            ],
        );
        let mut ok = summary("20261210T143000Z-mx-dmarc", "mx-dmarc", true, 3, 0);
        ok.started_at = t(14, 30);
        write_run(
            root,
            &ok,
            &[
                entry(
                    &ok.run_id,
                    "alpha.com.tr",
                    ItemKind::Create,
                    Phase::Intent,
                    "niyet: x",
                ),
                entry(
                    &ok.run_id,
                    "alpha.com.tr",
                    ItemKind::Create,
                    Phase::Done,
                    "uygulandi: x",
                ),
                entry(&ok.run_id, "zeta.com", u, Phase::Intent, "niyet: x"),
                entry(&ok.run_id, "zeta.com", u, Phase::Done, "uygulandi: x"),
            ],
        );
        let mut rb = summary("20261210T143600Z-mx-dmarc", "mx-dmarc", true, 3, 0);
        rb.started_at = t(14, 36);
        rb.rollback_of = Some(ok.run_id.clone());
        write_run(root, &rb, &[]);
        let mut bad = summary(
            "20261210T143800Z-dmarc-standart",
            "dmarc-standart",
            true,
            3,
            1,
        );
        bad.started_at = t(14, 38);
        write_run(root, &bad, &[]);
    }

    #[test]
    fn stopped_run_is_not_shown_as_failed() {
        // 2 uygulandı, 1 gerçekten başarısız, 3 başlatılmadı (durduruldu): özet failed=4.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let u = ItemKind::Update;
        let s = summary("20261210T150000Z-yeni-is", "yeni-is", true, 2, 4);
        write_run(
            root,
            &s,
            &[
                entry(&s.run_id, "a.com", u, Phase::Intent, "niyet: x"),
                entry(&s.run_id, "a.com", u, Phase::Done, "uygulandi: x"),
                entry(&s.run_id, "b.com", u, Phase::Intent, "niyet: x"),
                entry(&s.run_id, "b.com", u, Phase::Done, "uygulandi: x"),
                entry(&s.run_id, "c.com", u, Phase::Intent, "niyet: x"),
                entry(&s.run_id, "c.com", u, Phase::Failed, "HTTP 500"),
            ],
        );
        let mut t = tui_with_logs(root);
        push(
            &mut t,
            Target::History {
                select_run: None,
                log_tab: false,
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("✓2 ✗1 ■3  durduruldu"), "{s}");
        assert!(s.contains("işlem durduruldu, 3 değişiklik"), "{s}");
        assert!(!s.contains("4 başarısız"), "{s}");
    }

    /// `click_label` gibi, ama metnin EN ALTTAKİ geçişine tıklar (açıklama satırındaki
    /// `[ … ]` atıfları yerine gerçek düğmeye).
    pub fn click_last(t: &mut Tui, label: &str) -> bool {
        use crossterm::event::{MouseButton, MouseEventKind};
        let b = render(t, 80, 24);
        let mut at = None;
        for y in 0..b.area.height {
            let r = testkit::row(&b, y);
            if let Some(i) = r.find(label) {
                at = Some((r[..i].chars().count() as u16, y));
            }
        }
        let Some((x, y)) = at else { return false };
        let x = x + label.chars().count() as u16 / 2;
        testkit::mouse(t, MouseEventKind::Down(MouseButton::Left), x, y);
        testkit::mouse(t, MouseEventKind::Up(MouseButton::Left), x, y);
        true
    }

    pub fn tui_with_logs(dir: &Path) -> Tui {
        let mut t = testkit::test_tui();
        t.app.config.log_dir = Some(dir.to_path_buf());
        t
    }

    #[test]
    fn other_screens_render_runs() {
        // Eski ui.rs `other_screens_render` (runs kısmı): işlem listesi 80x24'te çizilir.
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = tui_with_logs(dir.path());
        push(
            &mut t,
            Target::History {
                select_run: None,
                log_tab: false,
            },
        );
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            s.contains("Ana menü › Geçmiş ve geri alma · Bu ekranda hiçbir şey değişmez"),
            "{s}"
        );
        assert!(s.contains("İşlemler 4 │ Tüm değişiklik günlüğü"), "{s}");
        assert!(s.contains("Durum  Tarih"), "{s}");
        assert!(s.contains("dmarc-standart"), "{s}");
        assert!(s.contains("(geri alma)"), "{s}");
        assert!(s.contains("yarım kaldı"), "{s}");
        assert!(s.contains("musteri-x"), "{s}");
        assert!(s.contains("✓3 ✗1"), "{s}");
        // en yeni üstte ve seçili: hatalı işlem paneli
        assert!(
            s.contains("3 değişiklik uygulandı, 1 başarısız. Henüz geri alınmadı."),
            "{s}"
        );
        assert!(
            s.contains("İşlem no : 20261210T143800Z-dmarc-standart"),
            "{s}"
        );
        assert!(
            s.contains("[ Ayrıntı (D) ]") && s.contains("[ Geri al… (R) ]"),
            "{s}"
        );
        assert_invariants(&mut t);
    }

    #[test]
    fn runs_tab_rolled_back_rollback_and_unfinished_panels() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = tui_with_logs(dir.path());
        push(
            &mut t,
            Target::History {
                select_run: Some("20261210T143000Z-mx-dmarc".into()),
                log_tab: false,
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Bu işlem 10.12 14:36'da geri alındı.") || s.contains("geri alındı."),
            "{s}"
        );
        // yukarı: geri alma işlemi
        key(&mut t, KeyCode::Up);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("mx-dmarc işleminin geri alınması"), "{s}");
        // en alta: yarım işlem
        key(&mut t, KeyCode::End);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("YARIM kaldı"), "{s}");
        assert!(s.contains("Bitti: — (yarım kaldı)"), "{s}");
        assert_invariants(&mut t);
    }

    #[test]
    fn runs_tab_buttons_open_detail_and_rollback() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = tui_with_logs(dir.path());
        push(
            &mut t,
            Target::History {
                select_run: None,
                log_tab: false,
            },
        );
        ch(&mut t, 'd');
        assert_eq!(t.top_id(), Some(ScreenId::RunDetail));
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::History));
        ch(&mut t, 'r');
        assert_eq!(t.modal_id(), Some("rollback_start"));
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.modal_id(), None);
        // Enter = ayrıntı; fareyle satıra ikinci tık = ayrıntı
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.top_id(), Some(ScreenId::RunDetail));
        key(&mut t, KeyCode::Esc);
        assert!(click_label(&mut t, "[ Geri al… (R) ]"));
        assert_eq!(t.modal_id(), Some("rollback_start"));
        key(&mut t, KeyCode::Esc);
        assert!(click_label(&mut t, "[ Ayrıntı (D) ]"));
        assert_eq!(t.top_id(), Some(ScreenId::RunDetail));
    }

    #[test]
    fn rollback_disabled_when_nothing_succeeded() {
        let dir = tempfile::tempdir().unwrap();
        write_run(
            dir.path(),
            &summary("20261210T100000Z-x", "x", true, 0, 2),
            &[],
        );
        let mut t = tui_with_logs(dir.path());
        push(
            &mut t,
            Target::History {
                select_run: None,
                log_tab: false,
            },
        );
        ch(&mut t, 'r');
        assert_eq!(t.modal_id(), None);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("geri alınacak bir şey yok"), "{s}");
    }

    #[test]
    fn empty_history_offers_new_job() {
        let dir = tempfile::tempdir().unwrap();
        let mut t = tui_with_logs(dir.path());
        push(
            &mut t,
            Target::History {
                select_run: None,
                log_tab: false,
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Henüz hiçbir değişiklik uygulanmadı."), "{s}");
        assert!(s.contains("[ Yeni iş: kural yaz ]"), "{s}");
        assert_invariants(&mut t);
        // Ayrıntı devre dışı: kısayol neden yazar, ekran değişmez
        ch(&mut t, 'd');
        assert_eq!(t.top_id(), Some(ScreenId::History));
        // Enter: odaktaki satır içi düğme → iş düzenleyici (E1)
        key(&mut t, KeyCode::Enter);
        assert!(t.top_id() == Some(ScreenId::Editor));
        // fareyle de
        let mut t = tui_with_logs(dir.path());
        push(
            &mut t,
            Target::History {
                select_run: None,
                log_tab: false,
            },
        );
        assert!(click_last(&mut t, "[ Yeni iş: kural yaz ]"));
        assert!(t.top_id() == Some(ScreenId::Editor));
    }

    #[test]
    fn unreadable_history_shows_error() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("dosya");
        std::fs::write(&file, "x").unwrap();
        // log kökü bir dosya: runs/ okunamaz
        let mut t = tui_with_logs(&file);
        push(
            &mut t,
            Target::History {
                select_run: None,
                log_tab: false,
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("✗ Geçmiş okunamadı:"), "{s}");
        assert!(s.contains("Klasör:"), "{s}");
        assert!(s.contains("Hiçbir şey değişmedi."), "{s}");
        assert_invariants(&mut t);
    }

    #[test]
    fn log_tab_merges_and_loads_more() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = tui_with_logs(dir.path());
        push(
            &mut t,
            Target::History {
                select_run: None,
                log_tab: true,
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Ana menü › Geçmiş › Tüm değişiklik günlüğü"),
            "{s}"
        );
        assert!(s.contains("┏▶ Günlük"), "{s}");
        assert!(s.contains("Son 50 kayıt"), "{s}");
        assert!(s.contains("Zaman       İş"), "{s}");
        // niyet+sonuç birleşir: 7 ham kayıt -> 4 satır; sonuçsuz niyet "?"
        assert!(s.contains("? sonucu bilinmiyor"), "{s}");
        assert_eq!(s.matches("niyet").count(), 0);
        assert!(s.contains("ÖNCE :") && s.contains("SONRA:"), "{s}");
        assert!(s.contains("changes.log"), "{s}");
        assert!(s.contains("‹50 daha›"), "{s}");
        assert_invariants(&mut t);
        // ←→ sekme
        key(&mut t, KeyCode::Left);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("İşlemler 4 │ Tüm değişiklik günlüğü"), "{s}");
        key(&mut t, KeyCode::Right);
        // İşleme git
        ch(&mut t, 'd');
        assert_eq!(t.top_id(), Some(ScreenId::RunDetail));
    }

    #[test]
    fn log_tab_fifty_more() {
        let dir = tempfile::tempdir().unwrap();
        let s = summary("20261210T100000Z-big", "big", true, 60, 0);
        let entries: Vec<ChangeEntry> = (0..60)
            .map(|i| {
                entry(
                    &s.run_id,
                    &format!("z{i}.com"),
                    ItemKind::Update,
                    Phase::Done,
                    "uygulandi",
                )
            })
            .collect();
        write_run(dir.path(), &s, &entries);
        let mut t = tui_with_logs(dir.path());
        push(
            &mut t,
            Target::History {
                select_run: None,
                log_tab: true,
            },
        );
        let b = render(&mut t, 80, 24);
        assert!(text(&b).contains("[ 50 daha ]"));
        assert!(text(&b).contains("İşlemler 1"));
        assert!(click_last(&mut t, "[ 50 daha ]"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Son 100 kayıt"), "{s}");
        assert!(s.contains("‹50 daha›"), "{s}");
        // imleç en yeni kayıtta kaldı (z59)
        assert!(s.contains("z59.com · TXT _dmarc"), "{s}");
        assert_invariants(&mut t);
    }

    #[test]
    fn help_opens_with_this_screen_page_and_every_page_renders() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = tui_with_logs(dir.path());
        push(
            &mut t,
            Target::History {
                select_run: None,
                log_tab: false,
            },
        );
        key(&mut t, KeyCode::F(1));
        assert_eq!(t.top_id(), Some(ScreenId::Help));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("▶ Bu ekran"), "{s}");
        assert!(s.contains("Bu ekran: Geçmiş ve geri alma"), "{s}");
        assert!(s.contains("Bu programla yapılan her işlem"), "{s}");
        assert_invariants(&mut t);
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::History));
        // Y1: her ekranın sayfası 80x24'te panik olmadan çizilir; sekmeler gezilebilir.
        for id in ScreenId::ALL {
            let mut t = testkit::test_tui();
            push(&mut t, Target::Help { for_screen: id });
            let s = text(&render(&mut t, 80, 24));
            let title = crate::tui::text::help_texts::page(id).title;
            let head: String = title.chars().take(30).collect();
            assert!(s.contains(&head), "{id:?}\n{s}");
            for _ in 0..10 {
                key(&mut t, KeyCode::Right);
                let _ = render(&mut t, 80, 24);
            }
        }
    }

    /// v2: işlem ayrıntısında "Kurallar" satırı (plan.json + job.toml) ve başarı göstergesi;
    /// günlük sekmesinde kalemin kuralı; 80x24 ve 120x40.
    #[test]
    fn g1_rules_line_and_snapshots() {
        use crate::tui::text::journal_text::tests::{plan_item, plan_of};
        let dir = tempfile::tempdir().unwrap();
        let u = ItemKind::Update;
        let s = summary("20261211T180705Z-ip-ve-spf", "ip-ve-spf", true, 3, 0);
        write_run(
            dir.path(),
            &s,
            &[
                entry(&s.run_id, "alpha.com.tr", u, Phase::Done, "uygulandi"),
                entry(&s.run_id, "ornek.com.tr", u, Phase::Done, "uygulandi"),
                entry(&s.run_id, "beta.com", u, Phase::Done, "uygulandi"),
            ],
        );
        let rd = dir.path().join("runs").join(&s.run_id);
        let plan = plan_of(vec![
            plan_item("alpha.com.tr", u, Some(0), 0),
            plan_item("ornek.com.tr", u, Some(1), 0),
            plan_item("beta.com", u, Some(0), 0),
        ]);
        std::fs::write(rd.join("plan.json"), serde_json::to_vec(&plan).unwrap()).unwrap();
        std::fs::write(
            rd.join("job.toml"),
            "name = \"ip-ve-spf\"\naccount = \"ornek\"\n[zones]\ninclude = [\"*\"]\n\
             [[rules]]\nname = \"A taşıma\"\n[[rules.actions]]\nkind = \"replace\"\ntype = \"TXT\"\n\
             select = { mode = \"any\" }\ncontent = \"x\"\n[[rules]]\nname = \"SPF\"\n",
        )
        .unwrap();
        let mut t = tui_with_logs(dir.path());
        push(
            &mut t,
            Target::History {
                select_run: None,
                log_tab: false,
            },
        );
        let b = render(&mut t, 80, 24);
        let txt = text(&b);
        assert!(txt.contains("┏▶ İşlemler"), "{txt}");
        assert!(txt.contains("3 / 3 başarılı ━"), "{txt}");
        assert!(
            txt.contains("Kurallar : 1 'A taşıma' 2 · 2 'SPF' 1"),
            "{txt}"
        );
        assert!(txt.contains("1-1 / 1"), "{txt}");
        assert_invariants(&mut t);
        let big = text(&render(&mut t, 120, 40));
        assert!(big.contains("Kurallar : 1 'A taşıma' 2"), "{big}");
        // Günlük sekmesi: seçili kalemin kuralı
        key(&mut t, KeyCode::Right);
        let txt = text(&render(&mut t, 80, 24));
        assert!(
            txt.contains("Kural: Kural 1 'A taşıma' · E1 DEĞİŞTİR"),
            "{txt}"
        );
        let big = text(&render(&mut t, 120, 40));
        assert!(big.contains("┏▶ Günlük"), "{big}");
        assert_invariants(&mut t);
    }
}
