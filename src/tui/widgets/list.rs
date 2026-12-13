//! Liste (ratatui `List`): tek ya da iki satirli ogeler (menu, baslangic noktalari, yardim
//! konulari). Secili ogede `▶ ` (`HighlightSpacing::Always`), odakta ters renk.
//!
//! Isabet: her gorunur oge (tum satirlari) `HitTarget::Row{list, index}`, tum alan
//! `HitTarget::Scroll(ScrollId(list.0))`. Klavye/fare: [`ListCursor::handle`].
//! Tasarsa sag sutunda kaydirma cubugu cizilir (liste 1 sutun daralir).

use ratatui::layout::Rect;
use ratatui::text::{Line, Text};
use ratatui::widgets::{HighlightSpacing, List, ListItem, ListState};
use ratatui::Frame;

pub use super::check_list::ListCursor;
use super::scrollbar;
use crate::tui::hit::{HitMap, HitTarget, ListId};
use crate::tui::theme::{Theme, Tok};

/// Liste ogesi: baslik + istege bagli (soluk) aciklama satiri.
#[derive(Debug, Clone, Default)]
pub struct Entry<'a> {
    pub title: Line<'a>,
    pub desc: Option<Line<'a>>,
}

impl<'a> Entry<'a> {
    pub fn new(title: impl Into<Line<'a>>) -> Self {
        Entry {
            title: title.into(),
            desc: None,
        }
    }
    pub fn desc(mut self, d: impl Into<Line<'a>>) -> Self {
        self.desc = Some(d.into());
        self
    }
    fn height(&self) -> u16 {
        1 + u16::from(self.desc.is_some())
    }
}

/// Listeyi cizer; `cur` guncellenir (`view_h` = gorunen oge sayisi).
#[allow(clippy::too_many_arguments)]
pub fn list(
    f: &mut Frame,
    area: Rect,
    t: &Theme,
    hits: &mut HitMap,
    layer: u8,
    id: ListId,
    items: &[Entry],
    cur: &mut ListCursor,
    focused: bool,
) {
    list_with(f, area, t, hits, layer, id, items, cur, focused, true);
}

/// [`list`] + imlec isareti secimi: `active` = klavye su an bu listeyi hareket ettiriyor
/// (`▶`); degilse secili satirda soluk `›` (ekranda tek `▶` kalir).
#[allow(clippy::too_many_arguments)]
pub fn list_with(
    f: &mut Frame,
    area: Rect,
    t: &Theme,
    hits: &mut HitMap,
    layer: u8,
    id: ListId,
    items: &[Entry],
    cur: &mut ListCursor,
    focused: bool,
    active: bool,
) {
    if area.height == 0 || area.width < 4 {
        return;
    }
    let n = items.len();
    cur.clamp(n);
    if cur.cursor < cur.offset {
        cur.offset = cur.cursor;
    }
    let total_h: u16 = items.iter().map(Entry::height).sum();
    let overflow = total_h > area.height;
    let mut larea = area;
    if overflow {
        larea.width -= 1;
    }
    hits.add(area, layer, HitTarget::Scroll(id.scroll_id()));
    let li: Vec<ListItem> = items
        .iter()
        .map(|e| {
            let mut lines = vec![e.title.clone()];
            if let Some(d) = &e.desc {
                let mut d = d.clone();
                d = d.patch_style(t.tok(Tok::Muted));
                lines.push(d);
            }
            ListItem::new(Text::from(lines))
        })
        .collect();
    let hl = if focused {
        t.focus()
    } else {
        ratatui::style::Style::default()
    };
    let w = List::new(li)
        .highlight_symbol(match (active, t.ascii) {
            (true, true) => "> ",
            (true, false) => "▶ ",
            (false, true) => "- ",
            (false, false) => "› ",
        })
        .highlight_spacing(HighlightSpacing::Always)
        .highlight_style(hl);
    let mut st = ListState::default()
        .with_offset(cur.offset)
        .with_selected(if n > 0 { Some(cur.cursor) } else { None });
    f.render_stateful_widget(w, larea, &mut st);
    cur.offset = st.offset();
    // Gorunur ogeler ve isabetler
    let mut y = larea.y;
    let mut shown = 0;
    for (i, e) in items.iter().enumerate().skip(cur.offset) {
        let h = e.height();
        if y + h > larea.y + larea.height {
            break;
        }
        hits.add(
            Rect::new(larea.x, y, larea.width, h),
            layer,
            HitTarget::Row { list: id, index: i },
        );
        y += h;
        shown += 1;
    }
    cur.view_h = shown.max(1);
    if overflow {
        scrollbar::render_in(
            f,
            area,
            t,
            hits,
            layer,
            id.scroll_id(),
            n,
            cur.offset,
            shown,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::widgets::test_util::*;
    use ratatui::style::Modifier;

    #[test]
    fn two_line_entries_and_hits() {
        let t = Theme::default();
        let items: Vec<Entry> = (0..5)
            .map(|i| Entry::new(format!("Öğe {i}")).desc(format!("Açıklama {i}")))
            .collect();
        let mut cur = ListCursor::default();
        let mut hits = HitMap::default();
        let b = draw(40, 6, |f| {
            list(
                f,
                f.area(),
                &t,
                &mut hits,
                0,
                ListId("m"),
                &items,
                &mut cur,
                true,
            )
        });
        assert!(line(&b, 0).starts_with("▶ Öğe 0"), "{}", all(&b));
        assert!(line(&b, 1).starts_with("  Açıklama 0"), "{}", all(&b));
        assert!(b[(2, 0)].modifier.contains(Modifier::REVERSED));
        assert!(b[(2, 3)].modifier.contains(Modifier::DIM));
        assert_eq!(cur.view_h, 3);
        assert_eq!(
            hits.hit_test(5, 3).unwrap().target,
            HitTarget::Row {
                list: ListId("m"),
                index: 1
            }
        );
        assert_eq!(b[(39, 0)].symbol(), "▲", "tasinca kaydirma cubugu");
        // Sona inince offset kayar
        cur.move_by(4, 5);
        let b = draw(40, 6, |f| {
            list(
                f,
                f.area(),
                &t,
                &mut HitMap::default(),
                0,
                ListId("m"),
                &items,
                &mut cur,
                false,
            )
        });
        assert!(all(&b).contains("▶ Öğe 4"), "{}", all(&b));
        assert!(!b[(2, 4)].modifier.contains(Modifier::REVERSED));
    }
}
