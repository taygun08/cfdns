//! W-CIKIS — cikis onayi (kaydedilmemis is yok, uygulama yok; Q/Ctrl+C/Esc@M).

use ratatui::layout::Rect;
use ratatui::Frame;

use super::{theme_of, Dialog, DialogButton};
use crate::tui::action::{Action, ModalResult};
use crate::tui::app::App;
use crate::tui::hit::{ButtonId, HitMap};
use crate::tui::screen::Modal;

pub struct QuitModal {
    dlg: Dialog,
}

pub fn modal() -> QuitModal {
    let mut dlg = Dialog::new(
        "cfdns kapatılsın mı?",
        vec![
            "Kaydedilmemiş bir şey yok; süren bir işlem de yok.".into(),
            "Çık: program kapanır (Cloudflare'de hiçbir şey değişmez).".into(),
            "Vazgeç: programa geri dönersiniz.".into(),
        ],
        vec![
            DialogButton::new("quit", "Çık"),
            DialogButton::new("cancel", "Vazgeç"),
        ],
        1,
    );
    dlg.width = 64;
    QuitModal { dlg }
}

impl Modal for QuitModal {
    fn id(&self) -> &'static str {
        "quit"
    }
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        self.dlg.render(f, area, &theme_of(app), hits);
    }
    fn on_action(&mut self, act: &Action, app: &mut App) -> ModalResult {
        match self.dlg.handle(act) {
            Some(ButtonId("quit")) => {
                app.should_quit = true;
                ModalResult::Close
            }
            Some(_) => ModalResult::Close,
            None => ModalResult::Stay,
        }
    }
}
