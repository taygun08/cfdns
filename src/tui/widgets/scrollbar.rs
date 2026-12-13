//! Dikey kaydirma cubugu (ratatui `Scrollbar`). Yalniz icerik tasinca cizilir.
//!
//! `area` genellikle panelin DIS dikdortgenidir: cubuk sag kenarda, koseler arasinda
//! (`area.inner(Margin{vertical: 1, horizontal: 0})`) cizilir. Kenarliksiz kullanimda
//! `vertical_margin = 0` olan [`render_in`] kullanilir.
//!
//! Isabet: `▲`/`▼` 1 satir, rayin tutamak ustu/alti 1 sayfa (`HitTarget::ScrollStep{id, lines}`);
//! surukleme yoktur. Ayrica tum cubuk `HitTarget::Scroll(id)` (tekerlek) olarak kaydedilir.
//! Konum ayrica metin olarak (alt baslikta `1-13 / 15`) yazilmalidir: [`position_text`].

use ratatui::layout::{Margin, Rect};
use ratatui::widgets::{Scrollbar, ScrollbarOrientation, ScrollbarState};
use ratatui::Frame;

use crate::tui::hit::{HitMap, HitTarget, ScrollId};
use crate::tui::theme::{Theme, Tok};

/// Konum metni: `1-13 / 15` (bos listede `0 / 0`).
pub fn position_text(total: usize, top: usize, view: usize) -> String {
    if total == 0 {
        return "0 / 0".into();
    }
    let a = top.min(total - 1) + 1;
    let b = (top + view.max(1)).min(total).max(a);
    format!("{a}-{b} / {total}")
}

/// Panel kenarina (dikey 1 satir bosluk birakarak) cizer. `total <= view` ise cizmez.
#[allow(clippy::too_many_arguments)]
pub fn render(
    f: &mut Frame,
    area: Rect,
    t: &Theme,
    hits: &mut HitMap,
    layer: u8,
    id: ScrollId,
    total: usize,
    top: usize,
    view: usize,
) {
    render_in(
        f,
        area.inner(Margin {
            vertical: 1,
            horizontal: 0,
        }),
        t,
        hits,
        layer,
        id,
        total,
        top,
        view,
    );
}

/// `area`'nin sag sutununa (bosluk birakmadan) cizer. `total <= view` ise cizmez.
#[allow(clippy::too_many_arguments)]
pub fn render_in(
    f: &mut Frame,
    area: Rect,
    t: &Theme,
    hits: &mut HitMap,
    layer: u8,
    id: ScrollId,
    total: usize,
    top: usize,
    view: usize,
) {
    if total <= view || area.height < 3 || area.width == 0 {
        return;
    }
    let col = Rect::new(area.x + area.width - 1, area.y, 1, area.height);
    let max_top = total.saturating_sub(view);
    let top = top.min(max_top);
    // ratatui: konum 0..=content_length-1; son sayfada tutamak dibe otursun diye
    // icerik uzunlugu "kaydirilabilir konum sayisi" olarak verilir.
    let mut st = ScrollbarState::new(max_top + 1)
        .position(top)
        .viewport_content_length(view);
    let sb = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(Some(t.g.sb_up))
        .end_symbol(Some(t.g.sb_down))
        .track_symbol(Some(t.g.sb_track))
        .thumb_symbol(t.g.sb_thumb)
        .track_style(t.tok(Tok::Muted))
        .thumb_style(t.tok(Tok::Accent))
        .begin_style(t.tok(Tok::Accent))
        .end_style(t.tok(Tok::Accent));
    f.render_stateful_widget(sb, col, &mut st);
    // Tutamak konumu tampondan okunur (cizim tek kaynak).
    let buf = f.buffer_mut();
    let track = col.y + 1..col.y + col.height - 1;
    let thumb: Vec<u16> = track
        .clone()
        .filter(|y| buf[(col.x, *y)].symbol() == t.g.sb_thumb)
        .collect();
    let (t0, t1) = match (thumb.first(), thumb.last()) {
        (Some(a), Some(b)) => (*a, *b + 1),
        _ => (track.start, track.start),
    };
    let page = view.max(1).min(i16::MAX as usize) as i16;
    hits.add(col, layer, HitTarget::Scroll(id));
    if t0 > track.start {
        hits.add(
            Rect::new(col.x, track.start, 1, t0 - track.start),
            layer,
            HitTarget::ScrollStep { id, lines: -page },
        );
    }
    if t1 < track.end {
        hits.add(
            Rect::new(col.x, t1, 1, track.end - t1),
            layer,
            HitTarget::ScrollStep { id, lines: page },
        );
    }
    hits.add(
        Rect::new(col.x, col.y, 1, 1),
        layer,
        HitTarget::ScrollStep { id, lines: -1 },
    );
    hits.add(
        Rect::new(col.x, col.y + col.height - 1, 1, 1),
        layer,
        HitTarget::ScrollStep { id, lines: 1 },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::widgets::test_util::*;

    #[test]
    fn scrollbar_hits() {
        let t = Theme::default();
        let id = ScrollId("l");
        let mut hits = HitMap::default();
        let b = draw(10, 12, |f| {
            render(f, f.area(), &t, &mut hits, 0, id, 30, 0, 10);
        });
        // koseler arasi: y=1 ▲, y=10 ▼
        assert_eq!(b[(9, 1)].symbol(), "▲");
        assert_eq!(b[(9, 10)].symbol(), "▼");
        assert_eq!(b[(9, 2)].symbol(), "█", "basta tutamak ustte");
        assert_eq!(
            hits.hit_test(9, 1).unwrap().target,
            HitTarget::ScrollStep { id, lines: -1 }
        );
        assert_eq!(
            hits.hit_test(9, 10).unwrap().target,
            HitTarget::ScrollStep { id, lines: 1 }
        );
        assert_eq!(
            hits.hit_test(9, 9).unwrap().target,
            HitTarget::ScrollStep { id, lines: 10 }
        );
        assert_eq!(hits.hit_test(9, 2).unwrap().target, HitTarget::Scroll(id));
        // Sonda: tutamak dipte, ray ustu bir sayfa geri
        let mut hits = HitMap::default();
        let b = draw(10, 12, |f| {
            render(f, f.area(), &t, &mut hits, 0, id, 30, 20, 10);
        });
        assert_eq!(b[(9, 9)].symbol(), "█");
        assert_eq!(
            hits.hit_test(9, 2).unwrap().target,
            HitTarget::ScrollStep { id, lines: -10 }
        );
        // Tasmiyorsa cizilmez
        let mut hits = HitMap::default();
        let b = draw(10, 12, |f| {
            render(f, f.area(), &t, &mut hits, 0, id, 5, 0, 10);
        });
        assert_eq!(b[(9, 1)].symbol(), " ");
        assert!(hits.is_empty());
        assert_eq!(position_text(15, 0, 13), "1-13 / 15");
        assert_eq!(position_text(0, 0, 13), "0 / 0");
        // ASCII
        let a = Theme::new(true, true);
        let b = draw(3, 8, |f| {
            render_in(f, f.area(), &a, &mut HitMap::default(), 0, id, 20, 0, 8);
        });
        assert_eq!(b[(2, 0)].symbol(), "^");
        assert_eq!(b[(2, 7)].symbol(), "v");
    }
}
