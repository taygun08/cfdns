//! Y1 — Yardım ve sözlük (v2 §4.14): solda "Konular" listesi, sağda kaydırılabilir metin
//! paneli (kaydırma çubuğu + konum). Metinler `text/help_texts.rs`'tedir (`page(ScreenId)`,
//! `tab(HelpTab)`); "Ayarlar" konusu burada canlı üretilir.
//!
//! Odak: konu listesi (↑↓ konu) ya da metin (Tab ile geçilir; ↑↓ kaydırır). ←→ her zaman konu
//! değiştirir, PgUp/PgDn her zaman metni kaydırır.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::Line;
use ratatui::Frame;

use super::accounts::kit::{content_focus, scroll_action, scroll_body};
use crate::tui::action::Action;
use crate::tui::action::Nav;
use crate::tui::app::App;
use crate::tui::hit::{ButtonId, HitMap, HitTarget, ListId, ScrollId};
use crate::tui::modals::theme_of;
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::text::help_texts;
use crate::tui::text::wrap_text;
use crate::tui::widgets::check_list::{ListCursor, ListEvent};
use crate::tui::widgets::list::{self, Entry};
use crate::tui::widgets::{panel, size_class, tabs, SizeClass};

/// Yardım konuları (başlıklar birebir).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpTab {
    ThisScreen,
    Rules,
    Pieces,
    Patterns,
    Placeholders,
    Glossary,
    Keys,
    Safety,
    Faq,
    Settings,
}

impl HelpTab {
    pub const ALL: [HelpTab; 10] = [
        HelpTab::ThisScreen,
        HelpTab::Rules,
        HelpTab::Pieces,
        HelpTab::Patterns,
        HelpTab::Placeholders,
        HelpTab::Glossary,
        HelpTab::Keys,
        HelpTab::Safety,
        HelpTab::Faq,
        HelpTab::Settings,
    ];
    pub fn title(self) -> &'static str {
        match self {
            HelpTab::ThisScreen => "Bu ekran",
            HelpTab::Rules => "Kurallar",
            HelpTab::Pieces => "Parçalar",
            HelpTab::Patterns => "Desenler",
            HelpTab::Placeholders => "Yer tutucular",
            HelpTab::Glossary => "Sözlük",
            HelpTab::Keys => "Tuşlar ve fare",
            HelpTab::Safety => "Güvenlik",
            HelpTab::Faq => "Sık sorulanlar",
            HelpTab::Settings => "Ayarlar",
        }
    }
}

/// "Bu ekran" sekmesinin sayfası.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpPage {
    /// Panel başlığı (ornek: "Önizleme ekranı").
    pub title: String,
    pub body: String,
}

const TOPICS: ListId = ListId("help.topics");
const SCROLL: ScrollId = ScrollId("help.body");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HFocus {
    Topics,
    Body,
}

pub struct Help {
    for_screen: ScreenId,
    tab: usize,
    scroll: usize,
    view_h: usize,
    total: usize,
    cur: ListCursor,
    focus: HFocus,
}

impl Help {
    pub fn new(for_screen: ScreenId) -> Self {
        Help {
            for_screen,
            tab: 0,
            scroll: 0,
            view_h: 1,
            total: 0,
            cur: ListCursor::default(),
            focus: HFocus::Topics,
        }
    }

    pub fn tab(&self) -> HelpTab {
        HelpTab::ALL[self.tab]
    }

    pub fn scroll(&self) -> usize {
        self.scroll
    }

    /// (panel başlığı, gövde)
    fn content(&self, app: &App) -> (String, String) {
        match self.tab() {
            HelpTab::ThisScreen => {
                let p = help_texts::page(self.for_screen);
                (format!("Bu ekran: {}", p.title), p.body)
            }
            HelpTab::Settings => ("Ayarlar (salt okunur)".into(), settings_text(app)),
            t => (t.title().into(), help_texts::tab(t).to_string()),
        }
    }

    fn set_tab(&mut self, i: usize) {
        self.tab = i % HelpTab::ALL.len();
        self.cur.cursor = self.tab;
        self.scroll = 0;
    }

    fn scroll_by(&mut self, d: isize) {
        let max = self.total.saturating_sub(self.view_h);
        self.scroll = (self.scroll as isize + d).clamp(0, max as isize) as usize;
    }
}

/// Ayarlar sekmesi: config yolu, gunluk klasoru, is klasorleri, eszamanli istek, API adresi,
/// surum, fare, ASCII kipi.
pub fn settings_text(app: &App) -> String {
    let root = app.config.log_root();
    let dirs: Vec<String> = crate::tui::app::job_dirs(&app.config_path)
        .iter()
        .map(|d| d.display().to_string())
        .collect();
    let api = match crate::cf::api_base_override() {
        Some(b) => format!("TEST SUNUCUSU: {b} ({} ayarlı)", crate::cf::API_BASE_ENV),
        None => "Cloudflare (varsayılan)".into(),
    };
    format!(
        "Ayar dosyası      : {}\n  (--config ya da {} ile değiştirilebilir)\n\
         Günlük klasörü    : {}\n\
         Değişiklik günlüğü: {}\n\
         İş klasörleri     : {}\n\
         Eşzamanlı istek   : {}\n\
         API adresi        : {api}\n\
         Sürüm             : {}\n\
         Fare              : {}\n\
         ASCII kipi        : {}\n\
         Göreli dosya yolları çalışma klasörüne göredir: {}",
        app.config_path.display(),
        crate::config::CONFIG_ENV,
        root.display(),
        crate::journal::changes_log_path(&root).display(),
        dirs.join(", "),
        app.config.concurrency(),
        env!("CARGO_PKG_VERSION"),
        if app.mouse_enabled {
            "açık (--no-mouse ya da CFDNS_NO_MOUSE=1 ile kapatılır)"
        } else {
            "kapalı"
        },
        if app.ascii {
            "açık"
        } else {
            "kapalı (CFDNS_ASCII=1 ile açılır)"
        },
        std::env::current_dir()
            .map(|d| d.display().to_string())
            .unwrap_or_else(|_| "?".into()),
    )
}

impl Screen for Help {
    fn id(&self) -> ScreenId {
        ScreenId::Help
    }
    fn step(&self, _app: &App) -> StepLine {
        StepLine::new("Yardım", Safety::NoChange)
    }
    fn info(&self, _app: &App) -> [String; 2] {
        [
            "Soldan konu seçin; sağda okuyun. Esc ile kaldığınız yere dönersiniz.".into(),
            "→ \"Bu ekran\", yardımı açtığınız ekranı anlatır.".into(),
        ]
    }
    fn buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        vec![ButtonSpec::new("close", "Kapat").primary()]
    }
    fn key_hint(&self, _app: &App) -> Option<String> {
        Some(match self.focus {
            HFocus::Topics => " ↑↓ konu · Tab metne geç · PgUp/PgDn kaydır · Esc kapat".into(),
            HFocus::Body => " ↑↓ PgUp/PgDn kaydır · ←→ konu · Tab sonraki · Esc kapat".into(),
        })
    }
    fn context(&self, _app: &App) -> Option<String> {
        Some(format!("Konu {}/{}", self.tab + 1, HelpTab::ALL.len()))
    }
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        if area.height < 3 {
            return;
        }
        let t = theme_of(app);
        let lw = if size_class(f.area()) == SizeClass::Narrow {
            24
        } else {
            28
        };
        let [la, ba] =
            Layout::horizontal([Constraint::Length(lw), Constraint::Fill(1)]).areas(area);
        let cf = content_focus(app);
        // Konular
        let lin = panel::render(
            f,
            la,
            &t,
            hits,
            0,
            &panel::Panel::new("Konular").focused(cf && self.focus == HFocus::Topics),
        );
        let items: Vec<Entry> = HelpTab::ALL.iter().map(|h| Entry::new(h.title())).collect();
        self.cur.cursor = self.tab;
        list::list(
            f,
            lin,
            &t,
            hits,
            0,
            TOPICS,
            &items,
            &mut self.cur,
            cf && self.focus == HFocus::Topics,
        );
        // Metin
        let (title, body) = self.content(app);
        let bin = panel::render(
            f,
            ba,
            &t,
            hits,
            0,
            &panel::Panel::new(&title).focused(cf && self.focus == HFocus::Body),
        );
        let lines: Vec<Line> = wrap_text(&body, bin.width.saturating_sub(1) as usize)
            .into_iter()
            .map(Line::raw)
            .collect();
        let (total, view, scroll) = scroll_body(f, ba, bin, &t, hits, SCROLL, &lines, self.scroll);
        (self.total, self.view_h, self.scroll) = (total, view.max(1), scroll);
    }
    fn on_action(&mut self, act: &Action, _app: &mut App) -> Nav {
        let n = HelpTab::ALL.len();
        match act {
            Action::Left => self.set_tab(tabs::step(self.tab, n, false)),
            Action::Right => self.set_tab(tabs::step(self.tab, n, true)),
            Action::Click {
                target: HitTarget::Row { list, index },
                ..
            } if *list == TOPICS => {
                self.focus = HFocus::Topics;
                self.set_tab(*index);
            }
            Action::Scroll {
                target: Some(id), ..
            } if *id == TOPICS.scroll_id() => {
                let _ = self.cur.handle(act, TOPICS, n);
            }
            Action::Up | Action::Down | Action::Home | Action::End
                if self.focus == HFocus::Topics =>
            {
                if let ListEvent::Moved = self.cur.handle(act, TOPICS, n) {
                    let c = self.cur.cursor;
                    self.set_tab(c);
                }
            }
            Action::Toggle => self.scroll_by(self.view_h as isize),
            Action::FocusNext if self.focus == HFocus::Topics => self.focus = HFocus::Body,
            Action::FocusPrev if self.focus == HFocus::Body => self.focus = HFocus::Topics,
            Action::FocusNext | Action::FocusPrev => return Nav::Ignored,
            Action::FocusEnter { from_end } => {
                self.focus = if *from_end {
                    HFocus::Body
                } else {
                    HFocus::Topics
                };
            }
            Action::Press(ButtonId("close")) | Action::Back | Action::Activate => return Nav::Pop,
            Action::Tick => {}
            other => match scroll_action(other, self.scroll, self.total, self.view_h) {
                Some(s) => self.scroll = s,
                None => return Nav::Ignored,
            },
        }
        Nav::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::action::Target;
    use crate::tui::testkit::*;
    use crossterm::event::KeyCode;

    #[test]
    fn help_scrolls_and_switches_tabs() {
        let mut app = test_app();
        let mut h = Help::new(ScreenId::Menu);
        h.view_h = 5;
        h.total = 30;
        // Odak metinde: ↓ ve PgDn kaydırır
        h.on_action(&Action::FocusNext, &mut app);
        h.on_action(&Action::Down, &mut app);
        h.on_action(&Action::PageDown, &mut app);
        assert_eq!(h.scroll(), 6);
        h.on_action(
            &Action::Scroll {
                target: None,
                lines: 100,
            },
            &mut app,
        );
        assert_eq!(h.scroll(), 25);
        h.on_action(&Action::Right, &mut app);
        assert_eq!(h.tab(), HelpTab::Rules);
        assert_eq!(h.scroll(), 0);
        h.on_action(&Action::Left, &mut app);
        h.on_action(&Action::Left, &mut app);
        assert_eq!(h.tab(), HelpTab::Settings);
        // Odak konularda: ↓ konu değiştirir
        h.on_action(&Action::FocusPrev, &mut app);
        h.on_action(&Action::Home, &mut app);
        assert_eq!(h.tab(), HelpTab::ThisScreen);
        h.on_action(&Action::Down, &mut app);
        assert_eq!(h.tab(), HelpTab::Rules);
        assert!(settings_text(&app).contains("Ayar dosyası"));
        assert!(matches!(h.on_action(&Action::Back, &mut app), Nav::Pop));
    }

    /// Y1 v2: konu listesi + metin paneli, kaydırma çubuğu ve konum; yeni konular; 80x24 ve
    /// 120x40; fareyle konu seçimi.
    #[test]
    fn y1_topics_and_scrollbar() {
        let mut t = test_tui();
        push(
            &mut t,
            Target::Help {
                for_screen: ScreenId::Menu,
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("┏▶ Konular"), "{s}");
        assert!(s.contains("▶ Bu ekran"), "{s}");
        for topic in [
            "Kurallar",
            "Parçalar",
            "Desenler",
            "Yer tutucular",
            "Sözlük",
            "Ayarlar",
        ] {
            assert!(s.contains(topic), "{topic}\n{s}");
        }
        assert!(s.contains("╭ Bu ekran: Ana menü"), "{s}");
        assert!(
            s.contains("▲") && s.contains(" / "),
            "uzun metinde kaydırma\n{s}"
        );
        assert_invariants(&mut t);
        assert!(click_label(&mut t, "Yer tutucular"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("{match.sub}"), "{s}");
        assert!(s.contains("{zone}"), "{s}");
        key(&mut t, KeyCode::Up);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("╭ Desenler"), "{s}");
        assert!(s.contains("*.mail"), "{s}");
        let big = text(&render(&mut t, 120, 40));
        assert!(big.contains("Desenler"), "{big}");
        assert!(big.contains("[*]"), "{big}");
        // Tab → metin odakta: ↓ kaydırır (konu değişmez)
        key(&mut t, KeyCode::Tab);
        key(&mut t, KeyCode::Down);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("┏▶ Desenler"), "{s}");
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
    }
}
