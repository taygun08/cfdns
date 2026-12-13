//! Bolum ayraci (panel icinde): `── Başlık ───…` genislige tamamlanir; `Muted`.

use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::Frame;

use crate::tui::theme::{Glyphs, Theme};

pub fn rule_text(title: Option<&str>, width: usize, g: &Glyphs) -> String {
    let h = g.hline;
    let head = match title {
        Some(t) if !t.is_empty() => format!("{h}{h} {t} "),
        _ => String::new(),
    };
    let n = width.saturating_sub(head.chars().count());
    let mut s = head;
    s.push_str(&h.repeat(n));
    s.chars().take(width).collect()
}

pub fn render(f: &mut Frame, area: Rect, theme: &Theme, title: Option<&str>) {
    let t = rule_text(title, area.width as usize, theme.g);
    f.buffer_mut()
        .set_span(area.x, area.y, &Span::styled(t, theme.dim()), area.width);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_fills_width() {
        assert_eq!(rule_text(Some("Ab"), 10, &Glyphs::UNICODE), "── Ab ────");
        assert_eq!(rule_text(None, 3, &Glyphs::ASCII), "---");
    }
}
