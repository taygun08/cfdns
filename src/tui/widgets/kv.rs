//! Anahtar-deger satirlari: `Hesap  : ornek` (anahtarlar hizali, BOLD; deger duz).
//! O1, G1, H1 ayrintilari ve parca pencereleri icin. Deger cok satirliysa (`\n`) devam
//! satirlari degerin sutununa hizalanir.

use ratatui::text::{Line, Span};

use super::width_of;
use crate::tui::theme::Theme;

/// Hizali anahtar-deger satirlari. Anahtar sutunu en uzun anahtar kadar genistir.
pub fn kv_lines(t: &Theme, rows: &[(&str, String)]) -> Vec<Line<'static>> {
    let kw = rows.iter().map(|(k, _)| width_of(k)).max().unwrap_or(0) as usize;
    let mut out = vec![];
    for (k, v) in rows {
        for (i, part) in v.split('\n').enumerate() {
            let head = if i == 0 {
                format!("{k:<kw$} : ")
            } else {
                " ".repeat(kw + 3)
            };
            out.push(Line::from(vec![
                Span::styled(head, t.bold()),
                Span::raw(part.to_string()),
            ]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kv_aligns_keys() {
        let l = kv_lines(
            &Theme::default(),
            &[
                ("Hesap", "ornek".into()),
                ("Alan adı", "alpha.com.tr\nbeta.com".into()),
            ],
        );
        let s: Vec<String> = l.iter().map(|l| l.to_string()).collect();
        assert_eq!(s[0], "Hesap    : ornek");
        assert_eq!(s[1], "Alan adı : alpha.com.tr");
        assert_eq!(s[2], "           beta.com");
    }
}
