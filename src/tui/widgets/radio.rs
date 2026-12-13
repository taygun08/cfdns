//! Tek secim `(•)`/`( )` ve onay kutusu `[x]`/`[ ]`.

use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::Frame;

use super::width_of;
use crate::tui::hit::{FieldId, HitMap, HitTarget};
use crate::tui::theme::Theme;

/// Secenekleri yan yana cizer (sigmayan kirpilir). `focused`: odaktaki secenek.
/// Her secenek `HitTarget::Option{group, index}`. Donus: kullanilan genislik.
#[allow(clippy::too_many_arguments)]
pub fn render_radio(
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    hits: &mut HitMap,
    layer: u8,
    group: FieldId,
    options: &[&str],
    selected: usize,
    focused: Option<usize>,
    enabled: bool,
) -> u16 {
    let mut x = area.x;
    let end = area.x + area.width;
    for (i, o) in options.iter().enumerate() {
        if x >= end {
            break;
        }
        let mark = if i == selected {
            if theme.ascii {
                "(*)"
            } else {
                "(•)"
            }
        } else {
            "( )"
        };
        let text = format!("{mark} {o}");
        let w = width_of(&text).min(end - x);
        let st = if !enabled {
            theme.dim()
        } else if focused == Some(i) {
            theme.focus()
        } else {
            theme.base()
        };
        let t: String = text.chars().take(w as usize).collect();
        f.buffer_mut().set_span(x, area.y, &Span::styled(t, st), w);
        hits.push(
            Rect::new(x, area.y, w, 1),
            layer,
            HitTarget::Option { group, index: i },
            enabled,
        );
        x = x.saturating_add(w + 3);
    }
    x.saturating_sub(area.x)
}

/// Onay kutusu `[x] Etiket`; `HitTarget::Toggle(id)`. Donus: genislik.
#[allow(clippy::too_many_arguments)]
pub fn render_checkbox(
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    hits: &mut HitMap,
    layer: u8,
    id: FieldId,
    label: &str,
    checked: bool,
    focused: bool,
    enabled: bool,
) -> u16 {
    let text = format!("[{}] {label}", if checked { "x" } else { " " });
    let w = width_of(&text).min(area.width);
    let st = if !enabled {
        theme.dim()
    } else if focused {
        theme.focus()
    } else {
        theme.base()
    };
    let t: String = text.chars().take(w as usize).collect();
    f.buffer_mut()
        .set_span(area.x, area.y, &Span::styled(t, st), w);
    hits.push(
        Rect::new(area.x, area.y, w, 1),
        layer,
        HitTarget::Toggle(id),
        enabled,
    );
    w
}
