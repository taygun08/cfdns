//! H1 Cloudflare hesapları, W-SECICI hesap seçici kipi, H2 Token'ın eriştiği hesaplar —
//! (v2 §4.4: hesaplar `Table` + "Seçili" paneli; H2 `Table` + "Ne işe yarar?").
//!
//! - H1 listesi `app.config.accounts` (ada göre sıralı); token'lar hiçbir zaman gösterilmez,
//!   yalnız nereden okunduğu (`auth_source_tr`).
//! - "Bu hesabı kullan": `app.select_profile` (seçer + doğrular). Uygulama sürerken devre dışı.
//!   Yüklü işin hesabı farklıysa W-UYUSMAZ (B'nin penceresi) açılır.
//! - Seçici kipi (`picker(then)`): seçimden sonra `Nav::Replace(then)`.
//! - H2: `QueryKind::Accounts` arka planda; "Bu kimliği kaydet" önce W-SOR ile sorar.
//!   Seçici kipinde (`pick_for_job`) seçilen değer [`kit::take_picked_account_id`] ile E1'e döner.

pub mod kit;

use ratatui::layout::{Constraint, Rect};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use self::kit::{content_focus, put, put_lines, short_id, tilde};
use crate::model::Account;
use crate::tui::action::{Action, AskSpec, ModalKind, Nav, Target};
use crate::tui::app::{App, BgMsg, QueryKind, QueryResult, StatusLevel};
use crate::tui::hit::{ButtonId, HitMap, ListId};
use crate::tui::modals::theme_of;
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::text::accounts_text::{
    auth_source_tr, verify_lines_tr, verify_view, view_short_tr, VerifyView,
};
use crate::tui::text::{first_line, wrap_text};
use crate::tui::theme::Theme;
use crate::tui::widgets::button_bar::render_inline;
use crate::tui::widgets::check_list::{ListCursor, ListEvent};
use crate::tui::widgets::table::{self, Column, TableSpec};
use crate::tui::widgets::{empty, gauge, panel, scrollbar};

const LIST_H1: ListId = ListId("acc.list");
const BTN_CFACC: ButtonId = ButtonId("acc.cfacc");

/// H1 odak durakları.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HF {
    List,
    CfAccounts,
}

/// H1 — Cloudflare hesapları (ve W-SECICI seçici kipi).
pub struct Accounts {
    /// Seçici kipi: seçimden sonra açılacak hedef.
    picker: Option<Target>,
    cursor: ListCursor,
    focus: HF,
    /// İlk gösterimde imleç seçili hesaba konur.
    placed: bool,
}

/// H1 — Cloudflare hesapları.
pub fn list() -> Box<dyn Screen> {
    Box::new(Accounts::new(None))
}

/// W-SECICI — H1'in seçici kipi; seçim sonrası `then` hedefine devam edilir.
pub fn picker(then: Target) -> Box<dyn Screen> {
    Box::new(Accounts::new(Some(then)))
}

impl Accounts {
    fn new(picker: Option<Target>) -> Self {
        Accounts {
            picker,
            cursor: ListCursor::default(),
            focus: HF::List,
            placed: false,
        }
    }

    fn names(app: &App) -> Vec<String> {
        app.profile_names()
    }

    fn current(&self, app: &App) -> Option<String> {
        Self::names(app).get(self.cursor.cursor).cloned()
    }

    fn view_of(app: &App, name: &str) -> VerifyView {
        verify_view(name, app.config.accounts.get(name), app.verify.get(name))
    }

    fn use_selected(&mut self, app: &mut App) -> Nav {
        let Some(name) = self.current(app) else {
            return Nav::Stay;
        };
        if app.apply_running() {
            app.set_warn("İşlem sürerken hesap değiştirilemez.");
            return Nav::Stay;
        }
        app.select_profile(&name);
        if app.verify.get(&name) == Some(&crate::tui::app::VerifyState::Pending) {
            app.set_success(format!("'{name}' seçildi; bağlantı test ediliyor…"));
        }
        let then = match &self.picker {
            Some(t) => Nav::Replace(t.clone()),
            None => Nav::Stay,
        };
        if let Some((job_account, selected)) = app.job_mismatch() {
            return Nav::Modal(ModalKind::Mismatch {
                job_account,
                selected,
                then: Box::new(then),
            });
        }
        then
    }

    fn open_cf_accounts(&mut self, app: &mut App) -> Nav {
        let Some(name) = self.current(app) else {
            return Nav::Stay;
        };
        if app.profile.as_deref() != Some(name.as_str()) {
            if app.apply_running() {
                app.set_warn("İşlem sürerken hesap değiştirilemez.");
                return Nav::Stay;
            }
            app.select_profile(&name);
            app.set_info(format!(
                "'{name}' seçildi; erişilen hesaplar bu hesabın token'ı ile listelenir."
            ));
        }
        Nav::Push(Target::CfAccounts {
            pick_for_job: false,
        })
    }

    /// Tablo satırı: kullanılan (●), hesap, durum (simge + sözcük, renkli), token kaynağı.
    fn row_cells(app: &App, name: &str, t: &Theme) -> Vec<Line<'static>> {
        let cur = app.profile.as_deref() == Some(name);
        let dot = if cur { t.g.dot } else { "" };
        let view = Self::view_of(app, name);
        let st = match &view {
            VerifyView::Active(_) => t.ok(),
            VerifyView::Untested | VerifyView::Pending => t.base(),
            VerifyView::Inactive(_) => t.warn(),
            _ => t.danger(),
        };
        let src = app
            .config
            .accounts
            .get(name)
            .map(|p| auth_source_tr(&p.auth_source(name)))
            .unwrap_or_default();
        vec![
            Line::raw(dot),
            Line::raw(name.to_string()),
            Line::styled(view_short_tr(&view), st),
            Line::raw(src),
        ]
    }
}

impl Screen for Accounts {
    fn id(&self) -> ScreenId {
        if self.picker.is_some() {
            ScreenId::AccountPicker
        } else {
            ScreenId::Accounts
        }
    }

    fn step(&self, _app: &App) -> StepLine {
        if self.picker.is_some() {
            StepLine::new("Hesap seçin", Safety::NoChange)
        } else {
            StepLine::from_menu("Cloudflare hesapları", Safety::NoChange)
        }
    }

    fn info(&self, _app: &App) -> [String; 2] {
        if self.picker.is_some() {
            [
                "Bu işlem bir Cloudflare hesabı gerektiriyor (token'lar asla gösterilmez).".into(),
                "→ Şimdi: devam etmek için bir hesap seçin.".into(),
            ]
        } else {
            [
                "Bu programa tanıttığınız hesaplar. Token'lar hiçbir zaman gösterilmez.".into(),
                "→ Şimdi: çalışmak istediğiniz hesabı seçip [ Bu hesabı kullan ]'a basın.".into(),
            ]
        }
    }

    fn buttons(&self, app: &App) -> Vec<ButtonSpec> {
        let any = !Self::names(app).is_empty();
        let running = app.apply_running();
        let use_label = if self.picker.is_some() {
            "Seç ve devam et"
        } else {
            "Bu hesabı kullan"
        };
        let use_reason = if running {
            "İşlem sürerken hesap değiştirilemez"
        } else {
            "Önce bir hesap ekleyin: [ Yeni (N) ]"
        };
        vec![
            ButtonSpec::new("use", use_label)
                .key('U')
                .primary()
                .enabled_if(any && !running, use_reason),
            ButtonSpec::new("test", "Test et")
                .key('T')
                .enabled_if(any, "Önce bir hesap ekleyin: [ Yeni (N) ]"),
            ButtonSpec::new("new", "Yeni").key('N'),
            ButtonSpec::new("edit", "Düzenle")
                .key('E')
                .enabled_if(any, "Düzenlenecek hesap yok"),
            ButtonSpec::new("back", "Geri"),
        ]
    }

    fn key_hint(&self, _app: &App) -> Option<String> {
        Some(" ↑↓ hareket · Enter kullan · Tab sonraki · Esc geri · F1 yardım".into())
    }

    fn on_show(&mut self, app: &mut App) -> Nav {
        let names = Self::names(app);
        if !self.placed {
            self.placed = true;
            if let Some(i) = app
                .profile
                .as_ref()
                .and_then(|p| names.iter().position(|n| n == p))
            {
                self.cursor.cursor = i;
            }
        }
        self.cursor.clamp(names.len());
        Nav::Stay
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let g = theme.g;
        let names = Self::names(app);
        let list_focus = content_focus(app) && self.focus == HF::List;
        let title = if self.picker.is_some() {
            format!("Hesap seçin {}", names.len())
        } else {
            format!("Hesaplar {}", names.len())
        };
        let n_rows = (names.len() as u16).clamp(1, 7);
        let la = Rect::new(area.x, area.y, area.width, (n_rows + 3).min(area.height));
        let dot_note = format!("{} = şu an kullanılan", g.dot);
        let mut p = panel::Panel::new(&title).focused(list_focus);
        if !names.is_empty() {
            p = p.bottom_right(Line::raw(dot_note.clone()));
        }
        let inner = panel::render(f, la, &theme, hits, 0, &p);
        if names.is_empty() {
            empty::render(
                f,
                inner,
                &theme,
                hits,
                0,
                "Henüz hesap yok. [ Yeni (N) ] ile ekleyin.",
                &[(ButtonId("new"), "Yeni (N)")],
            );
            return;
        }
        const COLS: [Column; 4] = [
            Column::new("", Constraint::Length(1)),
            Column::new("Hesap", Constraint::Length(14)),
            Column::new("Durum", Constraint::Length(17)),
            Column::new("Token nereden okunuyor?", Constraint::Fill(1)),
        ];
        let rows: Vec<Vec<Line>> = names
            .iter()
            .map(|n| Self::row_cells(app, n, &theme))
            .collect();
        table::render(
            f,
            inner,
            &theme,
            hits,
            0,
            &TableSpec {
                list: LIST_H1,
                columns: &COLS,
                rows,
                focused: list_focus,
                scrollbar: table::ScrollbarAt::Border(la),
                ..Default::default()
            },
            &mut self.cursor,
        );
        let Some(name) = names.get(self.cursor.cursor) else {
            return;
        };
        let rest = Rect::new(
            area.x,
            la.y + la.height,
            area.width,
            area.height.saturating_sub(la.height),
        );
        if rest.height < 3 {
            return;
        }
        let prof = app.config.accounts.get(name);
        let dash = "—".to_string();
        let desc = prof
            .and_then(|p| p.description.clone())
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| dash.clone());
        let acc = prof
            .and_then(|p| p.account_id.clone())
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| "— (token'ın gördüğü tüm hesaplar)".into());
        let view = Self::view_of(app, name);
        let when = app
            .verified_at
            .get(name)
            .map(|t| format!(" · {}", crate::tui::text::fmt_time_tr(t)))
            .unwrap_or_default();
        let (label, text) = match &view {
            VerifyView::Active(s) => ("Son test    : ", format!("{} etkin ({s}){when}", g.ok)),
            VerifyView::Untested => ("Son test    : ", view_short_tr(&view)),
            VerifyView::Pending => ("Durum       : ", view_short_tr(&view)),
            _ => ("Durum       : ", verify_lines_tr(&view).join(" ")),
        };
        let st = match &view {
            VerifyView::Active(_) => theme.ok(),
            VerifyView::Untested | VerifyView::Pending => theme.base(),
            VerifyView::Inactive(_) => theme.warn(),
            _ => theme.danger(),
        };
        // Durum satırı sarılır; panel yüksekliği satır sayısına göre (en çok kalan alan).
        let inner_w = rest.width.saturating_sub(4) as usize;
        let indent = label.chars().count();
        let max_status = rest.height.saturating_sub(2 + 4).max(1) as usize;
        let status: Vec<String> = wrap_text(&text, inner_w.saturating_sub(indent))
            .into_iter()
            .take(max_status)
            .collect();
        let mut lines: Vec<Line> = vec![
            Line::from(vec![
                Span::styled("Açıklama    : ", theme.bold()),
                Span::raw(desc),
            ]),
            Line::from(vec![
                Span::styled("Account ID  : ", theme.bold()),
                Span::raw(acc),
            ]),
        ];
        for (i, w) in status.into_iter().enumerate() {
            let lead = if i == 0 {
                Span::styled(label.to_string(), theme.bold())
            } else {
                Span::raw(" ".repeat(indent))
            };
            lines.push(Line::from(vec![lead, Span::styled(w, st)]));
        }
        lines.push(Line::from(vec![
            Span::styled("Ayar dosyası: ", theme.bold()),
            Span::raw(crate::tui::text::trunc_left(
                &tilde(&app.config_path),
                rest.width.saturating_sub(18) as usize,
            )),
        ]));
        let ph = (lines.len() as u16 + 3).min(rest.height);
        let pa = Rect::new(rest.x, rest.y, rest.width, ph);
        let title = format!("Seçili: {name}");
        let inner = panel::render(f, pa, &theme, hits, 0, &panel::Panel::new(&title));
        let used = put_lines(f, inner, &lines);
        if used < inner.height {
            let y = inner.y + used;
            let w = render_inline(
                f,
                inner.x,
                y,
                inner.width,
                &theme,
                hits,
                0,
                BTN_CFACC,
                "Erişilen hesaplar…",
                content_focus(app) && self.focus == HF::CfAccounts,
                true,
            );
            put(
                f,
                inner,
                w + 2,
                used,
                "(bu token'ın gördüğü Cloudflare hesapları)",
                theme.dim(),
            );
        }
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        let n = Self::names(app).len();
        match act {
            Action::FocusEnter { from_end } => {
                if n == 0 {
                    return Nav::Ignored;
                }
                self.focus = if *from_end { HF::CfAccounts } else { HF::List };
                Nav::Stay
            }
            Action::FocusNext => match self.focus {
                HF::List if n > 0 => {
                    self.focus = HF::CfAccounts;
                    Nav::Stay
                }
                _ => Nav::Ignored,
            },
            Action::FocusPrev => match self.focus {
                HF::CfAccounts => {
                    self.focus = HF::List;
                    Nav::Stay
                }
                _ => Nav::Ignored,
            },
            Action::Activate if self.focus == HF::CfAccounts => self.open_cf_accounts(app),
            Action::Press(BTN_CFACC) => self.open_cf_accounts(app),
            Action::Press(ButtonId("use")) => self.use_selected(app),
            Action::Press(ButtonId("test")) => {
                if let Some(name) = self.current(app) {
                    app.start_verify(&name);
                    if app.verify.get(&name) == Some(&crate::tui::app::VerifyState::Pending) {
                        app.set_info(format!("'{name}' test ediliyor…"));
                    }
                }
                Nav::Stay
            }
            Action::Press(ButtonId("new")) => Nav::Push(Target::AccountForm {
                edit: None,
                onboarding: false,
            }),
            Action::Press(ButtonId("edit")) => match self.current(app) {
                Some(name) => Nav::Push(Target::AccountForm {
                    edit: Some(name),
                    onboarding: false,
                }),
                None => Nav::Stay,
            },
            Action::Press(ButtonId("back")) => Nav::Pop,
            Action::Tick | Action::ModalAnswer { .. } => Nav::Stay,
            other => {
                if self.focus != HF::List
                    && matches!(
                        other,
                        Action::Up | Action::Down | Action::Home | Action::End
                    )
                {
                    self.focus = HF::List;
                }
                match self.cursor.handle(other, LIST_H1, n) {
                    ListEvent::Activate(_) => self.use_selected(app),
                    ListEvent::None => match other {
                        Action::Activate if n == 0 => Nav::Ignored,
                        Action::Activate => self.use_selected(app),
                        Action::Click { .. } | Action::Input(_) | Action::Toggle => Nav::Stay,
                        _ => Nav::Ignored,
                    },
                    _ => {
                        if matches!(other, Action::Click { .. }) {
                            self.focus = HF::List;
                        }
                        Nav::Stay
                    }
                }
            }
        }
    }

    fn on_bg(&mut self, _msg: &BgMsg, _app: &mut App) -> Nav {
        Nav::Stay
    }
}

// ---------------------------------------------------------------------------
// H2 — Token'ın eriştiği Cloudflare hesapları
// ---------------------------------------------------------------------------

const LIST_H2: ListId = ListId("cfacc.list");
const ASK_SAVE: &str = "cfacc.save";
const ASK_CLEAR: &str = "cfacc.clear";

/// H2 — `accounts`: token'ın görebildiği Cloudflare hesapları.
pub struct CfAccounts {
    pick_for_job: bool,
    list: Option<Vec<Account>>,
    error: Option<String>,
    loading: bool,
    gen: u64,
    cursor: ListCursor,
    started: bool,
}

/// H2 — token'ın eriştiği Cloudflare hesapları (`accounts`). `pick_for_job`: E1 İş sekmesi ›
/// Account ID "Listeden seç…" kipi (seçilen değer [`kit::take_picked_account_id`] ile forma döner).
pub fn cf_accounts(pick_for_job: bool) -> Box<dyn Screen> {
    Box::new(CfAccounts::new(pick_for_job))
}

impl CfAccounts {
    fn new(pick_for_job: bool) -> Self {
        CfAccounts {
            pick_for_job,
            list: None,
            error: None,
            loading: false,
            gen: 0,
            cursor: ListCursor::default(),
            started: false,
        }
    }

    fn start(&mut self, app: &mut App) {
        self.started = true;
        self.error = None;
        self.gen = app.start_query(QueryKind::Accounts);
        self.loading = self.gen != 0;
        if self.gen == 0 {
            self.error = Some(
                app.status
                    .as_ref()
                    .filter(|s| s.level == StatusLevel::Error)
                    .map(|s| s.text.clone())
                    .unwrap_or_else(|| "Sorgu başlatılamadı.".into()),
            );
        }
    }

    fn selected(&self) -> Option<&Account> {
        self.list.as_ref()?.get(self.cursor.cursor)
    }

    fn profile_acc(app: &App) -> Option<String> {
        app.profile_account_id().filter(|a| !a.trim().is_empty())
    }

    fn ask(&self, app: &App, clear: bool) -> Nav {
        let p = app.profile.clone().unwrap_or_default();
        let (id, line) = if clear {
            (
                ASK_CLEAR,
                format!(
                    "{p} hesabının Account ID kısıtı kaldırılacak; önizleme token'ın gördüğü tüm \
                     hesapları tarar. Dosyadaki elle yazılmış yorumlar korunmaz."
                ),
            )
        } else {
            let acc = self.selected().map(|a| a.id.clone()).unwrap_or_default();
            (
                ASK_SAVE,
                format!(
                    "{p} hesabının Account ID değeri '{}' olarak kaydedilecek. Dosyadaki elle \
                     yazılmış yorumlar korunmaz.",
                    short_id(&acc)
                ),
            )
        };
        Nav::Modal(ModalKind::Ask(AskSpec {
            id,
            title: "Ayar dosyası güncellensin mi?".into(),
            lines: vec![line],
            safe: (ButtonId("cancel"), "Vazgeç".into()),
            danger: (ButtonId("save"), "Kaydet".into()),
        }))
    }

    fn write(&mut self, app: &mut App, v: Option<String>) {
        let Some(p) = app.profile.clone() else {
            app.set_error("Önce bir Cloudflare hesabı seçin.");
            return;
        };
        let mut prof = app.config.accounts.get(&p).cloned().unwrap_or_default();
        prof.account_id = v.clone();
        match app.save_config_profile(&p, prof) {
            Ok(()) => match v {
                Some(id) => app.set_success(format!(
                    "Kaydedildi: {p} hesabının Account ID değeri {}",
                    short_id(&id)
                )),
                None => app.set_success(format!("Kaydedildi: {p} hesabında kısıtlama yok")),
            },
            Err(e) => app.set_error(e),
        }
    }
}

impl Screen for CfAccounts {
    fn id(&self) -> ScreenId {
        ScreenId::CfAccounts
    }

    fn step(&self, _app: &App) -> StepLine {
        if self.pick_for_job {
            StepLine::new("İş › Account ID seçin", Safety::NoChange)
        } else {
            StepLine::from_menu("Erişilen hesaplar", Safety::NoChange)
                .with_crumb("Hesaplar", Target::Accounts)
        }
    }

    fn info(&self, app: &App) -> [String; 2] {
        let p = app.profile.clone().unwrap_or_else(|| "Seçili hesap".into());
        [
            format!("{p} token'ının görebildiği Cloudflare hesapları (account)."),
            if self.pick_for_job {
                "→ Şimdi: işi sınırlamak istediğiniz hesabı seçip [ Bu kimliği seç ]'e basın."
                    .into()
            } else {
                "→ Şimdi: işlemleri tek hesapla sınırlamak isterseniz birini seçip kaydedin.".into()
            },
        ]
    }

    fn buttons(&self, app: &App) -> Vec<ButtonSpec> {
        let has = self.selected().is_some();
        let sel_reason = if self.loading {
            "Liste yükleniyor"
        } else {
            "Önce listeden bir hesap seçin"
        };
        if self.pick_for_job {
            return vec![
                ButtonSpec::new("save", "Bu kimliği seç")
                    .key('S')
                    .primary()
                    .enabled_if(has, sel_reason),
                ButtonSpec::new("clear", "Kısıtlamasız (tümü)"),
                ButtonSpec::new("refresh", "Yenile").key('Y'),
                ButtonSpec::new("back", "Geri"),
            ];
        }
        vec![
            ButtonSpec::new("save", "Bu kimliği kaydet")
                .key('S')
                .primary()
                .enabled_if(has, sel_reason),
            ButtonSpec::new("clear", "Kısıtlamayı kaldır").enabled_if(
                Self::profile_acc(app).is_some(),
                "Bu hesapta Account ID kısıtı yok",
            ),
            ButtonSpec::new("refresh", "Yenile").key('Y'),
            ButtonSpec::new("back", "Geri"),
        ]
    }

    fn on_show(&mut self, app: &mut App) -> Nav {
        let superseded = self.loading && app.query_gen() != self.gen;
        if !self.started || superseded {
            self.start(app);
        }
        Nav::Stay
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let g = theme.g;
        let list = self.list.clone().unwrap_or_default();
        let n_rows = (list.len() as u16).clamp(2, 8);
        let la = Rect::new(area.x, area.y, area.width, (n_rows + 3).min(area.height));
        let title = format!("Erişilen hesaplar {}", list.len());
        let title = if self.loading || self.error.is_some() || self.list.is_none() {
            "Erişilen hesaplar"
        } else {
            title.as_str()
        };
        if let Some(e) = &self.error {
            // Hata satiri kesilmez: sarilir, Turkcelestirilir; nedenine gore ne yapilacagi soylenir.
            let why = match crate::tui::text::accounts_text::cf_error_kind(e) {
                "auth" => "Token bu listeyi okuma iznine sahip değil (Account Settings · Read gerekir; zorunlu değil).",
                "net" => "Cloudflare'e ulaşılamadı; internet bağlantınızı kontrol edin.",
                _ => "",
            };
            let msg =
                crate::tui::text::engine_text_tr(&crate::tui::text::mask_secrets(first_line(e)));
            let w = area.width.saturating_sub(4) as usize;
            let mut lines: Vec<Line> = wrap_text(&format!("{} Liste alınamadı: {msg}", g.err), w)
                .into_iter()
                .map(|l| Line::styled(l, theme.danger()))
                .collect();
            lines.extend(wrap_text(why, w).into_iter().map(Line::raw));
            lines.push(Line::raw(
                "Hiçbir şey değişmedi. [ Yenile (Y) ] ile tekrar deneyebilirsiniz.",
            ));
            // Panel hata metni kadar uzar (kesik satır yok).
            let pa = Rect::new(
                area.x,
                area.y,
                area.width,
                (lines.len() as u16 + 2).min(area.height),
            );
            let inner = panel::render(f, pa, &theme, hits, 0, &panel::Panel::new(title));
            put_lines(f, inner, &lines);
            return;
        }
        let focused = content_focus(app) && !list.is_empty();
        let inner = panel::render(
            f,
            la,
            &theme,
            hits,
            0,
            &panel::Panel::new(title).focused(focused),
        );
        if self.loading {
            put(
                f,
                inner,
                0,
                0,
                &format!("{} Cloudflare'den okunuyor", g.ellipsis),
                theme.base(),
            );
            if let Some((d, t)) = app.query_progress {
                if inner.height > 1 {
                    gauge::line(
                        f,
                        Rect::new(inner.x, inner.y + 1, inner.width, 1),
                        &theme,
                        d,
                        t,
                        "sayfa",
                    );
                }
            }
            return;
        }
        if list.is_empty() {
            empty::render(
                f,
                inner,
                &theme,
                hits,
                0,
                "Bu token hiçbir hesabı listeleyemiyor. Token'a \"Account Settings · Read\" izni \
                 verilmemiş olabilir; bu, alan adı işlemleri için gerekli DEĞİLDİR.",
                &[],
            );
            return;
        }
        let saved = Self::profile_acc(app);
        const COLS: [Column; 2] = [
            Column::new("Cloudflare hesap adı", Constraint::Length(30)),
            Column::new("Account ID", Constraint::Fill(1)),
        ];
        let rows: Vec<Vec<Line>> = list
            .iter()
            .map(|a| {
                let id = if saved.as_deref() == Some(a.id.as_str()) {
                    Line::from(vec![
                        Span::raw(a.id.clone()),
                        Span::styled(format!("  {} kayıtlı", g.dot), theme.ok()),
                    ])
                } else {
                    Line::raw(a.id.clone())
                };
                vec![Line::raw(a.name.clone()), id]
            })
            .collect();
        let total = rows.len();
        table::render(
            f,
            inner,
            &theme,
            hits,
            0,
            &TableSpec {
                list: LIST_H2,
                columns: &COLS,
                rows,
                focused,
                scrollbar: table::ScrollbarAt::Border(la),
                ..Default::default()
            },
            &mut self.cursor,
        );
        if total > self.cursor.view_h {
            panel::bottom_right(
                f,
                la,
                Line::raw(scrollbar::position_text(
                    total,
                    self.cursor.offset,
                    self.cursor.view_h,
                )),
            );
        }
        let p = app.profile.clone().unwrap_or_default();
        let n = list.len();
        let mut text = if n == 1 {
            "Bu token 1 hesaba erişiyor; önizleme bu hesabın alan adlarını tarar.".to_string()
        } else {
            format!(
                "Bu token {n} hesaba erişiyor. Önizleme varsayılan olarak hepsindeki tüm alan \
                 adlarını tarar."
            )
        };
        if self.pick_for_job {
            text.push_str(
                " İşi tek hesaba kısıtlamak için [ Bu kimliği seç ]'e basın (yalnız işe yazılır).",
            );
        } else {
            text.push_str(&format!(
                " Tek hesaba kısıtlamak için [ Bu kimliği kaydet ]'e basın ({p} hesap ayarının \
                 Account ID alanına yazılır)."
            ));
        }
        let w = area.width.saturating_sub(4) as usize;
        let mut lines: Vec<Line> = wrap_text(&text, w).into_iter().map(Line::raw).collect();
        if !self.pick_for_job {
            lines.push(Line::raw(
                "İş bazında kısıtlama: İş düzenleyici › İş sekmesi › Account ID.",
            ));
        }
        if let Some(a) = saved {
            lines.push(Line::styled(format!("Şu anki kısıt: {a}"), theme.dim()));
        }
        let rest_h = area.height.saturating_sub(la.height);
        if rest_h >= 3 {
            let pa = Rect::new(
                area.x,
                la.y + la.height,
                area.width,
                (lines.len() as u16 + 2).min(rest_h),
            );
            let inner = panel::render(f, pa, &theme, hits, 0, &panel::Panel::new("Ne işe yarar?"));
            put_lines(f, inner, &lines);
        }
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        let n = self.list.as_ref().map_or(0, Vec::len);
        match act {
            Action::FocusEnter { .. } => {
                if n == 0 {
                    Nav::Ignored
                } else {
                    Nav::Stay
                }
            }
            Action::Press(ButtonId("refresh")) => {
                self.start(app);
                Nav::Stay
            }
            Action::Press(ButtonId("back")) => Nav::Pop,
            Action::Press(ButtonId("save")) => {
                let Some(id) = self.selected().map(|a| a.id.clone()) else {
                    return Nav::Stay;
                };
                if self.pick_for_job {
                    kit::set_picked_account_id(app, Some(id.clone()));
                    app.set_info(format!("Account ID seçildi: {}", short_id(&id)));
                    Nav::Pop
                } else {
                    self.ask(app, false)
                }
            }
            Action::Press(ButtonId("clear")) => {
                if self.pick_for_job {
                    kit::set_picked_account_id(app, None);
                    app.set_info("Account ID kısıtı kaldırıldı (tüm hesaplar).");
                    Nav::Pop
                } else {
                    self.ask(app, true)
                }
            }
            Action::ModalAnswer {
                modal: ASK_SAVE,
                button: ButtonId("save"),
            } => {
                let id = self.selected().map(|a| a.id.clone());
                self.write(app, id);
                Nav::Stay
            }
            Action::ModalAnswer {
                modal: ASK_CLEAR,
                button: ButtonId("save"),
            } => {
                self.write(app, None);
                Nav::Stay
            }
            Action::ModalAnswer { .. } | Action::Tick => Nav::Stay,
            other => match self.cursor.handle(other, LIST_H2, n) {
                ListEvent::Activate(_) => Nav::Ignored,
                ListEvent::None => match other {
                    Action::Click { .. } | Action::Input(_) | Action::Toggle => Nav::Stay,
                    _ => Nav::Ignored,
                },
                _ => Nav::Stay,
            },
        }
    }

    fn on_bg(&mut self, msg: &BgMsg, _app: &mut App) -> Nav {
        if let BgMsg::Query { gen, result } = msg {
            if *gen != self.gen || self.gen == 0 {
                return Nav::Stay;
            }
            self.loading = false;
            match result {
                Ok(QueryResult::Accounts(v)) => {
                    self.list = Some(v.clone());
                    self.error = None;
                    self.cursor.clamp(v.len());
                }
                Ok(_) => {}
                Err(e) => self.error = Some(crate::tui::text::mask_secrets(first_line(e))),
            }
        }
        Nav::Stay
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::config::AccountProfile;
    use crate::tui::action::{EditorStart, Prefill, StartPoint};
    use crate::tui::app::VerifyState;
    use crate::tui::shell::Tui;
    use crate::tui::testkit::*;
    use crossterm::event::KeyCode;

    /// İki hesaplı (biri ortam değişkeni tanımsız) uygulama, ana menüde.
    pub fn two_accounts() -> Tui {
        let mut app = test_app();
        app.config.accounts.insert(
            "ornek".into(),
            AccountProfile {
                api_token: Some("gizli-1".into()),
                description: Some("Örnek Ltd. ana hesap".into()),
                account_id: Some("acc-ornek".into()),
                ..Default::default()
            },
        );
        app.config.accounts.insert(
            "musteri-x".into(),
            AccountProfile {
                api_token_env: Some("CF_TOKEN_MX".into()),
                ..Default::default()
            },
        );
        app.profile = Some("ornek".into());
        app.verify
            .insert("ornek".into(), VerifyState::Ok("active".into()));
        Tui::new(app, None)
    }

    #[test]
    fn h1_renders_rows_panel_and_invariants() {
        let mut t = two_accounts();
        push(&mut t, Target::Accounts);
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Ana menü › Cloudflare hesapları · Bu ekranda hiçbir şey değişmez"),
            "{s}"
        );
        assert!(s.contains("● ornek"), "{s}");
        assert!(s.contains("┏▶ Hesaplar 2"), "{s}");
        assert!(s.contains("● = şu an kullanılan"), "{s}");
        assert!(s.contains("✓ bağlı (active)"), "{s}");
        assert!(s.contains("Ayar dosyasında (gizli)"), "{s}");
        assert!(s.contains("musteri-x"), "{s}");
        assert!(s.contains("✗ token yok"), "{s}");
        assert!(s.contains("Ortam değişkeni CF_TOKEN_MX (tanımsız)"), "{s}");
        assert!(s.contains("╭ Seçili: ornek"), "{s}");
        assert!(s.contains("Açıklama    : Örnek Ltd. ana hesap"), "{s}");
        assert!(s.contains("Account ID  : acc-ornek"), "{s}");
        assert!(s.contains("[ Erişilen hesaplar… ]"), "{s}");
        assert!(s.contains("[ Bu hesabı kullan (U) ]"), "{s}");
        assert!(!s.contains("gizli-1"));
        assert_invariants(&mut t);
        // musteri-x satırına geç: panelde ayrıntılı hata
        key(&mut t, KeyCode::Up);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("╭ Seçili: musteri-x"), "{s}");
        assert!(s.contains("CF_TOKEN_MX tanımlı değil"), "{s}");
        assert!(s.contains("CF_TOKEN_MX='<token>' yazıp"), "{s}");
    }

    #[test]
    fn h1_use_test_new_edit_and_mouse() {
        let mut t = two_accounts();
        push(&mut t, Target::Accounts);
        // Satıra tık odaklar, ikinci tık = kullan
        assert!(click_label(&mut t, "musteri-x"));
        assert_eq!(t.app.profile.as_deref(), Some("ornek"));
        assert!(click_label(&mut t, "musteri-x"));
        assert_eq!(t.app.profile.as_deref(), Some("musteri-x"));
        // Uygulama sürerken devre dışı
        t.app.set_apply_running_for_test(true);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("‹Bu hesabı kullan (U)›"), "{s}");
        ch(&mut t, 'u');
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("İşlem sürerken hesap değiştirilemez"), "{s}");
        t.app.set_apply_running_for_test(false);
        // Yeni / Düzenle
        ch(&mut t, 'n');
        assert_eq!(t.top_id(), Some(ScreenId::AccountForm));
        key(&mut t, KeyCode::Esc);
        ch(&mut t, 'e');
        assert_eq!(t.top_id(), Some(ScreenId::AccountForm));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Hesabı düzenle: musteri-x"), "{s}");
    }

    #[test]
    fn h1_empty_state_and_picker_mode() {
        let mut t = test_tui();
        t.app.config.accounts.clear();
        t.app.profile = None;
        push(&mut t, Target::Accounts);
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Henüz hesap yok. [ Yeni (N) ] ile ekleyin."),
            "{s}"
        );
        assert!(s.contains("‹Bu hesabı kullan (U)›"), "{s}");
        assert_invariants(&mut t);
        // Seçici: iki hesap, hesap seçili değil → D1'e giderken seçici açılır
        let mut t = two_accounts();
        t.app.profile = None;
        push(&mut t, Target::Zones);
        assert_eq!(t.top_id(), Some(ScreenId::AccountPicker));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Hesap seçin · Bu ekranda hiçbir şey değişmez"),
            "{s}"
        );
        assert!(
            s.contains("→ Şimdi: devam etmek için bir hesap seçin."),
            "{s}"
        );
        assert!(s.contains("[ Seç ve devam et (U) ]"), "{s}");
        assert_invariants(&mut t);
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.top_id(), Some(ScreenId::Zones));
        assert!(t.app.profile.is_some());
        // Esc ile seçiciden çıkılır
        let mut t = two_accounts();
        t.app.profile = None;
        push(
            &mut t,
            Target::Editor(EditorStart::New {
                start: StartPoint::Dmarc,
                prefill: Prefill::default(),
            }),
        );
        assert_eq!(t.top_id(), Some(ScreenId::AccountPicker));
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
    }

    #[tokio::test]
    async fn h1_use_with_job_mismatch_opens_modal() {
        let mut t = two_accounts();
        let job = crate::job::Job {
            name: "x".into(),
            description: None,
            account: "musteri-x".into(),
            account_id: None,
            zones: Default::default(),
            rules: vec![],
        };
        t.app.job = Some(crate::tui::app::LoadedJob {
            job,
            path: None,
            dirty: false,
        });
        push(&mut t, Target::Accounts);
        // imleç ornek'de (seçili hesap); kullan → uyuşmazlık penceresi
        ch(&mut t, 'u');
        assert!(t.modal_id().is_some(), "W-UYUSMAZ açılmalı");
    }

    fn h2(pick: bool, accounts: Option<Vec<Account>>) -> Tui {
        let mut t = two_accounts();
        let mut s = CfAccounts::new(pick);
        s.started = true;
        if let Some(v) = accounts {
            s.list = Some(v);
        }
        t.stack.push(Box::new(s));
        t
    }

    fn acc(id: &str, name: &str) -> Account {
        Account {
            id: id.into(),
            name: name.into(),
        }
    }

    #[test]
    fn h2_renders_full_and_empty() {
        let mut t = h2(
            false,
            Some(vec![
                acc("3f1c0e9a7b2d4c6e8f0a1b2c3d4e5f60", "Ornek Sirket A.S."),
                acc("acc-ornek", "Ornek Hesap Test"),
            ]),
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Ana menü › Hesaplar › Erişilen hesaplar"), "{s}");
        assert!(s.contains("Ornek Sirket A.S."), "{s}");
        assert!(s.contains("acc-ornek  ● kayıtlı"), "{s}");
        assert!(s.contains("Bu token 2 hesaba erişiyor."), "{s}");
        assert!(s.contains("[ Bu kimliği kaydet (S) ]"), "{s}");
        assert!(s.contains("[ Kısıtlamayı kaldır ]"), "{s}");
        assert_invariants(&mut t);
        let mut t = h2(false, Some(vec![]));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Bu token hiçbir hesabı listeleyemiyor."), "{s}");
        assert!(s.contains("‹Bu kimliği kaydet (S)›"), "{s}");
        assert_invariants(&mut t);
        // Yükleniyor / hata
        let mut t = two_accounts();
        let mut sc = CfAccounts::new(false);
        sc.started = true;
        sc.loading = true;
        t.stack.push(Box::new(sc));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("… Cloudflare'den okunuyor"), "{s}");
    }

    #[test]
    fn h2_save_writes_account_id_after_confirm() {
        let dir = tempfile::tempdir().unwrap();
        let mut t = h2(
            false,
            Some(vec![
                acc("3f1c0e9a7b2d4c6e8f0a1b2c3d4e5f60", "Ornek Sirket A.S."),
                acc("acc-ornek", "Ornek Hesap Test"),
            ]),
        );
        t.app.config_path = dir.path().join("config.toml");
        ch(&mut t, 's');
        assert_eq!(t.modal_id(), Some(ASK_SAVE));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Ayar dosyası güncellensin mi?"), "{s}");
        assert!(s.contains("'3f1c…5f60'"), "{s}");
        assert!(click_label(&mut t, "[ Kaydet ]"));
        assert_eq!(
            t.app.config.accounts["ornek"].account_id.as_deref(),
            Some("3f1c0e9a7b2d4c6e8f0a1b2c3d4e5f60")
        );
        let disk = crate::config::Config::load(&t.app.config_path).unwrap();
        assert_eq!(
            disk.accounts["ornek"].account_id.as_deref(),
            Some("3f1c0e9a7b2d4c6e8f0a1b2c3d4e5f60")
        );
        // Kısıtlamayı kaldır (Vazgeç → değişmez; Kaydet → None)
        assert!(click_label(&mut t, "[ Kısıtlamayı kaldır ]"));
        key(&mut t, KeyCode::Esc);
        assert!(t.app.config.accounts["ornek"].account_id.is_some());
        assert!(click_label(&mut t, "[ Kısıtlamayı kaldır ]"));
        assert!(click_label(&mut t, "[ Kaydet ]"));
        assert!(t.app.config.accounts["ornek"].account_id.is_none());
    }

    #[test]
    fn h2_pick_mode_hands_value_and_gen_filter() {
        let mut t = h2(true, Some(vec![acc("acc-9", "Dokuz")]));
        kit::take_picked_account_id(&mut t.app);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("[ Bu kimliği seç (S) ]"), "{s}");
        assert_invariants(&mut t);
        ch(&mut t, 's');
        assert_eq!(
            kit::take_picked_account_id(&mut t.app),
            Some(Some("acc-9".into()))
        );
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        // gen: eski sorgu sonucu yok sayılır, güncel olan işlenir
        let mut t = two_accounts();
        t.app.cancel_query();
        let g = t.app.query_gen();
        let mut s = CfAccounts::new(false);
        s.started = true;
        s.loading = true;
        s.gen = g;
        t.stack.push(Box::new(s));
        bg(
            &mut t,
            BgMsg::Query {
                gen: g - 1,
                result: Ok(QueryResult::Accounts(vec![acc("eski", "Eski")])),
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("okunuyor"), "{s}");
        bg(
            &mut t,
            BgMsg::Query {
                gen: g,
                result: Ok(QueryResult::Accounts(vec![acc("yeni-id", "Yeni")])),
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("yeni-id"), "{s}");
        assert!(!s.contains("eski"), "{s}");
        // Hata
        bg(
            &mut t,
            BgMsg::Query {
                gen: g,
                result: Err("Cloudflare API hatasi (HTTP 403): yetki".into()),
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("✗ Liste alınamadı: Cloudflare API hatası (HTTP 403)")
                && s.contains("Account Settings"),
            "{s}"
        );
    }
    /// v2: H1 tablo başlığı/odak paneli, H2 tablo + "Ne işe yarar?" paneli; 80x24 ve 120x40.
    #[test]
    fn h1_h2_v2_snapshots() {
        let mut t = two_accounts();
        push(&mut t, Target::Accounts);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Hesap          Durum"), "tablo başlığı\n{s}");
        assert!(s.contains("Ortam değişkeni CF_TOKEN_MX (tanımsız)"), "{s}");
        let big = text(&render(&mut t, 120, 40));
        assert!(big.contains("┏▶ Hesaplar 2"), "{big}");
        assert!(big.contains("╭ Seçili: ornek"), "{big}");
        // Odak kenar düğmesinde (Tab): tablo odak paneli değil
        key(&mut t, KeyCode::Tab);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("╭ Hesaplar 2"), "{s}");
        assert_invariants(&mut t);
        let mut t = h2(
            false,
            Some(vec![
                acc("3f1c0e9a7b2d4c6e8f0a1b2c3d4e5f60", "Ornek Sirket A.S."),
                acc("acc-ornek", "Ornek Hesap Test"),
            ]),
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("┏▶ Erişilen hesaplar 2"), "{s}");
        assert!(s.contains("Cloudflare hesap adı"), "{s}");
        assert!(s.contains("╭ Ne işe yarar?"), "{s}");
        assert!(
            s.contains("İş düzenleyici › İş sekmesi › Account ID"),
            "{s}"
        );
        assert!(!s.contains("Sihirbaz"), "{s}");
        let big = text(&render(&mut t, 120, 40));
        assert!(big.contains("Ornek Sirket A.S."), "{big}");
        // Yükleniyor: ilerleme göstergesi sayıyla
        let mut t = two_accounts();
        let mut sc = CfAccounts::new(false);
        sc.started = true;
        sc.loading = true;
        t.stack.push(Box::new(sc));
        t.app.query_progress = Some((1, 3));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("1 / 3 sayfa"), "{s}");
    }
}

#[cfg(test)]
mod size_tests {
    use super::tests::two_accounts;
    use crate::tui::action::{RecordsPrefill, Target};
    use crate::tui::testkit::*;

    /// Hesap ve sorgu ekranlarının tümü 120x40'ta (büyüme) ve 79x23 / 40x10'da (X0) panik yapmaz;
    /// 80x24'te değişmezler tutar.
    #[tokio::test]
    async fn all_group_a_screens_render_at_all_sizes() {
        let targets = vec![
            Target::Welcome,
            Target::TokenGuide,
            Target::AccountForm {
                edit: None,
                onboarding: true,
            },
            Target::AccountForm {
                edit: Some("ornek".into()),
                onboarding: false,
            },
            Target::VerifyResult {
                profile: "ornek".into(),
                onboarding: true,
            },
            Target::Accounts,
            Target::AccountPicker {
                then: Box::new(Target::Zones),
            },
            Target::CfAccounts {
                pick_for_job: false,
            },
            Target::CfAccounts { pick_for_job: true },
            Target::Zones,
            Target::Records {
                prefill: RecordsPrefill {
                    zones: Some("*.com.tr".into()),
                },
            },
        ];
        for tg in targets {
            let mut t = two_accounts();
            let id = tg.screen_id();
            push(&mut t, tg);
            assert!(t.top_id().unwrap().same_screen(id), "{id:?}");
            let big = text(&render(&mut t, 120, 40));
            assert!(big.contains("cfdns"), "{id:?}\n{big}");
            let small = text(&render(&mut t, 79, 23));
            assert!(small.contains("Pencere çok küçük"), "{id:?}\n{small}");
            let _ = render(&mut t, 40, 10);
            let _ = render(&mut t, 20, 4);
            assert_invariants(&mut t);
        }
    }
}
