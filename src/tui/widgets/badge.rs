//! Rozet: kisa, ters renkli ya da renkli durum etiketi.
//!
//! Ornekler: ` cfdns ` (`Tok::BadgeInfo`), ` DEĞİŞİKLİK MODU ` (`Tok::BadgeDanger`),
//! `↺ GERİ ALMA`, `✓ geçerli` (`Tok::Ok`), `✗ 2 sorun` (`Tok::Danger`), `○ kapalı` (`Tok::Muted`).
//! Renk tek bilgi tasiyici degildir: metin her zaman simge/sozcuk icerir.

use ratatui::text::Span;

use crate::tui::theme::{Theme, Tok};

/// Rozet `Span`'i. `BadgeInfo`/`BadgeDanger`/`Focus` belirteclerinde metnin iki yanina bosluk
/// eklenir (` cfdns `); diger belirteclerde metin aynen yazilir.
pub fn badge(t: &Theme, text: &str, kind: Tok) -> Span<'static> {
    let padded = matches!(kind, Tok::BadgeInfo | Tok::BadgeDanger | Tok::Focus);
    let s = if padded {
        format!(" {} ", text.trim())
    } else {
        text.to_string()
    };
    Span::styled(s, t.tok(kind))
}

/// Gecerlilik rozeti: 0 sorun `✓ geçerli` (Ok), aksi halde `✗ n sorun` (Danger).
pub fn validity(t: &Theme, problems: usize) -> Span<'static> {
    if problems == 0 {
        badge(t, &format!("{} geçerli", t.g.ok), Tok::Ok)
    } else {
        badge(t, &format!("{} {problems} sorun", t.g.err), Tok::Danger)
    }
}

/// Acik/kapali rozeti: `● açık` / `○ kapalı` (kapali soluk).
pub fn on_off(t: &Theme, on: bool) -> Span<'static> {
    if on {
        badge(t, &format!("{} açık", t.g.on), Tok::Text)
    } else {
        badge(t, &format!("{} kapalı", t.g.off), Tok::Muted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Modifier;

    #[test]
    fn badges_carry_text_and_style() {
        let t = Theme::default();
        let b = badge(&t, "cfdns", Tok::BadgeInfo);
        assert_eq!(b.content, " cfdns ");
        assert!(b.style.add_modifier.contains(Modifier::REVERSED));
        assert_eq!(validity(&t, 0).content, "✓ geçerli");
        assert_eq!(validity(&t, 2).content, "✗ 2 sorun");
        assert_eq!(on_off(&t, false).content, "○ kapalı");
        let a = Theme::new(true, false);
        assert_eq!(on_off(&a, true).content, "* açık");
    }
}
