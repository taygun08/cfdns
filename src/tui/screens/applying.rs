//! U1 — Uygulanıyor + W-DURDUR güvenli durdurma sorusu. Spesifikasyon v2 §4.11.
//!
//! Veri: `app.apply` (`ApplyState`); gen filtresi ve `Applied` sonrası gelen `ItemApplied`'ın
//! yok sayılması Core'dadır (`App::on_bg`). Uygulama sürerken Esc/Geri/Ana menü/hesap değiştirme
//! çalışmaz (`blocks_back`). Bitince otomatik U2 (`Nav::Replace(Target::Result)`); Y1 açıkken
//! biterse Y1 kapanınca (`on_show`). `quit_after_apply` ise U2 gösterilmeden çıkılır (Core).
//!
//! Görünüm: "İlerleme" paneli (`gauge`: ince çizgi; en az 30 satırda blok + sayı), "Yapılanlar"
//! tablosu (Durum · Alan adı · Kayıt · Kural · Sonuç; alt kenarda işlem no). W-DURDUR, DNS'i
//! durduran pencere olarak `BorderKind::Danger` (Double + `⚠`).

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::engine::{ItemKind, PlanItem};
use crate::job::Job;
use crate::tui::action::{Action, ModalKind, ModalResult, Nav, Target};
use crate::tui::app::{App, ApplyState, BgMsg};
use crate::tui::hit::{ButtonId, HitMap, ListId};
use crate::tui::modals::{theme_of, Dialog, DialogButton};
use crate::tui::screen::{ButtonSpec, Modal, Safety, Screen, ScreenId, StepLine};
use crate::tui::text::plan_text::{item_rule, result_done_tr, result_reason_tr};
use crate::tui::text::{item_record, kind_glyph, truncate};
use crate::tui::theme::{BorderKind, Theme};
use crate::tui::widgets::panel::{self, Panel};
use crate::tui::widgets::table::{self, Column, ListCursor, ScrollbarAt, TableSpec};
use crate::tui::widgets::{empty, gauge};

/// Esc/Geri engeli metni.
pub const BLOCK_MSG: &str = "Uygulama sürüyor — durdurmak için [ Güvenli durdur ].";

const LIST: ListId = ListId("u1.list");

/// U1/U2 sonuç tablosu sütunları (normal kip: Kural sütunu var).
pub(crate) const RESULT_COLS: [Column; 5] = [
    Column::new("Durum", Constraint::Length(5)),
    Column::new("Alan adı", Constraint::Length(16)),
    Column::new("Kayıt", Constraint::Length(13)),
    Column::new("Kural", Constraint::Length(5)),
    Column::new("Sonuç", Constraint::Fill(1)),
];
/// Geri alma kipinde Kural sütunu yok.
pub(crate) const RESULT_COLS_RB: [Column; 4] = [
    Column::new("Durum", Constraint::Length(5)),
    Column::new("Alan adı", Constraint::Length(16)),
    Column::new("Kayıt", Constraint::Length(13)),
    Column::new("Sonuç", Constraint::Fill(1)),
];

pub struct Applying {
    lc: ListCursor,
}

/// U1 — uygulanıyor.
pub fn new() -> Box<dyn Screen> {
    Box::new(Applying {
        lc: ListCursor::default(),
    })
}

/// U1/U2'de kural etiketleri için iş (geri almada yok).
pub(crate) fn apply_job(app: &App, a: &ApplyState) -> Option<Job> {
    if a.rollback_of.is_some() {
        None
    } else {
        app.effective_job_for(&a.plan.profile)
            .or_else(|| app.current_effective_job())
    }
}

/// Kayıt hücresi: `~ A @`.
fn record_cell(it: &PlanItem, ascii: bool) -> String {
    truncate(
        &format!("{} {}", kind_glyph(it.kind, ascii), item_record(it)),
        13,
    )
}

/// Kural hücresi: `1` (okunamayan alan adında `—`).
fn rule_cell(it: &PlanItem) -> String {
    if it.kind == ItemKind::Error {
        "—".into()
    } else {
        (item_rule(it) + 1).to_string()
    }
}

/// Tablonun iç genişliğinde "Sonuç" sütununa kalan genişlik (uzun nedenler `…` ile kısalır;
/// tam metin satırda Enter ile).
pub(crate) fn result_text_w(table_w: u16, rollback: bool) -> usize {
    let fixed: u16 = if rollback {
        5 + 16 + 13 + 3
    } else {
        5 + 16 + 13 + 5 + 4
    };
    table_w.saturating_sub(2 + fixed).max(8) as usize
}

/// Sonuç satırı hücreleri (U1/U2 ortak): Durum, Alan adı, Kayıt, (Kural), Sonuç.
/// `text_w`: Sonuç sütununun genişliği ([`result_text_w`]).
pub(crate) fn result_cells(
    a: &ApplyState,
    idx: usize,
    ok: bool,
    msg: &str,
    ascii: bool,
    text_w: usize,
) -> Vec<Line<'static>> {
    let (ok_g, err_g) = if ascii { ("OK", "X") } else { ("✓", "✗") };
    let glyph = if ok {
        ok_g
    } else if msg == crate::engine::CANCELLED_MSG {
        "—"
    } else {
        err_g
    };
    let Some(it) = a.plan.items.get(idx) else {
        return vec![
            Line::raw(glyph),
            Line::raw(format!("#{idx}")),
            Line::raw(""),
            Line::raw(""),
            Line::raw(truncate(&crate::tui::text::mask_secrets(msg), text_w)),
        ];
    };
    let verb = if ok {
        result_done_tr(it)
    } else {
        crate::tui::text::mask_secrets(&result_reason_tr(msg))
    };
    let mut v = vec![
        Line::raw(glyph),
        Line::raw(truncate(&it.zone_name, 16)),
        Line::raw(record_cell(it, ascii)),
    ];
    if a.rollback_of.is_none() {
        v.push(Line::raw(rule_cell(it)));
    }
    v.push(Line::raw(truncate(&verb, text_w)));
    v
}

/// "İşleniyor" satırı hücreleri.
fn pending_cells(a: &ApplyState, it: &PlanItem, ascii: bool, ell: &str) -> Vec<Line<'static>> {
    let mut v = vec![
        Line::raw(ell.to_string()),
        Line::raw(truncate(&it.zone_name, 16)),
        Line::raw(record_cell(it, ascii)),
    ];
    if a.rollback_of.is_none() {
        v.push(Line::raw(rule_cell(it)));
    }
    v.push(Line::raw("gönderiliyor"));
    v
}

/// Sonuç satırı stili.
pub(crate) fn result_style(t: &Theme, ok: bool, msg: &str) -> Style {
    if ok {
        t.base()
    } else if msg == crate::engine::CANCELLED_MSG {
        t.dim()
    } else {
        t.danger()
    }
}

impl Screen for Applying {
    fn id(&self) -> ScreenId {
        ScreenId::Applying
    }

    fn step(&self, app: &App) -> StepLine {
        StepLine::flow(3, Safety::Changes)
            .rollback(app.apply.as_ref().is_some_and(|a| a.rollback_of.is_some()))
    }

    fn info(&self, app: &App) -> [String; 2] {
        match &app.apply {
            None => [
                "Süren bir uygulama yok.".into(),
                "→ Şimdi: [ Geri ] ile dönün. Hiçbir şey değişmedi.".into(),
            ],
            Some(a) if a.stop_requested || app.quit_after_apply => [
                "Durduruluyor: yeni değişiklik başlatılmıyor; süren istekler bitiyor.".into(),
                "→ Bekleyin; bitince sonuç ekranı açılır (ya da program kapanır).".into(),
            ],
            Some(_) => [
                "Değişiklikler ŞU ANDA uygulanıyor. Lütfen pencereyi kapatmayın.".into(),
                "→ Durdurmak isterseniz [ Güvenli durdur ]: başlamış istekler tamamlanır.".into(),
            ],
        }
    }

    fn buttons(&self, app: &App) -> Vec<ButtonSpec> {
        let Some(a) = &app.apply else {
            return vec![ButtonSpec::new("back", "Geri").primary()];
        };
        let stopping = a.stop_requested || app.quit_after_apply;
        vec![ButtonSpec::new("stop", "Güvenli durdur")
            .primary()
            .enabled_if(
                app.apply_running() && !stopping,
                if stopping {
                    "Durdurma istendi; süren istek bitince sonuç gösterilecek."
                } else {
                    "Uygulama bitti."
                },
            )]
    }

    fn key_hint(&self, app: &App) -> Option<String> {
        app.apply.as_ref().map(|_| {
            " Uygulama sürerken Esc/Geri çalışmaz · Ctrl+C: durdurma sorusu · F1 yardım".into()
        })
    }

    fn idle_message(&self, app: &App) -> Option<String> {
        app.apply.as_ref().map(|_| {
            "Her değişiklik günlüğe yazılıyor; yapılanlar sonradan geri alınabilir.".into()
        })
    }

    fn blocks_back(&self, app: &App) -> Option<String> {
        app.apply_running().then(|| BLOCK_MSG.to_string())
    }

    fn on_show(&mut self, app: &mut App) -> Nav {
        if app.apply.as_ref().is_some_and(|a| a.finished) && !app.should_quit {
            return Nav::Replace(Target::Result);
        }
        Nav::Stay
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let g = theme.g;
        let Some(a) = &app.apply else {
            let inner = panel::render(f, area, &theme, hits, 0, &Panel::new("Uygulama"));
            empty::render(
                f,
                inner,
                &theme,
                hits,
                0,
                "Süren bir uygulama yok. [ Geri ] ile dönebilirsiniz. Hiçbir şey değişmedi.",
                &[],
            );
            return;
        };
        let rb = a.rollback_of.is_some();
        // En az 30 satırlık pencerede blok gösterge (3 satır), aksi halde ince çizgi.
        let tall = f.area().height >= 30;
        let prog_h = if tall { 7 } else { 5 };
        let [prog_r, list_r] =
            Layout::vertical([Constraint::Length(prog_h), Constraint::Fill(1)]).areas(area);
        // --- İlerleme
        let pin = panel::render(f, prog_r, &theme, hits, 0, &Panel::new("İlerleme"));
        let mut y = pin.y;
        if tall {
            gauge::block(
                f,
                Rect::new(pin.x, y, pin.width, 3),
                &theme,
                a.done,
                a.total,
                "tamamlandı",
            );
            y += 3;
        } else {
            gauge::line(
                f,
                Rect::new(pin.x, y, pin.width, 1),
                &theme,
                a.done,
                a.total,
                "",
            );
            y += 1;
        }
        let cancelled = a.cancelled();
        let waiting = a.total.saturating_sub(a.done);
        let mut counts = vec![
            Span::styled(format!("{} {} başarılı", g.ok, a.ok), theme.ok()),
            Span::raw("   "),
            Span::styled(
                format!("{} {} başarısız", g.err, a.failed.saturating_sub(cancelled)),
                theme.danger(),
            ),
            Span::raw(format!("   {} {waiting} bekliyor", g.ellipsis)),
        ];
        if cancelled > 0 {
            counts.push(Span::raw(format!("   — {cancelled} uygulanmadı")));
        }
        f.buffer_mut()
            .set_line(pin.x, y, &Line::from(counts), pin.width);
        y += 1;
        let status = if a.stop_requested || app.quit_after_apply {
            Some(Line::styled(
                format!(
                    "{} Durduruluyor: süren istek bitince {}.",
                    if app.ascii { "#" } else { "■" },
                    if app.quit_after_apply {
                        "program kapanacak"
                    } else {
                        "sonuç gösterilecek"
                    }
                ),
                theme.warn(),
            ))
        } else {
            a.last_message
                .as_ref()
                .map(|m| Line::raw(format!("{} {m}", g.info)))
        };
        if let Some(l) = status {
            if y < pin.y + pin.height {
                f.buffer_mut().set_line(pin.x, y, &l, pin.width);
            }
        }
        // --- Yapılanlar
        let mut rows: Vec<Vec<Line<'static>>> = vec![];
        let mut styles: Vec<Style> = vec![];
        let tw = result_text_w(list_r.width.saturating_sub(4), rb);
        for (i, ok, m) in &a.results {
            rows.push(result_cells(a, *i, *ok, m, app.ascii, tw));
            styles.push(result_style(&theme, *ok, m));
        }
        if !a.finished {
            if let Some((_, it)) = a
                .plan
                .selected_changes()
                .find(|(i, _)| !a.results.iter().any(|(r, _, _)| r == i))
            {
                rows.push(pending_cells(a, it, app.ascii, g.ellipsis));
                styles.push(theme.dim());
            }
        }
        let rid = a
            .run_id
            .clone()
            .unwrap_or_else(|| format!("{} hazırlanıyor", g.ellipsis));
        let lin = panel::render(
            f,
            list_r,
            &theme,
            hits,
            0,
            &Panel::new("Yapılanlar").bottom_right(format!("İşlem no: {rid}")),
        );
        // İmleç en son satırda: ▶ şu an işlenen (ya da son biten) kalemi gösterir.
        self.lc.cursor = rows.len().saturating_sub(1);
        table::render(
            f,
            lin,
            &theme,
            hits,
            0,
            &TableSpec {
                list: LIST,
                columns: if rb { &RESULT_COLS_RB } else { &RESULT_COLS },
                rows,
                row_style: styles,
                focused: false,
                scrollbar: ScrollbarAt::Border(list_r),
                empty: Some("(ilk istek gönderiliyor)"),
                ..Default::default()
            },
            &mut self.lc,
        );
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        match act {
            Action::Tick => {
                if app.apply.as_ref().is_some_and(|a| a.finished) && !app.should_quit {
                    Nav::Replace(Target::Result)
                } else {
                    Nav::Stay
                }
            }
            Action::Press(ButtonId("stop")) => {
                if app.apply_running() {
                    Nav::Modal(ModalKind::StopApply)
                } else {
                    Nav::Stay
                }
            }
            Action::Back | Action::Press(ButtonId("back")) => {
                if app.apply_running() {
                    app.set_warn(BLOCK_MSG);
                    Nav::Stay
                } else if app.apply.as_ref().is_some_and(|a| a.finished) {
                    Nav::Replace(Target::Result)
                } else {
                    Nav::Pop
                }
            }
            Action::FocusEnter { .. } => Nav::Ignored,
            _ => Nav::Ignored,
        }
    }

    fn on_bg(&mut self, msg: &BgMsg, app: &mut App) -> Nav {
        match msg {
            BgMsg::Applied { .. } if !app.should_quit => Nav::Replace(Target::Result),
            _ => Nav::Stay,
        }
    }
}

/// W-DURDUR — güvenli durdurma sorusu.
pub struct StopModal {
    dlg: Dialog,
}

/// W-DURDUR — güvenli durdurma sorusu.
pub fn stop_modal() -> Box<dyn Modal> {
    let mut dlg = Dialog::new(
        "Uygulama durdurulsun mu?",
        vec![],
        vec![
            DialogButton::new("continue", "Devam etsin"),
            DialogButton::new("stop", "Durdur"),
            DialogButton::new("stop_quit", "Durdur ve programdan çık").danger(),
        ],
        0,
    )
    // DNS işlemini durduran pencere: Double kenar + ⚠ (§2.3).
    .kind(BorderKind::Danger);
    // Kullanici durdurmak istedi: Enter dogrudan [ Durdur ] (durdurmak guvenli yondur).
    // Esc pencereyi kapatir (Devam etsin).
    dlg.focus = 1;
    Box::new(StopModal { dlg })
}

fn stop_body(app: &App) -> Vec<String> {
    let (done, total) = app
        .apply
        .as_ref()
        .map(|a| (a.done, a.total))
        .unwrap_or((0, 0));
    vec![
        format!(
            "Siz karar verene kadar uygulama sürüyor: şu ana kadar {done}/{total} tamamlandı."
        ),
        "Durdur (Enter): yeni değişiklik başlatılmaz; süren istekler bitirilip kaydedilir. Yapılmış olanlar YERİNDE KALIR; isterseniz sonra Geçmiş › Geri al ile döndürebilirsiniz.".into(),
        "Devam etsin (Esc): pencere kapanır, uygulama sürer.".into(),
    ]
}

impl Modal for StopModal {
    fn id(&self) -> &'static str {
        "stop_apply"
    }
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        self.dlg.lines = stop_body(app);
        self.dlg.render(f, area, &theme_of(app), hits);
    }
    fn on_action(&mut self, act: &Action, app: &mut App) -> ModalResult {
        match self.dlg.handle(act) {
            Some(ButtonId("stop")) => {
                if app.apply_running() {
                    app.stop_apply();
                }
                ModalResult::Close
            }
            Some(ButtonId("stop_quit")) => {
                if app.apply_running() {
                    app.cancel_apply_and_quit();
                } else {
                    app.should_quit = true;
                }
                ModalResult::Close
            }
            Some(_) => ModalResult::Close,
            None => ModalResult::Stay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{self, ApplyReport, ItemResult, Progress};
    use crate::tui::plan_view::tests::dmarc_plan;
    use crate::tui::shell::Tui;
    use crate::tui::testkit::*;
    use crossterm::event::KeyCode;

    /// U1'de suren uygulama (secili: alpha, beta, zeta).
    pub(crate) fn running() -> Tui {
        let mut t = test_tui();
        t.app.apply = Some(ApplyState::new(dmarc_plan(), None, 3));
        t.app.set_apply_running_for_test(true);
        push(&mut t, Target::Applying);
        t
    }

    pub(crate) fn applied(gen: u64, results: Vec<(usize, bool, &str)>) -> BgMsg {
        let ok = results.iter().filter(|r| r.1).count();
        let failed = results.len() - ok;
        BgMsg::Applied {
            gen,
            result: Ok((
                ApplyReport {
                    run_id: "20261211T143818Z-dmarc-standart".into(),
                    results: results
                        .into_iter()
                        .map(|(index, ok, m)| ItemResult {
                            index,
                            ok,
                            message: m.into(),
                            result: None,
                        })
                        .collect(),
                    ok,
                    failed,
                },
                None,
            )),
        }
    }

    #[test]
    fn apply_screen_blocks_back_while_running() {
        let mut t = running();
        assert_invariants(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            row(&b, 1).contains("DEĞİŞİKLİK MODU") && row(&b, 1).contains("Adım 3/4"),
            "{s}"
        );
        assert!(s.contains("Lütfen pencereyi kapatmayın"), "{s}");
        assert!(s.contains("0 / 3"), "{s}");
        assert!(row(&b, 22).contains("[ Güvenli durdur ]"), "{s}");
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Applying));
        assert!(t
            .app
            .status
            .as_ref()
            .unwrap()
            .text
            .contains("Uygulama sürüyor"));
        // Ana menu (Home) de engelli
        t.apply_nav(Nav::Home, true);
        assert_eq!(t.top_id(), Some(ScreenId::Applying));
        // ilerleme
        let g = t.app.gen();
        bg(
            &mut t,
            BgMsg::ApplyStarted {
                gen: g,
                run_id: "20261211T143818Z-dmarc-standart".into(),
                run_dir: "/tmp/x".into(),
            },
        );
        bg(
            &mut t,
            BgMsg::Progress {
                gen: g,
                p: Progress::ItemApplied {
                    index: 0,
                    done: 1,
                    total: 3,
                    ok: true,
                    message: "ok".into(),
                },
            },
        );
        bg(
            &mut t,
            BgMsg::Progress {
                gen: g,
                p: Progress::ItemApplied {
                    index: 1,
                    done: 2,
                    total: 3,
                    ok: false,
                    message: "guncelleme basarisiz: HTTP 500".into(),
                },
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("2 / 3"), "{s}");
        assert!(
            s.contains("✓ 1 başarılı") && s.contains("✗ 1 başarısız"),
            "{s}"
        );
        assert!(
            s.contains("╭ İlerleme") && s.contains("╭ Yapılanlar"),
            "{s}"
        );
        assert!(
            s.contains("Durum Alan adı         Kayıt         Kural Sonuç"),
            "{s}"
        );
        assert!(
            s.contains("✓     alpha.com.tr     + TXT _dmarc  1     eklendi"),
            "{s}"
        );
        assert!(
            s.contains("✗     beta.com") && s.contains("başarısız: guncelleme basarisi…"),
            "{s}"
        );
        assert!(
            s.contains("▶ …     zeta.com") && s.contains("gönderiliyor"),
            "imleç işlenen satırda: {s}"
        );
        assert!(
            s.contains("İşlem no: 20261211T143818Z-dmarc-standart ╯"),
            "{s}"
        );
        assert!(!s.contains('┏'), "odak düğme çubuğunda: {s}");
        // 120x40: blok gösterge + tam neden metni
        let s = text(&render(&mut t, 120, 40));
        assert!(s.contains("2 / 3 tamamlandı"), "{s}");
        assert!(
            s.contains("başarısız: guncelleme basarisiz: HTTP 500"),
            "{s}"
        );
        // bitince U2
        bg(
            &mut t,
            applied(g, vec![(0, true, "ok"), (1, false, "x"), (4, true, "ok")]),
        );
        assert_eq!(t.top_id(), Some(ScreenId::Result));
    }

    #[test]
    fn u1_rule_column_and_rollback() {
        use crate::tui::plan_view::tests::{rules_job, rules_plan};
        let mut t = test_tui();
        t.app.job = Some(crate::tui::app::LoadedJob {
            job: rules_job(),
            path: None,
            dirty: false,
        });
        let plan = rules_plan();
        let first = plan
            .items
            .iter()
            .position(|i| i.rule_index == Some(2))
            .unwrap();
        let mut a = ApplyState::new(plan, None, 9);
        a.results.push((first, true, "ok".into()));
        a.done = 1;
        a.ok = 1;
        t.app.apply = Some(a);
        t.app.set_apply_running_for_test(true);
        push(&mut t, Target::Applying);
        assert_invariants(&mut t);
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("✓     alpha.com.tr     + TXT @       3     eklendi"),
            "{s}"
        );
        assert!(s.contains("1 / 9"), "{s}");
        // geri alma: Kural sütunu yok
        let mut t = test_tui();
        t.app.apply = Some(ApplyState::new(dmarc_plan(), Some("r".into()), 3));
        t.app.set_apply_running_for_test(true);
        push(&mut t, Target::Applying);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(row(&b, 1).contains("GERİ ALMA"), "{s}");
        assert!(
            s.contains("Durum Alan adı         Kayıt         Sonuç"),
            "{s}"
        );
        let _ = render(&mut t, 120, 40);
    }

    #[test]
    fn safe_stop_modal_stops_without_quitting() {
        let mut t = running();
        assert!(crate::tui::screens::preview::tests::click_last(
            &mut t,
            "[ Güvenli durdur ]"
        ));
        assert_eq!(t.modal_id(), Some("stop_apply"));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Uygulama durdurulsun mu?") && s.contains("YERİNDE KALIR"),
            "{s}"
        );
        assert!(
            s.contains("╔ ⚠ Uygulama durdurulsun mu?") && s.contains('║'),
            "W-DURDUR Double + ⚠: {s}"
        );
        // Esc: Devam etsin (pencere kapanir, durdurulmaz)
        key(&mut t, KeyCode::Esc);
        assert!(t.modal.is_none());
        assert!(!t.app.apply.as_ref().unwrap().stop_requested);
        // varsayilan odak: Durdur (Enter = durdur; ↓ odagi tehlikeliye tasimaz)
        assert!(crate::tui::screens::preview::tests::click_last(
            &mut t,
            "[ Güvenli durdur ]"
        ));
        key(&mut t, KeyCode::Down);
        key(&mut t, KeyCode::Enter);
        assert!(t.modal.is_none());
        assert!(t.app.apply.as_ref().unwrap().stop_requested);
        assert!(!t.app.quit_after_apply);
        let mut t = running();
        assert!(crate::tui::screens::preview::tests::click_last(
            &mut t,
            "[ Güvenli durdur ]"
        ));
        assert!(crate::tui::screens::preview::tests::click_last(
            &mut t,
            "[ Durdur ]"
        ));
        assert!(t.app.apply.as_ref().unwrap().stop_requested);
        assert!(!t.app.quit_after_apply);
        let b = render(&mut t, 80, 24);
        assert!(text(&b).contains("Durduruluyor: süren istek bitince sonuç gösterilecek"));
        assert!(row(&b, 22).contains("‹Güvenli durdur›"));
        // iptal sonucu → U2 "Durduruldu"
        let g = t.app.gen();
        bg(
            &mut t,
            applied(
                g,
                vec![
                    (0, true, "ok"),
                    (1, false, engine::CANCELLED_MSG),
                    (4, false, engine::CANCELLED_MSG),
                ],
            ),
        );
        assert_eq!(t.top_id(), Some(ScreenId::Result));
        assert!(!t.app.should_quit);
        let b = render(&mut t, 80, 24);
        assert!(row(&b, 1).contains("DURDURULDU"), "{}", text(&b));
        assert!(text(&b).contains("Durduruldu: 1 uygulandı, 2 başlatılmadı (uygulanmadı)"));
    }

    #[test]
    fn finishing_closes_stop_question() {
        for m in [ModalKind::StopApply, ModalKind::ApplyQuit] {
            let mut t = running();
            t.apply_nav(Nav::Modal(m), true);
            assert!(t.modal.is_some());
            let g = t.app.gen();
            bg(&mut t, applied(g, vec![(0, true, "ok"), (1, true, "ok")]));
            assert_eq!(t.top_id(), Some(ScreenId::Result));
            assert!(t.modal.is_none(), "biten isin durdurma sorusu kapanmali");
            assert!(!t.app.should_quit);
            let s = text(&render(&mut t, 80, 24));
            assert!(s.contains("siz karar vermeden bitti"), "{s}");
        }
    }

    #[test]
    fn small_window_ctrl_c_stops_safely_first() {
        let mut t = running();
        render(&mut t, 70, 20);
        ctrl(&mut t, 'c');
        assert!(t.app.quit_after_apply, "ilk Ctrl+C guvenli durdurma");
        assert!(!t.app.should_quit);
        let s = text(&render(&mut t, 70, 20));
        assert!(s.contains("Durduruluyor"), "{s}");
        ctrl(&mut t, 'c');
        assert!(t.app.should_quit, "ikinci Ctrl+C zorla cikis");
    }

    #[test]
    fn stop_and_quit_and_ctrl_c() {
        let mut t = running();
        t.apply_nav(Nav::Modal(ModalKind::StopApply), true);
        assert!(crate::tui::screens::preview::tests::click_last(
            &mut t,
            "[ Durdur ve programdan çık ]"
        ));
        assert!(t.app.quit_after_apply);
        let g = t.app.gen();
        bg(&mut t, applied(g, vec![(0, true, "ok")]));
        assert!(t.app.should_quit, "U2 gosterilmeden cikilir");
        assert_eq!(t.top_id(), Some(ScreenId::Applying));
        // Ctrl+C: W-UYGCIKIS (Core)
        let mut t = running();
        ctrl(&mut t, 'c');
        assert_eq!(t.modal_id(), Some("apply_quit"));
    }

    #[test]
    fn finished_while_help_open_goes_to_result_and_empty_state() {
        let mut t = running();
        key(&mut t, KeyCode::F(1));
        assert_eq!(t.top_id(), Some(ScreenId::Help));
        let g = t.app.gen();
        bg(&mut t, applied(g, vec![(0, true, "ok")]));
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Result));
        // uygulama yok: bos durum
        let mut t = test_tui();
        push(&mut t, Target::Applying);
        assert_invariants(&mut t);
        assert!(text(&render(&mut t, 80, 24)).contains("Süren bir uygulama yok"));
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
    }
}
