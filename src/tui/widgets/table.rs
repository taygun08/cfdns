//! Tablo (ratatui `Table`): baslik satiri (`Tok::Header`), zebra (yalniz zengin kipte),
//! secili satirda `▶ ` (`HighlightSpacing::Always`: sutunlar kaymaz), odakta ters renk,
//! istege bagli onay kutusu sutunu (`[x]`/`[ ]`/` — `), bos durum metni, kaydirma cubugu.
//!
//! Isabet: her gorunur satir `HitTarget::Row{list, index}`, kutu `HitTarget::Check{list, index}`,
//! tum alan `HitTarget::Scroll(ScrollId(list.0))` (tekerlek). Klavye/fare davranisi icin
//! [`ListCursor::handle`] kullanilir (v1 `check_list` ile ayni). Kaydirma cubugu kimligi de
//! `ScrollId(list.0)`'dir; boylece `ListCursor::handle` tekerlek ve `▲/▼` adimlarini alir.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, HighlightSpacing, Row, Table, TableState};
use ratatui::Frame;

pub use super::check_list::{ListCursor, ListEvent};
use super::scrollbar;
use crate::tui::hit::{HitMap, HitTarget, ListId};
use crate::tui::text::wrap_text;
use crate::tui::theme::{Theme, Tok};

/// Sutun: baslik + genislik kisiti (`Length`, `Min`, `Fill`, `Percentage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Column {
    pub title: &'static str,
    pub width: Constraint,
}

impl Column {
    pub const fn new(title: &'static str, width: Constraint) -> Self {
        Column { title, width }
    }
}

/// Kaydirma cubugunun yeri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollbarAt {
    /// Cizilmez (konum yine alt baslikta yazilabilir).
    Off,
    /// Tablonun en sag sutunu (tasarsa tablo 1 sutun daralir).
    #[default]
    Inside,
    /// Verilen dis dikdortgenin (panelin) sag kenari, koseler arasi.
    Border(Rect),
}

/// Tablo tanimi.
#[derive(Debug, Clone, Default)]
pub struct TableSpec<'a> {
    pub list: ListId,
    pub columns: &'a [Column],
    /// Satir hucreleri (sutun sayisi kadar). Hucre bir `Line`; `"metin".into()`,
    /// `Line::from(Span::styled(..))` ya da cok parcali `Line::from(vec![..])` olabilir.
    pub rows: Vec<Vec<Line<'a>>>,
    /// Satir stilleri (eksikse varsayilan). Zebra bunlarin ustune eklenir.
    pub row_style: Vec<Style>,
    /// `Some`: ilk sutun onay kutusu (`Seç`): `Some(true)` `[x]`, `Some(false)` `[ ]`, `None` ` — `.
    pub check: Option<Vec<Option<bool>>>,
    /// Klavye odagi bu tabloda mi? (secili satir ters renk; degilse yalniz `▶`.)
    pub focused: bool,
    /// Imlec isareti (`▶`) hic cizilmesin (klavyenin su an hareket ettirmedigi tablo; ekranda
    /// tek `▶` kalsin).
    pub hide_cursor: bool,
    pub scrollbar: ScrollbarAt,
    /// Satir yokken baslik altinda gosterilen metin (zorunlu: bos cerceve birakilmaz).
    pub empty: Option<&'a str>,
}

/// Onay kutusu sutun genisligi ve basligi.
pub const CHECK_W: u16 = 3;
pub const CHECK_TITLE: &str = "Seç";

/// Tabloyu cizer; `cur` (imlec/ofset/gorunur satir) guncellenir.
pub fn render(
    f: &mut Frame,
    area: Rect,
    t: &Theme,
    hits: &mut HitMap,
    layer: u8,
    spec: &TableSpec,
    cur: &mut ListCursor,
) {
    if area.height == 0 || area.width < 4 {
        return;
    }
    let len = spec.rows.len();
    let view = area.height.saturating_sub(1) as usize;
    cur.view_h = view;
    cur.clamp(len);
    cur.ensure_visible();
    cur.offset = cur.offset.min(len.saturating_sub(view));
    let overflow = len > view;
    let mut tarea = area;
    if overflow && spec.scrollbar == ScrollbarAt::Inside {
        tarea.width -= 1;
    }
    hits.add(area, layer, HitTarget::Scroll(spec.list.scroll_id()));

    let has_check = spec.check.is_some();
    let mut widths: Vec<Constraint> = vec![];
    let mut header: Vec<Cell> = vec![];
    if has_check {
        widths.push(Constraint::Length(CHECK_W));
        header.push(Cell::from(CHECK_TITLE));
    }
    for c in spec.columns {
        widths.push(c.width);
        header.push(Cell::from(c.title));
    }
    // Sutun genislikleri (ratatui ile ayni hesap): sigmayan hucre `…` ile kisaltilir, bitisik
    // sutunla kaynasmaz.
    let sel_w = (t.g.cursor.chars().count() + 1) as u16;
    let [_, cols_area] = Layout::horizontal([Constraint::Length(sel_w), Constraint::Fill(0)])
        .areas(Rect::new(0, 0, tarea.width, 1));
    let col_rects = Layout::horizontal(widths.clone())
        .spacing(1)
        .split(cols_area);
    let off = usize::from(has_check);
    let fit = |l: &Line<'_>, w: u16| -> Line<'static> {
        let w = w as usize;
        if l.width() <= w || w == 0 {
            let spans: Vec<Span<'static>> = l
                .spans
                .iter()
                .map(|s| Span::styled(s.content.to_string(), s.style))
                .collect();
            return Line::from(spans).style(l.style);
        }
        let mut out: Vec<Span<'static>> = vec![];
        let mut left = w.saturating_sub(1);
        for sp in &l.spans {
            if left == 0 {
                break;
            }
            let txt: String = sp.content.chars().take(left).collect();
            left -= txt.chars().count();
            out.push(Span::styled(txt, sp.style));
        }
        let last = l.spans.last().map(|s| s.style).unwrap_or_default();
        out.push(Span::styled("…", last));
        Line::from(out).style(l.style)
    };
    let rows: Vec<Row> = spec
        .rows
        .iter()
        .enumerate()
        .map(|(i, cells)| {
            let mut cs: Vec<Cell> = vec![];
            if let Some(ch) = &spec.check {
                let s = match ch.get(i).copied().flatten() {
                    Some(true) => "[x]",
                    Some(false) => "[ ]",
                    None => " — ",
                };
                cs.push(Cell::from(s));
            }
            cs.extend(cells.iter().enumerate().map(|(ci, l)| {
                let w = col_rects.get(ci + off).map(|r| r.width).unwrap_or(u16::MAX);
                Cell::from(fit(l, w))
            }));
            let st = spec
                .row_style
                .get(i)
                .copied()
                .unwrap_or_default()
                .patch(t.zebra(i));
            Row::new(cs).style(st)
        })
        .collect();
    let hl = if spec.focused {
        t.focus()
    } else {
        Style::default()
    };
    let table = Table::new(rows, widths.clone())
        .header(Row::new(header).style(t.tok(Tok::Header)))
        .highlight_symbol(Line::from(if spec.hide_cursor {
            " ".repeat(t.g.cursor.chars().count() + 1)
        } else {
            format!("{} ", t.g.cursor)
        }))
        .highlight_spacing(HighlightSpacing::Always)
        .row_highlight_style(hl);
    let mut st = TableState::default()
        .with_offset(cur.offset)
        .with_selected(if len > 0 { Some(cur.cursor) } else { None });
    f.render_stateful_widget(table, tarea, &mut st);
    cur.offset = st.offset();

    // Isabetler: sutun yerlesimi yukaridaki hesapla ayni (secim sutunu + aralik 1).
    for (vis, i) in (cur.offset..len).take(view).enumerate() {
        let y = tarea.y + 1 + vis as u16;
        let rr = Rect::new(tarea.x, y, tarea.width, 1);
        hits.add(
            rr,
            layer,
            HitTarget::Row {
                list: spec.list,
                index: i,
            },
        );
        let checkable = spec
            .check
            .as_ref()
            .is_some_and(|c| c.get(i).copied().flatten().is_some());
        if checkable {
            let c = col_rects[0];
            hits.add(
                Rect::new(tarea.x + c.x, y, c.width, 1),
                layer,
                HitTarget::Check {
                    list: spec.list,
                    index: i,
                },
            );
        }
    }
    if len == 0 {
        if let Some(e) = spec.empty {
            for (i, l) in wrap_text(e, tarea.width.saturating_sub(4) as usize)
                .into_iter()
                .enumerate()
                .take(view)
            {
                f.buffer_mut().set_line(
                    tarea.x + 2,
                    tarea.y + 1 + i as u16,
                    &Line::from(Span::styled(l, t.tok(Tok::Muted))),
                    tarea.width.saturating_sub(2),
                );
            }
        }
    }
    match spec.scrollbar {
        ScrollbarAt::Off => {}
        ScrollbarAt::Inside => scrollbar::render_in(
            f,
            Rect::new(area.x, area.y + 1, area.width, area.height - 1),
            t,
            hits,
            layer,
            spec.list.scroll_id(),
            len,
            cur.offset,
            view,
        ),
        ScrollbarAt::Border(outer) => scrollbar::render(
            f,
            outer,
            t,
            hits,
            layer,
            spec.list.scroll_id(),
            len,
            cur.offset,
            view,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::action::Action;
    use crate::tui::widgets::test_util::*;
    use ratatui::style::Modifier;

    const COLS: [Column; 2] = [
        Column::new("Alan adı", Constraint::Length(14)),
        Column::new("Durum", Constraint::Fill(1)),
    ];

    fn spec(n: usize, focused: bool) -> TableSpec<'static> {
        TableSpec {
            list: ListId("z"),
            columns: &COLS,
            rows: (0..n)
                .map(|i| vec![format!("alan{i}.com").into(), "✓ etkin".into()])
                .collect(),
            check: Some((0..n).map(|i| (i != 1).then_some(i % 2 == 0)).collect()),
            focused,
            ..Default::default()
        }
    }

    #[test]
    fn table_header_highlight_check() {
        let t = Theme::default();
        let mut hits = HitMap::default();
        let mut cur = ListCursor::default();
        let b = draw(40, 5, |f| {
            render(f, f.area(), &t, &mut hits, 0, &spec(3, true), &mut cur)
        });
        assert_eq!(line(&b, 0), "  Seç Alan adı       Durum              ");
        assert!(b[(2, 0)].modifier.contains(Modifier::UNDERLINED));
        assert!(
            line(&b, 1).starts_with("▶ [x] alan0.com"),
            "{}",
            line(&b, 1)
        );
        // HighlightSpacing::Always: secili olmayan satir da ayni sutunda baslar
        assert!(
            line(&b, 2).starts_with("   —  alan1.com"),
            "{}",
            line(&b, 2)
        );
        assert!(
            line(&b, 3).starts_with("  [x] alan2.com"),
            "{}",
            line(&b, 3)
        );
        assert!(b[(8, 1)].modifier.contains(Modifier::REVERSED));
        assert!(!b[(8, 2)].modifier.contains(Modifier::REVERSED));
        // Kutu isabeti / satir isabeti
        assert_eq!(
            hits.hit_test(3, 3).unwrap().target,
            HitTarget::Check {
                list: ListId("z"),
                index: 2
            }
        );
        assert_eq!(
            hits.hit_test(3, 2).unwrap().target,
            HitTarget::Row {
                list: ListId("z"),
                index: 1
            },
            "kutusuz satirda kutu isabeti yok"
        );
        assert_eq!(
            hits.hit_test(20, 1).unwrap().target,
            HitTarget::Row {
                list: ListId("z"),
                index: 0
            }
        );
        // Odak yokken yalniz ▶ (ters renk yok)
        let b = draw(40, 5, |f| {
            render(
                f,
                f.area(),
                &t,
                &mut HitMap::default(),
                0,
                &spec(3, false),
                &mut cur,
            )
        });
        assert!(line(&b, 1).starts_with("▶ "));
        assert!(!b[(8, 1)].modifier.contains(Modifier::REVERSED));
    }

    #[test]
    fn table_scrolls_and_shows_empty_text() {
        let t = Theme::default();
        let mut cur = ListCursor::default();
        let mut hits = HitMap::default();
        cur.move_by(8, 10);
        let b = draw(40, 5, |f| {
            render(f, f.area(), &t, &mut hits, 0, &spec(10, true), &mut cur)
        });
        assert_eq!(cur.view_h, 4);
        assert!(cur.offset <= 8 && 8 < cur.offset + 4);
        let s = all(&b);
        assert!(s.contains("▶ [x] alan8.com"), "{s}");
        assert_eq!(b[(39, 1)].symbol(), "▲", "{s}");
        assert_eq!(b[(39, 4)].symbol(), "▼", "{s}");
        // ▼'e tik → ListCursor::handle kaydirir
        let h = hits.hit_test(39, 1).unwrap().target;
        let HitTarget::ScrollStep { id, lines } = h else {
            panic!("{h:?}")
        };
        assert_eq!(id, crate::tui::hit::ScrollId("z"));
        let before = cur.offset;
        cur.handle(
            &Action::Scroll {
                target: Some(id),
                lines,
            },
            ListId("z"),
            10,
        );
        assert_eq!(cur.offset, before - 1);
        // Bos tablo
        let mut cur = ListCursor::default();
        let b = draw(40, 4, |f| {
            render(
                f,
                f.area(),
                &t,
                &mut HitMap::default(),
                0,
                &TableSpec {
                    list: ListId("e"),
                    columns: &COLS,
                    empty: Some("Bu hesapta alan adı yok."),
                    ..Default::default()
                },
                &mut cur,
            )
        });
        assert!(
            line(&b, 1).contains("Bu hesapta alan adı yok."),
            "{}",
            all(&b)
        );
    }

    #[test]
    fn zebra_only_in_rich_mode() {
        let mut cur = ListCursor::default();
        let rich = Theme::default().with_palette(crate::tui::theme::Palette::Dark, true);
        let b = draw(40, 4, |f| {
            render(
                f,
                f.area(),
                &rich,
                &mut HitMap::default(),
                0,
                &spec(3, false),
                &mut cur,
            )
        });
        assert_eq!(b[(10, 2)].bg, ratatui::style::Color::Indexed(235));
        assert_eq!(b[(10, 1)].bg, ratatui::style::Color::Reset);
        let plain = Theme::default();
        let b = draw(40, 4, |f| {
            render(
                f,
                f.area(),
                &plain,
                &mut HitMap::default(),
                0,
                &spec(3, false),
                &mut cur,
            )
        });
        assert_eq!(b[(10, 2)].bg, ratatui::style::Color::Reset);
    }
}
