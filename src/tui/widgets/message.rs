//! Mesaj satiri (satir 22): `• bilgi`, `✓ başarı`, `⚠ uyarı`, `✗ hata`; bostayken ekranin
//! "bosta ipucu" metni.

use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::Frame;

use crate::tui::app::{Status, StatusLevel};
use crate::tui::theme::Theme;

pub fn message_text(theme: &Theme, status: Option<&Status>, idle: Option<&str>) -> String {
    match status {
        Some(s) => {
            let g = match s.level {
                StatusLevel::Info => theme.g.bullet,
                StatusLevel::Success => theme.g.ok,
                StatusLevel::Warn => theme.g.warn,
                StatusLevel::Error => theme.g.err,
            };
            let t: Vec<&str> = s
                .text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            format!(" {g} {}", super::super::text::engine_text_tr(&t.join(" ")))
        }
        None => match idle {
            Some(i) if !i.is_empty() => format!(" {} {i}", theme.g.bullet),
            _ => String::new(),
        },
    }
}

/// Mesajin cizilecegi satirlar (en fazla `max` satir; sigmayan son satir `…` ile biter).
/// Uzun hata/uyari metinleri kesilmez, ikinci satira sarilir (shell icerigi 1 satir kisaltir).
pub fn lines(
    theme: &Theme,
    status: Option<&Status>,
    idle: Option<&str>,
    width: u16,
    max: usize,
) -> Vec<String> {
    let t = message_text(theme, status, idle);
    let w = width.max(4) as usize;
    if t.chars().count() <= w {
        return vec![t];
    }
    let mut v = super::super::text::wrap_text(t.trim_start(), w - 3);
    for l in v.iter_mut().skip(1) {
        *l = format!("   {l}");
    }
    if let Some(first) = v.first_mut() {
        *first = format!(" {first}");
    }
    if v.len() > max {
        v.truncate(max);
        if let Some(last) = v.last_mut() {
            *last = super::super::text::truncate(&format!("{last} …"), w);
        }
    }
    v
}

pub fn render(
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    status: Option<&Status>,
    idle: Option<&str>,
) {
    let ls = lines(theme, status, idle, area.width, area.height.max(1) as usize);
    let st = match status.map(|s| s.level) {
        Some(StatusLevel::Error) => theme.danger(),
        Some(StatusLevel::Warn) => theme.warn(),
        Some(StatusLevel::Success) => theme.ok(),
        Some(StatusLevel::Info) => theme.base(),
        None => theme.dim(),
    };
    // Alttan yukari: son satir her zaman `area`nin son satirinda.
    let start = area.y + area.height - ls.len().min(area.height as usize) as u16;
    for (i, l) in ls.iter().enumerate() {
        let y = start + i as u16;
        f.buffer_mut().set_span(
            area.x,
            y,
            &Span::raw(" ".repeat(area.width as usize)),
            area.width,
        );
        f.buffer_mut()
            .set_span(area.x, y, &Span::styled(l.clone(), st), area.width);
    }
}
