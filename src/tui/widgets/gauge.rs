//! Ilerleme gostergeleri: ince cizgi (`LineGauge`) ve blok (`Gauge`).
//!
//! Oran her zaman ayrica sayiyla yazilir (`34 / 66 alan adı`): renk/doluluk tek bilgi
//! tasiyici degildir. ASCII kipinde `#`/`-`. Metin yedegi `widgets::progress` korunur.

use ratatui::layout::Rect;
use ratatui::symbols;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Gauge, LineGauge};
use ratatui::Frame;

use crate::tui::theme::{Theme, Tok};

/// `done / total` orani (0..=1; total 0 ise 0).
pub fn ratio(done: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        (done.min(total) as f64 / total as f64).clamp(0.0, 1.0)
    }
}

/// Etiket: `34 / 66 alan adı`.
pub fn label_text(done: usize, total: usize, label: &str) -> String {
    if label.is_empty() {
        format!("{done} / {total}")
    } else {
        format!("{done} / {total} {label}")
    }
}

/// Ince cizgi: `34 / 66 alan adı ━━━━━━━━──────` (dolu `Accent`, bos `Muted`). Tek satir.
pub fn line(f: &mut Frame, area: Rect, t: &Theme, done: usize, total: usize, label: &str) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let r = Rect::new(area.x, area.y, area.width, 1);
    let lbl = label_text(done, total, label);
    let set = symbols::line::Set {
        horizontal: t.g.gauge_full,
        ..symbols::line::THICK
    };
    let g = LineGauge::default()
        .line_set(set)
        .ratio(ratio(done, total))
        .label(Line::from(Span::styled(lbl, t.bold())))
        .filled_style(t.tok(Tok::Accent))
        .unfilled_style(t.tok(Tok::Muted));
    f.render_widget(g, r);
    // Bos kisim ince cizgiyle: renk olmadan da dolu/bos ayrilir.
    let buf = f.buffer_mut();
    for x in r.x..r.x + r.width {
        let c = &mut buf[(x, r.y)];
        if c.symbol() == t.g.gauge_full && c.modifier.contains(ratatui::style::Modifier::DIM) {
            c.set_symbol(t.g.gauge_empty);
        }
    }
}

/// Blok gosterge (1+ satir), etiket ortada: `████  34 / 66 alan adı  ░░`.
pub fn block(f: &mut Frame, area: Rect, t: &Theme, done: usize, total: usize, label: &str) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let lbl = label_text(done, total, label);
    let g = Gauge::default()
        .use_unicode(!t.ascii)
        .ratio(ratio(done, total))
        .label(Span::styled(format!(" {lbl} "), t.bold()))
        .gauge_style(t.tok(Tok::Accent));
    f.render_widget(g, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::widgets::test_util::{all, draw};

    #[test]
    fn gauges_write_numbers() {
        let t = Theme::default();
        let b = draw(40, 1, |f| line(f, f.area(), &t, 5, 10, "alan adı"));
        let s = line_of(&b);
        assert!(s.starts_with("5 / 10 alan adı ━"), "{s}");
        assert!(s.ends_with('─'), "bos kisim ince: {s}");
        let a = Theme::new(true, true);
        let b = draw(40, 1, |f| line(f, f.area(), &a, 10, 10, ""));
        assert!(line_of(&b).starts_with("10 / 10 ####"), "{}", line_of(&b));
        let b = draw(40, 3, |f| block(f, f.area(), &t, 1, 4, "kayıt"));
        let s = all(&b);
        assert!(s.contains(" 1 / 4 kayıt "), "{s}");
        assert!(s.contains('█'), "{s}");
        assert_eq!(ratio(3, 0), 0.0);
        assert_eq!(ratio(9, 3), 1.0);
    }

    fn line_of(b: &ratatui::buffer::Buffer) -> String {
        crate::tui::widgets::test_util::line(b, 0)
    }
}
