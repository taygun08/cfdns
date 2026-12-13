//! Imlecli (▶), isteğe bağlı onay kutulu (`[x]`/`[ ]`/`—`) liste.
//!
//! Satir tamami `HitTarget::Row`, kutu ayri `HitTarget::Check` hedefidir. Gorunur satirlar
//! kaydirma ofsetiyle kaydedilir. Klavye/fare icin [`ListCursor::handle`] yardimcisi.

use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::tui::action::Action;
use crate::tui::hit::{HitMap, HitTarget, ListId, ScrollId};
use crate::tui::theme::Theme;

/// Liste satiri.
#[derive(Debug, Clone, Default)]
pub struct ListRow {
    /// Satir metni (sutunlar onceden hizalanmis).
    pub text: String,
    /// `Some(true)` `[x]`, `Some(false)` `[ ]`, `None` kutu yok (`check_col` acikken `  —`).
    pub check: Option<bool>,
    pub style: Style,
}

impl ListRow {
    pub fn new(text: impl Into<String>) -> Self {
        ListRow {
            text: text.into(),
            ..Default::default()
        }
    }
    pub fn check(mut self, c: Option<bool>) -> Self {
        self.check = c;
        self
    }
    pub fn style(mut self, s: Style) -> Self {
        self.style = s;
        self
    }
}

/// Imlec + kaydirma durumu.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ListCursor {
    pub cursor: usize,
    pub offset: usize,
    /// Son cizimdeki gorunur satir sayisi (sayfa hareketi icin).
    pub view_h: usize,
}

/// `ListCursor::handle` sonucu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListEvent {
    None,
    Moved,
    /// Space ya da kutuya tik.
    Toggle(usize),
    /// Enter ya da odakli satira ikinci tik.
    Activate(usize),
    Scrolled,
}

impl ListCursor {
    pub fn clamp(&mut self, len: usize) {
        if len == 0 {
            self.cursor = 0;
            self.offset = 0;
            return;
        }
        self.cursor = self.cursor.min(len - 1);
        self.offset = self.offset.min(len - 1);
    }

    pub fn move_by(&mut self, delta: isize, len: usize) {
        if len == 0 {
            self.cursor = 0;
            return;
        }
        let c = self.cursor as isize + delta;
        self.cursor = c.clamp(0, len as isize - 1) as usize;
        self.ensure_visible();
    }

    /// Imleci gorunur tutar.
    pub fn ensure_visible(&mut self) {
        let h = self.view_h.max(1);
        if self.cursor < self.offset {
            self.offset = self.cursor;
        } else if self.cursor >= self.offset + h {
            self.offset = self.cursor + 1 - h;
        }
    }

    /// Tekerlek: imleci degistirmeden kaydirir; imlec gorunur alan disina duserse en yakin
    /// gorunur satira cekilir.
    pub fn scroll(&mut self, lines: i16, len: usize) {
        let h = self.view_h.max(1);
        let max_off = len.saturating_sub(h);
        let o = self.offset as isize + lines as isize;
        self.offset = o.clamp(0, max_off as isize) as usize;
        if self.cursor < self.offset {
            self.cursor = self.offset;
        } else if self.cursor >= self.offset + h {
            self.cursor = (self.offset + h - 1).min(len.saturating_sub(1));
        }
    }

    /// Ortak liste davranisi: ↑↓ PgUp/PgDn Home/End, Space, Enter, satir/kutu tiklamasi, tekerlek.
    pub fn handle(&mut self, act: &Action, list: ListId, len: usize) -> ListEvent {
        let page = self.view_h.max(1) as isize;
        match act {
            Action::Up => self.move_by(-1, len),
            Action::Down => self.move_by(1, len),
            Action::PageUp => self.move_by(-page, len),
            Action::PageDown => self.move_by(page, len),
            Action::Home => self.move_by(-(len as isize), len),
            Action::End => self.move_by(len as isize, len),
            Action::Toggle if len > 0 => return ListEvent::Toggle(self.cursor),
            Action::Activate if len > 0 => return ListEvent::Activate(self.cursor),
            Action::Click {
                target: HitTarget::Row { list: l, index },
                repeat,
            } if *l == list && *index < len => {
                let again = *repeat && self.cursor == *index;
                self.cursor = *index;
                return if again {
                    ListEvent::Activate(*index)
                } else {
                    ListEvent::Moved
                };
            }
            Action::Click {
                target: HitTarget::Check { list: l, index },
                ..
            } if *l == list && *index < len => {
                self.cursor = *index;
                return ListEvent::Toggle(*index);
            }
            Action::Scroll { target, lines }
                if target.is_none() || *target == Some(ScrollId(list.0)) =>
            {
                self.scroll(*lines, len);
                return ListEvent::Scrolled;
            }
            _ => return ListEvent::None,
        }
        ListEvent::Moved
    }
}

/// Listeyi cizer. `focused`: imlec satiri ters renk (degilse yalniz `▶`).
#[allow(clippy::too_many_arguments)]
pub fn render(
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    hits: &mut HitMap,
    layer: u8,
    list: ListId,
    rows: &[ListRow],
    st: &mut ListCursor,
    focused: bool,
) {
    st.view_h = area.height as usize;
    st.clamp(rows.len());
    st.ensure_visible();
    // Pencere buyuyunce (ya da liste kisalinca) ustte gizli satir kalip altta bos alan
    // olusmasin: gorunur alan dolabiliyorsa ofset geri cekilir.
    st.offset = st
        .offset
        .min(rows.len().saturating_sub(area.height as usize));
    if area.height == 0 {
        return;
    }
    hits.add(area, layer, HitTarget::Scroll(ScrollId(list.0)));
    let has_check = rows.iter().any(|r| r.check.is_some());
    for (vis, (i, r)) in rows
        .iter()
        .enumerate()
        .skip(st.offset)
        .take(area.height as usize)
        .enumerate()
    {
        let y = area.y + vis as u16;
        let rr = Rect::new(area.x, y, area.width, 1);
        let cur = i == st.cursor;
        let mut spans = vec![Span::raw(if cur {
            format!("{} ", theme.g.cursor)
        } else {
            "  ".into()
        })];
        if has_check {
            spans.push(Span::raw(match r.check {
                Some(true) => "[x] ".to_string(),
                Some(false) => "[ ] ".to_string(),
                None => " —  ".to_string(),
            }));
        }
        spans.push(Span::styled(r.text.clone(), r.style));
        let mut line = Line::from(spans);
        if cur && focused {
            line = line.patch_style(theme.selected());
        }
        f.buffer_mut().set_line(rr.x, rr.y, &line, rr.width);
        hits.add(rr, layer, HitTarget::Row { list, index: i });
        if has_check && r.check.is_some() {
            hits.add(
                Rect::new(area.x + 2, y, 3.min(area.width.saturating_sub(2)), 1),
                layer,
                HitTarget::Check { list, index: i },
            );
        }
    }
    // Kirpilan satir varsa kenarda gosterge: "↑ 2 satır daha" / "↓ 3 satır daha (tekerlek/↓)".
    let h = area.height as usize;
    let above = st.offset;
    let below = rows.len().saturating_sub(st.offset + h);
    let mark = |f: &mut Frame, y: u16, t: String| {
        let w = super::width_of(&t).min(area.width);
        f.buffer_mut().set_span(
            area.x + area.width - w,
            y,
            &Span::styled(t, theme.bold()),
            w,
        );
    };
    if below > 0 {
        mark(
            f,
            area.y + area.height - 1,
            format!(" ↓ {below} satır daha (↓/tekerlek) "),
        );
    }
    if above > 0 && (h > 1 || below == 0) {
        mark(f, area.y, format!(" ↑ {above} satır daha "));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn draw(rows: &[ListRow], st: &mut ListCursor, w: u16, h: u16) -> String {
        let mut hits = HitMap::default();
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| {
            render(
                f,
                f.area(),
                &Theme::default(),
                &mut hits,
                0,
                ListId("t"),
                rows,
                st,
                true,
            )
        })
        .unwrap();
        let buf = term.backend().buffer().clone();
        (0..h)
            .map(|y| {
                (0..w)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn hidden_rows_are_announced_and_grow_refills() {
        let rows: Vec<ListRow> = (0..7).map(|i| ListRow::new(format!("alan{i}"))).collect();
        let mut st = ListCursor::default();
        // 4 satırlık alanda 7 satır: altta gösterge
        let s = draw(&rows, &mut st, 40, 4);
        assert!(s.contains("↓ 3 satır daha"), "{s}");
        // sona in: üstte gösterge
        st.move_by(10, rows.len());
        let s = draw(&rows, &mut st, 40, 4);
        assert!(s.contains("↑ 3 satır daha"), "{s}");
        assert_eq!(st.offset, 3);
        // pencere büyüdü (12 satır): ofset geri çekilir, üstte gizli satır kalmaz
        let s = draw(&rows, &mut st, 40, 12);
        assert_eq!(st.offset, 0, "{s}");
        assert!(s.contains("alan0"), "{s}");
        assert!(!s.contains("satır daha"), "{s}");
    }

    #[test]
    fn list_scrolls_registers_rows_and_checks() {
        let rows: Vec<ListRow> = (0..10)
            .map(|i| ListRow::new(format!("satir {i}")).check(Some(i % 2 == 0)))
            .collect();
        let mut st = ListCursor::default();
        let mut hits = HitMap::default();
        let mut term = Terminal::new(TestBackend::new(30, 4)).unwrap();
        let l = ListId("t");
        st.move_by(6, rows.len()); // view_h=0 iken: 1 satir varsayilir
        term.draw(|f| {
            render(
                f,
                f.area(),
                &Theme::default(),
                &mut hits,
                0,
                l,
                &rows,
                &mut st,
                true,
            )
        })
        .unwrap();
        assert!(st.offset <= 6 && 6 < st.offset + 4);
        let buf = term.backend().buffer().clone();
        let all: String = (0..4)
            .map(|y| {
                (0..30)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(all.contains("▶ [x] satir 6"), "{all}");
        // kutuya tik = Toggle, satira tik = Moved, ikinci tik = Activate
        let y = (6 - st.offset) as u16;
        let h = hits.hit_test(3, y).unwrap().target;
        assert_eq!(h, HitTarget::Check { list: l, index: 6 });
        let r = HitTarget::Row { list: l, index: 7 };
        assert_eq!(
            st.handle(
                &Action::Click {
                    target: r,
                    repeat: false
                },
                l,
                10
            ),
            ListEvent::Moved
        );
        assert_eq!(
            st.handle(
                &Action::Click {
                    target: r,
                    repeat: true
                },
                l,
                10
            ),
            ListEvent::Activate(7)
        );
        // tekerlek imleci gorunur alana ceker
        st.scroll(-10, 10);
        assert_eq!(st.offset, 0);
        assert!(st.cursor < 4);
        assert_eq!(
            st.handle(&Action::Toggle, l, 10),
            ListEvent::Toggle(st.cursor)
        );
    }
}
