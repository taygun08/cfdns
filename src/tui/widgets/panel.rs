//! Panel: baslikli `Block` (§2.3). Her anlamli bolge bir paneldir.
//!
//! - Sol baslik bolgenin ne oldugunu soyler (`╭ Başlık ──`; odakta `┏▶ Başlık ━━`).
//! - Sag baslik: sayac/durum (`right`) YA DA kenara gomulu sekmeler (`tabs`).
//! - Alt kenar: solda kenar dugmeleri (`[+ Koşul]━[Kopyala]`, `HitTarget::Inline`), sagda
//!   konum/durum (`bottom_right`, ornek `1-5 / 7`, `✗ 1 sorun`).
//! - Kenar: Idle `Rounded`+`Muted`, Focus `Thick`+`Accent`, Danger `Double`+`Danger`,
//!   Info `Rounded`+BOLD; ASCII kipinde `Theme::border_set`.
//!
//! Ekranda tek panel `BorderKind::Focus` olabilir (testkit `assert_invariants` denetler).
//! Kenar dugmelerinin harf kisayollari icin ekran ayni listeyi `Screen::inline_buttons()` ile
//! de bildirmelidir.

use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Padding;
use ratatui::Frame;

use super::button_bar::{button_style, edge_text, BtnState};
use super::tabs::{self, BorderTabs};
use super::width_of;
use crate::tui::hit::{ButtonId, HitMap, HitTarget};
use crate::tui::screen::ButtonSpec;
use crate::tui::theme::{BorderKind, Theme};

/// Kenar dugmesi: `ButtonSpec` ile aynidir (`id`, `label`, `key`, `enabled`, `danger`,
/// `disabled_reason`). Ayni liste `Screen::inline_buttons()`'tan da donmelidir.
pub type InlineBtn = ButtonSpec;

/// Panel tanimi. `Panel::new("Başlık")` + builder yontemleri.
#[derive(Debug, Clone, Default)]
pub struct Panel<'a> {
    pub title: &'a str,
    pub kind: BorderKind,
    /// Sag ust baslik (sayac, durum). `tabs` varsa yok sayilir.
    pub right: Option<Line<'a>>,
    /// Ust kenara gomulu sekmeler (saga yasli).
    pub tabs: Option<BorderTabs>,
    /// Alt kenar dugmeleri (soldan).
    pub bottom: &'a [InlineBtn],
    /// Klavye odagindaki kenar dugmesi (ters renk).
    pub bottom_focus: Option<ButtonId>,
    /// Sag alt baslik (konum `1-5 / 7`, `✗ 1 sorun`).
    pub bottom_right: Option<Line<'a>>,
    /// true: ic alan kenara yapisik (v1 pencereleri); false (varsayilan): solda/sagda 1 bosluk.
    pub flush: bool,
}

impl<'a> Panel<'a> {
    pub fn new(title: &'a str) -> Self {
        Panel {
            title,
            ..Default::default()
        }
    }
    pub fn kind(mut self, k: BorderKind) -> Self {
        self.kind = k;
        self
    }
    /// `true` → `BorderKind::Focus`, `false` → `BorderKind::Idle`.
    pub fn focused(mut self, on: bool) -> Self {
        self.kind = if on {
            BorderKind::Focus
        } else {
            BorderKind::Idle
        };
        self
    }
    pub fn right(mut self, l: impl Into<Line<'a>>) -> Self {
        self.right = Some(l.into());
        self
    }
    pub fn tabs(mut self, t: BorderTabs) -> Self {
        self.tabs = Some(t);
        self
    }
    pub fn bottom(mut self, b: &'a [InlineBtn]) -> Self {
        self.bottom = b;
        self
    }
    pub fn bottom_focus(mut self, id: Option<ButtonId>) -> Self {
        self.bottom_focus = id;
        self
    }
    pub fn bottom_right(mut self, l: impl Into<Line<'a>>) -> Self {
        self.bottom_right = Some(l.into());
        self
    }
    /// Ic bosluksuz (v1 geometrisi).
    pub fn flush(mut self, on: bool) -> Self {
        self.flush = on;
        self
    }
}

/// Alt kenarin sagina sonradan baslik yazar (konum ancak tablo cizildikten sonra bilinir:
/// `scrollbar::position_text(len, cur.offset, cur.view_h)`). `area` panelin dis dikdortgenidir;
/// metin ` 1-5 / 7 ` olarak sag alt koseden hemen once yazilir.
pub fn bottom_right(f: &mut Frame, area: Rect, l: Line) {
    if area.width < 4 || area.height < 2 {
        return;
    }
    let w = (l.width() as u16 + 2).min(area.width - 2);
    let x = area.x + area.width - 1 - w;
    let y = area.y + area.height - 1;
    let mut l = l;
    l.spans.insert(0, Span::raw(" "));
    l.spans.push(Span::raw(" "));
    // Altta kalan (onceki rozet vb.) renk/stil devralinmasin: once sifirla.
    f.buffer_mut()
        .set_style(Rect::new(x, y, w, 1), ratatui::style::Style::reset());
    f.buffer_mut().set_line(x, y, &l, w);
}

/// Baslik metni: odakta `▶ Ad `, tehlikede `⚠ Ad `, digerlerinde ` Ad `.
pub fn title_text(t: &Theme, kind: BorderKind, title: &str) -> String {
    if title.is_empty() {
        return String::new();
    }
    match kind {
        BorderKind::Focus => format!("{} {title} ", t.g.cursor),
        BorderKind::Danger if !title.starts_with(t.g.warn) && !title.starts_with('⚠') => {
            format!(" {} {title} ", t.g.warn)
        }
        _ => format!(" {title} "),
    }
}

/// Paneli cizer; ic alani dondurur (kenarliklar haric). Kenar dugmeleri ve gomulu sekmeler
/// `hits`'e kaydedilir.
pub fn render(
    f: &mut Frame,
    area: Rect,
    t: &Theme,
    hits: &mut HitMap,
    layer: u8,
    p: &Panel,
) -> Rect {
    if area.width < 2 || area.height < 2 {
        return Rect::new(area.x, area.y, 0, 0);
    }
    // Pencere açıkken odak penceredir: alttaki panel `Focus` istese de `Idle` çizilir.
    let kind = if t.panel_idle && p.kind == BorderKind::Focus {
        BorderKind::Idle
    } else {
        p.kind
    };
    let title = title_text(t, kind, p.title);
    let title_style = match kind {
        BorderKind::Focus => t.tok(crate::tui::theme::Tok::Accent),
        BorderKind::Danger => t.danger(),
        _ => t.bold(),
    };
    let mut block = t.block(kind);
    if !title.is_empty() {
        block = block.title(Line::from(Span::styled(title.clone(), title_style)));
    }
    if p.tabs.is_none() {
        if let Some(r) = &p.right {
            let mut r = r.clone();
            r.spans.insert(0, Span::raw(" "));
            r.spans.push(Span::raw(" "));
            block = block.title(r.right_aligned());
        }
    }
    if let Some(br) = &p.bottom_right {
        let mut r = br.clone();
        r.spans.insert(0, Span::raw(" "));
        r.spans.push(Span::raw(" "));
        block = block.title_bottom(r.right_aligned());
    }
    if !p.flush {
        block = block.padding(Padding::horizontal(1));
    }
    let inner = block.inner(area);
    f.render_widget(block, area);
    // Gomulu sekmeler: basligin sagindan itibaren, saga yasli.
    if let Some(tb) = &p.tabs {
        let tw = width_of(&title);
        let seg = Rect::new(
            area.x + tw,
            area.y,
            area.width.saturating_sub(tw),
            area.height,
        );
        tabs::render_in_border(f, seg, t, hits, layer, tb, true);
    }
    // Alt kenar dugmeleri: sol koseden sonra, aralarinda bir kenar karakteri.
    if !p.bottom.is_empty() {
        let y = area.y + area.height - 1;
        let reserved = p
            .bottom_right
            .as_ref()
            .map(|l| l.width() as u16 + 3)
            .unwrap_or(1);
        let end = (area.x + area.width).saturating_sub(reserved);
        let mut x = area.x + 1;
        for b in p.bottom {
            let text = edge_text(b, t.g);
            let w = width_of(&text);
            if x + w > end {
                break;
            }
            let st = if !b.enabled {
                BtnState::Disabled
            } else if p.bottom_focus == Some(b.id) {
                BtnState::Focused
            } else {
                BtnState::Normal
            };
            f.buffer_mut()
                .set_span(x, y, &Span::styled(text, button_style(b, st, t)), w);
            hits.push(
                Rect::new(x, y, w, 1),
                layer,
                HitTarget::Inline(b.id),
                b.enabled,
            );
            x += w + 1;
        }
    }
    inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::hit::ListId;
    use crate::tui::widgets::test_util::*;
    use ratatui::style::Modifier;

    /// Kabuk penceresi açıkken (`panel_idle`) odak paneli de `Idle` çizilir (tek `┏`).
    #[test]
    fn focus_panel_idle_while_modal_open() {
        let mut hits = HitMap::default();
        let mut t = Theme::default();
        let p = Panel::new("Sonuçlar").focused(true);
        let b = draw(40, 4, |f| {
            render(f, f.area(), &t, &mut hits, 0, &p);
        });
        assert!(all(&b).contains('┏'));
        t.panel_idle = true;
        let b = draw(40, 4, |f| {
            render(f, f.area(), &t, &mut hits, 0, &p);
        });
        assert!(!all(&b).contains('┏'), "{}", all(&b));
    }

    #[test]
    fn panel_border_buttons_clickable() {
        let mut hits = HitMap::default();
        let t = Theme::default();
        let btns = vec![
            ButtonSpec::new("cond", "+ Koşul").key('K'),
            ButtonSpec::new("copy", "Kopyala"),
            ButtonSpec::new("del", "Sil").enabled_if(false, "Kural yok"),
        ];
        let mut inner = Rect::default();
        let b = draw(80, 6, |f| {
            inner = render(
                f,
                f.area(),
                &t,
                &mut hits,
                0,
                &Panel::new("Kural 2")
                    .focused(true)
                    .tabs(BorderTabs::new(
                        ListId("view"),
                        vec!["Cümle".into(), "Tablo".into()],
                        1,
                    ))
                    .bottom(&btns)
                    .bottom_focus(Some(ButtonId("copy")))
                    .bottom_right("✗ 1 sorun"),
            );
        });
        assert_eq!(inner, Rect::new(2, 1, 76, 4));
        let top = line(&b, 0);
        assert!(top.starts_with("┏▶ Kural 2 ━"), "{top}");
        assert!(top.ends_with(" Cümle │ Tablo ━┓"), "{top}");
        let bot = line(&b, 5);
        assert!(bot.starts_with("┗[+ Koşul (K)]━[Kopyala]━‹Sil›━"), "{bot}");
        assert!(bot.ends_with(" ✗ 1 sorun ┛"), "{bot}");
        // Kenar dugmesi Inline isabeti; devre disi olan etkisiz
        let (x, y) = find(&b, "[Kopyala]").unwrap();
        assert_eq!(
            hits.hit_test(x + 1, y).unwrap().target,
            HitTarget::Inline(ButtonId("copy"))
        );
        assert!(b[(x + 1, y)].modifier.contains(Modifier::REVERSED));
        let (x, y) = find(&b, "‹Sil›").unwrap();
        assert!(!hits.hit_test(x + 1, y).unwrap().enabled);
        // Gomulu sekme isabeti
        let (x, y) = find(&b, "Cümle").unwrap();
        assert_eq!(
            hits.hit_test(x, y).unwrap().target,
            HitTarget::Tab {
                group: ListId("view"),
                index: 0
            }
        );
    }

    #[test]
    fn idle_and_ascii_panels() {
        let t = Theme::default();
        let b = draw(30, 3, |f| {
            render(
                f,
                f.area(),
                &t,
                &mut HitMap::default(),
                0,
                &Panel::new("Son işlem").right("3 kayıt"),
            );
        });
        assert!(line(&b, 0).starts_with("╭ Son işlem ─"), "{}", line(&b, 0));
        assert!(line(&b, 0).ends_with(" 3 kayıt ╮"), "{}", line(&b, 0));
        assert!(line(&b, 2).starts_with("╰──"));
        let a = Theme::new(true, true);
        let b = draw(30, 3, |f| {
            render(
                f,
                f.area(),
                &a,
                &mut HitMap::default(),
                0,
                &Panel::new("Odak").focused(true),
            );
        });
        assert!(line(&b, 0).starts_with("#> Odak ="), "{}", line(&b, 0));
        assert!(line(&b, 1).starts_with('#'));
        let d = Theme::default();
        let b = draw(40, 3, |f| {
            render(
                f,
                f.area(),
                &d,
                &mut HitMap::default(),
                0,
                &Panel::new("Değişiklikleri uygula").kind(BorderKind::Danger),
            );
        });
        assert!(
            line(&b, 0).starts_with("╔ ⚠ Değişiklikleri uygula ═"),
            "{}",
            line(&b, 0)
        );
    }
}
