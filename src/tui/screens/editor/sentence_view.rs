//! E1 yerleşimi (§3.3) ve Cümle görünümü (§3.4): kural şeridi / sol Kurallar tablosu, kural
//! paneli (kenara gömülü sekmeler, alt kenar düğmeleri), cümle satırları, Wide'da yan panel.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::state::{Focus, View};
use super::{Editor, LEFT, SENT, STRIP, TITLE, VIEWS};
use crate::tui::app::App;
use crate::tui::draft::{self, ChipId};
use crate::tui::hit::{HitMap, HitTarget, ScrollId};
use crate::tui::text::rule_text;
use crate::tui::theme::{BorderKind, Theme, Tok};
use crate::tui::widgets::badge;
use crate::tui::widgets::panel::{self, Panel};
use crate::tui::widgets::scrollbar;
use crate::tui::widgets::sentence;
use crate::tui::widgets::table::{self, Column, TableSpec};
use crate::tui::widgets::tabs::{self, BorderTabs};
use crate::tui::widgets::{size_class, width_of, SizeClass};

pub const SENT_SCROLL: ScrollId = ScrollId("ed.sent");

impl Editor {
    /// Ekranın tamamı (`Screen::render`).
    pub(super) fn render_all(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let t = crate::tui::modals::theme_of(app);
        self.refresh_issues(app);
        let sc = size_class(f.area());
        self.geo.size = Some(sc);
        self.geo.content = area;
        self.shell_overlay = app.modal_open || !app.content_focused;
        self.geo.chips.clear();
        if sc == SizeClass::Wide && self.view == View::Live {
            self.view = View::Sentence;
        }
        self.refresh_live(app);
        match sc {
            SizeClass::Narrow => {
                let [strip, panel_a, live_a] = Layout::vertical([
                    Constraint::Length(1),
                    Constraint::Fill(1),
                    Constraint::Length(1),
                ])
                .areas(area);
                self.render_strip(f, strip, &t, hits);
                self.render_panel(f, panel_a, app, &t, hits);
                self.render_live_line(f, live_a, app, &t, hits);
            }
            SizeClass::Medium => {
                let [left, right] =
                    Layout::horizontal([Constraint::Length(30), Constraint::Fill(1)]).areas(area);
                self.render_left(f, left, app, &t, hits);
                let [panel_a, live_a] =
                    Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(right);
                self.render_panel(f, panel_a, app, &t, hits);
                self.render_live_line(f, live_a, app, &t, hits);
            }
            SizeClass::Wide => {
                let bottom_h = (area.height / 4).max(7).min(area.height.saturating_sub(10));
                let [top, bottom] =
                    Layout::vertical([Constraint::Fill(1), Constraint::Length(bottom_h)])
                        .areas(area);
                // Orta panel en az ~%60: yan paneller dar ekranda 24, genişte 30 sütun.
                let side = if area.width >= 160 { 30 } else { 24 };
                let [left, mid, right] = Layout::horizontal([
                    Constraint::Length(side),
                    Constraint::Fill(1),
                    Constraint::Length(side),
                ])
                .areas(top);
                self.render_left(f, left, app, &t, hits);
                self.render_panel(f, mid, app, &t, hits);
                self.render_side(f, right, app, &t, hits);
                self.render_live_panel(f, bottom, app, &t, hits);
            }
        }
        if let Some(mut p) = self.popup.take() {
            // Parçaya bağlı pencerenin çapası her çizimde tazelenir (pencere boyutu değişince
            // eski konum alanın dışında kalmasın); parça görünmüyorsa pencere ortalanır.
            if let super::Popup::Choice(c) = &mut p {
                if c.anchor.is_some() {
                    use super::popups::choice::ChoiceTarget;
                    let chip = match c.target {
                        ChoiceTarget::Chip { chip, .. } => Some(chip),
                        ChoiceTarget::Menu { row, .. } => Some(ChipId::Menu(row)),
                        _ => None,
                    };
                    c.anchor = chip.and_then(|ch| {
                        self.geo
                            .chips
                            .iter()
                            .find(|(x, _)| *x == ch)
                            .map(|(_, r)| *r)
                            .filter(|r| r.y < area.y + area.height)
                    });
                }
            }
            self.update_popup_preview(&mut p, app);
            let i = self.geo.inner;
            let panel = Rect::new(i.x, i.y.saturating_sub(1), i.width, i.height + 2);
            let parea = p.place_area(area, panel);
            p.render(f, parea, &t, hits);
            self.popup = Some(p);
        }
    }

    /// Kural şeridi (Narrow): `İş │ ● 1 A taşıma ✓ │ ● 2 … ✗1 │ ○ 3 … │ + Kural (N)`.
    fn render_strip(&mut self, f: &mut Frame, area: Rect, t: &Theme, hits: &mut HitMap) {
        let mut titles = vec!["İş".to_string()];
        for (i, r) in self.draft.rules.iter().enumerate() {
            let e = draft::rule_errors(&self.issues, i);
            titles.push(rule_text::strip_label(
                r, i, e, t.g.on, t.g.off, t.g.ok, t.g.err,
            ));
        }
        titles.push("+ Kural (N)".into());
        let focused = self.panel_active() && self.focus == Focus::Strip;
        let used = tabs::render_row(
            f,
            area,
            t,
            hits,
            0,
            &BorderTabs::new(STRIP, titles, self.tab).focused(focused),
        );
        let (n, off) = self.draft.counts();
        let errs = self.errors().len();
        let right = if n == 0 {
            format!("Kurallar: 0 · {} boş", t.g.err)
        } else if errs > 0 {
            format!("Kurallar: {n} · {} {errs}", t.g.err)
        } else if off > 0 {
            format!("Kurallar: {n} · {off} kapalı")
        } else {
            format!("Kurallar: {n} · {} geçerli", t.g.ok)
        };
        let w = width_of(&right);
        if used + w + 2 <= area.width {
            f.buffer_mut().set_span(
                area.x + area.width - w - 1,
                area.y,
                &Span::styled(right, t.tok(Tok::Muted)),
                w,
            );
        }
    }

    /// Sol Kurallar tablosu (Medium/Wide): satır 0 = İş.
    fn render_left(&mut self, f: &mut Frame, area: Rect, app: &App, t: &Theme, hits: &mut HitMap) {
        let wide = self.geo.size == Some(SizeClass::Wide);
        // İş notu: satırlar alt satıra kayar, panel yüksekliği içeriğe göre (kırpılmaz).
        let note_lines: Vec<(String, bool)> = [
            (format!("Ad     {}", self.draft.name), true),
            (format!("Kapsam {}", self.job_scope_text(app)), true),
            (
                "Sıra önemli: iki kural aynı kaydı hedeflerse ikincisi çakışır. Hepsi İLK duruma bakar."
                    .to_string(),
                false,
            ),
        ]
        .into_iter()
        .flat_map(|(l, b)| {
            crate::tui::text::wrap_text(&l, area.width.saturating_sub(2) as usize)
                .into_iter()
                .map(move |x| (x, b))
        })
        .collect();
        let note_h = note_lines.len() as u16 + 2;
        let (table_a, note_a) = if wide && area.height > note_h + 7 {
            let [a, b] =
                Layout::vertical([Constraint::Fill(1), Constraint::Length(note_h)]).areas(area);
            (a, Some(b))
        } else {
            (area, None)
        };
        let n = self.draft.rules.len();
        let title = format!("Kurallar {n}");
        let focused = self.panel_active() && self.focus == Focus::Strip;
        let inner = panel::render(f, table_a, t, hits, 0, &Panel::new(&title).focused(focused));
        const COLS: [Column; 3] = [
            Column::new("#", Constraint::Length(3)),
            Column::new("Kural", Constraint::Fill(1)),
            Column::new("Durum", Constraint::Length(5)),
        ];
        let mut rows: Vec<Vec<Line>> = vec![vec![
            Line::raw(""),
            Line::raw("İş (ayarlar)"),
            Line::raw(""),
        ]];
        for (i, r) in self.draft.rules.iter().enumerate() {
            let e = draft::rule_errors(&self.issues, i);
            let st = if !r.enabled {
                Span::styled(t.g.off.to_string(), t.tok(Tok::Muted))
            } else if e > 0 {
                Span::styled(format!("{}{e}", t.g.err), t.danger())
            } else {
                Span::styled(t.g.ok.to_string(), t.ok())
            };
            rows.push(vec![
                Line::raw(format!("{}", i + 1)),
                Line::raw(format!(
                    "{} {}",
                    if r.enabled { t.g.on } else { t.g.off },
                    r.display_name()
                )),
                Line::from(st),
            ]);
        }
        self.left_cur.cursor = self.tab;
        table::render(
            f,
            inner,
            t,
            hits,
            0,
            &TableSpec {
                list: LEFT,
                columns: &COLS,
                rows,
                focused,
                ..Default::default()
            },
            &mut self.left_cur,
        );
        if let Some(na) = note_a {
            let ni = panel::render(f, na, t, hits, 0, &Panel::new("İş"));
            for (y, (l, strong)) in note_lines.into_iter().enumerate().take(ni.height as usize) {
                let st = if strong { t.base() } else { t.tok(Tok::Muted) };
                f.buffer_mut().set_line(
                    ni.x,
                    ni.y + y as u16,
                    &Line::from(Span::styled(l, st)),
                    ni.width,
                );
            }
        }
    }

    /// Ana panel: İş sekmesi ya da kural paneli.
    fn render_panel(&mut self, f: &mut Frame, area: Rect, app: &App, t: &Theme, hits: &mut HitMap) {
        let Some(ri) = self.rule_idx() else {
            self.render_job_panel(f, area, app, t, hits);
            return;
        };
        let r = &self.draft.rules[ri];
        let title = format!(
            "{} {} · {}",
            if r.enabled { t.g.on } else { t.g.off },
            ri + 1,
            crate::tui::text::truncate(&r.display_name(), 28)
        );
        let views = self.views();
        let sel = views.iter().position(|v| *v == self.view).unwrap_or(0);
        let titles: Vec<String> = views.iter().map(|v| v.title().to_string()).collect();
        let edges = self.edges();
        let bottom_focus = match self.focus {
            Focus::Edge(b) if self.panel_active() => Some(b),
            _ => None,
        };
        let errs = draft::rule_errors(&self.issues, ri);
        let focused = self.panel_active()
            && !(self.focus == Focus::Strip && self.geo.size != Some(SizeClass::Narrow));
        let br = badge::validity(t, errs);
        let pn = Panel::new(&title)
            .focused(focused)
            .tabs(
                BorderTabs::new(VIEWS, titles, sel)
                    .focused(self.focus == Focus::Views && self.panel_active()),
            )
            .bottom(&edges)
            .bottom_focus(bottom_focus)
            .bottom_right(Line::from(br));
        let inner = panel::render(f, area, t, hits, 0, &pn);
        // Başlık (kural adı): tık ya da odakta Enter → ad penceresi.
        let kind = if focused {
            BorderKind::Focus
        } else {
            BorderKind::Idle
        };
        let tt = panel::title_text(t, kind, &title);
        let tr = Rect::new(
            area.x + 1,
            area.y,
            width_of(&tt).min(area.width.saturating_sub(2)),
            1,
        );
        hits.add(
            tr,
            0,
            HitTarget::Chip {
                group: TITLE,
                index: 0,
            },
        );
        if self.focus == Focus::Title && self.panel_active() {
            f.buffer_mut().set_style(tr, t.focus());
        }
        self.geo.inner = inner;
        match self.view {
            View::Sentence => self.render_sentence(f, area, inner, ri, app, t, hits),
            View::Table => self.render_table_view(f, inner, ri, t, hits),
            View::Live => self.render_live_tab(f, area, inner, ri, app, t, hits),
            View::Toml => self.render_toml(f, area, inner, app, t, hits),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_sentence(
        &mut self,
        f: &mut Frame,
        outer: Rect,
        inner: Rect,
        ri: usize,
        app: &App,
        t: &Theme,
        hits: &mut HitMap,
    ) {
        let job_scope = self.job_scope_text(app);
        let focus = match self.focus {
            Focus::Chip(c) if self.panel_active() => Some(c),
            _ => None,
        };
        let w = inner.width.saturating_sub(1).max(10);
        let mut s = self.sentence_for(ri, focus, None, &job_scope);
        let mut laid = sentence::layout(&s.pieces, w);
        let overflow = laid.height > inner.height;
        // Çizimde kullanılan kısıtlı satır: öneri düğmeleri (FIX_IDS) ve parça tıkları aynı
        // cümleyi yeniden kurar (`only_row()`), yoksa başka bir öneri uygulanırdı.
        self.geo.only_row = None;
        if overflow {
            let row = match self.focus {
                Focus::Chip(c) => c.row(),
                _ => crate::tui::draft::RowRef::Rule,
            };
            s = self.sentence_for(ri, focus, Some(row), &job_scope);
            laid = sentence::layout(&s.pieces, w);
            self.geo.only_row = Some(row);
        }
        self.geo.overflow = overflow;
        // Odak her zaman görünür.
        let focus_y = self.focus_chip_rect(&s, &laid).map(|r| r.y);
        let max_scroll = laid.height.saturating_sub(inner.height);
        if let Some(y) = focus_y {
            if y < self.scroll {
                self.scroll = y;
            } else if y >= self.scroll + inner.height {
                self.scroll = y + 1 - inner.height;
            }
        }
        self.scroll = self.scroll.min(max_scroll);
        let area = Rect::new(inner.x, inner.y, w, inner.height);
        sentence::render(f, area, t, hits, 0, SENT, &s.pieces, &laid, self.scroll);
        for (idx, r) in &laid.chips {
            if r.y >= self.scroll && r.y < self.scroll + inner.height {
                if let Some(c) = s.chips.get(*idx) {
                    self.geo.chips.push((
                        *c,
                        Rect::new(area.x + r.x, area.y + r.y - self.scroll, r.width, 1),
                    ));
                }
            }
        }
        if laid.height > inner.height {
            scrollbar::render(
                f,
                outer,
                t,
                hits,
                0,
                SENT_SCROLL,
                laid.height as usize,
                self.scroll as usize,
                inner.height as usize,
            );
            let pos = scrollbar::position_text(
                laid.height as usize,
                self.scroll as usize,
                inner.height as usize,
            );
            // Konum soluk yazılır; geçerlilik rozeti (`✗ n sorun`) korunur.
            let errs = draft::rule_errors(&self.issues, ri);
            panel::bottom_right(
                f,
                outer,
                Line::from(vec![
                    badge::validity(t, errs),
                    Span::styled(format!(" · {pos}"), t.tok(Tok::Muted)),
                ]),
            );
        }
    }

    fn focus_chip_rect(&self, s: &rule_text::Sentence, laid: &sentence::Laid) -> Option<Rect> {
        let Focus::Chip(c) = self.focus else {
            return None;
        };
        let idx = s.index_of(c)?;
        laid.chip_rect(idx)
    }

    /// Wide: "Seçili parça" ve "Kural n dosyada".
    fn render_side(&mut self, f: &mut Frame, area: Rect, app: &App, t: &Theme, hits: &mut HitMap) {
        let [a, b] =
            Layout::vertical([Constraint::Percentage(45), Constraint::Fill(1)]).areas(area);
        let ai = panel::render(f, a, t, hits, 0, &Panel::new("Seçili parça"));
        let mut lines: Vec<Line> = vec![];
        if let (Focus::Chip(c), Some(_)) = (self.focus, self.rule_idx()) {
            for l in crate::tui::text::wrap_text(&super::chip_help(c), ai.width as usize) {
                lines.push(Line::raw(l));
            }
            lines.push(Line::from(Span::styled(
                "Enter: değiştir",
                t.tok(Tok::Muted),
            )));
        } else {
            lines.push(Line::from(Span::styled(
                "Anahtar: [parça] düzenlenir · [? …] doldurulmalı · ✗ sorun · ○ kapalı kural",
                t.tok(Tok::Muted),
            )));
        }
        let wrapped: Vec<Line> = lines
            .into_iter()
            .flat_map(|l| {
                let s: String = l.spans.iter().map(|sp| sp.content.as_ref()).collect();
                let st = l.spans.first().map(|sp| sp.style).unwrap_or_default();
                crate::tui::text::wrap_text(&s, ai.width as usize)
                    .into_iter()
                    .map(move |x| Line::from(Span::styled(x, st)))
                    .collect::<Vec<_>>()
            })
            .collect();
        for (i, l) in wrapped.iter().enumerate().take(ai.height as usize) {
            f.buffer_mut().set_line(ai.x, ai.y + i as u16, l, ai.width);
        }
        let title = match self.rule_idx() {
            Some(ri) => format!("Kural {} dosyada", ri + 1),
            None => "İş dosyada".into(),
        };
        let bi = panel::render(f, b, t, hits, 0, &Panel::new(&title));
        let toml = self.rule_toml_lines(app);
        let mut y = 0u16;
        for l in toml.iter() {
            for part in crate::tui::text::wrap_text(l, bi.width as usize) {
                if y + 1 >= bi.height {
                    break;
                }
                f.buffer_mut()
                    .set_line(bi.x, bi.y + y, &Line::raw(part), bi.width);
                y += 1;
            }
        }
        if bi.height > 0 {
            f.buffer_mut().set_line(
                bi.x,
                bi.y + bi.height - 1,
                &Line::from(Span::styled("(tamamı TOML sekmesinde)", t.tok(Tok::Muted))),
                bi.width,
            );
        }
    }

    /// Pencereye canlı satırlar (Anlamı / örnek) yazılır.
    fn update_popup_preview(&self, p: &mut super::Popup, app: &App) {
        use super::popups::text::{TextKind, TextTarget};
        let super::Popup::Text(tp) = p else { return };
        let TextTarget::Chip { rule: ri, chip } = tp.target else {
            return;
        };
        let Some(r) = self.draft.rules.get(ri) else {
            return;
        };
        let zone = self
            .example_zone(ri)
            .unwrap_or_else(|| "alpha.com.tr".into());
        let v = tp.input.value().to_string();
        tp.preview.clear();
        tp.status = None;
        match (chip, tp.kind) {
            (ChipId::Cond(ci, _), TextKind::Value) => {
                if let Some(c) = r.conds.get(ci) {
                    let n = rule_text::named(c.name.trim());
                    let shown = if v.trim().is_empty() && tp.mode != crate::job::MatchMode::Any {
                        "…".to_string()
                    } else {
                        rule_text::match_text(tp.mode, &v, tp.case)
                    };
                    let t = c.rtype.trim().to_ascii_uppercase();
                    // "fark etmez"de "… en az biri değeri ne olursa ise" bozuk Türkçe olurdu.
                    tp.preview.push(if tp.mode == crate::job::MatchMode::Any {
                        match c.quant {
                            crate::job::Quantifier::None => {
                                format!("Anlamı: {n} hiç {t} kaydı yoksa.")
                            }
                            _ => format!("Anlamı: {n} {t} kaydı varsa (değeri ne olursa olsun)."),
                        }
                    } else {
                        format!(
                            "Anlamı: {n} {t} kayıtlarından {} {shown} ise.",
                            rule_text::quant_text(c.quant),
                        )
                    });
                    tp.status = value_status(&c.rtype, tp.mode, &v);
                }
            }
            (ChipId::Act(ai, _), TextKind::Select) => {
                if let Some(a) = r.acts.get(ai) {
                    let n = match rule_text::act_name_text(a).0.as_str() {
                        "her ad" => "herhangi bir addaki".to_string(),
                        "bulunan ad" => "bulunan addaki".to_string(),
                        x => format!("{x} adlı"),
                    };
                    tp.preview.push(format!(
                        "Anlamı: {}.",
                        rule_text::records_with(
                            &n,
                            &a.rtype.trim().to_ascii_uppercase(),
                            tp.mode,
                            &v,
                            tp.case
                        )
                    ));
                    tp.status = value_status(&a.rtype, tp.mode, &v);
                }
            }
            (_, TextKind::Name) => {
                let n = if v.trim().is_empty() {
                    "*".to_string()
                } else {
                    v.trim().to_string()
                };
                let shown = if draft::is_glob_name(&n) || n == "*" {
                    format!("desen: {zone}'deki uyan adlar")
                } else {
                    crate::job::resolve_name(&n, &zone)
                };
                tp.preview.push(format!("Örnek: {zone} için → {shown}"));
            }
            (ChipId::Act(ai, _), TextKind::Content) => {
                if let Some(a) = r.acts.get(ai) {
                    let mut a2 = a.clone();
                    a2.content = v.clone();
                    let rendered = if let Some(k) = a.for_each {
                        r.conds
                            .get(k.wrapping_sub(1))
                            .map(|c| rule_text::for_each_example(k, c, &a2, Some(&zone)))
                            .unwrap_or_default()
                    } else {
                        let vars = crate::job::PlaceholderVars::zone(&zone);
                        format!(
                            "→ {zone} için: {}",
                            crate::job::render_placeholders(&v, &vars, crate::job::Escape::None)
                        )
                    };
                    tp.preview.push(rendered);
                    if v.contains("{match.") && a.for_each.is_none() {
                        if r.conds.len() == 1 && tp.inserted_match {
                            tp.preview
                                .push("seçince: Tekrar = K1 (Tamam'dan sonra açılır)".into());
                        } else {
                            tp.preview.push(
                                "✗ {match.*} yalnızca \"her kayıt için\" açıkken çalışır.".into(),
                            );
                        }
                    }
                }
            }
            _ => {}
        }
        let _ = app;
    }
}

/// Değer alanının sağındaki durum (`✓ IPv4`, `✗ regex hatalı`).
fn value_status(rtype: &str, mode: crate::job::MatchMode, v: &str) -> Option<(bool, String)> {
    use crate::job::MatchMode;
    let v = v.trim();
    if v.is_empty() {
        return None;
    }
    match mode {
        MatchMode::Regex => match regex::Regex::new(v) {
            Ok(_) => Some((true, "regex".into())),
            Err(_) => Some((false, "regex hatalı".into())),
        },
        MatchMode::Exact if rtype.trim().eq_ignore_ascii_case("A") => {
            if v.parse::<std::net::Ipv4Addr>().is_ok() {
                Some((true, "IPv4".into()))
            } else {
                Some((false, "IPv4 değil".into()))
            }
        }
        MatchMode::Exact if rtype.trim().eq_ignore_ascii_case("AAAA") => {
            if v.parse::<std::net::Ipv6Addr>().is_ok() {
                Some((true, "IPv6".into()))
            } else {
                Some((false, "IPv6 değil".into()))
            }
        }
        _ => None,
    }
}
