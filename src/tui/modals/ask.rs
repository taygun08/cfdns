//! W-SOR — genel evet/hayir sorusu (sil, uzerine yaz, sablon degistir, kisitla).
//! `[> güvenli <]  [ tehlikeli ]`; tehlikeli dugme kirmizi. Cevap ustteki ekrana
//! `Action::ModalAnswer{modal: spec.id, button}` olarak gider (Esc = guvenli).

use ratatui::layout::Rect;
use ratatui::Frame;

use super::{theme_of, Dialog, DialogButton};
use crate::tui::action::{Action, AskSpec, ModalResult};
use crate::tui::app::App;
use crate::tui::hit::HitMap;
use crate::tui::screen::Modal;

pub struct AskModal {
    id: &'static str,
    dlg: Dialog,
}

pub fn modal(spec: AskSpec) -> AskModal {
    let mut safe = DialogButton::new(spec.safe.0 .0, spec.safe.1.clone());
    safe.id = spec.safe.0;
    let mut danger = DialogButton::new(spec.danger.0 .0, spec.danger.1.clone()).danger();
    danger.id = spec.danger.0;
    AskModal {
        id: spec.id,
        dlg: Dialog::new(spec.title, spec.lines, vec![safe, danger], 0),
    }
}

impl Modal for AskModal {
    fn id(&self) -> &'static str {
        self.id
    }
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        self.dlg.render(f, area, &theme_of(app), hits);
    }
    fn on_action(&mut self, act: &Action, _app: &mut App) -> ModalResult {
        match self.dlg.handle(act) {
            Some(b) => ModalResult::Answer(b),
            None => ModalResult::Stay,
        }
    }
}
