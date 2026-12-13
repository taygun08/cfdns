//! İş sekmesi: iş ayarları (parçalar) ve kuralların özet tablosu; kural yokken başlangıç
//! noktası listesi (yeni iş, §3.5 ilk mockup — pencere değil, panelin içeriği).

use ratatui::layout::{Constraint, Rect};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::state::Focus;
use super::{Editor, JOBSENT, RULES, START};
use crate::tui::app::App;
use crate::tui::draft::{ChipId, JobField, Level, RowRef};
use crate::tui::hit::HitMap;
use crate::tui::templates;
use crate::tui::theme::{Theme, Tok};
use crate::tui::widgets::badge;
use crate::tui::widgets::list::{self, Entry};
use crate::tui::widgets::panel::{self, Panel};
use crate::tui::widgets::sentence::{self, ChipState, Piece};
use crate::tui::widgets::table::{self, Column, TableSpec};

/// İş parçaları (sırayla; `HitTarget::Chip{JOBSENT, i}`).
pub const JOB_CHIPS: [JobField; 5] = [
    JobField::Name,
    JobField::Account,
    JobField::AccountId,
    JobField::Scope,
    JobField::Description,
];

impl Editor {
    pub(super) fn render_job_panel(
        &mut self,
        f: &mut Frame,
        area: Rect,
        app: &App,
        t: &Theme,
        hits: &mut HitMap,
    ) {
        let focused = self.panel_active();
        if self.draft.rules.is_empty() {
            let inner = panel::render(
                f,
                area,
                t,
                hits,
                0,
                &Panel::new("Başlangıç noktası seçin")
                    .focused(focused)
                    .right(Line::raw(format!("{} seçenek", templates::ALL.len()))),
            );
            let tw = templates::ALL
                .iter()
                .map(|s| templates::title(*s).0.chars().count())
                .max()
                .unwrap_or(0);
            // Açıklama sığmazsa `…` ile kısalır (sözcük ortasında kesik kalmaz); seçilinin tamamı
            // alt satırda yazar.
            let dw = (inner.width as usize).saturating_sub(tw + 3 + 3);
            let entries: Vec<Entry> = templates::ALL
                .iter()
                .map(|s| {
                    let (a, d) = templates::title(*s);
                    let pad = tw - a.chars().count() + 3;
                    Entry::new(Line::from(vec![
                        Span::raw(a.to_string()),
                        Span::raw(" ".repeat(pad)),
                        Span::styled(crate::tui::text::truncate(d, dw), t.tok(Tok::Muted)),
                    ]))
                })
                .collect();
            let lh = (entries.len() as u16).min(inner.height.saturating_sub(3).max(3));
            list::list(
                f,
                Rect::new(inner.x, inner.y, inner.width, lh),
                t,
                hits,
                0,
                START,
                &entries,
                &mut self.start_cur,
                focused && self.focus == Focus::Body,
            );
            let notes = crate::tui::text::wrap_text(
                "ℹ Seçtiğiniz yalnızca BİR kural ekler; her parçası sonradan değişir, hiçbir alan kilitli değildir. Kural eklemek DNS'e dokunmaz.",
                inner.width as usize,
            );
            let y0 = inner.y + inner.height.saturating_sub(notes.len() as u16);
            if y0 > inner.y + lh {
                for (i, n) in notes.iter().enumerate() {
                    f.buffer_mut().set_line(
                        inner.x,
                        y0 + i as u16,
                        &Line::from(Span::styled(n.clone(), t.tok(Tok::Muted))),
                        inner.width,
                    );
                }
            }
            return;
        }
        let (n, off) = self.draft.counts();
        let right = if off > 0 {
            format!("{n} kural · {off} kapalı")
        } else {
            format!("{n} kural")
        };
        let edges = self.edges();
        let bottom_focus = match self.focus {
            super::Focus::Edge(b) if focused => Some(b),
            _ => None,
        };
        let job_errs = self.errors().len();
        let inner = panel::render(
            f,
            area,
            t,
            hits,
            0,
            &Panel::new("İş")
                .focused(focused && self.focus != Focus::Strip || focused)
                .right(Line::raw(right))
                .bottom(&edges)
                .bottom_focus(bottom_focus)
                .bottom_right(Line::from(badge::validity(t, job_errs))),
        );
        // İş parçaları
        let focus_chip = match self.focus {
            Focus::Chip(ChipId::Job(jf)) if focused => JOB_CHIPS.iter().position(|x| *x == jf),
            _ => None,
        };
        let err = |jf: JobField| {
            self.issues
                .iter()
                .any(|i| i.rule.is_none() && i.chip == Some(ChipId::Job(jf)) && i.is_error())
        };
        let chip = |i: usize, text: String| Piece::Chip {
            index: i,
            text,
            state: if focus_chip == Some(i) {
                ChipState::Focus
            } else if err(JOB_CHIPS[i]) {
                ChipState::Error
            } else {
                ChipState::Normal
            },
        };
        let acc = self.account(app);
        let mut pieces = vec![
            Piece::Word("Ad".into()),
            chip(0, self.draft.name.clone()),
            Piece::Word("Hesap".into()),
            chip(1, if acc.is_empty() { "seçin".into() } else { acc }),
            Piece::Word("Account ID".into()),
            chip(
                2,
                if self.draft.account_id.trim().is_empty() {
                    "—".into()
                } else {
                    self.draft.account_id.clone()
                },
            ),
            Piece::Break,
            Piece::Word("Kapsam".into()),
            chip(3, self.job_scope_text(app)),
            Piece::Note("(kendi kapsamı olmayan kurallar)".into()),
            Piece::Break,
            Piece::Word("Açıklama".into()),
            chip(
                4,
                if self.draft.description.trim().is_empty() {
                    "—".into()
                } else {
                    self.draft.description.clone()
                },
            ),
            Piece::Break,
        ];
        let file = match &self.path {
            Some(p) => format!(
                "Dosya  {}{}",
                p.display(),
                if self.is_dirty() {
                    " · kaydedilmedi *"
                } else {
                    ""
                }
            ),
            None => format!(
                "Dosya  jobs/{}.toml · kaydedilmedi *",
                crate::tui::app::slug(&self.draft.name)
            ),
        };
        pieces.push(Piece::Note(file));
        for i in self
            .issues
            .iter()
            .filter(|i| i.rule.is_none() && i.row == RowRef::Job)
        {
            match i.level {
                Level::Error => pieces.push(Piece::ErrorLine(format!("✗ {}", i.msg))),
                _ => {
                    pieces.push(Piece::Break);
                    pieces.push(Piece::Note(format!("⚠ {}", i.msg)));
                }
            }
        }
        let laid = sentence::layout(&pieces, inner.width);
        let sh = laid.height.min(inner.height);
        sentence::render(
            f,
            Rect::new(inner.x, inner.y, inner.width, sh),
            t,
            hits,
            0,
            JOBSENT,
            &pieces,
            &laid,
            0,
        );
        for (idx, r) in &laid.chips {
            if let Some(jf) = JOB_CHIPS.get(*idx) {
                self.geo.chips.push((
                    ChipId::Job(*jf),
                    Rect::new(inner.x + r.x, inner.y + r.y, r.width, 1),
                ));
            }
        }
        let mut y = inner.y + sh;
        if y < inner.y + inner.height {
            f.buffer_mut().set_line(
                inner.x,
                y,
                &Line::from(Span::styled(
                    format!(
                        "{} Kurallar {}",
                        t.g.hline.repeat(2),
                        t.g.hline.repeat(inner.width.saturating_sub(13) as usize)
                    ),
                    t.tok(Tok::Muted),
                )),
                inner.width,
            );
            y += 1;
        }
        // Kurallar tablosu
        const COLS: [Column; 5] = [
            Column::new("#", Constraint::Length(3)),
            Column::new("Açık", Constraint::Length(5)),
            Column::new("Kural", Constraint::Length(18)),
            Column::new("Ne yapar?", Constraint::Fill(1)),
            Column::new("Durum", Constraint::Length(10)),
        ];
        let rows: Vec<Vec<Line>> = self
            .draft
            .rules
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let e = crate::tui::draft::rule_errors(&self.issues, i);
                let st = if !r.enabled {
                    Span::styled(format!("{} kapalı", t.g.off), t.tok(Tok::Muted))
                } else if e > 0 {
                    Span::styled(format!("{} {e} sorun", t.g.err), t.danger())
                } else {
                    Span::styled(t.g.ok.to_string(), t.ok())
                };
                vec![
                    Line::raw(format!("{}", i + 1)),
                    Line::raw(if r.enabled { t.g.on } else { t.g.off }.to_string()),
                    Line::raw(r.display_name()),
                    Line::raw(rule_summary(r)),
                    Line::from(st),
                ]
            })
            .collect();
        let hint_h = 1u16;
        let th = (inner.y + inner.height).saturating_sub(y + hint_h);
        if th >= 2 {
            table::render(
                f,
                Rect::new(inner.x, y, inner.width, th),
                t,
                hits,
                0,
                &TableSpec {
                    list: RULES,
                    columns: &COLS,
                    rows,
                    focused: focused && self.focus == Focus::Body,
                    empty: Some("Kural yok."),
                    ..Default::default()
                },
                &mut self.rules_cur,
            );
            f.buffer_mut().set_line(
                inner.x,
                y + th,
                &Line::from(Span::styled(
                    "Enter: kurala git · Space: aç/kapa · [↑][↓]: kural panelinde sırala",
                    t.tok(Tok::Muted),
                )),
                inner.width,
            );
        }
    }
}

/// Kuralın kısa özeti (`A 203.0.113.10 → 198.51.100.20`, `@ MX yoksa listele (rapor)`).
pub fn rule_summary(r: &crate::tui::draft::RuleDraft) -> String {
    use crate::tui::draft::ActKind;
    if r.acts.is_empty() {
        let c = r
            .conds
            .first()
            .map(|c| format!("{} {} ", c.name.trim(), c.rtype.trim().to_ascii_uppercase()))
            .unwrap_or_default();
        return format!("{c}listele (rapor)");
    }
    r.acts
        .iter()
        .map(|a| {
            let t = a.rtype.trim().to_ascii_uppercase();
            match a.kind {
                ActKind::Upsert => format!("AYARLA {t} {}", a.name.trim()),
                ActKind::Replace => format!("{t} {} → {}", a.sel_value.trim(), a.content.trim()),
                ActKind::Delete => format!("SİL {t} {}", a.sel_value.trim()),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}
