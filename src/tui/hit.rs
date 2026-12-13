//! Fare isabet haritasi (HitMap). Her cizimde bastan doldurulur: yerlesimin tek kaynagi
//! cizimdir. Bilesenler tiklanabilir her parcasini buraya kaydeder.
//!
//! Katmanlar: 0 ekran, 1 acilir liste, 2 pencere (modal). Tiklama yalnizca **en ust dolu
//! katmanda** ve sondan basa aranir (sonra cizilen ustte).

use ratatui::layout::Rect;

/// Dugme kimligi (ekranlar cekirdegi duzenlemeden kendi kimliklerini tanimlar).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ButtonId(pub &'static str);
/// Form alani / secenek grubu kimligi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldId(pub &'static str);
/// Liste / sekme grubu kimligi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ListId(pub &'static str);
impl ListId {
    /// Bu listenin kaydirma kimligi (`ScrollId(list.0)`; `ListCursor::handle` bunu bekler).
    pub const fn scroll_id(self) -> ScrollId {
        ScrollId(self.0)
    }
}

/// Kaydirilabilir bolge kimligi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScrollId(pub &'static str);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitTarget {
    /// Dugme cubugundaki (satir 23) ya da pencere icindeki dugme. Bas-birak semantigi.
    Button(ButtonId),
    /// Icerik icindeki satir ici dugme (`[ Erişilen hesaplar… ]`, menu ogeleri, `[ Göster ]`).
    /// Bas-birak semantigi; ekrana `Action::Press(id)` olarak gelir.
    Inline(ButtonId),
    Row {
        list: ListId,
        index: usize,
    },
    Check {
        list: ListId,
        index: usize,
    },
    Tab {
        group: ListId,
        index: usize,
    },
    Field(FieldId),
    Option {
        group: FieldId,
        index: usize,
    },
    Toggle(FieldId),
    /// Adim satirindaki kirinti parcasi.
    Crumb(usize),
    /// Ust cubuktaki hesap bolumu.
    TopAccount,
    Scroll(ScrollId),
    /// Cumle parcasi (`widgets::sentence`). Bas-birak semantigi; ekrana
    /// `Action::Click{target: Chip{..}, repeat: false}` olarak gelir.
    Chip {
        group: FieldId,
        index: usize,
    },
    /// Kaydirma cubugu oku/rayi (`widgets::scrollbar`): Down'da shell
    /// `Action::Scroll{target: Some(id), lines}` gonderir (`▲/▼` ±1 satir, ray ±1 sayfa).
    ScrollStep {
        id: ScrollId,
        lines: i16,
    },
    /// Katman 1 penceresinin (satir menusu, sabit secimli parca) disi: tik ekrana
    /// `Action::Click{target: Outside, ..}` olarak gelir; ekran pencereyi kapatir.
    Outside,
}

impl HitTarget {
    /// Bas (Down) – ayni hedefte birak (Up) semantigi mi? (Digerleri Down'da aninda.)
    pub fn is_press(&self) -> bool {
        matches!(
            self,
            HitTarget::Button(_)
                | HitTarget::Inline(_)
                | HitTarget::Crumb(_)
                | HitTarget::TopAccount
                | HitTarget::Chip { .. }
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub rect: Rect,
    pub layer: u8,
    pub target: HitTarget,
    pub enabled: bool,
}

#[derive(Debug, Default, Clone)]
pub struct HitMap {
    hits: Vec<Hit>,
}

fn contains(r: Rect, x: u16, y: u16) -> bool {
    x >= r.x && x < r.x.saturating_add(r.width) && y >= r.y && y < r.y.saturating_add(r.height)
}

impl HitMap {
    pub fn clear(&mut self) {
        self.hits.clear();
    }

    pub fn add(&mut self, rect: Rect, layer: u8, target: HitTarget) {
        self.push(rect, layer, target, true);
    }

    pub fn add_disabled(&mut self, rect: Rect, layer: u8, target: HitTarget) {
        self.push(rect, layer, target, false);
    }

    pub fn push(&mut self, rect: Rect, layer: u8, target: HitTarget, enabled: bool) {
        if rect.width == 0 || rect.height == 0 {
            return;
        }
        self.hits.push(Hit {
            rect,
            layer,
            target,
            enabled,
        });
    }

    pub fn is_empty(&self) -> bool {
        self.hits.is_empty()
    }

    pub fn len(&self) -> usize {
        self.hits.len()
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Hit> {
        self.hits.iter()
    }

    /// En ust dolu katman (yoksa 0).
    pub fn top_layer(&self) -> u8 {
        self.hits.iter().map(|h| h.layer).max().unwrap_or(0)
    }

    /// (x, y) noktasindaki hedef: yalnizca en ust dolu katmanda, sondan basa.
    /// Pencere acikken alt katman olu; pencere disi tik `None`.
    pub fn hit_test(&self, x: u16, y: u16) -> Option<&Hit> {
        let top = self.top_layer();
        self.hits
            .iter()
            .rev()
            .filter(|h| h.layer == top)
            .find(|h| contains(h.rect, x, y))
    }

    /// Verilen hedefin (ilk) kaydi.
    pub fn find(&self, t: &HitTarget) -> Option<&Hit> {
        self.hits.iter().find(|h| h.target == *t)
    }

    /// Bu katmandaki tum `Button` hedefleri.
    pub fn buttons(&self, layer: u8) -> Vec<ButtonId> {
        self.hits
            .iter()
            .filter(|h| h.layer == layer)
            .filter_map(|h| match h.target {
                HitTarget::Button(b) => Some(b),
                _ => None,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_layer_only_and_reverse_order() {
        let mut m = HitMap::default();
        m.add(
            Rect::new(0, 0, 10, 1),
            0,
            HitTarget::Button(ButtonId("alt")),
        );
        m.add(
            Rect::new(0, 0, 5, 1),
            0,
            HitTarget::Check {
                list: ListId("l"),
                index: 0,
            },
        );
        // Ayni katmanda sonra kaydedilen ustte
        assert!(matches!(
            m.hit_test(1, 0).unwrap().target,
            HitTarget::Check { .. }
        ));
        assert!(matches!(
            m.hit_test(7, 0).unwrap().target,
            HitTarget::Button(ButtonId("alt"))
        ));
        // Pencere katmani acilinca alt katman olu; pencere disi tik yok sayilir
        m.add(
            Rect::new(20, 5, 10, 3),
            2,
            HitTarget::Button(ButtonId("ust")),
        );
        assert!(m.hit_test(1, 0).is_none());
        assert!(m.hit_test(25, 6).is_some());
        assert_eq!(m.top_layer(), 2);
        assert_eq!(m.buttons(2), vec![ButtonId("ust")]);
        // Bos dikdortgen kaydedilmez
        m.add(Rect::new(0, 0, 0, 1), 2, HitTarget::TopAccount);
        assert_eq!(m.len(), 3);
        assert!(HitTarget::Crumb(0).is_press());
        assert!(!HitTarget::Field(FieldId("f")).is_press());
        assert!(HitTarget::Chip {
            group: FieldId("c"),
            index: 0
        }
        .is_press());
        assert!(!HitTarget::Outside.is_press());
    }
}
