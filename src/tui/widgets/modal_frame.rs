//! Pencere cercevesi (v1 API): arka plan soluk (DIM), ortalanmis kenarlikli kutu.
//! v2'de [`frame`] `widgets::popup` ile `BorderKind::Info` (Rounded + kalin kenar) cizer;
//! yeni kod dogrudan `popup::render` kullanir.

use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::widgets::Clear;
use ratatui::Frame;

use super::panel::{self, Panel};
use crate::tui::hit::HitMap;
use crate::tui::theme::{BorderKind, Theme};

/// `area` icinde ortalanmis `w x h` dikdortgen (ekrandan buyukse kirpilir).
pub fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

/// Tum alani soluklastirir (pencere arkasi).
pub fn dim_background(f: &mut Frame, area: Rect) {
    let buf = f.buffer_mut();
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            let c = &mut buf[(x, y)];
            c.modifier.insert(Modifier::DIM);
            c.modifier.remove(Modifier::REVERSED);
        }
    }
}

/// Arka plani soluklastirir, ortalanmis kutuyu (`BorderKind::Info`) cizer; ic alani dondurur.
pub fn frame(f: &mut Frame, area: Rect, theme: &Theme, title: &str, w: u16, h: u16) -> Rect {
    frame_kind(f, area, theme, title, w, h, BorderKind::Info)
}

/// [`frame`] + kenarlik turu (`Danger`: Double + `⚠`). Isabet kaydi yapmaz (cagiran yapar).
pub fn frame_kind(
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    title: &str,
    w: u16,
    h: u16,
    kind: BorderKind,
) -> Rect {
    dim_background(f, area);
    let r = centered(area, w, h);
    f.render_widget(Clear, r);
    let mut hits = HitMap::default();
    panel::render(
        f,
        r,
        theme,
        &mut hits,
        2,
        &Panel::new(title).kind(kind).flush(true),
    )
}
