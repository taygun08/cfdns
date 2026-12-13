//! G3 — Geri alma başlatma penceresi (G1/G2/U2 üzerinde) (v2: başlıkta `↺`).
//!
//! Spesifikasyon §3.D G3:
//! - Geri almanın ne yapacağını sade dille anlatır; önce ÖNİZLEME gelir (bu adımda hiçbir şey
//!   değişmez).
//! - Yarım uyarı bloğu yalnız `RunSummary::finished_at == None` iken; işlem zaten geri alınmışsa
//!   ek uyarı satırı.
//! - "Kullanılacak hesap" açılır listesi (CLI `rollback --profile`): varsayılan işlemin hesabı;
//!   farklı hesap seçilirse uyarı. İşlemin hesabı ayarlarda yoksa seçili hesapla açılır.
//! - `[ Geri alma önizlemesini hazırla ]` → `app.start_rollback(run, hesap)`; başarılıysa
//!   `CloseThen(Push(Scan(Rollback)))` (C'nin P0'ı → R1). Hesap kullanılamıyorsa pencere hata
//!   görünümüne geçer: `✗ Geri alma için '<hesap>' hesabı kullanılamıyor: … Hiçbir şey
//!   değişmedi.` `[> Hesaplara git <] [ Kapat ]`.

use chrono::{DateTime, Utc};
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::journal::{self, RunSummary};
use crate::tui::action::{Action, ModalResult, Nav, ScanPurpose, Target};
use crate::tui::app::App;
use crate::tui::hit::{ButtonId, FieldId, HitMap, HitTarget, ListId};
use crate::tui::modals::{theme_of, Dialog, DialogButton, LAYER};
use crate::tui::screen::Modal;
use crate::tui::text::journal_text::{run_job_label, time_with_da};
use crate::tui::text::{first_line, fmt_time_tr, truncate, wrap_text};
use crate::tui::theme::Theme;
use crate::tui::widgets::width_of;

/// Stilli metin satırı.
type Styled = (String, Style);

const ACCOUNT: FieldId = FieldId("rb.account");
const ACCOUNT_LIST: ListId = ListId("rb.account");
const PREPARE: ButtonId = ButtonId("rb.prepare");
const CANCEL: ButtonId = ButtonId("rb.cancel");
const GO_ACCOUNTS: ButtonId = ButtonId("rb.accounts");
const CLOSE: ButtonId = ButtonId("rb.close");

/// G3 — `run_id` için geri alma penceresi.
pub fn modal(run_id: String) -> Box<dyn Modal> {
    Box::new(RollbackStart::new(run_id))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Account,
    Button(usize),
}

/// Hata görünümü (pencere içinde W-HATA düzeni).
#[derive(Debug, Clone)]
struct Failure {
    lines: Vec<String>,
    /// `[ Hesaplara git ]` gösterilsin mi?
    accounts_button: bool,
}

pub struct RollbackStart {
    run_id: String,
    loaded: bool,
    summary: Option<RunSummary>,
    rolled_back: Option<DateTime<Utc>>,
    accounts: Vec<String>,
    selected: usize,
    open: bool,
    list_cursor: usize,
    focus: Focus,
    failure: Option<Failure>,
}

impl RollbackStart {
    pub fn new(run_id: String) -> Self {
        RollbackStart {
            run_id,
            loaded: false,
            summary: None,
            rolled_back: None,
            accounts: vec![],
            selected: 0,
            open: false,
            list_cursor: 0,
            focus: Focus::Button(0),
            failure: None,
        }
    }

    fn load(&mut self, app: &App) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let root = app.config.log_root();
        self.accounts = app.config.accounts.keys().cloned().collect();
        match journal::load_run_summary(&root, &self.run_id) {
            Ok(s) => {
                self.rolled_back = journal::list_runs(&root).ok().and_then(|runs| {
                    runs.iter()
                        .find(|r| r.rollback_of.as_deref() == Some(self.run_id.as_str()))
                        .map(|r| r.started_at)
                });
                // Varsayılan: işlemin hesabı; ayarlarda yoksa seçili hesap; yoksa ilk hesap.
                self.selected = self
                    .accounts
                    .iter()
                    .position(|a| *a == s.profile)
                    .or_else(|| {
                        app.profile
                            .as_ref()
                            .and_then(|p| self.accounts.iter().position(|a| a == p))
                    })
                    .unwrap_or(0);
                self.summary = Some(s);
                if self.accounts.is_empty() {
                    self.fail(
                        vec![
                            "Tanımlı bir Cloudflare hesabı yok; geri alma bir hesapla yapılır."
                                .into(),
                            "Ne yapabilirsiniz: Cloudflare hesapları ekranından hesap ekleyin. Hiçbir şey değişmedi."
                                .into(),
                        ],
                        true,
                    );
                }
            }
            Err(e) => self.fail(
                vec![
                    format!("Bu işlem bulunamadı: {}", first_line(&format!("{e:#}"))),
                    "Ne yapabilirsiniz: geçmiş listesini yenileyin. Hiçbir şey değişmedi.".into(),
                ],
                false,
            ),
        }
    }

    fn fail(&mut self, lines: Vec<String>, accounts_button: bool) {
        self.failure = Some(Failure {
            lines,
            accounts_button,
        });
        self.open = false;
        self.focus = Focus::Button(0);
    }

    /// Seçili hesap.
    pub fn account(&self) -> Option<&str> {
        self.accounts.get(self.selected).map(String::as_str)
    }

    fn run_profile(&self) -> Option<&str> {
        self.summary.as_ref().map(|s| s.profile.as_str())
    }

    /// Seçilen hesap işlemin hesabından farklı mı (ya da işlemin hesabı ayarlarda yok mu)?
    fn different_account(&self) -> bool {
        match (self.run_profile(), self.account()) {
            (Some(rp), Some(a)) => rp != a,
            _ => false,
        }
    }

    fn buttons(&self) -> Vec<DialogButton> {
        match &self.failure {
            Some(f) if f.accounts_button => vec![
                DialogButton::new(GO_ACCOUNTS.0, "Hesaplara git"),
                DialogButton::new(CLOSE.0, "Kapat"),
            ],
            Some(_) => vec![DialogButton::new(CLOSE.0, "Kapat")],
            None => vec![
                DialogButton::new(PREPARE.0, "Geri alma önizlemesini hazırla"),
                DialogButton::new(CANCEL.0, "Vazgeç"),
            ],
        }
    }

    fn title(&self, rb_glyph: &str) -> String {
        if self.failure.is_some() {
            return "✗ Bir sorun oluştu".into();
        }
        match &self.summary {
            Some(s) => format!(
                "{} Geri al — {} ({})",
                rb_glyph,
                run_job_label(s),
                fmt_time_tr(&s.started_at)
            ),
            None => format!("{} Geri al — {}", rb_glyph, self.run_id),
        }
    }

    /// Hesap alanının üstündeki ve altındaki metin satırları: (üst, alt).
    fn text_blocks(&self, theme: &Theme) -> (Vec<Styled>, Vec<Styled>) {
        let g = theme.g;
        let base = theme.base();
        let warn = theme.warn();
        let mut top: Vec<(String, Style)> = vec![
            (
                "Bu işlemde yapılan başarılı değişikliklerin TERSİ hazırlanır:".into(),
                base,
            ),
            (
                "  eklenenler silinir, silinenler geri eklenir,".into(),
                base,
            ),
            ("  güncellenenler eski değerine döner.".into(), base),
            (
                "Önce ÖNİZLEME gösterilir; bu adımda hiçbir şey değişmez.".into(),
                theme.bold(),
            ),
            (String::new(), base),
        ];
        if let Some(s) = &self.summary {
            if s.finished_at.is_none() {
                for l in [
                    format!(
                        "{} Bu işlem YARIM kalmış (program kesilmiş ya da durdurulmuş).",
                        g.warn
                    ),
                    "  Sonucu kaydedilmemiş kalemler Cloudflare'deki ŞU ANKİ durumla".into(),
                    "  karşılaştırılır, önizlemede \"? belirsiz\" diye işaretlenir ve".into(),
                    "  varsayılan olarak SEÇİLİ GELMEZ. Bunları dikkatle inceleyin.".into(),
                ] {
                    top.push((l, warn));
                }
                top.push((String::new(), base));
            }
            if let Some(t) = &self.rolled_back {
                top.push((
                    format!(
                        "{} Bu işlem {} zaten geri alındı; tekrar geri almak çakışma üretebilir.",
                        g.warn,
                        time_with_da(t)
                    ),
                    warn,
                ));
                top.push((String::new(), base));
            }
            if s.rollback_of.is_some() {
                top.push((
                    format!(
                        "{} Bu bir geri alma işlemidir; onu geri almak ilk değişiklikleri yeniden yapar.",
                        g.info
                    ),
                    base,
                ));
                top.push((String::new(), base));
            }
        }
        let mut bottom: Vec<(String, Style)> = vec![];
        if self.different_account() {
            let rp = self.run_profile().unwrap_or("?");
            let missing = !self.accounts.iter().any(|a| a == rp);
            let mut w = format!(
                "{} İşlem '{rp}' ile yapılmıştı; farklı hesapla geri alma yalnızca aynı alan adlarına erişimi varsa çalışır.",
                g.warn
            );
            if missing {
                w.push_str(&format!(" ('{rp}' hesabı artık tanımlı değil.)"));
            }
            bottom.push((w, warn));
        }
        bottom.push((
            "Sonradan elle değiştirilmiş kayıtlara dokunulmaz (çakışma).".into(),
            base,
        ));
        bottom.push((
            "Geri alma da yeni bir işlem olarak geçmişe kaydedilir.".into(),
            base,
        ));
        (top, bottom)
    }

    fn press(&mut self, id: ButtonId, app: &mut App) -> ModalResult {
        match id {
            CANCEL | CLOSE => ModalResult::Close,
            GO_ACCOUNTS => ModalResult::CloseThen(Nav::Push(Target::Accounts)),
            PREPARE => self.prepare(app),
            _ => ModalResult::Stay,
        }
    }

    fn prepare(&mut self, app: &mut App) -> ModalResult {
        if app.apply_running() {
            app.set_warn("Uygulama sürerken geri alma başlatılamaz; önce bitmesini bekleyin.");
            return ModalResult::Stay;
        }
        let Some(acc) = self.account().map(str::to_string) else {
            app.set_warn("Önce bir Cloudflare hesabı ekleyin.");
            return ModalResult::Stay;
        };
        if app.start_rollback(&self.run_id, &acc) {
            return ModalResult::CloseThen(Nav::Push(Target::Scan(ScanPurpose::Rollback)));
        }
        let msg = app
            .status
            .as_ref()
            .map(|s| s.text.clone())
            .unwrap_or_else(|| format!("Geri alma için '{acc}' hesabı kullanılamıyor."));
        let mut msg = first_line(&msg).trim_end_matches('.').to_string();
        msg.push('.');
        self.fail(
            vec![
                format!("{msg} Hiçbir şey değişmedi."),
                "Ne yapabilirsiniz: hesabın token'ını kontrol edin (Cloudflare hesapları › Test et) ya da bu pencereyi kapatıp başka bir hesap seçin."
                    .into(),
            ],
            true,
        );
        ModalResult::Stay
    }

    fn n_buttons(&self) -> usize {
        self.buttons().len()
    }

    fn pick(&mut self, i: usize) {
        if i < self.accounts.len() {
            self.selected = i;
        }
        self.open = false;
    }
}

/// Girintiyi koruyarak sarar.
fn wrap_indent(s: &str, w: usize) -> Vec<String> {
    if s.is_empty() {
        return vec![String::new()];
    }
    let indent = s.len() - s.trim_start().len();
    let pre = " ".repeat(indent);
    wrap_text(s.trim_start(), w.saturating_sub(indent).max(8))
        .into_iter()
        .map(|l| format!("{pre}{l}"))
        .collect()
}

impl Modal for RollbackStart {
    fn id(&self) -> &'static str {
        "rollback_start"
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        self.load(app);
        let theme = theme_of(app);
        let mut dlg = Dialog::new(self.title(theme.g.rollback), vec![], self.buttons(), 0);
        dlg.width = 76;
        dlg.focus = match self.focus {
            Focus::Button(i) => i,
            Focus::Account => usize::MAX, // hiçbir düğme odakta değil
        };
        let tw = (dlg.width.min(area.width).saturating_sub(4)) as usize;
        if let Some(fl) = &self.failure {
            let lines: Vec<String> = fl.lines.iter().flat_map(|l| wrap_indent(l, tw)).collect();
            let (inner, r) = dlg.render_with(f, area, &theme, hits, lines.len() as u16);
            let end = (r.y + r.height).min((inner.y + inner.height).saturating_sub(1));
            for (i, l) in lines.iter().enumerate() {
                let y = r.y + i as u16;
                if y >= end {
                    break;
                }
                let st = if i == 0 { theme.danger() } else { theme.base() };
                f.buffer_mut().set_line(
                    r.x + 1,
                    y,
                    &Line::styled(l.clone(), st),
                    r.width.saturating_sub(1),
                );
            }
            return;
        }
        let (top, bottom) = self.text_blocks(&theme);
        let wrap = |v: &[(String, Style)]| -> Vec<(String, Style)> {
            v.iter()
                .flat_map(|(l, s)| wrap_indent(l, tw).into_iter().map(move |x| (x, *s)))
                .collect()
        };
        let top = wrap(&top);
        let bottom = wrap(&bottom);
        let total = top.len() + 1 + bottom.len();
        let (inner, r) = dlg.render_with(f, area, &theme, hits, total as u16);
        // Düğme satırının üstünde kal (pencere ekrana sığmayacak kadar uzunsa alt satırlar kesilir).
        let end = (r.y + r.height).min((inner.y + inner.height).saturating_sub(1));
        let mut y = r.y;
        let put = |f: &mut Frame, y: u16, l: &str, st: Style| {
            f.buffer_mut().set_line(
                r.x + 1,
                y,
                &Line::styled(l.to_string(), st),
                r.width.saturating_sub(1),
            );
        };
        for (l, st) in &top {
            if y >= end {
                return;
            }
            put(f, y, l, *st);
            y += 1;
        }
        // Hesap alanı
        let field_y = y;
        if y < end {
            let label = "Kullanılacak hesap: ";
            let val = self.account().unwrap_or("(hesap yok)");
            let field = format!("[ {val} {}]", theme.g.dropdown);
            let fx = r.x + 1 + width_of(label);
            let fw = width_of(&field).min((r.x + r.width).saturating_sub(fx));
            let note = if self.different_account() {
                ""
            } else {
                "  (işlemin yapıldığı hesap)"
            };
            let fst = if self.focus == Focus::Account {
                theme.focus()
            } else {
                theme.base()
            };
            let line = Line::from(vec![
                Span::styled(label.to_string(), theme.bold()),
                Span::styled(field.clone(), fst),
                Span::styled(note.to_string(), theme.dim()),
            ]);
            f.buffer_mut()
                .set_line(r.x + 1, y, &line, r.width.saturating_sub(1));
            hits.add(Rect::new(fx, y, fw, 1), LAYER, HitTarget::Field(ACCOUNT));
            y += 1;
        }
        for (l, st) in &bottom {
            if y >= end {
                break;
            }
            put(f, y, l, *st);
            y += 1;
        }
        // Açık liste: hesap alanının altındaki satırların ÜSTÜNE çizilir (katman 2, sonra
        // kaydedildiği için tıklamada üstte).
        if self.open && !self.accounts.is_empty() {
            let room = end.saturating_sub(field_y + 1).max(1) as usize;
            let n = self.accounts.len();
            let vis = n.min(room);
            let start = self
                .list_cursor
                .saturating_sub(vis.saturating_sub(1))
                .min(n - vis);
            let lx = r.x + 1 + width_of("Kullanılacak hesap: ");
            let lw = self
                .accounts
                .iter()
                .map(|a| width_of(a) + 4)
                .max()
                .unwrap_or(10)
                .max(16)
                .min((r.x + r.width).saturating_sub(lx));
            for (k, i) in (start..start + vis).enumerate() {
                let ly = field_y + 1 + k as u16;
                let cur = i == self.list_cursor;
                let mark = if cur { theme.g.cursor } else { " " };
                let txt = truncate(&format!("{mark} {}", self.accounts[i]), lw as usize);
                let txt = format!("{txt:<w$}", w = lw as usize);
                let st = if cur { theme.focus() } else { theme.base() };
                f.buffer_mut().set_span(lx, ly, &Span::styled(txt, st), lw);
                hits.add(
                    Rect::new(lx, ly, lw, 1),
                    LAYER,
                    HitTarget::Row {
                        list: ACCOUNT_LIST,
                        index: i,
                    },
                );
            }
        }
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> ModalResult {
        self.load(app);
        let nb = self.n_buttons();
        // Fare / kısayol: düğme
        if let Action::Press(id) = act {
            return self.press(*id, app);
        }
        if self.failure.is_some() {
            // Hata görünümü: yalnız düğmeler.
            let i = match self.focus {
                Focus::Button(i) => i.min(nb - 1),
                Focus::Account => 0,
            };
            return match act {
                Action::Left | Action::Up | Action::FocusPrev => {
                    self.focus = Focus::Button((i + nb - 1) % nb);
                    ModalResult::Stay
                }
                Action::Right | Action::Down | Action::FocusNext => {
                    self.focus = Focus::Button((i + 1) % nb);
                    ModalResult::Stay
                }
                Action::Activate | Action::Toggle => {
                    let id = self.buttons()[i].id;
                    self.press(id, app)
                }
                Action::Back => ModalResult::Close,
                _ => ModalResult::Stay,
            };
        }
        // Açık hesap listesi
        if self.open {
            let n = self.accounts.len();
            match act {
                Action::Up => self.list_cursor = self.list_cursor.saturating_sub(1),
                Action::Down => self.list_cursor = (self.list_cursor + 1).min(n.saturating_sub(1)),
                Action::Activate | Action::Toggle => self.pick(self.list_cursor),
                Action::Click {
                    target: HitTarget::Row { list, index },
                    ..
                } if *list == ACCOUNT_LIST => self.pick(*index),
                Action::Back
                | Action::Click {
                    target: HitTarget::Field(_),
                    ..
                } => self.open = false,
                Action::FocusNext => {
                    self.open = false;
                    self.focus = Focus::Button(0);
                }
                _ => {}
            }
            return ModalResult::Stay;
        }
        match act {
            Action::Click {
                target: HitTarget::Field(id),
                ..
            } if *id == ACCOUNT => {
                self.focus = Focus::Account;
                self.open = true;
                self.list_cursor = self.selected;
                ModalResult::Stay
            }
            Action::Back => ModalResult::Close,
            _ => match self.focus {
                Focus::Account => match act {
                    Action::Activate | Action::Toggle => {
                        self.open = true;
                        self.list_cursor = self.selected;
                        ModalResult::Stay
                    }
                    Action::Left | Action::Right => {
                        let n = self.accounts.len().max(1);
                        self.selected = if matches!(act, Action::Right) {
                            (self.selected + 1) % n
                        } else {
                            (self.selected + n - 1) % n
                        };
                        ModalResult::Stay
                    }
                    Action::Down | Action::FocusNext => {
                        self.focus = Focus::Button(0);
                        ModalResult::Stay
                    }
                    Action::Up | Action::FocusPrev => {
                        self.focus = Focus::Button(nb - 1);
                        ModalResult::Stay
                    }
                    _ => ModalResult::Stay,
                },
                Focus::Button(i) => match act {
                    Action::Left => {
                        self.focus = Focus::Button((i + nb - 1) % nb);
                        ModalResult::Stay
                    }
                    Action::Right => {
                        self.focus = Focus::Button((i + 1) % nb);
                        ModalResult::Stay
                    }
                    Action::FocusNext => {
                        self.focus = if i + 1 < nb {
                            Focus::Button(i + 1)
                        } else {
                            Focus::Account
                        };
                        ModalResult::Stay
                    }
                    Action::FocusPrev => {
                        self.focus = if i > 0 {
                            Focus::Button(i - 1)
                        } else {
                            Focus::Account
                        };
                        ModalResult::Stay
                    }
                    Action::Up => {
                        self.focus = Focus::Account;
                        ModalResult::Stay
                    }
                    Action::Activate | Action::Toggle => {
                        let id = self.buttons()[i.min(nb - 1)].id;
                        self.press(id, app)
                    }
                    _ => ModalResult::Stay,
                },
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AccountProfile;
    use crate::tui::screen::ScreenId;
    use crate::tui::screens::history::tests::{sample_history, tui_with_logs};
    use crate::tui::testkit::{click_label, key, push, render, text};
    use crossterm::event::KeyCode;

    const OK_RUN: &str = "20261210T143000Z-mx-dmarc";
    const HALF_RUN: &str = "20261210T091200Z-spf-guncelle";

    fn open(dir: &std::path::Path, select: &str) -> crate::tui::shell::Tui {
        let mut t = tui_with_logs(dir);
        push(
            &mut t,
            Target::History {
                select_run: Some(select.into()),
                log_tab: false,
            },
        );
        crate::tui::testkit::ch(&mut t, 'r');
        assert_eq!(t.modal_id(), Some("rollback_start"));
        t
    }

    #[test]
    fn finished_run_window_has_no_unfinished_block_but_rolled_back_note() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = open(dir.path(), OK_RUN);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Geri al — mx-dmarc"), "{s}");
        assert!(s.contains("TERSİ hazırlanır"), "{s}");
        assert!(s.contains("bu adımda hiçbir şey değişmez"), "{s}");
        assert!(!s.contains("YARIM"), "{s}");
        assert!(s.contains("zaten geri alındı"), "{s}");
        assert!(s.contains("Kullanılacak hesap: [ ornek ▾]"), "{s}");
        assert!(s.contains("(işlemin yapıldığı hesap)"), "{s}");
        assert!(s.contains("[ Geri alma önizlemesini hazırla ]"), "{s}");
        assert!(s.contains("[ Vazgeç ]"), "{s}");
        // Esc = Vazgeç
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.modal_id(), None);
        assert_eq!(t.top_id(), Some(ScreenId::History));
    }

    #[test]
    fn unfinished_run_shows_warning_block_and_missing_account() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = open(dir.path(), HALF_RUN);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("YARIM kalmış"), "{s}");
        assert!(s.contains("SEÇİLİ GELMEZ"), "{s}");
        // işlemin hesabı (musteri-x) ayarlarda yok: seçili hesapla açılır + uyarı
        assert!(s.contains("[ ornek ▾]"), "{s}");
        assert!(s.contains("İşlem 'musteri-x' ile yapılmıştı"), "{s}");
        // ASCII kipinde de simge kaçmaz
        t.app.ascii = true;
        let s = text(&render(&mut t, 80, 24));
        for g in "✓✗⚠▶▸▾●↺█░ℹ…›─│".chars() {
            assert!(!s.contains(g), "{g}\n{s}");
        }
    }

    #[test]
    fn account_dropdown_changes_account_and_warns() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = tui_with_logs(dir.path());
        t.app.config.accounts.insert(
            "musteri-x".into(),
            AccountProfile {
                api_token_env: Some("CF_TOKEN_MX_YOK".into()),
                ..Default::default()
            },
        );
        push(
            &mut t,
            Target::History {
                select_run: Some(OK_RUN.into()),
                log_tab: false,
            },
        );
        crate::tui::testkit::ch(&mut t, 'r');
        // fareyle alanı aç, ikinci hesabı seç
        assert!(click_label(&mut t, "[ ornek ▾]"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("▶ ornek"), "{s}");
        let b = render(&mut t, 80, 24);
        let (x, y) = crate::tui::testkit::find(&b, "  musteri-x").unwrap();
        crate::tui::testkit::mouse(
            &mut t,
            crossterm::event::MouseEventKind::Down(crossterm::event::MouseButton::Left),
            x + 3,
            y,
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("[ musteri-x ▾]"), "{s}");
        assert!(s.contains("İşlem 'ornek' ile yapılmıştı"), "{s}");
        // klavyeyle (odak hesap alanında): ← ile önceki hesap
        key(&mut t, KeyCode::Left);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("[ ornek ▾]"), "{s}");
        assert!(!s.contains("ile yapılmıştı"), "{s}");
    }

    #[test]
    fn prepare_with_unusable_account_shows_error_view() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = tui_with_logs(dir.path());
        // Kullanıcının ortamında CF_API_TOKEN_ORNEK tanımlı olabilir: benzersiz, token'sız
        // bir hesap kullan.
        t.app.config.accounts.clear();
        t.app.config.accounts.insert(
            "dtest-yok".into(),
            AccountProfile {
                api_token_env: Some("CFDNS_DTEST_KESINLIKLE_YOK".into()),
                ..Default::default()
            },
        );
        push(
            &mut t,
            Target::History {
                select_run: Some(OK_RUN.into()),
                log_tab: false,
            },
        );
        crate::tui::testkit::ch(&mut t, 'r');
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("[ dtest-yok ▾]"), "{s}");
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.modal_id(), Some("rollback_start"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Bir sorun oluştu"), "{s}");
        assert!(
            s.contains("Geri alma için 'dtest-yok' hesabı kullanılamıyor"),
            "{s}"
        );
        assert!(s.contains("Hiçbir şey değişmedi."), "{s}");
        assert!(
            s.contains("[ Hesaplara git ]") && s.contains("[ Kapat ]"),
            "{s}"
        );
        assert!(t.app.scan.is_none());
        // Hesaplara git
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.modal_id(), None);
        assert_eq!(t.top_id(), Some(ScreenId::Accounts));
    }

    #[tokio::test]
    async fn prepare_starts_rollback_scan() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = tui_with_logs(dir.path());
        t.app.config.accounts.insert(
            "ornek".into(),
            AccountProfile {
                api_token: Some("test-token-degeri".into()),
                ..Default::default()
            },
        );
        push(
            &mut t,
            Target::History {
                select_run: Some(OK_RUN.into()),
                log_tab: false,
            },
        );
        crate::tui::testkit::ch(&mut t, 'r');
        assert!(click_label(&mut t, "[ Geri alma önizlemesini hazırla ]"));
        assert_eq!(t.modal_id(), None);
        assert_eq!(t.top_id(), Some(ScreenId::Scan));
        let scan = t.app.scan.as_ref().expect("geri alma taraması başladı");
        assert_eq!(scan.rollback_of.as_deref(), Some(OK_RUN));
        t.app.cancel_task();
    }

    #[test]
    fn missing_run_shows_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let mut t = tui_with_logs(dir.path());
        t.open_modal(crate::tui::action::ModalKind::RollbackStart {
            run_id: "yok".into(),
        });
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Bu işlem bulunamadı"), "{s}");
        assert!(s.contains("Hiçbir şey değişmedi."), "{s}");
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.modal_id(), None);
    }

    /// v2: başlıkta `↺` (ASCII'de karşılığı); 80x24 ve 120x40'ta pencere ve düğmeler görünür.
    #[test]
    fn g3_title_glyph_and_sizes() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = open(dir.path(), HALF_RUN);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("↺ Geri al — spf-guncelle"), "{s}");
        let big = text(&render(&mut t, 120, 40));
        assert!(big.contains("↺ Geri al — spf-guncelle"), "{big}");
        assert!(big.contains("[ Geri alma önizlemesini hazırla ]"), "{big}");
        t.app.ascii = true;
        let s = text(&render(&mut t, 80, 24));
        assert!(!s.contains('↺'), "{s}");
        assert!(s.contains("Geri al — spf-guncelle"), "{s}");
    }
}
