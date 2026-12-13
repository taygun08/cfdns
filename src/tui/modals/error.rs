//! W-HATA — hata kutusu. Her zaman "bir şey değişti mi?" sorusunu yanitlar. "Teknik ayrıntı"
//! hatanin tamamini `mask_secrets` uygulayarak gosterir.

use ratatui::layout::Rect;
use ratatui::Frame;

use super::{theme_of, Dialog, DialogButton};
use crate::tui::action::{Action, ErrorSpec, ModalResult};
use crate::tui::app::App;
use crate::tui::hit::{ButtonId, HitMap};
use crate::tui::screen::Modal;
use crate::tui::text::mask_secrets;

pub struct ErrorModal {
    spec: ErrorSpec,
    dlg: Dialog,
    show_detail: bool,
}

pub fn modal(spec: ErrorSpec) -> ErrorModal {
    let mut buttons = vec![];
    if spec.retry {
        buttons.push(DialogButton::new("retry", "Tekrar dene"));
    }
    if spec.detail.is_some() {
        buttons.push(DialogButton::new("detail", "Teknik ayrıntı"));
    }
    buttons.push(DialogButton::new("close", "Kapat"));
    let safe = 0; // varsayilan odak: Tekrar dene ya da (yoksa) ilk dugme
    let mut dlg = Dialog::new(format!("✗ {}", spec.title), vec![], buttons, safe);
    // Esc her zaman Kapat
    dlg.safe = dlg.buttons.len() - 1;
    dlg.width = 70;
    let mut m = ErrorModal {
        spec,
        dlg,
        show_detail: false,
    };
    m.rebuild();
    m
}

impl ErrorModal {
    fn rebuild(&mut self) {
        let mut l = vec![self.spec.message.clone()];
        let mut w = self.spec.what_now.clone();
        if self.spec.nothing_changed {
            if !w.is_empty() {
                w.push(' ');
            }
            w.push_str("Hiçbir şey değişmedi.");
        }
        if !w.is_empty() {
            l.push(w);
        }
        if self.show_detail {
            if let Some(d) = &self.spec.detail {
                l.push(String::new());
                l.extend(mask_secrets(d).lines().take(12).map(str::to_string));
            }
        }
        self.dlg.lines = l;
    }
}

impl Modal for ErrorModal {
    fn id(&self) -> &'static str {
        "error"
    }
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        self.dlg.render(f, area, &theme_of(app), hits);
    }
    fn on_action(&mut self, act: &Action, _app: &mut App) -> ModalResult {
        match self.dlg.handle(act) {
            Some(ButtonId("retry")) => ModalResult::Answer(ButtonId("retry")),
            Some(ButtonId("detail")) => {
                self.show_detail = !self.show_detail;
                self.rebuild();
                ModalResult::Stay
            }
            Some(_) => match self.spec.close_then.take() {
                Some(n) => ModalResult::CloseThen(*n),
                None => ModalResult::Close,
            },
            None => ModalResult::Stay,
        }
    }
}
