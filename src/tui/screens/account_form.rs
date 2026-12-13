//! K3 — Hesap ekle / düzenle formu (Kurulum 3/3; H1 › Yeni hesap / Düzenle)
//! (v2 §4.3: form odak panelinde; kurulumda başlıkta adım göstergesi; uzun form kaydırma
//! çubuğuyla kayar).
//!
//! - Tek seçim (•) iki token yönteminin aynı anda doldurulmasını imkânsız kılar.
//! - Token alanı maskelidir: ekranda her zaman sabit 8 yıldız + `(N karakter)`; değer hiçbir
//!   mesaja, loga, `Debug` çıktısına girmez; kayıttan sonra bellekteki alan temizlenir.
//! - Düzenle kipi (`edit: Some(ad)`) CLI `profiles add --force` karşılığıdır: ad kilitli, boş
//!   bırakılan token mevcut token'ı korur.
//! - Kayıt: `app.save_config_profile` (doğrudan token varsa dosya izni 600 — `Config::save`) →
//!   hesap seçilir ve doğrulanır → K4.

use std::time::Instant;

use ratatui::layout::Rect;
use ratatui::Frame;

use super::accounts::kit::{content_focus, keep_visible, step_focus, step_gauge, Canvas};
use crate::config::{fallback_token_env, AccountProfile, Config};
use crate::tui::action::{Action, AskSpec, ModalKind, Nav, Target};
use crate::tui::app::{App, StatusLevel};
use crate::tui::hit::{ButtonId, FieldId, HitMap, HitTarget};
use crate::tui::input::TextInput;
use crate::tui::modals::theme_of;
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::text::accounts_text::{valid_env_name, valid_profile_name};
use crate::tui::theme::Theme;
use crate::tui::widgets::button_bar::render_inline;
use crate::tui::widgets::field::{masked_note, render_input, render_status, FieldStatus};
use crate::tui::widgets::{panel, scrollbar, sub, width_of};

const ID_NAME: FieldId = FieldId("acct.name");
const ID_ENV: FieldId = FieldId("acct.env");
const ID_TOKEN: FieldId = FieldId("acct.token");
const ID_ACC: FieldId = FieldId("acct.account_id");
const ID_DESC: FieldId = FieldId("acct.desc");
const ID_METHOD: FieldId = FieldId("acct.method");
const ID_ADV: FieldId = FieldId("acct.adv");
const BTN_CLEAR: ButtonId = ButtonId("acct.clear");
const ASK_LEAVE: &str = "acctform.leave";

/// Kısa alanların (ad, ortam değişkeni, token) metin genişliği.
const SHORT_W: u16 = 24;
/// Gelişmiş alanların metin genişliği.
const LONG_W: u16 = 30;

/// Odak durakları.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum F {
    Name,
    MethodEnv,
    MethodToken,
    Env,
    Token,
    TokenClear,
    Adv,
    AccountId,
    Desc,
}

// ---------------------------------------------------------------------------
// Profil formu (eski forms.rs `ProfileForm`'un alan bazlı Türkçe hâli)
// ---------------------------------------------------------------------------

/// Hesap formunun verisi. `Debug` çıktısında token gizlidir (`TextInput` maskeli).
#[derive(Debug, Clone)]
pub struct ProfileForm {
    pub name: TextInput,
    /// false: ortam değişkeninden; true: token'ı buraya yapıştır (ayar dosyasına yazılır).
    pub use_token: bool,
    pub env: TextInput,
    pub token: TextInput,
    pub account_id: TextInput,
    pub description: TextInput,
    /// Düzenlenen hesap adı (None = yeni hesap).
    pub edit: Option<String>,
    /// Kullanıcı ortam değişkeni adını elle değiştirdi mi? (Öneri durur.)
    pub env_manual: bool,
    /// Token yapıştırılarak mı girildi? ("✓ yapıştırıldı")
    pub pasted: bool,
}

impl Default for ProfileForm {
    fn default() -> Self {
        ProfileForm {
            name: TextInput::default(),
            use_token: false,
            env: TextInput::default(),
            token: TextInput::masked(),
            account_id: TextInput::default(),
            description: TextInput::default(),
            edit: None,
            env_manual: false,
            pasted: false,
        }
    }
}

impl ProfileForm {
    /// Düzenle kipi: ad kilitli, env adı/Account ID/açıklama dolu, token alanı BOŞ gelir.
    pub fn for_edit(name: &str, p: Option<&AccountProfile>) -> Self {
        let mut f = ProfileForm {
            edit: Some(name.to_string()),
            env_manual: true,
            ..Default::default()
        };
        f.name.set(name);
        if let Some(p) = p {
            f.use_token = p.api_token.as_deref().is_some_and(|t| !t.trim().is_empty());
            f.env.set(
                p.api_token_env
                    .as_deref()
                    .unwrap_or(&fallback_token_env(name)),
            );
            f.account_id.set(p.account_id.as_deref().unwrap_or(""));
            f.description.set(p.description.as_deref().unwrap_or(""));
        } else {
            f.env.set(&fallback_token_env(name));
        }
        f
    }

    /// Ad yazıldıkça `CF_API_TOKEN_<AD>` önerisi (kullanıcı env alanını elle değiştirene dek).
    pub fn suggest_env(&mut self) {
        if !self.env_manual {
            let n = self.name.trimmed();
            if n.is_empty() {
                self.env.clear();
            } else {
                // Öneri seçili gelir: alana yazılan ilk karakter onun yerine geçer.
                self.env.set(&fallback_token_env(&n));
                self.env.fresh = true;
            }
        }
    }

    /// Düzenlenen hesabın ayar dosyasında token'ı var mı? (Boş token alanı onu korur.)
    fn has_old_token(&self, cfg: &Config) -> bool {
        self.edit
            .as_deref()
            .and_then(|n| cfg.accounts.get(n))
            .and_then(|p| p.api_token.as_deref())
            .is_some_and(|t| !t.trim().is_empty())
    }

    /// Alan bazlı hatalar (ekrandaki sırayla). Token değeri hiçbir metne girmez.
    pub fn errors(&self, cfg: &Config) -> Vec<(F, String)> {
        let mut v = vec![];
        if self.edit.is_none() {
            let n = self.name.trimmed();
            if n.is_empty() {
                v.push((F::Name, "Hesap adı boş olamaz.".to_string()));
            } else if !valid_profile_name(&n) {
                v.push((F::Name, "Sadece harf, rakam, - ve _ kullanın.".to_string()));
            } else if cfg.accounts.contains_key(&n) {
                v.push((
                    F::Name,
                    "Bu ad zaten var. Değiştirmek için Hesaplar ekranında [ Düzenle ] kullanın."
                        .to_string(),
                ));
            }
        }
        if self.use_token {
            if self.token.is_blank() && !self.has_old_token(cfg) {
                v.push((F::Token, "Token boş olamaz.".to_string()));
            }
        } else {
            let e = self.env.trimmed();
            if e.is_empty() {
                v.push((F::Env, "Ortam değişkeninin adı boş olamaz.".to_string()));
            } else if !valid_env_name(&e) {
                v.push((
                    F::Env,
                    "Sadece büyük harf, rakam ve _ kullanın.".to_string(),
                ));
            }
        }
        v
    }

    /// Formu (ad, profil) çiftine çevirir. Hata metinleri token değerini İÇERMEZ.
    /// Düzenle kipinde mevcut profil temel alınır (e-posta/global key alanları korunur).
    pub fn to_profile(&self, cfg: &Config) -> Result<(String, AccountProfile), String> {
        if let Some((_, e)) = self.errors(cfg).into_iter().next() {
            return Err(e);
        }
        let name = match &self.edit {
            Some(n) => n.clone(),
            None => self.name.trimmed(),
        };
        let mut p = self
            .edit
            .as_deref()
            .and_then(|n| cfg.accounts.get(n))
            .cloned()
            .unwrap_or_default();
        if self.use_token {
            if !self.token.is_blank() {
                p.api_token = Some(self.token.trimmed());
            }
            p.api_token_env = None;
        } else {
            p.api_token = None;
            p.api_token_env = Some(self.env.trimmed());
        }
        let opt = |s: String| if s.is_empty() { None } else { Some(s) };
        p.account_id = opt(self.account_id.trimmed());
        p.description = opt(self.description.trimmed());
        Ok((name, p))
    }

    /// Ortam değişkeni bu terminalde tanımlı (ve boş değil) mi? Değer okunmaz/gösterilmez.
    pub fn env_defined(&self) -> bool {
        let e = self.env.trimmed();
        !e.is_empty() && std::env::var(&e).is_ok_and(|v| !v.trim().is_empty())
    }

    /// Formdan çıkarken "kaybolacak bilgi var mı?" karşılaştırması için özet.
    fn snapshot(&self) -> (String, bool, String, bool, String, String) {
        (
            self.name.value().to_string(),
            self.use_token,
            self.env.value().to_string(),
            !self.token.is_blank(),
            self.account_id.value().to_string(),
            self.description.value().to_string(),
        )
    }
}

// ---------------------------------------------------------------------------
// K3 ekranı
// ---------------------------------------------------------------------------

pub struct AccountForm {
    pub form: ProfileForm,
    onboarding: bool,
    focus: F,
    adv_open: bool,
    scroll: u16,
    /// Odak değişti: çizimde odaklı alan görünür kılınır.
    follow_focus: bool,
    /// Kayıt denendi / devre dışı Kaydet'e basıldı: tüm hatalar gösterilir.
    show_all: bool,
    /// Kullanıcının dokunduğu alanlar (hata yalnız dokunulduysa gösterilir).
    touched: Vec<F>,
    initial: (String, bool, String, bool, String, String),
    /// Devre dışı Kaydet'e basılınca shell'in yazdığı uyarının zamanı (bir kez işlenir).
    seen_warn: Option<Instant>,
    /// Düzenle kipi: mevcut değerler ilk `on_show`'da ayar dosyasından okunacak.
    needs_load: bool,
    /// Son çizimdeki içerik yüksekliği.
    view_h: u16,
    /// `on_show` hemen önce çağrıldı: ilk `FocusEnter` başlangıç odağını korur
    /// (formlarda ilk boş/hatalı alan).
    just_shown: bool,
}

/// K3 — hesap formu. `edit`: düzenlenecek hesap adı (None = yeni). `onboarding`: Kurulum 3/3.
pub fn new(edit: Option<String>, onboarding: bool) -> Box<dyn Screen> {
    Box::new(AccountForm::new(edit, onboarding, None))
}

impl AccountForm {
    pub fn new(edit: Option<String>, onboarding: bool, existing: Option<&AccountProfile>) -> Self {
        let form = match &edit {
            Some(n) => ProfileForm::for_edit(n, existing),
            None => ProfileForm::default(),
        };
        let initial = form.snapshot();
        let focus = match (&edit, form.use_token) {
            (None, _) => F::Name,
            (Some(_), true) => F::Token,
            (Some(_), false) => F::Env,
        };
        AccountForm {
            form,
            onboarding,
            focus,
            adv_open: false,
            scroll: 0,
            follow_focus: true,
            show_all: false,
            touched: vec![],
            initial,
            seen_warn: None,
            needs_load: edit.is_some() && existing.is_none(),
            view_h: 16,
            just_shown: false,
        }
    }

    fn stops(&self) -> Vec<F> {
        let mut v = vec![];
        if self.form.edit.is_none() {
            v.push(F::Name);
        }
        // Secenek grubu TEK Tab duragi (secili secenek); secenekler arasi ←→ / ↑↓.
        v.push(if self.form.use_token {
            F::MethodToken
        } else {
            F::MethodEnv
        });
        if self.form.use_token {
            v.push(F::Token);
            if !self.form.token.is_blank() {
                v.push(F::TokenClear);
            }
        } else {
            v.push(F::Env);
        }
        v.push(F::Adv);
        if self.adv_open {
            v.push(F::AccountId);
            v.push(F::Desc);
        }
        v
    }

    fn set_focus(&mut self, f: F) {
        self.focus = f;
        self.follow_focus = true;
    }

    fn input_mut(&mut self, f: F) -> Option<&mut TextInput> {
        match f {
            F::Name => Some(&mut self.form.name),
            F::Env => Some(&mut self.form.env),
            F::Token => Some(&mut self.form.token),
            F::AccountId => Some(&mut self.form.account_id),
            F::Desc => Some(&mut self.form.description),
            _ => None,
        }
    }

    fn is_text(f: F) -> bool {
        matches!(f, F::Name | F::Env | F::Token | F::AccountId | F::Desc)
    }

    fn touch(&mut self, f: F) {
        if !self.touched.contains(&f) {
            self.touched.push(f);
        }
    }

    fn error_for(&self, cfg: &Config, f: F) -> Option<String> {
        self.form
            .errors(cfg)
            .into_iter()
            .find(|(g, _)| *g == f)
            .map(|(_, e)| e)
    }

    fn shown_error(&self, cfg: &Config, f: F) -> Option<String> {
        let visible = self.show_all || self.touched.contains(&f) || {
            // Doldurulmuş ama hatalı alan: dokunulmasa da göster (örn. ad zaten var).
            match f {
                F::Name => !self.form.name.is_blank(),
                F::Env => !self.form.env.is_blank(),
                _ => false,
            }
        };
        if visible {
            self.error_for(cfg, f)
        } else {
            None
        }
    }

    fn select_method(&mut self, token: bool) {
        self.form.use_token = token;
        self.focus = if token { F::MethodToken } else { F::MethodEnv };
        self.follow_focus = true;
    }

    fn dirty(&self) -> bool {
        self.form.snapshot() != self.initial
    }

    fn back_nav(&self) -> Nav {
        if self.onboarding {
            match &self.form.edit {
                Some(n) => Nav::Replace(Target::VerifyResult {
                    profile: n.clone(),
                    onboarding: true,
                }),
                None => Nav::Replace(Target::TokenGuide),
            }
        } else {
            Nav::Pop
        }
    }

    fn leave(&mut self) -> Nav {
        if self.dirty() {
            return Nav::Modal(ModalKind::Ask(AskSpec {
                id: ASK_LEAVE,
                title: "Girdiğiniz bilgiler kaydedilmedi".into(),
                lines: vec!["Formdan çıkılsın mı? Girdikleriniz kaybolur.".into()],
                safe: (ButtonId("stay"), "Forma dön".into()),
                danger: (ButtonId("leave"), "Kaydetmeden çık".into()),
            }));
        }
        self.form.token.clear();
        self.back_nav()
    }

    fn focus_first_error(&mut self, cfg: &Config) {
        self.show_all = true;
        if let Some((f, _)) = self.form.errors(cfg).into_iter().next() {
            self.set_focus(f);
        }
    }

    fn save(&mut self, app: &mut App) -> Nav {
        let (name, prof) = match self.form.to_profile(&app.config) {
            Ok(x) => x,
            Err(e) => {
                self.focus_first_error(&app.config);
                app.set_error(e);
                return Nav::Stay;
            }
        };
        if let Err(e) = app.save_config_profile(&name, prof) {
            app.set_error(e);
            return Nav::Stay;
        }
        // Token bellekte tutulmaz.
        self.form.token.clear();
        self.initial = self.form.snapshot();
        if app.apply_running() {
            // Uygulama sürerken seçili hesap değiştirilmez; yalnız test edilir.
            app.start_verify(&name);
        } else {
            app.select_profile(&name);
        }
        Nav::Replace(Target::VerifyResult {
            profile: name,
            onboarding: self.onboarding,
        })
    }

    fn error_count(&self, cfg: &Config) -> usize {
        self.form.errors(cfg).len()
    }

    /// Devre dışı `[ Kaydet ve test et ]`'e basıldıysa (shell neden mesajını yazdı) ilk hatalı
    /// alana odaklan.
    fn check_disabled_press(&mut self, app: &App) {
        let Some(st) = &app.status else { return };
        if st.level != StatusLevel::Warn
            || !(st.text.starts_with("Önce ") && st.text.ends_with(" alanı düzeltin"))
            || self.seen_warn == Some(st.at)
        {
            return;
        }
        self.seen_warn = Some(st.at);
        self.focus_first_error(&app.config);
    }

    // --------------------------------------------------------------- çizim

    /// Odak durağının sanal satır aralığı (görünür tutulacak).
    fn focus_rows(&self) -> (u16, u16) {
        let sec = self.secret_row();
        match self.focus {
            F::Name => (0, 2),
            F::MethodEnv => (4, 5),
            F::MethodToken => (4, 6),
            F::Env | F::Token | F::TokenClear => (sec - 1, sec + 2),
            F::Adv => (sec + 4, sec + 4),
            F::AccountId => (sec + 4, sec + 7),
            F::Desc => (sec + 8, sec + 9),
        }
    }

    /// Ortam değişkeni / token alanının sanal satırı.
    fn secret_row(&self) -> u16 {
        9
    }

    fn total_rows(&self) -> u16 {
        let base = self.secret_row() + 5;
        if self.adv_open {
            base + 5
        } else {
            base
        }
    }

    fn adv_header(&self, theme: &Theme) -> String {
        let filled = [&self.form.account_id, &self.form.description]
            .iter()
            .filter(|t| !t.is_blank())
            .count();
        let state = match filled {
            0 => "boş".to_string(),
            n => format!("{n} dolu"),
        };
        format!(
            "{} Gelişmiş seçenekler (Account ID, açıklama) — {state}",
            if self.adv_open {
                theme.g.open
            } else {
                theme.g.closed
            }
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_field(
        &self,
        f: &mut Frame,
        c: &Canvas,
        hits: &mut HitMap,
        theme: &Theme,
        vy: u16,
        x: u16,
        id: FieldId,
        input: &TextInput,
        w: u16,
        fid: F,
        enabled: bool,
        status: Option<FieldStatus>,
    ) -> u16 {
        let Some(r) = c.row(vy) else { return 0 };
        let r = sub(r, x, r.width.saturating_sub(x));
        let fw = render_input(
            f,
            r,
            theme,
            hits,
            0,
            id,
            input,
            w,
            self.focus == fid,
            enabled,
        );
        if let Some(st) = status {
            render_status(
                f,
                r.x + fw + 2,
                r.y,
                r.width.saturating_sub(fw + 2),
                theme,
                &st,
            );
        }
        fw
    }
}

impl Screen for AccountForm {
    fn id(&self) -> ScreenId {
        ScreenId::AccountForm
    }

    fn step(&self, _app: &App) -> StepLine {
        let safety = Safety::Custom("Yalnızca ayar dosyası yazılır".into());
        match (&self.form.edit, self.onboarding) {
            (None, true) => StepLine::new("Hoş geldiniz › Kurulum 3/3: Hesabı tanıtın", safety),
            (Some(_), true) => StepLine::new("Hoş geldiniz › Kurulum 3/3: Hesabı düzenle", safety),
            (Some(n), false) => StepLine::from_menu(format!("Hesabı düzenle: {n}"), safety)
                .with_crumb("Hesaplar", Target::Accounts),
            (None, false) => {
                StepLine::from_menu("Yeni hesap", safety).with_crumb("Hesaplar", Target::Accounts)
            }
        }
    }

    fn info(&self, _app: &App) -> [String; 2] {
        match &self.form.edit {
            None => [
                "Hesaba kısa bir ad verin ve token'ın nereden okunacağını seçin.".into(),
                "→ Şimdi: alanları doldurun (Tab: sonraki alan), sonra [ Kaydet ve test et ]."
                    .into(),
            ],
            Some(n) => [
                format!("'{n}' hesabının ayarlarını değiştirin. Token hiçbir zaman gösterilmez."),
                "→ Şimdi: değiştirmek istediğiniz alanı düzeltip [ Kaydet ve test et ]'e basın."
                    .into(),
            ],
        }
    }

    fn buttons(&self, app: &App) -> Vec<ButtonSpec> {
        let n = self.error_count(&app.config);
        vec![
            ButtonSpec::new("save", "Kaydet ve test et")
                .key('S')
                .primary()
                .enabled_if(n == 0, format!("Önce {n} alanı düzeltin")),
            ButtonSpec::new("back", "Geri"),
        ]
    }

    fn idle_message(&self, _app: &App) -> Option<String> {
        if !self.form.use_token && !self.form.env.is_blank() && !self.form.env_defined() {
            return Some(
                "Değişken tanımlı değil: kaydedebilirsiniz ama bağlantı testi başarısız olur."
                    .into(),
            );
        }
        if self.form.edit.is_some() {
            return Some(
                "Kaydedince ayar dosyası yeniden yazılır; elle yazılmış yorumlar korunmaz.".into(),
            );
        }
        if self.form.use_token {
            return Some(
                if cfg!(unix) {
                    "Token ayar dosyasına yalnız sizin okuyabileceğiniz izinle (600) yazılır."
                } else {
                    "Token ayar dosyasına düz metin yazılır; dosyayı paylaşmayın."
                }
                .into(),
            );
        }
        None
    }

    fn focus_in_text(&self) -> bool {
        Self::is_text(self.focus)
    }

    fn captures_typing(&self) -> bool {
        // Secenek odaktayken yazilan karakterler kisayol degil, secili yontemin alanina gider.
        matches!(self.focus, F::MethodEnv | F::MethodToken)
    }

    fn key_hint(&self, _app: &App) -> Option<String> {
        matches!(self.focus, F::MethodEnv | F::MethodToken).then(|| {
            " ←→/↑↓ yöntem seç · yazarsanız alana gider · Tab sonraki · Esc geri · F1 yardım"
                .to_string()
        })
    }

    fn on_show(&mut self, app: &mut App) -> Nav {
        self.just_shown = true;
        // Düzenle kipinde mevcut değerleri ayar dosyasından doldur (kurucu App almaz).
        if self.needs_load {
            self.needs_load = false;
            if let Some(n) = self.form.edit.clone() {
                let p = app.config.accounts.get(&n).cloned();
                self.form = ProfileForm::for_edit(&n, p.as_ref());
                self.initial = self.form.snapshot();
                self.focus = if self.form.use_token {
                    F::Token
                } else {
                    F::Env
                };
                app.set_warn(
                    "Kaydedince ayar dosyası yeniden yazılır; elle yazılmış yorumlar korunmaz.",
                );
            }
        }
        Nav::Stay
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let total = self.total_rows();
        // Panel: form kadar yüksek (sığmazsa içerik alanı kadar; içi kayar).
        let outer = Rect::new(area.x, area.y, area.width, (total + 2).min(area.height));
        let title = match (&self.form.edit, self.onboarding) {
            (_, true) => "Kurulum 3/3 · Hesap".to_string(),
            (Some(n), false) => format!("Hesabı düzenle: {n}"),
            (None, false) => "Yeni hesap".to_string(),
        };
        let area = panel::render(
            f,
            outer,
            &theme,
            hits,
            0,
            &panel::Panel::new(&title)
                .focused(content_focus(app))
                .flush(true),
        );
        if self.onboarding {
            step_gauge(f, outer, &theme, 3, 3);
        }
        let h = area.height;
        self.view_h = h;
        if self.follow_focus {
            let (top, bottom) = self.focus_rows();
            self.scroll = keep_visible(self.scroll, top, bottom, h);
            self.follow_focus = false;
        }
        self.scroll = self.scroll.min(total.saturating_sub(h));
        let c = Canvas {
            area: Rect::new(area.x, area.y, area.width, h),
            scroll: self.scroll,
        };
        hits.add(
            area,
            0,
            HitTarget::Scroll(crate::tui::hit::ScrollId("acct.form")),
        );
        let cfg = &app.config;
        let edit = self.form.edit.is_some();

        // Hesap adı
        c.put(
            f,
            2,
            0,
            "Hesap adı (kendi verdiğiniz kısa ad)",
            theme.bold(),
        );
        let name_status = match self.shown_error(cfg, F::Name) {
            Some(e) => Some(FieldStatus::err(e)),
            None if edit => Some(FieldStatus::ok("kayıtlı hesap")),
            None if !self.form.name.is_blank() => Some(FieldStatus::ok("")),
            None => None,
        };
        self.draw_field(
            f,
            &c,
            hits,
            &theme,
            1,
            2,
            ID_NAME,
            &self.form.name,
            SHORT_W,
            F::Name,
            !edit,
            name_status,
        );
        c.put(
            f,
            4,
            2,
            if edit {
                "Ad düzenlemede değiştirilemez."
            } else {
                "Sadece harf, rakam, - ve _ kullanın. Örn: ornek, musteri-x"
            },
            theme.base(),
        );

        // Yöntem
        c.put(f, 2, 4, "Token nereden okunsun?", theme.bold());
        let opts = [
            "Ortam değişkeninden (önerilen: token dosyaya yazılmaz)",
            if cfg!(unix) {
                "Token'ı buraya yapıştıracağım (ayar dosyasına yazılır, izin 600)"
            } else {
                "Token'ı buraya yapıştıracağım (ayar dosyasına düz metin yazılır)"
            },
        ];
        for (i, label) in opts.iter().enumerate() {
            let vy = 5 + i as u16;
            let Some(r) = c.row(vy) else { continue };
            let sel = (i == 1) == self.form.use_token;
            let mark = match (sel, theme.ascii) {
                (true, false) => "(•)",
                (true, true) => "(*)",
                (false, _) => "( )",
            };
            let text = format!("{mark} {label}");
            let fid = if i == 0 { F::MethodEnv } else { F::MethodToken };
            let st = if self.focus == fid {
                theme.focus()
            } else {
                theme.base()
            };
            let w = super::accounts::kit::put(f, r, 2, 0, &text, st);
            hits.add(
                Rect::new(r.x + 2, r.y, w, 1),
                0,
                HitTarget::Option {
                    group: ID_METHOD,
                    index: i,
                },
            );
        }

        // Ortam değişkeni ya da token
        let sy = self.secret_row();
        if self.form.use_token {
            c.put(f, 2, sy - 1, "Token", theme.bold());
            let st = if let Some(e) = self.shown_error(cfg, F::Token) {
                Some(FieldStatus::err(e))
            } else if !self.form.token.is_blank() {
                Some(FieldStatus::ok(format!(
                    "{} {}",
                    if self.form.pasted {
                        "yapıştırıldı"
                    } else {
                        "girildi"
                    },
                    masked_note(&self.form.token)
                )))
            } else if self.form.has_old_token(cfg) {
                Some(FieldStatus::ok("boş: kayıtlı token korunur"))
            } else {
                None
            };
            let fw = self.draw_field(
                f,
                &c,
                hits,
                &theme,
                sy,
                2,
                ID_TOKEN,
                &self.form.token,
                8,
                F::Token,
                true,
                None,
            );
            if let (Some(r), Some(st)) = (c.row(sy), st) {
                let x = r.x + 2 + fw + 2;
                let stw = width_of(&format!("{} {}", theme.g.ok, st.text));
                render_status(f, x, r.y, r.width.saturating_sub(x - r.x), &theme, &st);
                if !self.form.token.is_blank() {
                    let bx = (x + stw + 3).min(r.x + r.width.saturating_sub(12));
                    render_inline(
                        f,
                        bx,
                        r.y,
                        (r.x + r.width).saturating_sub(bx),
                        &theme,
                        hits,
                        0,
                        BTN_CLEAR,
                        "Temizle",
                        self.focus == F::TokenClear,
                        true,
                    );
                }
            }
            c.put(
                f,
                4,
                sy + 1,
                "Ctrl+Shift+V ya da sağ tık → Yapıştır. Token ekranda asla gösterilmez.",
                theme.base(),
            );
            if edit {
                c.put(
                    f,
                    4,
                    sy + 2,
                    "Değiştirmek istemiyorsanız boş bırakın.",
                    theme.base(),
                );
            }
        } else {
            c.put(f, 2, sy - 1, "Ortam değişkeninin adı", theme.bold());
            let st = match self.shown_error(cfg, F::Env) {
                Some(e) => Some(FieldStatus::err(e)),
                None if self.form.env.is_blank() => None,
                None if self.form.env_defined() => {
                    Some(FieldStatus::ok("bu terminalde tanımlı (değeri gizli)"))
                }
                None => Some(FieldStatus::warn("bu terminalde tanımlı değil")),
            };
            self.draw_field(
                f,
                &c,
                hits,
                &theme,
                sy,
                2,
                ID_ENV,
                &self.form.env,
                SHORT_W,
                F::Env,
                true,
                st,
            );
            let var = match self.form.env.trimmed() {
                v if v.is_empty() => "CF_API_TOKEN_AD".to_string(),
                v => v,
            };
            // Yonerge degiskenin durumuna gore: tanimliysa "hazir", degilse adim adim.
            let (l1, l2) = if !self.form.env.is_blank() && self.form.env_defined() {
                (
                    "Hazır: token bu değişkenden okunur. [ Kaydet ve test et ]'e basın."
                        .to_string(),
                    crate::config::env_persist_hint(&var),
                )
            } else {
                (
                    format!(
                        "1) Kaydedip Q ile çıkın 2) {} yazın",
                        crate::config::env_set_cmd(&var, "<token>")
                    ),
                    "3) cfdns yazıp Enter. Kolay yol: üstte \"Token'ı buraya yapıştıracağım\"."
                        .to_string(),
                )
            };
            c.put(f, 4, sy + 1, &l1, theme.base());
            c.put(f, 4, sy + 2, &l2, theme.base());
        }

        // Gelişmiş
        let ay = sy + 4;
        if let Some(r) = c.row(ay) {
            let text = self.adv_header(&theme);
            let st = if self.focus == F::Adv {
                theme.focus()
            } else {
                theme.bold()
            };
            let w = super::accounts::kit::put(f, r, 2, 0, &text, st);
            hits.add(Rect::new(r.x + 2, r.y, w, 1), 0, HitTarget::Toggle(ID_ADV));
        }
        if self.adv_open {
            c.put(f, 4, ay + 1, "Account ID (isteğe bağlı)", theme.base());
            self.draw_field(
                f,
                &c,
                hits,
                &theme,
                ay + 1,
                31,
                ID_ACC,
                &self.form.account_id,
                LONG_W,
                F::AccountId,
                true,
                None,
            );
            c.put(
                f,
                6,
                ay + 2,
                "Token birden fazla Cloudflare hesabını görüyorsa tek hesaba kısıtlar.",
                theme.base(),
            );
            c.put(
                f,
                6,
                ay + 3,
                "Hesaba ait token'da gereklidir. Bilmiyorsanız boş bırakın.",
                theme.base(),
            );
            c.put(f, 4, ay + 4, "Açıklama (isteğe bağlı)", theme.base());
            self.draw_field(
                f,
                &c,
                hits,
                &theme,
                ay + 4,
                31,
                ID_DESC,
                &self.form.description,
                LONG_W,
                F::Desc,
                true,
                None,
            );
            c.put(f, 6, ay + 5, "Örn: Örnek Ltd. ana hesap", theme.base());
        }
        // Form içerikten uzunsa: kenarda kaydırma çubuğu ve konum (`1-15 / 19`).
        if total > h {
            scrollbar::render(
                f,
                outer,
                &theme,
                hits,
                0,
                crate::tui::hit::ScrollId("acct.form"),
                total as usize,
                self.scroll as usize,
                h as usize,
            );
            panel::bottom_right(
                f,
                outer,
                ratatui::text::Line::raw(scrollbar::position_text(
                    total as usize,
                    self.scroll as usize,
                    h as usize,
                )),
            );
        }
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        if !matches!(act, Action::Tick) {
            self.check_disabled_press(app);
        }
        let stops = self.stops();
        if !stops.contains(&self.focus) {
            self.focus = stops[0];
        }
        match act {
            Action::Tick => {
                self.check_disabled_press(app);
                Nav::Stay
            }
            Action::FocusEnter { from_end } => {
                if std::mem::take(&mut self.just_shown) && !*from_end {
                    let f = self.focus;
                    self.set_focus(f);
                    return Nav::Stay;
                }
                let f = if *from_end {
                    *stops.last().unwrap_or(&F::MethodEnv)
                } else {
                    stops[0]
                };
                self.set_focus(f);
                Nav::Stay
            }
            // Secenek grubunda ↑↓ secenekler arasinda gezer (gorunusleri alt alta).
            Action::Down if self.focus == F::MethodEnv => {
                self.select_method(true);
                Nav::Stay
            }
            Action::Up if self.focus == F::MethodToken => {
                self.select_method(false);
                Nav::Stay
            }
            Action::Input(k)
                if matches!(self.focus, F::MethodEnv | F::MethodToken)
                    && matches!(k.code, crossterm::event::KeyCode::Char(_)) =>
            {
                // Yazmaya baslandi: odak secili yontemin metin alanina gecer, karakter oraya.
                // Ortam degiskeni alani yalniz otomatik oneriyi tasiyorsa once temizlenir.
                let target = if self.form.use_token {
                    F::Token
                } else {
                    if !self.form.env_manual {
                        self.form.env.clear();
                    }
                    F::Env
                };
                self.set_focus(target);
                if let Some(inp) = self.input_mut(target) {
                    if inp.handle_key(*k) {
                        self.touch(target);
                        match target {
                            F::Env => self.form.env_manual = true,
                            F::Token => self.form.pasted = false,
                            _ => {}
                        }
                    }
                }
                Nav::Stay
            }
            Action::FocusNext | Action::Down => match step_focus(&stops, self.focus, true) {
                Some(f) => {
                    self.touch(self.focus);
                    self.set_focus(f);
                    Nav::Stay
                }
                None if matches!(act, Action::Down) => Nav::Stay,
                None => {
                    self.touch(self.focus);
                    Nav::Ignored
                }
            },
            Action::FocusPrev | Action::Up => match step_focus(&stops, self.focus, false) {
                Some(f) => {
                    self.touch(self.focus);
                    self.set_focus(f);
                    Nav::Stay
                }
                None if matches!(act, Action::Up) => Nav::Stay,
                None => Nav::Ignored,
            },
            Action::Left | Action::Right if matches!(self.focus, F::MethodEnv | F::MethodToken) => {
                let tok = !self.form.use_token;
                self.select_method(tok);
                Nav::Stay
            }
            Action::Activate => match self.focus {
                F::MethodEnv | F::MethodToken => {
                    self.select_method(self.focus == F::MethodToken);
                    let next = if self.form.use_token {
                        F::Token
                    } else {
                        F::Env
                    };
                    self.set_focus(next);
                    Nav::Stay
                }
                F::Adv => {
                    self.adv_open = !self.adv_open;
                    self.follow_focus = true;
                    Nav::Stay
                }
                F::TokenClear => {
                    self.form.token.clear();
                    self.form.pasted = false;
                    self.set_focus(F::Token);
                    Nav::Stay
                }
                cur => {
                    self.touch(cur);
                    match step_focus(&stops, cur, true) {
                        Some(n) => {
                            self.set_focus(n);
                            Nav::Stay
                        }
                        // Son alanda Enter: birincil düğme (Kaydet ve test et)
                        None => Nav::Ignored,
                    }
                }
            },
            Action::Toggle => match self.focus {
                F::MethodEnv | F::MethodToken => {
                    self.select_method(self.focus == F::MethodToken);
                    Nav::Stay
                }
                F::Adv => {
                    self.adv_open = !self.adv_open;
                    self.follow_focus = true;
                    Nav::Stay
                }
                F::TokenClear => {
                    self.form.token.clear();
                    self.form.pasted = false;
                    self.set_focus(F::Token);
                    Nav::Stay
                }
                _ => Nav::Stay,
            },
            Action::Input(k) => {
                let cur = self.focus;
                if cur == F::Name && self.form.edit.is_some() {
                    return Nav::Stay;
                }
                if let Some(inp) = self.input_mut(cur) {
                    if inp.handle_key(*k) {
                        self.touch(cur);
                        match cur {
                            F::Name => self.form.suggest_env(),
                            F::Env => self.form.env_manual = true,
                            F::Token => self.form.pasted = false,
                            _ => {}
                        }
                    }
                }
                Nav::Stay
            }
            Action::Paste(s) => {
                let cur = self.focus;
                if cur == F::Name && self.form.edit.is_some() {
                    return Nav::Stay;
                }
                if let Some(inp) = self.input_mut(cur) {
                    let n = inp.paste(s);
                    self.touch(cur);
                    match cur {
                        F::Name => self.form.suggest_env(),
                        F::Env => self.form.env_manual = true,
                        F::Token => self.form.pasted = true,
                        _ => {}
                    }
                    if n > 1 {
                        app.set_info(format!("{n} satır birleştirildi"));
                    }
                }
                Nav::Stay
            }
            Action::Click { target, .. } => {
                match *target {
                    HitTarget::Field(id) => {
                        let (fid, w) = match id {
                            ID_NAME => (F::Name, SHORT_W),
                            ID_ENV => (F::Env, SHORT_W),
                            ID_TOKEN => (F::Token, 8),
                            ID_ACC => (F::AccountId, LONG_W),
                            ID_DESC => (F::Desc, LONG_W),
                            _ => return Nav::Stay,
                        };
                        if self.focus != fid {
                            self.touch(self.focus);
                        }
                        self.set_focus(fid);
                        let col = app.click_col.unwrap_or(0) as usize;
                        if let Some(inp) = self.input_mut(fid) {
                            inp.click_at(col, w as usize);
                        }
                    }
                    HitTarget::Option {
                        group: ID_METHOD,
                        index,
                    } => self.select_method(index == 1),
                    HitTarget::Toggle(ID_ADV) => {
                        self.focus = F::Adv;
                        self.adv_open = !self.adv_open;
                        self.follow_focus = true;
                    }
                    _ => {}
                }
                Nav::Stay
            }
            Action::Scroll { lines, .. } => {
                let max = self.total_rows().saturating_sub(self.view_h);
                let s = self.scroll as i32 + *lines as i32;
                self.scroll = s.clamp(0, max as i32) as u16;
                Nav::Stay
            }
            Action::PageDown | Action::End => {
                self.scroll = self.total_rows().saturating_sub(self.view_h);
                Nav::Stay
            }
            Action::PageUp | Action::Home => {
                self.scroll = 0;
                Nav::Stay
            }
            Action::Press(BTN_CLEAR) => {
                self.form.token.clear();
                self.form.pasted = false;
                self.set_focus(F::Token);
                Nav::Stay
            }
            Action::Press(ButtonId("save")) => self.save(app),
            Action::Press(ButtonId("back")) | Action::Back => self.leave(),
            Action::ModalAnswer {
                modal: ASK_LEAVE,
                button: ButtonId("leave"),
            } => {
                self.form.token.clear();
                self.back_nav()
            }
            Action::ModalAnswer { .. } => Nav::Stay,
            _ => Nav::Ignored,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::VerifyState;
    use crate::tui::testkit::*;
    use crossterm::event::KeyCode;

    #[test]
    fn profile_form_validation() {
        let cfg = Config::default();
        let mut p = ProfileForm::default();
        assert_eq!(p.to_profile(&cfg).unwrap_err(), "Hesap adı boş olamaz.");
        p.name.set("ornek hesap");
        assert_eq!(
            p.to_profile(&cfg).unwrap_err(),
            "Sadece harf, rakam, - ve _ kullanın."
        );
        p.name.set("ornek");
        p.suggest_env();
        assert_eq!(p.env.value(), "CF_API_TOKEN_ORNEK");
        // Ortam değişkeni kipi
        let (n, prof) = p.to_profile(&cfg).unwrap();
        assert_eq!(n, "ornek");
        assert_eq!(prof.api_token_env.as_deref(), Some("CF_API_TOKEN_ORNEK"));
        assert!(prof.api_token.is_none());
        p.env.set("CF-X");
        assert_eq!(
            p.to_profile(&cfg).unwrap_err(),
            "Sadece büyük harf, rakam ve _ kullanın."
        );
        // Token kipi: iki yöntem aynı anda doldurulamaz (tek seçim)
        p.use_token = true;
        assert_eq!(p.to_profile(&cfg).unwrap_err(), "Token boş olamaz.");
        p.token.set("cok-gizli-token");
        let (_, prof) = p.to_profile(&cfg).unwrap();
        assert_eq!(prof.api_token.as_deref(), Some("cok-gizli-token"));
        assert!(prof.api_token_env.is_none());
        // Ad zaten var
        let mut cfg2 = Config::default();
        cfg2.accounts
            .insert("ornek".into(), AccountProfile::default());
        let e = p.to_profile(&cfg2).unwrap_err();
        assert!(e.starts_with("Bu ad zaten var."), "{e}");
        assert!(!e.contains("cok-gizli-token"));
        assert!(!format!("{p:?}").contains("cok-gizli-token"));
    }

    #[test]
    fn edit_keeps_old_token_when_blank() {
        let mut cfg = Config::default();
        cfg.accounts.insert(
            "ornek".into(),
            AccountProfile {
                api_token: Some("eski-token".into()),
                email: Some("a@b.c".into()),
                account_id: Some("acc-1".into()),
                ..Default::default()
            },
        );
        let p = ProfileForm::for_edit("ornek", cfg.accounts.get("ornek"));
        assert!(p.use_token);
        assert!(p.token.is_blank(), "token alanı boş gelir");
        assert_eq!(p.account_id.value(), "acc-1");
        let (n, prof) = p.to_profile(&cfg).unwrap();
        assert_eq!(n, "ornek");
        assert_eq!(prof.api_token.as_deref(), Some("eski-token"));
        assert_eq!(
            prof.email.as_deref(),
            Some("a@b.c"),
            "diğer alanlar korunur"
        );
        // Ortam değişkenine geçiş: eski token silinir
        let mut p2 = p.clone();
        p2.use_token = false;
        p2.env.set("CF_ORNEK");
        let (_, prof) = p2.to_profile(&cfg).unwrap();
        assert!(prof.api_token.is_none());
        assert_eq!(prof.api_token_env.as_deref(), Some("CF_ORNEK"));
    }

    fn form_tui(edit: Option<&str>, onboarding: bool) -> crate::tui::shell::Tui {
        let mut t = test_tui();
        push(
            &mut t,
            Target::AccountForm {
                edit: edit.map(String::from),
                onboarding,
            },
        );
        t
    }

    fn type_str(t: &mut crate::tui::shell::Tui, s: &str) {
        for c in s.chars() {
            ch(t, c);
        }
    }

    #[test]
    fn typing_on_method_option_goes_to_field_not_shortcuts() {
        // Kullanıcı senaryosu: ad → Tab (seçenek) → Tab → Ctrl+U → "CF_TEST_TOKEN".
        let mut t = form_tui(None, true);
        render(&mut t, 80, 24);
        type_str(&mut t, "yenihesap");
        key(&mut t, KeyCode::Tab);
        // Seçenek grubu tek durak: odak seçili seçenekte, kısayol yok.
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("←→/↑↓ yöntem seç"), "{s}");
        type_str(&mut t, "CF_TEST_TOKEN");
        assert_eq!(t.top_id(), Some(ScreenId::AccountForm), "'S' kaydetmemeli");
        assert!(
            !t.app.config.accounts.contains_key("yenihesap"),
            "hesap sessizce kaydedilmemeli"
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("CF_TEST_TOKEN"), "{s}");
        assert!(
            !s.contains("CF_API_TOKEN_YENIHESAP"),
            "öneri yazılanla değişmeli\n{s}"
        );
        // İkinci Tab metin alanından sonraki öğeye gider (seçenek tekrar durak değil).
        let mut t = form_tui(None, true);
        render(&mut t, 80, 24);
        type_str(&mut t, "b");
        key(&mut t, KeyCode::Tab);
        key(&mut t, KeyCode::Tab);
        assert!(
            t.stack.last().unwrap().focus_in_text(),
            "ortam değişkeni alanı"
        );
    }

    #[test]
    fn k3_env_mode_renders_and_suggests() {
        let mut t = form_tui(None, true);
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Kurulum 3/3: Hesabı tanıtın · Yalnızca ayar dosyası yazılır"),
            "{s}"
        );
        assert!(s.contains("(•) Ortam değişkeninden"), "{s}");
        assert!(
            s.contains("‹Kaydet ve test et (S)›"),
            "boş formda Kaydet devre dışı\n{s}"
        );
        assert!(s.contains("Yazı alanındasınız"), "{s}");
        type_str(&mut t, "musteri-x");
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("[ musteri-x"), "{s}");
        assert!(s.contains("CF_API_TOKEN_MUSTERI_X"), "{s}");
        assert!(s.contains("⚠ bu terminalde tanımlı değil"), "{s}");
        assert!(
            s.contains(&crate::config::env_set_cmd(
                "CF_API_TOKEN_MUSTERI_X",
                "<token>"
            )),
            "{s}"
        );
        assert!(
            s.contains("Değişken tanımlı değil: kaydedebilirsiniz"),
            "{s}"
        );
        assert!(s.contains("[ Kaydet ve test et (S) ]"), "{s}");
        assert!(
            s.contains("▸ Gelişmiş seçenekler (Account ID, açıklama) — boş"),
            "{s}"
        );
        assert_invariants(&mut t);
        // Geçersiz ad
        let mut t = form_tui(None, false);
        type_str(&mut t, "ornek hesap");
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("✗ Sadece harf, rakam, - ve _ kullanın."), "{s}");
        assert!(s.contains("Ana menü › Hesaplar › Yeni hesap"), "{s}");
        // Var olan ad
        let mut t = form_tui(None, false);
        type_str(&mut t, "ornek");
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("✗ Bu ad zaten var."), "{s}");
    }

    #[test]
    fn k3_token_mode_paste_masks_and_debug_hides() {
        let mut t = form_tui(None, true);
        type_str(&mut t, "yeni");
        // Token yöntemi: fare ile seç
        assert!(click_label(&mut t, "( ) Token'ı buraya"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("(•) Token'ı buraya yapıştıracağım"), "{s}");
        // Token alanına git (Tab) ve yapıştır
        key(&mut t, KeyCode::Tab);
        t.on_paste("  SUPERGIZLI-token-12345678901\n");
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("[ ********"), "{s}");
        assert!(s.contains("✓ yapıştırıldı (28 karakter)"), "{s}");
        assert!(s.contains("[ Temizle ]"), "{s}");
        assert!(!s.contains("SUPERGIZLI"), "{s}");
        assert!(!format!("{:?}", t.app.status).contains("SUPERGIZLI"));
        assert_invariants(&mut t);
        // Temizle
        assert!(click_label(&mut t, "[ Temizle ]"));
        let s = text(&render(&mut t, 80, 24));
        assert!(!s.contains("yapıştırıldı"), "{s}");
    }

    #[test]
    fn k3_advanced_open_scrolls_and_edit_mode() {
        let mut t = form_tui(None, false);
        assert!(click_label(&mut t, "▸ Gelişmiş seçenekler"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("▾ Gelişmiş seçenekler"), "{s}");
        // Account ID alanına Tab ile git → form kayar, alan görünür
        for _ in 0..3 {
            key(&mut t, KeyCode::Tab);
        }
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Account ID (isteğe bağlı)"), "{s}");
        assert!(s.contains("Hesaba ait token'da gereklidir."), "{s}");
        key(&mut t, KeyCode::Tab);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Açıklama (isteğe bağlı)"), "{s}");
        assert!(s.contains("Örn: Örnek Ltd. ana hesap"), "{s}");
        assert_invariants(&mut t);
        // Düzenle kipi
        let mut t = form_tui(Some("ornek"), false);
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Ana menü › Hesaplar › Hesabı düzenle: ornek"),
            "{s}"
        );
        assert!(s.contains("Ad düzenlemede değiştirilemez."), "{s}");
        assert!(s.contains("[ CF_TOKEN_ORNEK"), "env adı dolu gelir\n{s}");
        assert!(s.contains("yorumlar korunmaz"), "{s}");
        assert_invariants(&mut t);
    }

    #[test]
    fn k3_disabled_save_focuses_first_error_and_esc_asks() {
        let mut t = form_tui(None, false);
        // Ad alanından çık (Tab), boş ad hatası henüz görünmez; devre dışı Kaydet'e tık
        key(&mut t, KeyCode::Tab);
        assert!(click_label(&mut t, "‹Kaydet ve test et"));
        t.on_tick();
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("⚠ Önce 2 alanı düzeltin") || s.contains("✗ Hesap adı boş olamaz."),
            "{s}"
        );
        assert!(s.contains("✗ Hesap adı boş olamaz."), "{s}");
        assert!(
            t.stack.last().unwrap().focus_in_text(),
            "ilk hatalı alana (ad) odaklanır"
        );
        // Doldurulmuş formdan Esc → W-SOR
        type_str(&mut t, "abc");
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.modal_id(), Some(ASK_LEAVE));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Girdiğiniz bilgiler kaydedilmedi"), "{s}");
        assert!(s.contains("Kaydetmeden çık"), "{s}");
        key(&mut t, KeyCode::Esc); // güvenli: forma dön
        assert_eq!(t.top_id(), Some(ScreenId::AccountForm));
        key(&mut t, KeyCode::Esc);
        assert!(click_label(&mut t, "[ Kaydetmeden çık ]"));
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        // Boş form: Esc doğrudan geri
        let mut t = form_tui(None, false);
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
    }

    #[tokio::test]
    async fn k3_save_writes_config_selects_and_verifies() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cfdns").join("config.toml");
        let mut t = test_tui();
        t.app.config_path = path.clone();
        t.app.profile = None;
        push(
            &mut t,
            Target::AccountForm {
                edit: None,
                onboarding: false,
            },
        );
        type_str(&mut t, "musteri");
        key(&mut t, KeyCode::Tab); // yöntem: ortam
        key(&mut t, KeyCode::Down); // token yöntemi
        key(&mut t, KeyCode::Enter); // seç + token alanı
        t.on_paste("gizli-token-degeri-XYZ");
        ctrl(&mut t, 's');
        assert_eq!(t.top_id(), Some(ScreenId::VerifyResult));
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("[accounts.musteri]"), "{written}");
        assert!(written.contains("api_token = \"gizli-token-degeri-XYZ\""));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert_eq!(t.app.profile.as_deref(), Some("musteri"));
        assert_eq!(
            t.app.verify.get("musteri"),
            Some(&VerifyState::Pending),
            "doğrulama başladı"
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(!s.contains("gizli-token"), "{s}");
        assert!(s.contains("✓ Hesap kaydedildi: musteri"), "{s}");
        // Düzenle: boş token eskisini korur
        push(
            &mut t,
            Target::AccountForm {
                edit: Some("musteri".into()),
                onboarding: false,
            },
        );
        ctrl(&mut t, 's');
        let cfg = Config::load(&path).unwrap();
        assert_eq!(
            cfg.accounts["musteri"].api_token.as_deref(),
            Some("gizli-token-degeri-XYZ")
        );
    }

    /// v2: form odak panelinde (`┏▶`), kurulumda adım göstergesi; Gelişmiş açılınca 80x24'te
    /// kaydırma çubuğu ve konum; 120x40'ta taşma yok.
    #[test]
    fn k3_panel_snapshots_80x24_120x40() {
        let mut t = form_tui(None, true);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("┏▶ Kurulum 3/3 · Hesap"), "{s}");
        assert!(s.contains("3 / 3 ━"), "{s}");
        assert!(s.contains("Hesap adı (kendi verdiğiniz kısa ad)"), "{s}");
        assert_invariants(&mut t);
        let mut t = form_tui(None, false);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("┏▶ Yeni hesap"), "{s}");
        assert!(click_label(&mut t, "▸ Gelişmiş seçenekler"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains(" / 19 "), "konum metni\n{s}");
        assert!(s.contains("▼"), "kaydırma çubuğu\n{s}");
        let big = text(&render(&mut t, 120, 40));
        assert!(big.contains("Örn: Örnek Ltd. ana hesap"), "{big}");
        assert!(!big.contains(" / 19 "), "{big}");
        let mut t = form_tui(Some("ornek"), false);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Hesabı düzenle: ornek ━"), "{s}");
    }
}
