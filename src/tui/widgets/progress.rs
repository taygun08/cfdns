//! Ilerleme cubugu `███░░░   n / N <metin>` (renk gerekmez).

use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::Frame;

use crate::tui::theme::Glyphs;
use crate::tui::theme::Theme;

/// `bar_w` genislikli cubuk + `   done / total` + `suffix`.
pub fn bar_text(done: usize, total: usize, bar_w: usize, suffix: &str, g: &Glyphs) -> String {
    let filled = (done.min(total) * bar_w).checked_div(total).unwrap_or(0);
    format!(
        "{}{}   {done} / {total}{}{suffix}",
        g.full.repeat(filled),
        g.empty.repeat(bar_w - filled),
        if suffix.is_empty() { "" } else { " " }
    )
}

pub fn render(f: &mut Frame, area: Rect, theme: &Theme, done: usize, total: usize, suffix: &str) {
    let bar_w = (area.width as usize)
        .saturating_sub(20 + suffix.chars().count())
        .clamp(10, 46);
    let t = bar_text(done, total, bar_w, suffix, theme.g);
    f.buffer_mut()
        .set_span(area.x, area.y, &Span::raw(t), area.width);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bar_text_counts() {
        let s = bar_text(5, 10, 10, "alan adı okundu", &Glyphs::UNICODE);
        assert_eq!(s, "█████░░░░░   5 / 10 alan adı okundu");
        assert_eq!(bar_text(0, 0, 4, "", &Glyphs::ASCII), "....   0 / 0");
    }
}
