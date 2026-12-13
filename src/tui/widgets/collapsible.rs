//! "Gelişmiş seçenekler" basligi: `▸/▾ <başlık> (n) — k değişti`. Baslik her zaman gorunur
//! (gizli ayar kalamaz); Enter/Space/tik ile acilir-kapanir (`HitTarget::Toggle(id)`).

use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::Frame;

use super::width_of;
use crate::tui::hit::{FieldId, HitMap, HitTarget};
use crate::tui::theme::Theme;

/// Baslik metni.
pub fn header_text(theme: &Theme, title: &str, total: usize, changed: usize, open: bool) -> String {
    format!(
        "{} {title} ({total}) — {changed} değişti",
        if open { theme.g.open } else { theme.g.closed }
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render(
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    hits: &mut HitMap,
    layer: u8,
    id: FieldId,
    title: &str,
    total: usize,
    changed: usize,
    open: bool,
    focused: bool,
) -> u16 {
    let text = header_text(theme, title, total, changed, open);
    let w = width_of(&text).min(area.width);
    let st = if focused { theme.focus() } else { theme.bold() };
    f.buffer_mut()
        .set_span(area.x, area.y, &Span::styled(text, st), w);
    hits.add(
        Rect::new(area.x, area.y, w, 1),
        layer,
        HitTarget::Toggle(id),
    );
    w
}
