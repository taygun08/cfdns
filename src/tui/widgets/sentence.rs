//! Cumle: sozcukler + tiklanabilir parcalar (chip). Kural duzenleyicinin (E1) govdesi.
//!
//! `EĞER [ornek.com.tr alan adında]` / `K1 [@] adlı [A] kayıtlarından [en az biri] …`
//!
//! - [`layout`] SAF fonksiyondur: parcalari BOLMEZ, sozcuk sinirinda kirar, satira sigmayan
//!   parcayi `…` ile kisaltir, girinti (`Indent`) tutar. Fare isabeti ve cizim ayni sonucu
//!   kullanir (tek kaynak).
//! - [`render`] cizer ve her parca dikdortgenini `HitTarget::Chip{group, index}` (bas-birak),
//!   oneri dugmelerini `HitTarget::Inline(id)` olarak kaydeder.
//!
//! Bosluk kurali: satir ici ardisik parcalar arasina otomatik tek bosluk konur; satir basinda,
//! `,.;:)` ile baslayan sozcukten once ve `(` ile biten sozcukten sonra konmaz.
//!
//! Parca gorunumu: `[metin]`; bos zorunlu parca `[? metin]` (`ChipEmpty`); hatali parca
//! `[metin] ✗` (`Danger`); odakta ters renk (`Focus`); soluk (`Muted`, kapali kural).

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
use ratatui::Frame;

use super::button_bar::button_style;
use super::button_bar::BtnState;
use super::width_of;
use crate::tui::hit::{ButtonId, FieldId, HitMap, HitTarget};
use crate::tui::screen::ButtonSpec;
use crate::tui::theme::{Theme, Tok};

/// Parca durumu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChipState {
    #[default]
    Normal,
    Focus,
    /// Bos zorunlu parca: `[? …]`.
    Empty,
    /// Hatali parca: `[…] ✗`.
    Error,
    /// Soluk (kapali kural).
    Muted,
}

/// Cumle parcasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// Duz metin (bosluklarda kirilabilir).
    Word(String),
    /// Tiklanabilir parca. `index` cagiranin parca kimligidir (`HitTarget::Chip{index}`).
    Chip {
        index: usize,
        text: String,
        state: ChipState,
    },
    /// Satir sonu.
    Break,
    /// Bundan sonraki (ve kirilan) satirlarin girintisi; satir basindaysa hemen uygulanir.
    Indent(u16),
    /// Soluk aciklama (`örn. …`, `(iş kapsamı: …)`).
    Note(String),
    /// Kendi satirinda baslayan hata satiri (`Danger`; `✗ ` oneki cagirandadir).
    ErrorLine(String),
    /// Satir ici oneri/duzeltme dugmesi `[ Öneri: … ]` (`HitTarget::Inline(id)`).
    FixBtn { id: ButtonId, label: String },
}

/// Yerlestirilmis bir parca (satir icinde).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    /// Satir icindeki sutun (cumle alaninin solundan).
    pub x: u16,
    /// `pieces` icindeki sira.
    pub piece: usize,
    /// Ekrana yazilacak metin (kirilmis sozcuk parcasi ya da kisaltilmis parca dahil).
    pub text: String,
}

/// Yerlesim sonucu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Laid {
    /// Satir satir yerlestirilmis parcalar.
    pub lines: Vec<Vec<Placed>>,
    /// (parca `index`'i, goreli dikdortgen: x sutun, y satir, genislik, 1).
    pub chips: Vec<(usize, Rect)>,
    /// (dugme kimligi, goreli dikdortgen).
    pub fixes: Vec<(ButtonId, Rect)>,
    pub height: u16,
}

impl Laid {
    /// Parcanin goreli dikdortgeni.
    pub fn chip_rect(&self, index: usize) -> Option<Rect> {
        self.chips
            .iter()
            .find(|(i, _)| *i == index)
            .map(|(_, r)| *r)
    }
}

/// Parcanin ekrandaki metni (`[metin]`, `[? metin]`, `[metin] ✗`).
pub fn chip_text(text: &str, state: ChipState, err_glyph: &str) -> String {
    match state {
        ChipState::Empty => {
            if text.is_empty() {
                "[? ]".into()
            } else {
                format!("[? {text}]")
            }
        }
        ChipState::Error => format!("[{text}] {err_glyph}"),
        _ => format!("[{text}]"),
    }
}

/// Kisaltilmis parca metni: icerik `…` ile kisalir, koseli parantezler korunur.
fn chip_fit(text: &str, state: ChipState, max: u16, err_glyph: &str) -> String {
    let full = chip_text(text, state, err_glyph);
    if width_of(&full) <= max {
        return full;
    }
    let overhead = width_of(&chip_text("", state, err_glyph));
    let room = max.saturating_sub(overhead + 1) as usize;
    let short: String = text.chars().take(room).collect();
    let s = chip_text(&format!("{short}…"), state, err_glyph);
    if width_of(&s) <= max {
        s
    } else {
        s.chars().take(max as usize).collect()
    }
}

fn no_space_before(s: &str) -> bool {
    s.starts_with([',', '.', ';', ':', ')'])
}

fn no_space_after(s: &str) -> bool {
    s.ends_with('(')
}

struct Cursor {
    lines: Vec<Vec<Placed>>,
    x: u16,
    indent: u16,
    /// Satirda en az bir sey var mi (bosluk kurali icin).
    any: bool,
    /// Onceki ogenin sonu "(" mu?
    glue: bool,
}

impl Cursor {
    fn newline(&mut self) {
        self.lines.push(vec![]);
        self.x = self.indent;
        self.any = false;
        self.glue = false;
    }
    fn y(&self) -> u16 {
        (self.lines.len() - 1) as u16
    }
    fn push(&mut self, piece: usize, text: String) -> Rect {
        let w = width_of(&text);
        let r = Rect::new(self.x, self.y(), w, 1);
        self.glue = no_space_after(&text);
        self.lines.last_mut().unwrap().push(Placed {
            x: self.x,
            piece,
            text,
        });
        self.x += w;
        self.any = true;
        r
    }
    /// Satir ici ogeden onceki bosluk (gerekirse).
    fn gap(&self, next: &str) -> u16 {
        if !self.any || self.glue || no_space_before(next) {
            0
        } else {
            1
        }
    }
}

/// Saf yerlesim. `width`: cumle alaninin genisligi.
pub fn layout(pieces: &[Piece], width: u16) -> Laid {
    let width = width.max(4);
    let mut c = Cursor {
        lines: vec![vec![]],
        x: 0,
        indent: 0,
        any: false,
        glue: false,
    };
    let mut chips = vec![];
    let mut fixes = vec![];
    for (pi, p) in pieces.iter().enumerate() {
        match p {
            Piece::Break => c.newline(),
            Piece::Indent(n) => {
                c.indent = (*n).min(width.saturating_sub(4));
                if !c.any {
                    c.x = c.indent;
                }
            }
            Piece::Word(s) | Piece::Note(s) => place_words(&mut c, pi, s, width),
            Piece::ErrorLine(s) => {
                if c.any {
                    c.newline();
                }
                place_words(&mut c, pi, s, width);
                c.newline();
            }
            Piece::Chip { index, text, state } => {
                let full = chip_text(text, *state, "✗");
                let w = width_of(&full);
                let gap = c.gap(&full);
                if c.any && c.x + gap + w > width {
                    c.newline();
                }
                let gap = c.gap(&full);
                c.x += gap;
                let room = width.saturating_sub(c.x);
                let shown = chip_fit(text, *state, room, "✗");
                let r = c.push(pi, shown);
                chips.push((*index, r));
            }
            Piece::FixBtn { id, label } => {
                let full = format!("[ {label} ]");
                let w = width_of(&full);
                let gap = c.gap(&full) + u16::from(c.any);
                if c.any && c.x + gap + w > width {
                    c.newline();
                }
                let gap = if c.any { c.gap(&full) + 1 } else { 0 };
                c.x += gap;
                let room = width.saturating_sub(c.x) as usize;
                let shown = if full.chars().count() > room {
                    crate::tui::text::truncate(&full, room)
                } else {
                    full
                };
                let r = c.push(pi, shown);
                fixes.push((*id, r));
            }
        }
    }
    // Sondaki bos satirlari at
    while c.lines.len() > 1 && c.lines.last().is_some_and(|l| l.is_empty()) {
        c.lines.pop();
    }
    let height = if c.lines.len() == 1 && c.lines[0].is_empty() {
        0
    } else {
        c.lines.len() as u16
    };
    Laid {
        lines: c.lines,
        chips,
        fixes,
        height,
    }
}

/// Sozcukleri bosluklarda kirarak yerlestirir; tek sozcuk satirdan uzunsa sert kesilir.
fn place_words(c: &mut Cursor, pi: usize, s: &str, width: u16) {
    let mut first = true;
    for word in s.split(' ').filter(|w| !w.is_empty()) {
        let w = width_of(word);
        let gap = if first { c.gap(word) } else { 1 };
        if c.any && c.x + gap + w > width {
            c.newline();
        }
        let gap = if !c.any {
            0
        } else if first {
            c.gap(word)
        } else {
            1
        };
        c.x += gap;
        let mut rest: String = word.to_string();
        loop {
            let room = width.saturating_sub(c.x) as usize;
            if rest.chars().count() <= room || room == 0 {
                if room > 0 {
                    c.push(pi, rest);
                }
                break;
            }
            let head: String = rest.chars().take(room).collect();
            rest = rest.chars().skip(room).collect();
            c.push(pi, head);
            c.newline();
        }
        first = false;
    }
}

fn chip_style(t: &Theme, st: ChipState) -> Style {
    match st {
        ChipState::Normal => t.tok(Tok::Chip),
        ChipState::Focus => t.focus(),
        ChipState::Empty => t.tok(Tok::ChipEmpty),
        ChipState::Error => t.tok(Tok::Danger),
        ChipState::Muted => t.tok(Tok::Muted),
    }
}

/// Cizer: `laid` (ayni `pieces` ve `area.width` ile [`layout`]) `scroll` satir kaydirilarak
/// `area`'ya yazilir. Gorunur parcalar ve dugmeler isabet haritasina kaydedilir.
#[allow(clippy::too_many_arguments)]
pub fn render(
    f: &mut Frame,
    area: Rect,
    t: &Theme,
    hits: &mut HitMap,
    layer: u8,
    group: FieldId,
    pieces: &[Piece],
    laid: &Laid,
    scroll: u16,
) {
    let vis = |r: &Rect| r.y >= scroll && r.y < scroll + area.height;
    for (row, line) in laid
        .lines
        .iter()
        .enumerate()
        .skip(scroll as usize)
        .take(area.height as usize)
    {
        let y = area.y + (row as u16 - scroll);
        for pl in line {
            let x = area.x + pl.x;
            if x >= area.x + area.width {
                continue;
            }
            let spans: Vec<Span> = match &pieces[pl.piece] {
                Piece::Word(_) => vec![Span::raw(pl.text.clone())],
                Piece::Note(_) => vec![Span::styled(pl.text.clone(), t.tok(Tok::Muted))],
                Piece::ErrorLine(_) => vec![Span::styled(pl.text.clone(), t.tok(Tok::Danger))],
                Piece::Chip { state, .. } => {
                    let st = chip_style(t, *state);
                    let suffix = format!(" {}", "✗");
                    if *state == ChipState::Error && pl.text.ends_with(&suffix) {
                        let head = pl.text[..pl.text.len() - suffix.len()].to_string();
                        let mut err = t.tok(Tok::Danger);
                        err.add_modifier.remove(Modifier::UNDERLINED);
                        vec![
                            Span::styled(head, st.add_modifier(Modifier::UNDERLINED)),
                            Span::raw(" "),
                            Span::styled(t.g.err, err),
                        ]
                    } else {
                        vec![Span::styled(pl.text.clone(), st)]
                    }
                }
                Piece::FixBtn { .. } => {
                    let b = ButtonSpec::new("", "");
                    vec![Span::styled(
                        pl.text.clone(),
                        button_style(&b, BtnState::Normal, t).patch(t.tok(Tok::Accent)),
                    )]
                }
                Piece::Break | Piece::Indent(_) => vec![],
            };
            let mut cx = x;
            for s in spans {
                let w = width_of(&s.content).min((area.x + area.width).saturating_sub(cx));
                if w == 0 {
                    break;
                }
                f.buffer_mut().set_span(cx, y, &s, w);
                cx += w;
            }
        }
    }
    for (index, r) in laid.chips.iter().filter(|(_, r)| vis(r)) {
        hits.add(
            Rect::new(
                area.x + r.x,
                area.y + r.y - scroll,
                r.width.min(area.width.saturating_sub(r.x)),
                1,
            ),
            layer,
            HitTarget::Chip {
                group,
                index: *index,
            },
        );
    }
    for (id, r) in laid.fixes.iter().filter(|(_, r)| vis(r)) {
        hits.add(
            Rect::new(
                area.x + r.x,
                area.y + r.y - scroll,
                r.width.min(area.width.saturating_sub(r.x)),
                1,
            ),
            layer,
            HitTarget::Inline(*id),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::widgets::test_util::*;

    fn chip(i: usize, s: &str) -> Piece {
        Piece::Chip {
            index: i,
            text: s.into(),
            state: ChipState::Normal,
        }
    }

    fn sample() -> Vec<Piece> {
        vec![
            Piece::Word("K1".into()),
            Piece::Indent(5),
            chip(0, "@"),
            Piece::Word("adlı".into()),
            chip(1, "A"),
            Piece::Word("kayıtlarından".into()),
            chip(2, "en az biri"),
            chip(3, "tam olarak 203.0.113.10"),
            Piece::Word("ise".into()),
            Piece::Break,
            Piece::Indent(0),
            Piece::Word("İSE".into()),
            Piece::Indent(5),
            Piece::Word("E1".into()),
            Piece::Chip {
                index: 4,
                text: "AYARLA".into(),
                state: ChipState::Focus,
            },
            Piece::Chip {
                index: 5,
                text: "seçin".into(),
                state: ChipState::Empty,
            },
            Piece::Note("(iş kapsamı: tüm etkin alan adları · 66)".into()),
            Piece::ErrorLine(
                "✗ TXT'de \"hangisi\" seçilmeli; yoksa doğrulama TXT'leri de değişir.".into(),
            ),
            Piece::FixBtn {
                id: ButtonId("fix"),
                label: "Öneri: \"v=spf1\" ile başlayan".into(),
            },
        ]
    }

    #[test]
    fn sentence_layout() {
        for w in [80u16, 100, 120, 30] {
            let p = sample();
            let l = layout(&p, w);
            // Hicbir satir genisligi asmaz, parcalar bolunmez
            for (y, line) in l.lines.iter().enumerate() {
                for pl in line {
                    assert!(pl.x + width_of(&pl.text) <= w, "w={w} y={y} {pl:?}");
                }
            }
            for (i, r) in &l.chips {
                let pl = &l.lines[r.y as usize]
                    .iter()
                    .find(|pl| pl.x == r.x)
                    .unwrap()
                    .text;
                assert!(pl.starts_with('['), "{i} {pl}");
                assert!(pl.contains(']'), "parca bolunmez: {pl}");
            }
            // Kirilan satirlar girintiye hizali
            assert_eq!(l.lines[0][0].text, "K1");
            assert_eq!(l.chip_rect(0).unwrap().x, 3, "w={w}");
        }
        // 80'de: tek satir K1 ... ise, sonra İSE satiri
        let l = layout(&sample(), 80);
        let row0: Vec<&str> = l.lines[0].iter().map(|p| p.text.as_str()).collect();
        assert_eq!(
            row0.join(" "),
            "K1 [@] adlı [A] kayıtlarından [en az biri] [tam olarak 203.0.113.10] ise"
        );
        // Dar alanda kirilan satir girintiden baslar
        let l = layout(&sample(), 30);
        assert!(l.lines[1][0].x == 5, "{:?}", l.lines[1]);
        // Sigmayan parca … ile kisalir
        let l = layout(&[chip(0, &"x".repeat(50))], 20);
        assert_eq!(l.lines[0][0].text.chars().count(), 20);
        assert!(l.lines[0][0].text.ends_with("…]"), "{:?}", l.lines);
        // Bos zorunlu / hatali parca metinleri
        assert_eq!(chip_text("seçin", ChipState::Empty, "✗"), "[? seçin]");
        assert_eq!(chip_text("A", ChipState::Error, "✗"), "[A] ✗");
        // Noktalama oncesi bosluk yok
        let l = layout(&[chip(0, "A"), Piece::Word(", sonra".into())], 40);
        let s: Vec<String> = l.lines[0]
            .iter()
            .map(|p| format!("{}@{}", p.text, p.x))
            .collect();
        assert_eq!(s, vec!["[A]@0", ",@3", "sonra@5"]);
    }

    #[test]
    fn sentence_render_matches_layout_and_hits() {
        let t = Theme::default();
        let p = sample();
        let mut hits = HitMap::default();
        let l = layout(&p, 78);
        let b = draw(80, 10, |f| {
            let a = Rect::new(1, 1, 78, 8);
            render(f, a, &t, &mut hits, 0, FieldId("k2"), &p, &l, 0);
        });
        // Her parca dikdortgeni cizilen metnin uzerinde
        for (i, r) in &l.chips {
            let (x, y) = (1 + r.x, 1 + r.y);
            assert_eq!(b[(x, y)].symbol(), "[", "parca {i}\n{}", all(&b));
            assert_eq!(
                hits.hit_test(x + 1, y).unwrap().target,
                HitTarget::Chip {
                    group: FieldId("k2"),
                    index: *i
                }
            );
        }
        let s = all(&b);
        assert!(s.contains("[? seçin]"), "{s}");
        assert!(s.contains("[ Öneri: \"v=spf1\" ile başlayan ]"), "{s}");
        let (x, y) = find(&b, "[ Öneri").unwrap();
        assert_eq!(
            hits.hit_test(x + 2, y).unwrap().target,
            HitTarget::Inline(ButtonId("fix"))
        );
        // Odaktaki parca ters renk; normal parca alti cizili
        let r4 = l.chip_rect(4).unwrap();
        assert!(b[(1 + r4.x + 1, 1 + r4.y)]
            .modifier
            .contains(Modifier::REVERSED));
        let r0 = l.chip_rect(0).unwrap();
        assert!(b[(1 + r0.x, 1 + r0.y)]
            .modifier
            .contains(Modifier::UNDERLINED));
        // Kaydirma: ilk satir gizlenince isabeti de yok
        let mut hits = HitMap::default();
        draw(80, 10, |f| {
            render(
                f,
                Rect::new(1, 1, 78, 2),
                &t,
                &mut hits,
                0,
                FieldId("k2"),
                &p,
                &l,
                1,
            );
        });
        assert!(hits
            .find(&HitTarget::Chip {
                group: FieldId("k2"),
                index: 0
            })
            .is_none());
    }
}
