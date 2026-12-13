//! ratatui arayuzu. Giris noktasi: [`run`]. Tasarim: `docs/TUI-TASARIM.md` (v1) ve
//! `docs/TUI-TASARIM-v2.md` (v2 gorsel sistem, kural duzenleyici; API §6.3).
//!
//! Cekirdek:
//! - `shell`   : `Tui { app, stack, modal }`, ortak cerceve, olay dagitimi, global tuslar, X0
//! - `app`     : alan durumu (`App`), `BgMsg`, arka plan gorevleri
//! - `action`  : `Action`, `Nav`, `Target`, `ModalKind`, `keymap`
//! - `screen`  : `Screen` / `Modal` arayuzleri, `ScreenId`, `StepLine`, `ButtonSpec`
//! - `hit`     : fare isabet haritasi
//! - `theme`   : renkler, simgeler (Unicode/ASCII), `NO_COLOR`
//! - `input`   : tek satirlik metin girisi (+yapistirma, maske)
//! - `widgets` : ortak bilesenler; `modals`: ortak pencereler; `text`: Turkce yardimcilar
//! - `screens` : kayit tablosu + M (menu) + Y1 (yardim) + is akisi ekranlari
//!
//! Diger: `draft`, `templates`, `plan_view`; ekranlar `screens/*` (bkz. `screens/mod.rs`).

pub mod action;
pub mod app;
pub mod draft;
pub mod hit;
pub mod input;
pub mod modals;
pub mod plan_view;
pub mod rules_view;
pub mod screen;
pub mod screens;
pub mod shell;
pub mod templates;
pub mod text;
pub mod theme;
pub mod widgets;

#[cfg(test)]
pub(crate) mod testkit;

use std::cell::Cell;
use std::io::{self, Stdout, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crossterm::event::{
    DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    EventStream,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use futures::StreamExt;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use crate::config::Config;
use app::App;
use shell::Tui;

/// TUI'de suren bir uygulama kullanici/sinyal ile yarida kesildi mi?
/// (CLI cikis kodunu belirlemek icin; `run` donduktan sonra okunur.)
pub(crate) static APPLY_CANCELLED: AtomicBool = AtomicBool::new(false);

/// `--no-mouse` bayragi (CLI `tui --no-mouse`).
static NO_MOUSE: AtomicBool = AtomicBool::new(false);

/// Son `run` cagrisinda uygulama iptal edildiyse true (cikis kodu 130 icin).
pub fn apply_was_cancelled() -> bool {
    APPLY_CANCELLED.load(Ordering::SeqCst)
}

/// Fare destegini kapatir (`cfdns tui --no-mouse`; `CFDNS_NO_MOUSE=1` ile ayni).
pub fn set_no_mouse(v: bool) {
    NO_MOUSE.store(v, Ordering::SeqCst);
}

/// Fare yakalama istenir mi? (`--no-mouse` ya da `CFDNS_NO_MOUSE=1` degilse evet.)
pub fn mouse_wanted() -> bool {
    if NO_MOUSE.load(Ordering::SeqCst) {
        return false;
    }
    !std::env::var("CFDNS_NO_MOUSE").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

/// Sonlandirma sinyali dinleyicisi: Unix'te SIGTERM/SIGHUP, Windows'ta Ctrl+Break ve
/// konsol penceresinin kapatilmasi (CTRL_CLOSE). Ctrl+C TUI'de raw modda tus olarak gelir.
struct TermSignals {
    #[cfg(unix)]
    sigs: Option<(tokio::signal::unix::Signal, tokio::signal::unix::Signal)>,
    #[cfg(windows)]
    sigs: Option<(
        tokio::signal::windows::CtrlBreak,
        tokio::signal::windows::CtrlClose,
    )>,
}

impl TermSignals {
    fn new() -> Self {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{signal, SignalKind};
            let sigs = match (
                signal(SignalKind::terminate()),
                signal(SignalKind::hangup()),
            ) {
                (Ok(t), Ok(h)) => Some((t, h)),
                _ => None,
            };
            TermSignals { sigs }
        }
        #[cfg(windows)]
        {
            use tokio::signal::windows::{ctrl_break, ctrl_close};
            let sigs = match (ctrl_break(), ctrl_close()) {
                (Ok(b), Ok(c)) => Some((b, c)),
                _ => None,
            };
            TermSignals { sigs }
        }
        #[cfg(not(any(unix, windows)))]
        TermSignals {}
    }

    /// Bir sonraki sonlandirma sinyalini bekler.
    async fn recv(&mut self) {
        #[cfg(any(unix, windows))]
        if let Some((a, b)) = &mut self.sigs {
            tokio::select! {
                _ = a.recv() => {},
                _ = b.recv() => {},
            }
            return;
        }
        std::future::pending::<()>().await
    }
}

pub struct TuiOptions {
    pub config: Config,
    pub config_path: PathBuf,
    /// Baslangicta yuklenecek job dosyasi (opsiyonel).
    pub job_path: Option<PathBuf>,
    /// Baslangicta secili profil (opsiyonel).
    pub profile: Option<String>,
}

pub async fn run(opts: TuiOptions) -> anyhow::Result<()> {
    APPLY_CANCELLED.store(false, Ordering::SeqCst);
    // Sinyal dinleyicisi terminal raw moda alinmadan once kurulur: SIGTERM/SIGHUP artik
    // sureci aninda oldurmez, dongu kapanir ve guard terminali geri yukler.
    let mut signals = TermSignals::new();
    let mouse = mouse_wanted();
    let mut guard = TerminalGuard::enter(mouse)?;
    let (mut app, mut rx) = App::new(opts);
    app.mouse_enabled = mouse;
    let startup_job = ui_section(|| app.init());
    plaintext_config_warning(&mut app);
    let mut tui = ui_section(|| Tui::new(app, startup_job));

    let mut events = EventStream::new();
    let mut tick = tokio::time::interval(Duration::from_millis(100));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let mut redraw = true;
    loop {
        if redraw {
            ui_section(|| guard.terminal.draw(|f| tui.draw(f)))?;
        }
        redraw = tokio::select! {
            ev = events.next() => match ev {
                Some(Ok(e)) => ui_section(|| tui.on_event(e)),
                Some(Err(e)) => return Err(anyhow::anyhow!("terminal olayı okunamadı: {e}")),
                None => break,
            },
            Some(msg) = rx.recv() => { ui_section(|| tui.on_bg(msg)); true }
            _ = signals.recv() => { ui_section(|| tui.on_terminate_signal()); true }
            _ = tick.tick() => { ui_section(|| tui.on_tick()); true }
        };
        if tui.app.should_quit {
            break;
        }
    }
    drop(guard);
    Ok(())
}

/// Ayar dosyasi duz metin token iceriyor ve baskalarinca okunabiliyorsa kalici uyari
/// (Config::load bunu stderr'e yazar; alternatif ekranda kaybolmasin diye burada tekrar).
/// Dosya izni kontrolu yalniz Unix'te anlamlidir; diger sistemlerde islem yapilmaz.
#[cfg(unix)]
fn plaintext_config_warning(app: &mut App) {
    let has_secret = app.config.accounts.values().any(|a| {
        a.api_token.as_deref().is_some_and(|t| !t.trim().is_empty())
            || a.api_key.as_deref().is_some_and(|t| !t.trim().is_empty())
    });
    if !has_secret {
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    if let Ok(m) = std::fs::metadata(&app.config_path) {
        let mode = m.permissions().mode();
        if mode & 0o077 != 0 {
            app.set_warn(format!(
                "Ayar dosyası başkalarınca okunabilir (izin {:o}) ve token içeriyor: chmod 600 {}",
                mode & 0o777,
                app.config_path.display()
            ));
        }
    }
}

#[cfg(not(unix))]
fn plaintext_config_warning(_app: &mut App) {}

// ---------------------------------------------------------------------------
// Terminal kurulumu / geri yukleme
// ---------------------------------------------------------------------------

thread_local! {
    /// UI kodu (cizim / tus isleme) calisirken true. Panic hook buna bakar:
    /// UI panic'inde terminal geri yuklenir; arka plan gorevi panic'inde ekran bozulmasin
    /// diye mesaj basilmaz (JoinError uzerinden durum satirinda gosterilir).
    static IN_UI: Cell<bool> = const { Cell::new(false) };
}

fn ui_section<R>(f: impl FnOnce() -> R) -> R {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            IN_UI.with(|c| c.set(self.0));
        }
    }
    let prev = IN_UI.with(|c| c.replace(true));
    let _r = Reset(prev);
    f()
}

static RESTORED: AtomicBool = AtomicBool::new(true);
/// Fare yakalama gercekten acildi mi? Acilmadiysa kapatma komutu gonderilmez
/// (Windows'ta crossterm bu durumda hata dondurur ve konsol modunu bozabilir).
static MOUSE_ON: AtomicBool = AtomicBool::new(false);

/// Terminali geri yukleme adimlari, calisma sirasiyla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RestoreStep {
    DisableMouse,
    DisableBracketedPaste,
    LeaveAlternateScreen,
    ShowCursor,
    DisableRawMode,
}

/// Geri yukleme plani. Raw mod EN SON kapatilir: Windows'ta `DisableMouseCapture`
/// konsol modunu fare yakalama acilirkenki (raw) degere dondurur; raw mod ondan once
/// kapatilsaydi konsol echo/satir duzenleme olmadan raw modda kalirdi.
fn restore_plan(mouse: bool) -> Vec<RestoreStep> {
    let mut plan = Vec::with_capacity(5);
    if mouse {
        plan.push(RestoreStep::DisableMouse);
    }
    plan.extend([
        RestoreStep::DisableBracketedPaste,
        RestoreStep::LeaveAlternateScreen,
        RestoreStep::ShowCursor,
        RestoreStep::DisableRawMode,
    ]);
    plan
}

/// Tek bir geri yukleme adimini calistirir.
fn run_restore_step(w: &mut impl Write, step: RestoreStep) -> io::Result<()> {
    match step {
        RestoreStep::DisableMouse => execute!(w, DisableMouseCapture),
        RestoreStep::DisableBracketedPaste => execute!(w, DisableBracketedPaste),
        RestoreStep::LeaveAlternateScreen => execute!(w, LeaveAlternateScreen),
        RestoreStep::ShowCursor => execute!(w, crossterm::cursor::Show),
        RestoreStep::DisableRawMode => disable_raw_mode(),
    }
}

/// Plani sirayla calistirir. Bir adimin hatasi digerlerini ENGELLEMEZ
/// (ornegin fare kapatma basarisiz olsa da alternatif ekrandan cikilir, imlec gosterilir).
/// Ilk hata dondurulur.
fn run_restore_plan(w: &mut impl Write, plan: &[RestoreStep]) -> io::Result<()> {
    let mut first_err = None;
    for &step in plan {
        if let Err(e) = run_restore_step(w, step) {
            first_err.get_or_insert(e);
        }
    }
    first_err.map_or(Ok(()), Err)
}

/// Terminali normale dondurur (birden fazla cagri guvenli).
/// Tek yer: normal cikis, panic hook, SIGTERM/SIGHUP hepsi buradan gecer.
fn restore_terminal() {
    if RESTORED.swap(true, Ordering::SeqCst) {
        return;
    }
    let mouse = MOUSE_ON.swap(false, Ordering::SeqCst);
    let _ = run_restore_plan(&mut io::stdout(), &restore_plan(mouse));
}

type PanicHook = Box<dyn Fn(&std::panic::PanicHookInfo<'_>) + Sync + Send + 'static>;

struct TerminalGuard {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    prev_hook: Arc<PanicHook>,
}

impl TerminalGuard {
    fn enter(mouse: bool) -> anyhow::Result<Self> {
        let prev_hook: Arc<PanicHook> = Arc::new(std::panic::take_hook());
        let hook_prev = prev_hook.clone();
        std::panic::set_hook(Box::new(move |info| {
            if IN_UI.with(|c| c.get()) || RESTORED.load(Ordering::SeqCst) {
                restore_terminal();
                hook_prev(info);
            }
            // Arka plan gorevi: sessiz (UI JoinError'dan mesaji alir)
        }));
        // Raw mod acilamazsa geri yuklenecek bir sey yok: kacis dizisi yazma.
        if let Err(e) = enable_raw_mode() {
            reinstall_hook(prev_hook);
            return Err(anyhow::Error::from(e).context("terminal hazırlanamadı"));
        }
        RESTORED.store(false, Ordering::SeqCst);
        let setup = || -> anyhow::Result<Terminal<CrosstermBackend<Stdout>>> {
            execute!(io::stdout(), EnterAlternateScreen, EnableBracketedPaste)?;
            if mouse {
                execute!(io::stdout(), EnableMouseCapture)?;
                MOUSE_ON.store(true, Ordering::SeqCst);
            }
            let mut t = Terminal::new(CrosstermBackend::new(io::stdout()))?;
            t.clear()?;
            Ok(t)
        };
        match setup() {
            Ok(terminal) => Ok(TerminalGuard {
                terminal,
                prev_hook,
            }),
            Err(e) => {
                restore_terminal();
                reinstall_hook(prev_hook);
                Err(e.context("terminal hazırlanamadı"))
            }
        }
    }
}

fn reinstall_hook(prev: Arc<PanicHook>) {
    if std::thread::panicking() {
        return;
    }
    let _ = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| prev(info)));
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore_terminal();
        reinstall_hook(self.prev_hook.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Adimin ANSI karsiligi (platformdan bagimsiz: `write_ansi` saf fonksiyondur).
    fn step_ansi(step: RestoreStep) -> String {
        use crossterm::Command;
        let mut s = String::new();
        match step {
            RestoreStep::DisableMouse => DisableMouseCapture.write_ansi(&mut s),
            RestoreStep::DisableBracketedPaste => DisableBracketedPaste.write_ansi(&mut s),
            RestoreStep::LeaveAlternateScreen => LeaveAlternateScreen.write_ansi(&mut s),
            RestoreStep::ShowCursor => crossterm::cursor::Show.write_ansi(&mut s),
            RestoreStep::DisableRawMode => Ok(()),
        }
        .unwrap();
        s
    }

    #[test]
    fn restore_plan_raw_mode_last() {
        for mouse in [true, false] {
            let plan = restore_plan(mouse);
            assert_eq!(plan.last(), Some(&RestoreStep::DisableRawMode), "{plan:?}");
            assert_eq!(
                plan.iter()
                    .filter(|s| **s == RestoreStep::DisableRawMode)
                    .count(),
                1
            );
        }
    }

    #[test]
    fn restore_plan_mouse_only_when_enabled() {
        assert_eq!(restore_plan(true)[0], RestoreStep::DisableMouse);
        assert!(!restore_plan(false).contains(&RestoreStep::DisableMouse));
    }

    #[test]
    fn restore_sequences_disable_mouse_and_paste() {
        let s: String = restore_plan(true).into_iter().map(step_ansi).collect();
        assert!(
            s.contains("\x1b[?1000l"),
            "fare yakalama kapatilmali: {s:?}"
        );
        assert!(
            s.contains("\x1b[?2004l"),
            "bracketed paste kapatilmali: {s:?}"
        );
        assert!(
            s.contains("\x1b[?1049l"),
            "alternatif ekrandan cikilmali: {s:?}"
        );
        assert!(s.contains("\x1b[?25h"), "imlec gosterilmeli: {s:?}");
        let no_mouse: String = restore_plan(false).into_iter().map(step_ansi).collect();
        assert!(!no_mouse.contains("\x1b[?1000l"), "{no_mouse:?}");
        assert!(no_mouse.contains("\x1b[?1049l") && no_mouse.contains("\x1b[?25h"));
    }

    /// Gercek yazici uzerinden: Unix'te tum komutlar ANSI olarak yazilir.
    /// (Windows'ta fare komutu WinAPI ile calisir, yaziciya ANSI dusmez.)
    #[cfg(unix)]
    #[test]
    fn restore_plan_writes_sequences_unix() {
        let terminal_steps: Vec<_> = restore_plan(true)
            .into_iter()
            .filter(|s| *s != RestoreStep::DisableRawMode)
            .collect();
        let mut out: Vec<u8> = vec![];
        run_restore_plan(&mut out, &terminal_steps).unwrap();
        let expected: String = terminal_steps.iter().map(|s| step_ansi(*s)).collect();
        assert_eq!(String::from_utf8_lossy(&out), expected);
    }

    /// Bir adim hata verse de sonraki adimlar calismali.
    #[cfg(unix)]
    #[test]
    fn restore_plan_continues_after_error() {
        struct FailFirst {
            failed: bool,
            buf: Vec<u8>,
        }
        impl Write for FailFirst {
            fn write(&mut self, b: &[u8]) -> io::Result<usize> {
                if !self.failed {
                    self.failed = true;
                    return Err(io::Error::other("ilk yazma hatasi"));
                }
                self.buf.extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let steps = [
            RestoreStep::DisableMouse,
            RestoreStep::LeaveAlternateScreen,
            RestoreStep::ShowCursor,
        ];
        let mut w = FailFirst {
            failed: false,
            buf: vec![],
        };
        assert!(run_restore_plan(&mut w, &steps).is_err());
        let s = String::from_utf8_lossy(&w.buf);
        assert!(!s.contains("\x1b[?1000l"), "{s:?}");
        assert!(
            s.contains("\x1b[?1049l") && s.contains("\x1b[?25h"),
            "{s:?}"
        );
    }

    /// Windows: fare yakalama hic acilmadiysa (CFDNS_NO_MOUSE=1) DisableMouseCapture
    /// gonderilmez; boylece "Initial console modes not set" hatasi olusmaz.
    #[cfg(windows)]
    #[test]
    fn restore_plan_without_mouse_skips_winapi_mouse() {
        let steps: Vec<_> = restore_plan(false)
            .into_iter()
            .filter(|s| *s != RestoreStep::DisableRawMode)
            .collect();
        let mut out: Vec<u8> = vec![];
        if let Err(e) = run_restore_plan(&mut out, &steps) {
            assert!(
                !e.to_string().contains("Initial console modes"),
                "fare kapatma calismamaliydi: {e}"
            );
        }
    }

    #[test]
    fn no_mouse_flag() {
        set_no_mouse(true);
        assert!(!mouse_wanted());
        set_no_mouse(false);
    }
}
