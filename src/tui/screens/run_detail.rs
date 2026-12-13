//! G2 — İşlem ayrıntısı (CLI `log --run`) (v2 §4.13: kalemler `Table`'ı kurala
//! göre gruplu — kural bilgisi işlemin `plan.json`'ından (`rule_index`) ve `job.toml`'undan;
//! eski işlemde "Kural 1", `plan.json` yoksa gruplama yok ve Kural sütunu `—`).
//!
//! v1 davranışı (§3.D G2):
//! - Veri: `journal::load_run_changes_lenient` (atlanan satır varsa şerit
//!   `⚠ Günlükte n satır okunamadı, atlandı`).
//! - Niyet + sonuç tek satır (`merge_intent_outcome`; `✓` tamamlandı, `✗` başarısız, `?` sonucu
//!   bilinmiyor). `[ ] Ham günlüğü göster` işaretlenince "başlatıldı" kayıtları ayrı satır.
//! - Seçili satırın ÖNCE / İSTENEN / SONRA / Mesaj değerleri altta; Enter → tam ayrıntı penceresi;
//!   `[ Teknik (JSON) ]` ham `ChangeEntry` JSON'u; `[ Geri al… (R) ]` → G3.

use ratatui::layout::{Constraint, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::engine::ItemKind;
use crate::journal::{self, ChangeEntry, Phase, RunSummary};
use crate::tui::action::{Action, ListSpec, ModalKind, Nav, Target};
use crate::tui::app::App;
use crate::tui::hit::{ButtonId, FieldId, HitMap, HitTarget, ListId};
use crate::tui::modals::theme_of;
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::text::journal_text::{
    content_line, entry_record, entry_record_full, group_by_rule, has_rollback_candidates,
    kind_action_tr, merge_intent_outcome, merged_detail_lines, merged_message_tr, message_tr,
    outcome_glyph, phase_glyph, phase_tr, MergedChange, Outcome, RunRules,
};
use crate::tui::text::{first_line, fmt_time_tr, truncate, wrap_text};
use crate::tui::widgets::check_list::{ListCursor, ListEvent};
use crate::tui::widgets::radio::render_checkbox;
use crate::tui::widgets::table::{self, Column, TableSpec};
use crate::tui::widgets::{empty, panel, scrollbar, width_of};

const LIST: ListId = ListId("run.list");
const RAW: FieldId = FieldId("run.raw");

/// G2 — `run_id` işleminin ayrıntısı.
pub fn new(run_id: String) -> Box<dyn Screen> {
    Box::new(RunDetail::new(run_id))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    List,
    Raw,
}

/// Tablo satırı: kural başlığı (seçilemez) ya da birleştirilmiş kalem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Disp {
    /// (kural indeksi; None = planda bulunamayan kalemler, kalem sayısı)
    Head(Option<usize>, usize),
    Item(usize),
}

pub struct RunDetail {
    run_id: String,
    summary: Option<RunSummary>,
    entries: Result<Vec<ChangeEntry>, String>,
    skipped: usize,
    merged: Vec<MergedChange>,
    raw: bool,
    cur: ListCursor,
    focus: Focus,
    loaded: bool,
    /// İşlem klasöründeki iş tanımından "Bu iş ne yapar?" cümlesi (geri almada kaynağı).
    job_sentence: Option<String>,
    /// Kural bilgisi (plan.json + job.toml). Geri alma işleminde boş.
    rules: RunRules,
    /// Birleşik görünümün satırları (kurala göre gruplu ise başlıklar dahil).
    disp: Vec<Disp>,
}

impl RunDetail {
    pub fn new(run_id: String) -> Self {
        RunDetail {
            run_id,
            summary: None,
            entries: Ok(vec![]),
            skipped: 0,
            merged: vec![],
            raw: false,
            cur: ListCursor::default(),
            focus: Focus::List,
            loaded: false,
            job_sentence: None,
            rules: RunRules::default(),
            disp: vec![],
        }
    }

    /// Kural bilgisi var mı (gruplama ve Kural sütunu)?
    fn grouped(&self) -> bool {
        self.rules.plan.is_some()
    }

    fn build_disp(&mut self) {
        self.disp = if self.grouped() {
            group_by_rule(&self.merged, &self.rules)
                .into_iter()
                .flat_map(|(k, v)| {
                    std::iter::once(Disp::Head(k, v.len())).chain(v.into_iter().map(Disp::Item))
                })
                .collect()
        } else {
            (0..self.merged.len()).map(Disp::Item).collect()
        };
    }

    /// İmleçteki birleşik kalem (birleşik görünümde).
    fn cur_merged(&self) -> Option<&MergedChange> {
        match self.disp.get(self.cur.cursor)? {
            Disp::Item(i) => self.merged.get(*i),
            Disp::Head(..) => None,
        }
    }

    /// İmleç başlık satırındaysa hareket yönünde ilk kaleme geçer (yoksa ters yönde).
    fn skip_heads(&mut self, down: bool) {
        if self.raw {
            return;
        }
        let n = self.disp.len();
        let is_item = |i: usize| matches!(self.disp.get(i), Some(Disp::Item(_)));
        if n == 0 || is_item(self.cur.cursor) {
            return;
        }
        let c = self.cur.cursor;
        let fwd = (c + 1..n).find(|&i| is_item(i));
        let back = (0..c).rev().find(|&i| is_item(i));
        let pick = if down { fwd.or(back) } else { back.or(fwd) };
        if let Some(i) = pick {
            self.cur.cursor = i;
            self.cur.ensure_visible();
        }
    }

    fn load(&mut self, app: &App) {
        let root = app.config.log_root();
        self.summary = journal::load_run_summary(&root, &self.run_id).ok();
        // Bir kaydın NEDEN değiştiği: işin tanımı (koşul + değişiklik) işlem klasöründe saklı.
        self.job_sentence = journal::run_dir(&root, &self.run_id)
            .ok()
            .and_then(|d| std::fs::read_to_string(d.join("job.toml")).ok())
            .and_then(|t| toml::from_str::<crate::job::Job>(&t).ok())
            .filter(|_| {
                self.summary
                    .as_ref()
                    .is_none_or(|s| s.rollback_of.is_none())
            })
            .map(|j| crate::tui::text::job_text::job_sentence_tr(&j));
        // Kural bilgisi: geri alma işleminde kalemler kurala bağlı değildir.
        self.rules = if self
            .summary
            .as_ref()
            .is_some_and(|s| s.rollback_of.is_some())
        {
            RunRules::default()
        } else {
            RunRules::load(&root, &self.run_id)
        };
        match journal::load_run_changes_lenient(&root, &self.run_id) {
            Ok((entries, bad)) => {
                self.skipped = bad.len();
                self.merged = merge_intent_outcome(&entries);
                self.entries = Ok(entries);
            }
            Err(e) => {
                self.skipped = 0;
                self.merged.clear();
                self.entries = Err(format!("{e:#}"));
            }
        }
        self.build_disp();
        self.cur.clamp(self.len());
        self.skip_heads(true);
        self.loaded = true;
    }

    fn raw_entries(&self) -> &[ChangeEntry] {
        self.entries.as_deref().unwrap_or(&[])
    }

    fn len(&self) -> usize {
        if self.raw {
            self.raw_entries().len()
        } else {
            self.disp.len()
        }
    }

    fn title(&self) -> String {
        match &self.summary {
            Some(s) => {
                let job = if s.rollback_of.is_some() {
                    "(geri alma)"
                } else {
                    s.job_name.as_str()
                };
                format!("{job} ({})", fmt_time_tr(&s.started_at))
            }
            None => self.run_id.clone(),
        }
    }

    /// Seçili satırın ayrıntı penceresi satırları.
    fn detail_lines(&self, app: &App) -> Vec<String> {
        let g = theme_of(app).g;
        let lines = if self.raw {
            match self.raw_entries().get(self.cur.cursor) {
                Some(e) => merged_detail_lines(
                    &MergedChange {
                        intent: (e.phase == Phase::Intent).then(|| e.clone()),
                        outcome: (e.phase != Phase::Intent).then(|| e.clone()),
                    },
                    g,
                ),
                None => vec![],
            }
        } else {
            match self.cur_merged() {
                Some(m) => merged_detail_lines(m, g),
                None => vec![],
            }
        };
        let mut lines = lines;
        if let Some(why) = self.cur_entry().and_then(|e| self.rules.why(e)) {
            lines.push(format!("Kural: {why}"));
        }
        if let Some(js) = &self.job_sentence {
            lines.push(String::new());
            lines.push(format!("Bu iş ne yapar (neden seçildi): {js}"));
        }
        lines
            .iter()
            .flat_map(|l| {
                if l.is_empty() {
                    vec![String::new()]
                } else {
                    wrap_text(l, 70)
                }
            })
            .collect()
    }

    fn json_lines(&self) -> Vec<String> {
        let raws: Vec<&ChangeEntry> = if self.raw {
            self.raw_entries()
                .get(self.cur.cursor)
                .into_iter()
                .collect()
        } else {
            self.cur_merged().map(|m| m.raw()).unwrap_or_default()
        };
        let mut out = vec![];
        for e in raws {
            // Girintiler korunur: pencere uzun satırları girintiyle sarar.
            let s = serde_json::to_string_pretty(e).unwrap_or_else(|e| e.to_string());
            out.extend(s.lines().map(str::to_string));
        }
        out
    }

    fn can_rollback(&self) -> Result<(), &'static str> {
        if self.entries.is_err() {
            return Err("Bu işlemin günlüğü okunamadı; geri alınamaz.");
        }
        match &self.summary {
            Some(s) if !has_rollback_candidates(s) => {
                Err("Bu işlemde başarılı değişiklik yok; geri alınacak bir şey yok.")
            }
            None if self.merged.is_empty() => Err("Bu işlemde kayıtlı değişiklik yok."),
            _ => Ok(()),
        }
    }

    /// İmleçteki günlük kaydı (ham ya da birleşik).
    fn cur_entry(&self) -> Option<&ChangeEntry> {
        if self.raw {
            self.raw_entries().get(self.cur.cursor)
        } else {
            self.cur_merged().map(|m| m.main())
        }
    }

    /// Kural sütunu: `1`, `2` … (plan yoksa `—`, planda bulunamayan kalem `?`).
    fn rule_cell(&self, e: &ChangeEntry) -> String {
        if !self.grouped() {
            return "—".into();
        }
        match self.rules.rule_of(e) {
            Some(i) => (i + 1).to_string(),
            None => "?".into(),
        }
    }

    /// Tablo satırları (hücreler + stil). Başlık satırları boş hücrelidir; metinleri tablo
    /// çizildikten sonra satırın tamamına yazılır.
    fn rows(&self, app: &App) -> (Vec<Vec<Line<'static>>>, Vec<Style>) {
        let theme = theme_of(app);
        let g = theme.g;
        let time = |t: &chrono::DateTime<chrono::Utc>| {
            t.with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        };
        let mut rows = vec![];
        let mut styles = vec![];
        if self.raw {
            for e in self.raw_entries() {
                rows.push(vec![
                    Line::raw(format!("{} {}", phase_glyph(e.phase, g), phase_tr(e.phase))),
                    Line::raw(time(&e.ts)),
                    Line::raw(e.zone_name.clone()),
                    Line::raw(kind_action_tr(e.kind)),
                    Line::raw(entry_record(e)),
                    Line::raw(self.rule_cell(e)),
                ]);
                styles.push(match e.phase {
                    Phase::Failed => theme.danger(),
                    Phase::Intent => theme.dim(),
                    Phase::Done => theme.base(),
                });
            }
        } else {
            for d in &self.disp {
                match d {
                    Disp::Head(..) => {
                        rows.push(vec![]);
                        styles.push(theme.bold());
                    }
                    Disp::Item(i) => {
                        let m = &self.merged[*i];
                        let e = m.main();
                        rows.push(vec![
                            Line::raw(outcome_glyph(m.result(), g)),
                            Line::raw(time(&m.ts())),
                            Line::raw(e.zone_name.clone()),
                            Line::raw(kind_action_tr(e.kind)),
                            Line::raw(entry_record(e)),
                            Line::raw(self.rule_cell(e)),
                        ]);
                        styles.push(match m.result() {
                            Outcome::Failed => theme.danger(),
                            Outcome::Unknown => theme.uncertain(),
                            Outcome::Done if e.kind == ItemKind::Delete => theme.danger(),
                            Outcome::Done => theme.base(),
                        });
                    }
                }
            }
        }
        (rows, styles)
    }

    /// Başlık satırının metni: `── Kural 1 'A taşıma' (3) ──`.
    fn head_text(&self, k: Option<usize>, n: usize) -> String {
        let l = match k {
            Some(i) => self.rules.label(i),
            None => "Planda bulunamayan kalemler".into(),
        };
        format!("── {l} ({n}) ")
    }

    /// Panel satırları (ÖNCE / İSTENEN / SONRA / Mesaj).
    fn panel(&self) -> Option<(String, Vec<String>)> {
        let m = if self.raw {
            let e = self.raw_entries().get(self.cur.cursor)?;
            MergedChange {
                intent: (e.phase == Phase::Intent).then(|| e.clone()),
                outcome: (e.phase != Phase::Intent).then(|| e.clone()),
            }
        } else {
            self.cur_merged()?.clone()
        };
        let e = m.main();
        let title = format!("{} · {}", e.zone_name, entry_record_full(e));
        let before = m
            .before()
            .map(|b| content_line(&b.record_type, &b.content))
            .unwrap_or_else(|| "(yoktu, yeni eklenecekti)".into());
        let req = if e.kind == ItemKind::Delete {
            "(kayıt silinecekti)".to_string()
        } else {
            m.requested()
                .map(|r| content_line(&r.record_type, &r.content))
                .unwrap_or_else(|| "—".into())
        };
        let after = match (m.result(), m.after()) {
            (Outcome::Done, Some(a)) => {
                format!(
                    "{}  (Cloudflare yanıtı)",
                    content_line(&a.record_type, &a.content)
                )
            }
            (Outcome::Done, None) if e.kind == ItemKind::Delete => "(kayıt silindi)".into(),
            (Outcome::Done, None) => "—".into(),
            (Outcome::Failed, _) => "(değişmedi — başarısız)".into(),
            (Outcome::Unknown, _) if self.raw && e.phase == Phase::Intent => {
                "(bu satır niyet kaydıdır; sonucu ayrı satırda)".into()
            }
            (Outcome::Unknown, _) => "bilinmiyor (işlem yarıda kesildi)".into(),
        };
        let msg = if self.raw {
            message_tr(e)
        } else {
            merged_message_tr(&m)
        };
        let mut lines = vec![
            format!("ÖNCE   : {before}"),
            format!("İSTENEN: {req}"),
            format!("SONRA  : {after}"),
            format!("Mesaj  : {msg}"),
        ];
        if let Some(why) = self.rules.why(e) {
            lines.push(format!("Kural  : {why}"));
        }
        // Önizlemedeki etiket kaybı uyarısı geçmişte de görünür (geri almada değil).
        let is_rb = self
            .summary
            .as_ref()
            .is_some_and(|s| s.rollback_of.is_some());
        if let (Some(b), Some(r), false) = (m.before(), m.requested(), is_rb) {
            let lp =
                crate::tui::text::plan_text::lost_parts(&b.record_type, &b.content, &r.content);
            if lp.has_loss() {
                lines.push(format!(
                    "⚠ Eski kayıttaki {} yeni kayıtta yok.",
                    lp.removed.join(", ")
                ));
            }
        }
        Some((title, lines))
    }
}

impl Screen for RunDetail {
    fn id(&self) -> ScreenId {
        ScreenId::RunDetail
    }

    fn step(&self, _app: &App) -> StepLine {
        StepLine::new(self.title(), Safety::NoChange).with_crumb(
            "Geçmiş",
            Target::History {
                select_run: Some(self.run_id.clone()),
                log_tab: false,
            },
        )
    }

    fn info(&self, _app: &App) -> [String; 2] {
        if self.entries.is_err() {
            return [
                "Bu işlemin günlük dosyası okunamadı.".into(),
                "→ Şimdi: [ Geri ] ile geçmiş listesine dönün; hiçbir şey değişmedi.".into(),
            ];
        }
        if self.merged.is_empty() {
            return [
                "Bu işlemde yapılan her değişiklik ve sonucu burada görünür.".into(),
                "→ Şimdi: bu işlemde kayıtlı değişiklik yok; [ Geri ] ile dönün.".into(),
            ];
        }
        [
            if self.grouped() {
                "Bu işlemde yapılan her değişiklik ve sonucu, kurala göre gruplu.".into()
            } else {
                "Bu işlemde yapılan her değişiklik ve sonucu. Seçili satırın değerleri altta."
                    .into()
            },
            "→ Şimdi: inceleyin; hepsini geri almak için [ Geri al… ].".into(),
        ]
    }

    fn warnings(&self, _app: &App) -> Vec<String> {
        if self.skipped > 0 {
            vec![format!(
                "Günlükte {} satır okunamadı, atlandı",
                self.skipped
            )]
        } else {
            vec![]
        }
    }

    fn buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        let rb = self.can_rollback();
        vec![
            ButtonSpec::new("run.rollback", "Geri al…")
                .key('R')
                .primary()
                .enabled_if(rb.is_ok(), rb.err().unwrap_or_default()),
            ButtonSpec::new("run.json", "Teknik (JSON)")
                .enabled_if(self.len() > 0, "Önce bir satır seçin (liste boş)."),
            ButtonSpec::new("run.back", "Geri"),
        ]
    }

    fn idle_message(&self, _app: &App) -> Option<String> {
        Some(
            if self.grouped()
                || self
                    .summary
                    .as_ref()
                    .is_some_and(|s| s.rollback_of.is_some())
            {
                "Enter ya da satıra ikinci tık: tam ayrıntı. Bu ekranda hiçbir şey değişmez.".into()
            } else {
                "Kural bilgisi yok (işlemin plan.json'ı okunamadı); Kural sütunu —.".into()
            },
        )
    }

    fn key_hint(&self, _app: &App) -> Option<String> {
        Some(" ↑↓ hareket · Space işaretle · Enter tam ayrıntı · Esc geri · F1 yardım".into())
    }

    fn on_show(&mut self, app: &mut App) -> Nav {
        self.load(app);
        Nav::Stay
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        if !self.loaded {
            self.load(app);
        }
        let theme = theme_of(app);
        let g = theme.g;
        if let Err(e) = &self.entries {
            let text = format!(
                "{} Bu işlemin günlüğü okunamadı: {}\nİşlem no: {}\nHiçbir şey değişmedi. Klasör silinmiş ya da taşınmış olabilir; [ Geri ] ile listeye dönün.",
                g.err,
                first_line(e),
                self.run_id
            );
            empty::render(f, area, &theme, hits, 0, &text, &[]);
            return;
        }
        if self.merged.is_empty() {
            empty::render(
                f,
                area,
                &theme,
                hits,
                0,
                "Bu işlemde kaydedilmiş değişiklik yok. İşlem hiçbir kayda dokunmadan bitmiş ya da hemen durdurulmuş olabilir.",
                &[],
            );
            return;
        }
        // Kural bilgisi yoksa üstte: bu iş ne yapar (kayıtların neden seçildiği), en çok 2 satır.
        let mut area = area;
        if let (Some(js), false) = (&self.job_sentence, self.grouped()) {
            let w = area.width.saturating_sub(4) as usize;
            let mut ls = wrap_text(&format!("Bu iş: {js}"), w);
            if ls.len() > 2 {
                ls.truncate(2);
                if let Some(l) = ls.last_mut() {
                    *l = truncate(&format!("{l} …"), w);
                }
            }
            if area.height > 10 + ls.len() as u16 {
                for (i, l) in ls.iter().enumerate() {
                    f.buffer_mut().set_line(
                        area.x + 2,
                        area.y + i as u16,
                        &Line::styled(l.clone(), theme.dim()),
                        area.width.saturating_sub(2),
                    );
                }
                let n = ls.len() as u16;
                area = Rect::new(area.x, area.y + n, area.width, area.height - n);
            }
        }
        if area.height < 6 {
            return;
        }
        let detail = self.panel();
        let detail_h = detail
            .as_ref()
            .map_or(0, |(_, l)| l.len() as u16 + 2)
            .min(area.height.saturating_sub(5));
        // Liste paneli içeriğe göre (başlık + satırlar + kenarlar), ayrıntı paneli hemen altında.
        let want = self.len() as u16 + 3;
        let la = Rect::new(
            area.x,
            area.y,
            area.width,
            want.clamp(6, area.height - detail_h),
        );
        let list_focus =
            crate::tui::screens::accounts::kit::content_focus(app) && self.focus == Focus::List;
        let n_items = if self.raw {
            self.raw_entries().len()
        } else {
            self.merged.len()
        };
        let title = format!("Kalemler {n_items}");
        let inner = panel::render(
            f,
            la,
            &theme,
            hits,
            0,
            &panel::Panel::new(&title).focused(list_focus),
        );
        // Üst kenarın sağında: [ ] Ham günlüğü göster
        let label = "Ham günlüğü göster (\"başlatıldı\" kayıtları ayrı satır)";
        let cw = width_of(label) + 4;
        let tw = width_of(&panel::title_text(&theme, Default::default(), &title)) + 3;
        if la.width > cw + tw + 3 {
            let x = la.x + la.width - cw - 2;
            f.buffer_mut().set_span(x - 1, la.y, &Span::raw(" "), 1);
            render_checkbox(
                f,
                Rect::new(x, la.y, cw, 1),
                &theme,
                hits,
                0,
                RAW,
                label,
                self.raw,
                crate::tui::screens::accounts::kit::content_focus(app) && self.focus == Focus::Raw,
                true,
            );
            f.buffer_mut().set_span(x + cw, la.y, &Span::raw(" "), 1);
        }
        let head_title = if self.raw { "Aşama" } else { "Sonuç" };
        let cols = [
            Column::new(
                head_title,
                Constraint::Length(if self.raw { 13 } else { 6 }),
            ),
            Column::new("Saat", Constraint::Length(9)),
            Column::new("Alan adı", Constraint::Length(15)),
            Column::new("İşlem", Constraint::Length(14)),
            Column::new("Kayıt", Constraint::Fill(1)),
            Column::new("Kural", Constraint::Length(5)),
        ];
        let (rows, styles) = self.rows(app);
        let total = rows.len();
        table::render(
            f,
            inner,
            &theme,
            hits,
            0,
            &TableSpec {
                list: LIST,
                columns: &cols,
                rows,
                row_style: styles,
                focused: list_focus,
                scrollbar: table::ScrollbarAt::Border(la),
                ..Default::default()
            },
            &mut self.cur,
        );
        // Kural başlık satırları: satırın tamamına (sütun sınırı olmadan) yazılır.
        if !self.raw {
            for (vis, i) in (self.cur.offset..total).take(self.cur.view_h).enumerate() {
                if let Some(Disp::Head(k, n)) = self.disp.get(i).copied() {
                    let y = inner.y + 1 + vis as u16;
                    let x = inner.x + 2;
                    let w = inner.width.saturating_sub(2);
                    let mut t = self.head_text(k, n);
                    let fill = (w as usize).saturating_sub(t.chars().count());
                    t.push_str(&"─".repeat(fill));
                    let t = if theme.ascii {
                        t.replace('─', "-")
                    } else {
                        t
                    };
                    f.buffer_mut().set_line(
                        x,
                        y,
                        &Line::styled(t, theme.tok(crate::tui::theme::Tok::Muted)),
                        w,
                    );
                }
            }
        }
        panel::bottom_right(
            f,
            la,
            Line::raw(scrollbar::position_text(
                total,
                self.cur.offset,
                self.cur.view_h,
            )),
        );
        if let Some((title, lines)) = detail {
            if detail_h >= 3 {
                let pa = Rect::new(area.x, la.y + la.height, area.width, detail_h);
                let pin = panel::render(f, pa, &theme, hits, 0, &panel::Panel::new(&title));
                for (i, l) in lines.iter().enumerate().take(pin.height as usize) {
                    f.buffer_mut().set_line(
                        pin.x,
                        pin.y + i as u16,
                        &Line::raw(truncate(l, pin.width as usize)),
                        pin.width,
                    );
                }
            }
        }
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        match act {
            Action::Press(ButtonId("run.rollback")) => {
                return Nav::Modal(ModalKind::RollbackStart {
                    run_id: self.run_id.clone(),
                })
            }
            Action::Press(ButtonId("run.json")) => {
                return Nav::Modal(ModalKind::List(ListSpec {
                    title: "Teknik ayrıntı (JSON) — günlükteki ham kayıt".into(),
                    items: self.json_lines(),
                }))
            }
            Action::Press(ButtonId("run.back")) => return Nav::Pop,
            Action::Click {
                target: HitTarget::Toggle(id),
                ..
            } if *id == RAW => {
                self.focus = Focus::Raw;
                self.toggle_raw();
                return Nav::Stay;
            }
            Action::FocusEnter { from_end } => {
                if self.len() == 0 {
                    return Nav::Ignored;
                }
                self.focus = if *from_end { Focus::Raw } else { Focus::List };
                return Nav::Stay;
            }
            Action::FocusNext => {
                if self.focus == Focus::List && self.len() > 0 {
                    self.focus = Focus::Raw;
                    return Nav::Stay;
                }
                self.focus = Focus::List;
                return Nav::Ignored;
            }
            Action::FocusPrev => {
                if self.focus == Focus::Raw {
                    self.focus = Focus::List;
                    return Nav::Stay;
                }
                return Nav::Ignored;
            }
            Action::Input(_) | Action::Tick | Action::ModalAnswer { .. } => return Nav::Stay,
            _ => {}
        }
        if self.focus == Focus::Raw {
            match act {
                Action::Toggle | Action::Activate => {
                    self.toggle_raw();
                    return Nav::Stay;
                }
                Action::Up => {
                    self.focus = Focus::List;
                    return Nav::Stay;
                }
                _ => {}
            }
        }
        let len = self.len();
        let down = !matches!(
            act,
            Action::Up | Action::PageUp | Action::Home | Action::Scroll { lines: ..=-1, .. }
        );
        let ev = self.cur.handle(act, LIST, len);
        if !matches!(ev, ListEvent::Scrolled) {
            self.skip_heads(down);
        }
        match ev {
            ListEvent::Activate(_) => {
                self.focus = Focus::List;
                Nav::Modal(ModalKind::List(ListSpec {
                    title: "Değişikliğin tam ayrıntısı".into(),
                    items: self.detail_lines(app),
                }))
            }
            ListEvent::Moved | ListEvent::Scrolled => {
                if !matches!(act, Action::Scroll { .. }) {
                    self.focus = Focus::List;
                }
                Nav::Stay
            }
            ListEvent::Toggle(_) => {
                // Space listede: ham günlük kutusunu değiştirir (tek işaretlenebilir öğe).
                self.toggle_raw();
                Nav::Stay
            }
            ListEvent::None => Nav::Ignored,
        }
    }
}

impl RunDetail {
    fn toggle_raw(&mut self) {
        // Seçili kaydı koru: ham ↔ birleşik geçişte aynı alan adına yakın kal.
        let zone = self.cur_entry().map(|e| e.zone_name.clone());
        self.raw = !self.raw;
        let pos = zone.and_then(|z| {
            if self.raw {
                self.raw_entries().iter().position(|e| e.zone_name == z)
            } else {
                self.disp.iter().position(|d| match d {
                    Disp::Item(i) => self.merged[*i].main().zone_name == z,
                    Disp::Head(..) => false,
                })
            }
        });
        self.cur.cursor = pos.unwrap_or(0);
        self.cur.clamp(self.len());
        self.skip_heads(true);
        self.cur.ensure_visible();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::screens::history::tests::{sample_history, tui_with_logs, write_run};
    use crate::tui::testkit::{assert_invariants, ch, click_label, key, push, render, text};
    use crate::tui::text::journal_text::tests::{entry, summary};
    use crossterm::event::KeyCode;

    const OK_RUN: &str = "20261210T143000Z-mx-dmarc";
    const HALF_RUN: &str = "20261210T091200Z-spf-guncelle";

    fn open(dir: &std::path::Path, run: &str) -> crate::tui::shell::Tui {
        let mut t = tui_with_logs(dir);
        push(&mut t, Target::RunDetail { run_id: run.into() });
        t
    }

    #[test]
    fn run_detail_renders_merged_rows_and_panel() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = open(dir.path(), OK_RUN);
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Geçmiş › mx-dmarc (10.12 14:30)") || s.contains("Geçmiş › mx-dmarc ("),
            "{s}"
        );
        assert!(s.contains("Bu ekranda hiçbir şey değişmez"), "{s}");
        assert!(s.contains("Sonuç  Saat"), "{s}");
        assert!(s.contains("+ Ekleme") && s.contains("~ Güncelleme"), "{s}");
        // niyet + sonuç tek satır: 4 ham kayıt -> 2 satır ("başlatıldı" satırı yok)
        assert_eq!(s.matches("+ Ekleme").count(), 1, "{s}");
        assert!(!s.contains("… başlatıldı"), "{s}");
        assert!(s.contains("[ ] Ham günlüğü göster"), "{s}");
        assert!(
            s.contains("ÖNCE   :") && s.contains("İSTENEN:") && s.contains("SONRA  :"),
            "{s}"
        );
        assert!(s.contains("Mesaj  : uygulandı"), "{s}");
        assert!(
            s.contains("[ Geri al… (R) ]") && s.contains("[ Teknik (JSON) ]"),
            "{s}"
        );
        assert_invariants(&mut t);
    }

    #[test]
    fn raw_toggle_shows_intent_rows() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = open(dir.path(), OK_RUN);
        assert!(click_label(&mut t, "[ ] Ham günlüğü göster"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("[x] Ham günlüğü göster"), "{s}");
        assert!(s.contains("… başlatıldı"), "{s}");
        assert!(s.contains("✓ tamamlandı"), "{s}");
        assert!(s.contains("Aşama"), "{s}");
        assert_invariants(&mut t);
        // Space ile geri
        key(&mut t, KeyCode::Char(' '));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("[ ] Ham günlüğü göster"), "{s}");
    }

    #[test]
    fn unfinished_run_shows_unknown_outcome() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = open(dir.path(), HALF_RUN);
        key(&mut t, KeyCode::End);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("?      "), "{s}");
        assert!(s.contains("bilinmiyor (işlem yarıda kesildi)"), "{s}");
        assert!(s.contains("sonucu bilinmiyor"), "{s}");
    }

    #[test]
    fn enter_and_json_open_windows_r_opens_rollback() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = open(dir.path(), OK_RUN);
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.modal_id(), Some("list"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Değişikliğin tam ayrıntısı"), "{s}");
        assert!(s.contains("İSTENEN"), "{s}");
        key(&mut t, KeyCode::Esc);
        assert!(click_label(&mut t, "[ Teknik (JSON) ]"));
        assert_eq!(t.modal_id(), Some("list"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("\"run_id\""), "{s}");
        key(&mut t, KeyCode::Esc);
        ch(&mut t, 'r');
        assert_eq!(t.modal_id(), Some("rollback_start"));
    }

    #[test]
    fn lenient_skipped_lines_strip_and_unreadable_run() {
        let dir = tempfile::tempdir().unwrap();
        let s = summary("20261210T100000Z-x", "x", true, 1, 0);
        write_run(
            dir.path(),
            &s,
            &[entry(
                &s.run_id,
                "a.com",
                ItemKind::Update,
                Phase::Done,
                "uygulandi",
            )],
        );
        let p = dir
            .path()
            .join("runs")
            .join(&s.run_id)
            .join("changes.jsonl");
        let mut body = std::fs::read_to_string(&p).unwrap();
        body.push_str("{bozuk\n{yarim\n");
        std::fs::write(&p, body).unwrap();
        let mut t = open(dir.path(), &s.run_id);
        let txt = text(&render(&mut t, 80, 24));
        assert!(
            txt.contains("⚠ Günlükte 2 satır okunamadı, atlandı"),
            "{txt}"
        );
        assert_invariants(&mut t);

        let mut t = open(dir.path(), "yok-boyle-bir-islem");
        let txt = text(&render(&mut t, 80, 24));
        assert!(txt.contains("✗ Bu işlemin günlüğü okunamadı:"), "{txt}");
        assert!(txt.contains("‹Geri al… (R)›"), "{txt}");
        assert_invariants(&mut t);
    }

    #[test]
    fn empty_run_shows_empty_state() {
        let dir = tempfile::tempdir().unwrap();
        let s = summary("20261210T100000Z-bos", "bos", true, 0, 0);
        write_run(dir.path(), &s, &[]);
        let mut t = open(dir.path(), &s.run_id);
        let txt = text(&render(&mut t, 80, 24));
        assert!(
            txt.contains("Bu işlemde kaydedilmiş değişiklik yok."),
            "{txt}"
        );
        assert_invariants(&mut t);
    }

    /// v2 plan.json (rule_index) + job.toml → kalemler kurala göre gruplu, Kural sütunu ve
    /// "Kural : …" satırı; eski plan (rule_index yok) → hepsi "Kural 1"; 80x24 + 120x40.
    #[test]
    fn run_detail_groups_by_rule() {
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
            r#"
name = "ip-ve-spf"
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
name = "A'ya göre SPF"
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "@"
content = "y"
"#,
        )
        .unwrap();
        let mut t = open(dir.path(), &s.run_id);
        let b = render(&mut t, 80, 24);
        let txt = text(&b);
        assert!(txt.contains("┏▶ Kalemler 3"), "{txt}");
        assert!(txt.contains("[ ] Ham günlüğü göster"), "{txt}");
        assert!(txt.contains("── Kural 1 'A taşıma' (2) ──"), "{txt}");
        assert!(txt.contains("── Kural 2 'A'ya göre SPF' (1) ──"), "{txt}");
        assert!(txt.contains("Kural"), "{txt}");
        // Kural 1'in kalemleri birlikte, Kural 2 sonra (günlük sırası alpha, ornek, beta)
        let a = txt.find("alpha.com.tr").unwrap();
        let bpos = txt.find("beta.com").unwrap();
        let o = txt.find("ornek.com.tr").unwrap();
        assert!(a < bpos && bpos < o, "{txt}");
        // İmleç başlıkta durmaz: ilk kalemde; panelde kural + eylem
        assert!(
            txt.contains("Kural  : Kural 1 'A taşıma' · E1 DEĞİŞTİR"),
            "{txt}"
        );
        key(&mut t, KeyCode::Down);
        key(&mut t, KeyCode::Down);
        let txt = text(&render(&mut t, 80, 24));
        assert!(
            txt.contains("Kural  : Kural 2 'A'ya göre SPF' · E1 AYARLA"),
            "{txt}"
        );
        key(&mut t, KeyCode::Up);
        key(&mut t, KeyCode::Home);
        let txt = text(&render(&mut t, 80, 24));
        assert!(txt.contains("Kural  : Kural 1 'A taşıma'"), "{txt}");
        assert_invariants(&mut t);
        let big = text(&render(&mut t, 120, 40));
        assert!(big.contains("── Kural 2 'A'ya göre SPF' (1) ──"), "{big}");
        // Eski plan: rule_index yok → hepsi Kural 1; job.toml yok → adsız
        std::fs::remove_file(rd.join("job.toml")).unwrap();
        let mut old: serde_json::Value = serde_json::to_value(&plan).unwrap();
        for it in old["items"].as_array_mut().unwrap() {
            it.as_object_mut().unwrap().remove("rule_index");
        }
        std::fs::write(rd.join("plan.json"), serde_json::to_vec(&old).unwrap()).unwrap();
        let mut t = open(dir.path(), &s.run_id);
        let txt = text(&render(&mut t, 80, 24));
        assert!(txt.contains("── Kural 1 (3) ──"), "{txt}");
        assert!(!txt.contains("Kural 2"), "{txt}");
        // plan.json yok → gruplama yok, Kural sütunu —
        std::fs::remove_file(rd.join("plan.json")).unwrap();
        let mut t = open(dir.path(), &s.run_id);
        let txt = text(&render(&mut t, 80, 24));
        assert!(!txt.contains("── Kural"), "{txt}");
        assert!(txt.contains("—"), "{txt}");
        assert!(txt.contains("Kural bilgisi yok"), "{txt}");
    }
}
