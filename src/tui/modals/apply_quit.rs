//! W-UYGCIKIS — uygulama surerken cikis (U1'de Ctrl+C). Ikinci Ctrl+C shell'de zorla cikar.

use ratatui::layout::Rect;
use ratatui::Frame;

use super::{theme_of, Dialog, DialogButton};
use crate::tui::action::{Action, ModalResult};
use crate::tui::app::App;
use crate::tui::hit::{ButtonId, HitMap};
use crate::tui::screen::Modal;
use crate::tui::theme::BorderKind;

pub struct ApplyQuitModal {
    dlg: Dialog,
}

pub fn modal() -> ApplyQuitModal {
    ApplyQuitModal {
        dlg: Dialog::new(
            "Çıkmak istiyor musunuz?",
            vec![],
            vec![
                DialogButton::new("stop_quit", "Güvenli durdur ve çık").danger(),
                DialogButton::new("back", "Uygulamaya dön"),
            ],
            1,
        )
        .kind(BorderKind::Danger),
    }
}

fn body(app: &App) -> Vec<String> {
    let (done, total) = app
        .apply
        .as_ref()
        .map(|a| (a.done, a.total))
        .unwrap_or((0, 0));
    vec![
        format!("Cloudflare'e değişiklikler uygulanıyor ({done}/{total} tamamlandı)."),
        "Çıkarsanız yeni istek başlatılmaz; başlamış olan bitip kaydedilir, sonra program kapanır. Yapılanları Geçmiş'ten geri alabilirsiniz. (Tekrar Ctrl+C: zorla çıkış — önerilmez.)".into(),
    ]
}

impl Modal for ApplyQuitModal {
    fn id(&self) -> &'static str {
        "apply_quit"
    }
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        self.dlg.lines = body(app);
        self.dlg.render(f, area, &theme_of(app), hits);
    }
    fn on_action(&mut self, act: &Action, app: &mut App) -> ModalResult {
        match self.dlg.handle(act) {
            Some(ButtonId("stop_quit")) => {
                if app.apply_running() {
                    app.cancel_apply_and_quit();
                } else {
                    app.should_quit = true;
                }
                ModalResult::Close
            }
            Some(_) => ModalResult::Close,
            None => ModalResult::Stay,
        }
    }
}
