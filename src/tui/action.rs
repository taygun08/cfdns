//! Eylemler, gezinme sonuclari ve hedef ekranlar.
//!
//! Akis: terminal olayi -> (shell) [`Action`] -> ekran `on_action` -> [`Nav`] -> (shell) yigin.
//! Tuslarin anlami her ekranda aynidir ([`keymap`]); harf kisayollari shell'de gorunur
//! dugmelerden (`ButtonSpec::key`) cozulur — gizli kisayol yoktur.

use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::hit::{ButtonId, HitTarget, ScrollId};
use super::screen::ScreenId;
use crate::job::Condition;

#[derive(Debug, Clone)]
pub enum Action {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    /// Enter: odaktakini etkinlestir. Ekran `Nav::Ignored` donerse shell birincil dugmeye basar.
    Activate,
    /// Esc. Ekran `Nav::Ignored` donerse shell `Pop` uygular.
    Back,
    /// Space: isaretle.
    Toggle,
    /// Tab. Ekran `Nav::Ignored` donerse (son alan) odak dugme cubuguna gecer.
    FocusNext,
    /// Shift+Tab. Ekran `Nav::Ignored` donerse (ilk alan) odak dugme cubugunun sonuna gecer.
    FocusPrev,
    /// Odak dugme cubugundan icerige donuyor (`from_end`: Shift+Tab ile, son alana).
    /// Ekranin odaklanacak icerigi yoksa `Nav::Ignored` doner (odak cubukta kalir).
    FocusEnter {
        from_end: bool,
    },
    /// Metin alani odaktayken ham tus (Char, Backspace, Delete, Ctrl+U, ←→ Home/End).
    /// Metin alani disinda: dugmesi olmayan karakter tuslari da buraya gelir (ornek: menude 1-6);
    /// ekranlar harfleri gizli kisayol olarak KULLANMAMALIDIR.
    Input(KeyEvent),
    /// Bracketed paste (satir sonlari asla "gonder" sayilmaz).
    Paste(String),
    /// Dugme: tik (Up), kisayol, odakta Enter, birincil dugme; satir ici dugmeler de.
    Press(ButtonId),
    /// Row/Check/Tab/Field/Option/Toggle tiklamasi (Down). `repeat`: ayni hedefe arka arkaya
    /// ikinci tik (arada baska olay yok) = ac/etkinlestir.
    Click {
        target: HitTarget,
        repeat: bool,
    },
    /// Tekerlek: imlecin altindaki bolge (yoksa None = odaktaki liste), +asagi/-yukari.
    Scroll {
        target: Option<ScrollId>,
        lines: i16,
    },
    /// Pencere sonucu ustteki ekrana: `modal` = `Modal::id()`.
    ModalAnswer {
        modal: &'static str,
        button: ButtonId,
    },
    Tick,
    /// Alt+↑ / Alt+↓: odaktaki satırı (koşul/eylem) ya da kuralı taşı (E1).
    Move {
        up: bool,
    },
    /// Ctrl+Z: taslakta geri (DNS geri alma DEĞİL).
    Undo,
    /// Ctrl+Y: taslakta ileri.
    Redo,
    /// F2–F12 (F1 yardım shell'de). E1: F5 = Cümle ⇄ Canlı.
    FKey(u8),
}

/// Ekranin istedigi gezinme.
#[derive(Debug, Clone)]
pub enum Nav {
    Stay,
    /// Ekran eylemi islemedi: shell varsayilani uygular (Back->Pop, Activate->birincil dugme,
    /// FocusNext->dugme cubugu, FocusEnter->cubukta kal).
    Ignored,
    Push(Target),
    Replace(Target),
    Pop,
    PopTo(ScreenId),
    /// Hedef ekran yiginda varsa ona don (`PopTo`), yoksa tepedeki ekranin yerine ac
    /// (yigin kokunde ana menu korunur). Ornek: K4 `[ Hesaplara dön ]`, kirintilar.
    GoTo(Target),
    /// Yigini ana menuye kadar bosalt (kaydedilmemis is varsa once W-KAYIT).
    Home,
    /// `Home`, ardindan hedefi ac (ornek: K4 "Yeni değişiklik hazırla" → yigin `[M, S1]`).
    /// W-KAYIT acilirsa (kaydedilmemis is) hedef, kullanicinin cevabindan sonra acilir.
    HomeThen(Box<Target>),
    Modal(ModalKind),
    /// Cikis akisi (uygulama suruyorsa W-UYGCIKIS, kaydedilmemis is varsa W-KAYIT, aksi W-CIKIS).
    Quit,
}

#[derive(Debug, Clone)]
pub enum ModalResult {
    Stay,
    Close,
    /// Pencereyi kapat; ustteki ekrana `Action::ModalAnswer{modal: id, button}` gonder.
    Answer(ButtonId),
    /// Pencereyi kapat ve gezin (kaydedilmemis-is kontrolu YAPILMADAN; pencere zaten sordu).
    CloseThen(Nav),
}

#[derive(Debug, Clone)]
pub enum Target {
    Menu,
    Welcome,
    TokenGuide,
    AccountForm {
        edit: Option<String>,
        onboarding: bool,
    },
    VerifyResult {
        profile: String,
        onboarding: bool,
    },
    Accounts,
    AccountPicker {
        then: Box<Target>,
    },
    CfAccounts {
        pick_for_job: bool,
    },
    Zones,
    Records {
        prefill: RecordsPrefill,
    },
    Jobs {
        select: Option<PathBuf>,
    },
    /// E1 — kural düzenleyici.
    Editor(EditorStart),
    Scan(ScanPurpose),
    Preview,
    Detail {
        item: usize,
    },
    ConfirmApply,
    Applying,
    Result,
    History {
        select_run: Option<String>,
        log_tab: bool,
    },
    RunDetail {
        run_id: String,
    },
    Help {
        for_screen: ScreenId,
    },
}

impl Target {
    /// Hedefin acacagi ekranin kimligi (kirinti -> `PopTo`, testler).
    pub fn screen_id(&self) -> ScreenId {
        match self {
            Target::Menu => ScreenId::Menu,
            Target::Welcome => ScreenId::Welcome,
            Target::TokenGuide => ScreenId::TokenGuide,
            Target::AccountForm { .. } => ScreenId::AccountForm,
            Target::VerifyResult { .. } => ScreenId::VerifyResult,
            Target::Accounts => ScreenId::Accounts,
            Target::AccountPicker { .. } => ScreenId::AccountPicker,
            Target::CfAccounts { .. } => ScreenId::CfAccounts,
            Target::Zones => ScreenId::Zones,
            Target::Records { .. } => ScreenId::Records,
            Target::Jobs { .. } => ScreenId::Jobs,
            Target::Editor(_) => ScreenId::Editor,
            Target::Scan(_) => ScreenId::Scan,
            Target::Preview => ScreenId::Preview,
            Target::Detail { .. } => ScreenId::Detail,
            Target::ConfirmApply => ScreenId::ConfirmApply,
            Target::Applying => ScreenId::Applying,
            Target::Result => ScreenId::Result,
            Target::History { .. } => ScreenId::History,
            Target::RunDetail { .. } => ScreenId::RunDetail,
            Target::Help { .. } => ScreenId::Help,
        }
    }

    /// Secili Cloudflare hesabi gerektiren hedef mi? (Yoksa shell `AccountPicker` ile sarar.)
    pub fn needs_account(&self) -> bool {
        matches!(
            self,
            Target::Editor(_)
                | Target::Scan(ScanPurpose::Plan)
                | Target::Zones
                | Target::Records { .. }
                | Target::CfAccounts { .. }
        )
    }
}

/// E1'in açılış biçimi.
#[derive(Debug, Clone)]
pub enum EditorStart {
    /// Yeni iş: başlangıç noktası (`Blank` + ön dolu yoksa başlangıç noktası listesi açılır).
    New { start: StartPoint, prefill: Prefill },
    /// `app.job`'u düzenle; `focus` (P1 `[ İşi düzenle ]`): ilgili kural ve eylem.
    EditLoaded { focus: Option<EditorFocus> },
    /// `app.job`'un kopyasını düzenle (`<ad>-kopya`, dosyasız).
    CopyLoaded,
}

/// P1 → E1 odağı (0 tabanlı kural ve eylem sırası).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorFocus {
    pub rule: usize,
    pub action: Option<usize>,
}

/// Başlangıç noktası (§3.7). Hiçbir alanı kilitlemez; yalnızca bir kural ekler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartPoint {
    Blank,
    ARecord,
    Cross,
    ForEach,
    Dmarc,
    Spf,
    Mx,
    Delete,
    Report,
}

#[derive(Debug, Clone, Default)]
pub struct Prefill {
    /// D1 `[ DMARC işi başlat ]`: secili alan adinin ilk MX degeri.
    pub dmarc_mx: Option<String>,
    /// D2 `[ Bundan kural yap ]` / `[ Bunlarla iş başlat ]`: ilk koşul.
    pub condition: Option<Condition>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordsPrefill {
    /// "Alan adları" alani (D1 `[ Kayıtlarını ara ]`).
    pub zones: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanPurpose {
    Plan,
    Rollback,
}

/// Genel evet/hayir sorusu (W-SOR). Cevap ustteki ekrana `ModalAnswer{modal: id, ..}` gider.
#[derive(Debug, Clone)]
pub struct AskSpec {
    /// Pencere kimligi (ekran cevabi bununla ayirt eder).
    pub id: &'static str,
    pub title: String,
    pub lines: Vec<String>,
    /// Guvenli dugme (varsayilan odak, Esc): (kimlik, etiket).
    pub safe: (ButtonId, String),
    /// Tehlikeli dugme (kirmizi): (kimlik, etiket).
    pub danger: (ButtonId, String),
}

/// W-DOSYA kipi.
#[derive(Debug, Clone)]
pub enum FilePurpose {
    /// `app.job`'u TOML olarak kaydet (var olan baska dosyanin uzerine yazilmaz).
    SaveJob,
    /// `app.plan`'i JSON olarak disa aktar (yeni dosya).
    ExportPlan,
    /// Verilen JSON'u yeni dosyaya yaz (D2 arama sonuclari).
    ExportJson(serde_json::Value),
    /// Ornek (yorumlu) is dosyasi yaz (var olan dosya icin "üzerine yazılsın mı?").
    ExampleJob,
    /// Var olan is dosyasini ac (`app.load_job`).
    OpenJob,
}

#[derive(Debug, Clone)]
pub struct FileSpec {
    pub purpose: FilePurpose,
    /// Onerilen yol.
    pub suggested: String,
    /// Basarili kayittan sonra (pencere kapaninca) yapilacak gezinme.
    pub then: Option<Box<Nav>>,
}

/// W-HATA: her zaman "bir şey değişti mi?" sorusunu yanitlar.
#[derive(Debug, Clone)]
pub struct ErrorSpec {
    pub title: String,
    /// Sade dille ne oldu (1-2 satir).
    pub message: String,
    /// "Ne yapabilirsiniz: ..." cumlesi.
    pub what_now: String,
    /// true: "Hiçbir şey değişmedi." yazilir.
    pub nothing_changed: bool,
    /// Teknik ayrinti (gosterilmeden once `mask_secrets`).
    pub detail: Option<String>,
    /// `[ Tekrar dene ]` dugmesi: basilinca ustteki ekrana `ModalAnswer{modal:"error", button:"retry"}`.
    pub retry: bool,
    /// `[ Kapat ]` sonrasi gezinme (None = yalniz kapat).
    pub close_then: Option<Box<Nav>>,
}

/// Kaydirilabilir liste penceresi (W-ALANLISTE, uyari listesi, teknik JSON...).
#[derive(Debug, Clone)]
pub struct ListSpec {
    pub title: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum ModalKind {
    Ask(AskSpec),
    Unsaved {
        job: String,
        then: Box<Nav>,
    },
    Quit,
    ApplyQuit,
    File(FileSpec),
    Error(ErrorSpec),
    List(ListSpec),
    /// W-UYUSMAZ (B kurar).
    Mismatch {
        job_account: String,
        selected: String,
        then: Box<Nav>,
    },
    /// W-DURDUR (C kurar).
    StopApply,
    /// G3 (D kurar).
    RollbackStart {
        run_id: String,
    },
}

/// Kisayol cozumlemesinden ONCE uygulanan sabit tus sozlesmesi (§5.3).
/// `in_text`: metin alani odakta mi (harfler, ←→ Home/End, Backspace metne gider).
/// `None`: tus shell tarafindan ozel islenir (F1, ?, Ctrl+C, Ctrl+S, harf kisayollari) ya da yok sayilir.
pub fn keymap(k: &KeyEvent, in_text: bool) -> Option<Action> {
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let alt = k.modifiers.contains(KeyModifiers::ALT);
    Some(match k.code {
        KeyCode::Up if alt => Action::Move { up: true },
        KeyCode::Down if alt => Action::Move { up: false },
        KeyCode::Char('z') | KeyCode::Char('Z') if ctrl => Action::Undo,
        KeyCode::Char('y') | KeyCode::Char('Y') if ctrl => Action::Redo,
        KeyCode::F(n) if (2..=12).contains(&n) => Action::FKey(n),
        KeyCode::Up => Action::Up,
        KeyCode::Down => Action::Down,
        KeyCode::Left if !in_text => Action::Left,
        KeyCode::Right if !in_text => Action::Right,
        KeyCode::PageUp => Action::PageUp,
        KeyCode::PageDown => Action::PageDown,
        KeyCode::Home if !in_text => Action::Home,
        KeyCode::End if !in_text => Action::End,
        KeyCode::Enter => Action::Activate,
        KeyCode::Esc => Action::Back,
        KeyCode::Tab => Action::FocusNext,
        KeyCode::BackTab => Action::FocusPrev,
        KeyCode::Char(' ') if !in_text && !ctrl && !alt => Action::Toggle,
        KeyCode::Left
        | KeyCode::Right
        | KeyCode::Home
        | KeyCode::End
        | KeyCode::Backspace
        | KeyCode::Delete => Action::Input(*k),
        KeyCode::Char('u') if ctrl && in_text => Action::Input(*k),
        KeyCode::Char(_) if in_text && !ctrl && !alt => Action::Input(*k),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEventKind;

    fn k(c: KeyCode) -> KeyEvent {
        KeyEvent::new_with_kind(c, KeyModifiers::NONE, KeyEventKind::Press)
    }

    #[test]
    fn keymap_contract() {
        assert!(matches!(
            keymap(&k(KeyCode::Enter), false),
            Some(Action::Activate)
        ));
        assert!(matches!(keymap(&k(KeyCode::Esc), true), Some(Action::Back)));
        assert!(matches!(
            keymap(&k(KeyCode::Char(' ')), false),
            Some(Action::Toggle)
        ));
        assert!(matches!(
            keymap(&k(KeyCode::Char(' ')), true),
            Some(Action::Input(_))
        ));
        assert!(matches!(
            keymap(&k(KeyCode::Left), true),
            Some(Action::Input(_))
        ));
        assert!(matches!(
            keymap(&k(KeyCode::Left), false),
            Some(Action::Left)
        ));
        // Harfler metin alani disinda shell'de (kisayol) cozulur
        assert!(keymap(&k(KeyCode::Char('p')), false).is_none());
        assert!(matches!(
            keymap(&k(KeyCode::Char('p')), true),
            Some(Action::Input(_))
        ));
        let ctl = |c| {
            KeyEvent::new_with_kind(KeyCode::Char(c), KeyModifiers::CONTROL, KeyEventKind::Press)
        };
        assert!(matches!(keymap(&ctl('z'), true), Some(Action::Undo)));
        assert!(matches!(keymap(&ctl('y'), false), Some(Action::Redo)));
        let alt_up = KeyEvent::new_with_kind(KeyCode::Up, KeyModifiers::ALT, KeyEventKind::Press);
        assert!(matches!(
            keymap(&alt_up, false),
            Some(Action::Move { up: true })
        ));
        assert!(matches!(
            keymap(&k(KeyCode::F(5)), false),
            Some(Action::FKey(5))
        ));
        assert!(
            keymap(&k(KeyCode::F(1)), false).is_none(),
            "F1 shell'de (yardım)"
        );
        assert!(Target::Editor(EditorStart::CopyLoaded).needs_account());
        assert_eq!(
            Target::Editor(EditorStart::EditLoaded { focus: None }).screen_id(),
            ScreenId::Editor
        );
        assert!(Target::Zones.needs_account());
        assert!(!Target::Menu.needs_account());
        assert_eq!(
            Target::History {
                select_run: None,
                log_tab: false
            }
            .screen_id(),
            ScreenId::History
        );
    }
}
