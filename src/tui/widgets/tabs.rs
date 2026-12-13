//! Sekmeler.
//!
//! - [`render`] (v1): secili `[Ad n]` ters + kalin, digerleri duz. Eski ekranlar icin korunur.
//! - [`render_row`] (v2): ratatui `Tabs` ile bagimsiz satir (kural seridi, P1):
//!   ` Ad │ «Seçili» │ Ad `. Secili sekme ters renktir; ASCII/NO_COLOR'da ayrica `[ ]` icine alinir.
//! - [`render_in_border`] (v2): ayni sekmeler panelin UST KENARINDA (ek satir harcamaz).
//!
//! Tasmada sonda `◂ ▸` oklari cikar (tiklanabilir: onceki/sonraki sekme). Her sekme
//! `HitTarget::Tab{group, index}` olarak kaydedilir.

use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Tabs;
use ratatui::Frame;

use super::width_of;
use crate::tui::hit::{HitMap, HitTarget, ListId};
use crate::tui::theme::{Theme, Tok};

/// Sekme grubu (satir ya da kenara gomulu).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BorderTabs {
    pub group: ListId,
    pub titles: Vec<String>,
    pub selected: usize,
    /// true: secili sekme `Tok::Focus` (ters); false: `Tok::FocusIdle` (odak baska yerde —
    /// ekranda ters renkli tek oge kurali).
    pub focused: bool,
}

impl BorderTabs {
    pub fn new(group: ListId, titles: Vec<String>, selected: usize) -> Self {
        BorderTabs {
            group,
            titles,
            selected,
            focused: true,
        }
    }
    pub fn focused(mut self, on: bool) -> Self {
        self.focused = on;
        self
    }
}

/// Sekme etiketlerini cizer (v1 gorunumu); donus: kullanilan genislik.
#[allow(clippy::too_many_arguments)]
pub fn render(
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    hits: &mut HitMap,
    layer: u8,
    group: ListId,
    labels: &[String],
    selected: usize,
) -> u16 {
    let mut x = area.x + 1;
    let end = area.x + area.width;
    for (i, l) in labels.iter().enumerate() {
        let text = if i == selected {
            format!("[{l}]")
        } else {
            format!(" {l} ")
        };
        let w = width_of(&text);
        if x >= end {
            break;
        }
        let w = w.min(end - x);
        let st = if i == selected {
            theme.focus()
        } else {
            theme.base()
        };
        let t: String = text.chars().take(w as usize).collect();
        f.buffer_mut().set_span(x, area.y, &Span::styled(t, st), w);
        hits.add(
            Rect::new(x, area.y, w, 1),
            layer,
            HitTarget::Tab { group, index: i },
        );
        x = x.saturating_add(w + 2);
    }
    x.saturating_sub(area.x)
}

/// ←→ ile sekme degistirme yardimcisi.
pub fn step(selected: usize, n: usize, fwd: bool) -> usize {
    if n == 0 {
        return 0;
    }
    if fwd {
        (selected + 1) % n
    } else {
        (selected + n - 1) % n
    }
}

/// Sekme metni: ` Ad ` ya da (secili, ASCII/NO_COLOR) `[Ad]`.
fn title_text(t: &Theme, title: &str, selected: bool) -> String {
    if selected && (t.ascii || !t.color) {
        format!("[{title}]")
    } else {
        format!(" {title} ")
    }
}

/// Yerlesim: (ilk, son) gorunen sekme ve tasma var mi. Saf.
pub fn fit(widths: &[u16], selected: usize, max_w: u16) -> (usize, usize, bool) {
    let n = widths.len();
    if n == 0 {
        return (0, 0, false);
    }
    let sel = selected.min(n - 1);
    let total: u16 = widths.iter().sum::<u16>() + n.saturating_sub(1) as u16;
    if total <= max_w {
        return (0, n - 1, false);
    }
    // Oklar icin yer: " ◂ ▸" = 4
    let avail = max_w.saturating_sub(4);
    let span = |a: usize, b: usize| -> u16 { widths[a..=b].iter().sum::<u16>() + (b - a) as u16 };
    let mut first = 0;
    while first < sel && span(first, sel) > avail {
        first += 1;
    }
    let mut last = sel;
    while last + 1 < n && span(first, last + 1) <= avail {
        last += 1;
    }
    (first, last, true)
}

/// Sekmeleri (x, y)'den baslayarak en fazla `max_w` genislikte cizer. Donus: kullanilan genislik.
#[allow(clippy::too_many_arguments)]
fn draw_tabs(
    f: &mut Frame,
    x: u16,
    y: u16,
    max_w: u16,
    t: &Theme,
    hits: &mut HitMap,
    layer: u8,
    tabs: &BorderTabs,
) -> u16 {
    if tabs.titles.is_empty() || max_w == 0 {
        return 0;
    }
    let n = tabs.titles.len();
    let sel = tabs.selected.min(n - 1);
    let texts: Vec<String> = tabs
        .titles
        .iter()
        .enumerate()
        .map(|(i, s)| title_text(t, s, i == sel))
        .collect();
    let widths: Vec<u16> = texts.iter().map(|s| width_of(s)).collect();
    let (first, last, overflow) = fit(&widths, sel, max_w);
    let used: u16 = widths[first..=last].iter().sum::<u16>() + (last - first) as u16;
    let used = used.min(max_w);
    let hl = if tabs.focused {
        t.tok(Tok::Focus)
    } else {
        t.tok(Tok::FocusIdle)
    };
    let titles: Vec<Line> = texts[first..=last]
        .iter()
        .map(|s| Line::raw(s.clone()))
        .collect();
    let w = Tabs::new(titles)
        .select(sel - first)
        .divider(Span::styled(t.g.vline, t.tok(Tok::Muted)))
        .padding("", "")
        .highlight_style(hl);
    f.render_widget(w, Rect::new(x, y, used, 1));
    let mut cx = x;
    for (i, w) in widths.iter().enumerate().take(last + 1).skip(first) {
        let ww = (*w).min((x + used).saturating_sub(cx));
        hits.add(
            Rect::new(cx, y, ww, 1),
            layer,
            HitTarget::Tab {
                group: tabs.group,
                index: i,
            },
        );
        cx = cx.saturating_add(w + 1);
    }
    let mut total = used;
    if overflow && used + 4 <= max_w {
        let ax = x + used + 1;
        let st = t.tok(Tok::Accent);
        let buf = f.buffer_mut();
        buf.set_span(ax, y, &Span::styled(t.g.tab_left, st), 1);
        buf.set_span(ax + 2, y, &Span::styled(t.g.tab_right, st), 1);
        if sel > 0 {
            hits.add(
                Rect::new(ax, y, 1, 1),
                layer,
                HitTarget::Tab {
                    group: tabs.group,
                    index: sel - 1,
                },
            );
        }
        if sel + 1 < n {
            hits.add(
                Rect::new(ax + 2, y, 1, 1),
                layer,
                HitTarget::Tab {
                    group: tabs.group,
                    index: sel + 1,
                },
            );
        }
        total += 4;
    }
    total
}

/// Bagimsiz sekme satiri (v2). `area`'nin ilk satirina, bir bosluk iceriden cizer.
/// Donus: kullanilan genislik (bas boslugu dahil).
pub fn render_row(
    f: &mut Frame,
    area: Rect,
    t: &Theme,
    hits: &mut HitMap,
    layer: u8,
    tabs: &BorderTabs,
) -> u16 {
    if area.height == 0 || area.width < 2 {
        return 0;
    }
    1 + draw_tabs(f, area.x + 1, area.y, area.width - 1, t, hits, layer, tabs)
}

/// Kenara gomulu sekmeler: `block_area`'nin UST kenarina (kose sutunlari haric) cizer.
/// `right_align`: saga yasli (sag koseden once bir kenar karakteri birakilir), degilse
/// sol koseden hemen sonra. Donus: kullanilan genislik.
pub fn render_in_border(
    f: &mut Frame,
    block_area: Rect,
    t: &Theme,
    hits: &mut HitMap,
    layer: u8,
    tabs: &BorderTabs,
    right_align: bool,
) -> u16 {
    if block_area.height == 0 || block_area.width < 4 {
        return 0;
    }
    let inner_w = block_area.width - 3; // iki kose + sagda bir kenar karakteri
    let texts: Vec<u16> = tabs
        .titles
        .iter()
        .enumerate()
        .map(|(i, s)| width_of(&title_text(t, s, i == tabs.selected)))
        .collect();
    let (first, last, overflow) = fit(&texts, tabs.selected, inner_w);
    let mut need: u16 = if texts.is_empty() {
        0
    } else {
        texts[first..=last].iter().sum::<u16>() + (last - first) as u16
    };
    if overflow {
        need += 4;
    }
    let need = need.min(inner_w);
    let x = if right_align {
        block_area.x + block_area.width - 2 - need
    } else {
        block_area.x + 1
    };
    draw_tabs(f, x, block_area.y, inner_w, t, hits, layer, tabs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::widgets::test_util::*;
    use ratatui::style::Modifier;

    fn tabs(n: usize, sel: usize) -> BorderTabs {
        BorderTabs::new(
            ListId("k"),
            (1..=n).map(|i| format!("Kural {i}")).collect(),
            sel,
        )
    }

    #[test]
    fn row_tabs_reverse_selected_and_register_hits() {
        let mut hits = HitMap::default();
        let t = Theme::default();
        let b = draw(80, 1, |f| {
            render_row(
                f,
                f.area(),
                &t,
                &mut hits,
                0,
                &BorderTabs::new(
                    ListId("p"),
                    vec!["Değişecekler 5".into(), "Tümü 9".into()],
                    0,
                ),
            );
        });
        let s = line(&b, 0);
        assert!(s.starts_with("  Değişecekler 5 │ Tümü 9 "), "{s}");
        assert!(b[(2, 0)].modifier.contains(Modifier::REVERSED));
        assert!(!b[(20, 0)].modifier.contains(Modifier::REVERSED));
        let (x, _) = find(&b, "Tümü").unwrap();
        assert_eq!(
            hits.hit_test(x, 0).unwrap().target,
            HitTarget::Tab {
                group: ListId("p"),
                index: 1
            }
        );
        // NO_COLOR: secili ayrica [ ] icinde
        let nc = Theme::new(false, false);
        let b = draw(40, 1, |f| {
            render_row(f, f.area(), &nc, &mut HitMap::default(), 0, &tabs(2, 1));
        });
        assert!(line(&b, 0).contains("│[Kural 2]"), "{}", line(&b, 0));
    }

    #[test]
    fn overflow_shows_clickable_arrows() {
        let mut hits = HitMap::default();
        let t = Theme::default();
        let b = draw(40, 1, |f| {
            render_row(f, f.area(), &t, &mut hits, 0, &tabs(8, 5));
        });
        let s = line(&b, 0);
        assert!(s.contains("Kural 6"), "secili gorunur: {s}");
        assert!(s.contains("◂ ▸"), "{s}");
        let (x, _) = find(&b, "◂").unwrap();
        assert_eq!(
            hits.hit_test(x, 0).unwrap().target,
            HitTarget::Tab {
                group: ListId("k"),
                index: 4
            }
        );
        assert_eq!(
            hits.hit_test(x + 2, 0).unwrap().target,
            HitTarget::Tab {
                group: ListId("k"),
                index: 6
            }
        );
        assert_eq!(fit(&[5, 5, 5], 0, 20), (0, 2, false));
        assert_eq!(fit(&[10, 10, 10, 10], 3, 26), (2, 3, true));
    }

    #[test]
    fn border_tabs_on_top_edge_right_aligned() {
        let mut hits = HitMap::default();
        let t = Theme::default();
        let b = draw(50, 3, |f| {
            let a = f.area();
            f.render_widget(t.block(crate::tui::theme::BorderKind::Focus), a);
            render_in_border(
                f,
                a,
                &t,
                &mut hits,
                0,
                &BorderTabs::new(
                    ListId("v"),
                    vec!["Cümle".into(), "Tablo".into(), "TOML".into()],
                    0,
                ),
                true,
            );
        });
        let s = line(&b, 0);
        assert!(s.ends_with(" Cümle │ Tablo │ TOML ━┓"), "{s}");
        assert_eq!(b.area.height, 3, "ek satir harcanmaz");
        let (x, _) = find(&b, "Tablo").unwrap();
        assert_eq!(
            hits.hit_test(x, 0).unwrap().target,
            HitTarget::Tab {
                group: ListId("v"),
                index: 1
            }
        );
    }
}
