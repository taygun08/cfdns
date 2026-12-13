//! E1 parça pencereleri (§3.6) — ekranın KENDİ durumudur (`Editor.popup`); Shell'in `ModalKind`'ı
//! kullanılmaz, çünkü sonuç taslağı doğrudan değiştirir.
//!
//! - Sabit seçimli küçük pencereler (nicelik, bağlaç, tür, yoksa, birden çoksa, tekrar, satır
//!   menüsü): [`choice`], katman 1 (parçanın altında, dışarı tık kapatır).
//! - Metin + öneri pencereleri (ad, tip, değer, seçim, yeni değer, TTL, …): [`text`], katman 2.
//! - Kapsam: [`scope`]; Tüm ayarlar: [`settings`]; W-ONBELLEK: [`consent`]; başlangıç noktası
//!   listesi [`choice`] ile (ortada).
//!
//! Ortak: `Enter` Tamam (hatalı değerde de; taslak geçersiz hâli tutar), `Esc` Vazgeç (taslak
//! değişmez, yürüyüş biter), mesaj satırında `• Tamam yalnızca taslağı değiştirir; DNS'e
//! dokunmaz.`

pub mod choice;
pub mod consent;
pub mod scope;
pub mod settings;
pub mod text;

use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::Frame;

use crate::tui::action::Action;
use crate::tui::hit::{ButtonId, FieldId, HitMap, HitTarget, ListId};
use crate::tui::screen::ButtonSpec;
use crate::tui::theme::Theme;
use crate::tui::widgets::button_bar::BtnState;

pub const P_OK: ButtonId = ButtonId("ed.pop.ok");
pub const P_CANCEL: ButtonId = ButtonId("ed.pop.cancel");
/// Değer/"hangisi" penceresinde `*` tuzağının öneri düğmesi (F2).
pub const P_STARFIX: ButtonId = ButtonId("ed.pop.starfix");
pub const POP_LIST: ListId = ListId("ed.pop.list");
pub const POP_MODES: ListId = ListId("ed.pop.modes");
pub const POP_TEXT: FieldId = FieldId("ed.pop.text");
pub const POP_TEXT2: FieldId = FieldId("ed.pop.text2");
pub const POP_TEXT3: FieldId = FieldId("ed.pop.text3");
pub const POP_CASE: FieldId = FieldId("ed.pop.case");
pub const POP_RADIO: FieldId = FieldId("ed.pop.radio");

/// Pencere eyleminin sonucu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PopResult {
    Stay,
    /// Vazgeç: taslak değişmez, yürüyüş biter.
    Cancel,
    /// Tamam: ekran pencerenin durumunu okuyup taslağa uygular.
    Done,
    /// Pencere içi özel düğme (W-ONBELLEK seçenekleri, `[ Kayıtları oku… ]`).
    Button(ButtonId),
}

/// Açık pencere.
#[derive(Debug, Clone)]
pub enum Popup {
    Choice(choice::Choice),
    Text(text::TextPop),
    Scope(scope::ScopePop),
    Settings(settings::SettingsPop),
    Consent(consent::ConsentPop),
}

impl Popup {
    pub fn in_text(&self) -> bool {
        match self {
            Popup::Text(p) => p.in_text(),
            Popup::Scope(p) => p.in_text(),
            _ => false,
        }
    }

    /// Katman 1 (arka plan soluklaşmaz; dışarı tık kapatır)?
    pub fn layer1(&self) -> bool {
        matches!(self, Popup::Choice(c) if c.anchor.is_some())
    }

    /// Ortadaki (katman 2) pencerenin çizileceği alan: pencerenin üst/alt kenarı alttaki
    /// panelin (`panel`) üst/alt kenarıyla AYNI satıra düşerse bir satır kaydırılır; böylece
    /// iki kenar üst üste binmez (`╰[╰[Tamam]…╯ ╯`). Satır içi (katman 1) pencerede `area`.
    pub fn place_area(&self, area: Rect, panel: Rect) -> Rect {
        let (w, h) = match self {
            Popup::Choice(p) if p.anchor.is_none() => p.size(),
            Popup::Choice(_) => return area,
            Popup::Text(p) => p.size(area),
            Popup::Scope(p) => p.size(area),
            Popup::Settings(p) => p.size(area),
            Popup::Consent(p) => p.size(area),
        };
        if panel.height < 2 || h >= area.height {
            return area;
        }
        let r =
            crate::tui::widgets::popup::rect(area, w, h, crate::tui::widgets::popup::Place::Center);
        let (pt, pb) = (panel.y, panel.y + panel.height - 1);
        let (min_y, max_y) = (area.y, area.y + area.height - h);
        // Pencerenin üst (y) ya da alt (y+h-1) kenarı panelin bir kenarıyla aynı satırda mı?
        let clash = |y: u16| [y, y + h - 1].iter().any(|r| *r == pt || *r == pb);
        if !clash(r.y) {
            return area;
        }
        let y = [
            r.y + 1,
            r.y.saturating_sub(1),
            r.y + 2,
            r.y.saturating_sub(2),
        ]
        .into_iter()
        .find(|y| (min_y..=max_y).contains(y) && !clash(*y));
        match y {
            Some(y) => Rect::new(area.x, y, area.width, h),
            None => area,
        }
    }

    pub fn render(&mut self, f: &mut Frame, area: Rect, t: &Theme, hits: &mut HitMap) {
        match self {
            Popup::Choice(p) => p.render(f, area, t, hits),
            Popup::Text(p) => p.render(f, area, t, hits),
            Popup::Scope(p) => p.render(f, area, t, hits),
            Popup::Settings(p) => p.render(f, area, t, hits),
            Popup::Consent(p) => p.render(f, area, t, hits),
        }
    }

    pub fn handle(&mut self, act: &Action) -> PopResult {
        // Ortak: dışarı tık (katman 1) kapatır.
        if let Action::Click {
            target: HitTarget::Outside,
            ..
        } = act
        {
            return PopResult::Cancel;
        }
        match act {
            Action::Press(b) if *b == P_CANCEL => return PopResult::Cancel,
            Action::Back => return PopResult::Cancel,
            _ => {}
        }
        match self {
            Popup::Choice(p) => p.handle(act),
            Popup::Text(p) => p.handle(act),
            Popup::Scope(p) => p.handle(act),
            Popup::Settings(p) => p.handle(act),
            Popup::Consent(p) => p.handle(act),
        }
    }

    /// Alt satırın tuş ipucu (pencere türüne ve odağa göre; "Enter" ne yapıyorsa onu söyler).
    pub fn hint(&self) -> String {
        match self {
            Popup::Scope(p) => p.hint().into(),
            Popup::Text(p) if p.star_trap() && p.star_fix.is_some() => {
                " F2 önerilen seçime çevir · Enter tamam · Tab sonraki · Esc vazgeç".into()
            }
            Popup::Text(_) => {
                " Yazın ya da ↑↓ öneri · Enter tamam · Tab sonraki · Esc vazgeç".into()
            }
            Popup::Choice(_) => " ↑↓ seç · Enter tamam · Esc vazgeç · F1 yardım".into(),
            Popup::Settings(_) => " ↑↓ satır · Enter değiştir · Esc kapat · F1 yardım".into(),
            Popup::Consent(_) => " ←→ seç · Enter onayla · Esc vazgeç".into(),
        }
    }

    pub fn title(&self) -> String {
        match self {
            Popup::Choice(p) => p.title.clone(),
            Popup::Text(p) => p.title.clone(),
            Popup::Scope(p) => p.title.clone(),
            Popup::Settings(p) => p.title.clone(),
            Popup::Consent(_) => "Kayıtları okuyalım mı?".into(),
        }
    }
}

/// `[ Tamam ]  [ Vazgeç ]` alt kenar düğmeleri.
pub fn ok_cancel() -> Vec<ButtonSpec> {
    vec![
        ButtonSpec {
            id: P_OK,
            ..ButtonSpec::new("", "Tamam").primary()
        },
        ButtonSpec {
            id: P_CANCEL,
            ..ButtonSpec::new("", "Vazgeç")
        },
    ]
}

/// Alt kenardaki düğmeyi odak stiliyle yeniden boyar (Tab ile odak düğmedeyken).
pub fn paint_focus(f: &mut Frame, t: &Theme, hits: &HitMap, id: ButtonId, label: &str) {
    if let Some(h) = hits.find(&HitTarget::Inline(id)) {
        // Kenar düğmesiyle aynı biçim (`[Tamam]`), yalnız odak stili: kapanış `]` kesilmez.
        let b = ButtonSpec::new("", label);
        let sp = Span::styled(
            crate::tui::widgets::button_bar::edge_text(&b, t.g),
            crate::tui::widgets::button_bar::button_style(&b, BtnState::Focused, t),
        );
        f.buffer_mut()
            .set_span(h.rect.x, h.rect.y, &sp, h.rect.width.max(1));
    }
}

/// Pencere içinde tek satır yazar (taşanı keser).
pub fn put(f: &mut Frame, area: Rect, y: u16, line: ratatui::text::Line) {
    if y >= area.height {
        return;
    }
    f.buffer_mut()
        .set_line(area.x, area.y + y, &line, area.width);
}

#[cfg(test)]
mod place_tests {
    use super::*;

    /// Ortadaki pencerenin kenarı alttaki panelin kenarıyla aynı satıra düşmez (80x24 E1:
    /// içerik y=5..19, kural paneli y=6..18).
    #[test]
    fn centered_popup_never_shares_panel_border_row() {
        let area = Rect::new(0, 5, 80, 15);
        let panel = Rect::new(0, 6, 80, 13);
        for n in 0..12u16 {
            let mut c = choice::Choice::new(
                choice::ChoiceTarget::Start,
                "t",
                (0..n)
                    .map(|i| choice::Item::new(format!("{i}"), ""))
                    .collect(),
                0,
            );
            c.anchor = None;
            let p = Popup::Choice(c);
            let (_, h) = match &p {
                Popup::Choice(c) => c.size(),
                _ => unreachable!(),
            };
            let a = p.place_area(area, panel);
            let r = crate::tui::widgets::popup::rect(
                a,
                76,
                h,
                crate::tui::widgets::popup::Place::Center,
            );
            if h + 2 >= area.height {
                continue; // sığmayan pencere alanın tamamını kullanır
            }
            for row in [r.y, r.y + r.height - 1] {
                assert!(row != 6 && row != 18, "h={h}: satır {row} panel kenarında");
            }
        }
    }
}
