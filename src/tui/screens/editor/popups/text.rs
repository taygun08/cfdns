//! Metin + öneri penceresi (katman 2, ortada): ad, tip, değer (koşul), seçim (eylem), yeni değer,
//! TTL, öncelik, not, kural adı ve İş alanları.
//!
//! - Tuşlar metin alanına gider (`in_text`). Açılışta alan önerilen değerle dolu gelir ve
//!   **seçili** sayılır: ilk yazılan karakter eski değeri değiştirir; `Enter` öneriyi kabul eder.
//! - `↑↓` öneri listesinde gezer: değer pencerelerinde seçileni alana yazar; yeni değer
//!   penceresinde yer tutucuyu vurgular, `Enter` imlecin olduğu yere ekler.
//! - Listede olmayan her değer yazılabilir; liste yalnızca öneridir. Hatalı değerde de Tamam
//!   basılabilir (parça `✗` gösterir).
//! - Tab sırası: metin → karşılaştırma → harf duyarlılığı → liste → Tamam → Vazgeç.

use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::{
    ok_cancel, paint_focus, put, PopResult, POP_CASE, POP_LIST, POP_MODES, POP_TEXT, P_CANCEL,
    P_OK, P_STARFIX,
};
use crate::job::{is_wildcard_misuse, wildcard_misuse_text, MatchExpr, MatchMode};
use crate::tui::action::Action;
use crate::tui::draft::{ChipId, JobField};
use crate::tui::hit::{ButtonId, HitMap, HitTarget};
use crate::tui::input::TextInput;
use crate::tui::text::rule_text::mode_label;
use crate::tui::theme::{BorderKind, Theme, Tok};
use crate::tui::widgets::check_list::ListCursor;
use crate::tui::widgets::field::render_input;
use crate::tui::widgets::list::{self, Entry};
use crate::tui::widgets::popup::{self, Place, PopupSpec};
use crate::tui::widgets::width_of;

/// Karşılaştırma türleri (pencere sırası).
pub const MODES: [MatchMode; 5] = [
    MatchMode::Exact,
    MatchMode::Prefix,
    MatchMode::Contains,
    MatchMode::Regex,
    MatchMode::Any,
];

fn mode_desc(m: MatchMode) -> &'static str {
    match m {
        MatchMode::Exact => "birebir aynı (önerilen)",
        MatchMode::Prefix => "örn. v=spf1",
        MatchMode::Contains => "değerin herhangi bir yerinde",
        MatchMode::Regex => "regex, ileri düzey",
        MatchMode::Any => "değeri ne olursa olsun",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextKind {
    /// Kayıt adı (koşul ya da eylem).
    Name,
    Type,
    /// Koşul değeri (karşılaştırma + değer + harf).
    Value,
    /// Eylem seçimi / "hangisi" (karşılaştırma + değer + harf).
    Select,
    /// Yeni değer (yer tutucu listesi).
    Content,
    /// Düz metin (TTL, öncelik, not, kural adı, İş alanları).
    Plain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextTarget {
    Chip {
        rule: usize,
        chip: ChipId,
    },
    Job(JobField),
    RuleName(usize),
    /// Canlı deneme: denenecek alan adları (okunmuş kayıtlar içinden; boş = kapsamın tümü).
    LiveZones,
}

/// Tam/başla/içer kipinde yalnızca `*` yazılınca (`*` burada joker değil) tek tuşla (F2)
/// uygulanacak düzeltme: karşılaştırma türü + değer ve düğme etiketi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StarFix {
    pub mode: MatchMode,
    pub value: String,
    /// `"v=DMARC1" ile başlayan`, `her değer`, `herhangi`.
    pub label: String,
}

/// Öneri satırı.
#[derive(Debug, Clone, Default)]
pub struct Sugg {
    pub value: String,
    pub label: String,
    pub detail: String,
    /// Seçilince karşılaştırma türü de değişir (seçim/değer pencereleri).
    pub mode: Option<MatchMode>,
    /// Bölüm başlığı (seçilemez).
    pub header: bool,
    /// Soluk (kullanılamaz; nedeni `detail`'de) — yine de eklenebilir.
    pub muted: bool,
    /// Seçilince pencere bu düğmeyle kapanır (`[ Kayıtları oku… ]`, `Listeden seç…`).
    pub button: Option<ButtonId>,
}

impl Sugg {
    pub fn value(v: impl Into<String>, detail: impl Into<String>) -> Self {
        let v = v.into();
        Sugg {
            label: v.clone(),
            value: v,
            detail: detail.into(),
            ..Default::default()
        }
    }
    pub fn header(t: impl Into<String>) -> Self {
        Sugg {
            label: t.into(),
            header: true,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TFocus {
    Text,
    Modes,
    Case,
    List,
    Ok,
    Cancel,
}

#[derive(Debug, Clone)]
pub struct TextPop {
    pub target: TextTarget,
    pub title: String,
    pub kind: TextKind,
    pub label: String,
    pub input: TextInput,
    /// Açılış değeri seçili: ilk karakter yerine yazar.
    pub fresh: bool,
    pub mode: MatchMode,
    pub case: bool,
    pub sugg: Vec<Sugg>,
    pub cur: ListCursor,
    /// Liste `{` tuşuyla açıldı (seçilen yer tutucu yazılan `{`'nin yerine geçer).
    pub brace_open: bool,
    /// Kullanıcı listede gezindi (yeni değer: Enter ekler).
    pub picked: bool,
    pub focus: TFocus,
    pub lead: Vec<String>,
    /// Alanın sağındaki durum (`✓ IPv4`).
    pub status: Option<(bool, String)>,
    /// Ekranın her çizimde yazdığı canlı satırlar (`Anlamı:`, `→ x için: …`).
    pub preview: Vec<String>,
    /// Yer tutucu listeden `{match.*}` eklendi (Tamam'da "her kayıt için" önerilir).
    pub inserted_match: bool,
    /// Gösterilecek en çok öneri satırı.
    pub max_sugg: u16,
    /// Değer/"hangisi" penceresinde yalnızca `*` yazılınca F2'nin uygulayacağı düzeltme
    /// (pencere açılırken bağlamdan kurulur; `None`: öneri yok, yalnız uyarı).
    pub star_fix: Option<StarFix>,
    /// Öneri yokken uyarının ikinci satırı (örn. DEĞİŞTİR/SİL'de "her kayıt" yok).
    pub star_hint: String,
}

impl TextPop {
    pub fn new(target: TextTarget, kind: TextKind, title: impl Into<String>, value: &str) -> Self {
        TextPop {
            target,
            title: title.into(),
            kind,
            label: String::new(),
            input: TextInput::new(value),
            fresh: !value.is_empty(),
            mode: MatchMode::Exact,
            case: false,
            sugg: vec![],
            cur: ListCursor::default(),
            brace_open: false,
            picked: false,
            focus: TFocus::Text,
            lead: vec![],
            status: None,
            preview: vec![],
            inserted_match: false,
            max_sugg: 9,
            star_fix: None,
            star_hint: String::new(),
        }
    }

    /// Şu anki değer + karşılaştırma `*` tuzağı mı? (Yalnız değer/"hangisi" pencerelerinde; ad
    /// alanlarında `*` "her ad" demektir ve dokunulmaz.)
    pub fn star_trap(&self) -> bool {
        self.has_modes()
            && is_wildcard_misuse(&MatchExpr {
                mode: self.mode,
                value: self.input.value().to_string(),
                case_sensitive: self.case,
            })
    }

    /// `*` tuzağının pencere içi uyarı satırları (boş: tuzak yok).
    pub fn star_warning(&self) -> Vec<String> {
        if !self.star_trap() {
            return vec![];
        }
        let m = MatchExpr {
            mode: self.mode,
            value: self.input.value().to_string(),
            case_sensitive: self.case,
        };
        let second = match &self.star_fix {
            Some(f) => format!("  Her kaydı mı kastettiniz? [ F2: {} ]", f.label),
            None if !self.star_hint.is_empty() => format!("  {}", self.star_hint),
            None => "  Her kaydı kastettiyseniz \"fark etmez\" seçin.".into(),
        };
        vec![format!("⚠ {}", wildcard_misuse_text(&m)), second]
    }

    /// `star_warning` satırlarının pencere iç genişliğine (`width`) sarılmış hali. `[ F2: … ]`
    /// düğmeli satır bölünmez (tıklama alanı tek satırda kalır).
    pub fn star_lines(&self, width: u16) -> Vec<String> {
        let w = usize::from(width.max(8));
        let mut out = vec![];
        for (i, l) in self.star_warning().into_iter().enumerate() {
            if i == 1 && self.star_fix.is_some() {
                out.push(l);
                continue;
            }
            match l.strip_prefix("⚠ ") {
                // İlk satır: devam satırları "⚠ " kadar içeriden.
                Some(body) => {
                    for (j, part) in crate::tui::text::wrap_text(body, w - 2)
                        .into_iter()
                        .enumerate()
                    {
                        out.push(if j == 0 {
                            format!("⚠ {part}")
                        } else {
                            format!("  {part}")
                        });
                    }
                }
                None => out.extend(crate::tui::text::wrap_text(&l, w)),
            }
        }
        out
    }

    /// F2 / düğme: `*` tuzağını önerilen seçime çevirir. Uygulandıysa `true`.
    pub fn apply_star_fix(&mut self) -> bool {
        if !self.star_trap() {
            return false;
        }
        let Some(f) = self.star_fix.clone() else {
            return false;
        };
        self.mode = f.mode;
        self.input.set(&f.value);
        self.fresh = !f.value.is_empty();
        self.picked = false;
        self.focus = TFocus::Text;
        true
    }

    fn has_modes(&self) -> bool {
        matches!(self.kind, TextKind::Value | TextKind::Select)
    }

    pub fn in_text(&self) -> bool {
        self.focus == TFocus::Text
    }

    fn order(&self) -> Vec<TFocus> {
        let mut v = vec![TFocus::Text];
        if self.has_modes() {
            v.push(TFocus::Modes);
            v.push(TFocus::Case);
        }
        if self.sugg.iter().any(|s| !s.header) {
            v.push(TFocus::List);
        }
        v.push(TFocus::Ok);
        v.push(TFocus::Cancel);
        v
    }

    fn cycle(&mut self, fwd: bool) {
        let o = self.order();
        let i = o.iter().position(|f| *f == self.focus).unwrap_or(0);
        let n = o.len();
        self.focus = o[if fwd { (i + 1) % n } else { (i + n - 1) % n }];
        if self.focus == TFocus::List && self.sugg.get(self.cur.cursor).is_none_or(|s| s.header) {
            self.step_list(1);
        }
    }

    /// Alandaki değerle aynı öneri satırı (değer pencerelerinde; açılışta imleç orada durur).
    fn matching(&self) -> Option<usize> {
        if self.kind == TextKind::Content {
            return None;
        }
        let v = self.input.value().trim();
        self.sugg
            .iter()
            .position(|s| !s.header && s.button.is_none() && s.value == v)
    }

    /// Öneri imlecini başlıkları atlayarak taşır.
    fn step_list(&mut self, d: isize) {
        let n = self.sugg.len();
        if n == 0 || self.sugg.iter().all(|s| s.header) {
            return;
        }
        let mut i = if self.picked || self.focus == TFocus::List {
            self.cur.cursor as isize
        } else if let Some(m) = self.matching() {
            // İlk ↓ mevcut değerin bir sonrakine geçer (boşa gitmez).
            m as isize
        } else if d > 0 {
            -1
        } else {
            n as isize
        };
        loop {
            i += d;
            if i < 0 || i >= n as isize {
                return;
            }
            if !self.sugg[i as usize].header {
                break;
            }
        }
        self.cur.cursor = i as usize;
        self.cur.ensure_visible();
        self.picked = true;
        if self.kind != TextKind::Content {
            self.take_sugg();
        }
    }

    /// Seçili öneriyi alana yazar (değer pencereleri).
    fn take_sugg(&mut self) {
        if let Some(s) = self.sugg.get(self.cur.cursor) {
            if s.header || s.button.is_some() {
                return;
            }
            self.input.set(&s.value);
            self.fresh = true;
            if let Some(m) = s.mode {
                self.mode = m;
            }
        }
    }

    /// Seçili yer tutucuyu imlece ekler (yeni değer penceresi).
    /// `{` tuşu: odak yer tutucu listesindeki ilk seçeneğe geçer. Liste yoksa `false`.
    pub fn open_placeholders(&mut self) -> bool {
        let Some(i) = self
            .sugg
            .iter()
            .position(|s| !s.header && s.value.starts_with('{'))
        else {
            return false;
        };
        self.cur.cursor = i;
        self.cur.ensure_visible();
        self.focus = TFocus::List;
        self.picked = true;
        true
    }

    fn insert_sugg(&mut self) {
        if let Some(s) = self.sugg.get(self.cur.cursor) {
            if s.header {
                return;
            }
            if self.fresh {
                self.fresh = false;
            }
            // `{` ile açılan listeden seçim: yazılan `{` yer tutucunun parçası olur.
            if std::mem::take(&mut self.brace_open) && s.value.starts_with('{') {
                let c = self.input.cursor();
                if c > 0 && self.input.value().chars().nth(c - 1) == Some('{') {
                    self.input.handle_key(crossterm::event::KeyEvent::new(
                        crossterm::event::KeyCode::Backspace,
                        crossterm::event::KeyModifiers::NONE,
                    ));
                }
            }
            self.input.insert_str(&s.value);
            if s.value.starts_with("{match.") {
                self.inserted_match = true;
            }
        }
        self.picked = false;
    }

    fn selected_button(&self) -> Option<ButtonId> {
        if !self.picked && self.focus != TFocus::List {
            return None;
        }
        self.sugg.get(self.cur.cursor).and_then(|s| s.button)
    }

    pub fn handle(&mut self, act: &Action) -> PopResult {
        // "Secili" gorunumu `self.fresh`'ten cizilir; TextInput'un kendi secim mantigi burada
        // kullanilmaz (cift silme olmasin).
        self.input.fresh = false;
        match act {
            Action::Press(b) if *b == P_OK => return PopResult::Done,
            Action::Press(b) if *b == P_STARFIX => {
                self.apply_star_fix();
                return PopResult::Stay;
            }
            Action::FKey(2) => {
                self.apply_star_fix();
                return PopResult::Stay;
            }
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
            } if *id == POP_TEXT => {
                self.focus = TFocus::Text;
                self.fresh = false;
                return PopResult::Stay;
            }
            Action::Click {
                target: HitTarget::Row { list, index },
                repeat,
            } if *list == POP_LIST => {
                if self.sugg.get(*index).is_none_or(|s| s.header) {
                    return PopResult::Stay;
                }
                let again = *repeat && self.cur.cursor == *index && self.picked;
                self.cur.cursor = *index;
                self.picked = true;
                if let Some(b) = self.sugg[*index].button {
                    return PopResult::Button(b);
                }
                if self.kind == TextKind::Content {
                    self.insert_sugg();
                    return PopResult::Stay;
                }
                self.take_sugg();
                return if again {
                    PopResult::Done
                } else {
                    PopResult::Stay
                };
            }
            Action::Click {
                target: HitTarget::Row { list, index },
                ..
            } if *list == POP_MODES => {
                if let Some(m) = MODES.get(*index) {
                    self.mode = *m;
                    self.focus = TFocus::Modes;
                }
                return PopResult::Stay;
            }
            Action::Click {
                target: HitTarget::Toggle(id),
                ..
            } if *id == POP_CASE => {
                self.case = !self.case;
                self.focus = TFocus::Case;
                return PopResult::Stay;
            }
            Action::Scroll { .. } => {
                let n = self.sugg.len();
                self.cur.handle(act, POP_LIST, n);
                return PopResult::Stay;
            }
            _ => {}
        }
        match self.focus {
            TFocus::Text => match act {
                Action::Activate => {
                    if let Some(b) = self.selected_button() {
                        return PopResult::Button(b);
                    }
                    if self.kind == TextKind::Content && self.picked {
                        self.insert_sugg();
                        return PopResult::Stay;
                    }
                    PopResult::Done
                }
                Action::Up => {
                    self.step_list(-1);
                    PopResult::Stay
                }
                Action::Down => {
                    self.step_list(1);
                    PopResult::Stay
                }
                Action::Input(k) => {
                    use crossterm::event::KeyCode;
                    if self.fresh {
                        if let KeyCode::Char(_) = k.code {
                            self.input.clear();
                        }
                        self.fresh = false;
                    }
                    self.input.handle_key(*k);
                    if self.kind != TextKind::Content {
                        self.picked = false;
                    }
                    // `{`: yeni değer penceresinde odak yer tutucu listesine geçer (§3.10).
                    // Yazmayı sürdürmek listeden çıkarır (`{zone}` elle de yazılabilir);
                    // listeden seçilen yer tutucu yazılan `{`'nin yerine geçer.
                    if self.kind == TextKind::Content && k.code == KeyCode::Char('{') {
                        self.brace_open = self.open_placeholders();
                    }
                    PopResult::Stay
                }
                Action::Paste(s) => {
                    if self.fresh {
                        self.input.clear();
                        self.fresh = false;
                    }
                    self.input.paste(s);
                    PopResult::Stay
                }
                _ => PopResult::Stay,
            },
            TFocus::Modes => match act {
                Action::Up | Action::Left => {
                    let i = MODES.iter().position(|m| *m == self.mode).unwrap_or(0);
                    self.mode = MODES[(i + MODES.len() - 1) % MODES.len()];
                    PopResult::Stay
                }
                Action::Down | Action::Right => {
                    let i = MODES.iter().position(|m| *m == self.mode).unwrap_or(0);
                    self.mode = MODES[(i + 1) % MODES.len()];
                    PopResult::Stay
                }
                Action::Activate => PopResult::Done,
                _ => PopResult::Stay,
            },
            TFocus::Case => match act {
                Action::Toggle => {
                    self.case = !self.case;
                    PopResult::Stay
                }
                Action::Activate => PopResult::Done,
                _ => PopResult::Stay,
            },
            TFocus::List => match act {
                // Listedeyken yazılan karakter (ve silme) metne gider: `{match.sub}` elle
                // yazılırken `{`'den sonraki harfler listeye takılmaz.
                Action::Input(k)
                    if matches!(
                        k.code,
                        crossterm::event::KeyCode::Char(_) | crossterm::event::KeyCode::Backspace
                    ) =>
                {
                    self.focus = TFocus::Text;
                    self.picked = false;
                    self.brace_open = false;
                    self.fresh = false;
                    self.input.handle_key(*k);
                    PopResult::Stay
                }
                Action::Up => {
                    self.step_list(-1);
                    PopResult::Stay
                }
                Action::Down => {
                    self.step_list(1);
                    PopResult::Stay
                }
                Action::Activate | Action::Toggle => {
                    if let Some(b) = self.selected_button() {
                        return PopResult::Button(b);
                    }
                    if self.kind == TextKind::Content {
                        self.picked = true;
                        self.insert_sugg();
                        self.focus = TFocus::Text;
                        return PopResult::Stay;
                    }
                    self.take_sugg();
                    PopResult::Done
                }
                _ => PopResult::Stay,
            },
            TFocus::Ok => match act {
                Action::Activate | Action::Toggle => PopResult::Done,
                Action::Left | Action::Right => {
                    self.focus = TFocus::Cancel;
                    PopResult::Stay
                }
                _ => PopResult::Stay,
            },
            TFocus::Cancel => match act {
                Action::Activate | Action::Toggle => PopResult::Cancel,
                Action::Left | Action::Right => {
                    self.focus = TFocus::Ok;
                    PopResult::Stay
                }
                _ => PopResult::Stay,
            },
        }
    }

    /// Pencere boyutu (genişlik, yükseklik) — `render` ile aynı hesap.
    pub fn size(&self, area: Rect) -> (u16, u16) {
        let wide = area.width >= 110;
        let w: u16 = if wide { 90 } else { 76 };
        let sugg_n = (self.sugg.len() as u16).min(self.max_sugg);
        let modes_h = if self.has_modes() { 6 } else { 0 };
        let case_h = u16::from(self.has_modes());
        // İç genişlik: kenarlık + 1 boşluk dolgu (her yanda).
        let star_h = self.star_lines(w.saturating_sub(4)).len() as u16;
        let want = 2
            + self.lead.len() as u16
            + modes_h
            + 1
            + case_h
            + star_h
            + sugg_n
            + self.preview.len() as u16;
        (w, want.min(if wide { 24 } else { area.height }))
    }

    pub fn render(&mut self, f: &mut Frame, area: Rect, t: &Theme, hits: &mut HitMap) {
        let (w, h) = self.size(area);
        let case_h = u16::from(self.has_modes());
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
        for l in &self.lead {
            put(
                f,
                inner,
                y,
                Line::from(Span::styled(l.clone(), t.tok(Tok::Muted))),
            );
            y += 1;
        }
        // Kalan yükseklik: öneri listesi önizleme satırlarından sonra kısalır.
        let star = self.star_lines(inner.width);
        let star_h = star.len() as u16;
        let fixed_after = 1 + case_h + star_h + self.preview.len() as u16;
        if self.has_modes() {
            put(f, inner, y, Line::raw("Nasıl karşılaştırılsın?"));
            y += 1;
            let entries: Vec<Entry> = MODES
                .iter()
                .map(|m| {
                    let l = mode_label(*m);
                    Entry::new(Line::from(vec![
                        Span::raw(format!("{l:<16}")),
                        Span::styled(mode_desc(*m), t.tok(Tok::Muted)),
                    ]))
                })
                .collect();
            let mut mc = ListCursor {
                cursor: MODES.iter().position(|m| *m == self.mode).unwrap_or(0),
                ..Default::default()
            };
            let modes_active = self.focus == TFocus::Modes;
            let ma = Rect::new(
                inner.x,
                inner.y + y,
                inner.width,
                5.min(inner.height.saturating_sub(y)),
            );
            list::list_with(
                f,
                ma,
                t,
                hits,
                2,
                POP_MODES,
                &entries,
                &mut mc,
                modes_active,
                modes_active,
            );
            y += ma.height;
        }
        // Metin alanı
        if y < inner.height {
            let label = if self.label.is_empty() {
                String::new()
            } else {
                format!("{} ", self.label)
            };
            let lw = width_of(&label);
            put(f, inner, y, Line::raw(label));
            let status_w = self
                .status
                .as_ref()
                .map(|(_, s)| width_of(s) + 3)
                .unwrap_or(0);
            let fw = inner.width.saturating_sub(lw + 4 + status_w).max(8);
            let fa = Rect::new(inner.x + lw, inner.y + y, inner.width.saturating_sub(lw), 1);
            self.input.fresh = self.fresh;
            let total = render_input(
                f,
                fa,
                t,
                hits,
                2,
                POP_TEXT,
                &self.input,
                fw,
                self.focus == TFocus::Text,
                true,
            );
            if let Some((ok, s)) = &self.status {
                let g = if *ok { t.g.ok } else { t.g.err };
                let st = if *ok { t.ok() } else { t.danger() };
                f.buffer_mut().set_span(
                    fa.x + total + 1,
                    fa.y,
                    &Span::styled(format!("{g} {s}"), st),
                    status_w,
                );
            }
            y += 1;
        }
        if self.has_modes() && y < inner.height {
            let mark = if self.case { "[x]" } else { "[ ]" };
            let st = if self.focus == TFocus::Case {
                t.focus()
            } else {
                t.base()
            };
            let txt = format!("{mark} Büyük/küçük harf ayrımı yap");
            put(f, inner, y, Line::from(Span::styled(txt.clone(), st)));
            hits.add(
                Rect::new(inner.x, inner.y + y, width_of(&txt), 1),
                2,
                HitTarget::Toggle(POP_CASE),
            );
            y += 1;
        }
        // `*` tuzağı: alanın hemen altında uyarı + [ F2: … ] düğmesi (tıklanabilir).
        for (i, l) in star.iter().enumerate() {
            if y >= inner.height {
                break;
            }
            let l = if i == 0 {
                l.replacen('⚠', t.g.warn, 1)
            } else {
                l.clone()
            };
            put(f, inner, y, Line::from(Span::styled(l.clone(), t.warn())));
            if self.star_fix.is_some() {
                if let Some(bx) = l.find("[ F2") {
                    let x = width_of(&l[..bx]);
                    let bw = width_of(&l[bx..]);
                    hits.add(
                        Rect::new(
                            inner.x + x,
                            inner.y + y,
                            bw.min(inner.width.saturating_sub(x)),
                            1,
                        ),
                        2,
                        HitTarget::Button(P_STARFIX),
                    );
                }
            }
            y += 1;
        }
        // Öneriler
        let room = inner
            .height
            .saturating_sub(y + fixed_after.saturating_sub(1 + case_h + star_h));
        if !self.sugg.is_empty() && room > 0 {
            let lw = self
                .sugg
                .iter()
                .filter(|s| !s.header)
                .map(|s| width_of(&s.label))
                .max()
                .unwrap_or(0)
                .min(inner.width / 2) as usize;
            let entries: Vec<Entry> = self
                .sugg
                .iter()
                .map(|s| {
                    if s.header {
                        return Entry::new(Line::from(Span::styled(
                            format!("── {} ──", s.label),
                            t.tok(Tok::Muted),
                        )));
                    }
                    if s.detail.is_empty() {
                        let st = if s.button.is_some() {
                            t.tok(Tok::Accent)
                        } else {
                            t.base()
                        };
                        return Entry::new(Line::from(Span::styled(s.label.clone(), st)));
                    }
                    let lab = crate::tui::text::truncate(&s.label, lw.max(4));
                    let pad = lw.saturating_sub(lab.chars().count()) + 2;
                    let st = if s.muted { t.tok(Tok::Muted) } else { t.base() };
                    Entry::new(Line::from(vec![
                        Span::styled(lab, st),
                        Span::raw(" ".repeat(pad)),
                        Span::styled(s.detail.clone(), t.tok(Tok::Muted)),
                    ]))
                })
                .collect();
            let la = Rect::new(
                inner.x,
                inner.y + y,
                inner.width,
                room.min(self.sugg.len() as u16),
            );
            // İmleç başlıkta durmaz (seçim yokken ilk seçilebilir satır gösterilir).
            if self.sugg.get(self.cur.cursor).is_some_and(|s| s.header) {
                if let Some(i) = self.sugg.iter().position(|s| !s.header) {
                    self.cur.cursor = i;
                }
            }
            // Seçim yokken imleç mevcut değerin satırında (soluk `›`); ↑↓ ile seçilince `▶`.
            if !self.picked && self.focus != TFocus::List {
                if let Some(m) = self.matching() {
                    // Kaydırmayı liste yapar (başlık satırı görünür kalır).
                    self.cur.cursor = m;
                }
            }
            let mut cur = self.cur;
            let active = self.focus == TFocus::List || self.picked;
            list::list_with(
                f,
                la,
                t,
                hits,
                2,
                POP_LIST,
                &entries,
                &mut cur,
                self.focus == TFocus::List
                    || (self.picked
                        && self.focus == TFocus::Text
                        && self.kind == TextKind::Content),
                active,
            );
            self.cur.offset = cur.offset;
            self.cur.view_h = cur.view_h;
            y += la.height;
        }
        for l in &self.preview {
            if y >= inner.height {
                break;
            }
            put(
                f,
                inner,
                y,
                Line::from(Span::styled(l.clone(), t.tok(Tok::Muted))),
            );
            y += 1;
        }
        match self.focus {
            TFocus::Ok => paint_focus(f, t, hits, P_OK, "Tamam"),
            TFocus::Cancel => paint_focus(f, t, hits, P_CANCEL, "Vazgeç"),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn key(c: char) -> Action {
        Action::Input(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE))
    }

    #[test]
    fn fresh_value_replaced_by_first_char_and_list_writes() {
        let mut p = TextPop::new(TextTarget::Job(JobField::Name), TextKind::Type, "Tip", "A");
        p.sugg = vec![Sugg::value("A", ""), Sugg::value("TXT", "")];
        for c in "TXT".chars() {
            p.handle(&key(c));
        }
        assert_eq!(p.input.value(), "TXT");
        p.handle(&Action::Up);
        assert_eq!(p.input.value(), "A");
        assert_eq!(p.handle(&Action::Activate), PopResult::Done);
    }

    /// Açılışta liste imleci mevcut değerde durur: ilk ↓ bir sonraki öneriye geçer (boşa gitmez).
    #[test]
    fn first_down_moves_past_current_value() {
        let mut p = TextPop::new(TextTarget::Job(JobField::Name), TextKind::Name, "Ad", "@");
        p.sugg = vec![
            Sugg::header("Öneriler"),
            Sugg::value("@", ""),
            Sugg::value("*", ""),
            Sugg::value("www", ""),
        ];
        p.handle(&Action::Down);
        assert_eq!(p.input.value(), "*");
        p.handle(&Action::Down);
        assert_eq!(p.input.value(), "www");
    }

    #[test]
    fn content_list_inserts_placeholder_at_cursor() {
        let mut p = TextPop::new(
            TextTarget::Job(JobField::Name),
            TextKind::Content,
            "Yeni değer",
            "",
        );
        p.sugg = vec![Sugg::value("{zone}", ""), Sugg::value("{match.sub}", "")];
        for c in "a=".chars() {
            p.handle(&key(c));
        }
        p.handle(&Action::Down);
        p.handle(&Action::Down);
        assert_eq!(p.input.value(), "a=", "gezinmek yazmaz");
        assert_eq!(p.handle(&Action::Activate), PopResult::Stay);
        assert_eq!(p.input.value(), "a={match.sub}");
        assert!(p.inserted_match);
        assert_eq!(p.handle(&Action::Activate), PopResult::Done);
    }

    #[test]
    fn brace_opens_placeholder_list_typing_continues() {
        let mut p = TextPop::new(
            TextTarget::Job(JobField::Name),
            TextKind::Content,
            "Yeni değer",
            "",
        );
        p.sugg = vec![
            Sugg::header("Yer tutucular"),
            Sugg::value("{zone}", ""),
            Sugg::value("{match.sub}", ""),
        ];
        p.handle(&key('x'));
        p.handle(&key('{'));
        assert_eq!(p.focus, TFocus::List, "{{ listeyi açar");
        assert_eq!(p.cur.cursor, 1);
        p.handle(&Action::Down);
        assert_eq!(p.handle(&Action::Activate), PopResult::Stay);
        assert_eq!(
            p.input.value(),
            "x{match.sub}",
            "seçim yazılan {{'nin yerine geçer"
        );
        assert_eq!(p.focus, TFocus::Text);
        // Elle yazmak da çalışır: `{` sonrası harfler metne gider
        for c in " {zone}".chars() {
            p.handle(&key(c));
        }
        assert_eq!(p.input.value(), "x{match.sub} {zone}");
        assert_eq!(p.focus, TFocus::Text);
    }
}
