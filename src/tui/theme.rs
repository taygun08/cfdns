//! Renkler, stiller, kenarliklar ve simgeler (v2 gorsel sistem, `docs/TUI-TASARIM-v2.md` §2).
//!
//! Ekranlar dogrudan `Color` kullanmaz; yalniz [`Theme::tok`] ile belirtec (`Tok`) ister.
//! Kurallar: arka plan terminale aittir (`Color::Reset`; istisna: REVERSED rozet/secim ve zengin
//! kipte zebra satir); odak REVERSED (+BOLD); ikincil metin DIM; sari, `Gray`, `DarkGray`
//! kullanilmaz. `NO_COLOR` ayarliysa yalniz BOLD/REVERSED/DIM/UNDERLINED.
//! Renk hicbir zaman tek bilgi tasiyici degildir: her durum simge + metin tasir.
//!
//! Palet: `CFDNS_THEME=koyu|acik|notr` (`dark|light|neutral`), yoksa `COLORFGBG`, yoksa nötr.
//! ASCII yedegi (`CFDNS_ASCII=1` ya da yerel ayar UTF-8 degilse): simgeler `Glyphs::ASCII`'den,
//! kenarliklar [`Theme::border_set`]'ten gelir; cizim sonunda [`asciify_buffer`] kacanlari cevirir.

use std::sync::OnceLock;

use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::border;
use ratatui::widgets::{Block, BorderType};

use crate::engine::ItemKind;

/// Tum simgeler tek yerden. Turkce harfler ASCII kipinde de degismez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyphs {
    pub ok: &'static str,
    pub err: &'static str,
    pub warn: &'static str,
    pub cursor: &'static str,
    pub closed: &'static str,
    pub open: &'static str,
    pub dot: &'static str,
    pub rollback: &'static str,
    pub full: &'static str,
    pub empty: &'static str,
    pub mid: &'static str,
    pub info: &'static str,
    pub ellipsis: &'static str,
    pub sep: &'static str,
    pub hline: &'static str,
    pub vline: &'static str,
    pub bullet: &'static str,
    pub arrow: &'static str,
    pub dropdown: &'static str,
    pub dis_l: &'static str,
    pub dis_r: &'static str,
    /// Kural acik / kapali (`●` / `○`).
    pub on: &'static str,
    pub off: &'static str,
    /// Adim gostergesi: bitti / simdi / sirada.
    pub step_done: &'static str,
    pub step_now: &'static str,
    pub step_next: &'static str,
    /// Sekme tasmasi.
    pub tab_left: &'static str,
    pub tab_right: &'static str,
    /// Kaydirma cubugu: ust ok, alt ok, ray, tutamak.
    pub sb_up: &'static str,
    pub sb_down: &'static str,
    pub sb_track: &'static str,
    pub sb_thumb: &'static str,
    /// Satir menusu `[…]`.
    pub row_menu: &'static str,
    /// Tasi.
    pub move_up: &'static str,
    pub move_down: &'static str,
    /// Ince cizgi ilerleme: dolu / bos.
    pub gauge_full: &'static str,
    pub gauge_empty: &'static str,
}

impl Glyphs {
    pub const UNICODE: Glyphs = Glyphs {
        ok: "✓",
        err: "✗",
        warn: "⚠",
        cursor: "▶",
        closed: "▸",
        open: "▾",
        dot: "●",
        rollback: "↺",
        full: "█",
        empty: "░",
        mid: "·",
        info: "ℹ",
        ellipsis: "…",
        sep: "›",
        hline: "─",
        vline: "│",
        bullet: "•",
        arrow: "→",
        dropdown: "▾",
        dis_l: "‹",
        dis_r: "›",
        on: "●",
        off: "○",
        step_done: "✓",
        step_now: "●",
        step_next: "○",
        tab_left: "◂",
        tab_right: "▸",
        sb_up: "▲",
        sb_down: "▼",
        sb_track: "│",
        sb_thumb: "█",
        row_menu: "[…]",
        move_up: "↑",
        move_down: "↓",
        gauge_full: "━",
        gauge_empty: "─",
    };
    pub const ASCII: Glyphs = Glyphs {
        ok: "OK",
        err: "X",
        warn: "!",
        cursor: ">",
        closed: ">",
        open: "v",
        dot: "*",
        rollback: "<-",
        full: "#",
        empty: ".",
        mid: ".",
        info: "i",
        ellipsis: "...",
        sep: ">",
        hline: "-",
        vline: "|",
        bullet: "*",
        arrow: "->",
        dropdown: "v",
        dis_l: "<",
        dis_r: ">",
        on: "*",
        off: "o",
        step_done: "OK",
        step_now: "*",
        step_next: "o",
        tab_left: "<",
        tab_right: ">",
        sb_up: "^",
        sb_down: "v",
        sb_track: "|",
        sb_thumb: "#",
        row_menu: "[...]",
        move_up: "^",
        move_down: "v",
        gauge_full: "#",
        gauge_empty: "-",
    };
}

/// Renk paleti. Algilanamazsa `Neutral` (16 temel renk, acik ve koyu terminalde okunur).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Palette {
    Dark,
    Light,
    #[default]
    Neutral,
}

/// Kenarlik turu (`docs/TUI-TASARIM-v2.md` §2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BorderKind {
    /// Odakta olmayan panel: `Rounded`, kenar `Muted`.
    #[default]
    Idle,
    /// Odaktaki panel: `Thick`, kenar `Accent`, baslikta `▶`.
    Focus,
    /// DNS'i degistiren ya da durduran pencere: `Double`, kenar `Danger`, baslikta `⚠`.
    Danger,
    /// Bilgi penceresi (W-SOR, W-KAYIT, parca penceresi): `Rounded`, kenar `Text`+BOLD.
    Info,
}

/// Stil belirteci (§2.2). Ekranlar yalniz bunlari kullanir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tok {
    /// Govde metni.
    Text,
    /// Aciklama, ornek, odakta olmayan kenar, kapali kural.
    Muted,
    /// Odaktaki kenar, parca, birincil dugme.
    Accent,
    /// `✓`, `+ eklenecek`.
    Ok,
    /// `~ güncellenecek`.
    Change,
    /// `✗`, `- SİLİNECEK`, SİL eylemi, `[? …]`, Double kenar.
    Danger,
    /// `⚠`, `!` cakisma, `? belirsiz`.
    Attention,
    /// Odaktaki parca, satir, dugme, sekme (REVERSED + BOLD).
    Focus,
    /// Secili satir, ama odak baska yerde (BOLD + UNDERLINED).
    FocusIdle,
    /// Tablo baslik satiri.
    Header,
    /// Zebra satir (yalniz zengin kipte; aksi halde bos stil).
    Zebra,
    /// ` cfdns ` rozeti, uyari seridi.
    BadgeInfo,
    /// ` DEĞİŞİKLİK MODU `.
    BadgeDanger,
    /// `[parça]`.
    Chip,
    /// `[? …]` bos zorunlu parca.
    ChipEmpty,
    /// `‹düğme›`.
    Disabled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// false: `NO_COLOR` — yalniz BOLD/REVERSED/DIM/UNDERLINED.
    pub color: bool,
    pub ascii: bool,
    pub g: &'static Glyphs,
    /// true: klavye odagi icerikte degil (dugme cubugunda): ekran icindeki "odakli" oge ters
    /// renk yerine yalniz kalin+alti cizili cizilir — ayni anda iki oge odakli gorunmesin.
    pub focus_dim: bool,
    /// true: kabuk penceresi (modal) açık — odak penceredir; ekran panelleri `Focus` istese de
    /// `Idle` çizilir (ekranda tek `┏`).
    pub panel_idle: bool,
    pub palette: Palette,
    /// Zengin kip: tema biliniyor ve terminal 256 renk/truecolor; zebra yalniz bu kipte.
    pub rich: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Theme::new(false, true)
    }
}

/// Ortamdan ASCII kipi: `CFDNS_ASCII=1`; ya da LANG/LC_ALL/LC_CTYPE icinde UTF-8 yok; ya da
/// TERM bir metin konsolu (`linux`, `vt100`, `vt102`, `vt220`: cerceve arabellegi yazi
/// tiplerinde ✓ ✗ ⚠ ▶ yoktur). `CFDNS_ASCII=0` ASCII kipini her durumda kapatir.
/// Windows'ta LANG/LC_* genelde tanimsizdir ama konsol (Windows Terminal, conhost) Unicode
/// yazar: yerel ayar degiskeni yoksa UTF-8 varsayilir.
pub fn detect_ascii() -> bool {
    let mut locales: Vec<String> = ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .filter(|v| !v.trim().is_empty())
        .collect();
    if cfg!(windows) && locales.is_empty() {
        locales.push("C.UTF-8".into());
    }
    ascii_from(
        std::env::var("CFDNS_ASCII").ok().as_deref(),
        std::env::var("TERM").ok().as_deref(),
        &locales,
    )
}

/// [`detect_ascii`]'in saf hali (test edilebilir).
pub fn ascii_from(flag: Option<&str>, term: Option<&str>, locales: &[String]) -> bool {
    match flag.map(|v| v.trim().to_ascii_lowercase()) {
        Some(v) if v == "1" || v == "true" => return true,
        Some(v) if v == "0" || v == "false" => return false,
        _ => {}
    }
    if term.is_some_and(|t| matches!(t.trim(), "linux" | "vt100" | "vt102" | "vt220")) {
        return true;
    }
    let utf8 = locales.iter().any(|v| {
        let v = v.to_ascii_lowercase();
        v.contains("utf-8") || v.contains("utf8")
    });
    !utf8
}

/// `NO_COLOR` (herhangi bir deger) ayarli mi? Testlerde her zaman false (belirlenimci).
pub fn detect_no_color() -> bool {
    if cfg!(test) {
        return false;
    }
    std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty())
}

/// Ortamdan palet ve zengin kip (saf; `get` ortam degiskeni okuyucusu).
///
/// Sira: `CFDNS_THEME` → `COLORFGBG` (`15;0` koyu, `0;15` acik) → nötr. Zengin kip: palet
/// biliniyor VE (`COLORTERM` truecolor/24bit YA DA `TERM` icinde `256color`) VE `CFDNS_ZEBRA≠0`.
/// OSC 11 arka plan sorgusu yapilmaz (tmux'ta girdiye karakter sizdirir).
pub fn detect_look(get: impl Fn(&str) -> Option<String>) -> (Palette, bool) {
    let palette = match get("CFDNS_THEME").map(|v| v.trim().to_lowercase()) {
        Some(v) if v == "koyu" || v == "dark" => Some(Palette::Dark),
        Some(v) if v == "acik" || v == "açık" || v == "light" => Some(Palette::Light),
        Some(v) if v == "notr" || v == "nötr" || v == "neutral" => Some(Palette::Neutral),
        _ => None,
    };
    let palette = palette.or_else(|| {
        let v = get("COLORFGBG")?;
        // Son alan arka plan rengidir ("15;0", "0;default;15" ...).
        let bg: u8 = v.rsplit(';').next()?.trim().parse().ok()?;
        Some(match bg {
            0..=6 | 8 => Palette::Dark,
            _ => Palette::Light,
        })
    });
    let known = palette.is_some_and(|p| p != Palette::Neutral);
    let deep = get("COLORTERM")
        .map(|v| v.to_lowercase())
        .is_some_and(|v| v.contains("truecolor") || v.contains("24bit"))
        || get("TERM").is_some_and(|v| v.contains("256color"));
    let zebra_on = get("CFDNS_ZEBRA").is_none_or(|v| v.trim() != "0");
    (palette.unwrap_or_default(), known && deep && zebra_on)
}

/// Surec boyunca bir kez algilanan palet/zengin kip. Testlerde her zaman nötr (belirlenimci).
fn env_look() -> (Palette, bool) {
    if cfg!(test) {
        return (Palette::Neutral, false);
    }
    static LOOK: OnceLock<(Palette, bool)> = OnceLock::new();
    *LOOK.get_or_init(|| detect_look(|k| std::env::var(k).ok()))
}

impl Theme {
    /// Ortamdaki palet/zengin kip ile (testlerde nötr).
    pub fn new(ascii: bool, color: bool) -> Self {
        let (palette, rich) = env_look();
        Theme {
            color,
            ascii,
            focus_dim: false,
            panel_idle: false,
            g: if ascii {
                &Glyphs::ASCII
            } else {
                &Glyphs::UNICODE
            },
            palette,
            rich,
        }
    }

    /// Tamamen ortamdan: `CFDNS_THEME`, `COLORFGBG`, `NO_COLOR`, `CFDNS_ASCII`, zengin kip.
    pub fn detect() -> Theme {
        Theme::new(detect_ascii(), !detect_no_color())
    }

    /// Belirli paletle (testler ve onizleme icin).
    pub fn with_palette(mut self, p: Palette, rich: bool) -> Self {
        self.palette = p;
        self.rich = rich;
        self
    }

    fn m(m: Modifier) -> Style {
        Style::default().add_modifier(m)
    }

    /// Belirtecin stili (§2.2 tablosu).
    pub fn tok(&self, t: Tok) -> Style {
        use Palette::*;
        let b = Modifier::BOLD;
        let fg = |c: Color| Style::default().fg(c);
        if !self.color {
            return match t {
                Tok::Text | Tok::Ok | Tok::Change | Tok::Zebra => Style::default(),
                Tok::Muted | Tok::Disabled => Self::m(Modifier::DIM),
                Tok::Accent | Tok::Danger | Tok::Attention => Self::m(b),
                Tok::Focus | Tok::BadgeInfo | Tok::BadgeDanger => Self::m(Modifier::REVERSED | b),
                Tok::FocusIdle | Tok::Header => Self::m(b | Modifier::UNDERLINED),
                Tok::Chip => Self::m(Modifier::UNDERLINED),
                Tok::ChipEmpty => Self::m(b | Modifier::UNDERLINED),
            };
        }
        match t {
            Tok::Text => Style::default(),
            Tok::Muted | Tok::Disabled => Self::m(Modifier::DIM),
            Tok::Accent => match self.palette {
                Dark => fg(Color::LightCyan).add_modifier(b),
                Light => fg(Color::Blue).add_modifier(b),
                Neutral => Self::m(b),
            },
            Tok::Ok => match self.palette {
                Dark => fg(Color::LightGreen),
                Light | Neutral => fg(Color::Green),
            },
            Tok::Change => match self.palette {
                Dark => fg(Color::LightCyan),
                Light => fg(Color::Blue),
                Neutral => fg(Color::Cyan),
            },
            Tok::Danger => match self.palette {
                Dark => fg(Color::LightRed).add_modifier(b),
                Light | Neutral => fg(Color::Red).add_modifier(b),
            },
            Tok::Attention => match self.palette {
                Dark => fg(Color::LightMagenta).add_modifier(b),
                Light | Neutral => fg(Color::Magenta).add_modifier(b),
            },
            Tok::Focus | Tok::BadgeInfo => Self::m(Modifier::REVERSED | b),
            Tok::FocusIdle | Tok::Header => Self::m(b | Modifier::UNDERLINED),
            Tok::Zebra => self.zebra(1),
            Tok::BadgeDanger => fg(Color::Red).add_modifier(Modifier::REVERSED | b),
            Tok::Chip => match self.palette {
                Neutral => Self::m(Modifier::UNDERLINED),
                _ => self.tok(Tok::Accent).add_modifier(Modifier::UNDERLINED),
            },
            Tok::ChipEmpty => self.tok(Tok::Danger).add_modifier(Modifier::UNDERLINED),
        }
    }

    /// Zebra: tek satirlar (`row % 2 == 1`) yalniz zengin kipte; aksi halde bos stil.
    pub fn zebra(&self, row: usize) -> Style {
        if !self.rich || !self.color || row.is_multiple_of(2) {
            return Style::default();
        }
        match self.palette {
            Palette::Dark => Style::default().bg(Color::Indexed(235)),
            Palette::Light => Style::default().bg(Color::Indexed(254)),
            Palette::Neutral => Style::default(),
        }
    }

    /// Kenarlik turu (ASCII kipinde `Plain`; asil simgeler [`Theme::border_set`]'ten).
    pub fn border_type(&self, k: BorderKind) -> BorderType {
        if self.ascii {
            return BorderType::Plain;
        }
        match k {
            BorderKind::Idle | BorderKind::Info => BorderType::Rounded,
            BorderKind::Focus => BorderType::Thick,
            BorderKind::Danger => BorderType::Double,
        }
    }

    /// ASCII kipinde ozel kenarlik kumesi (`+-|`, `#=#`, `+=|`); Unicode'da `None`.
    pub fn border_set(&self, k: BorderKind) -> Option<border::Set> {
        if !self.ascii {
            return None;
        }
        let (c, h, v) = match k {
            BorderKind::Idle | BorderKind::Info => ("+", "-", "|"),
            BorderKind::Focus => ("#", "=", "#"),
            BorderKind::Danger => ("+", "=", "|"),
        };
        Some(border::Set {
            top_left: c,
            top_right: c,
            bottom_left: c,
            bottom_right: c,
            vertical_left: v,
            vertical_right: v,
            horizontal_top: h,
            horizontal_bottom: h,
        })
    }

    /// Kenarlik stili: Idle `Muted`, Focus `Accent`, Danger `Danger`, Info `Text`+BOLD.
    pub fn border_style(&self, k: BorderKind) -> Style {
        match k {
            BorderKind::Idle => self.tok(Tok::Muted),
            BorderKind::Focus => self.tok(Tok::Accent),
            BorderKind::Danger => self.tok(Tok::Danger),
            BorderKind::Info => self.bold(),
        }
    }

    /// Kenarlikli, basliksiz `Block` (tur + kume + stil uygulanmis).
    pub fn block(&self, k: BorderKind) -> Block<'static> {
        let b = Block::bordered()
            .border_type(self.border_type(k))
            .border_style(self.border_style(k));
        match self.border_set(k) {
            Some(s) => b.border_set(s),
            None => b,
        }
    }

    // ------------------------------------------------------------- geriye uyum (v1 API)

    pub fn base(&self) -> Style {
        Style::default()
    }
    pub fn bold(&self) -> Style {
        Style::default().add_modifier(Modifier::BOLD)
    }
    pub fn dim(&self) -> Style {
        self.tok(Tok::Muted)
    }
    /// Odaktaki dugme / alan (`focus_dim` ise `FocusIdle`).
    pub fn focus(&self) -> Style {
        if self.focus_dim {
            return self.tok(Tok::FocusIdle);
        }
        self.tok(Tok::Focus)
    }
    /// Secili liste satiri / secili sekme.
    pub fn selected(&self) -> Style {
        Style::default().add_modifier(Modifier::REVERSED)
    }
    /// Kalici uyari seridi, rozet.
    pub fn strip(&self) -> Style {
        self.tok(Tok::BadgeInfo)
    }
    pub fn ok(&self) -> Style {
        self.tok(Tok::Ok)
    }
    pub fn update(&self) -> Style {
        self.tok(Tok::Change)
    }
    pub fn danger(&self) -> Style {
        self.tok(Tok::Danger)
    }
    pub fn conflict(&self) -> Style {
        self.tok(Tok::Attention)
    }
    pub fn warn(&self) -> Style {
        self.tok(Tok::Attention)
    }
    /// `? belirsiz`: Attention rengi, kalin degil.
    pub fn uncertain(&self) -> Style {
        match self.tok(Tok::Attention).fg {
            Some(c) => Style::default().fg(c),
            None => Style::default(),
        }
    }

    /// Plan kalemi turu stili (simge/metin her zaman ayrica yazilir).
    pub fn kind(&self, k: ItemKind) -> Style {
        match k {
            ItemKind::Create => self.ok(),
            ItemKind::Update => self.update(),
            ItemKind::Delete | ItemKind::Error => self.danger(),
            ItemKind::Conflict => self.conflict(),
            ItemKind::NoChange | ItemKind::Skip => self.dim(),
        }
    }

    /// v1 pencere kenarligi (duz cizgi; ASCII'de `+-|`).
    pub fn border(&self) -> border::Set {
        if self.ascii {
            self.border_set(BorderKind::Idle).unwrap_or(border::PLAIN)
        } else {
            border::PLAIN
        }
    }
}

/// ASCII kipinde tamponda kalan Unicode simgelerini tek hucrelik karsiliklarina cevirir
/// (kacan metinler icin son guvence; `…` gibi cok karakterli karsiliklar tek karaktere iner).
pub fn asciify_buffer(buf: &mut Buffer) {
    let area = buf.area;
    for y in area.y..area.y + area.height {
        for x in area.x..area.x + area.width {
            let cell = &mut buf[(x, y)];
            if let Some(r) = ascii_cell(cell.symbol()) {
                cell.set_symbol(r);
            }
        }
    }
}

/// ASCII karsiligi olan tum simgeler (testler bu listeyle denetler).
pub const UNICODE_SYMBOLS: &str = "✓✗⚠▶▸▾●↺█░·ℹ…›‹─│┌┐└┘├┤┬┴┼•→←↑↓◀■╭╮╰╯┏┓┗┛━┃╔╗╚╝═║▲▼◂○▏▎▍▌▋▊▉";

fn ascii_cell(s: &str) -> Option<&'static str> {
    Some(match s {
        "✓" => "+",
        "✗" => "X",
        "⚠" => "!",
        "▶" => ">",
        "▸" => ">",
        "▾" => "v",
        "●" => "*",
        "○" => "o",
        "↺" => "<",
        "█" | "▏" | "▎" | "▍" | "▌" | "▋" | "▊" | "▉" => "#",
        "░" => ".",
        "·" => "-",
        "ℹ" => "i",
        "…" => ".",
        "›" => ">",
        "‹" => "<",
        "─" => "-",
        "│" => "|",
        "┌" | "┐" | "└" | "┘" | "├" | "┤" | "┬" | "┴" | "┼" => "+",
        "╭" | "╮" | "╰" | "╯" | "╔" | "╗" | "╚" | "╝" => "+",
        "┏" | "┓" | "┗" | "┛" | "┃" => "#",
        "━" | "═" => "=",
        "║" => "|",
        "•" => "*",
        "→" => ">",
        "←" => "<",
        "↑" | "▲" => "^",
        "↓" | "▼" => "v",
        "◀" | "◂" => "<",
        "■" => "#",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    /// TERM=linux (metin konsolu) ASCII kipini açar; CFDNS_ASCII=0 her durumda kapatır.
    #[test]
    fn ascii_detection_term_linux_and_override() {
        let utf = vec!["tr_TR.UTF-8".to_string()];
        assert!(ascii_from(None, Some("linux"), &utf));
        assert!(ascii_from(None, Some("vt220"), &utf));
        assert!(!ascii_from(None, Some("xterm-256color"), &utf));
        assert!(!ascii_from(Some("0"), Some("linux"), &utf));
        assert!(ascii_from(Some("1"), Some("xterm"), &utf));
        assert!(ascii_from(None, Some("xterm"), &["C".to_string()]));
    }

    #[test]
    fn ascii_buffer_has_no_unicode_symbols() {
        let n = UNICODE_SYMBOLS.chars().count() as u16;
        let mut b = Buffer::empty(Rect::new(0, 0, n, 1));
        b.set_string(0, 0, UNICODE_SYMBOLS, Style::default());
        asciify_buffer(&mut b);
        let s: String = (0..n).map(|x| b[(x, 0)].symbol().to_string()).collect();
        assert!(s.is_ascii(), "{s}");
        assert_eq!(Theme::new(true, true).g.ok, "OK");
        assert_eq!(Theme::new(false, false).ok(), Style::default());
        // Glyphs::ASCII tamamen ASCII
        let g = Glyphs::ASCII;
        for s in [
            g.on,
            g.off,
            g.step_done,
            g.step_now,
            g.step_next,
            g.tab_left,
            g.tab_right,
            g.sb_up,
            g.sb_down,
            g.sb_track,
            g.sb_thumb,
            g.row_menu,
            g.move_up,
            g.move_down,
            g.gauge_full,
            g.gauge_empty,
        ] {
            assert!(s.is_ascii(), "{s}");
        }
        // ASCII kenarlik kumeleri
        let t = Theme::new(true, true);
        assert_eq!(t.border_type(BorderKind::Focus), BorderType::Plain);
        assert_eq!(t.border_set(BorderKind::Focus).unwrap().top_left, "#");
        assert_eq!(
            t.border_set(BorderKind::Danger).unwrap().horizontal_top,
            "="
        );
        assert!(Theme::new(false, true)
            .border_set(BorderKind::Idle)
            .is_none());
    }

    #[test]
    fn theme_palettes() {
        let base = Theme::new(false, true);
        let dark = base.with_palette(Palette::Dark, true);
        let light = base.with_palette(Palette::Light, true);
        let neutral = base.with_palette(Palette::Neutral, false);
        assert_eq!(dark.tok(Tok::Accent).fg, Some(Color::LightCyan));
        assert_eq!(light.tok(Tok::Accent).fg, Some(Color::Blue));
        assert_eq!(neutral.tok(Tok::Accent).fg, None);
        assert!(neutral
            .tok(Tok::Accent)
            .add_modifier
            .contains(Modifier::BOLD));
        assert_eq!(dark.tok(Tok::Danger).fg, Some(Color::LightRed));
        assert_eq!(light.tok(Tok::Danger).fg, Some(Color::Red));
        assert_eq!(neutral.tok(Tok::Change).fg, Some(Color::Cyan));
        assert_eq!(light.tok(Tok::Change).fg, Some(Color::Blue));
        assert_eq!(dark.tok(Tok::Attention).fg, Some(Color::LightMagenta));
        // Sari/Gray/DarkGray hic kullanilmaz; arka plan yalniz zebrada
        let toks = [
            Tok::Text,
            Tok::Muted,
            Tok::Accent,
            Tok::Ok,
            Tok::Change,
            Tok::Danger,
            Tok::Attention,
            Tok::Focus,
            Tok::FocusIdle,
            Tok::Header,
            Tok::Zebra,
            Tok::BadgeInfo,
            Tok::BadgeDanger,
            Tok::Chip,
            Tok::ChipEmpty,
            Tok::Disabled,
        ];
        for th in [dark, light, neutral] {
            for t in toks {
                let s = th.tok(t);
                for c in [s.fg, s.bg].into_iter().flatten() {
                    assert!(
                        !matches!(
                            c,
                            Color::Yellow | Color::LightYellow | Color::Gray | Color::DarkGray
                        ),
                        "{t:?} {c:?}"
                    );
                }
                if t != Tok::Zebra {
                    assert_eq!(s.bg, None, "{t:?}");
                }
            }
        }
        // NO_COLOR: hicbir belirtecte renk yok
        let nc = Theme::new(false, false).with_palette(Palette::Dark, true);
        for t in toks {
            let s = nc.tok(t);
            assert!(s.fg.is_none() && s.bg.is_none(), "{t:?}");
        }
        assert!(nc.tok(Tok::Focus).add_modifier.contains(Modifier::REVERSED));
        // Zebra yalniz zengin kipte ve tek satirlarda
        assert_eq!(dark.zebra(1).bg, Some(Color::Indexed(235)));
        assert_eq!(light.zebra(1).bg, Some(Color::Indexed(254)));
        assert_eq!(dark.zebra(0), Style::default());
        assert_eq!(
            dark.with_palette(Palette::Dark, false).zebra(1),
            Style::default()
        );
        assert_eq!(neutral.zebra(1), Style::default());
        assert_eq!(nc.zebra(1), Style::default());
        // focus_dim: odak cubukta iken FocusIdle
        let mut fd = neutral;
        fd.focus_dim = true;
        assert_eq!(fd.focus(), fd.tok(Tok::FocusIdle));
    }

    #[test]
    fn detect_look_order() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(a, _)| *a == k)
                    .map(|(_, v)| v.to_string())
            }
        };
        assert_eq!(detect_look(env(&[])), (Palette::Neutral, false));
        assert_eq!(
            detect_look(env(&[("CFDNS_THEME", "koyu"), ("COLORFGBG", "0;15")])).0,
            Palette::Dark
        );
        assert_eq!(detect_look(env(&[("COLORFGBG", "0;15")])).0, Palette::Light);
        assert_eq!(detect_look(env(&[("COLORFGBG", "15;0")])).0, Palette::Dark);
        assert_eq!(
            detect_look(env(&[("COLORFGBG", "15;default;0")])).0,
            Palette::Dark
        );
        assert_eq!(
            detect_look(env(&[("CFDNS_THEME", "light"), ("TERM", "xterm-256color")])),
            (Palette::Light, true)
        );
        assert_eq!(
            detect_look(env(&[
                ("CFDNS_THEME", "acik"),
                ("COLORTERM", "truecolor"),
                ("CFDNS_ZEBRA", "0")
            ])),
            (Palette::Light, false)
        );
        // Nötr palette zengin kip yok
        assert_eq!(
            detect_look(env(&[("CFDNS_THEME", "notr"), ("TERM", "xterm-256color")])),
            (Palette::Neutral, false)
        );
    }
}
