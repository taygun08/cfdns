//! "Tüm ayarlar" penceresi: bir koşulun ya da eylemin BÜTÜN alanları (`Table`). Bir satırda
//! `Enter` o ayarın küçük penceresini açar; seçili tür/tipte anlamı olmayan alanlar "Bu eylemde
//! gizli" bölümünde nedenleriyle durur ve yine de ayarlanabilir (kart `✗` gösterir, değer
//! sessizce atılmaz). v1 `cond_form`/`action_form` formlarının yerini alır (satırlar
//! `editor/forms.rs`'ten gelir).

use ratatui::layout::{Constraint, Rect};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::{PopResult, POP_LIST};
use crate::tui::action::Action;
use crate::tui::draft::{ChipId, RowRef};
use crate::tui::hit::HitMap;
use crate::tui::theme::{BorderKind, Theme, Tok};
use crate::tui::widgets::check_list::{ListCursor, ListEvent};
use crate::tui::widgets::popup::{self, Place, PopupSpec};
use crate::tui::widgets::table::{self, Column, TableSpec};

/// Ayar satırı.
#[derive(Debug, Clone)]
pub struct SetRow {
    pub label: String,
    pub value: String,
    pub desc: String,
    pub chip: ChipId,
    /// `Some(neden)`: bu tür/tipte anlamı yok ("Bu eylemde gizli").
    pub hidden: Option<String>,
    pub error: bool,
}

#[derive(Debug, Clone)]
pub struct SettingsPop {
    pub rule: usize,
    pub row: RowRef,
    pub title: String,
    pub rows: Vec<SetRow>,
    pub cur: ListCursor,
    /// Alt satır (desene uyan örnek adlar vb.).
    pub foot: Vec<String>,
}

impl SettingsPop {
    /// Görünüş sırası: önce kullanılanlar, sonra gizliler.
    pub fn ordered(&self) -> Vec<&SetRow> {
        let mut v: Vec<&SetRow> = self.rows.iter().filter(|r| r.hidden.is_none()).collect();
        v.extend(self.rows.iter().filter(|r| r.hidden.is_some()));
        v
    }

    pub fn selected_chip(&self) -> Option<ChipId> {
        self.ordered().get(self.cur.cursor).map(|r| r.chip)
    }

    pub fn handle(&mut self, act: &Action) -> PopResult {
        let n = self.rows.len();
        if matches!(act, Action::FocusNext) {
            self.cur.move_by(1, n);
            return PopResult::Stay;
        }
        if matches!(act, Action::FocusPrev) {
            self.cur.move_by(-1, n);
            return PopResult::Stay;
        }
        match self.cur.handle(act, POP_LIST, n) {
            ListEvent::Activate(_) | ListEvent::Toggle(_) => PopResult::Done,
            _ => PopResult::Stay,
        }
    }

    /// Pencere boyutu (genişlik, yükseklik) — `render` ile aynı hesap.
    pub fn size(&self, area: Rect) -> (u16, u16) {
        let wide = area.width >= 110;
        let w: u16 = if wide { 96 } else { 78 };
        let n = self.rows.len() as u16;
        let hidden = self.rows.iter().any(|r| r.hidden.is_some());
        (
            w,
            (n + 3 + u16::from(hidden) + self.foot.len() as u16).min(area.height),
        )
    }

    pub fn render(&mut self, f: &mut Frame, area: Rect, t: &Theme, hits: &mut HitMap) {
        let (w, h) = self.size(area);
        let foot = Line::from(Span::styled("Enter ayarla · Esc kapat", t.tok(Tok::Muted)));
        let inner = popup::render(
            f,
            area,
            t,
            hits,
            2,
            &PopupSpec {
                title: &self.title,
                w,
                h,
                kind: BorderKind::Info,
                place: Place::Center,
                dim: true,
                bottom: &[],
                bottom_right: Some(foot),
            },
        );
        const COLS: [Column; 3] = [
            Column::new("Ayar", Constraint::Length(20)),
            Column::new("Değer", Constraint::Length(26)),
            Column::new("Açıklama", Constraint::Fill(1)),
        ];
        let ordered: Vec<SetRow> = self.ordered().into_iter().cloned().collect();
        let first_hidden = ordered.iter().position(|r| r.hidden.is_some());
        let rows: Vec<Vec<Line>> = ordered
            .iter()
            .map(|r| {
                let vst = if r.error {
                    t.danger()
                } else if r.hidden.is_some() {
                    t.tok(Tok::Muted)
                } else {
                    t.tok(Tok::Chip)
                };
                let val = if r.error {
                    format!("[{}] {}", r.value, t.g.err)
                } else {
                    format!("[{}]", r.value)
                };
                let desc = match &r.hidden {
                    Some(why) => format!("gizli: {why}"),
                    None => r.desc.clone(),
                };
                vec![
                    Line::raw(r.label.clone()),
                    Line::from(Span::styled(val, vst)),
                    Line::from(Span::styled(desc, t.tok(Tok::Muted))),
                ]
            })
            .collect();
        let row_style = ordered
            .iter()
            .map(|r| {
                if r.hidden.is_some() {
                    t.tok(Tok::Muted)
                } else {
                    Default::default()
                }
            })
            .collect();
        let th = inner.height.saturating_sub(self.foot.len() as u16);
        table::render(
            f,
            Rect::new(inner.x, inner.y, inner.width, th),
            t,
            hits,
            2,
            &TableSpec {
                list: POP_LIST,
                columns: &COLS,
                rows,
                row_style,
                focused: true,
                empty: Some("Ayar yok."),
                ..Default::default()
            },
            &mut self.cur,
        );
        let _ = first_hidden;
        for (i, l) in self.foot.iter().enumerate() {
            super::put(
                f,
                inner,
                th + i as u16,
                Line::from(Span::styled(l.clone(), t.tok(Tok::Muted))),
            );
        }
    }
}
