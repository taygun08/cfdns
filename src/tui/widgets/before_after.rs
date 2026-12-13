//! ONCE / SONRA paneli: hizali etiketler, sarmali degerler, uyari satirlari.
//! Tasarsa son satir `… devamı: Enter` olur (donus `true`).

use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::tui::text::wrap_text;
use crate::tui::theme::Theme;

#[derive(Debug, Clone, Default)]
pub struct BeforeAfter {
    /// Etiketler: ("ÖNCE", "SONRA") ya da geri almada ("ŞU AN", "GERİ ALINCA").
    pub labels: (String, String),
    pub before: String,
    pub after: String,
    /// `⚠ ...` satirlari (vurgulu).
    pub warnings: Vec<String>,
    /// Ek bilgi satirlari (soluk degil, duz).
    pub notes: Vec<String>,
}

impl BeforeAfter {
    pub fn new(before: impl Into<String>, after: impl Into<String>) -> Self {
        BeforeAfter {
            labels: ("ÖNCE".into(), "SONRA".into()),
            before: before.into(),
            after: after.into(),
            ..Default::default()
        }
    }

    /// Cizilecek satirlar (sarmali).
    pub fn lines(&self, theme: &Theme, width: usize) -> Vec<Line<'static>> {
        let lw = self
            .labels
            .0
            .chars()
            .count()
            .max(self.labels.1.chars().count());
        let vw = width.saturating_sub(lw + 3).max(8);
        let mut out = vec![];
        for (label, v) in [
            (&self.labels.0, &self.before),
            (&self.labels.1, &self.after),
        ] {
            for (i, part) in wrap_text(v, vw).into_iter().enumerate() {
                let head = if i == 0 {
                    format!(" {:<lw$}: ", label)
                } else {
                    " ".repeat(lw + 3)
                };
                out.push(Line::from(vec![
                    Span::styled(head, theme.bold()),
                    Span::raw(part),
                ]));
            }
        }
        for w in &self.warnings {
            for (i, part) in wrap_text(w, width.saturating_sub(3))
                .into_iter()
                .enumerate()
            {
                let p = if i == 0 {
                    format!(" {} {part}", theme.g.warn)
                } else {
                    format!("   {part}")
                };
                out.push(Line::styled(p, theme.warn()));
            }
        }
        for n in &self.notes {
            for part in wrap_text(n, width.saturating_sub(1)) {
                out.push(Line::raw(format!(" {part}")));
            }
        }
        out
    }
}

/// `scroll` satir kaydirarak cizer. Donus: tasma var mi (son satir `… devamı: Enter`).
pub fn render(f: &mut Frame, area: Rect, theme: &Theme, ba: &BeforeAfter, scroll: u16) -> bool {
    let lines = ba.lines(theme, area.width as usize);
    let h = area.height as usize;
    let start = (scroll as usize).min(lines.len().saturating_sub(1));
    let overflow = lines.len() > start + h;
    for (row, l) in lines.iter().skip(start).take(h).enumerate() {
        let y = area.y + row as u16;
        if overflow && row + 1 == h {
            f.buffer_mut().set_line(
                area.x,
                y,
                &Line::styled(format!(" {} devamı: Enter", theme.g.ellipsis), theme.dim()),
                area.width,
            );
        } else {
            f.buffer_mut().set_line(area.x, y, l, area.width);
        }
    }
    overflow
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn before_after_aligns_and_wraps() {
        let mut ba = BeforeAfter::new(
            "v=DMARC1; p=quarantine; rua=mailto:d@zeta.com",
            "v=DMARC1; p=none",
        );
        ba.warnings
            .push("Dikkat: eski kayıttaki rua=mailto:d@zeta.com yeni kayıtta yok".into());
        let l = ba.lines(&Theme::default(), 40);
        let s: Vec<String> = l.iter().map(|l| l.to_string()).collect();
        assert!(s[0].starts_with(" ÖNCE : v=DMARC1;"), "{s:?}");
        assert!(
            s.iter().any(|x| x.starts_with(" SONRA: v=DMARC1; p=none")),
            "{s:?}"
        );
        assert!(s.iter().any(|x| x.contains("⚠ Dikkat")), "{s:?}");
    }
}
