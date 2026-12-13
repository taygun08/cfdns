//! Tablo görünümü: aynı parçalar sütunlar halinde (uzman için). Hücre = cümledeki parçanın
//! aynısı: aynı `ChipId`, aynı pencere; ikinci bir düzenleme modeli yoktur.

use ratatui::layout::{Constraint, Rect};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::state::Focus;
use super::{Editor, TACT, TCOND, TOPSENT};
use crate::tui::action::{Action, Nav};
use crate::tui::app::App;
use crate::tui::draft::{ActField, ActKind, ChipId, CondField, RowRef};
use crate::tui::hit::HitMap;
use crate::tui::text::rule_text::{self, match_text, mode_label, quant_text};
use crate::tui::theme::{Theme, Tok};
use crate::tui::widgets::sentence::{self, ChipState, Piece};
use crate::tui::widgets::table::{self, Column, TableSpec};

/// Üst satırdaki parçalar: Ad, Kapsam, Bağlaç, Açık.
pub const TOP_CHIPS: [ChipId; 4] = [
    ChipId::RuleName,
    ChipId::Scope,
    ChipId::Join(1),
    ChipId::Enabled,
];

/// Sütun sayısı (# dahil, Durum hariç düzenlenebilir: 1..=5).
const NCOLS: usize = 7;

/// (satır, sütun) → parça.
pub fn cell_chip(nconds: usize, row: usize, col: usize) -> ChipId {
    if row < nconds {
        let c = row;
        match col {
            1 => ChipId::Cond(c, CondField::Type),
            2 => ChipId::Cond(c, CondField::Name),
            3 => ChipId::Cond(c, CondField::Quant),
            4 | 5 => ChipId::Cond(c, CondField::Value),
            _ => ChipId::Menu(RowRef::Cond(c)),
        }
    } else {
        let a = row - nconds;
        match col {
            1 => ChipId::Act(a, ActField::Kind),
            2 => ChipId::Act(a, ActField::Type),
            3 => ChipId::Act(a, ActField::Name),
            4 => ChipId::Act(a, ActField::Select),
            5 => ChipId::Act(a, ActField::Content),
            _ => ChipId::Menu(RowRef::Act(a)),
        }
    }
}

impl Editor {
    pub(super) fn table_action(&mut self, ri: usize, act: &Action, app: &mut App) -> Nav {
        let r = &self.draft.rules[ri];
        let (nc, na) = (r.conds.len(), r.acts.len());
        let n = nc + na;
        let (row, col) = self.tcell;
        match act {
            Action::Up => {
                if row == 0 {
                    self.focus = Focus::Chip(*TOP_CHIPS.last().unwrap());
                } else {
                    self.tcell.0 = row - 1;
                }
            }
            Action::Down if row + 1 < n => self.tcell.0 = row + 1,
            Action::Left => self.tcell.1 = col.saturating_sub(1),
            Action::Right => self.tcell.1 = (col + 1).min(NCOLS - 1),
            Action::Home => self.tcell = (0, 1),
            Action::End => self.tcell = (n.saturating_sub(1), 5),
            Action::Activate => return self.table_open(ri, app),
            _ => {}
        }
        Nav::Stay
    }

    pub(super) fn table_open(&mut self, ri: usize, app: &mut App) -> Nav {
        let r = &self.draft.rules[ri];
        let n = r.conds.len() + r.acts.len();
        if n == 0 {
            return Nav::Stay;
        }
        let (row, col) = self.tcell;
        let chip = cell_chip(r.conds.len(), row.min(n - 1), col);
        if let ChipId::Menu(rr) = chip {
            self.open_settings(ri, rr, 0);
            return Nav::Stay;
        }
        self.open_chip(ri, chip, app)
    }

    pub(super) fn render_table_view(
        &mut self,
        f: &mut Frame,
        inner: Rect,
        ri: usize,
        t: &Theme,
        hits: &mut HitMap,
    ) {
        let r = self.draft.rules[ri].clone();
        let focus_top = match self.focus {
            Focus::Chip(c) if self.panel_active() => TOP_CHIPS.iter().position(|x| *x == c),
            _ => None,
        };
        let st = |i: usize| {
            if focus_top == Some(i) {
                ChipState::Focus
            } else {
                ChipState::Normal
            }
        };
        let pieces = vec![
            Piece::Word("Ad".into()),
            Piece::Chip {
                index: 0,
                text: r.display_name(),
                state: st(0),
            },
            Piece::Word("Kapsam".into()),
            Piece::Chip {
                index: 1,
                text: rule_text::scope_text(r.zones.as_ref()),
                state: st(1),
            },
            Piece::Word("Bağlaç".into()),
            Piece::Chip {
                index: 2,
                text: if r.join == crate::job::CondJoin::Any {
                    "VEYA".into()
                } else {
                    "VE".into()
                },
                state: st(2),
            },
            Piece::Word("Açık".into()),
            Piece::Chip {
                index: 3,
                text: if r.enabled {
                    t.g.on.into()
                } else {
                    t.g.off.into()
                },
                state: st(3),
            },
        ];
        let laid = sentence::layout(&pieces, inner.width);
        let th = laid.height.min(2);
        sentence::render(
            f,
            Rect::new(inner.x, inner.y, inner.width, th),
            t,
            hits,
            0,
            TOPSENT,
            &pieces,
            &laid,
            0,
        );
        let mut y = inner.y + th;
        let nc = r.conds.len();
        let body_focus = self.focus == Focus::Body && self.panel_active();
        let (frow, fcol) = self.tcell;
        let cell = |row: usize, col: usize, text: String, err: bool| -> Line<'static> {
            let s = if body_focus && frow == row && fcol == col {
                t.focus()
            } else if err {
                t.danger()
            } else {
                Style::default()
            };
            Line::from(Span::styled(text, s))
        };
        use ratatui::style::Style;
        let err_of = |chip: ChipId| {
            self.issues
                .iter()
                .any(|i| i.rule == Some(ri) && i.chip == Some(chip) && i.is_error())
        };
        let row_status = |row: RowRef| {
            let n = self
                .issues
                .iter()
                .filter(|i| i.rule == Some(ri) && i.row == row && i.is_error())
                .count();
            if n > 0 {
                Line::from(Span::styled(format!("{} {n}", t.g.err), t.danger()))
            } else {
                Line::from(Span::styled(t.g.ok.to_string(), t.ok()))
            }
        };
        let sep = |f: &mut Frame, y: u16, s: &str| {
            f.buffer_mut().set_line(
                inner.x,
                y,
                &Line::from(Span::styled(
                    format!(
                        "{} {s} {}",
                        t.g.hline.repeat(2),
                        t.g.hline
                            .repeat(inner.width.saturating_sub(s.len() as u16 + 5) as usize)
                    ),
                    t.tok(Tok::Muted),
                )),
                inner.width,
            );
        };
        let bottom = inner.y + inner.height;
        if y < bottom {
            sep(f, y, "Koşullar");
            y += 1;
        }
        const CCOLS: [Column; 7] = [
            Column::new("#", Constraint::Length(3)),
            Column::new("Tip", Constraint::Length(6)),
            Column::new("Ad", Constraint::Length(8)),
            Column::new("Kaç kayıt", Constraint::Length(10)),
            Column::new("Karşılaştırma", Constraint::Length(14)),
            Column::new("Değer", Constraint::Fill(1)),
            Column::new("Durum", Constraint::Length(6)),
        ];
        let crow: Vec<Vec<Line>> = r
            .conds
            .iter()
            .enumerate()
            .map(|(i, c)| {
                vec![
                    cell(i, 0, format!("K{}", i + 1), false),
                    cell(
                        i,
                        1,
                        c.rtype.trim().to_ascii_uppercase(),
                        err_of(ChipId::Cond(i, CondField::Type)),
                    ),
                    cell(
                        i,
                        2,
                        c.name.clone(),
                        err_of(ChipId::Cond(i, CondField::Name)),
                    ),
                    cell(i, 3, quant_text(c.quant).into(), false),
                    cell(i, 4, mode_label(c.mode).into(), false),
                    cell(
                        i,
                        5,
                        if c.mode == crate::job::MatchMode::Any {
                            "—".into()
                        } else {
                            c.value.clone()
                        },
                        err_of(ChipId::Cond(i, CondField::Value)),
                    ),
                    row_status(RowRef::Cond(i)),
                ]
            })
            .collect();
        let ch = (crow.len() as u16 + 1).min(bottom.saturating_sub(y));
        if ch >= 2 {
            self.tcond_cur.cursor = frow.min(nc.saturating_sub(1));
            table::render(
                f,
                Rect::new(inner.x, y, inner.width, ch),
                t,
                hits,
                0,
                &TableSpec {
                    list: TCOND,
                    columns: &CCOLS,
                    rows: crow,
                    focused: false,
                    hide_cursor: !(self.focus == Focus::Body && frow < nc),
                    empty: Some("Koşul yok: kapsamdaki her alan adı."),
                    ..Default::default()
                },
                &mut self.tcond_cur,
            );
            y += ch;
        }
        if y < bottom {
            sep(f, y, "Eylemler");
            y += 1;
        }
        const ACOLS: [Column; 7] = [
            Column::new("#", Constraint::Length(3)),
            Column::new("İşlem", Constraint::Length(9)),
            Column::new("Tip", Constraint::Length(5)),
            Column::new("Ad", Constraint::Length(10)),
            Column::new("Hangisi", Constraint::Length(16)),
            Column::new("Yeni değer", Constraint::Fill(1)),
            Column::new("Durum", Constraint::Length(6)),
        ];
        let arow: Vec<Vec<Line>> = r
            .acts
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let row = nc + i;
                vec![
                    cell(row, 0, format!("E{}", i + 1), false),
                    cell(row, 1, a.kind.label_tr().into(), false),
                    cell(
                        row,
                        2,
                        a.rtype.trim().to_ascii_uppercase(),
                        err_of(ChipId::Act(i, ActField::Type)),
                    ),
                    cell(
                        row,
                        3,
                        rule_text::act_name_text(a).0,
                        err_of(ChipId::Act(i, ActField::Name)),
                    ),
                    cell(
                        row,
                        4,
                        match_text(a.sel_mode, &a.sel_value, a.sel_case),
                        err_of(ChipId::Act(i, ActField::Select)),
                    ),
                    cell(
                        row,
                        5,
                        if a.kind == ActKind::Delete {
                            "—".into()
                        } else {
                            a.content.clone()
                        },
                        err_of(ChipId::Act(i, ActField::Content)),
                    ),
                    row_status(RowRef::Act(i)),
                ]
            })
            .collect();
        let ah = (arow.len() as u16 + 1).min(bottom.saturating_sub(y + 2));
        if ah >= 2 {
            self.tact_cur.cursor = frow.saturating_sub(nc);
            table::render(
                f,
                Rect::new(inner.x, y, inner.width, ah),
                t,
                hits,
                0,
                &TableSpec {
                    list: TACT,
                    columns: &ACOLS,
                    rows: arow,
                    focused: false,
                    hide_cursor: !(self.focus == Focus::Body && frow >= nc),
                    empty: Some("Eylem yok: yalnızca rapor."),
                    ..Default::default()
                },
                &mut self.tact_cur,
            );
            y += ah;
        }
        for l in [
            "Hücre = cümledeki parçanın aynısı: Enter aynı pencereyi açar.",
            "Ayrıntı (TTL, proxy, yoksa, birden çoksa…): # sütununda Enter.",
        ] {
            if y >= bottom {
                break;
            }
            f.buffer_mut().set_line(
                inner.x,
                y,
                &Line::from(Span::styled(l, t.tok(Tok::Muted))),
                inner.width,
            );
            y += 1;
        }
    }
}
