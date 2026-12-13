//! U2 — Sonuç. Spesifikasyon v2 §4.12.
//!
//! Görünüm: "Özet" paneli (başarı oranı `gauge` + sayılar + kural başına başarılı sayısı),
//! odaktaki "Sonuçlar" tablosu (Durum · Alan adı · Kayıt · Kural · Sonuç; alt kenarda işlem no),
//! "Geri dönüş" paneli (geri alma ve kayıt klasörü). Geri alma sonucunda Kural sütunu yok.
//!
//! `app.apply` (bitmiş). Özet cümleleri: tam başarı / kısmi / durduruldu / başlatılamadı.
//! `[ Bu işlemi geri al… (R) ]` → G3 (D, `ModalKind::RollbackStart`); `[ Geçmişte göster ]` → G2;
//! `[ Tekrar önizle ]` → aynı işle yeni önizleme (doğrulama: "hepsi zaten istenen durumda");
//! Esc/`[ Ana menü ]` → M (kirli taslak varsa W-KAYIT, shell). Bu ekranda hiçbir şey değişmez.

use std::path::Path;

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::engine::{ItemKind, CANCELLED_MSG};
use crate::tui::action::{Action, ListSpec, ModalKind, Nav, Target};
use crate::tui::app::{first_line, App, ApplyState};
use crate::tui::hit::{ButtonId, HitMap, ListId};
use crate::tui::modals::theme_of;
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::screens::applying::{
    apply_job, result_cells, result_style, result_text_w, RESULT_COLS, RESULT_COLS_RB,
};
use crate::tui::text::plan_text::{item_note_tr, item_rule, rule_count};
use crate::tui::text::{item_record, kind_glyph, mask_secrets, truncate, with_ek_i, wrap_text};
use crate::tui::widgets::panel::{self, Panel};
use crate::tui::widgets::table::{self, ListCursor, ListEvent, ScrollbarAt, TableSpec};
use crate::tui::widgets::{empty, gauge, scrollbar};

const LIST: ListId = ListId("u2.list");

pub struct ResultScreen {
    lc: ListCursor,
}

/// U2 — sonuç.
pub fn new() -> Box<dyn Screen> {
    Box::new(ResultScreen {
        lc: ListCursor::default(),
    })
}

/// Listedeki satır: uygulama sonucu ya da dokunulmayan (çakışma/hata) kalem.
#[derive(Debug, Clone)]
enum RowKind {
    Done { idx: usize, ok: bool, msg: String },
    Untouched { idx: usize },
}

fn rows_of(a: &ApplyState) -> Vec<RowKind> {
    let mut res: Vec<&(usize, bool, String)> = a.results.iter().collect();
    res.sort_by_key(|r| r.0);
    let mut v: Vec<RowKind> = res
        .into_iter()
        .map(|(i, ok, m)| RowKind::Done {
            idx: *i,
            ok: *ok,
            msg: m.clone(),
        })
        .collect();
    for (i, it) in a.plan.items.iter().enumerate() {
        if matches!(it.kind, ItemKind::Conflict | ItemKind::Error) {
            v.push(RowKind::Untouched { idx: i });
        }
    }
    v
}

/// (başarılı, gerçek başarısız, iptal, dokunulmayan alan adları)
fn counts(a: &ApplyState) -> (usize, usize, usize, Vec<String>) {
    let cancelled = a.cancelled();
    let failed = a.failed.saturating_sub(cancelled);
    let mut untouched: Vec<String> = a
        .plan
        .items
        .iter()
        .filter(|i| matches!(i.kind, ItemKind::Conflict | ItemKind::Error))
        .map(|i| i.zone_name.clone())
        .collect();
    untouched.dedup();
    (a.ok, failed, cancelled, untouched)
}

/// Kural başına başarılı sayısı: `Kural 1: 3 · 2: 1 · 3: 1` (tek kurallı işte ve geri almada
/// boş).
pub fn rule_success_tr(a: &ApplyState, n_rules: usize) -> String {
    if a.rollback_of.is_some() || n_rules < 2 {
        return String::new();
    }
    let mut per = vec![0usize; n_rules];
    for (i, ok, _) in &a.results {
        if !ok {
            continue;
        }
        if let Some(it) = a.plan.items.get(*i) {
            if let Some(c) = per.get_mut(item_rule(it)) {
                *c += 1;
            }
        }
    }
    let parts: Vec<String> = per
        .iter()
        .enumerate()
        .filter(|(_, n)| **n > 0)
        .map(|(i, n)| format!("{}: {n}", i + 1))
        .collect();
    if parts.is_empty() {
        String::new()
    } else {
        format!("Kural {}", parts.join(" · "))
    }
}

/// Özet cümlesi (bilgi satırı 1; simgeli).
pub fn summary_sentence(a: &ApplyState, ascii: bool) -> String {
    let (ok_g, err_g, warn_g, stop_g) = if ascii {
        ("OK", "X", "!", "#")
    } else {
        ("✓", "✗", "⚠", "■")
    };
    let (ok, failed, cancelled, _) = counts(a);
    if a.run_id.is_none() {
        if let Some(e) = &a.error {
            return format!(
                "{err_g} Uygulama başlatılamadı: {}. Hiçbir şey değişmedi.",
                crate::tui::text::mask_secrets(first_line(e)).trim_end_matches('.')
            );
        }
    }
    if let Some(e) = &a.error {
        return format!(
            "{warn_g} Uygulama bir hatayla kesildi: {}. {ok} uygulandı; yapılanları geri alabilirsiniz.",
            crate::tui::text::mask_secrets(first_line(e)).trim_end_matches('.')
        );
    }
    if cancelled > 0 {
        let f = if failed > 0 {
            format!(", {failed} başarısız")
        } else {
            String::new()
        };
        return format!(
            "{stop_g} Durduruldu: {ok} uygulandı{f}, {cancelled} başlatılmadı (uygulanmadı)."
        );
    }
    let total = a.total.max(ok + failed);
    if failed == 0 {
        return format!(
            "{ok_g} Bitti: {total} değişikliğin {} başarıyla uygulandı, 0 hata.",
            with_ek_i(ok as u64)
        );
    }
    if ok == 0 {
        return format!(
            "{err_g} {total} değişikliğin hiçbiri uygulanamadı ({failed} başarısız). Nedenleri aşağıda."
        );
    }
    format!(
        "{warn_g} {ok} değişiklik uygulandı, {failed} başarısız. Başarısız {} dokunulmadı; başarılıları geri alabilirsiniz.",
        if failed == 1 { "olana" } else { "olanlara" }
    )
}

fn tilde(p: &Path) -> String {
    if let Some(h) = dirs::home_dir() {
        if let Ok(r) = p.strip_prefix(&h) {
            return format!("~{}{}", std::path::MAIN_SEPARATOR, r.display());
        }
    }
    p.display().to_string()
}

impl ResultScreen {
    fn row_detail(a: &ApplyState, r: &RowKind) -> ListSpec {
        let (idx, head, msg) = match r {
            RowKind::Done { idx, ok, msg } => (
                *idx,
                if *ok {
                    "Sonuç: başarılı"
                } else if msg == CANCELLED_MSG {
                    "Sonuç: durduruldu — uygulanmadı"
                } else {
                    "Sonuç: başarısız"
                },
                msg.clone(),
            ),
            RowKind::Untouched { idx } => (
                *idx,
                "Sonuç: dokunulmadı (çakışma/hata — elle bakılmalı)",
                a.plan
                    .items
                    .get(*idx)
                    .map(|i| i.note.clone())
                    .unwrap_or_default(),
            ),
        };
        use crate::tui::text::plan_text::{after_value, before_value, item_note_tr, record_full};
        let rb = a.rollback_of.is_some();
        let mut items = vec![];
        let mut done_ok = false;
        if let Some(it) = a.plan.items.get(idx) {
            items.push(format!("Alan adı : {}", it.zone_name));
            items.push(format!("Kayıt    : {}", record_full(it)));
            items.push(head.to_string());
            items.push(format!("Ne       : {}", item_note_tr(it, rb)));
            items.push(String::new());
            // ÖNCE / SONRA tam değerler (pencere uzun satırları sarar, kesmez).
            done_ok = matches!(r, RowKind::Done { ok: true, .. });
            let (lb, la) = if done_ok {
                ("ÖNCE (eski değer)", "SONRA (yazılan değer)")
            } else {
                ("ŞU AN (dokunulmadı)", "İSTENEN (yazılmadı)")
            };
            items.push(format!("{lb}:"));
            items.push(format!(
                "  {}",
                before_value(it).unwrap_or_else(|| "(yok — kayıt yoktu)".into())
            ));
            items.push(format!("{la}:"));
            items.push(format!(
                "  {}",
                match it.kind {
                    ItemKind::Delete => "(kayıt silindi / silinecekti)".to_string(),
                    _ => after_value(it).unwrap_or_else(|| "—".into()),
                }
            ));
        } else {
            items.push(head.to_string());
        }
        // Motorun ham notu (ASCII, gelecek zaman) yerine sade açıklama; hata nedeni tam metin.
        match r {
            RowKind::Done { ok: true, .. } => {}
            RowKind::Done { msg: m, .. } if m == CANCELLED_MSG => {
                items.push(String::new());
                items.push(
                    "Neden: işlem durdurulduğu için bu değişiklik hiç başlatılmadı; Cloudflare'de bir şey değişmedi."
                        .into(),
                );
            }
            _ => {
                items.push(String::new());
                items.push("Neden (Cloudflare'in yanıtı ya da motor notu):".into());
                items.extend(
                    crate::tui::text::engine_text_tr(&mask_secrets(&msg))
                        .lines()
                        .map(|l| format!("  {l}")),
                );
            }
        }
        if done_ok {
            items.push(String::new());
            items
                .push("Bu değişiklik Geçmiş › bu işlem › [ Geri al… ] ile geri alınabilir.".into());
        }
        ListSpec {
            title: "Satır ayrıntısı".into(),
            items,
        }
    }
}

impl Screen for ResultScreen {
    fn id(&self) -> ScreenId {
        ScreenId::Result
    }

    fn step(&self, app: &App) -> StepLine {
        let Some(a) = &app.apply else {
            return StepLine::flow(4, Safety::Custom("Hiçbir şey değişmedi".into()));
        };
        let rb = a.rollback_of.is_some();
        if a.run_id.is_none() && a.error.is_some() {
            return StepLine::flow(4, Safety::Custom("Hiçbir şey değişmedi".into()))
                .sub("BAŞLATILAMADI")
                .rollback(rb);
        }
        let s = StepLine::flow(4, Safety::Custom("İşlem bitti".into()));
        let s = if a.cancelled() > 0 {
            s.sub("DURDURULDU")
        } else {
            s
        };
        s.rollback(rb)
    }

    fn info(&self, app: &App) -> [String; 2] {
        let Some(a) = &app.apply else {
            return [
                "Gösterilecek bir uygulama sonucu yok.".into(),
                "→ Şimdi: [ Ana menü ] ile dönün. Hiçbir şey değişmedi.".into(),
            ];
        };
        let s = summary_sentence(a, app.ascii);
        let [l1, rest] = super::preview::fit_two(&s, "");
        let (_, failed, cancelled, untouched) = counts(a);
        let second = if !rest.is_empty() {
            rest
        } else if cancelled > 0 && a.error.is_none() && a.rollback_of.is_none() {
            // Durduruldu: kalanları uygulamanın yolu (yeniden önizle) ve geri alma.
            "→ Şimdi: kalanlar için [ Tekrar önizle ]; vazgeçerseniz [ Bu işlemi geri al… ]".into()
        } else if cancelled > 0 && a.error.is_none() {
            "→ Şimdi: [ Bu işlemi geri al… ] ya da [ Geçmişte göster ] ile ayrıntıya bakın.".into()
        } else if !untouched.is_empty() {
            let names = if untouched.len() <= 2 {
                untouched.join(", ")
            } else {
                format!("{}, {} …", untouched[0], untouched[1])
            };
            let why = if a.plan.items.iter().any(|i| i.kind == ItemKind::Error) {
                "çakışma/hata nedeniyle"
            } else {
                "çakışma nedeniyle"
            };
            crate::tui::text::truncate(
                &format!(
                    "→ {} alan adına ({names}) {why} dokunulmadı — elle bakılmalı.",
                    untouched.len()
                ),
                79,
            )
        } else if failed > 0 {
            "→ Başarısız satırların nedenleri listede; Enter ile tam metni görün.".into()
        } else if a.run_id.is_none() {
            "→ Şimdi: sorunu giderip yeniden önizleyin ya da [ Ana menü ] ile dönün.".into()
        } else {
            "→ Şimdi: [ Ana menü ] ile dönün ya da [ Geçmişte göster ] ile ayrıntıya bakın.".into()
        };
        [l1, second]
    }

    fn buttons(&self, app: &App) -> Vec<ButtonSpec> {
        let mut v = vec![ButtonSpec::new("home", "Ana menü").primary()];
        let Some(a) = &app.apply else { return v };
        if a.run_id.is_some() {
            v.push(
                ButtonSpec::new("rollback", "Bu işlemi geri al…")
                    .key('R')
                    .enabled_if(
                        !app.apply_running(),
                        "Uygulama sürerken geri alma başlatılamaz",
                    ),
            );
            v.push(ButtonSpec::new("history", "Geçmişte göster"));
        }
        if a.rollback_of.is_none() {
            v.push(
                ButtonSpec::new("replan", "Tekrar önizle")
                    .enabled_if(app.job.is_some(), "Önizlenecek iş yok"),
            );
        }
        v
    }

    fn key_hint(&self, _app: &App) -> Option<String> {
        Some(" ↑↓ hareket · Enter satır ayrıntısı · Tab sonraki · Esc ana menü · F1 yardım".into())
    }

    fn idle_message(&self, app: &App) -> Option<String> {
        app.apply
            .as_ref()
            .filter(|a| !rows_of(a).is_empty())
            .map(|_| "Satırda Enter: ÖNCE / SONRA tam değer ve Cloudflare'in yanıtı.".into())
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let g = theme.g;
        let Some(a) = &app.apply else {
            let inner = panel::render(f, area, &theme, hits, 0, &Panel::new("Sonuç").focused(true));
            empty::render(
                f,
                inner,
                &theme,
                hits,
                0,
                "Gösterilecek bir uygulama sonucu yok. [ Ana menü ] ile dönebilirsiniz. Hiçbir şey değişmedi.",
                &[],
            );
            return;
        };
        let rb = a.rollback_of.is_some();
        let (ok, failed, cancelled, _) = counts(a);
        let n_untouched = a
            .plan
            .items
            .iter()
            .filter(|i| matches!(i.kind, ItemKind::Conflict | ItemKind::Error))
            .count();
        // --- Geri dönüş paneli içeriği (yüksekliği içeriğe göre)
        let iw = area.width.saturating_sub(4) as usize;
        let has_run = a.run_id.is_some();
        let mut back: Vec<Line> = vec![];
        if has_run {
            for l in wrap_text(
                "Fikrinizi mi değiştirdiniz? [ Bu işlemi geri al… (R) ] önce bir geri alma önizlemesi gösterir; onaylamadan hiçbir şey değişmez.",
                iw,
            ) {
                back.push(Line::raw(l));
            }
            if let Some(d) = &a.run_dir {
                let p = tilde(d);
                let room = iw.saturating_sub(11);
                let n = p.chars().count();
                let p = if n > room {
                    format!("…{}", p.chars().skip(n - room + 1).collect::<String>())
                } else {
                    p
                };
                back.push(Line::raw(format!("Kayıtlar : {p}")));
            }
        } else {
            back.push(Line::raw(
                "Hiçbir şey değişmedi: işlem başlatılamadığı için günlüğe kayıt yazılmadı.",
            ));
        }
        // Kopyalama ipucu yalnız yer varsa (80x24'te tablo öncelikli).
        if area.height >= 20 {
            back.push(Line::styled(
                "(Metni kopyalamak için Shift tuşuna basılı tutarak fareyle seçin.)",
                theme.dim(),
            ));
        }
        let back_h = back.len() as u16 + 2;
        let [sum_r, list_r, back_r] = Layout::vertical([
            Constraint::Length(4),
            Constraint::Fill(1),
            Constraint::Length(back_h),
        ])
        .areas(area);
        // --- Özet
        let sin = panel::render(f, sum_r, &theme, hits, 0, &Panel::new("Özet"));
        let total = a.total.max(ok + failed + cancelled);
        gauge::line(
            f,
            Rect::new(sin.x, sin.y, sin.width, 1),
            &theme,
            ok,
            total,
            "başarılı",
        );
        let job = apply_job(app, a);
        let n_rules = if rb {
            0
        } else {
            rule_count(&a.plan, job.as_ref())
        };
        // Sıfır olan "uygulanmadı"/"dokunulmadı" yazılmaz (satır kural kırılımına yer bırakır).
        let mut spans = vec![
            Span::styled(format!("{} {ok} başarılı", g.ok), theme.ok()),
            Span::raw(" · "),
            Span::styled(format!("{} {failed} hata", g.err), theme.danger()),
        ];
        if cancelled > 0 {
            spans.push(Span::raw(format!(" · — {cancelled} uygulanmadı")));
        }
        if n_untouched > 0 {
            spans.push(Span::raw(" · "));
            spans.push(Span::styled(
                format!("! {n_untouched} dokunulmadı"),
                theme.conflict(),
            ));
        }
        let rs = rule_success_tr(a, n_rules);
        if !rs.is_empty() {
            spans.push(Span::raw(format!(" · {rs}")));
        }
        f.buffer_mut()
            .set_line(sin.x, sin.y + 1, &Line::from(spans), sin.width);
        // --- Sonuçlar
        let rows = rows_of(a);
        let rid = a.run_id.clone().unwrap_or_else(|| "—".into());
        let lin = panel::render(
            f,
            list_r,
            &theme,
            hits,
            0,
            &Panel::new("Sonuçlar")
                .focused(true)
                .bottom_right(format!("İşlem no: {rid}")),
        );
        let mut cells: Vec<Vec<Line<'static>>> = vec![];
        let mut styles: Vec<Style> = vec![];
        let tw = result_text_w(lin.width, rb);
        for r in &rows {
            match r {
                RowKind::Done { idx, ok, msg } => {
                    cells.push(result_cells(a, *idx, *ok, msg, app.ascii, tw));
                    styles.push(result_style(&theme, *ok, msg));
                }
                RowKind::Untouched { idx } => {
                    let it = &a.plan.items[*idx];
                    let (gl, what) = if it.kind == ItemKind::Error {
                        (g.err, "okunamadı — dokunulmadı".to_string())
                    } else {
                        let note = item_note_tr(it, rb);
                        (
                            "!",
                            if note.is_empty() {
                                "çakışma — dokunulmadı".to_string()
                            } else {
                                format!("dokunulmadı: {note}")
                            },
                        )
                    };
                    let what = truncate(&what, tw);
                    let mut v = vec![
                        Line::raw(gl),
                        Line::raw(truncate(&it.zone_name, 16)),
                        Line::raw(truncate(
                            &format!("{} {}", kind_glyph(it.kind, app.ascii), item_record(it)),
                            13,
                        )),
                    ];
                    if !rb {
                        v.push(Line::raw(if it.kind == ItemKind::Error {
                            "—".to_string()
                        } else {
                            (item_rule(it) + 1).to_string()
                        }));
                    }
                    v.push(Line::raw(what));
                    cells.push(v);
                    styles.push(theme.conflict());
                }
            }
        }
        let n = cells.len();
        table::render(
            f,
            lin,
            &theme,
            hits,
            0,
            &TableSpec {
                list: LIST,
                columns: if rb { &RESULT_COLS_RB } else { &RESULT_COLS },
                rows: cells,
                row_style: styles,
                focused: true,
                scrollbar: ScrollbarAt::Border(list_r),
                empty: Some("Hiçbir satır uygulanmadı."),
                ..Default::default()
            },
            &mut self.lc,
        );
        if n > self.lc.view_h {
            // İşlem no alt kenarda; konum sağ üstte.
            let pos = scrollbar::position_text(n, self.lc.offset, self.lc.view_h);
            let w = crate::tui::widgets::width_of(&pos) + 2;
            f.buffer_mut().set_span(
                (list_r.x + list_r.width).saturating_sub(w + 1),
                list_r.y,
                &Span::raw(format!(" {pos} ")),
                w,
            );
        }
        // --- Geri dönüş
        let bin = panel::render(f, back_r, &theme, hits, 0, &Panel::new("Geri dönüş"));
        for (i, l) in back.iter().enumerate().take(bin.height as usize) {
            f.buffer_mut()
                .set_line(bin.x, bin.y + i as u16, l, bin.width);
        }
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        match act {
            Action::Tick => Nav::Stay,
            Action::Back | Action::Press(ButtonId("home")) => Nav::Home,
            Action::Press(ButtonId("rollback")) => {
                match app.apply.as_ref().and_then(|a| a.run_id.clone()) {
                    Some(run_id) => Nav::Modal(ModalKind::RollbackStart { run_id }),
                    None => Nav::Stay,
                }
            }
            Action::Press(ButtonId("history")) => {
                match app.apply.as_ref().and_then(|a| a.run_id.clone()) {
                    Some(run_id) => Nav::Push(Target::RunDetail { run_id }),
                    None => Nav::Stay,
                }
            }
            Action::Press(ButtonId("replan")) => {
                // Doğrulama amaçlı yeni önizleme: P1'e dönülür, P1 taramayı (P0) açar.
                if app.start_plan() {
                    Nav::PopTo(ScreenId::Preview)
                } else {
                    Nav::Stay
                }
            }
            Action::FocusEnter { .. } => {
                if app.apply.as_ref().is_some_and(|a| !rows_of(a).is_empty()) {
                    Nav::Stay
                } else {
                    Nav::Ignored
                }
            }
            _ => {
                let Some(a) = app.apply.as_ref() else {
                    return Nav::Ignored;
                };
                let rows = rows_of(a);
                match self.lc.handle(act, LIST, rows.len()) {
                    ListEvent::Activate(i) => match rows.get(i) {
                        Some(r) => Nav::Modal(ModalKind::List(Self::row_detail(a, r))),
                        None => Nav::Stay,
                    },
                    ListEvent::None => Nav::Ignored,
                    _ => Nav::Stay,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::plan_view::tests::dmarc_plan;
    use crate::tui::testkit::*;
    use crossterm::event::KeyCode;

    fn finished(results: Vec<(usize, bool, &str)>, run: bool) -> crate::tui::shell::Tui {
        let mut t = test_tui();
        let mut a = ApplyState::new(dmarc_plan(), None, 3);
        for (i, ok, m) in results {
            a.results.push((i, ok, m.to_string()));
            if ok {
                a.ok += 1;
            } else {
                a.failed += 1;
            }
            a.done += 1;
        }
        a.finished = true;
        if run {
            a.run_id = Some("20261211T143818Z-dmarc-standart".into());
            a.run_dir = Some("/var/cfdns/logs/runs/20261211T143818Z-dmarc-standart".into());
        }
        t.app.apply = Some(a);
        t.app.job = Some(crate::tui::app::LoadedJob {
            job: crate::tui::plan_view::tests::dmarc_job(),
            path: None,
            dirty: false,
        });
        push(&mut t, Target::Result);
        t
    }

    #[test]
    fn apply_and_form_screens_render() {
        // tam basari
        let mut t = finished(
            vec![(0, true, "ok"), (1, true, "ok"), (4, true, "ok")],
            true,
        );
        assert_invariants(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            row(&b, 1).contains("Adım 4/4")
                && row(&b, 1).contains("● Sonuç")
                && row(&b, 1).contains("İşlem bitti"),
            "{s}"
        );
        assert!(
            row(&b, 2).contains("✓ Bitti: 3 değişikliğin 3'ü başarıyla uygulandı, 0 hata."),
            "{s}"
        );
        assert!(
            row(&b, 3).contains(
                "1 alan adına (gamma.com.tr) çakışma nedeniyle dokunulmadı — elle bakılmalı."
            ),
            "{s}"
        );
        assert!(
            s.contains("✓ 3 başarılı · ✗ 0 hata · ! 1 dokunulmadı"),
            "{s}"
        );
        assert!(s.contains("3 / 3 başarılı ━"), "{s}");
        assert!(s.contains("┏▶ Sonuçlar"), "{s}");
        assert!(
            s.contains("▶ ✓     alpha.com.tr     + TXT _dmarc  1     eklendi"),
            "{s}"
        );
        assert!(s.contains("güncellendi (p=reject → p=none)"), "{s}");
        assert!(
            s.contains("!     gamma.com.tr     ! TXT _dmarc  1     dokunulmadı: 2 DMARC kaydı var"),
            "{s}"
        );
        assert!(
            s.contains("İşlem no: 20261211T143818Z-dmarc-standart ┛"),
            "{s}"
        );
        assert!(s.contains("╭ Geri dönüş"), "{s}");
        assert!(s.contains("Kayıtlar : /var/cfdns/logs/runs/"), "{s}");
        assert!(s.contains("Satırda Enter: ÖNCE / SONRA"), "{s}");
        let s = text(&render(&mut t, 120, 40));
        assert!(s.contains("Shift tuşuna basılı tutarak"), "{s}");
        assert_eq!(s.matches('┏').count(), 1, "{s}");
        let bar = row(&b, 22);
        assert!(
            bar.contains("[ Ana menü ]") && bar.contains("[ Bu işlemi geri al… (R) ]"),
            "{bar}"
        );
        assert!(
            bar.contains("[ Geçmişte göster ]") && bar.contains("[ Tekrar önizle ]"),
            "{bar}"
        );
    }

    #[test]
    fn u2_rule_column_and_summary() {
        use crate::tui::plan_view::tests::{rules_job, rules_plan};
        let plan = rules_plan();
        let mut t = test_tui();
        let mut a = ApplyState::new(plan.clone(), None, 9);
        for (i, it) in plan
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.kind.is_change())
        {
            let ok = it.zone_name != "beta.com";
            a.results
                .push((i, ok, if ok { "ok" } else { "HTTP 500" }.into()));
            if ok {
                a.ok += 1;
            } else {
                a.failed += 1;
            }
            a.done += 1;
        }
        a.finished = true;
        a.run_id = Some("20261211T180705Z-ip-ve-spf".into());
        t.app.apply = Some(a);
        t.app.job = Some(crate::tui::app::LoadedJob {
            job: rules_job(),
            path: None,
            dirty: false,
        });
        push(&mut t, Target::Result);
        assert_invariants(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            s.contains("✓ 7 başarılı · ✗ 2 hata · Kural 1: 3 · 2: 1 · 3: 3"),
            "{s}"
        );
        assert!(
            s.contains("✓     alpha.com.tr     + TXT @       3     eklendi"),
            "{s}"
        );
        assert!(
            s.contains("✗     beta.com         + TXT www     3     başarısız: HTTP 500"),
            "{s}"
        );
        // tablo kayar: konum sağ üstte
        assert!(s.contains("1-") && s.contains(" / 9 "), "{s}");
        let s = text(&render(&mut t, 120, 40));
        assert!(s.contains("Kural 1: 3 · 2: 1 · 3: 3"), "{s}");
        assert_eq!(rule_success_tr(t.app.apply.as_ref().unwrap(), 1), "");
    }

    #[test]
    fn u2_rollback_hides_rule_column() {
        let mut t = test_tui();
        let mut a = ApplyState::new(
            dmarc_plan(),
            Some("20261211T143818Z-dmarc-standart".into()),
            1,
        );
        a.finished = true;
        a.ok = 1;
        a.done = 1;
        a.results.push((0, true, "ok".into()));
        a.run_id = Some("r2".into());
        t.app.apply = Some(a);
        push(&mut t, Target::Result);
        assert_invariants(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(row(&b, 1).contains("GERİ ALMA"), "{s}");
        assert!(
            s.contains("Durum Alan adı         Kayıt         Sonuç"),
            "{s}"
        );
        assert!(!s.contains("Kural"), "{s}");
        let _ = render(&mut t, 120, 40);
    }

    #[test]
    fn partial_drift_and_uncertain_reasons() {
        let mut t = finished(
            vec![
                (0, true, "ok"),
                (
                    1,
                    false,
                    "drift: kayit plandan sonra degismis (TXT x 'a' -> 'b') — uygulanmadi",
                ),
                (
                    4,
                    false,
                    "guncelleme sonucu bilinmiyor [belirsiz]: zaman asimi",
                ),
            ],
            true,
        );
        assert_invariants(&mut t);
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("1 değişiklik uygulandı, 2 başarısız. Başarısız olanlara dokunulmadı"),
            "{s}"
        );
        assert!(s.contains("kayıt önizlemeden sonra değişm…"), "{s}");
        assert!(s.contains("Cloudflare yanıtı alınamadı, s…"), "{s}");
        // satira Enter: tam mesaj penceresi
        key(&mut t, KeyCode::Down);
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.modal_id(), Some("list"));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Sonuç: başarısız") && s.contains("drift:"),
            "{s}"
        );
    }

    #[test]
    fn start_failure_hides_rollback_and_buttons_navigate() {
        let mut t = test_tui();
        let mut a = ApplyState::new(dmarc_plan(), None, 3);
        a.finished = true;
        a.error = Some("journal acilamadi: izin yok".into());
        t.app.apply = Some(a);
        push(&mut t, Target::Result);
        assert_invariants(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            row(&b, 2).contains(
                "✗ Uygulama başlatılamadı: journal acilamadi: izin yok. Hiçbir şey değişmedi."
            ),
            "{s}"
        );
        assert!(row(&b, 1).contains("değişmedi"), "{s}");
        assert!(
            !row(&b, 22).contains("geri al") && !row(&b, 22).contains("Geçmişte"),
            "{s}"
        );
        // tam basari: R → G3 (D penceresi), Gecmiste goster → G2, Esc → M
        let mut t = finished(vec![(0, true, "ok")], true);
        ch(&mut t, 'r');
        assert!(t.modal.is_some(), "G3 acilmali");
        key(&mut t, KeyCode::Esc);
        assert!(crate::tui::screens::preview::tests::click_last(
            &mut t,
            "[ Geçmişte göster ]"
        ));
        assert_eq!(t.top_id(), Some(ScreenId::RunDetail));
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Result));
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        // geri alma sonucu: Tekrar onizle yok, GERI ALMA oneki
        let mut t = test_tui();
        let mut a = ApplyState::new(dmarc_plan(), Some("r".into()), 1);
        a.finished = true;
        a.ok = 1;
        a.results.push((0, true, "ok".into()));
        a.run_id = Some("r2".into());
        t.app.apply = Some(a);
        push(&mut t, Target::Result);
        let b = render(&mut t, 80, 24);
        assert!(row(&b, 1).contains("GERİ ALMA"));
        assert!(!row(&b, 22).contains("Tekrar önizle"));
        // sonuc yok
        let mut t = test_tui();
        push(&mut t, Target::Result);
        assert_invariants(&mut t);
        assert!(text(&render(&mut t, 80, 24)).contains("uygulama sonucu yok"));
    }
}
