//! K1 Karşılama, K2 Token nasıl oluşturulur, K4 Bağlantı testi sonucu
//! (v2 §4.3: panel görünümü, başlıkta adım `LineGauge`'ı; K2 gövdesi kaydırılabilir).
//!
//! Kurulum akışı yığını sığ tutar: K1 → K2 → K3 → K4 geçişleri `Nav::Replace` ile yapılır
//! (yığında her an tek kurulum ekranı). K4'ten `[ Yeni iş: kural yaz ]` yığını ana menüye
//! indirip iş düzenleyicisini açar (`Nav::HomeThen`, yığın `[M, S1]`); `[ Ana menü ]` her zaman temiz bir
//! ana menüye döner.
//! Geri tuşları kurulumun bir önceki adımını açar (K2 → K1, K3 → K2, K4 → Ana menü).

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::accounts::kit::{put_lines, scroll_action, scroll_body, step_gauge};
use crate::tui::action::{Action, EditorStart, Nav, Prefill, StartPoint, Target};
use crate::tui::app::{App, BgMsg};
use crate::tui::hit::{ButtonId, HitMap, ScrollId};
use crate::tui::modals::theme_of;
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::text::accounts_text::{verify_lines_tr, verify_view, VerifyView};
use crate::tui::text::wrap_text;
use crate::tui::theme::Theme;
use crate::tui::widgets::panel;

/// Stilli metin satırı.
type Styled = (String, Style);

// ---------------------------------------------------------------------------
// K1 — Karşılama
// ---------------------------------------------------------------------------

const WELCOME_TEXT: [&str; 13] = [
    "cfdns, Cloudflare'de yönettiğiniz çok sayıda alan adının (domain) DNS",
    "kayıtlarını tek seferde ve güvenli biçimde değiştirmenizi sağlar.",
    "Örnek: \"A kaydı 203.0.113.10 olan her alan adında 198.51.100.20 yap\".",
    "",
    "Nasıl çalışır?",
    " 1. Hesap     Cloudflare hesabınızı bir kez tanıtırsınız.",
    " 2. Kural     EĞER … İSE … kurallarını serbestçe yazarsınız.",
    " 3. Önizleme  Ne değişeceği gösterilir. Bu adımda HİÇBİR ŞEY değişmez.",
    " 4. Uygula    Onaylarsanız ('evet' yazarak) değişiklik yapılır.",
    " 5. Sonuç     Her değişiklik kaydedilir; gerekirse GERİ ALINABİLİR.",
    "",
    "Fare kullanabilirsiniz: düğmelere, parçalara ve satırlara tıklayın,",
    "tekerlekle kaydırın. Klavye: ↑↓ hareket, Enter seç, Esc geri, F1 yardım.",
];

/// K1 — Karşılama (Kurulum 1/3).
pub struct Welcome;

/// K1 — Karşılama (Kurulum 1/3).
pub fn welcome() -> Box<dyn Screen> {
    Box::new(Welcome)
}

fn styled_lines(theme: &Theme, lines: &[&str]) -> Vec<Line<'static>> {
    lines
        .iter()
        .map(|l| {
            let st = if l.trim_start().starts_with("Nasıl") {
                theme.bold()
            } else {
                Style::default()
            };
            Line::styled(l.to_string(), st)
        })
        .collect()
}

/// Kurulum paneli (odak düğme çubuğunda: Idle) + başlıkta adım göstergesi. İç alanı döndürür.
fn setup_panel(
    f: &mut Frame,
    area: Rect,
    t: &Theme,
    hits: &mut HitMap,
    title: &str,
    step: usize,
) -> Rect {
    let inner = panel::render(f, area, t, hits, 0, &panel::Panel::new(title));
    step_gauge(f, area, t, step, 3);
    inner
}

impl Screen for Welcome {
    fn id(&self) -> ScreenId {
        ScreenId::Welcome
    }
    fn step(&self, _app: &App) -> StepLine {
        StepLine::new("Hoş geldiniz › Kurulum 1/3: Tanışma", Safety::NoChange)
    }
    fn info(&self, _app: &App) -> [String; 2] {
        [
            "Henüz bir Cloudflare hesabı tanımlı değil. Önce hesabınızı tanıtacağız.".into(),
            "→ Şimdi: [ Başlayalım ] düğmesine basın (Enter). Yaklaşık 3 dakika sürer.".into(),
        ]
    }
    fn buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        vec![
            ButtonSpec::new("start", "Başlayalım").primary(),
            ButtonSpec::new("have_token", "Zaten token'ım var: hesap ekle"),
            ButtonSpec::new("quit", "Çıkış").key('Q'),
        ]
    }
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let t = theme_of(app);
        let h = (WELCOME_TEXT.len() as u16 + 2).min(area.height);
        let pa = Rect::new(area.x, area.y, area.width, h);
        let inner = setup_panel(f, pa, &t, hits, "Kurulum 1/3 · Tanışma", 1);
        put_lines(f, inner, &styled_lines(&t, &WELCOME_TEXT));
    }
    fn on_action(&mut self, act: &Action, _app: &mut App) -> Nav {
        match act {
            Action::Press(ButtonId("start")) => Nav::Replace(Target::TokenGuide),
            Action::Press(ButtonId("have_token")) => Nav::Replace(Target::AccountForm {
                edit: None,
                onboarding: true,
            }),
            Action::Press(ButtonId("quit")) | Action::Back => Nav::Quit,
            // Odaklanacak içerik yok: odak düğme çubuğunda (birincil düğme) kalır.
            Action::FocusEnter { .. } => Nav::Ignored,
            Action::Tick => Nav::Stay,
            _ => Nav::Ignored,
        }
    }
}

// ---------------------------------------------------------------------------
// K2 — Token nasıl oluşturulur
// ---------------------------------------------------------------------------

const GUIDE_TEXT: [&str; 16] = [
    "1. https://dash.cloudflare.com adresine girin ve oturum açın.",
    "2. Sağ üstteki kişi simgesi → \"My Profile\" (Profilim) → \"API Tokens\".",
    "3. \"Create Token\" (Token oluştur) düğmesine basın.",
    "4. \"Edit zone DNS\" şablonunun yanındaki \"Use template\" düğmesine basın.",
    "5. \"Permissions\" (İzinler) bölümü şu iki satırı içermeli:",
    "     Zone · DNS  · Edit    → DNS kayıtlarını değiştirebilmek için",
    "     Zone · Zone · Read    → alan adlarını listeleyebilmek için",
    "   İkinci satır yoksa \"+ Add more\" ile ekleyin.",
    "6. \"Zone Resources\": Include · All zones from an account · hesabınız.",
    "7. \"Continue to summary\" → \"Create Token\".",
    "8. Görünen uzun metni KOPYALAYIN. Cloudflare onu bir daha göstermez.",
    "   Token bir şifre gibidir; kimseyle paylaşmayın.",
    "İsteğe bağlı: \"Erişilen hesaplar\" listesi için Account · Account Settings ·",
    "Read izni de ekleyin (zorunlu değil).",
    "Hesaba ait token (Account API Tokens) kullanıyorsanız sonraki adımda",
    "\"Gelişmiş seçenekler › Account ID\" alanını doldurun.",
];

const GUIDE_SCROLL: ScrollId = ScrollId("k2.body");

/// K2 — Token nasıl oluşturulur (Kurulum 2/3). Gövde küçük pencerede kaydırılır
/// (tekerlek, ↑↓, PgUp/PgDn, kaydırma çubuğu).
#[derive(Default)]
pub struct TokenGuide {
    scroll: usize,
    total: usize,
    view: usize,
}

/// K2 — Token nasıl oluşturulur (Kurulum 2/3).
pub fn token_guide() -> Box<dyn Screen> {
    Box::new(TokenGuide::default())
}

impl Screen for TokenGuide {
    fn id(&self) -> ScreenId {
        ScreenId::TokenGuide
    }
    fn step(&self, _app: &App) -> StepLine {
        StepLine::new("Kurulum 2/3: Token oluşturun", Safety::NoChange)
            .with_crumb("Hoş geldiniz", Target::Welcome)
    }
    fn info(&self, _app: &App) -> [String; 2] {
        [
            "Token, programın sizin adınıza Cloudflare'e bağlanmasını sağlayan anahtardır.".into(),
            "→ Şimdi: tarayıcıda aşağıdaki adımları izleyin, token'ı kopyalayın, [ İleri ].".into(),
        ]
    }
    fn buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        vec![
            ButtonSpec::new("next", "İleri: token'ı girin").primary(),
            ButtonSpec::new("back", "Geri"),
        ]
    }
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let t = theme_of(app);
        let h = (GUIDE_TEXT.len() as u16 + 2).min(area.height);
        let pa = Rect::new(area.x, area.y, area.width, h);
        let inner = setup_panel(f, pa, &t, hits, "Kurulum 2/3 · Token", 2);
        let lines: Vec<Line> = GUIDE_TEXT.iter().map(|l| Line::raw(*l)).collect();
        let (total, view, scroll) =
            scroll_body(f, pa, inner, &t, hits, GUIDE_SCROLL, &lines, self.scroll);
        (self.total, self.view, self.scroll) = (total, view, scroll);
    }
    fn on_action(&mut self, act: &Action, _app: &mut App) -> Nav {
        if !matches!(act, Action::Home | Action::End) {
            if let Some(s) = scroll_action(act, self.scroll, self.total, self.view) {
                self.scroll = s;
                return Nav::Stay;
            }
        }
        match act {
            Action::Press(ButtonId("next")) => Nav::Replace(Target::AccountForm {
                edit: None,
                onboarding: true,
            }),
            Action::Press(ButtonId("back")) | Action::Back => Nav::Replace(Target::Welcome),
            Action::FocusEnter { .. } => Nav::Ignored,
            Action::Tick => Nav::Stay,
            _ => Nav::Ignored,
        }
    }
}

// ---------------------------------------------------------------------------
// K4 — Bağlantı testi sonucu
// ---------------------------------------------------------------------------

/// K4 — Bağlantı testi sonucu. Kayıttan hemen sonra açılır (K3); doğrulama arka planda sürer,
/// kullanıcı beklemek zorunda değildir (düğmeler hep etkin).
pub struct VerifyResult {
    profile: String,
    onboarding: bool,
}

/// K4 — Bağlantı testi sonucu.
pub fn verify_result(profile: String, onboarding: bool) -> Box<dyn Screen> {
    Box::new(VerifyResult {
        profile,
        onboarding,
    })
}

impl VerifyResult {
    fn view(&self, app: &App) -> VerifyView {
        verify_view(
            &self.profile,
            app.config.accounts.get(&self.profile),
            app.verify.get(&self.profile),
        )
    }

    /// Sorun var mı (düzenle / tekrar dene düğmeleri öne çıkar)?
    fn failed(&self, app: &App) -> bool {
        matches!(
            self.view(app),
            VerifyView::Inactive(_)
                | VerifyView::EnvMissing(_)
                | VerifyView::Rejected { .. }
                | VerifyView::Network
                | VerifyView::Other(_)
        )
    }

    fn new_change(&self) -> Nav {
        // Yığın ana menüye indirilir, iş düzenleyici onun üstüne açılır: `[M, E1]`
        // (Esc ile düzenleyiciden çıkınca kullanıcı ana menüye döner).
        Nav::HomeThen(Box::new(Target::Editor(EditorStart::New {
            start: StartPoint::Blank,
            prefill: Prefill::default(),
        })))
    }

    fn edit(&self) -> Nav {
        Nav::Replace(Target::AccountForm {
            edit: Some(self.profile.clone()),
            onboarding: self.onboarding,
        })
    }

    /// (bağlantı testi satırları, "Sırada ne var?" satırları).
    fn content_lines(&self, app: &App) -> (Vec<Styled>, Vec<Styled>) {
        let theme = theme_of(app);
        let view = self.view(app);
        let mut out: Vec<(String, Style)> = vec![];
        let st_first = match view {
            VerifyView::Active(_) => theme.ok(),
            VerifyView::Inactive(_) => theme.warn(),
            VerifyView::Pending | VerifyView::Untested => theme.base(),
            _ => theme.danger(),
        };
        for (i, l) in verify_lines_tr(&view).into_iter().enumerate() {
            out.push((l, if i == 0 { st_first } else { theme.base() }));
        }
        let prof = app.config.accounts.get(&self.profile);
        // Yalniz gercekten hesap token'i uc noktasiyla (Account ID) dogrulandiysa soylenir.
        let via_account = app
            .verified_via_account
            .get(&self.profile)
            .copied()
            .unwrap_or(false);
        if matches!(view, VerifyView::Active(_)) && via_account {
            out.push((
                "ℹ Bu token bir hesaba ait (account-owned); Account ID ile doğrulandı.".into(),
                theme.base(),
            ));
        }
        if prof.is_some() {
            out.push((
                format!(
                    "✓ Hesap kaydedildi: {} (ayar dosyası: {})",
                    self.profile,
                    super::accounts::kit::tilde(&app.config_path)
                ),
                theme.ok(),
            ));
        }
        if app.profile.as_deref() == Some(self.profile.as_str()) {
            out.push((
                "✓ Bu hesap seçili hesap olarak ayarlandı.".into(),
                theme.ok(),
            ));
        }
        let out_test = std::mem::take(&mut out);
        if self.failed(app) {
            out.push((
                " • [ Hesabı düzenle (E) ] ile token'ı ya da ortam değişkenini düzeltin.".into(),
                theme.base(),
            ));
            out.push((
                " • Düzelttikten sonra [ Tekrar dene (T) ] ile yeniden deneyin.".into(),
                theme.base(),
            ));
            out.push((
                " • Hesap kayıtlı kalır; sonra \"Cloudflare hesapları\" ekranından da test edebilirsiniz."
                    .into(),
                theme.base(),
            ));
        } else {
            out.push((
                " • \"Alan adlarım\" ile alan adlarınızı ve e-posta sunucularını görün.".into(),
                theme.base(),
            ));
            out.push((
                " • \"Yeni iş: kural yaz\" ile ilk kuralınızı yazın; isterseniz bir başlangıç \
                 noktası (DMARC, SPF, A kaydı…) seçin."
                    .into(),
                theme.base(),
            ));
        }
        (out_test, out)
    }
}

impl Screen for VerifyResult {
    fn id(&self) -> ScreenId {
        ScreenId::VerifyResult
    }
    fn step(&self, _app: &App) -> StepLine {
        let safety = Safety::Custom("Hiçbir şey değişmedi".into());
        if self.onboarding {
            StepLine::new("Hoş geldiniz › Kurulum 3/3: Bağlantı testi", safety)
        } else {
            StepLine::from_menu(format!("Bağlantı testi: {}", self.profile), safety)
                .with_crumb("Hesaplar", Target::Accounts)
        }
    }
    fn info(&self, app: &App) -> [String; 2] {
        let now = if self.failed(app) {
            "→ Şimdi: sorunu düzeltmek için [ Hesabı düzenle ] ya da [ Tekrar dene ]."
        } else if self.onboarding {
            "→ Şimdi: her şey yolundaysa [ Yeni iş: kural yaz ] ile başlayın."
        } else {
            "→ Şimdi: [ Hesaplara dön ] ya da [ Yeni iş: kural yaz ] ile devam edin."
        };
        [
            "cfdns, token'ın çalıştığını Cloudflare'e sordu. Sonuç aşağıda.".into(),
            now.into(),
        ]
    }
    fn warnings(&self, app: &App) -> Vec<String> {
        // Seçili hesap değilse Core şeridi göstermez; bu hesabın etkin olmayan token'ı da şeride.
        match self.view(app) {
            VerifyView::Inactive(_) if app.profile.as_deref() != Some(self.profile.as_str()) => {
                vec![format!(
                    "Token etkin değil ({}): önizleme ve uygulama başarısız olur",
                    self.profile
                )]
            }
            _ => vec![],
        }
    }
    fn buttons(&self, app: &App) -> Vec<ButtonSpec> {
        if self.failed(app) {
            let mut v = vec![
                ButtonSpec::new("edit", "Hesabı düzenle").key('E').primary(),
                ButtonSpec::new("retry", "Tekrar dene").key('T'),
            ];
            if self.onboarding {
                v.push(ButtonSpec::new("home", "Ana menü"));
            } else {
                v.push(ButtonSpec::new("back", "Hesaplara dön"));
            }
            return v;
        }
        if self.onboarding {
            vec![
                ButtonSpec::new("new_change", "Yeni iş: kural yaz").primary(),
                ButtonSpec::new("home", "Ana menü"),
                ButtonSpec::new("add", "Başka hesap ekle").key('N'),
            ]
        } else {
            vec![
                ButtonSpec::new("back", "Hesaplara dön").primary(),
                ButtonSpec::new("new_change", "Yeni iş: kural yaz"),
                ButtonSpec::new("add", "Başka hesap ekle").key('N'),
            ]
        }
    }
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let t = theme_of(app);
        let (test, next) = self.content_lines(app);
        let w = area.width.saturating_sub(4) as usize;
        let wrap = |v: &[(String, Style)]| -> Vec<Line<'static>> {
            v.iter()
                .flat_map(|(l, st)| {
                    wrap_text(l, w)
                        .into_iter()
                        .map(move |x| Line::from(Span::styled(x, *st)))
                })
                .collect()
        };
        let a = wrap(&test);
        let b = wrap(&next);
        let [ta, na] = Layout::vertical([
            Constraint::Length(a.len() as u16 + 2),
            Constraint::Length(b.len() as u16 + 2),
        ])
        .areas(area);
        // Sonuç rozeti: ✓ / ⚠ / ✗ + sözcük (renk tek bilgi taşıyıcı değil).
        let badge = match self.view(app) {
            VerifyView::Active(_) => Span::styled(format!("{} bağlı", t.g.ok), t.ok()),
            VerifyView::Inactive(_) => Span::styled(format!("{} etkin değil", t.g.warn), t.warn()),
            VerifyView::Pending => Span::styled(format!("{} soruluyor", t.g.ellipsis), t.base()),
            VerifyView::Untested => Span::styled("test edilmedi", t.dim()),
            _ => Span::styled(format!("{} sorun var", t.g.err), t.danger()),
        };
        let mut p = panel::Panel::new("Bağlantı testi").right(Line::from(badge));
        if self.onboarding {
            p.title = "Kurulum 3/3 · Bağlantı testi";
        }
        let inner = panel::render(f, ta, &t, hits, 0, &p);
        put_lines(f, inner, &a);
        if na.height >= 3 {
            let inner = panel::render(f, na, &t, hits, 0, &panel::Panel::new("Sırada ne var?"));
            put_lines(f, inner, &b);
        }
    }
    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        match act {
            Action::Press(ButtonId("new_change")) => self.new_change(),
            Action::Press(ButtonId("home")) => Nav::Home,
            // Hesap listesine git: yığında varsa ona dönülür, yoksa ana menünün üstünde açılır.
            Action::Press(ButtonId("back")) => Nav::GoTo(Target::Accounts),
            Action::Back if self.onboarding => Nav::Home,
            // Yığın [Ana menü, Hesap formu] olur: formdan Esc/Geri ana menüye döner.
            Action::Press(ButtonId("add")) if self.onboarding => {
                Nav::HomeThen(Box::new(Target::AccountForm {
                    edit: None,
                    onboarding: false,
                }))
            }
            Action::Press(ButtonId("add")) => Nav::Replace(Target::AccountForm {
                edit: None,
                onboarding: false,
            }),
            Action::Press(ButtonId("edit")) => self.edit(),
            Action::Press(ButtonId("retry")) => {
                app.start_verify(&self.profile);
                Nav::Stay
            }
            Action::FocusEnter { .. } => Nav::Ignored,
            Action::Tick => Nav::Stay,
            _ => Nav::Ignored,
        }
    }
    fn on_bg(&mut self, _msg: &BgMsg, _app: &mut App) -> Nav {
        // Durum `app.verify`'dan okunur; yeniden çizim yeterli.
        Nav::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::VerifyState;
    use crate::tui::testkit::*;
    use crossterm::event::KeyCode;

    fn no_account_tui() -> crate::tui::shell::Tui {
        let mut app = test_app();
        app.config.accounts.clear();
        crate::tui::shell::Tui::new(app, None)
    }

    #[test]
    fn k1_renders_and_goes_to_k2_then_back() {
        let mut t = no_account_tui();
        assert_eq!(t.top_id(), Some(ScreenId::Welcome));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Hoş geldiniz › Kurulum 1/3: Tanışma"), "{s}");
        assert!(s.contains("Bu ekranda hiçbir şey değişmez"));
        assert!(s.contains("3. Önizleme  Ne değişeceği gösterilir."));
        assert!(s.contains("[ Başlayalım ]"));
        assert!(s.contains("[ Zaten token'ım var: hesap ekle ]"));
        assert!(s.contains("[ Çıkış (Q) ]"));
        assert_invariants(&mut t);
        // Enter = Başlayalım → K2 (yığında tek kurulum ekranı)
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.top_id(), Some(ScreenId::TokenGuide));
        assert_eq!(t.stack.len(), 1);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Kurulum 2/3: Token oluşturun"), "{s}");
        assert!(s.contains("\"Edit zone DNS\""));
        assert!(s.contains("Zone · Zone · Read"));
        assert!(s.contains("[ İleri: token'ı girin ]"));
        assert_invariants(&mut t);
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Welcome));
        // Q / Esc → çıkış onayı
        ch(&mut t, 'q');
        assert_eq!(t.modal_id(), Some("quit"));
        key(&mut t, KeyCode::Esc);
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.modal_id(), Some("quit"));
    }

    #[test]
    fn k1_mouse_and_have_token_opens_k3() {
        let mut t = no_account_tui();
        assert!(click_label(&mut t, "[ Zaten token'ım var"));
        assert_eq!(t.top_id(), Some(ScreenId::AccountForm));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Kurulum 3/3: Hesabı tanıtın"), "{s}");
        // K2'den İleri de K3
        let mut t = no_account_tui();
        assert!(click_label(&mut t, "[ Başlayalım ]  ["));
        assert!(click_label(&mut t, "[ İleri: token'ı girin ]"));
        assert_eq!(t.top_id(), Some(ScreenId::AccountForm));
        // K3'te Esc (boş form) → K2
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::TokenGuide));
    }

    /// K4; hesap token'ı ayar dosyasında (ortam değişkeninden bağımsız).
    fn k4(onboarding: bool, st: Option<VerifyState>) -> crate::tui::shell::Tui {
        let mut t = test_tui();
        t.app.config.accounts.insert(
            "ornek".into(),
            crate::config::AccountProfile {
                api_token: Some("gizli-deger".into()),
                ..Default::default()
            },
        );
        if let Some(st) = st {
            t.app.verify.insert("ornek".into(), st);
        }
        push(
            &mut t,
            Target::VerifyResult {
                profile: "ornek".into(),
                onboarding,
            },
        );
        t
    }

    #[test]
    fn k4_success_pending_and_buttons() {
        let mut t = k4(true, Some(VerifyState::Ok("active".into())));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Kurulum 3/3: Bağlantı testi · Hiçbir şey değişmedi"),
            "{s}"
        );
        assert!(s.contains("✓ Token geçerli ve etkin (active)."), "{s}");
        assert!(s.contains("✓ Hesap kaydedildi: ornek"), "{s}");
        assert!(
            s.contains("✓ Bu hesap seçili hesap olarak ayarlandı."),
            "{s}"
        );
        assert!(s.contains("[ Yeni iş: kural yaz ]"));
        assert!(s.contains("[ Ana menü ]"));
        assert!(s.contains("[ Başka hesap ekle (N) ]"));
        assert_invariants(&mut t);
        // Bekleniyor: düğmeler etkin, ilk satır "soruluyor"
        let mut t = k4(true, Some(VerifyState::Pending));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("… Cloudflare'e soruluyor…"), "{s}");
        assert!(s.contains("[ Yeni iş: kural yaz ]"));
        assert_invariants(&mut t);
        // Kurulum dışı: birincil "Hesaplara dön"
        let mut t = k4(false, Some(VerifyState::Ok("active".into())));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("[ Hesaplara dön ]"), "{s}");
        assert!(
            s.contains("Ana menü › Hesaplar › Bağlantı testi: ornek"),
            "{s}"
        );
        assert_invariants(&mut t);
        // [ Hesaplara dön ] hesap listesini açar (çıkış sorulmaz); oradan Esc ana menüye.
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.top_id(), Some(ScreenId::Accounts));
        assert!(t.modal.is_none());
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        assert!(t.modal.is_none());
    }

    #[test]
    fn account_owned_note_only_when_account_endpoint_used() {
        let mut t = k4(false, Some(VerifyState::Ok("active".into())));
        if let Some(p) = t.app.config.accounts.get_mut("ornek") {
            p.account_id = Some("acc-ornek".into());
        }
        let s = text(&render(&mut t, 80, 24));
        assert!(
            !s.contains("account-owned"),
            "kullanıcı token'ı ile doğrulandı\n{s}"
        );
        t.app.verified_via_account.insert("ornek".into(), true);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Account ID ile doğrulandı"), "{s}");
    }

    #[test]
    fn after_setup_back_paths_never_ask_quit() {
        // Kurulum bitti → [ Başka hesap ekle ] → kaydedildi → K4 (kurulum dışı)
        let mut t = k4(true, Some(VerifyState::Ok("active".into())));
        assert!(click_label(&mut t, "[ Başka hesap ekle (N) ]"));
        assert_eq!(
            t.stack.iter().map(|s| s.id()).collect::<Vec<_>>(),
            vec![ScreenId::Menu, ScreenId::AccountForm]
        );
        t.apply_nav(
            Nav::Replace(Target::VerifyResult {
                profile: "ornek".into(),
                onboarding: false,
            }),
            true,
        );
        // Esc: ana menü (çıkış sorusu değil)
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        assert!(t.modal.is_none());
        // Kökte tek başına kalan menü dışı ekran: Esc ana menüye
        let mut t = k4(false, Some(VerifyState::Ok("active".into())));
        t.stack.drain(..t.stack.len() - 1);
        render(&mut t, 80, 24);
        t.press_button(crate::tui::hit::ButtonId("back"));
        assert_eq!(
            t.stack.iter().map(|s| s.id()).collect::<Vec<_>>(),
            vec![ScreenId::Menu, ScreenId::Accounts]
        );
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        assert!(t.modal.is_none());
    }

    #[test]
    fn k4_error_variants_render() {
        let cases = [
            (
                VerifyState::Failed("Cloudflare API hatasi (HTTP 401): Invalid API Token".into()),
                "✗ Cloudflare token'ı reddetti.",
            ),
            (
                VerifyState::Ok("disabled".into()),
                "⚠ Token tanınıyor ama etkin değil ('disabled').",
            ),
            (
                VerifyState::Failed(
                    "'ornek' profili için Cloudflare kimlik bilgisi bulunamadı".into(),
                ),
                "✗ CF_API_TOKEN_ORNEK tanımlı değil.",
            ),
            (
                VerifyState::Failed("HTTP hatasi: error sending request".into()),
                "✗ Cloudflare'e ulaşılamadı.",
            ),
            (
                VerifyState::Failed("Cloudflare API hatasi (HTTP 403): yetki".into()),
                "Account ID girin",
            ),
        ];
        for (st, want) in cases {
            let mut t = k4(true, Some(st.clone()));
            let s = text(&render(&mut t, 80, 24));
            assert!(s.contains(want), "{st:?}\n{s}");
            assert!(s.contains("[ Hesabı düzenle (E) ]"), "{s}");
            assert!(s.contains("[ Tekrar dene (T) ]"), "{s}");
            assert!(!s.contains("gizli-deger"));
            assert_invariants(&mut t);
        }
        // Ortam değişkeni tanımsız hesap: değişken adı yazılır
        let mut t = test_tui();
        t.app.verify.insert(
            "ornek".into(),
            VerifyState::Failed("kimlik bilgisi bulunamadı".into()),
        );
        push(
            &mut t,
            Target::VerifyResult {
                profile: "ornek".into(),
                onboarding: false,
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("✗ CF_TOKEN_ORNEK tanımlı değil."), "{s}");
        assert!(
            s.contains(&crate::config::env_set_cmd("CF_TOKEN_ORNEK", "<token>")),
            "{s}"
        );
        assert_invariants(&mut t);
        // Hesabı düzenle → K3 düzenle kipi
        let mut t = k4(
            true,
            Some(VerifyState::Failed(
                "Cloudflare API hatasi (HTTP 401): x".into(),
            )),
        );
        ch(&mut t, 'e');
        assert_eq!(t.top_id(), Some(ScreenId::AccountForm));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Hesabı düzenle: ornek") || s.contains("Kurulum 3/3"),
            "{s}"
        );
    }

    #[test]
    fn k4_new_change_opens_editor_and_home() {
        // Kurulum: yığında yalnız K4 → yığın ana menüye iner, E1 onun üstüne açılır
        let mut app = test_app();
        app.profile = Some("ornek".into());
        app.verify
            .insert("ornek".into(), VerifyState::Ok("active".into()));
        let mut t = crate::tui::shell::Tui::new(app, None);
        t.apply_nav(
            Nav::Replace(Target::VerifyResult {
                profile: "ornek".into(),
                onboarding: true,
            }),
            true,
        );
        assert_eq!(t.stack.len(), 1);
        key(&mut t, KeyCode::Enter);
        assert!(t.top_id() == Some(ScreenId::Editor));
        assert_eq!(t.stack.len(), 2);
        assert_eq!(t.stack[0].id(), ScreenId::Menu);
        // Kurulum dışında da: [.., H1, K4] → [M, S1]
        let mut t = k4(false, Some(VerifyState::Ok("active".into())));
        t.app.profile = Some("ornek".into());
        t.press_button(ButtonId("new_change"));
        assert!(t.top_id() == Some(ScreenId::Editor));
        assert_eq!(t.stack[0].id(), ScreenId::Menu);
        assert_eq!(t.stack.len(), 2);
        // Ana menü
        let mut t = k4(true, Some(VerifyState::Ok("active".into())));
        assert!(click_label(&mut t, "[ Ana menü ]"));
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        assert_eq!(t.stack.len(), 1);
        // Başka hesap ekle → K3 (ekleme)
        let mut t = k4(true, Some(VerifyState::Ok("active".into())));
        ch(&mut t, 'n');
        assert_eq!(t.top_id(), Some(ScreenId::AccountForm));
    }

    /// v2 görünümü: K1/K2/K4 panelleri, adım göstergesi (LineGauge), K2 kaydırma; 80x24 ve 120x40.
    #[test]
    fn setup_screens_v2_snapshots() {
        let mut t = no_account_tui();
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(s.contains("╭ Kurulum 1/3 · Tanışma"), "{s}");
        assert!(s.contains("1 / 3 ━"), "adım göstergesi\n{s}");
        assert!(s.contains("2. Kural     EĞER … İSE … kurallarını"), "{s}");
        assert!(!s.contains("Sihirbaz"), "{s}");
        let big = text(&render(&mut t, 120, 40));
        assert!(big.contains("Kurulum 1/3 · Tanışma"), "{big}");
        // K2: 80x24'te gövde taşar → kaydırma çubuğu + konum; tekerlek kaydırır
        key(&mut t, KeyCode::Enter);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(s.contains("╭ Kurulum 2/3 · Token"), "{s}");
        assert!(s.contains("2 / 3 ━"), "{s}");
        assert!(s.contains("▲") && s.contains("▼"), "kaydırma çubuğu\n{s}");
        assert!(s.contains(" / 16 "), "konum metni\n{s}");
        assert!(!s.contains("Gelişmiş seçenekler › Account ID"), "{s}");
        key(&mut t, KeyCode::PageDown);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Gelişmiş seçenekler › Account ID"), "{s}");
        assert_invariants(&mut t);
        let big = text(&render(&mut t, 120, 40));
        assert!(big.contains("1. https://dash.cloudflare.com"), "{big}");
        assert!(!big.contains("▲"), "büyük ekranda taşma yok\n{big}");
        // K4: iki panel
        let mut t = k4(true, Some(VerifyState::Ok("active".into())));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("╭ Kurulum 3/3 · Bağlantı testi"), "{s}");
        assert!(s.contains("✓ bağlı"), "{s}");
        assert!(s.contains("╭ Sırada ne var?"), "{s}");
        assert!(
            s.contains("\"Yeni iş: kural yaz\" ile ilk kuralınızı yazın"),
            "{s}"
        );
        let big = text(&render(&mut t, 120, 40));
        assert!(big.contains("Sırada ne var?"), "{big}");
        let mut t = k4(false, Some(VerifyState::Ok("disabled".into())));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("╭ Bağlantı testi") && s.contains("⚠ etkin değil"),
            "{s}"
        );
    }
}
