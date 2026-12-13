//! Pencere (popup): `Clear` + baslikli kenarlik, ortada ya da bir dikdortgenin (parcanin)
//! altinda. Ic alani dondurur.
//!
//! - `Place::Center`: `Layout` + `Flex::Center` ile ortalanir.
//! - `Place::Below(r)`: `r`'nin hemen altina, solu `r.x`'e hizali; altta sigmazsa ustune;
//!   saga tasarsa sola kaydirilir.
//! - `dim: true` (katman 2): arka plan soluklasir; pencere disi tik YOK SAYILIR (pencere
//!   alani etkisiz bir isabetle doldurulur → alt katman olu).
//! - `dim: false` (katman 1, satir menusu / sabit secimli parca): arka plan soluklasmaz; tum
//!   ekran `HitTarget::Outside` ile kaplanir → disari tik ekrana `Action::Click{Outside}` gelir,
//!   ekran pencereyi kapatir.
//! - Pencere sigmazsa kuculur (icerigi kaydirmak cagiranin isidir).
//! - Alt kenarda dugmeler (`HitTarget::Inline` ya da `as_buttons` ise `HitTarget::Button`) ve
//!   sag alt baslik.

use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::text::Line;
use ratatui::widgets::Clear;
use ratatui::Frame;

use super::modal_frame::dim_background;
use super::panel::{self, InlineBtn, Panel};
use crate::tui::hit::{HitMap, HitTarget, ScrollId};
use crate::tui::theme::{BorderKind, Theme};

/// Pencerenin yeri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Place {
    #[default]
    Center,
    /// Bu dikdortgenin (parca, hucre) altina; sigmazsa ustune.
    Below(Rect),
}

/// Pencere tanimi.
#[derive(Debug, Clone, Default)]
pub struct PopupSpec<'a> {
    pub title: &'a str,
    /// Istenen dis genislik/yukseklik (kenarlik dahil); ekrana sigmazsa kuculur.
    pub w: u16,
    pub h: u16,
    /// `Info` (bilgi penceresi), `Danger` (DNS'i degistiren/durduran: `Double` + `⚠`),
    /// `Focus`/`Idle` (parca penceresi).
    pub kind: BorderKind,
    pub place: Place,
    pub dim: bool,
    /// Alt kenar dugmeleri (`HitTarget::Inline`).
    pub bottom: &'a [InlineBtn],
    pub bottom_right: Option<Line<'a>>,
}

/// Pencere dikdortgeni (saf; `area` = tum ekran).
pub fn rect(area: Rect, w: u16, h: u16, place: Place) -> Rect {
    let w = w.min(area.width).max(1);
    let h = h.min(area.height).max(1);
    match place {
        Place::Center => {
            let [v] = Layout::vertical([Constraint::Length(h)])
                .flex(Flex::Center)
                .areas(area);
            let [r] = Layout::horizontal([Constraint::Length(w)])
                .flex(Flex::Center)
                .areas(v);
            r
        }
        Place::Below(anchor) => {
            let right = area.x + area.width;
            let bottom = area.y + area.height;
            let x = anchor.x.max(area.x).min(right.saturating_sub(w));
            let below = anchor.y.saturating_add(anchor.height);
            let y = if below + h <= bottom {
                below
            } else if anchor.y >= area.y + h && anchor.y <= bottom {
                anchor.y - h
            } else {
                // Ne altta ne ustte sigiyor (ya da capa artik alanin disinda, orn. pencere
                // kuculdu): ekranin altina yaslanir.
                bottom.saturating_sub(h).max(area.y)
            };
            // Her durumda alanin icinde kalir (tampon disina yazilmaz).
            let y = y.clamp(area.y, bottom.saturating_sub(h).max(area.y));
            Rect::new(x, y, w, h)
        }
    }
}

/// Pencereyi cizer; ic alani dondurur.
pub fn render(
    f: &mut Frame,
    area: Rect,
    t: &Theme,
    hits: &mut HitMap,
    layer: u8,
    p: &PopupSpec,
) -> Rect {
    if p.dim {
        dim_background(f, area);
    } else {
        hits.add(area, layer, HitTarget::Outside);
    }
    let r = rect(area, p.w, p.h, p.place);
    f.render_widget(Clear, r);
    // Katman dolu olsun ve pencerenin bos yerine tik disari sayilmasin (ilk kayit: icerik ustte).
    hits.add_disabled(r, layer, HitTarget::Scroll(ScrollId("popup")));
    let mut pn = Panel::new(p.title).kind(p.kind).bottom(p.bottom);
    if let Some(br) = &p.bottom_right {
        pn = pn.bottom_right(br.clone());
    }
    panel::render(f, r, t, hits, layer, &pn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::widgets::test_util::*;
    use ratatui::style::Modifier;

    #[test]
    fn popup_place() {
        let screen = Rect::new(0, 0, 80, 24);
        let c = rect(screen, 40, 10, Place::Center);
        assert_eq!(c, Rect::new(20, 7, 40, 10));
        // Altina
        let chip = Rect::new(10, 5, 8, 1);
        assert_eq!(
            rect(screen, 40, 8, Place::Below(chip)),
            Rect::new(10, 6, 40, 8)
        );
        // Altta sigmiyor → ustte
        let chip = Rect::new(10, 20, 8, 1);
        assert_eq!(
            rect(screen, 40, 8, Place::Below(chip)),
            Rect::new(10, 12, 40, 8)
        );
        // Saga tasiyor → sola kayar
        let chip = Rect::new(70, 2, 8, 1);
        assert_eq!(rect(screen, 40, 8, Place::Below(chip)).x, 40);
        // Capa alanin disinda (pencere kuculdu) → alana sigdirilir, panik yok
        let small = Rect::new(0, 0, 80, 24);
        let chip = Rect::new(10, 37, 8, 1);
        let r = rect(small, 40, 6, Place::Below(chip));
        assert!(r.y + r.height <= 24, "{r:?}");
        // Ekrandan buyuk → kuculur
        assert_eq!(rect(screen, 200, 50, Place::Center), screen);
    }

    #[test]
    fn popup_dim_layers_and_outside() {
        let t = Theme::default();
        // dim (katman 2): arka plan soluk, disari tik yok sayilir
        let mut hits = HitMap::default();
        let mut inner = Rect::default();
        let b = draw(80, 24, |f| {
            f.buffer_mut().set_string(0, 0, "arka", t.focus());
            inner = render(
                f,
                f.area(),
                &t,
                &mut hits,
                2,
                &PopupSpec {
                    title: "Kural silinsin mi?",
                    w: 60,
                    h: 6,
                    kind: BorderKind::Info,
                    dim: true,
                    ..Default::default()
                },
            );
        });
        assert!(b[(0, 0)].modifier.contains(Modifier::DIM));
        assert!(!b[(0, 0)].modifier.contains(Modifier::REVERSED));
        assert_eq!(inner, Rect::new(12, 10, 56, 4), "1 bosluk ic dolgu");
        assert!(
            line(&b, 9).contains("╭ Kural silinsin mi? ─"),
            "{}",
            all(&b)
        );
        assert!(
            hits.hit_test(0, 0).is_none(),
            "pencere disi tik yok sayilir"
        );
        assert!(!hits.hit_test(30, 11).unwrap().enabled);
        // dim yok (katman 1): disari tik Outside
        let mut hits = HitMap::default();
        let b = draw(80, 24, |f| {
            render(
                f,
                f.area(),
                &t,
                &mut hits,
                1,
                &PopupSpec {
                    title: "Nicelik",
                    w: 30,
                    h: 5,
                    kind: BorderKind::Focus,
                    place: Place::Below(Rect::new(5, 3, 6, 1)),
                    ..Default::default()
                },
            );
        });
        assert!(
            line(&b, 4).starts_with("     ┏▶ Nicelik ━"),
            "{}",
            line(&b, 4)
        );
        assert_eq!(hits.hit_test(70, 20).unwrap().target, HitTarget::Outside);
        assert!(!hits.hit_test(10, 6).unwrap().enabled);
        // Danger: Double + ⚠
        let b = draw(80, 24, |f| {
            render(
                f,
                f.area(),
                &t,
                &mut HitMap::default(),
                2,
                &PopupSpec {
                    title: "Değişiklikleri uygula",
                    w: 78,
                    h: 18,
                    kind: BorderKind::Danger,
                    dim: true,
                    ..Default::default()
                },
            );
        });
        assert!(
            line(&b, 3).starts_with(" ╔ ⚠ Değişiklikleri uygula ═"),
            "{}",
            all(&b)
        );
    }
}
