//! Kapsam penceresi (`EĞER [..]` ve İş sekmesindeki `Kapsam [..]`): `ZoneSelector`'ün tamamı.
//!
//! - Yazmak radyo düğmesini kendiliğinden "Yalnız şunlar"a çeker ve listeyi süzer.
//! - Ara alanında `Enter`: süzülmüş listede tek ad kaldıysa onu işaretler ve Tamam yapar; liste
//!   yüklenmemişse ya da eşleşme yoksa yazılanı `include` desenine ekler ve Tamam yapar
//!   (listede yoksa `⚠ listede yok (yazım?)` uyarısı kartta görünür, engellemez).
//! - Liste `app.zone_cache`'ten gelir; yoksa ekran `QueryKind::Zones` başlatır.

use std::collections::BTreeSet;

use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::{
    ok_cancel, paint_focus, put, PopResult, POP_CASE, POP_LIST, POP_RADIO, POP_TEXT, POP_TEXT2,
    POP_TEXT3, P_CANCEL, P_OK,
};
use crate::tui::action::Action;
use crate::tui::draft::ZoneDraft;
use crate::tui::hit::{HitMap, HitTarget};
use crate::tui::input::TextInput;
use crate::tui::theme::{BorderKind, Theme, Tok};
use crate::tui::widgets::check_list::{ListCursor, ListEvent};
use crate::tui::widgets::field::render_input;
use crate::tui::widgets::popup::{self, Place, PopupSpec};
use crate::tui::widgets::table::{self, Column, TableSpec};
use crate::tui::widgets::width_of;
use ratatui::layout::Constraint;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SFocus {
    Radio,
    Search,
    List,
    Pattern,
    Exclude,
    Active,
    Ok,
    Cancel,
}

#[derive(Debug, Clone)]
pub struct ScopePop {
    /// `Some(kural)` = kuralın kapsamı (radyo: işin varsayılanı / yalnız şunlar); None = iş.
    pub rule: Option<usize>,
    pub title: String,
    /// true = işin varsayılan kapsamı (kural kipinde).
    pub use_default: bool,
    pub default_text: String,
    pub search: TextInput,
    /// Bilinen alan adları (ad, durum, MX/özet); None = yüklenmedi.
    pub zones: Option<Vec<(String, String)>>,
    pub checked: BTreeSet<String>,
    pub pattern: TextInput,
    pub exclude: TextInput,
    pub active_only: bool,
    pub cur: ListCursor,
    pub focus: SFocus,
    pub loading: bool,
}

impl ScopePop {
    pub fn new(
        rule: Option<usize>,
        cur: Option<&ZoneDraft>,
        zones: Option<Vec<(String, String)>>,
    ) -> Self {
        let mut checked = BTreeSet::new();
        let mut pats = vec![];
        let z = cur.cloned().unwrap_or_default();
        for g in &z.include {
            let g = g.trim();
            let known = zones
                .as_ref()
                .is_some_and(|zs| zs.iter().any(|(n, _)| n.eq_ignore_ascii_case(g)));
            if known {
                checked.insert(g.to_string());
            } else if !(g == "*" && cur.is_none()) && !g.is_empty() {
                pats.push(g.to_string());
            }
        }
        let use_default = rule.is_some() && cur.is_none();
        ScopePop {
            rule,
            title: match rule {
                Some(r) => format!("Kural {} · Hangi alan adlarında?", r + 1),
                None => "İş · Varsayılan kapsam".into(),
            },
            use_default,
            default_text: String::new(),
            search: TextInput::new(""),
            zones,
            checked,
            pattern: TextInput::new(&if use_default {
                String::new()
            } else {
                pats.join(", ")
            }),
            exclude: TextInput::new(&z.exclude.join(", ")),
            active_only: z.active_only,
            cur: ListCursor::default(),
            focus: SFocus::Search,
            loading: false,
        }
    }

    pub fn in_text(&self) -> bool {
        matches!(
            self.focus,
            SFocus::Search | SFocus::Pattern | SFocus::Exclude
        )
    }

    /// Süzülmüş liste.
    pub fn filtered(&self) -> Vec<(String, String)> {
        let q = crate::tui::text::fold_tr(self.search.value().trim());
        self.zones
            .as_ref()
            .map(|zs| {
                zs.iter()
                    .filter(|(n, _)| q.is_empty() || crate::tui::text::fold_tr(n).contains(&q))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Kural kipinde "Yalnız şunlar" seçili ama ne alan adı işaretli ne desen yazılı
    /// (Tamam sessizce "her alan adı" yapmasın).
    pub fn empty_selection(&self) -> bool {
        self.rule.is_some()
            && !self.use_default
            && self.checked.is_empty()
            && split(self.pattern.value()).is_empty()
    }

    /// Tamam: boş seçimde pencere kapanmaz, uyarı gösterilir.
    fn done(&self) -> PopResult {
        if self.empty_selection() {
            PopResult::Stay
        } else {
            PopResult::Done
        }
    }

    /// Alt satırın tuş ipucu (odaktaki öğeye göre).
    pub fn hint(&self) -> &'static str {
        match self.focus {
            SFocus::List => " ↑↓ satır · Space işaretle · Enter tamam · Tab sonraki · Esc vazgeç",
            SFocus::Search => " Yazın: süzer · ↑↓ satır · Enter tamam · Tab sonraki · Esc vazgeç",
            SFocus::Radio => " ↑↓ seçenek · Enter tamam · Tab sonraki · Esc vazgeç",
            SFocus::Active => " Space işaretle · Enter tamam · Tab sonraki · Esc vazgeç",
            _ => " Enter tamam · Tab sonraki · Esc vazgeç · F1 yardım",
        }
    }

    /// Sonuç: None = işin varsayılan kapsamı (kural kipinde).
    pub fn result(&self) -> Option<ZoneDraft> {
        if self.rule.is_some() && self.use_default {
            return None;
        }
        let mut include: Vec<String> = self.checked.iter().cloned().collect();
        include.extend(split(self.pattern.value()));
        if include.is_empty() {
            include.push("*".into());
        }
        Some(ZoneDraft {
            include,
            exclude: split(self.exclude.value()),
            active_only: self.active_only,
        })
    }

    fn order(&self) -> Vec<SFocus> {
        let mut v = vec![];
        if self.rule.is_some() {
            v.push(SFocus::Radio);
        }
        v.extend([SFocus::Search]);
        if self.zones.as_ref().is_some_and(|z| !z.is_empty()) {
            v.push(SFocus::List);
        }
        v.extend([
            SFocus::Pattern,
            SFocus::Exclude,
            SFocus::Active,
            SFocus::Ok,
            SFocus::Cancel,
        ]);
        v
    }

    fn cycle(&mut self, fwd: bool) {
        let o = self.order();
        let i = o.iter().position(|f| *f == self.focus).unwrap_or(0);
        let n = o.len();
        self.focus = o[if fwd { (i + 1) % n } else { (i + n - 1) % n }];
    }

    /// Ara alanında Enter (§3.6).
    fn search_enter(&mut self) -> PopResult {
        let q = self.search.value().trim().to_string();
        if q.is_empty() {
            return PopResult::Done;
        }
        self.use_default = false;
        let list = self.filtered();
        if list.len() == 1 {
            self.checked.insert(list[0].0.clone());
        } else if list.is_empty() {
            let mut p = split(self.pattern.value());
            p.push(q);
            self.pattern.set(&p.join(", "));
        } else {
            // Birden çok eşleşme: imleçteki işaretlenir, pencere açık kalır.
            if let Some((n, _)) = list.get(self.cur.cursor.min(list.len() - 1)) {
                self.checked.insert(n.clone());
            }
            return PopResult::Stay;
        }
        PopResult::Done
    }

    pub fn handle(&mut self, act: &Action) -> PopResult {
        match act {
            Action::Press(b) if *b == P_OK => return self.done(),
            Action::Press(b) if *b == P_CANCEL => return PopResult::Cancel,
            Action::FocusNext => {
                self.cycle(true);
                return PopResult::Stay;
            }
            Action::FocusPrev => {
                self.cycle(false);
                return PopResult::Stay;
            }
            Action::Click {
                target: HitTarget::Field(id),
                ..
            } => {
                self.focus = if *id == POP_TEXT {
                    SFocus::Search
                } else if *id == POP_TEXT2 {
                    SFocus::Pattern
                } else if *id == POP_TEXT3 {
                    SFocus::Exclude
                } else {
                    self.focus
                };
                return PopResult::Stay;
            }
            Action::Click {
                target: HitTarget::Option { group, index },
                ..
            } if *group == POP_RADIO => {
                self.use_default = *index == 0;
                self.focus = SFocus::Radio;
                return PopResult::Stay;
            }
            Action::Click {
                target: HitTarget::Toggle(id),
                ..
            } if *id == POP_CASE => {
                self.active_only = !self.active_only;
                self.focus = SFocus::Active;
                return PopResult::Stay;
            }
            _ => {}
        }
        let list = self.filtered();
        let n = list.len();
        match self.focus {
            SFocus::Radio => match act {
                Action::Up | Action::Down | Action::Left | Action::Right | Action::Toggle => {
                    self.use_default = !self.use_default;
                    PopResult::Stay
                }
                Action::Activate => self.done(),
                _ => PopResult::Stay,
            },
            SFocus::Search => match act {
                Action::Activate => self.search_enter(),
                Action::Up | Action::Down => {
                    self.cur.handle(act, POP_LIST, n);
                    PopResult::Stay
                }
                // Aramak seçimi değiştirmez (yalnız süzer); seçim listede Space/Enter ile.
                Action::Input(k) => {
                    self.search.handle_key(*k);
                    self.cur.cursor = 0;
                    PopResult::Stay
                }
                Action::Paste(s) => {
                    self.search.paste(s);
                    PopResult::Stay
                }
                _ => PopResult::Stay,
            },
            // Space işaretler/kaldırır; Enter Tamam'dır (hiçbiri işaretli değilse imleçteki
            // alan adını seçip kapanır).
            SFocus::List => match self.cur.handle(act, POP_LIST, n) {
                ListEvent::Toggle(i) => {
                    if let Some((name, _)) = list.get(i) {
                        if !self.checked.remove(name) {
                            self.checked.insert(name.clone());
                        }
                        self.use_default = false;
                    }
                    PopResult::Stay
                }
                ListEvent::Activate(i) => {
                    if self.checked.is_empty() {
                        if let Some((name, _)) = list.get(i) {
                            self.checked.insert(name.clone());
                            self.use_default = false;
                        }
                    }
                    self.done()
                }
                _ => PopResult::Stay,
            },
            SFocus::Pattern | SFocus::Exclude => {
                let inp = if self.focus == SFocus::Pattern {
                    &mut self.pattern
                } else {
                    &mut self.exclude
                };
                match act {
                    Action::Activate => self.done(),
                    Action::Input(k) => {
                        inp.handle_key(*k);
                        if !inp.value().trim().is_empty() {
                            self.use_default = false;
                        }
                        PopResult::Stay
                    }
                    Action::Paste(s) => {
                        inp.paste(s);
                        PopResult::Stay
                    }
                    _ => PopResult::Stay,
                }
            }
            SFocus::Active => match act {
                Action::Toggle => {
                    self.active_only = !self.active_only;
                    PopResult::Stay
                }
                Action::Activate => self.done(),
                _ => PopResult::Stay,
            },
            SFocus::Ok => match act {
                Action::Activate | Action::Toggle => self.done(),
                Action::Left | Action::Right => {
                    self.focus = SFocus::Cancel;
                    PopResult::Stay
                }
                _ => PopResult::Stay,
            },
            SFocus::Cancel => match act {
                Action::Activate | Action::Toggle => PopResult::Cancel,
                Action::Left | Action::Right => {
                    self.focus = SFocus::Ok;
                    PopResult::Stay
                }
                _ => PopResult::Stay,
            },
        }
    }

    /// Sonuç satırı: `Sonuç: bu kural 1 alan adına bakacak: ornek.com.tr`.
    fn result_text(&self) -> String {
        if self.empty_selection() {
            return "✗ Henüz seçim yok: listede Space ile işaretleyin ya da desen yazın (ya da işin kapsamını seçin).".into();
        }
        match self.result() {
            None => format!("Sonuç: işin varsayılan kapsamı ({}).", self.default_text),
            Some(z) => {
                let names: Vec<String> = self
                    .zones
                    .as_ref()
                    .map(|zs| {
                        let sel = z.to_sel();
                        zs.iter()
                            .filter(|(n, s)| sel.matches(n, s))
                            .map(|(n, _)| n.clone())
                            .collect()
                    })
                    .unwrap_or_default();
                if self.zones.is_none() {
                    format!(
                        "Sonuç: {}",
                        crate::tui::text::rule_text::scope_text(Some(&z))
                    )
                } else {
                    let who = if self.rule.is_some() {
                        "bu kural"
                    } else {
                        "iş"
                    };
                    let mut s = format!("Sonuç: {who} {} alan adına bakacak", names.len());
                    if !names.is_empty() {
                        s.push_str(&format!(
                            ": {}",
                            names.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
                        ));
                        if names.len() > 3 {
                            s.push_str(", …");
                        }
                    }
                    s
                }
            }
        }
    }

    /// Pencere boyutu (genişlik, yükseklik) — `render` ile aynı hesap.
    pub fn size(&self, area: Rect) -> (u16, u16) {
        let wide = area.width >= 110;
        let w: u16 = if wide { 96 } else { 76 };
        (w, self.want_h(area).min(area.height))
    }

    fn want_h(&self, area: Rect) -> u16 {
        let wide = area.width >= 110;
        let n = self.filtered().len() as u16;
        let list_rows = if self.zones.is_some() {
            (n + 1).clamp(2, if wide { 12 } else { 8 })
        } else {
            0
        };
        let want = 2 + if self.rule.is_some() { 2 } else { 0 } + 1 + list_rows + 4;
        want.min(if wide { 24 } else { 20 })
    }

    pub fn render(&mut self, f: &mut Frame, area: Rect, t: &Theme, hits: &mut HitMap) {
        let (w, h) = self.size(area);
        let btns = ok_cancel();
        let inner = popup::render(
            f,
            area,
            t,
            hits,
            2,
            &PopupSpec {
                title: &self.title,
                w,
                h,
                kind: BorderKind::Info,
                place: Place::Center,
                dim: true,
                bottom: &btns,
                bottom_right: None,
            },
        );
        let mut y = 0u16;
        let radio = |on: bool| if on { "(•)" } else { "( )" };
        if self.rule.is_some() {
            let st = |f: SFocus| if self.focus == f { t.focus() } else { t.base() };
            let l1 = format!(
                "{} İşin varsayılan kapsamı: {}",
                radio(self.use_default),
                self.default_text
            );
            put(
                f,
                inner,
                y,
                Line::from(Span::styled(
                    l1.clone(),
                    if self.use_default {
                        st(SFocus::Radio)
                    } else {
                        t.base()
                    },
                )),
            );
            hits.add(
                Rect::new(inner.x, inner.y + y, width_of(&l1).min(inner.width), 1),
                2,
                HitTarget::Option {
                    group: POP_RADIO,
                    index: 0,
                },
            );
            y += 1;
            let l2 = format!("{} Yalnız şunlar:", radio(!self.use_default));
            put(
                f,
                inner,
                y,
                Line::from(Span::styled(
                    l2.clone(),
                    if !self.use_default {
                        st(SFocus::Radio)
                    } else {
                        t.base()
                    },
                )),
            );
            hits.add(
                Rect::new(inner.x, inner.y + y, width_of(&l2), 1),
                2,
                HitTarget::Option {
                    group: POP_RADIO,
                    index: 1,
                },
            );
            y += 1;
        }
        // Ara
        let list = self.filtered();
        let shown = match &self.zones {
            Some(z) => format!("{} / {} gösteriliyor", list.len(), z.len()),
            None if self.loading => format!("{} alan adları yükleniyor", t.g.ellipsis),
            None => "liste yok: yazdığınız desen olur".into(),
        };
        put(f, inner, y, Line::raw("Ara"));
        let fa = Rect::new(inner.x + 4, inner.y + y, inner.width.saturating_sub(4), 1);
        let fw = inner.width.saturating_sub(10 + width_of(&shown)).max(10);
        let tw = render_input(
            f,
            fa,
            t,
            hits,
            2,
            POP_TEXT,
            &self.search,
            fw,
            self.focus == SFocus::Search,
            true,
        );
        f.buffer_mut().set_span(
            fa.x + tw + 1,
            fa.y,
            &Span::styled(shown, t.tok(Tok::Muted)),
            inner.width.saturating_sub(tw + 5),
        );
        y += 1;
        // Liste (Table, onay sütunlu)
        let list_h = inner
            .height
            .saturating_sub(y + 4)
            .min(list.len() as u16 + 1);
        if list_h > 1 {
            const COLS: [Column; 2] = [
                Column::new("Alan adı", Constraint::Fill(2)),
                Column::new("Durum", Constraint::Length(12)),
            ];
            let rows: Vec<Vec<Line>> = list
                .iter()
                .map(|(n, s)| {
                    // Durum her yerde aynı sözlükten ("○ bekliyor").
                    let st = crate::tui::text::accounts_text::zone_status_tr(s, t.ascii);
                    vec![Line::raw(n.clone()), Line::raw(st)]
                })
                .collect();
            let checks: Vec<Option<bool>> = list
                .iter()
                .map(|(n, _)| Some(self.checked.contains(n)))
                .collect();
            table::render(
                f,
                Rect::new(inner.x, inner.y + y, inner.width, list_h),
                t,
                hits,
                2,
                &TableSpec {
                    list: POP_LIST,
                    columns: &COLS,
                    rows,
                    check: Some(checks),
                    focused: self.focus == SFocus::List,
                    empty: Some("Eşleşen alan adı yok."),
                    ..Default::default()
                },
                &mut self.cur,
            );
            y += list_h;
        }
        // Desen / hariç
        if y + 3 < inner.height {
            put(f, inner, y, Line::raw("ya da desen"));
            let half = inner.width.saturating_sub(24) / 2;
            let pa = Rect::new(inner.x + 12, inner.y + y, half + 4, 1);
            render_input(
                f,
                pa,
                t,
                hits,
                2,
                POP_TEXT2,
                &self.pattern,
                half.max(6),
                self.focus == SFocus::Pattern,
                true,
            );
            let ex = pa.x + pa.width + 1;
            f.buffer_mut().set_span(ex, pa.y, &Span::raw("hariç"), 6);
            let ea = Rect::new(ex + 6, pa.y, inner.x + inner.width - (ex + 6), 1);
            render_input(
                f,
                ea,
                t,
                hits,
                2,
                POP_TEXT3,
                &self.exclude,
                ea.width.saturating_sub(4).max(4),
                self.focus == SFocus::Exclude,
                true,
            );
            y += 1;
            let mark = if self.active_only { "[x]" } else { "[ ]" };
            let txt = format!("{mark} Yalnız etkin (active) alan adları   örn. desen *.com.tr");
            let st = if self.focus == SFocus::Active {
                t.focus()
            } else {
                t.base()
            };
            put(f, inner, y, Line::from(Span::styled(txt.clone(), st)));
            hits.add(
                Rect::new(inner.x, inner.y + y, 40.min(inner.width), 1),
                2,
                HitTarget::Toggle(POP_CASE),
            );
            y += 1;
            put(
                f,
                inner,
                y,
                Line::from(Span::styled(
                    self.result_text(),
                    if self.empty_selection() {
                        t.danger()
                    } else {
                        t.tok(Tok::Muted)
                    },
                )),
            );
            y += 1;
            put(
                f,
                inner,
                y,
                Line::from(Span::styled(
                    "ℹ Koşullar, kuralın çalıştığı alan adının kendi kayıtlarına bakar.",
                    t.tok(Tok::Muted),
                )),
            );
        }
        match self.focus {
            SFocus::Ok => paint_focus(f, t, hits, P_OK, "Tamam"),
            SFocus::Cancel => paint_focus(f, t, hits, P_CANCEL, "Vazgeç"),
            _ => {}
        }
    }
}

fn split(s: &str) -> Vec<String> {
    s.split(',')
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .collect()
}
