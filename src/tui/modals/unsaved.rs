//! W-KAYIT — kaydedilmemis is. `[ Kaydet ve <fiil> ]  [ Kaydetmeden <fiil> ]  [> Düzenlemeye dön <]`.
//!
//! "Kaydet" cevabi (`unsaved.save`) shell'de islenir: yigindaki ekranlarin `commit_draft`'i
//! cagrilir, `app.job` kaydedilir (yol yoksa W-DOSYA), basariliysa asil gezinme surer.

use ratatui::layout::Rect;
use ratatui::Frame;

use super::{theme_of, Dialog, DialogButton};
use crate::tui::action::{Action, ModalResult, Nav};
use crate::tui::app::App;
use crate::tui::hit::{ButtonId, HitMap};
use crate::tui::screen::Modal;

pub struct UnsavedModal {
    dlg: Dialog,
    then: Nav,
}

/// Baglama gore fiil: cikis "çık", diger her sey "devam et".
pub fn verb(then: &Nav) -> &'static str {
    match then {
        Nav::Quit => "çık",
        _ => "devam et",
    }
}

pub fn modal(job: &str, then: Nav) -> UnsavedModal {
    let v = verb(&then);
    let mut dlg = Dialog::new(
        "Kaydedilmemiş iş",
        vec![
            format!("\"{job}\" iş tanımında kaydedilmemiş değişiklikler var."),
            "Şimdi devam ederseniz bu değişiklikler kaybolur. (Daha önce UYGULADIYSANIZ uygulanan hâli geçmişte zaten saklıdır.)".into(),
        ],
        vec![
            DialogButton::new("save", format!("Kaydet ve {v}")),
            DialogButton::new("discard", format!("Kaydetmeden {v}")).danger(),
            DialogButton::new("back", "Düzenlemeye dön"),
        ],
        2,
    );
    dlg.width = 70;
    UnsavedModal { dlg, then }
}

impl Modal for UnsavedModal {
    fn id(&self) -> &'static str {
        "unsaved"
    }
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        self.dlg.render(f, area, &theme_of(app), hits);
    }
    fn on_action(&mut self, act: &Action, app: &mut App) -> ModalResult {
        match self.dlg.handle(act) {
            Some(ButtonId("save")) => ModalResult::Answer(ButtonId("save")),
            Some(ButtonId("discard")) => {
                app.discard_unsaved_job();
                ModalResult::CloseThen(self.then.clone())
            }
            Some(_) => ModalResult::Close,
            None => ModalResult::Stay,
        }
    }
}
