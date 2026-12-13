//! Ekran ve pencere kayit tablosu: `Target` -> ekran, `ModalKind` -> pencere.
//!
//! Ekran aileleri: `menu`, `help` (cekirdek); hesaplar ve sorgular: `onboarding`,
//! `account_form`, `accounts`, `zones`, `records`; is: `jobs`, `editor/` (E1), `mismatch`; onizleme
//! ve uygulama: `scan`, `preview`, `detail`, `confirm`, `applying`, `result`; gecmis: `history`,
//! `run_detail`, `rollback`.

pub mod account_form;
pub mod accounts;
pub mod applying;
pub mod confirm;
pub mod detail;
pub mod editor;
pub mod help;
pub mod history;
pub mod jobs;
pub mod menu;
pub mod mismatch;
pub mod onboarding;
pub mod preview;
pub mod records;
pub mod result;
pub mod rollback;
pub mod run_detail;
pub mod scan;
pub mod zones;

use super::action::{ModalKind, Target};
use super::modals;
use super::screen::{Modal, Screen};

/// Hedef ekrani kurar. Hesap gerektiren hedeflerin `AccountPicker` ile sarilmasi shell'dedir.
pub fn make_screen(t: Target) -> Box<dyn Screen> {
    match t {
        Target::Menu => Box::new(menu::Menu::new()),
        Target::Help { for_screen } => Box::new(help::Help::new(for_screen)),
        // A
        Target::Welcome => onboarding::welcome(),
        Target::TokenGuide => onboarding::token_guide(),
        Target::AccountForm { edit, onboarding } => account_form::new(edit, onboarding),
        Target::VerifyResult {
            profile,
            onboarding,
        } => onboarding::verify_result(profile, onboarding),
        Target::Accounts => accounts::list(),
        Target::AccountPicker { then } => accounts::picker(*then),
        Target::CfAccounts { pick_for_job } => accounts::cf_accounts(pick_for_job),
        Target::Zones => zones::new(),
        Target::Records { prefill } => records::new(prefill),
        // B
        Target::Jobs { select } => jobs::new(select),
        Target::Editor(start) => editor::new(start),
        // C
        Target::Scan(purpose) => scan::new(purpose),
        Target::Preview => preview::new(),
        Target::Detail { item } => detail::new(item),
        Target::ConfirmApply => confirm::new(),
        Target::Applying => applying::new(),
        Target::Result => result::new(),
        // D
        Target::History {
            select_run,
            log_tab,
        } => history::new(select_run, log_tab),
        Target::RunDetail { run_id } => run_detail::new(run_id),
    }
}

/// Pencereyi kurar.
pub fn make_modal(k: ModalKind) -> Box<dyn Modal> {
    match k {
        ModalKind::Ask(spec) => Box::new(modals::ask::modal(spec)),
        ModalKind::Unsaved { job, then } => Box::new(modals::unsaved::modal(&job, *then)),
        ModalKind::Quit => Box::new(modals::quit::modal()),
        ModalKind::ApplyQuit => Box::new(modals::apply_quit::modal()),
        ModalKind::File(spec) => Box::new(modals::file::modal(spec)),
        ModalKind::Error(spec) => Box::new(modals::error::modal(spec)),
        ModalKind::List(spec) => Box::new(modals::list::modal(spec)),
        ModalKind::Mismatch {
            job_account,
            selected,
            then,
        } => mismatch::modal(job_account, selected, *then),
        ModalKind::StopApply => applying::stop_modal(),
        ModalKind::RollbackStart { run_id } => rollback::modal(run_id),
    }
}
