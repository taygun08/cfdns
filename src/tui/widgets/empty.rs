//! Bos durum: 1–3 cumle + 0–2 satir ici dugme. Her liste bosken ZORUNLU; bos cerceve birakilmaz.

use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::Frame;

use super::button_bar::render_inline;
use crate::tui::hit::{ButtonId, HitMap};
use crate::tui::text::wrap_text;
use crate::tui::theme::Theme;

/// Metni sararak cizer, altina satir ici dugmeleri koyar. Donus: kullanilan satir sayisi.
pub fn render(
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    hits: &mut HitMap,
    layer: u8,
    text: &str,
    buttons: &[(ButtonId, &str)],
) -> u16 {
    let mut y = 0u16;
    for l in wrap_text(text, area.width.saturating_sub(2) as usize) {
        if y >= area.height {
            return y;
        }
        f.buffer_mut()
            .set_line(area.x, area.y + y, &Line::raw(format!("  {l}")), area.width);
        y += 1;
    }
    if !buttons.is_empty() && y < area.height {
        let mut x = area.x + 2;
        for (id, label) in buttons {
            let w = render_inline(
                f,
                x,
                area.y + y,
                (area.x + area.width).saturating_sub(x),
                theme,
                hits,
                layer,
                *id,
                label,
                false,
                true,
            );
            x = x.saturating_add(w + 2);
        }
        y += 1;
    }
    y
}
