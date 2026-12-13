//! M — Ana menu (v2 gorunumu, §4.2): numarali secenekler (1-6) odak panelinde `List` olarak,
//! altinda "Nasıl çalışır" ve "Son işlem" panelleri; `Wide` sinifinda sagda "Hesap özeti".
//! Davranis v1 ile aynidir: 1-6 dogrudan acar, tek tik acar, Q/Esc cikis.

use std::time::Instant;

use crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::accounts::kit::{content_focus, put_lines};
use crate::journal::{self, RunSummary};
use crate::tui::action::{Action, EditorStart, Nav, Prefill, RecordsPrefill, StartPoint, Target};
use crate::tui::app::App;
use crate::tui::hit::{ButtonId, HitMap, HitTarget, ListId};
use crate::tui::modals::theme_of;
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::text::fmt_time_tr;
use crate::tui::text::journal_text::{job_display_name, run_result_short, run_state, RunState};
use crate::tui::theme::{Theme, Tok};
use crate::tui::widgets::button_bar::render_inline;
use crate::tui::widgets::check_list::ListCursor;
use crate::tui::widgets::list::{self, Entry};
use crate::tui::widgets::{panel, size_class, width_of, SizeClass};

/// (baslik, aciklama)
pub const ITEMS: [(&str, &str); 6] = [
    (
        "Yeni iş: kural yaz",
        "EĞER … İSE … kuralları; şablon isteğe bağlı",
    ),
    ("Kayıtlı işlerim", "Açın, önizleyin ya da düzenleyin"),
    ("Alan adlarım", "Durumlar ve e-posta (MX) sunucuları"),
    ("DNS kaydı ara", "Tüm alan adlarında bulur; değiştirmez"),
    (
        "Geçmiş ve geri alma",
        "Yapılanları görün; gerekirse geri alın",
    ),
    (
        "Cloudflare hesapları",
        "Ekle, test et, çalışılacak hesabı seç",
    ),
];

const MENU: ListId = ListId("menu.items");
/// Seçenek satırları basma semantiğiyle (bas-bırak) açılır: `HitTarget::Inline`.
const ITEM_IDS: [&str; 6] = ["menu.1", "menu.2", "menu.3", "menu.4", "menu.5", "menu.6"];
/// Baslik sutunu genisligi (aciklamalar hizali baslar).
const TITLE_W: usize = 22;

pub struct Menu {
    pub cursor: usize,
    list: ListCursor,
    last_run: Option<RunSummary>,
    /// Son 3 islem (Wide: "Hesap özeti").
    recent: Vec<RunSummary>,
    loaded_at: Option<Instant>,
}

impl Default for Menu {
    fn default() -> Self {
        Self::new()
    }
}

impl Menu {
    pub fn new() -> Self {
        Menu {
            cursor: 0,
            list: ListCursor::default(),
            last_run: None,
            recent: vec![],
            loaded_at: None,
        }
    }

    /// Secenegin hedefi (1-6 → 0-5).
    pub fn target(i: usize) -> Target {
        match i {
            0 => Target::Editor(EditorStart::New {
                start: StartPoint::Blank,
                prefill: Prefill::default(),
            }),
            1 => Target::Jobs { select: None },
            2 => Target::Zones,
            3 => Target::Records {
                prefill: RecordsPrefill::default(),
            },
            4 => Target::History {
                select_run: None,
                log_tab: false,
            },
            _ => Target::Accounts,
        }
    }

    fn open(&mut self, i: usize) -> Nav {
        self.cursor = i.min(5);
        Nav::Push(Self::target(self.cursor))
    }

    fn refresh(&mut self, app: &App) {
        let root = app.config.log_root();
        let runs: Vec<RunSummary> = journal::list_runs(&root)
            .ok()
            .unwrap_or_default()
            .into_iter()
            .take(3)
            .map(|mut r| {
                // Durdurulan işlemde başlatılmayanlar "başarısız" sayılmaz.
                let c = crate::tui::text::journal_text::cancelled_in_run(&root, &r);
                r.failed -= c;
                r
            })
            .collect();
        self.last_run = runs.first().cloned();
        self.recent = runs;
        self.loaded_at = Some(Instant::now());
    }

    fn entries(&self, app: &App, t: &Theme) -> Vec<Entry<'static>> {
        let no_profile = app.profile.is_none();
        ITEMS
            .iter()
            .enumerate()
            .map(|(i, (title, desc))| {
                // Uyarı yalnız gerçekten hesap isteyen seçeneklerde (Geçmiş, Kayıtlı işlerim
                // yerel dosyadan okunur; hesap sormaz).
                let d = if no_profile && Self::target(i).needs_account() {
                    Span::styled(format!("{} Önce bir hesap seçin (6)", t.g.warn), t.warn())
                } else {
                    Span::styled(desc.to_string(), t.tok(Tok::Muted))
                };
                Entry::new(Line::from(vec![
                    Span::raw(format!("{}  ", i + 1)),
                    Span::styled(format!("{title:<TITLE_W$}"), t.bold()),
                    d,
                ]))
            })
            .collect()
    }

    /// "Son işlem" satiri: (metin, stil, dugme etiketi, dugme kimligi).
    fn last_line(
        &self,
        t: &Theme,
    ) -> Option<(String, ratatui::style::Style, &'static str, &'static str)> {
        let r = self.last_run.as_ref()?;
        let g = t.g;
        if r.finished_at.is_none() {
            return Some((
                format!(
                    "{} Yarım kalmış işlem: {} · {}   ",
                    g.warn,
                    job_display_name(&r.job_name),
                    fmt_time_tr(&r.started_at)
                ),
                t.warn(),
                "İncele",
                "last.inspect",
            ));
        }
        Some((
            format!(
                "{} Son işlem: {} · {} · {} başarılı, {} hata  ",
                if r.failed > 0 { g.warn } else { g.ok },
                job_display_name(&r.job_name),
                fmt_time_tr(&r.started_at),
                r.ok,
                r.failed
            ),
            t.base(),
            "Geçmişte göster",
            "last.show",
        ))
    }

    fn draw_last(&self, f: &mut Frame, area: Rect, t: &Theme, hits: &mut HitMap) {
        let Some((text, st, label, id)) = self.last_line(t) else {
            return;
        };
        let w = area.width;
        // Düğme her zaman tam görünür: metin, düğmeye yer kalacak kadar kısaltılır.
        let btn_w = width_of(&format!("[ {label} ]")) + 1;
        let room = w.saturating_sub(btn_w);
        // Sığmazsa önce "Son işlem:" etiketi düşer, sonra metin kısaltılır.
        let text = if width_of(&text) > room {
            text.replacen(" Son işlem: ", " ", 1)
        } else {
            text
        };
        let text = crate::tui::text::truncate(&text, room as usize);
        let tw = width_of(&text).min(w);
        f.buffer_mut()
            .set_line(area.x, area.y, &Line::styled(text, st), tw);
        render_inline(
            f,
            area.x + tw,
            area.y,
            w.saturating_sub(tw),
            t,
            hits,
            0,
            ButtonId(id),
            label,
            false,
            true,
        );
    }

    /// Wide: "Hesap özeti" satirlari (alan adi sayisi, son islemler, onbellek).
    fn summary_lines(&self, app: &App, t: &Theme) -> Vec<Line<'static>> {
        let mut v = vec![];
        let prof = app.profile.clone().unwrap_or_else(|| "(seçilmedi)".into());
        v.push(Line::from(vec![
            Span::styled("Hesap    : ", t.bold()),
            Span::raw(prof.clone()),
        ]));
        let zones = app
            .zone_cache
            .as_ref()
            .filter(|c| app.profile.as_deref() == Some(c.profile.as_str()))
            .map(|c| {
                let pending = c.zones.iter().filter(|z| z.status != "active").count();
                if pending > 0 {
                    format!("{} ({pending} bekliyor)", c.zones.len())
                } else {
                    c.zones.len().to_string()
                }
            })
            .unwrap_or_else(|| "henüz okunmadı".into());
        v.push(Line::from(vec![
            Span::styled("Alan adı : ", t.bold()),
            Span::raw(zones),
        ]));
        let mx = match &app.mx_cache {
            Some(c) if app.profile.as_deref() == Some(c.profile.as_str()) => {
                format!("MX okundu ({} alan adı)", c.zones.len())
            }
            _ => "MX okunmadı".into(),
        };
        v.push(Line::from(vec![
            Span::styled("Önbellek : ", t.bold()),
            Span::raw(mx),
        ]));
        v.push(Line::raw(""));
        v.push(Line::styled("Son işlemler", t.bold()));
        if self.recent.is_empty() {
            v.push(Line::styled("Henüz işlem yok.", t.dim()));
        }
        for r in &self.recent {
            let st = match run_state(r) {
                RunState::Unfinished => t.warn(),
                RunState::Failed => t.danger(),
                _ => t.base(),
            };
            v.push(Line::styled(
                format!(
                    "{} · {}",
                    job_display_name(&r.job_name),
                    fmt_time_tr(&r.started_at)
                ),
                st,
            ));
            v.push(Line::styled(
                format!("  {}", run_result_short(r, t.g)),
                t.dim(),
            ));
        }
        v
    }
}

impl Screen for Menu {
    fn id(&self) -> ScreenId {
        ScreenId::Menu
    }
    fn step(&self, _app: &App) -> StepLine {
        StepLine::new("Ana menü", Safety::NoChange)
    }
    fn info(&self, _app: &App) -> [String; 2] {
        [
            "Cloudflare DNS kayıtlarını birçok alan adında aynı anda, güvenle değiştirir.".into(),
            "→ Şimdi: yapmak istediğinizi seçin (↑↓ ve Enter, 1-6 tuşu ya da fareyle).".into(),
        ]
    }
    fn buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        vec![
            ButtonSpec::new("open", "Aç").primary(),
            ButtonSpec::new("help", "Yardım (F1)"),
            ButtonSpec::new("quit", "Çıkış").key('Q'),
        ]
    }
    fn idle_message(&self, _app: &App) -> Option<String> {
        Some("Önce ÖNİZLERSİNİZ (hiçbir şey değişmez); onaylarsanız uygulanır.".into())
    }
    fn key_hint(&self, _app: &App) -> Option<String> {
        Some(" ↑↓ hareket · Enter seç · 1-6 doğrudan aç · Esc/Q çıkış · F1 yardım".into())
    }
    fn on_show(&mut self, app: &mut App) -> Nav {
        self.refresh(app);
        Nav::Stay
    }
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let t = theme_of(app);
        if self.loaded_at.is_none_or(|i| i.elapsed().as_secs() >= 5) {
            self.refresh(app);
        }
        let wide = size_class(f.area()) == SizeClass::Wide;
        let (main, side) = if wide {
            let [m, s] =
                Layout::horizontal([Constraint::Fill(1), Constraint::Length(38)]).areas(area);
            (m, Some(s))
        } else {
            (area, None)
        };
        let has_last = self.last_run.is_some();
        let [menu_a, how_a, last_a] = Layout::vertical([
            Constraint::Length(8),
            Constraint::Length(4),
            Constraint::Length(if has_last { 3 } else { 0 }),
        ])
        .areas(main);
        // Secenekler (odak paneli)
        let edge = [
            ButtonSpec::new("help", "? Yardım ve sözlük"),
            ButtonSpec::new("quit", "Q Çıkış"),
        ];
        let inner = panel::render(
            f,
            menu_a,
            &t,
            hits,
            0,
            &panel::Panel::new("Ne yapmak istersiniz?")
                .focused(content_focus(app))
                .bottom(&edge),
        );
        self.list.cursor = self.cursor;
        let items = self.entries(app, &t);
        list::list(
            f,
            inner,
            &t,
            hits,
            0,
            MENU,
            &items,
            &mut self.list,
            content_focus(app),
        );
        // Satırlar: tek tık (bas + aynı yerde bırak) açar — v1 gibi düğme isabeti.
        for (vis, i) in (self.list.offset..ITEMS.len())
            .take(inner.height as usize)
            .enumerate()
        {
            hits.add(
                Rect::new(inner.x, inner.y + vis as u16, inner.width, 1),
                0,
                HitTarget::Inline(ButtonId(ITEM_IDS[i])),
            );
        }
        // Nasil calisir
        if how_a.height >= 3 {
            let inner = panel::render(f, how_a, &t, hits, 0, &panel::Panel::new("Nasıl çalışır"));
            let arrow = if t.ascii { "-->" } else { "──▶" };
            let lines = [
                Line::from(vec![
                    Span::styled("1 Kural yaz", t.bold()),
                    Span::raw(format!(" {arrow} ")),
                    Span::styled("2 Önizle", t.bold()),
                    Span::raw(format!(" (değişmez) {arrow} ")),
                    Span::styled("3 \"evet\" ile onayla", t.bold()),
                    Span::raw(format!(" {arrow} ")),
                    Span::styled("4 Sonuç", t.bold()),
                ]),
                Line::raw("Her uygulama günlüğe yazılır; Geçmiş'ten önizleyerek geri alınabilir."),
            ];
            put_lines(f, inner, &lines);
        }
        // Son islem
        if has_last && last_a.height >= 3 {
            let inner = panel::render(f, last_a, &t, hits, 0, &panel::Panel::new("Son işlem"));
            self.draw_last(f, inner, &t, hits);
        }
        if let Some(side) = side {
            let inner = panel::render(f, side, &t, hits, 0, &panel::Panel::new("Hesap özeti"));
            put_lines(f, inner, &self.summary_lines(app, &t));
        }
    }
    fn on_action(&mut self, act: &Action, _app: &mut App) -> Nav {
        match act {
            Action::Up => {
                self.cursor = self.cursor.saturating_sub(1);
                Nav::Stay
            }
            Action::Down => {
                self.cursor = (self.cursor + 1).min(5);
                Nav::Stay
            }
            Action::Home => {
                self.cursor = 0;
                Nav::Stay
            }
            Action::End => {
                self.cursor = 5;
                Nav::Stay
            }
            Action::Activate | Action::Press(ButtonId("open")) => self.open(self.cursor),
            Action::Press(ButtonId(id)) if id.starts_with("menu.") => {
                let n: usize = id[5..].parse().unwrap_or(1);
                self.open(n.saturating_sub(1))
            }
            Action::Scroll { .. } => Nav::Stay,
            Action::Press(ButtonId("help")) => Nav::Push(Target::Help {
                for_screen: ScreenId::Menu,
            }),
            Action::Press(ButtonId("quit")) | Action::Back => Nav::Quit,
            Action::Press(ButtonId("last.show")) => match &self.last_run {
                Some(r) => Nav::Push(Target::RunDetail {
                    run_id: r.run_id.clone(),
                }),
                None => Nav::Stay,
            },
            Action::Press(ButtonId("last.inspect")) => Nav::Push(Target::History {
                select_run: self.last_run.as_ref().map(|r| r.run_id.clone()),
                log_tab: false,
            }),
            Action::Input(k) => match k.code {
                KeyCode::Char(c @ '1'..='6') => self.open(c as usize - '1' as usize),
                _ => Nav::Stay,
            },
            // Odak icerikte baslar (secenek listesi)
            Action::FocusEnter { .. } => Nav::Stay,
            Action::Tick => Nav::Stay,
            _ => Nav::Ignored,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::screens::history::tests::sample_history;
    use crate::tui::testkit::*;

    /// Gecmisi olan uygulama (menu ilk gosterimde gunlugu okur).
    fn tui_with_logs(dir: &std::path::Path) -> crate::tui::shell::Tui {
        let mut app = test_app();
        app.profile = Some("ornek".into());
        app.config.log_dir = Some(dir.to_path_buf());
        crate::tui::shell::Tui::new(app, None)
    }

    #[test]
    fn menu_v2_panels_80x24() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = tui_with_logs(dir.path());
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        // Odak paneli (Thick + ▶) ve secenekler
        assert!(s.contains("┏▶ Ne yapmak istersiniz?"), "{s}");
        assert!(s.contains("▶ 1  Yeni iş: kural yaz"), "{s}");
        assert!(
            s.contains("EĞER … İSE … kuralları; şablon isteğe bağlı"),
            "{s}"
        );
        assert!(s.contains("6  Cloudflare hesapları"), "{s}");
        assert!(s.contains("[? Yardım ve sözlük]"), "{s}");
        // Yardimci paneller (Rounded)
        assert!(s.contains("╭ Nasıl çalışır"), "{s}");
        assert!(s.contains("1 Kural yaz ──▶ 2 Önizle"), "{s}");
        assert!(s.contains("╭ Son işlem"), "{s}");
        assert!(s.contains("[ Geçmişte göster ]"), "{s}");
        // Satir butcesi: 17 satirlik icerik alanina sigar, mesaj/dugme/ipucu yerinde
        assert!(row(&b, 22).contains("[ Aç ]"), "{s}");
        assert_invariants(&mut t);
        // Tek tik acar
        assert!(click_label(&mut t, "Kayıtlı işlerim"));
        assert_eq!(t.top_id(), Some(ScreenId::Jobs));
    }

    #[test]
    fn menu_wide_shows_account_summary_120x40() {
        let dir = tempfile::tempdir().unwrap();
        sample_history(dir.path());
        let mut t = tui_with_logs(dir.path());
        let s = text(&render(&mut t, 120, 40));
        assert!(s.contains("Hesap özeti"), "{s}");
        assert!(s.contains("Hesap    : ornek"), "{s}");
        assert!(s.contains("Alan adı : henüz okunmadı"), "{s}");
        assert!(s.contains("Son işlemler"), "{s}");
        assert!(s.contains("dmarc-standart"), "{s}");
        assert!(s.contains("Yeni iş: kural yaz"), "{s}");
        // Yardim panel kenari dugmesi calisir
        assert!(s.contains("[? Yardım ve sözlük]"), "{s}");
    }
}
