//! Metin alani: `[ değer___ ]` + sagda durum (`✓`/`⚠`/`✗`) + altta aciklama satiri.
//!
//! Tiklama: shell `app.click_col`'u alanin metin bolgesine gore ayarlar; ekran
//! `input.click_at(col, width)` ile imleci koyar. Maskeli alan: sabit 8 yildiz + `(N karakter)`.

use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::width_of;
use crate::tui::app::StatusLevel;
use crate::tui::hit::{FieldId, HitMap, HitTarget};
use crate::tui::input::TextInput;
use crate::tui::theme::Theme;

/// Alanin sagindaki durum metni.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldStatus {
    pub level: StatusLevel,
    pub text: String,
}

impl FieldStatus {
    pub fn ok(t: impl Into<String>) -> Self {
        FieldStatus {
            level: StatusLevel::Success,
            text: t.into(),
        }
    }
    pub fn warn(t: impl Into<String>) -> Self {
        FieldStatus {
            level: StatusLevel::Warn,
            text: t.into(),
        }
    }
    pub fn err(t: impl Into<String>) -> Self {
        FieldStatus {
            level: StatusLevel::Error,
            text: t.into(),
        }
    }
}

/// `[ değer___ ]` kutusunu `area` (1 satir) icinde, `w` metin genisligiyle cizer.
/// Metin bolgesi `HitTarget::Field(id)` olarak kaydedilir. Donus: kutunun toplam genisligi.
#[allow(clippy::too_many_arguments)]
pub fn render_input(
    f: &mut Frame,
    area: Rect,
    theme: &Theme,
    hits: &mut HitMap,
    layer: u8,
    id: FieldId,
    input: &TextInput,
    w: u16,
    focused: bool,
    enabled: bool,
) -> u16 {
    let total = w.saturating_add(4).min(area.width);
    if total < 5 || area.height == 0 {
        return 0;
    }
    let inner_w = total - 4;
    let (vis, cur) = input.visible(inner_w as usize);
    let pad = "_".repeat((inner_w as usize).saturating_sub(vis.chars().count()));
    // Odak her zaman gorunur: odaktaki alanin koseli parantezleri ters renkli (bos alanda da).
    // Metin yalnizca "secili" (onceden dolu, ilk tus yerine yazar) iken ters renklidir;
    // aksi halde yazilan metin imlecin yerine eklenir.
    let st = if !enabled {
        theme.dim()
    } else if focused && input.fresh {
        theme.focus()
    } else if focused {
        theme.bold()
    } else {
        theme.base()
    };
    let br = if focused && enabled {
        theme.focus()
    } else {
        ratatui::style::Style::default()
    };
    let line = Line::from(vec![
        Span::styled("[ ", br),
        Span::styled(vis, st),
        Span::styled(pad, theme.dim()),
        Span::styled(" ]", br),
    ]);
    f.buffer_mut().set_line(area.x, area.y, &line, total);
    let text_rect = Rect::new(area.x + 2, area.y, inner_w, 1);
    hits.push(text_rect, layer, HitTarget::Field(id), enabled);
    if focused && enabled {
        f.set_cursor_position((area.x + 2 + cur as u16, area.y));
    }
    total
}

/// Durum metnini `x`'ten itibaren cizer (`✓ …`, `⚠ …`, `✗ …`).
pub fn render_status(f: &mut Frame, x: u16, y: u16, max_w: u16, theme: &Theme, s: &FieldStatus) {
    let (g, st) = match s.level {
        StatusLevel::Success => (theme.g.ok, theme.ok()),
        StatusLevel::Warn => (theme.g.warn, theme.warn()),
        StatusLevel::Error => (theme.g.err, theme.danger()),
        StatusLevel::Info => (theme.g.info, theme.base()),
    };
    let text = format!("{g} {}", s.text);
    let w = width_of(&text).min(max_w);
    f.buffer_mut().set_span(x, y, &Span::styled(text, st), w);
}

/// Maskeli alanin uzunluk notu: `(40 karakter)`.
pub fn masked_note(input: &TextInput) -> String {
    format!("({} karakter)", input.char_len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    /// Boş metin alanında da odak görünür: köşeli parantezler ters renkli.
    #[test]
    fn empty_focused_field_shows_focus() {
        use ratatui::style::Modifier;
        let t = TextInput::default();
        let mut hits = HitMap::default();
        let mut term = Terminal::new(TestBackend::new(20, 1)).unwrap();
        let theme = Theme::default();
        for focused in [true, false] {
            term.draw(|f| {
                let a = f.area();
                render_input(
                    f,
                    a,
                    &theme,
                    &mut hits,
                    0,
                    FieldId("x"),
                    &t,
                    10,
                    focused,
                    true,
                );
            })
            .unwrap();
            let rev = term.backend().buffer()[(0, 0)]
                .modifier
                .contains(Modifier::REVERSED);
            assert_eq!(rev, focused);
        }
    }

    #[test]
    fn masked_field_never_shows_secret() {
        let mut t = TextInput::masked();
        t.set("SUPERGIZLITOKEN123");
        let mut hits = HitMap::default();
        let mut term = Terminal::new(TestBackend::new(40, 1)).unwrap();
        term.draw(|f| {
            let a = f.area();
            let theme = Theme::default();
            let w = render_input(
                f,
                a,
                &theme,
                &mut hits,
                0,
                FieldId("tok"),
                &t,
                20,
                true,
                true,
            );
            render_status(
                f,
                a.x + w + 1,
                a.y,
                15,
                &theme,
                &FieldStatus::ok(masked_note(&t)),
            );
        })
        .unwrap();
        let buf = term.backend().buffer().clone();
        let s: String = (0..40).map(|x| buf[(x, 0)].symbol().to_string()).collect();
        assert!(s.starts_with("[ ********____________ ]"), "{s}");
        assert!(!s.contains("SUPER"), "{s}");
        assert!(s.contains("(18 karakt"), "{s}");
        assert_eq!(
            hits.hit_test(5, 0).unwrap().target,
            HitTarget::Field(FieldId("tok"))
        );
    }
}
