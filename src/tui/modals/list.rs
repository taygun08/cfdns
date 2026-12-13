//! Kaydirilabilir liste penceresi (W-ALANLISTE, uyari listesi, teknik JSON) + `[> Kapat <]`.

use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::Frame;

use super::{theme_of, Dialog, DialogButton, LAYER};
use crate::tui::action::{Action, ListSpec, ModalResult};
use crate::tui::app::App;
use crate::tui::hit::{HitMap, HitTarget, ScrollId};
use crate::tui::screen::Modal;
use crate::tui::text::{engine_text_tr, wrap_text};

pub struct ListModal {
    items: Vec<String>,
    /// Son cizimdeki sarilmis satirlar (uzun satirlar kesilmez, alt satira sarilir).
    lines: Vec<String>,
    dlg: Dialog,
    scroll: usize,
    view_h: usize,
}

pub fn modal(spec: ListSpec) -> ListModal {
    let mut dlg = Dialog::new(
        spec.title,
        vec![],
        vec![DialogButton::new("close", "Kapat")],
        0,
    );
    dlg.width = 76;
    ListModal {
        items: spec.items.iter().map(|s| engine_text_tr(s)).collect(),
        lines: vec![],
        dlg,
        scroll: 0,
        view_h: 1,
    }
}

impl Modal for ListModal {
    fn id(&self) -> &'static str {
        "list"
    }
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let inner_w = self.dlg.width.min(area.width).saturating_sub(4) as usize;
        self.lines = self
            .items
            .iter()
            .flat_map(|it| {
                if it.is_empty() {
                    vec![String::new()]
                } else {
                    wrap_text(it, inner_w.max(10))
                }
            })
            .collect();
        let n = self.lines.len();
        let want = (n as u16).clamp(1, area.height.saturating_sub(6).max(1));
        let (_, r) = self.dlg.render_with(f, area, &theme, hits, want + 1);
        self.view_h = (r.height.saturating_sub(1)).max(1) as usize;
        let max = n.saturating_sub(self.view_h);
        self.scroll = self.scroll.min(max);
        for (i, it) in self
            .lines
            .iter()
            .skip(self.scroll)
            .take(self.view_h)
            .enumerate()
        {
            let st = if it.trim_start().starts_with(theme.g.warn) {
                theme.warn()
            } else {
                theme.base()
            };
            f.buffer_mut().set_line(
                r.x + 1,
                r.y + i as u16,
                &Line::styled(it.clone(), st),
                r.width.saturating_sub(1),
            );
        }
        if n > self.view_h {
            let more = format!(
                "{}–{} / {} satır (↑↓ ya da tekerlekle kaydırın)",
                self.scroll + 1,
                (self.scroll + self.view_h).min(n),
                n
            );
            f.buffer_mut().set_line(
                r.x + 1,
                r.y + self.view_h as u16,
                &Line::styled(more, theme.dim()),
                r.width.saturating_sub(1),
            );
        }
        hits.add(r, LAYER, HitTarget::Scroll(ScrollId("modal.list")));
    }
    fn on_action(&mut self, act: &Action, _app: &mut App) -> ModalResult {
        let max = self.lines.len().saturating_sub(self.view_h);
        match act {
            Action::Up => self.scroll = self.scroll.saturating_sub(1),
            Action::Down => self.scroll = (self.scroll + 1).min(max),
            Action::PageUp => self.scroll = self.scroll.saturating_sub(self.view_h),
            Action::PageDown => self.scroll = (self.scroll + self.view_h).min(max),
            Action::Scroll { lines, .. } => {
                self.scroll =
                    (self.scroll as isize + *lines as isize).clamp(0, max as isize) as usize
            }
            _ => {
                if self.dlg.handle(act).is_some() {
                    return ModalResult::Close;
                }
            }
        }
        ModalResult::Stay
    }
}
