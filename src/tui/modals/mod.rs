//! Ortak pencereler (Core) + pencere iskeleti [`Dialog`].
//!
//! Gorunum (v2 §2.3, §4.15): `Clear` + Rounded kalin kenar (`BorderKind::Info`); DNS'i
//! degistiren/durduran pencereler `BorderKind::Danger` (Double + `⚠`).
//! Tum pencereler: ortalanmis, kenarlikli, arka plan soluk ve girdi almaz; odak pencerede kalir
//! (Tab dongusu); varsayilan odak GUVENLI dugmede; Esc = guvenli dugme; pencere disi tik yok
//! sayilir (HitMap katman 2).

pub mod apply_quit;
pub mod ask;
pub mod error;
pub mod file;
pub mod list;
pub mod quit;
pub mod unsaved;

use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::Frame;

use super::action::Action;
use super::app::App;
use super::hit::{ButtonId, HitMap, HitTarget};
use super::screen::ButtonSpec;
use super::text::wrap_text;
use super::theme::{BorderKind, Theme};
use super::widgets::{button_bar, modal_frame};

/// Pencere katmani.
pub const LAYER: u8 = 2;

/// Pencere dugmesi.
#[derive(Debug, Clone)]
pub struct DialogButton {
    pub id: ButtonId,
    pub label: String,
    pub danger: bool,
    pub enabled: bool,
}

impl DialogButton {
    pub fn new(id: &'static str, label: impl Into<String>) -> Self {
        DialogButton {
            id: ButtonId(id),
            label: label.into(),
            danger: false,
            enabled: true,
        }
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

/// Basit pencere iskeleti: baslik + satirlar + dugmeler. Ekranlar da kullanabilir.
#[derive(Debug, Clone)]
pub struct Dialog {
    pub title: String,
    /// Duz metin satirlari (sarilir).
    pub lines: Vec<String>,
    pub buttons: Vec<DialogButton>,
    /// Odaktaki dugme.
    pub focus: usize,
    /// Guvenli dugme (Esc, varsayilan odak).
    pub safe: usize,
    pub width: u16,
    /// Kenarlik: `Info` (varsayilan; Rounded + kalin kenar) ya da DNS'i degistiren/durduran
    /// pencerede `Danger` (Double + `⚠` + Danger rengi).
    pub kind: BorderKind,
}

impl Dialog {
    pub fn new(
        title: impl Into<String>,
        lines: Vec<String>,
        buttons: Vec<DialogButton>,
        safe: usize,
    ) -> Self {
        Dialog {
            title: title.into(),
            lines,
            buttons,
            focus: safe,
            safe,
            width: 68,
            kind: BorderKind::Info,
        }
    }

    /// Kenarlik turunu ayarlar (`Danger`: W-UYGCIKIS, W-DURDUR, O1).
    pub fn kind(mut self, k: BorderKind) -> Self {
        self.kind = k;
        self
    }

    pub fn safe_id(&self) -> ButtonId {
        self.buttons[self.safe].id
    }

    /// Ortak tuslar: ←→/Tab dugmeler arasi, Enter odaktaki, Esc guvenli, tik.
    /// Donus: basilan dugme.
    pub fn handle(&mut self, act: &Action) -> Option<ButtonId> {
        let n = self.buttons.len().max(1);
        match act {
            // Dugmeler yan yana: yalniz ←→ ve Tab odagi degistirir. ↑↓ (menude gezinme
            // aliskanligi) odagi guvenli dugmeden tehlikeli dugmeye TASIMAZ.
            Action::Left | Action::FocusPrev => {
                self.focus = (self.focus + n - 1) % n;
                None
            }
            Action::Right | Action::FocusNext => {
                self.focus = (self.focus + 1) % n;
                None
            }
            Action::Activate | Action::Toggle => {
                let b = &self.buttons[self.focus];
                b.enabled.then_some(b.id)
            }
            Action::Back => Some(self.safe_id()),
            Action::Press(id) => {
                let b = self.buttons.iter().find(|b| b.id == *id)?;
                b.enabled.then_some(b.id)
            }
            _ => None,
        }
    }

    /// Satirlarin sarilmis hali (`inner_w` genislikte).
    fn wrapped(&self, inner_w: u16) -> Vec<String> {
        self.lines
            .iter()
            .flat_map(|l| {
                if l.is_empty() {
                    vec![String::new()]
                } else {
                    wrap_text(l, inner_w.saturating_sub(2) as usize)
                }
            })
            .collect()
    }

    /// Cizer; `extra` ic alanin satirlardan sonraki bolumu icin ek yukseklik (ornek: metin alani).
    /// Donus: (ic alan, ek bolumun dikdortgeni).
    pub fn render_with(
        &self,
        f: &mut Frame,
        area: Rect,
        theme: &Theme,
        hits: &mut HitMap,
        extra: u16,
    ) -> (Rect, Rect) {
        let w = self.width.min(area.width);
        let inner_w = w.saturating_sub(2);
        let body = self.wrapped(inner_w);
        let h = (body.len() as u16 + extra + 4).min(area.height);
        let inner = modal_frame::frame_kind(f, area, theme, &self.title, w, h, self.kind);
        // Katman 2 her zaman dolu olsun (ilk kayit: dugmeler/alanlar ustte kalir): pencere
        // acikken alt katman olu, pencere disi tik yok sayilir.
        hits.add_disabled(
            inner,
            LAYER,
            HitTarget::Scroll(super::hit::ScrollId("modal")),
        );
        for (i, l) in body.iter().enumerate() {
            let y = inner.y + i as u16;
            if y >= inner.y + inner.height {
                break;
            }
            let st = if l.contains(theme.g.warn) {
                theme.warn()
            } else {
                theme.base()
            };
            f.buffer_mut().set_line(
                inner.x + 1,
                y,
                &Line::styled(l.clone(), st),
                inner.width.saturating_sub(1),
            );
        }
        let extra_r = Rect::new(
            inner.x,
            (inner.y + body.len() as u16).min(inner.y + inner.height),
            inner.width,
            extra,
        );
        // dugmeler: ic alanin son satiri
        let by = inner.y + inner.height.saturating_sub(1);
        let specs: Vec<ButtonSpec> = self
            .buttons
            .iter()
            .map(|b| ButtonSpec {
                id: b.id,
                label: b.label.clone(),
                key: None,
                enabled: b.enabled,
                disabled_reason: String::new(),
                primary: false,
                danger: b.danger,
            })
            .collect();
        button_bar::render(
            f,
            Rect::new(inner.x, by, inner.width, 1),
            theme,
            hits,
            LAYER,
            &specs,
            Some(self.focus),
            None,
        );
        (inner, extra_r)
    }

    pub fn render(&self, f: &mut Frame, area: Rect, theme: &Theme, hits: &mut HitMap) {
        self.render_with(f, area, theme, hits, 0);
    }
}

/// Uygulamanin temasi (pencereler icin).
pub fn theme_of(app: &App) -> Theme {
    let mut t = Theme::new(app.ascii, !super::theme::detect_no_color());
    t.focus_dim = !app.content_focused;
    t.panel_idle = app.modal_open;
    t
}
