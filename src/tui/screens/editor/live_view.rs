//! Canlı deneme görünümleri: "Canlı" sekmesi, Wide'da alttaki panel ve tek satırlık özet.
//! Her yerde `önbellek n dk önce` ve "Kesin sonuç [ Önizle ]'de" yazar (dürüstlük, §3.9).

use ratatui::layout::{Constraint, Rect};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::live::Outcome;
use super::state::Focus;
use super::{CacheStep, Editor, E_READ, E_STOP, LIVE, LIVE_VIEW};
use crate::engine::ItemKind;
use crate::tui::app::App;
use crate::tui::hit::{HitMap, HitTarget};
use crate::tui::theme::{Theme, Tok};
use crate::tui::widgets::gauge;
use crate::tui::widgets::panel::{self, Panel};
use crate::tui::widgets::table::{self, Column, TableSpec};
use crate::tui::widgets::tabs::{self, BorderTabs};
use crate::tui::widgets::width_of;

impl Editor {
    /// Canlı tablonun "Not" sütunu: Türkçe kalem notu (etiket kaybı, çakışma nedeni …); yoksa
    /// kaynağı: `Kural 1 'A taşıma' · E1` ve "her kayıt için" eyleminde `her kayıt: <ad>`.
    pub fn live_note(&self, it: &crate::engine::PlanItem) -> String {
        let tr = crate::tui::text::plan_text::item_note_tr(it, false);
        if !tr.is_empty() || it.kind == ItemKind::Error {
            return if tr.is_empty() { it.note.clone() } else { tr };
        }
        let ri = crate::tui::rules_view::item_rule(it);
        let Some(rule) = self.draft.rules.get(ri) else {
            return String::new();
        };
        let mut s = match rule.name.trim() {
            "" => format!("Kural {}", ri + 1),
            n => format!("Kural {} '{n}'", ri + 1),
        };
        if let Some(ai) = it.action_index {
            s.push_str(&format!(" · E{}", ai + 1));
            if rule.acts.get(ai).is_some_and(|a| a.for_each.is_some()) {
                let name = match (&it.after, &it.before) {
                    (Some(a), _) => Some(a.name.as_str()),
                    (None, Some(b)) => Some(b.name.as_str()),
                    _ => None,
                };
                if let Some(n) = name {
                    let sub = crate::tui::text::short_name(n, &it.zone_name);
                    s.push_str(&format!(" · her kayıt: {sub}"));
                }
            }
        }
        s
    }

    pub(super) fn reading(&self) -> bool {
        !matches!(self.cache_step, CacheStep::Idle)
    }

    /// Tek satırlık özet (Narrow/Medium): `Canlı · ornek.com.tr: ✓ EVET · ~ 1 güncellenecek · …`.
    pub(super) fn render_live_line(
        &mut self,
        f: &mut Frame,
        area: Rect,
        app: &App,
        t: &Theme,
        hits: &mut HitMap,
    ) {
        if area.height == 0 {
            return;
        }
        if self.reading() {
            let (done, total) = app.query_progress.unwrap_or((0, 0));
            let label = "Kayıtlar okunuyor";
            let lw = width_of(label) + 1;
            f.buffer_mut()
                .set_span(area.x + 1, area.y, &Span::raw(label), lw);
            let stop = "[ Durdur ]";
            let sw = width_of(stop);
            let gw = area.width.saturating_sub(lw + sw + 4);
            gauge::line(
                f,
                Rect::new(area.x + 1 + lw, area.y, gw, 1),
                t,
                done,
                total.max(done),
                "",
            );
            let sx = area.x + area.width - sw - 1;
            f.buffer_mut().set_span(sx, area.y, &Span::raw(stop), sw);
            hits.add(Rect::new(sx, area.y, sw, 1), 0, HitTarget::Inline(E_STOP));
            return;
        }
        let text = self.live_summary(app, t);
        let line = Line::from(vec![
            Span::styled(" Canlı · ", t.tok(Tok::Muted)),
            Span::styled(text.clone(), t.tok(Tok::Muted)),
        ]);
        f.buffer_mut().set_line(area.x, area.y, &line, area.width);
        if self.cache.is_none() && !self.draft.rules.is_empty() {
            let btn = "[ Kayıtları oku… ]";
            if let Some(i) = text.find(btn) {
                let x = area.x + 9 + width_of(&text[..i]);
                hits.add(
                    Rect::new(x, area.y, width_of(btn), 1),
                    0,
                    HitTarget::Inline(E_READ),
                );
            }
        }
    }

    pub(super) fn live_summary(&self, _app: &App, t: &Theme) -> String {
        if self.draft.rules.is_empty() {
            return "henüz kural yok".into();
        }
        let Some(c) = &self.cache else {
            return "kayıtlar okunmadı · [ Kayıtları oku… ]".into();
        };
        let age = c.age_text();
        let Some(res) = &self.live_res else {
            return format!("taslakta sorun var; düzeltince yenilenir · {age}");
        };
        if self.rule_idx().is_none() || self.live_all {
            return format!(
                "{} alan adı: {} {} eşleşti · {} · {age}",
                res.zones,
                t.g.ok,
                res.matched,
                res.counts_text()
            );
        }
        let in_scope: Vec<&super::live::LiveRow> = res
            .rows
            .iter()
            .filter(|r| r.outcome != Outcome::OutOfScope)
            .collect();
        let zones: std::collections::BTreeSet<&str> =
            in_scope.iter().map(|r| r.zone.as_str()).collect();
        if zones.len() == 1 {
            let z = zones.iter().next().unwrap();
            let yes = in_scope.iter().any(|r| r.outcome == Outcome::Yes);
            return format!(
                "{z}: {} · {} · {age}",
                if yes {
                    format!("{} EVET", t.g.ok)
                } else {
                    "· HAYIR".into()
                },
                res.counts_text()
            );
        }
        format!(
            "{} alan adında {} eşleşme: {} · {age}",
            zones.len(),
            res.matched,
            res.counts_text()
        )
    }

    /// "Canlı" sekmesi.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_live_tab(
        &mut self,
        f: &mut Frame,
        outer: Rect,
        inner: Rect,
        ri: usize,
        app: &App,
        t: &Theme,
        hits: &mut HitMap,
    ) {
        let _ = outer;
        self.render_live_body(f, inner, Some(ri), app, t, hits);
    }

    /// Wide: alttaki Canlı deneme paneli.
    pub(super) fn render_live_panel(
        &mut self,
        f: &mut Frame,
        area: Rect,
        app: &App,
        t: &Theme,
        hits: &mut HitMap,
    ) {
        let title = match self.rule_idx() {
            Some(ri) => format!(
                "Canlı deneme · Kural {} · okunmuş kayıtlarla, hiçbir şey değişmez",
                ri + 1
            ),
            None => "Canlı deneme · tüm kurallar · okunmuş kayıtlarla, hiçbir şey değişmez".into(),
        };
        let right = match &self.cache {
            Some(c) => c.age_text(),
            None => "kayıtlar okunmadı".into(),
        };
        let edges = if self.rule_idx().is_some() {
            self.live_edges()
        } else {
            vec![]
        };
        let focus = match self.focus {
            super::Focus::Edge(b) if self.panel_active() => Some(b),
            _ => None,
        };
        let inner = panel::render(
            f,
            area,
            t,
            hits,
            0,
            &Panel::new(&title)
                .right(Line::raw(right))
                .bottom(&edges)
                .bottom_focus(focus),
        );
        if self.reading() {
            let (done, total) = app.query_progress.unwrap_or((0, 0));
            gauge::line(
                f,
                Rect::new(inner.x, inner.y, inner.width, 1),
                t,
                done,
                total.max(done),
                "alan adı okundu",
            );
            return;
        }
        let ri = self.rule_idx();
        self.render_live_body(f, inner, ri, app, t, hits);
    }

    fn render_live_body(
        &mut self,
        f: &mut Frame,
        inner: Rect,
        ri: Option<usize>,
        app: &App,
        t: &Theme,
        hits: &mut HitMap,
    ) {
        let mut y = inner.y;
        let bottom = inner.y + inner.height;
        let put = |f: &mut Frame, y: u16, l: Line| {
            if y < bottom {
                f.buffer_mut().set_line(inner.x, y, &l, inner.width);
            }
        };
        if self.draft.rules.is_empty() {
            put(
                f,
                y,
                Line::from(Span::styled(
                    "Henüz kural yok: önce bir kural ekleyin; deneme kuralla çalışır.",
                    t.tok(Tok::Muted),
                )),
            );
            return;
        }
        let total = self.cache.as_ref().map(|c| c.zones.len()).unwrap_or(0);
        let lead = match &self.live_only {
            Some(z) => format!(
                "Alan adları: seçtikleriniz ({} / {total}) · Görünüm:",
                z.len()
            ),
            None => format!("Alan adları: kapsamın tümü (okunan {total}) · Görünüm:"),
        };
        let lw = width_of(&lead);
        put(f, y, Line::raw(lead));
        let tabs_row = if inner.width >= lw + 30 {
            Rect::new(inner.x + lw, y, inner.width - lw, 1)
        } else {
            y += 1;
            Rect::new(inner.x, y, inner.width, 1)
        };
        if tabs_row.y < bottom {
            tabs::render_row(
                f,
                tabs_row,
                t,
                hits,
                0,
                &BorderTabs::new(
                    LIVE_VIEW,
                    vec!["Bu kural".into(), "Tüm kurallar".into()],
                    usize::from(self.live_all || ri.is_none()),
                )
                .focused(false),
            );
        }
        y += 1;
        if self.cache.is_none() {
            for l in [
                "Kayıtlar okunmadı. [Kayıtları oku… (Y)] ile bir kez okuyun:",
                "yalnızca OKUR, bellekte tutulur, diske yazılmaz.",
            ] {
                put(f, y, Line::from(Span::styled(l, t.tok(Tok::Muted))));
                y += 1;
            }
            return;
        }
        let Some(res) = self.live_res.clone() else {
            put(
                f,
                y,
                Line::from(Span::styled(
                    "Taslakta sorun var; düzeltince deneme yenilenir.",
                    t.danger(),
                )),
            );
            return;
        };
        if res.temp_enabled {
            put(
                f,
                y,
                Line::from(Span::styled(
                    format!(
                        "{} Kapalı kural: deneme için geçici olarak açıldı; önizlemede çalışmaz.",
                        t.g.off
                    ),
                    t.tok(Tok::Muted),
                )),
            );
            y += 1;
        }
        const COLS: [Column; 4] = [
            Column::new("Alan adı", Constraint::Length(16)),
            Column::new("Sonuç", Constraint::Length(17)),
            Column::new("Kayıt", Constraint::Length(14)),
            Column::new("Not", Constraint::Fill(1)),
        ];
        let report = ri.is_some_and(|i| self.draft.rules.get(i).is_some_and(|r| r.acts.is_empty()));
        let rows: Vec<Vec<Line>> = res
            .rows
            .iter()
            .map(|r| {
                let (res_s, st) = match (&r.outcome, &r.item) {
                    (Outcome::OutOfScope, _) => ("· kapsam dışı".to_string(), t.tok(Tok::Muted)),
                    (Outcome::Error(_), _) => (format!("{} okunamadı", t.g.err), t.danger()),
                    (_, Some(it)) => (
                        format!(
                            "{} {}",
                            crate::tui::text::kind_glyph(it.kind, false),
                            crate::tui::text::kind_label_tr(it.kind)
                        ),
                        t.kind(it.kind),
                    ),
                    (Outcome::Yes, None) if report => (format!("rapor: {} EVET", t.g.ok), t.ok()),
                    (Outcome::No, None) if report => ("rapor: HAYIR".into(), t.tok(Tok::Muted)),
                    (Outcome::Yes, None) => (format!("{} EVET", t.g.ok), t.ok()),
                    (Outcome::No, None) => ("· HAYIR".into(), t.tok(Tok::Muted)),
                };
                let rec = r
                    .item
                    .as_ref()
                    .filter(|it| it.kind != ItemKind::Error)
                    .map(crate::tui::text::item_record)
                    .unwrap_or_else(|| "—".into());
                let note = match r.item.as_ref() {
                    Some(it) => self.live_note(it),
                    None => r.why.clone(),
                };
                vec![
                    Line::raw(r.zone.clone()),
                    Line::from(Span::styled(res_s, st)),
                    Line::raw(rec),
                    Line::raw(note),
                ]
            })
            .collect();
        // Son satır(lar) her zaman sayılar + "Kesin sonuç" cümlesi (sığmazsa alt satıra kayar,
        // kesilmez); "neden?" yer varsa, uzun açıklama da alt satırlara kayar.
        let summary = format!(
            "{} {} eşleşti · {} · Kesin sonuç [ Önizle ]'de (kayıtlar yeniden okunur).",
            t.g.ok,
            res.matched,
            res.counts_text()
        );
        let sum_lines = crate::tui::text::wrap_text(&summary, inner.width as usize);
        let sum_h = (sum_lines.len() as u16).max(1);
        let why_lines: Vec<String> = res
            .rows
            .get(self.live_cur.cursor)
            .map(|sel| {
                let w = if sel.why.is_empty() { "—" } else { &sel.why };
                crate::tui::text::wrap_text(w, inner.width as usize)
            })
            .unwrap_or_default();
        let avail = bottom.saturating_sub(y + sum_h);
        let want = rows.len() as u16 + 1;
        let why_h = (why_lines.len() as u16).clamp(1, 3) + 1;
        let show_why = avail >= want.min(4) + why_h;
        let th = if show_why {
            (avail - why_h).max(want.min(4))
        } else {
            avail
        }
        .min(want);
        if th >= 2 {
            table::render(
                f,
                Rect::new(inner.x, y, inner.width, th),
                t,
                hits,
                0,
                &TableSpec {
                    list: LIVE,
                    columns: &COLS,
                    rows,
                    focused: self.focus == Focus::Body && self.panel_active(),
                    empty: Some("Okunan alan adı yok."),
                    ..Default::default()
                },
                &mut self.live_cur,
            );
            y += th;
        }
        if show_why {
            if let Some(sel) = res.rows.get(self.live_cur.cursor) {
                put(
                    f,
                    y,
                    Line::from(Span::styled(
                        format!(
                            "{} {} · neden? {}",
                            t.g.hline.repeat(2),
                            sel.zone,
                            t.g.hline.repeat(20)
                        ),
                        t.tok(Tok::Muted),
                    )),
                );
                y += 1;
                let room = bottom.saturating_sub(y + sum_h) as usize;
                for l in why_lines.iter().take(room.max(1)) {
                    put(f, y, Line::raw(l.clone()));
                    y += 1;
                }
            }
        }
        let y0 = y.min(bottom.saturating_sub(sum_h));
        for (i, l) in sum_lines.into_iter().enumerate() {
            put(
                f,
                y0 + i as u16,
                Line::from(Span::styled(l, t.tok(Tok::Muted))),
            );
        }
        let _ = app;
    }
}
