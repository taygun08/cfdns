//! Ekran ve pencere arayuzleri.
//!
//! Her ekran ayni iskeleti kullanir (shell cizer): 1 ust cubuk, 2 adim satiri ([`StepLine`]),
//! 3-4 aciklama (`info`), 5 uyari seridi (YALNIZ uyari varken; yoksa satir icerige verilir),
//! icerik (`render`), h-2 mesaj satiri (+ sagda `context`), h-1 dugme cubugu (`buttons`),
//! h tus ipucu (`key_hint`). 80x24'te icerik uyari yokken 17, varken 16 satirdir.

use ratatui::layout::Rect;
use ratatui::Frame;

use super::action::{Action, ModalResult, Nav, Target};
use super::app::{App, BgMsg};
use super::hit::{ButtonId, HitMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScreenId {
    Small,
    Menu,
    Welcome,
    TokenGuide,
    AccountForm,
    VerifyResult,
    Accounts,
    AccountPicker,
    CfAccounts,
    Zones,
    Records,
    Jobs,
    /// E1 — kural düzenleyici.
    Editor,
    Scan,
    Preview,
    Detail,
    ConfirmApply,
    Applying,
    Result,
    History,
    RunDetail,
    Help,
}

impl ScreenId {
    /// Tum ekran kimlikleri (yardim sayfasi testleri vb.).
    pub const ALL: [ScreenId; 22] = [
        ScreenId::Small,
        ScreenId::Menu,
        ScreenId::Welcome,
        ScreenId::TokenGuide,
        ScreenId::AccountForm,
        ScreenId::VerifyResult,
        ScreenId::Accounts,
        ScreenId::AccountPicker,
        ScreenId::CfAccounts,
        ScreenId::Zones,
        ScreenId::Records,
        ScreenId::Jobs,
        ScreenId::Editor,
        ScreenId::Scan,
        ScreenId::Preview,
        ScreenId::Detail,
        ScreenId::ConfirmApply,
        ScreenId::Applying,
        ScreenId::Result,
        ScreenId::History,
        ScreenId::RunDetail,
        ScreenId::Help,
    ];

    /// Yigindaki "ayni ekran" karsilastirmasi.
    pub fn same_screen(self, other: ScreenId) -> bool {
        self == other
    }
}

/// Adim satirindaki guvenlik cumlesi (ZORUNLU).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Safety {
    /// "Bu ekranda hiçbir şey değişmez"
    NoChange,
    /// "Hiçbir şey değişmez" (dar adim satirlari)
    NoChangeShort,
    /// Ozel metin (ornek: "Yalnızca ayar dosyası yazılır", "İşlem bitti").
    Custom(String),
    /// Ters renkli " DEĞİŞİKLİK MODU " + "Bu adım Cloudflare'de kayıtları DEĞİŞTİRİR"
    Changes,
}

impl Safety {
    pub fn text(&self) -> String {
        match self {
            Safety::NoChange => "Bu ekranda hiçbir şey değişmez".into(),
            Safety::NoChangeShort => "Hiçbir şey değişmez".into(),
            Safety::Custom(s) => s.clone(),
            Safety::Changes => "Bu adım Cloudflare'de kayıtları DEĞİŞTİRİR".into(),
        }
    }
}

/// Satir 2: `<kirintilar ›> <konum> · <guvenlik>`.
#[derive(Debug, Clone)]
pub struct StepLine {
    /// Konum: akis ekranlarinda `Adım n/4: Ad`, digerlerinde son kirinti parcasi.
    pub location: String,
    pub safety: Safety,
    /// true: satir basinda `↺ GERİ ALMA · ` oneki.
    pub rollback: bool,
    /// Konumdan once tiklanabilir kirintilar: (metin, hedef). Ornek: [("Ana menü", Menu)].
    pub crumbs: Vec<(String, Target)>,
    /// Akis adimi (1–4): shell sigarsa gorsel adim gostergesini cizer
    /// (`Adım 2/4  ✓ Hazırla ─ ● Önizle ─ ○ Onay ─ ○ Sonuç`), sigmazsa `location`'i (kisa bicim).
    pub flow: Option<u8>,
}

/// Akis adimlarinin adlari (adim gostergesi).
pub const FLOW_STEPS: [&str; 4] = ["Hazırla", "Önizle", "Onay", "Sonuç"];

impl StepLine {
    pub fn new(location: impl Into<String>, safety: Safety) -> Self {
        StepLine {
            location: location.into(),
            safety,
            rollback: false,
            crumbs: vec![],
            flow: None,
        }
    }

    /// Akis ekrani (1 Hazırla, 2 Önizle, 3 Onay, 4 Sonuç). Kisa bicim: `Adım n/4: <Ad>`.
    pub fn flow(step: u8, safety: Safety) -> Self {
        let step = step.clamp(1, 4);
        StepLine {
            flow: Some(step),
            ..StepLine::new(
                format!("Adım {step}/4: {}", FLOW_STEPS[step as usize - 1]),
                safety,
            )
        }
    }

    /// Alt konum: `Adım 2/4: Önizle › Ayrıntı`. Gorsel gosterge yerine her zaman kisa bicim.
    #[allow(clippy::should_implement_trait)]
    pub fn sub(mut self, s: &str) -> Self {
        self.location = format!("{} › {s}", self.location);
        self.flow = None;
        self
    }

    /// "Ana menü › <konum>" kirintisi ile.
    pub fn from_menu(location: impl Into<String>, safety: Safety) -> Self {
        StepLine {
            crumbs: vec![("Ana menü".into(), Target::Menu)],
            ..StepLine::new(location, safety)
        }
    }

    pub fn with_crumb(mut self, text: impl Into<String>, t: Target) -> Self {
        self.crumbs.push((text.into(), t));
        self
    }

    pub fn rollback(mut self, on: bool) -> Self {
        self.rollback = on;
        self
    }
}

/// Dugme cubugundaki bir dugme. Etiket ekranda `[ <label> (<key>) ]` olarak yazilir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ButtonSpec {
    pub id: ButtonId,
    /// Kisayol harfi haric etiket (ornek: "Önizle"). Kisayol `key` ile eklenir.
    pub label: String,
    /// Harf kisayolu (buyuk harf, `+ - /`); yalniz gorunur ve etkin dugmede calisir.
    pub key: Option<char>,
    pub enabled: bool,
    /// Devre disi dugmeye basilinca mesaj satirina `⚠ <neden>`.
    pub disabled_reason: String,
    /// Birincil dugme (solda, varsayilan odak; Enter'in varsayilani).
    pub primary: bool,
    /// Tehlikeli (Sil, Uygula): kirmizi.
    pub danger: bool,
}

impl ButtonSpec {
    pub fn new(id: &'static str, label: impl Into<String>) -> Self {
        ButtonSpec {
            id: ButtonId(id),
            label: label.into(),
            key: None,
            enabled: true,
            disabled_reason: String::new(),
            primary: false,
            danger: false,
        }
    }
    pub fn key(mut self, c: char) -> Self {
        self.key = Some(c.to_ascii_uppercase());
        self
    }
    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    /// `ok == false` ise devre disi + neden.
    pub fn enabled_if(mut self, ok: bool, reason: impl Into<String>) -> Self {
        self.enabled = ok;
        if !ok {
            self.disabled_reason = reason.into();
        }
        self
    }
    /// Ekrandaki metin (kisayol dahil, koseli parantezsiz): `Önizle (P)`.
    pub fn text(&self) -> String {
        match self.key {
            Some(k) => format!("{} ({k})", self.label),
            None => self.label.clone(),
        }
    }
}

/// Tam ekran (yigina itilen) ekran.
pub trait Screen {
    fn id(&self) -> ScreenId;
    /// Satir 2.
    fn step(&self, app: &App) -> StepLine;
    /// Satir 3-4: [ "bu ekran ne ise yarar", "→ Şimdi: ..." ]. Shell 1. satirin basina `ℹ ` ekler.
    fn info(&self, app: &App) -> [String; 2];
    /// Ekrana ozgu serit uyarilari (Core globalleri: TEST SUNUCUSU, token, hesap uyusmazligi).
    fn warnings(&self, _app: &App) -> Vec<String> {
        vec![]
    }
    /// Satir 23 (sira = gorunum sirasi). Ekranin TUM eylemleri burada ya da icerikte gorunur.
    fn buttons(&self, app: &App) -> Vec<ButtonSpec>;
    /// Kenar/satir ici dugmeler (panel alt kenari vb.). Harf kisayollari `buttons()` ile
    /// birlikte bu listeden de cozulur (gorunur + etkin olmali); devre disi olanin nedeni mesaj
    /// satirina yazilir. Cizim ekranin isidir (`widgets::panel`), shell yalniz kisayolu cozer.
    fn inline_buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        vec![]
    }
    /// Mesaj satirinin sagindaki soluk baglam (ornek: `Kural 2/3 · E1`).
    fn context(&self, _app: &App) -> Option<String> {
        None
    }
    /// Satir 22 bostayken gorunen ipucu.
    fn idle_message(&self, _app: &App) -> Option<String> {
        None
    }
    /// Satir 24 (None = varsayilan tus ipucu).
    fn key_hint(&self, _app: &App) -> Option<String> {
        None
    }
    /// Metin alani odakta mi? (harf kisayollari kapanir, `?` metne gider.)
    fn focus_in_text(&self) -> bool {
        false
    }
    /// Metin alani DISINDA bir form ogesi (secenek/kutu) odaktayken yazilabilir karakterleri
    /// ekran kendisi mi alir? true ise shell harf kisayolu cozmez, `Action::Input` gonderir
    /// (ekran odagi ilgili metin alanina tasiyip karakteri yazar).
    fn captures_typing(&self) -> bool {
        false
    }
    /// Satir 6..h-3 icerik. Tiklanabilir her parca `hits`'e (katman 0) kaydedilir.
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap);
    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav;
    /// Ekran yiginin tepesine her geldiginde (push/replace sonrasi ve ustundeki ekran kapaninca).
    /// Liste yenileme, tembel ilk yukleme ve "arkadayken biten is" kontrolu icin (ornek: U1,
    /// Y1 kapaninca uygulama bitmisse `Nav::Replace(Target::Result)`).
    fn on_show(&mut self, _app: &mut App) -> Nav {
        Nav::Stay
    }
    /// `app.on_bg`'den sonra, yalnizca guncel (`gen` gecerli) mesajlar icin.
    fn on_bg(&mut self, _msg: &BgMsg, _app: &mut App) -> Nav {
        Nav::Stay
    }
    /// Kaydedilmemis taslak varsa is adi (W-KAYIT).
    fn unsaved(&self, _app: &App) -> Option<String> {
        None
    }
    /// W-KAYIT `[ Kaydet ve … ]` oncesi: taslagi `app.job`'a yazar (E1). Core ardindan
    /// `app.job`'u kaydeder (yol yoksa W-DOSYA).
    fn commit_draft(&mut self, _app: &mut App) {}
    /// Taslakta hata var mı (W-KAYIT geçersiz taslağı işin kendi dosyasına yazmaz)?
    fn draft_errors(&self, _app: &App) -> usize {
        0
    }
    /// Doluysa Back/Pop/Home uygulanmaz; metin mesaj satirina (U1: "Uygulama sürüyor — …").
    fn blocks_back(&self, _app: &App) -> Option<String> {
        None
    }
}

/// Pencere (katman 2). Odak pencerede kalir; Esc = guvenli dugme; pencere disi tik yok sayilir.
pub trait Modal {
    /// Pencere kimligi (`Action::ModalAnswer::modal`).
    fn id(&self) -> &'static str;
    /// `area` tum ekran; pencere kendini ortalar (`widgets::modal_frame`).
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap);
    fn on_action(&mut self, act: &Action, app: &mut App) -> ModalResult;
    fn focus_in_text(&self) -> bool {
        false
    }
}
