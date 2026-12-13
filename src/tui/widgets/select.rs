//! Acilir liste `[ Değer ▾]`. Enter/Space/tik acar (katman 1), harf yazinca suzer, Enter secer,
//! Esc kapatir. Acikken ekran tum eylemleri once [`SelectState::handle`]'a vermelidir.

use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::widgets::Clear;
use ratatui::Frame;

use super::width_of;
use crate::tui::action::Action;
use crate::tui::hit::{FieldId, HitMap, HitTarget, ListId};
use crate::tui::theme::{BorderKind, Theme};
use crossterm::event::KeyCode;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SelectState {
    pub options: Vec<String>,
    pub selected: usize,
    pub open: bool,
    /// Acikken yazilan suzgec.
    pub filter: String,
    /// Suzulmus listedeki imlec.
    pub cursor: usize,
}

/// `handle` sonucu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectEvent {
    /// Eylem acilir listeye ait degildi.
    Ignored,
    /// Islendi (durum degisti ya da yutuldu).
    Consumed,
    /// Yeni deger secildi.
    Changed,
}

impl SelectState {
    pub fn new(options: Vec<String>, selected: usize) -> Self {
        SelectState {
            selected: selected.min(options.len().saturating_sub(1)),
            options,
            ..Default::default()
        }
    }

    pub fn value(&self) -> Option<&str> {
        self.options.get(self.selected).map(String::as_str)
    }

    /// Suzgece uyan (indeks, metin) listesi.
    pub fn filtered(&self) -> Vec<(usize, &str)> {
        let f = self.filter.to_lowercase();
        self.options
            .iter()
            .enumerate()
            .filter(|(_, o)| f.is_empty() || o.to_lowercase().contains(&f))
            .map(|(i, o)| (i, o.as_str()))
            .collect()
    }

    pub fn open(&mut self) {
        self.open = true;
        self.filter.clear();
        self.cursor = self
            .filtered()
            .iter()
            .position(|(i, _)| *i == self.selected)
            .unwrap_or(0);
    }

    /// `id`: kapali kutunun alan kimligi (acik listenin satirlari `ListId(id.0)`).
    pub fn handle(&mut self, act: &Action, id: FieldId) -> SelectEvent {
        let list = ListId(id.0);
        if !self.open {
            return match act {
                Action::Click {
                    target: HitTarget::Field(f),
                    ..
                } if *f == id => {
                    self.open();
                    SelectEvent::Consumed
                }
                _ => SelectEvent::Ignored,
            };
        }
        let n = self.filtered().len();
        match act {
            Action::Up => self.cursor = self.cursor.saturating_sub(1),
            Action::Down => {
                if self.cursor + 1 < n {
                    self.cursor += 1
                }
            }
            Action::Back => {
                self.open = false;
            }
            Action::Activate | Action::Toggle => return self.pick(self.cursor),
            Action::Click {
                target: HitTarget::Row { list: l, index },
                ..
            } if *l == list => return self.pick(*index),
            Action::Input(k) => match k.code {
                KeyCode::Char(c) => {
                    self.filter.push(c);
                    self.cursor = 0;
                }
                KeyCode::Backspace => {
                    self.filter.pop();
                    self.cursor = 0;
                }
                _ => {}
            },
            _ => {}
        }
        SelectEvent::Consumed
    }

    fn pick(&mut self, filtered_idx: usize) -> SelectEvent {
        let picked = self.filtered().get(filtered_idx).map(|(i, _)| *i);
        self.open = false;
        match picked {
            Some(i) if i != self.selected => {
                self.selected = i;
                SelectEvent::Changed
            }
            _ => SelectEvent::Consumed,
        }
    }
}

/// Kapali kutuyu cizer; acik ise acilir listeyi (katman 1) de altina cizer. Donus: kutu genisligi.
#[allow(clippy::too_many_arguments)]
pub fn render(
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    hits: &mut HitMap,
    id: FieldId,
    st: &SelectState,
    w: u16,
    focused: bool,
    enabled: bool,
) -> u16 {
    let v = st.value().unwrap_or("");
    let text = format!(
        "[ {} {}]",
        super::super::text::pad(v, w as usize),
        theme.g.dropdown
    );
    let tw = width_of(&text).min(area.width);
    let style = if !enabled {
        theme.dim()
    } else if focused {
        theme.focus()
    } else {
        theme.base()
    };
    let t: String = text.chars().take(tw as usize).collect();
    f.buffer_mut()
        .set_span(area.x, area.y, &Span::styled(t, style), tw);
    hits.push(
        Rect::new(area.x, area.y, tw, 1),
        0,
        HitTarget::Field(id),
        enabled,
    );
    if st.open && enabled {
        let items = st.filtered();
        let screen = f.area();
        let h = (items.len() as u16 + 2).clamp(3, 10);
        let y = if area.y + 1 + h <= screen.y + screen.height {
            area.y + 1
        } else {
            area.y.saturating_sub(h)
        };
        let pw = tw.max(12).min(screen.width.saturating_sub(area.x));
        let pr = Rect::new(area.x, y, pw, h);
        f.render_widget(Clear, pr);
        let title = if st.filter.is_empty() {
            String::new()
        } else {
            format!(" {} ", st.filter)
        };
        let block = theme.block(BorderKind::Focus).title(title);
        let inner = block.inner(pr);
        f.render_widget(block, pr);
        let skip = st
            .cursor
            .saturating_sub(inner.height.saturating_sub(1) as usize);
        for (row, (vi, (_, o))) in items.iter().enumerate().skip(skip).enumerate() {
            if row as u16 >= inner.height {
                break;
            }
            let r = Rect::new(inner.x, inner.y + row as u16, inner.width, 1);
            let s = if vi == st.cursor {
                theme.focus()
            } else {
                theme.base()
            };
            f.buffer_mut()
                .set_span(r.x, r.y, &Span::styled(o.to_string(), s), r.width);
            hits.add(
                r,
                1,
                HitTarget::Row {
                    list: ListId(id.0),
                    index: vi,
                },
            );
        }
    }
    tw
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEvent, KeyModifiers};

    #[test]
    fn select_filters_and_picks() {
        let id = FieldId("tip");
        let mut s = SelectState::new(vec!["A".into(), "MX".into(), "TXT".into()], 0);
        assert_eq!(s.handle(&Action::Down, id), SelectEvent::Ignored);
        s.handle(
            &Action::Click {
                target: HitTarget::Field(id),
                repeat: false,
            },
            id,
        );
        assert!(s.open);
        s.handle(
            &Action::Input(KeyEvent::new(KeyCode::Char('t'), KeyModifiers::NONE)),
            id,
        );
        assert_eq!(s.filtered().len(), 1);
        assert_eq!(s.handle(&Action::Activate, id), SelectEvent::Changed);
        assert_eq!(s.value(), Some("TXT"));
        assert!(!s.open);
    }
}
