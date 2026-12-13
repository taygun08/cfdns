//! Test yardimcilari (yalniz `cfg(test)`). Tum ekran testleri kullanir.
//!
//! - `test_app()` / `test_tui()` : ornek hesapli uygulama, ana menude
//! - `push(&mut Tui, Target)`    : hedefi ac (shell kurallariyla)
//! - `render(&mut Tui, w, h)`    : TestBackend ile ciz, tamponu dondur
//! - `text(&Buffer)`, `row(&Buffer, n)`
//! - `key(&mut Tui, KeyCode)`, `ch(&mut Tui, char)`, `click_label(&mut Tui, "[ Uygula")`
//! - `bg(&mut Tui, BgMsg)`
//! - `assert_invariants(&mut Tui)` : her ekran icin zorunlu degismezler (§8)
//! - `ProbeScreen`               : aldigi eylemleri kaydeden deneme ekrani

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::Terminal;

use super::action::{Action, Nav, Target};
use super::app::{App, BgMsg};
use super::hit::{ButtonId, FieldId, HitMap, HitTarget, ListId};
use super::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use super::shell::Tui;
use super::theme::Glyphs;
use super::widgets::button_bar::button_text;
use super::TuiOptions;
use crate::config::{AccountProfile, Config};

/// Tek hesapli (`ornek`, env `CF_TOKEN_ORNEK`) uygulama. Gunluk klasoru var olmayan bir yol.
pub fn test_app() -> App {
    let mut cfg = Config {
        log_dir: Some(PathBuf::from("/nonexistent/cfdns-test-logs")),
        ..Default::default()
    };
    cfg.accounts.insert(
        "ornek".into(),
        AccountProfile {
            api_token_env: Some("CF_TOKEN_ORNEK".into()),
            ..Default::default()
        },
    );
    let (mut app, _rx) = App::new(TuiOptions {
        config: cfg,
        config_path: PathBuf::from("/nonexistent/cfdns/config.toml"),
        job_path: None,
        profile: None,
    });
    app.ascii = false;
    app.mouse_enabled = true;
    app
}

/// `test_app` + secili hesap, ana menude.
pub fn test_tui() -> Tui {
    let mut app = test_app();
    app.profile = Some("ornek".into());
    Tui::new(app, None)
}

pub fn push(t: &mut Tui, target: Target) {
    t.apply_nav(Nav::Push(target), true);
}

pub fn render(t: &mut Tui, w: u16, h: u16) -> Buffer {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| t.draw(f)).unwrap();
    term.backend().buffer().clone()
}

pub fn row(b: &Buffer, y: u16) -> String {
    (0..b.area.width)
        .map(|x| b[(x, y)].symbol().to_string())
        .collect()
}

pub fn text(b: &Buffer) -> String {
    (0..b.area.height)
        .map(|y| row(b, y))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn key_ev(code: KeyCode, m: KeyModifiers) -> KeyEvent {
    KeyEvent::new_with_kind(code, m, KeyEventKind::Press)
}

pub fn key(t: &mut Tui, code: KeyCode) {
    t.on_key(key_ev(code, KeyModifiers::NONE));
}

pub fn ch(t: &mut Tui, c: char) {
    key(t, KeyCode::Char(c));
}

pub fn ctrl(t: &mut Tui, c: char) {
    t.on_key(key_ev(KeyCode::Char(c), KeyModifiers::CONTROL));
}

pub fn mouse(t: &mut Tui, kind: MouseEventKind, x: u16, y: u16) -> bool {
    t.on_mouse(MouseEvent {
        kind,
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    })
}

/// Tamponda metni bulur (ilk eslesme): (x, y).
pub fn find(b: &Buffer, needle: &str) -> Option<(u16, u16)> {
    for y in 0..b.area.height {
        let r = row(b, y);
        if let Some(i) = r.find(needle) {
            return Some((r[..i].chars().count() as u16, y));
        }
    }
    None
}

/// 80x24 cizer, etiketi bulur ve ortasina Down+Up gonderir. Donus: bulundu mu.
pub fn click_label(t: &mut Tui, label: &str) -> bool {
    let b = render(t, 80, 24);
    let Some((x, y)) = find(&b, label) else {
        return false;
    };
    let x = x + (label.chars().count() as u16 / 2);
    mouse(t, MouseEventKind::Down(MouseButton::Left), x, y);
    mouse(t, MouseEventKind::Up(MouseButton::Left), x, y);
    true
}

pub fn bg(t: &mut Tui, m: BgMsg) {
    t.on_bg(m);
}

fn stack_ids(t: &Tui) -> Vec<ScreenId> {
    t.stack.iter().map(|s| s.id()).collect()
}

/// Her ekran icin zorunlu degismezler (spesifikasyon §8):
/// 1) 80x24 panik yok, satir 2'de guvenlik cumlesi; 2) dugme etiketleri satir 23'te tam;
/// 3) etkin dugme ↔ HitMap `Button`; 3b) en fazla bir odak paneli (`┏`);
/// 4) gizli kisayol yok (`buttons() ∪ inline_buttons()`); 5) ASCII kipinde Unicode simge yok.
pub fn assert_invariants(t: &mut Tui) {
    let b = render(t, 80, 24);
    let all = text(&b);
    let step = row(&b, 1);
    let keywords = [
        "değişmez",
        "DEĞİŞTİRİR",
        "değiştirmez",
        "DEĞİŞİYOR",
        "yazılır",
        "değişmedi",
        "İşlem bitti",
    ];
    assert!(
        keywords.iter().any(|k| step.contains(k)),
        "satir 2'de guvenlik cumlesi yok: {step}\n{all}"
    );
    // 1b) aciklama satirlari (3-4) 80 sutuna sigar (kesik cumle yok)
    if let Some(sc) = t.stack.last() {
        for (i, l) in sc.info(&t.app).iter().enumerate() {
            // 1. satira " ℹ " (3), 2. satira " " (1) eklenir.
            let max = if i == 0 { 77 } else { 79 };
            assert!(
                crate::tui::widgets::width_of(l) <= max,
                "aciklama satiri 80 sutuna sigmiyor ({}): {l}",
                crate::tui::widgets::width_of(l)
            );
        }
    }
    // 2) etiketler
    let buttons: Vec<ButtonSpec> = t
        .stack
        .last()
        .map(|s| s.buttons(&t.app))
        .unwrap_or_default();
    let bar = row(&b, 22);
    for bs in &buttons {
        let lbl = button_text(bs, &Glyphs::UNICODE);
        assert!(bar.contains(&lbl), "dugme kesik/gorunmuyor: {lbl}\n{bar}");
    }
    // 3) HitMap
    if t.modal.is_none() {
        for bs in buttons.iter().filter(|b| b.enabled) {
            assert!(
                t.hits.find(&HitTarget::Button(bs.id)).is_some(),
                "HitMap'te dugme yok: {:?}",
                bs.id
            );
        }
        for id in t.hits.buttons(0) {
            assert!(
                buttons.iter().any(|b| b.id == id),
                "HitMap dugmesi ButtonSpec'te yok: {id:?}"
            );
        }
    }
    // 3b) ekranda en fazla bir odak paneli (Thick kenar)
    let thick = all.matches('┏').count();
    assert!(thick <= 1, "birden fazla odak paneli ({thick}):\n{all}");
    // 4) gizli kisayol yok (`buttons() ∪ inline_buttons()`)
    let inline: Vec<ButtonSpec> = t
        .stack
        .last()
        .map(|s| s.inline_buttons(&t.app))
        .unwrap_or_default();
    if t.modal.is_none() && !t.stack.last().is_some_and(|s| s.focus_in_text()) {
        let keys: Vec<char> = ('a'..='z').chain(['+', '-', '/']).collect();
        for c in keys {
            let has = buttons
                .iter()
                .chain(inline.iter())
                .any(|b| b.key == Some(c.to_ascii_uppercase()));
            if has {
                continue;
            }
            let before = (stack_ids(t), t.modal_id());
            ch(t, c);
            let after = (stack_ids(t), t.modal_id());
            assert_eq!(
                before, after,
                "'{c}' tusu gorunur dugmesi olmadan durum degistirdi"
            );
        }
    }
    // 5) ASCII
    let prev = t.app.ascii;
    t.app.ascii = true;
    let b = render(t, 80, 24);
    let s = text(&b);
    for g in super::theme::UNICODE_SYMBOLS.chars() {
        assert!(!s.contains(g), "ASCII kipinde '{g}' var:\n{s}");
    }
    t.app.ascii = prev;
}

/// Aldigi eylemleri kaydeden deneme ekrani: 3 satirlik liste (`probe.list`), bir metin alani
/// (`probe.field`), dugmeler: [Tamam (primary)] [Sil (key D, devre disi)] [Geri].
pub struct ProbeScreen {
    pub log: Arc<Mutex<Vec<Action>>>,
    pub unsaved: Option<String>,
    pub blocks: Option<String>,
    pub in_text: bool,
}

impl ProbeScreen {
    pub fn new() -> (Self, Arc<Mutex<Vec<Action>>>) {
        let log = Arc::new(Mutex::new(vec![]));
        (
            ProbeScreen {
                log: log.clone(),
                unsaved: None,
                blocks: None,
                in_text: false,
            },
            log,
        )
    }
}

impl Screen for ProbeScreen {
    fn id(&self) -> ScreenId {
        ScreenId::Records
    }
    fn step(&self, _app: &App) -> StepLine {
        StepLine::from_menu("Deneme", Safety::NoChange)
    }
    fn info(&self, _app: &App) -> [String; 2] {
        ["Deneme ekranı.".into(), "→ Şimdi: deneyin.".into()]
    }
    fn buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        vec![
            ButtonSpec::new("ok", "Tamam").primary(),
            ButtonSpec::new("del", "Sil")
                .key('D')
                .enabled_if(false, "Önce seçin"),
            ButtonSpec::new("back", "Geri"),
        ]
    }
    fn focus_in_text(&self) -> bool {
        self.in_text
    }
    fn render(&mut self, f: &mut ratatui::Frame, area: Rect, _app: &App, hits: &mut HitMap) {
        for i in 0..3u16 {
            let r = Rect::new(area.x, area.y + i, 20, 1);
            f.buffer_mut()
                .set_line(r.x, r.y, &Line::raw(format!("  satır {i}")), 20);
            hits.add(
                r,
                0,
                HitTarget::Row {
                    list: ListId("probe.list"),
                    index: i as usize,
                },
            );
        }
        hits.add(
            Rect::new(area.x, area.y + 4, 20, 1),
            0,
            HitTarget::Field(FieldId("probe.field")),
        );
        f.buffer_mut()
            .set_line(area.x, area.y + 4, &Line::raw("[ alan ]"), 20);
    }
    fn on_action(&mut self, act: &Action, _app: &mut App) -> Nav {
        self.log.lock().unwrap().push(act.clone());
        match act {
            Action::Press(ButtonId("back")) => Nav::Pop,
            Action::Press(_) | Action::Click { .. } | Action::Scroll { .. } => Nav::Stay,
            Action::Paste(_) | Action::Input(_) | Action::ModalAnswer { .. } => Nav::Stay,
            Action::FocusEnter { .. } => Nav::Stay,
            Action::Tick => Nav::Stay,
            _ => Nav::Ignored,
        }
    }
    fn on_bg(&mut self, _msg: &BgMsg, _app: &mut App) -> Nav {
        // Arka plan mesaji geldigini isaretle
        self.log.lock().unwrap().push(Action::ModalAnswer {
            modal: "bg",
            button: ButtonId("bg"),
        });
        Nav::Stay
    }
    fn unsaved(&self, _app: &App) -> Option<String> {
        self.unsaved.clone()
    }
    fn blocks_back(&self, _app: &App) -> Option<String> {
        self.blocks.clone()
    }
}

/// Bilesen katalogu: v2 bilesenlerinin HEPSINI kullanan ornek ekran (ekranlar icin
/// referans; shell cerceve testleri de bunu kullanir). Akis adimi 2 (`StepLine::flow`),
/// kenar dugmeleri (`inline_buttons`), baglam (`context`), sekme satiri, odak paneli + gomulu
/// sekmeler + cumle, tablo + kenar kaydirma cubugu, ince ilerleme, `Wide`'da yan panel (liste +
/// anahtar-deger), parca tikinda katman 1 penceresi (`Place::Below`, disari tik kapatir).
pub struct CatalogScreen {
    pub log: Arc<Mutex<Vec<Action>>>,
    /// Son `render`'daki icerik alani.
    pub area: Arc<Mutex<Rect>>,
    pub safety: Safety,
    pub rollback: bool,
    pub sub: Option<&'static str>,
    pub table: super::widgets::check_list::ListCursor,
    pub menu: super::widgets::check_list::ListCursor,
    /// Acik parca penceresi (parca indeksi).
    pub popup: Option<usize>,
    pub chip_focus: usize,
}

/// `CatalogScreen` kimlikleri.
pub mod catalog_ids {
    use crate::tui::hit::{ButtonId, FieldId, ListId};
    pub const SENT: FieldId = FieldId("cat.sent");
    pub const TABLE: ListId = ListId("cat.table");
    pub const RULES: ListId = ListId("cat.rules");
    pub const VIEWS: ListId = ListId("cat.views");
    pub const MENU: ListId = ListId("cat.menu");
    pub const COND: ButtonId = ButtonId("cat.cond");
    pub const COPY: ButtonId = ButtonId("cat.copy");
    pub const DEL: ButtonId = ButtonId("cat.del");
    pub const FIX: ButtonId = ButtonId("cat.fix");
}

/// `CatalogScreen::new` donusu: (ekran, eylem gunlugu, son icerik alani).
pub type Catalog = (CatalogScreen, Arc<Mutex<Vec<Action>>>, Arc<Mutex<Rect>>);

impl CatalogScreen {
    pub fn new() -> Catalog {
        let log = Arc::new(Mutex::new(vec![]));
        let area = Arc::new(Mutex::new(Rect::default()));
        (
            CatalogScreen {
                log: log.clone(),
                area: area.clone(),
                safety: Safety::NoChange,
                rollback: false,
                sub: None,
                table: Default::default(),
                menu: Default::default(),
                popup: None,
                chip_focus: 0,
            },
            log,
            area,
        )
    }

    fn inline(&self) -> Vec<ButtonSpec> {
        use catalog_ids::*;
        vec![
            ButtonSpec {
                id: COND,
                ..ButtonSpec::new("", "+ Koşul").key('K')
            },
            ButtonSpec {
                id: COPY,
                ..ButtonSpec::new("", "Kopyala")
                    .key('C')
                    .enabled_if(false, "Kopyalanacak kural yok")
            },
            ButtonSpec {
                id: DEL,
                ..ButtonSpec::new("", "Sil")
            },
        ]
    }

    pub fn pieces(&self) -> Vec<super::widgets::sentence::Piece> {
        use super::widgets::sentence::{ChipState, Piece};
        let chip = |i: usize, s: &str| Piece::Chip {
            index: i,
            text: s.into(),
            state: if self.chip_focus == i {
                ChipState::Focus
            } else {
                ChipState::Normal
            },
        };
        vec![
            Piece::Word("EĞER".into()),
            chip(0, "her alan adında"),
            Piece::Break,
            Piece::Word("K1".into()),
            Piece::Indent(5),
            chip(1, "@"),
            Piece::Word("adlı".into()),
            chip(2, "A"),
            Piece::Word("kayıtlarından".into()),
            chip(3, "en az biri"),
            chip(4, "tam olarak 203.0.113.10"),
            Piece::Word("ise".into()),
            Piece::Break,
            Piece::Indent(0),
            Piece::Word("İSE".into()),
            Piece::Indent(5),
            Piece::Word("E1".into()),
            chip(5, "AYARLA"),
            chip(6, "@"),
            Piece::Word("adlı".into()),
            chip(7, "TXT"),
            Piece::Word("kaydı".into()),
            Piece::Chip {
                index: 8,
                text: "seçin".into(),
                state: ChipState::Empty,
            },
            Piece::ErrorLine("✗ TXT'de \"hangisi\" seçilmeli.".into()),
            Piece::FixBtn {
                id: catalog_ids::FIX,
                label: "Öneri: \"v=spf1\" ile başlayan".into(),
            },
        ]
    }

    fn table_rows(&self) -> Vec<Vec<Line<'static>>> {
        (0..12)
            .map(|i| {
                vec![
                    Line::raw(format!("alan{i}.com.tr")),
                    Line::raw("A @"),
                    Line::raw(format!("{}", 1 + i % 3)),
                    Line::raw("203.0.113.10 → 198.51.100.20"),
                ]
            })
            .collect()
    }
}

impl Screen for CatalogScreen {
    fn id(&self) -> ScreenId {
        ScreenId::Preview
    }
    fn step(&self, _app: &App) -> StepLine {
        let s = StepLine::flow(2, self.safety.clone()).rollback(self.rollback);
        match self.sub {
            Some(x) => s.sub(x),
            None => s,
        }
    }
    fn info(&self, _app: &App) -> [String; 2] {
        [
            "Bileşen kataloğu: panel, tablo, sekme, cümle, ilerleme.".into(),
            "→ Şimdi: bir parçaya tıklayın ya da tabloda gezinin.".into(),
        ]
    }
    fn buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        vec![
            ButtonSpec::new("cat.ok", "Önizle").key('P').primary(),
            ButtonSpec::new("cat.back", "Geri"),
        ]
    }
    fn inline_buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        self.inline()
    }
    fn context(&self, _app: &App) -> Option<String> {
        Some("Kural 2/3 · E1".into())
    }
    fn render(&mut self, f: &mut ratatui::Frame, area: Rect, app: &App, hits: &mut HitMap) {
        use super::theme::BorderKind;
        use super::widgets::{gauge, kv, list, panel, popup, scrollbar, sentence, table, tabs};
        use catalog_ids::*;
        use ratatui::layout::{Constraint, Layout};
        *self.area.lock().unwrap() = area;
        let t = super::modals::theme_of(app);
        let wide = super::widgets::size_class(f.area()) == super::widgets::SizeClass::Wide;
        let (main, side) = if wide {
            let [m, s] =
                Layout::horizontal([Constraint::Fill(1), Constraint::Length(34)]).areas(area);
            (m, Some(s))
        } else {
            (area, None)
        };
        let [strip, sent_a, table_a, g_a] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(8),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(main);
        tabs::render_row(
            f,
            strip,
            &t,
            hits,
            0,
            &tabs::BorderTabs::new(
                RULES,
                vec![
                    "İş".into(),
                    "● 1 A taşıma ✓".into(),
                    "● 2 A'ya göre SPF ✗1".into(),
                    "○ 3 MX yoksa".into(),
                ],
                2,
            )
            .focused(false),
        );
        let inline = self.inline();
        let pieces = self.pieces();
        let inner = panel::render(
            f,
            sent_a,
            &t,
            hits,
            0,
            &panel::Panel::new("● 2 · A'ya göre SPF")
                // Pencere acikken odak pencerede: ekranda tek odak paneli.
                .focused(self.popup.is_none())
                .tabs(tabs::BorderTabs::new(
                    VIEWS,
                    vec![
                        "Cümle".into(),
                        "Tablo".into(),
                        "Canlı".into(),
                        "TOML".into(),
                    ],
                    0,
                ))
                .bottom(&inline)
                .bottom_right(super::widgets::badge::validity(&t, 1)),
        );
        let laid = sentence::layout(&pieces, inner.width);
        sentence::render(f, inner, &t, hits, 0, SENT, &pieces, &laid, 0);
        const COLS: [table::Column; 4] = [
            table::Column::new("Alan adı", Constraint::Length(14)),
            table::Column::new("Kayıt", Constraint::Length(6)),
            table::Column::new("Kural", Constraint::Length(5)),
            table::Column::new("Not", Constraint::Fill(1)),
        ];
        let rows = self.table_rows();
        let n = rows.len();
        let tin = panel::render(f, table_a, &t, hits, 0, &panel::Panel::new("Değişecekler"));
        table::render(
            f,
            tin,
            &t,
            hits,
            0,
            &table::TableSpec {
                list: TABLE,
                columns: &COLS,
                rows,
                check: Some((0..n).map(|i| Some(i % 4 != 0)).collect()),
                focused: false,
                scrollbar: table::ScrollbarAt::Border(table_a),
                empty: Some("Değişiklik yok."),
                ..Default::default()
            },
            &mut self.table,
        );
        let pos = scrollbar::position_text(n, self.table.offset, self.table.view_h);
        panel::bottom_right(f, table_a, Line::raw(pos));
        gauge::line(f, g_a, &t, 34, 66, "alan adı okundu");
        if let Some(side) = side {
            let [la, ka] =
                Layout::vertical([Constraint::Fill(1), Constraint::Length(5)]).areas(side);
            let li = panel::render(f, la, &t, hits, 0, &panel::Panel::new("Başlangıç noktası"));
            let items: Vec<list::Entry> = ["Boş kural", "A kaydı IP'sini değiştir", "Çapraz kural"]
                .iter()
                .map(|s| list::Entry::new(*s).desc("Her parçayı siz seçersiniz"))
                .collect();
            list::list(f, li, &t, hits, 0, MENU, &items, &mut self.menu, false);
            let ki = panel::render(f, ka, &t, hits, 0, &panel::Panel::new("Hesap özeti"));
            let lines = kv::kv_lines(&t, &[("Hesap", "ornek".into()), ("Alan adı", "66".into())]);
            for (i, l) in lines.iter().enumerate().take(ki.height as usize) {
                f.buffer_mut().set_line(ki.x, ki.y + i as u16, l, ki.width);
            }
        }
        if let Some(ci) = self.popup {
            let anchor = laid
                .chip_rect(ci)
                .map(|r| Rect::new(inner.x + r.x, inner.y + r.y, r.width, 1))
                .unwrap_or(inner);
            let pin = popup::render(
                f,
                f.area(),
                &t,
                hits,
                1,
                &popup::PopupSpec {
                    title: "Nicelik",
                    w: 40,
                    h: 6,
                    kind: BorderKind::Focus,
                    place: popup::Place::Below(anchor),
                    ..Default::default()
                },
            );
            f.buffer_mut().set_line(
                pin.x,
                pin.y,
                &Line::raw("en az biri / hepsi / hiçbiri"),
                pin.width,
            );
        }
    }
    fn on_action(&mut self, act: &Action, _app: &mut App) -> Nav {
        use catalog_ids::*;
        self.log.lock().unwrap().push(act.clone());
        match act {
            Action::Press(ButtonId("cat.back")) => Nav::Pop,
            Action::Click {
                target: HitTarget::Chip { group, index },
                ..
            } if *group == SENT => {
                self.chip_focus = *index;
                self.popup = Some(*index);
                Nav::Stay
            }
            Action::Click {
                target: HitTarget::Outside,
                ..
            } => {
                self.popup = None;
                Nav::Stay
            }
            Action::Scroll { target, .. } if *target == Some(TABLE.scroll_id()) => {
                self.table.handle(act, TABLE, 12);
                Nav::Stay
            }
            Action::Press(_) | Action::Click { .. } | Action::Scroll { .. } => Nav::Stay,
            Action::FocusEnter { .. } | Action::Tick | Action::Input(_) => Nav::Stay,
            _ => Nav::Ignored,
        }
    }
}
