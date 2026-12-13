//! Ortak bilesenler (v2 gorsel cekirdek). Her bilesen tiklanabilir parcalarini
//! `HitMap`'e kaydeder; yerlesimin tek kaynagi cizimdir. Imza deseni:
//! `render(f, area, theme, hits, layer, ...)`. Ayrinti ve imzalar: `docs/TUI-TASARIM-v2.md` §2.4, §6.3.
//!
//! | Bilesen | Dosya | ratatui |
//! |---|---|---|
//! | Panel (baslikli kenarlik, gomulu sekme, kenar dugmeleri) | `panel` | `Block` |
//! | Tablo (baslik, zebra, `▶`, onay kutusu, kaydirma) | `table` | `Table` |
//! | Sekmeler (satir / kenara gomulu) | `tabs` | `Tabs` |
//! | Kaydirma cubugu | `scrollbar` | `Scrollbar` |
//! | Ilerleme (ince / blok) | `gauge` | `LineGauge`, `Gauge` |
//! | Pencere (ortada / parcanin altinda) | `popup` | `Clear` + `Block` |
//! | Cumle + parca (chip) | `sentence` | `Span` |
//! | Liste (tek/iki satirli oge) | `list` | `List` |
//! | Anahtar-deger satirlari | `kv` | `Line` |
//! | Rozet | `badge` | `Span` |
//! | Dugme cubugu, satir ici dugme | `button_bar` | |
//! | Isaretli/imlecli liste (v1) | `check_list` | |
//! | Metin alani (+maskeli) | `field` | |
//! | Tek secim / onay kutusu | `radio` | |
//! | Acilir liste | `select` | |
//! | Gelismis secenekler basligi | `collapsible` | |
//! | Ilerleme cubugu (metin yedegi) | `progress` | |
//! | ONCE / SONRA | `before_after` | |
//! | Bos durum | `empty` | |
//! | `── Başlık ───` ayraci | `rule` | |
//! | Mesaj satiri | `message` | |
//! | Pencere cercevesi (v1) | `modal_frame` | |

pub mod badge;
pub mod before_after;
pub mod button_bar;
pub mod check_list;
pub mod collapsible;
pub mod empty;
pub mod field;
pub mod gauge;
pub mod kv;
pub mod list;
pub mod message;
pub mod modal_frame;
pub mod panel;
pub mod popup;
pub mod progress;
pub mod radio;
pub mod rule;
pub mod scrollbar;
pub mod select;
pub mod sentence;
pub mod table;
pub mod tabs;

use ratatui::layout::Rect;

/// `area` icinde `y` satirini (goreli) dondurur; tasarsa yuksekligi 0.
pub fn row(area: Rect, y: u16) -> Rect {
    if y >= area.height {
        return Rect::new(area.x, area.y.saturating_add(area.height), area.width, 0);
    }
    Rect::new(area.x, area.y + y, area.width, 1)
}

/// `area`'nin `x` sutunundan baslayan, en fazla `w` genislikli parcasi (tasarsa kirpilir).
pub fn sub(area: Rect, x: u16, w: u16) -> Rect {
    let x0 = area
        .x
        .saturating_add(x)
        .min(area.x.saturating_add(area.width));
    let max_w = area.x.saturating_add(area.width).saturating_sub(x0);
    Rect::new(x0, area.y, w.min(max_w), area.height)
}

/// Metnin ekrandaki genisligi (karakter sayisi; Turkce harfler ve simgeler tek hucre).
pub fn width_of(s: &str) -> u16 {
    s.chars().count().min(u16::MAX as usize) as u16
}

/// Duyarli yerlesim sinifi (§2.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeClass {
    /// 80–99 sutun ya da 30 satirdan az.
    Narrow,
    /// 100–119 sutun ve en az 30 satir.
    Medium,
    /// En az 120 sutun ve en az 34 satir.
    Wide,
}

/// Pencere boyutundan yerlesim sinifi.
pub fn size_class(area: Rect) -> SizeClass {
    if area.width >= 120 && area.height >= 34 {
        SizeClass::Wide
    } else if area.width >= 100 && area.height >= 30 {
        SizeClass::Medium
    } else {
        SizeClass::Narrow
    }
}

/// Testlerde tampon satirlari (bilesen testleri icin).
#[cfg(test)]
pub(crate) mod test_util {
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::{Frame, Terminal};

    pub fn draw(w: u16, h: u16, f: impl FnOnce(&mut Frame)) -> Buffer {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(f).unwrap();
        term.backend().buffer().clone()
    }

    pub fn line(b: &Buffer, y: u16) -> String {
        (0..b.area.width)
            .map(|x| b[(x, y)].symbol().to_string())
            .collect()
    }

    pub fn all(b: &Buffer) -> String {
        (0..b.area.height)
            .map(|y| line(b, y))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// (x, y) — ilk eslesme.
    pub fn find(b: &Buffer, needle: &str) -> Option<(u16, u16)> {
        for y in 0..b.area.height {
            let r = line(b, y);
            if let Some(i) = r.find(needle) {
                return Some((r[..i].chars().count() as u16, y));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_classes() {
        assert_eq!(size_class(Rect::new(0, 0, 80, 24)), SizeClass::Narrow);
        assert_eq!(size_class(Rect::new(0, 0, 110, 29)), SizeClass::Narrow);
        assert_eq!(size_class(Rect::new(0, 0, 100, 30)), SizeClass::Medium);
        assert_eq!(size_class(Rect::new(0, 0, 120, 33)), SizeClass::Medium);
        assert_eq!(size_class(Rect::new(0, 0, 120, 40)), SizeClass::Wide);
    }
}
