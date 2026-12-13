//! W-ONBELLEK: öneriler ve canlı deneme için kayıtları bir kez okuma izni (§3.9).
//! Önbellek kendiliğinden doldurulmaz; bu pencere her zaman sorar.

use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::{put, PopResult};
use crate::tui::action::Action;
use crate::tui::hit::{ButtonId, HitMap, HitTarget};
use crate::tui::screen::ButtonSpec;
use crate::tui::theme::{BorderKind, Theme, Tok};
use crate::tui::widgets::button_bar::{button_span, BtnState};
use crate::tui::widgets::popup::{self, Place, PopupSpec};
use crate::tui::widgets::width_of;

pub const C_ALL: ButtonId = ButtonId("ed.cache.all");
pub const C_SCOPE: ButtonId = ButtonId("ed.cache.scope");
pub const C_LATER: ButtonId = ButtonId("ed.cache.later");

#[derive(Debug, Clone)]
pub struct ConsentPop {
    /// Bilinen alan adı sayısı (tümü, kapsamdakiler).
    pub total: Option<usize>,
    pub in_scope: Option<usize>,
    /// 0: Hepsini oku, 1: Yalnız kapsamdakiler, 2: Şimdi değil.
    pub sel: usize,
}

impl ConsentPop {
    pub fn new(total: Option<usize>, in_scope: Option<usize>) -> Self {
        // 1000'den fazla alan adında varsayılan "Yalnız kapsamdakiler".
        let sel = usize::from(total.is_some_and(|n| n > 1000));
        ConsentPop {
            total,
            in_scope,
            sel,
        }
    }

    fn buttons() -> [(ButtonId, &'static str); 3] {
        [
            (C_ALL, "Hepsini oku"),
            (C_SCOPE, "Yalnız kapsamdakiler"),
            (C_LATER, "Şimdi değil"),
        ]
    }

    pub fn handle(&mut self, act: &Action) -> PopResult {
        match act {
            Action::Press(b) => {
                if Self::buttons().iter().any(|(id, _)| id == b) {
                    return PopResult::Button(*b);
                }
                PopResult::Stay
            }
            Action::Left | Action::FocusPrev => {
                self.sel = (self.sel + 2) % 3;
                PopResult::Stay
            }
            Action::Right | Action::FocusNext => {
                self.sel = (self.sel + 1) % 3;
                PopResult::Stay
            }
            Action::Activate | Action::Toggle => PopResult::Button(Self::buttons()[self.sel].0),
            _ => PopResult::Stay,
        }
    }

    /// Pencere boyutu (genişlik, yükseklik).
    pub fn size(&self, _area: Rect) -> (u16, u16) {
        (66, 9)
    }

    pub fn render(&mut self, f: &mut Frame, area: Rect, t: &Theme, hits: &mut HitMap) {
        let inner = popup::render(
            f,
            area,
            t,
            hits,
            2,
            &PopupSpec {
                title: "Kayıtları okuyalım mı?",
                w: 66,
                h: 9,
                kind: BorderKind::Info,
                place: Place::Center,
                dim: true,
                bottom: &[],
                bottom_right: None,
            },
        );
        let n = match self.total {
            Some(n) => {
                let secs = (n as f64 / 8.0).ceil() as usize;
                format!(
                    " {} {n} alan adı · {n} istek · tahmini {} sn",
                    t.g.bullet,
                    secs.max(1)
                )
            }
            None => format!(
                " {} alan adı sayısı henüz bilinmiyor (önce liste okunur)",
                t.g.bullet
            ),
        };
        let lines = [
            "Öneriler ve canlı deneme için DNS kayıtlarını bir kez".to_string(),
            "okumam gerekiyor.".to_string(),
            n,
            format!(" {} Yalnızca OKUR; hiçbir kayıt değişmez.", t.g.bullet),
            format!(
                " {} Bellekte tutulur, diske yazılmaz; [ Yenile ] tazeler.",
                t.g.bullet
            ),
        ];
        for (i, l) in lines.iter().enumerate() {
            put(f, inner, i as u16, Line::raw(l.clone()));
        }
        // Düğmeler
        let y = inner.y + lines.len() as u16;
        let mut x = inner.x;
        for (i, (id, label)) in Self::buttons().iter().enumerate() {
            let mut b = ButtonSpec::new("", *label);
            b.id = *id;
            if i == 0 {
                b = b.primary();
            }
            let st = if i == self.sel {
                BtnState::Focused
            } else {
                BtnState::Normal
            };
            let sp = button_span(&b, st, t);
            let w = width_of(&sp.content);
            if x + w > inner.x + inner.width {
                break;
            }
            f.buffer_mut().set_span(x, y, &sp, w);
            hits.add(Rect::new(x, y, w, 1), 2, HitTarget::Inline(*id));
            x += w + 2;
        }
        if let Some(s) = self.in_scope {
            put(
                f,
                inner,
                lines.len() as u16 + 1,
                Line::from(Span::styled(
                    format!("Kapsamdaki alan adı: {s}"),
                    t.tok(Tok::Muted),
                )),
            );
        }
    }
}
