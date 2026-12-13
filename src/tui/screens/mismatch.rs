//! W-UYUSMAZ — Hesap uyuşmazlığı penceresi. Spesifikasyon §3.B W-UYUSMAZ.
//!
//! - Varsayılan (odak): işin hesabına geç (`app.select_profile(job_account)`; W-SECICI olmadan).
//! - "<seçili> ile devam et": seçim değişmez; şerit Core'da kalıcıdır (`app.job_mismatch()`).
//! - `then` önizleme ise (`Push(Scan(Plan))`) pencere kapanmadan önce `app.start_plan()` çağrılır;
//!   başlatılamazsa (mesaj yazılmıştır) yalnızca kapanır.
//! - İşin hesabı ayar dosyasında yoksa ilk düğme devre dışı, nedeni pencerede yazar.
//! - Esc: hiçbir şey yapmadan kapatır.

use ratatui::layout::Rect;
use ratatui::Frame;

use crate::tui::action::{Action, ModalResult, Nav, ScanPurpose, Target};
use crate::tui::app::App;
use crate::tui::hit::{ButtonId, HitMap};
use crate::tui::modals::{theme_of, Dialog, DialogButton};
use crate::tui::screen::Modal;

const B_SWITCH: ButtonId = ButtonId("mismatch.switch");
const B_CONTINUE: ButtonId = ButtonId("mismatch.continue");

pub struct MismatchModal {
    job_account: String,
    then: Nav,
    dlg: Dialog,
    built: bool,
    selected: String,
}

/// W-UYUSMAZ. `then`: kullanıcı devam ederse yapılacak gezinme.
pub fn modal(job_account: String, selected: String, then: Nav) -> Box<dyn Modal> {
    Box::new(MismatchModal::new(job_account, selected, then))
}

impl MismatchModal {
    pub fn new(job_account: String, selected: String, then: Nav) -> Self {
        let dlg = Dialog::new(
            "Hesap uyuşmazlığı",
            vec![],
            vec![
                DialogButton::new(B_SWITCH.0, format!("{job_account} hesabına geç")),
                DialogButton::new(B_CONTINUE.0, format!("{selected} ile devam et")),
            ],
            0,
        );
        MismatchModal {
            job_account,
            then,
            dlg,
            built: false,
            selected,
        }
    }

    /// İlk çizimde/eylemde ayar dosyasına bakar (kurucu `App` almaz).
    fn build(&mut self, app: &App) {
        if self.built {
            return;
        }
        self.built = true;
        let can = app.config.accounts.contains_key(&self.job_account);
        let mut lines = vec![
            format!(
                "Bu iş \"{}\" hesabı için yazılmış; şu an seçili hesap \"{}\". Önizleme ve uygulama SEÇİLİ hesapla yapılır.",
                self.job_account, self.selected
            ),
            String::new(),
        ];
        if !can {
            self.dlg.buttons[0].enabled = false;
            self.dlg.focus = 1;
            lines.insert(
                1,
                format!(
                    "‹{} hesabına geç› Bu adda hesap tanımlı değil.",
                    self.job_account
                ),
            );
        }
        self.dlg.lines = lines;
    }

    fn proceed(&mut self, app: &mut App) -> ModalResult {
        let then = std::mem::replace(&mut self.then, Nav::Stay);
        if matches!(then, Nav::Push(Target::Scan(ScanPurpose::Plan))) {
            if app.start_plan() {
                return ModalResult::CloseThen(then);
            }
            return ModalResult::Close;
        }
        ModalResult::CloseThen(then)
    }
}

impl Modal for MismatchModal {
    fn id(&self) -> &'static str {
        "mismatch"
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        self.build(app);
        self.dlg.render(f, area, &theme_of(app), hits);
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> ModalResult {
        self.build(app);
        if matches!(act, Action::Back) {
            return ModalResult::Close;
        }
        match self.dlg.handle(act) {
            Some(B_SWITCH) => {
                let a = self.job_account.clone();
                app.select_profile(&a);
                app.set_info(format!("Seçili hesap: {a}"));
                self.proceed(app)
            }
            Some(B_CONTINUE) => self.proceed(app),
            _ => ModalResult::Stay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::action::ModalKind;
    use crate::tui::testkit::*;
    use crossterm::event::KeyCode;

    #[test]
    fn mismatch_modal_renders_and_switches() {
        let mut t = test_tui();
        t.app
            .config
            .accounts
            .insert("musteri-x".into(), Default::default());
        t.apply_nav(
            Nav::Modal(ModalKind::Mismatch {
                job_account: "musteri-x".into(),
                selected: "ornek".into(),
                then: Box::new(Nav::Push(Target::Accounts)),
            }),
            true,
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Hesap uyuşmazlığı"), "{s}");
        assert!(s.contains("\"musteri-x\" hesabı için yazılmış"), "{s}");
        assert!(s.contains("SEÇİLİ hesapla"), "{s}");
        assert!(s.contains("musteri-x hesabına geç"), "{s}");
        // Varsayılan odak: hesaba geç
        key(&mut t, KeyCode::Enter);
        assert!(t.modal.is_none());
        assert_eq!(t.app.profile.as_deref(), Some("musteri-x"));
        assert_eq!(t.top_id(), Some(crate::tui::screen::ScreenId::Accounts));
    }

    #[test]
    fn mismatch_unknown_account_disables_switch_and_continue_keeps() {
        let mut t = test_tui();
        t.apply_nav(
            Nav::Modal(ModalKind::Mismatch {
                job_account: "yok-hesap".into(),
                selected: "ornek".into(),
                then: Box::new(Nav::Stay),
            }),
            true,
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Bu adda hesap tanımlı değil"), "{s}");
        assert!(s.contains("‹yok-hesap hesabına geç›"), "{s}");
        // Odak "devam et"te
        key(&mut t, KeyCode::Enter);
        assert!(t.modal.is_none());
        assert_eq!(t.app.profile.as_deref(), Some("ornek"));
        // Esc yalnızca kapatır
        t.apply_nav(
            Nav::Modal(ModalKind::Mismatch {
                job_account: "yok-hesap".into(),
                selected: "ornek".into(),
                then: Box::new(Nav::Push(Target::Accounts)),
            }),
            true,
        );
        key(&mut t, KeyCode::Esc);
        assert!(t.modal.is_none());
        assert_eq!(t.top_id(), Some(crate::tui::screen::ScreenId::Menu));
    }
}
