//! Hesap, sorgu, geçmiş ve yardım ekranlarının (K1–K4, H1/H2, D1, D2, G1, G2, Y1) küçük ortak
//! yardımcıları. Yalnız bu ekranlar kullanır; Core bileşenlerinin (`widgets::*`) üstüne ince bir katmandır.

use std::path::Path;

use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::tui::widgets::width_of;

/// `area` içinde göreli (`x`, `y`) konumuna metin yazar; taşan kısım kırpılır.
/// Dönüş: yazılan genişlik (satır alan dışındaysa 0).
pub fn put(f: &mut Frame, area: Rect, x: u16, y: u16, text: &str, st: Style) -> u16 {
    if y >= area.height || x >= area.width {
        return 0;
    }
    let w = width_of(text).min(area.width - x);
    f.buffer_mut().set_span(
        area.x + x,
        area.y + y,
        &Span::styled(text.to_string(), st),
        w,
    );
    w
}

/// `area` içinde göreli `y` satırına `Line` yazar.
pub fn put_line(f: &mut Frame, area: Rect, y: u16, line: &Line) {
    if y < area.height {
        f.buffer_mut()
            .set_line(area.x, area.y + y, line, area.width);
    }
}

/// `area` içine satırları alt alta yazar (sığmayanlar kırpılır). Dönüş: yazılan satır sayısı.
pub fn put_lines(f: &mut Frame, area: Rect, lines: &[Line]) -> u16 {
    let mut y = 0u16;
    for l in lines {
        if y >= area.height {
            break;
        }
        put_line(f, area, y, l);
        y += 1;
    }
    y
}

/// İçerik paneli odakta mı? Odak düğme çubuğundayken ya da bir pencere (modal) açıkken
/// hiçbir panel kalın çizilmez (odak penceredir).
pub fn content_focus(app: &crate::tui::app::App) -> bool {
    app.content_focused && !app.modal_open
}

/// Panel yüksekliği: `inner` satır + 2 kenar, `max` ile sınırlı.
pub fn boxed(inner: u16, max: u16) -> u16 {
    (inner + 2).min(max)
}

/// Kurulum adımı göstergesi: panelin üst kenarının sağına ince `LineGauge` (`1 / 3 ━━━───`).
/// `outer`: panelin dış dikdörtgeni.
pub fn step_gauge(
    f: &mut Frame,
    outer: Rect,
    t: &crate::tui::theme::Theme,
    n: usize,
    total: usize,
) {
    let w = 22u16;
    if outer.width < w + 30 || outer.height == 0 {
        return;
    }
    // Sağ köşenin hemen solunda: " 2 / 3 ━━━─── ╮"
    let r = Rect::new(outer.x + outer.width - w - 1, outer.y, w, 1);
    // Kenar çizgisinin stili (soluk) dolu kısma karışmasın: önce temizlenir.
    f.render_widget(ratatui::widgets::Clear, r);
    let g = Rect::new(r.x + 1, r.y, r.width - 2, 1);
    crate::tui::widgets::gauge::line(f, g, t, n, total, "");
}

/// Kaydırılabilir metin gövdesi: `inner`'a `lines`'ı `scroll`'dan başlayarak yazar; taşarsa
/// panelin (`outer`) sağ kenarına kaydırma çubuğu, alt kenarına konum (`1-13 / 15`) çizer.
/// Dönüş: (toplam satır, görünen satır, düzeltilmiş scroll).
#[allow(clippy::too_many_arguments)]
pub fn scroll_body(
    f: &mut Frame,
    outer: Rect,
    inner: Rect,
    t: &crate::tui::theme::Theme,
    hits: &mut crate::tui::hit::HitMap,
    id: crate::tui::hit::ScrollId,
    lines: &[Line],
    scroll: usize,
) -> (usize, usize, usize) {
    let total = lines.len();
    let view = inner.height as usize;
    let scroll = scroll.min(total.saturating_sub(view));
    for (i, l) in lines.iter().skip(scroll).take(view).enumerate() {
        put_line(f, inner, i as u16, l);
    }
    hits.add(inner, 0, crate::tui::hit::HitTarget::Scroll(id));
    if total > view {
        crate::tui::widgets::scrollbar::render(f, outer, t, hits, 0, id, total, scroll, view);
        crate::tui::widgets::panel::bottom_right(
            f,
            outer,
            Line::raw(crate::tui::widgets::scrollbar::position_text(
                total, scroll, view,
            )),
        );
    }
    (total, view, scroll)
}

/// `scroll_body` için kaydırma eylemi: yeni scroll değeri (eylem kaydırma değilse `None`).
pub fn scroll_action(
    act: &crate::tui::action::Action,
    scroll: usize,
    total: usize,
    view: usize,
) -> Option<usize> {
    use crate::tui::action::Action;
    let max = total.saturating_sub(view) as isize;
    let page = view.max(1) as isize;
    let d: isize = match act {
        Action::Up => -1,
        Action::Down => 1,
        Action::PageUp => -page,
        Action::PageDown => page,
        Action::Home => -(total as isize),
        Action::End => total as isize,
        Action::Scroll { lines, .. } => *lines as isize,
        _ => return None,
    };
    Some((scroll as isize + d).clamp(0, max.max(0)) as usize)
}

/// Dikey kaydırılabilir (sanal satırlı) yerleşim: form `area`'dan uzunsa kaydırılır.
#[derive(Debug, Clone, Copy)]
pub struct Canvas {
    pub area: Rect,
    pub scroll: u16,
}

impl Canvas {
    /// Sanal satırın ekrandaki 1 satırlık dikdörtgeni (görünmüyorsa `None`).
    pub fn row(&self, vy: u16) -> Option<Rect> {
        if vy < self.scroll || vy - self.scroll >= self.area.height {
            return None;
        }
        Some(Rect::new(
            self.area.x,
            self.area.y + (vy - self.scroll),
            self.area.width,
            1,
        ))
    }

    /// Sanal satıra metin yazar (`x` göreli sütun).
    pub fn put(&self, f: &mut Frame, x: u16, vy: u16, text: &str, st: Style) -> u16 {
        match self.row(vy) {
            Some(r) => put(f, r, x, 0, text, st),
            None => 0,
        }
    }
}

/// `[top, bottom]` sanal aralığı `h` yükseklikte görünür kalacak şekilde kaydırma değeri.
pub fn keep_visible(scroll: u16, top: u16, bottom: u16, h: u16) -> u16 {
    let h = h.max(1);
    if top < scroll {
        top
    } else if bottom >= scroll + h {
        (bottom + 1).saturating_sub(h).min(top)
    } else {
        scroll
    }
}

/// Ev dizinini `~` ile kısaltır: `/home/x/.config/cfdns/config.toml` → `~/.config/cfdns/config.toml`.
pub fn tilde(p: &Path) -> String {
    if let Some(h) = dirs::home_dir() {
        if let Ok(rest) = p.strip_prefix(&h) {
            return format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display());
        }
    }
    p.display().to_string()
}

/// Uzun kimliği kısaltır: `3f1c0e9a…5f60` biçiminde baş 4 + son 4 karakter.
pub fn short_id(id: &str) -> String {
    let c: Vec<char> = id.chars().collect();
    if c.len() <= 10 {
        return id.to_string();
    }
    let head: String = c[..4].iter().collect();
    let tail: String = c[c.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

/// Odak durakları arasında ileri/geri. Kenarda `None` (shell odağı düğme çubuğuna verir).
pub fn step_focus<T: Copy + PartialEq>(stops: &[T], cur: T, fwd: bool) -> Option<T> {
    let i = stops.iter().position(|s| *s == cur)?;
    if fwd {
        stops.get(i + 1).copied()
    } else if i == 0 {
        None
    } else {
        stops.get(i - 1).copied()
    }
}

/// Satır içi düğmeye `Tab` ile odaklanıldığında da basılabilsin diye `[ Etiket ]` genişliği.
pub fn inline_width(label: &str) -> u16 {
    width_of(label) + 4
}

/// H2 seçici kipinin sonucunu `App` üzerinden bırakır (E1 `take_picked_account_id`
/// ile `on_show`'da alır).
pub fn set_picked_account_id(app: &mut crate::tui::app::App, v: Option<String>) {
    app.picked_account_id = Some(v);
}

/// H2 seçici kipinde seçilen Account ID (bir kez okunur). `None` = seçim yapılmadı;
/// `Some(None)` = "kısıtlama yok" seçildi; `Some(Some(id))` = bu kimlik seçildi.
pub fn take_picked_account_id(app: &mut crate::tui::app::App) -> Option<Option<String>> {
    app.picked_account_id.take()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(short_id("3f1c0e9a7b2d4c6e8f0a1b2c3d4e5f60"), "3f1c…5f60");
        assert_eq!(short_id("acc-ornek"), "acc-ornek");
        assert_eq!(keep_visible(0, 3, 4, 10), 0);
        assert_eq!(keep_visible(0, 12, 13, 10), 4);
        assert_eq!(keep_visible(5, 2, 2, 10), 2);
        assert_eq!(step_focus(&[1, 2, 3], 2, true), Some(3));
        assert_eq!(step_focus(&[1, 2, 3], 3, true), None);
        assert_eq!(step_focus(&[1, 2, 3], 1, false), None);
        let c = Canvas {
            area: Rect::new(0, 5, 80, 4),
            scroll: 2,
        };
        assert_eq!(c.row(1), None);
        assert_eq!(c.row(2).unwrap().y, 5);
        assert_eq!(c.row(6), None);
        let mut app = crate::tui::testkit::test_app();
        set_picked_account_id(&mut app, Some("acc".into()));
        assert_eq!(take_picked_account_id(&mut app), Some(Some("acc".into())));
        assert_eq!(take_picked_account_id(&mut app), None);
    }
}
