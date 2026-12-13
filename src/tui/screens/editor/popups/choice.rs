//! Sabit seçimli pencere: nicelik, bağlaç, eylem türü, yoksa, birden çoksa, tekrar, satır menüsü
//! (katman 1, parçanın altında) ve başlangıç noktası listesi (katman 2, ortada).

use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::{put, PopResult, POP_LIST};
use crate::tui::action::Action;
use crate::tui::draft::{ChipId, RowRef};
use crate::tui::hit::HitMap;
use crate::tui::theme::{BorderKind, Theme, Tok};
use crate::tui::widgets::check_list::{ListCursor, ListEvent};
use crate::tui::widgets::list::{self, Entry};
use crate::tui::widgets::popup::{self, Place, PopupSpec};
use crate::tui::widgets::width_of;

/// Seçimin hedefi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceTarget {
    /// Kuralın parçası (rule = 0 tabanlı kural).
    Chip { rule: usize, chip: ChipId },
    /// Satır menüsü `[…]`.
    Menu { rule: usize, row: RowRef },
    /// Kural ekle: başlangıç noktası (son öğe "Seçili kuralı çoğalt" olabilir).
    Start,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub title: String,
    pub desc: String,
    pub danger: bool,
}

impl Item {
    pub fn new(title: impl Into<String>, desc: impl Into<String>) -> Self {
        Item {
            title: title.into(),
            desc: desc.into(),
            danger: false,
        }
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

#[derive(Debug, Clone)]
pub struct Choice {
    pub target: ChoiceTarget,
    pub title: String,
    /// Listenin üstündeki satır (`@ adlı A kayıtlarından …`).
    pub lead: Option<String>,
    pub items: Vec<Item>,
    pub cur: ListCursor,
    /// Listenin altındaki açıklama satırları.
    pub notes: Vec<String>,
    /// `Some`: parçanın altında katman 1; `None`: ortada katman 2.
    pub anchor: Option<Rect>,
    /// Sağ alt kenar metni.
    pub foot: &'static str,
}

impl Choice {
    pub fn new(
        target: ChoiceTarget,
        title: impl Into<String>,
        items: Vec<Item>,
        sel: usize,
    ) -> Self {
        Choice {
            target,
            title: title.into(),
            lead: None,
            cur: ListCursor {
                cursor: sel.min(items.len().saturating_sub(1)),
                ..Default::default()
            },
            items,
            notes: vec![],
            anchor: None,
            foot: "Enter seç · Esc kapat",
        }
    }

    pub fn selected(&self) -> usize {
        self.cur.cursor
    }

    pub fn size(&self) -> (u16, u16) {
        let tw = self
            .items
            .iter()
            .map(|i| width_of(&i.title))
            .max()
            .unwrap_or(0);
        let dw = self
            .items
            .iter()
            .map(|i| width_of(&i.desc))
            .max()
            .unwrap_or(0);
        let nw = self.notes.iter().map(|n| width_of(n)).max().unwrap_or(0);
        let lw = self.lead.as_deref().map(width_of).unwrap_or(0);
        let inner = (tw + 3 + dw + 2)
            .max(nw)
            .max(lw)
            .max(width_of(&self.title) + 4);
        let w = (inner + 4).clamp(36, 78);
        let h =
            self.items.len() as u16 + self.notes.len() as u16 + u16::from(self.lead.is_some()) + 2;
        (w, h)
    }

    pub fn render(&mut self, f: &mut Frame, area: Rect, t: &Theme, hits: &mut HitMap) {
        let (w, h) = self.size();
        let layer = if self.anchor.is_some() { 1 } else { 2 };
        let foot = Line::from(Span::styled(self.foot, t.tok(Tok::Muted)));
        let inner = popup::render(
            f,
            area,
            t,
            hits,
            layer,
            &PopupSpec {
                title: &self.title,
                w,
                h,
                kind: BorderKind::Info,
                place: match self.anchor {
                    Some(r) => Place::Below(r),
                    None => Place::Center,
                },
                dim: self.anchor.is_none(),
                bottom: &[],
                bottom_right: Some(foot),
            },
        );
        let mut y = 0u16;
        if let Some(l) = &self.lead {
            put(f, inner, 0, Line::raw(l.clone()));
            y = 1;
        }
        let tw = self
            .items
            .iter()
            .map(|i| width_of(&i.title))
            .max()
            .unwrap_or(0) as usize;
        let entries: Vec<Entry> = self
            .items
            .iter()
            .map(|i| {
                let pad = tw.saturating_sub(width_of(&i.title) as usize) + 3;
                let tst = if i.danger { t.danger() } else { t.base() };
                Entry::new(Line::from(vec![
                    Span::styled(i.title.clone(), tst),
                    Span::raw(" ".repeat(pad)),
                    Span::styled(i.desc.clone(), t.tok(Tok::Muted)),
                ]))
            })
            .collect();
        let n = self.items.len() as u16;
        let la = Rect::new(
            inner.x,
            inner.y + y,
            inner.width,
            n.min(
                inner
                    .height
                    .saturating_sub(y + self.notes.len() as u16)
                    .max(1),
            ),
        );
        list::list(
            f,
            la,
            t,
            hits,
            layer,
            POP_LIST,
            &entries,
            &mut self.cur,
            true,
        );
        let ny = y + la.height;
        for (i, note) in self.notes.iter().enumerate() {
            put(
                f,
                inner,
                ny + i as u16,
                Line::from(Span::styled(note.clone(), t.tok(Tok::Muted))),
            );
        }
    }

    pub fn handle(&mut self, act: &Action) -> PopResult {
        let n = self.items.len();
        match act {
            Action::Activate => return PopResult::Done,
            Action::Left | Action::Right | Action::FocusNext | Action::FocusPrev => {
                let fwd = matches!(act, Action::Right | Action::FocusNext);
                if n > 0 {
                    self.cur.cursor = if fwd {
                        (self.cur.cursor + 1) % n
                    } else {
                        (self.cur.cursor + n - 1) % n
                    };
                }
                return PopResult::Stay;
            }
            _ => {}
        }
        match self.cur.handle(act, POP_LIST, n) {
            ListEvent::Activate(_) => PopResult::Done,
            ListEvent::Toggle(_) => PopResult::Done,
            _ => PopResult::Stay,
        }
    }
}
