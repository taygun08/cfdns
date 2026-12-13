//! Dugme cubugu (satir 23) ve satir ici dugme.
//!
//! Gorunum: `[ Etiket (K) ]`; odakta ters renk + kalin (`Tok::Focus`); birincil `Accent`;
//! devre disi soluk `‹Etiket (K)›`; tehlikeli `Danger`. Aralik 2 bosluk, sigmazsa 1 bosluk.
//! Kenar dugmeleri (panel alt kenari) kompakt `[Etiket]` bicimindedir ([`edge_text`]).

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use ratatui::Frame;

use super::width_of;
use crate::tui::hit::{ButtonId, HitMap, HitTarget};
use crate::tui::screen::ButtonSpec;
use crate::tui::theme::{Glyphs, Theme, Tok};

/// Dugmenin ekrandaki tam metni.
pub fn button_text(b: &ButtonSpec, g: &Glyphs) -> String {
    if b.enabled {
        format!("[ {} ]", b.text())
    } else {
        format!("{}{}{}", g.dis_l, b.text(), g.dis_r)
    }
}

/// Dugmelerin (x, genislik) yerlesimi; aralik 2, sigmazsa 1. Tasan dugmeler kirpilir.
pub fn layout(texts: &[String], width: u16) -> Vec<(u16, u16)> {
    let total: u16 = texts.iter().map(|t| width_of(t)).sum();
    let n = texts.len() as u16;
    let gap = if total + 1 + 2 * n.saturating_sub(1) <= width {
        2
    } else {
        1
    };
    let mut x = 1u16; // satir basinda 1 bosluk
    if total + gap * n.saturating_sub(1) + 1 > width {
        x = 0;
    }
    let mut out = vec![];
    for t in texts {
        let w = width_of(t);
        out.push((x, w));
        x = x.saturating_add(w + gap);
    }
    out
}

/// Dugmenin cizim durumu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtnState {
    Normal,
    Focused,
    Pressed,
    Disabled,
}

/// Dugme stili (§2.6): devre disi `Disabled`; odak/basili `Focus`; tehlikeli `Danger`;
/// birincil `Accent`; digerleri duz.
pub fn button_style(b: &ButtonSpec, st: BtnState, t: &Theme) -> Style {
    match st {
        _ if !b.enabled => t.tok(Tok::Disabled),
        BtnState::Disabled => t.tok(Tok::Disabled),
        BtnState::Pressed => {
            let mut s = t.focus();
            s.add_modifier.remove(Modifier::BOLD);
            s
        }
        BtnState::Focused => t.focus(),
        BtnState::Normal if b.danger => t.tok(Tok::Danger),
        BtnState::Normal if b.primary => t.tok(Tok::Accent),
        BtnState::Normal => t.base(),
    }
}

/// Dugme `Span`'i: `[ Etiket (K) ]` ya da devre disi `‹Etiket (K)›` (§2.6).
pub fn button_span(b: &ButtonSpec, st: BtnState, t: &Theme) -> Span<'static> {
    let st = if b.enabled { st } else { BtnState::Disabled };
    Span::styled(button_text(b, t.g), button_style(b, st, t))
}

/// Kenar dugmesi metni (kompakt): `[+ Koşul]`, `[Kaydet (S)]`; devre disi `‹+ Koşul›`.
pub fn edge_text(b: &ButtonSpec, g: &Glyphs) -> String {
    if b.enabled {
        format!("[{}]", b.text())
    } else {
        format!("{}{}{}", g.dis_l, b.text(), g.dis_r)
    }
}

fn style_for(theme: &Theme, b: &ButtonSpec, focused: bool, pressed: bool) -> Style {
    let st = if pressed {
        BtnState::Pressed
    } else if focused {
        BtnState::Focused
    } else {
        BtnState::Normal
    };
    button_style(b, st, theme)
}

/// Dugme cubugunu cizer. Etkin dugmeler `HitTarget::Button`, devre disilar da (etkisiz) kaydedilir.
#[allow(clippy::too_many_arguments)]
pub fn render(
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    hits: &mut HitMap,
    layer: u8,
    buttons: &[ButtonSpec],
    focus: Option<usize>,
    pressed: Option<ButtonId>,
) {
    if area.height == 0 {
        return;
    }
    let texts: Vec<String> = buttons.iter().map(|b| button_text(b, theme.g)).collect();
    for (i, ((x, w), b)) in layout(&texts, area.width)
        .into_iter()
        .zip(buttons)
        .enumerate()
    {
        if x >= area.width {
            break;
        }
        let w = w.min(area.width - x);
        let r = Rect::new(area.x + x, area.y, w, 1);
        let st = style_for(theme, b, focus == Some(i), pressed == Some(b.id));
        let text: String = texts[i].chars().take(w as usize).collect();
        f.buffer_mut()
            .set_span(r.x, r.y, &Span::styled(text, st), w);
        hits.push(r, layer, HitTarget::Button(b.id), b.enabled);
    }
}

/// Icerik icinde satir ici dugme `[ Etiket ]`. Donus: kullanilan genislik.
#[allow(clippy::too_many_arguments)]
pub fn render_inline(
    f: &mut Frame,
    x: u16,
    y: u16,
    max_w: u16,
    theme: &Theme,
    hits: &mut HitMap,
    layer: u8,
    id: ButtonId,
    label: &str,
    focused: bool,
    enabled: bool,
) -> u16 {
    let text = if enabled {
        format!("[ {label} ]")
    } else {
        format!("{}{label}{}", theme.g.dis_l, theme.g.dis_r)
    };
    let w = width_of(&text).min(max_w);
    if w == 0 {
        return 0;
    }
    let st = if !enabled {
        theme.tok(Tok::Disabled)
    } else if focused {
        theme.focus()
    } else {
        theme.base()
    };
    let t: String = text.chars().take(w as usize).collect();
    f.buffer_mut().set_span(x, y, &Span::styled(t, st), w);
    hits.push(Rect::new(x, y, w, 1), layer, HitTarget::Inline(id), enabled);
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::style::Modifier;
    use ratatui::Terminal;

    fn specs() -> Vec<ButtonSpec> {
        vec![
            ButtonSpec::new("p", "Önizle").key('P').primary(),
            ButtonSpec::new("s", "Kaydet").key('s'),
            ButtonSpec::new("x", "Uygula…").enabled_if(false, "Önce seçin"),
            ButtonSpec::new("g", "Geri"),
        ]
    }

    #[test]
    fn button_bar_renders_hits_and_focus() {
        let mut term = Terminal::new(TestBackend::new(80, 1)).unwrap();
        let mut hits = HitMap::default();
        let theme = Theme::default();
        term.draw(|f| {
            render(
                f,
                Rect::new(0, 0, 80, 1),
                &theme,
                &mut hits,
                0,
                &specs(),
                Some(1),
                None,
            )
        })
        .unwrap();
        let buf = term.backend().buffer().clone();
        let line: String = (0..80).map(|x| buf[(x, 0)].symbol().to_string()).collect();
        assert!(
            line.starts_with(" [ Önizle (P) ]  [ Kaydet (S) ]  ‹Uygula…›"),
            "{line}"
        );
        assert!(line.contains("[ Geri ]"), "{line}");
        // Odaktaki dugme ters renk
        let kx = line.find("[ Kaydet").unwrap();
        let kx = line[..kx].chars().count() as u16;
        assert!(buf[(kx, 0)].modifier.contains(Modifier::REVERSED));
        // HitMap: 4 dugme, devre disi olan etkisiz
        assert_eq!(hits.buttons(0).len(), 4);
        let dis = hits.find(&HitTarget::Button(ButtonId("x"))).unwrap();
        assert!(!dis.enabled);
        let h = hits.hit_test(kx + 2, 0).unwrap();
        assert_eq!(h.target, HitTarget::Button(ButtonId("s")));
    }

    #[test]
    fn layout_falls_back_to_single_gap() {
        let t = vec!["x".repeat(39), "y".repeat(39)];
        let l = layout(&t, 80);
        assert_eq!(l[1].0, 41, "1 bosluk araligi");
        let t3 = vec!["x".repeat(40), "y".repeat(39)];
        assert_eq!(layout(&t3, 80)[0].0, 0, "satir basi boslugu da kalkar");
        let t2 = vec!["a".repeat(10), "b".repeat(10)];
        assert_eq!(layout(&t2, 80), vec![(1, 10), (13, 10)]);
    }
}
