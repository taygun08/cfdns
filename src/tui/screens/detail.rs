//! P2 — Değişiklik ayrıntısı (tam ÖNCE / SONRA). Spesifikasyon v2 §4.9.
//!
//! `item` = `app.plan.plan.items` indeksi. Tek odak paneli: başlıkta alan adı · kayıt · işlem,
//! sağ üst kenarda `[x] uygulanacak 3/5` (tıklanabilir), ilk satırda `Neden: Kural n 'ad' · E1
//! AYARLA · seçim: …`. İki sütun (iç genişliğe göre) sarılır, kesilmez; içerik taşarsa panel
//! kayar (kenarda kaydırma çubuğu, altta `1-13 / 15`). `◀ Önceki`/`Sonraki ▶` P1'deki görünür
//! satırlar arasında gezer (P1 imleci de birlikte ilerler). Bu ekranda hiçbir şey DEĞİŞMEZ.

use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::engine::ItemKind;
use crate::tui::action::{Action, ListSpec, ModalKind, Nav};
use crate::tui::app::App;
use crate::tui::hit::{ButtonId, FieldId, HitMap, HitTarget, ScrollId};
use crate::tui::modals::theme_of;
use crate::tui::plan_view::{detail_text, PlanView};
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::text::plan_text::{
    after_value, before_value, conflict_explanation_tr, item_lost_parts, proxied_tr,
    reason_line_tr, record_full, rule_reason_tr, ttl_tr,
};
use crate::tui::text::{kind_glyph, kind_label_tr, pad, truncate, wrap_text};
use crate::tui::theme::{BorderKind, Theme};
use crate::tui::widgets::panel::{self, Panel};
use crate::tui::widgets::{empty, radio, scrollbar, width_of};

const CHECK: FieldId = FieldId("p2.check");
const BODY: ScrollId = ScrollId("p2.body");

pub struct Detail {
    item: usize,
    scroll: u16,
    view_h: u16,
}

/// P2 — `item`: plan kalemi indeksi.
pub fn new(item: usize) -> Box<dyn Screen> {
    Box::new(Detail {
        item,
        scroll: 0,
        view_h: 1,
    })
}

fn short_id(id: &str) -> String {
    let c: Vec<char> = id.chars().collect();
    if c.len() <= 10 {
        id.to_string()
    } else {
        format!(
            "{}…{}",
            c[..4].iter().collect::<String>(),
            c[c.len() - 4..].iter().collect::<String>()
        )
    }
}

impl Detail {
    fn valid<'a>(&self, app: &'a App) -> Option<&'a PlanView> {
        app.plan.as_ref().filter(|p| self.item < p.plan.items.len())
    }

    fn step_to(&mut self, app: &mut App, fwd: bool) {
        let Some(pv) = app.plan.as_mut() else { return };
        let vis = pv.visible_items();
        if vis.is_empty() {
            return;
        }
        let pos = vis.iter().position(|i| *i == self.item);
        let next = match (pos, fwd) {
            (Some(p), true) if p + 1 < vis.len() => p + 1,
            (Some(p), false) if p > 0 => p - 1,
            (Some(_), true) => {
                app.set_info("Son satırdasınız.");
                return;
            }
            (Some(_), false) => {
                app.set_info("İlk satırdasınız.");
                return;
            }
            (None, _) => 0,
        };
        self.item = vis[next];
        pv.cursor = next;
        self.scroll = 0;
    }

    fn toggle(&self, app: &mut App) {
        let Some(pv) = app.plan.as_mut() else { return };
        let Some(it) = pv.plan.items.get_mut(self.item) else {
            return;
        };
        match crate::tui::plan_view::toggle_item(it) {
            Ok(true) => app.set_info("Bu satır uygulanacak."),
            Ok(false) => app.set_info("Bu satır uygulanmayacak (seçim kaldırıldı)."),
            Err(e) => app.set_warn(e),
        }
    }

    /// Kalemin işi (geri almada yok).
    fn job(app: &App, pv: &PlanView) -> Option<crate::job::Job> {
        if pv.rollback.is_some() {
            None
        } else {
            pv.job.clone().or_else(|| app.current_effective_job())
        }
    }

    /// `Neden:` satırının metni: kural kaynağı (normal kip), aksi halde v1 cümlesi.
    fn reason(pv: &PlanView, app: &App, item: usize) -> String {
        let it = &pv.plan.items[item];
        let rb = pv.rollback.is_some();
        let job = Self::job(app, pv);
        match (!rb).then(|| rule_reason_tr(it, job.as_ref())).flatten() {
            Some(r) => r,
            None => reason_line_tr(it, job.as_ref(), rb),
        }
    }

    /// Kaydırılabilir gövde satırları (`width`: panel iç genişliği).
    fn body(&self, pv: &PlanView, app: &App, theme: &Theme, width: usize) -> Vec<Line<'static>> {
        let it = &pv.plan.items[self.item];
        let rb = pv.rollback.is_some();
        let mut out: Vec<Line<'static>> = vec![];
        let width = width.max(20);
        // Alan sütunu 12, iki değer sütunu eşit (aralarında 1 boşluk).
        let col = width.saturating_sub(13) / 2;
        let plain = |out: &mut Vec<Line<'static>>, s: &str, st: Style| {
            for p in wrap_text(s, width) {
                out.push(Line::styled(p, st));
            }
        };
        plain(
            &mut out,
            &format!("Neden: {}", Self::reason(pv, app, self.item)),
            theme.base(),
        );
        // Ekleme: aynı ad+tipte seçime uymayan kayıtlar ("(yok)" yanıltmasın); güncelleme: adda
        // kalan aynı etiketli kayıt (ikinci v=DMARC1).
        if matches!(
            it.kind,
            ItemKind::Create | ItemKind::Update | ItemKind::NoChange
        ) {
            if let Some(l) = crate::tui::text::plan_text::unmatched_line_tr(it) {
                plain(&mut out, &format!("{} {l}", theme.g.warn), theme.warn());
            }
        }
        // Çakışma / hata / atlama: açıklama
        if matches!(
            it.kind,
            ItemKind::Conflict | ItemKind::Error | ItemKind::Skip
        ) {
            let job = Self::job(app, pv);
            for l in conflict_explanation_tr(it, job.as_ref()) {
                plain(&mut out, &l, theme.base());
            }
            if it.before.is_none() {
                return out;
            }
            out.push(Line::raw(""));
        }
        let (lb, la) = if rb {
            ("ŞU AN (Cloudflare'de)", "GERİ ALINCA")
        } else {
            ("ÖNCE (şu an Cloudflare'de)", "SONRA (uygulanırsa)")
        };
        out.push(Line::styled(
            format!("{}{}{la}", pad("Alan", 12), pad(lb, col + 1)),
            theme.tok(crate::tui::theme::Tok::Header),
        ));
        let b = it.before.as_ref();
        let a = it.after.as_ref();
        let before_content = match it.kind {
            ItemKind::Create => "(yok, yeni eklenecek)".to_string(),
            _ => before_value(it).unwrap_or_else(|| "—".into()),
        };
        let after_content = match it.kind {
            ItemKind::Delete => "(kayıt silinecek)".to_string(),
            ItemKind::NoChange | ItemKind::Conflict | ItemKind::Error | ItemKind::Skip => {
                "(değişmez)".to_string()
            }
            _ => after_value(it).unwrap_or_else(|| "—".into()),
        };
        let row2 = |out: &mut Vec<Line<'static>>, label: &str, l: &str, r: &str, st: Style| {
            let lw = wrap_text(l, col);
            let rw = wrap_text(r, col);
            let n = lw.len().max(rw.len()).max(1);
            for i in 0..n {
                let head = if i == 0 {
                    pad(label, 12)
                } else {
                    " ".repeat(12)
                };
                let lt = lw.get(i).cloned().unwrap_or_default();
                let rt = rw.get(i).cloned().unwrap_or_default();
                out.push(Line::from(vec![
                    Span::raw(head),
                    Span::raw(pad(&lt, col + 1)),
                    Span::styled(rt, st),
                ]));
            }
        };
        let after_style = if it.kind == ItemKind::Delete {
            theme.danger()
        } else {
            theme.base()
        };
        row2(
            &mut out,
            "İçerik",
            &before_content,
            &after_content,
            after_style,
        );
        let keep = |o: String, n: Option<String>| -> String {
            match n {
                Some(n) if n == o && o != "—" => format!("{n} (korunur)"),
                Some(n) => n,
                None => "—".into(),
            }
        };
        let changes = it.kind.is_change() && it.kind != ItemKind::Delete;
        let bt = b.map(|b| ttl_tr(b.ttl)).unwrap_or_else(|| "—".into());
        let at = if changes {
            a.map(|a| ttl_tr(a.ttl))
        } else {
            None
        };
        row2(&mut out, "TTL", &bt, &keep(bt.clone(), at), theme.base());
        let bp = b
            .map(|b| proxied_tr(b.proxied))
            .unwrap_or_else(|| "—".into());
        let ap = if changes {
            a.map(|a| proxied_tr(a.proxied))
        } else {
            None
        };
        row2(&mut out, "Proxy", &bp, &keep(bp.clone(), ap), theme.base());
        let bpr = b
            .and_then(|b| b.priority.map(|p| p.to_string()))
            .unwrap_or_else(|| "—".into());
        let apr = if changes {
            a.map(|a| {
                a.priority
                    .map(|p| p.to_string())
                    .unwrap_or_else(|| "—".into())
            })
        } else {
            None
        };
        row2(
            &mut out,
            "Öncelik",
            &bpr,
            &keep(bpr.clone(), apr),
            theme.base(),
        );
        let cm = |c: &Option<String>| match c.as_deref().map(str::trim) {
            Some(x) if !x.is_empty() => x.to_string(),
            _ => "—".to_string(),
        };
        let bc = b.map(|b| cm(&b.comment)).unwrap_or_else(|| "—".into());
        let ac = if changes {
            a.map(|a| cm(&a.comment))
        } else {
            None
        };
        row2(&mut out, "Not", &bc, &keep(bc.clone(), ac), theme.base());
        let rid = it
            .record_id
            .as_deref()
            .map(short_id)
            .unwrap_or_else(|| "—".into());
        let rid_after = match it.kind {
            ItemKind::Update => "(aynı kayıt güncellenir)",
            ItemKind::Create => "(yeni kayıt oluşturulur)",
            ItemKind::Delete => "(kayıt silinir)",
            _ => "(değişmez)",
        };
        row2(&mut out, "Kayıt ID", &rid, rid_after, theme.base());
        // Uyarılar ve notlar
        match it.kind {
            ItemKind::NoChange => plain(
                &mut out,
                "Değişiklik yok: kayıt zaten bu değerde.",
                theme.base(),
            ),
            ItemKind::Delete => plain(
                &mut out,
                "- Bu kayıt tamamen kaldırılacak. Geri alma ile yeniden oluşturulabilir.",
                theme.danger(),
            ),
            _ => {}
        }
        if let Some(lp) = item_lost_parts(it) {
            if rb {
                if let Some(t) = lp.rollback_info() {
                    plain(&mut out, &format!("{} {t}", theme.g.info), theme.base());
                }
            }
            for r in lp.removed.iter().filter(|_| !rb) {
                let extra = lp
                    .warnings()
                    .into_iter()
                    .find(|w| w.contains(r.as_str()))
                    .and_then(|w| w.split_once(" yok").map(|(_, x)| x.trim().to_string()))
                    .unwrap_or_default();
                plain(
                    &mut out,
                    &format!(
                        "{} Eski kayıttaki {r} yeni kayıtta YOK.{}",
                        theme.g.warn,
                        if extra.is_empty() {
                            String::new()
                        } else {
                            format!(" {extra}")
                        }
                    ),
                    theme.warn(),
                );
            }
            if rb && lp.parse_ok && (lp.dmarc || lp.spf) && !lp.has_loss() {
                plain(
                    &mut out,
                    &format!(
                        "{} Etiket kaybı yok (geri alma asıl etiketleri geri getiriyor).",
                        theme.g.ok
                    ),
                    theme.ok(),
                );
            }
            for i in lp.infos(theme.g.info) {
                plain(&mut out, &i, theme.base());
            }
            if let Some(c) = lp.change_line() {
                plain(&mut out, &c, theme.base());
            }
        }
        if it.kind.is_change() {
            let t = if rb {
                "Geri alma da yeni bir işlem olarak geçmişe kaydedilir."
            } else {
                "Geri alma: uyguladıktan sonra Geçmiş › bu işlem › [ Geri al ] ile döner."
            };
            plain(&mut out, t, theme.dim());
        }
        out
    }
}

impl Screen for Detail {
    fn id(&self) -> ScreenId {
        ScreenId::Detail
    }

    fn step(&self, app: &App) -> StepLine {
        StepLine::flow(2, Safety::NoChange)
            .sub("Ayrıntı")
            .rollback(app.plan.as_ref().is_some_and(|p| p.rollback.is_some()))
    }

    fn info(&self, app: &App) -> [String; 2] {
        if self.valid(app).is_none() {
            return [
                "Gösterilecek satır yok.".into(),
                "→ Şimdi: [ Geri ] ile önizlemeye dönün.".into(),
            ];
        }
        [
            "Seçili değişikliğin öncesi ve sonrası, tüm alanlarıyla.".into(),
            "→ Şimdi: kontrol edin; ◀ ▶ ile önceki/sonraki satıra geçin, Esc ile dönün.".into(),
        ]
    }

    fn buttons(&self, app: &App) -> Vec<ButtonSpec> {
        let Some(pv) = self.valid(app) else {
            return vec![ButtonSpec::new("back", "Geri").primary()];
        };
        let vis = pv.visible_items();
        let pos = vis.iter().position(|i| *i == self.item);
        let has_prev = pos.is_some_and(|p| p > 0);
        let has_next = pos.is_some_and(|p| p + 1 < vis.len());
        let change = pv.plan.items[self.item].kind.is_change();
        vec![
            ButtonSpec::new("back", "Geri").primary(),
            ButtonSpec::new("prev", "◀ Önceki").enabled_if(has_prev, "İlk satırdasınız"),
            ButtonSpec::new("next", "Sonraki ▶").enabled_if(has_next, "Son satırdasınız"),
            ButtonSpec::new("toggle", "İşareti değiştir").enabled_if(
                change,
                "Bu satır uygulanamaz: yalnızca eklenecek, güncellenecek ve silinecek satırlar seçilebilir.",
            ),
            ButtonSpec::new("json", "Teknik (JSON)"),
        ]
    }

    fn key_hint(&self, _app: &App) -> Option<String> {
        Some(" ←→ önceki/sonraki · Space işaretle · PgUp/PgDn kaydır · Esc geri · F1 yardım".into())
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let Some(pv) = self.valid(app) else {
            empty::render(
                f,
                area,
                &theme,
                hits,
                0,
                "Bu satır artık önizlemede yok (önizleme kapatılmış ya da yenilenmiş olabilir). [ Geri ] ile dönün. Hiçbir şey değişmedi.",
                &[],
            );
            return;
        };
        let it = &pv.plan.items[self.item];
        let rb = pv.rollback.is_some();
        // Başlık: alan adı · kayıt · işlem (büyük harf)
        let label = kind_label_tr(it.kind).to_uppercase();
        let label = if rb && it.kind == ItemKind::Update {
            "ESKİ DEĞERE DÖNECEK".to_string()
        } else {
            label
        };
        let rec = record_full(it);
        let head = if rec.is_empty() {
            format!(
                "{} · {} {label}",
                it.zone_name,
                kind_glyph(it.kind, app.ascii)
            )
        } else {
            format!(
                "{} · {rec} · {} {label}",
                it.zone_name,
                kind_glyph(it.kind, app.ascii)
            )
        };
        let vis = pv.visible_items();
        let posn = vis
            .iter()
            .position(|i| *i == self.item)
            .map(|p| format!(" {}/{}", p + 1, vis.len()))
            .unwrap_or_default();
        // Sağ üst kenar: `[x] uygulanacak 3/5` ya da `— uygulanmaz 3/5`.
        let right_txt = if it.kind.is_change() {
            format!("[x] uygulanacak{posn}")
        } else {
            format!("— uygulanmaz{posn}")
        };
        let right_w = width_of(&right_txt) + 2;
        let title_room = area.width.saturating_sub(right_w + 6) as usize;
        let title = truncate(&head, title_room.max(8));
        let inner = panel::render(
            f,
            area,
            &theme,
            hits,
            0,
            &Panel::new(&title).kind(BorderKind::Focus),
        );
        let rx = (area.x + area.width).saturating_sub(right_w + 1);
        if it.kind.is_change() {
            f.buffer_mut().set_span(rx, area.y, &Span::raw(" "), 1);
            let cw = radio::render_checkbox(
                f,
                Rect::new(rx + 1, area.y, 16, 1),
                &theme,
                hits,
                0,
                CHECK,
                "uygulanacak",
                it.selected,
                false,
                true,
            );
            f.buffer_mut().set_span(
                rx + 1 + cw,
                area.y,
                &Span::raw(format!("{posn} ")),
                width_of(&posn) + 1,
            );
        } else {
            f.buffer_mut().set_span(
                rx,
                area.y,
                &Span::styled(format!(" {right_txt} "), theme.dim()),
                right_w,
            );
        }
        // gövde (kaydırılır)
        hits.add(inner, 0, HitTarget::Scroll(BODY));
        let lines = self.body(pv, app, &theme, inner.width as usize);
        self.view_h = inner.height.max(1);
        let view = inner.height as usize;
        let max = lines.len().saturating_sub(view) as u16;
        self.scroll = self.scroll.min(max);
        let start = self.scroll as usize;
        for (i, l) in lines.iter().skip(start).take(view).enumerate() {
            f.buffer_mut()
                .set_line(inner.x, inner.y + i as u16, l, inner.width);
        }
        if lines.len() > view {
            scrollbar::render(f, area, &theme, hits, 0, BODY, lines.len(), start, view);
            panel::bottom_right(
                f,
                area,
                Line::raw(scrollbar::position_text(lines.len(), start, view)),
            );
        }
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        if self.valid(app).is_none() {
            return match act {
                Action::Press(ButtonId("back")) | Action::Back => Nav::Pop,
                Action::Tick => Nav::Stay,
                _ => Nav::Ignored,
            };
        }
        match act {
            Action::Tick => Nav::Stay,
            // İçerik (kaydırılabilir gövde) odaklanabilir: ←→ önceki/sonraki satır.
            Action::FocusEnter { .. } => Nav::Stay,
            Action::Press(ButtonId("back")) | Action::Back => Nav::Pop,
            Action::Press(ButtonId("prev")) | Action::Left => {
                self.step_to(app, false);
                Nav::Stay
            }
            Action::Press(ButtonId("next")) | Action::Right => {
                self.step_to(app, true);
                Nav::Stay
            }
            Action::Press(ButtonId("toggle")) | Action::Toggle => {
                self.toggle(app);
                Nav::Stay
            }
            Action::Click {
                target: HitTarget::Toggle(id),
                ..
            } if *id == CHECK => {
                self.toggle(app);
                Nav::Stay
            }
            Action::Press(ButtonId("json")) => {
                let Some(it) = app.plan.as_ref().and_then(|p| p.plan.items.get(self.item)) else {
                    return Nav::Stay;
                };
                Nav::Modal(ModalKind::List(ListSpec {
                    title: "Teknik ayrıntı (JSON)".into(),
                    items: detail_text(it).lines().map(str::to_string).collect(),
                }))
            }
            Action::Up => {
                self.scroll = self.scroll.saturating_sub(1);
                Nav::Stay
            }
            Action::Down => {
                self.scroll = self.scroll.saturating_add(1);
                Nav::Stay
            }
            Action::PageUp => {
                self.scroll = self.scroll.saturating_sub(self.view_h);
                Nav::Stay
            }
            Action::PageDown => {
                self.scroll = self.scroll.saturating_add(self.view_h);
                Nav::Stay
            }
            Action::Home => {
                self.scroll = 0;
                Nav::Stay
            }
            Action::End => {
                self.scroll = u16::MAX;
                Nav::Stay
            }
            Action::Scroll { lines, .. } => {
                let v = self.scroll as i32 + *lines as i32;
                self.scroll = v.clamp(0, u16::MAX as i32) as u16;
                Nav::Stay
            }
            _ => Nav::Ignored,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::action::Target;
    use crate::tui::app::LoadedJob;
    use crate::tui::plan_view::tests::{dmarc_job, dmarc_plan, rules_job, rules_plan, sample_plan};
    use crate::tui::testkit::*;
    use crossterm::event::KeyCode;

    fn tui(plan: crate::engine::Plan, item: usize) -> crate::tui::shell::Tui {
        let mut t = test_tui();
        t.app.job = Some(LoadedJob {
            job: dmarc_job(),
            path: None,
            dirty: false,
        });
        t.app.plan = Some(PlanView::new(plan, None));
        push(&mut t, Target::Preview);
        push(&mut t, Target::Detail { item });
        t
    }

    #[test]
    fn detail_update_shows_full_before_after() {
        let mut t = tui(dmarc_plan(), 4);
        assert_invariants(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(row(&b, 1).contains("Adım 2/4: Önizle › Ayrıntı"), "{s}");
        assert!(
            row(&b, 4).starts_with("┏▶ zeta.com · TXT _dmarc.zeta.com · ~ GÜNCELLENECEK"),
            "{s}"
        );
        assert!(row(&b, 4).ends_with(" [x] uygulanacak 3/3 ┓"), "{s}");
        assert!(
            s.contains("Neden: Kural 1 · E1 AYARLA · seçim: \"v=DMARC1\" ile başlayan"),
            "{s}"
        );
        assert!(
            s.contains("ÖNCE (şu an Cloudflare'de)") && s.contains("SONRA (uygulanırsa)"),
            "{s}"
        );
        assert!(s.contains("┃ İçerik      v=DMARC1; p=quarantine;"), "{s}");
        assert!(s.contains("rua=mailto:d@zeta.com"), "{s}");
        assert!(
            s.contains("TTL         3600                            3600 (korunur)"),
            "{s}"
        );
        assert!(
            s.contains("9f3e…c21a") && s.contains("(aynı kayıt güncellenir)"),
            "{s}"
        );
        assert!(
            s.contains("⚠ Eski kayıttaki rua=mailto:d@zeta.com yeni kayıtta YOK."),
            "{s}"
        );
        assert!(s.contains("Değişen: p=quarantine → p=none"), "{s}");
        assert!(
            row(&b, 22).contains("[ ◀ Önceki ]") && row(&b, 22).contains("‹Sonraki ▶›"),
            "{}",
            row(&b, 22)
        );
        // 120x40: ayni panel, daha genis sutunlar
        let b = render(&mut t, 120, 40);
        let s = text(&b);
        assert!(
            s.contains("İçerik      v=DMARC1; p=quarantine; rua=mailto:d@zeta.com"),
            "{s}"
        );
        assert_eq!(s.matches('┏').count(), 1);
    }

    #[test]
    fn detail_rule_reason_and_scroll() {
        // Çok kurallı iş: for_each kalemi
        let mut t = test_tui();
        t.app.job = Some(LoadedJob {
            job: rules_job(),
            path: None,
            dirty: false,
        });
        let plan = rules_plan();
        let item = plan
            .items
            .iter()
            .position(|i| i.rule_index == Some(2) && i.zone_name == "alpha.com.tr")
            .unwrap();
        t.app.plan = Some(PlanView::new(plan, None));
        push(&mut t, Target::Preview);
        push(&mut t, Target::Detail { item });
        assert_invariants(&mut t);
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Neden: Kural 3 'Eski IP işaretle' · E1 AYARLA · seçim:"),
            "{s}"
        );
        assert!(s.contains("her kayıt: @"), "{s}");
        // Küçük pencerede kayar: kaydırma çubuğu + konum
        let mut p = dmarc_plan();
        p.items[4].after.as_mut().unwrap().content = "uzun-deger ".repeat(40);
        let mut t = tui(p, 4);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(s.contains('▼') && s.contains("1-15 / "), "{s}");
        key(&mut t, KeyCode::PageDown);
        let s2 = text(&render(&mut t, 80, 24));
        assert!(s2.contains("16-") || s2.contains("-2"), "{s2}");
        assert_ne!(s, s2);
        let _ = render(&mut t, 120, 40);
    }

    #[test]
    fn detail_create_delete_and_navigation() {
        let mut t = tui(sample_plan(), 0);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("(yok, yeni eklenecek)"), "{s}");
        assert!(s.contains("+ EKLENECEK") && s.contains("1/3"), "{s}");
        assert!(!s.contains("seçimine uymadı"), "{s}");
        // Aynı adda seçime uymayan kayıt varsa "(yok)" yanında söylenir.
        let mut p = sample_plan();
        let i = p
            .items
            .iter()
            .position(|i| i.kind == ItemKind::Create)
            .unwrap();
        p.items[i].unmatched = vec!["v=DMARC1; p=quarantine".into()];
        let mut t2 = tui(p, 0);
        let s = text(&render(&mut t2, 80, 24));
        assert!(
            s.contains("Bu adda 1 TXT kaydı var ama \"hangisi\"") && s.contains("p=quarantine"),
            "{s}"
        );
        // → sonraki: beta Update, sonra beta Delete
        key(&mut t, KeyCode::Right);
        key(&mut t, KeyCode::Right);
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("- SİLİNECEK") && s.contains("(kayıt silinecek)"),
            "{s}"
        );
        assert!(s.contains("Bu kayıt tamamen kaldırılacak"), "{s}");
        assert_eq!(
            t.app.plan.as_ref().unwrap().cursor,
            2,
            "P1 imleci de ilerler"
        );
        // Space: isaret
        ch(&mut t, ' ');
        assert!(!t.app.plan.as_ref().unwrap().plan.items[5].selected);
        assert!(text(&render(&mut t, 80, 24)).contains("[ ] uygulanacak"));
        assert!(click_label(&mut t, "[ ] uygulanacak"));
        assert!(t.app.plan.as_ref().unwrap().plan.items[5].selected);
        // Teknik (JSON)
        assert!(click_label(&mut t, "[ Teknik (JSON) ]"));
        assert_eq!(t.modal_id(), Some("list"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("ÖNCE (before)"), "{s}");
        key(&mut t, KeyCode::Esc);
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Preview));
    }

    #[test]
    fn detail_conflict_nochange_and_rollback_labels() {
        let mut t = tui(dmarc_plan(), 3);
        // Cakisma sekmesinde degil ama kalem gosterilir
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("! ÇAKIŞMA") && s.contains("uygulanmaz"), "{s}");
        assert!(s.contains("2 ayrı _dmarc kaydı var"), "{s}");
        assert_invariants(&mut t);
        let mut t = tui(dmarc_plan(), 2);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Değişiklik yok: kayıt zaten bu değerde."), "{s}");
        // geri alma basliklari
        let mut t = test_tui();
        t.app.plan = Some(PlanView::new(
            dmarc_plan(),
            Some(crate::tui::plan_view::RollbackCtx {
                of_run: "r".into(),
                job: dmarc_job(),
            }),
        ));
        push(&mut t, Target::Detail { item: 1 });
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            s.contains("ŞU AN (Cloudflare'de)") && s.contains("GERİ ALINCA"),
            "{s}"
        );
        assert!(row(&b, 1).contains("GERİ ALMA"), "{s}");
        // gecersiz kalem: bos durum
        let mut t = test_tui();
        push(&mut t, Target::Detail { item: 9 });
        assert_invariants(&mut t);
        assert!(text(&render(&mut t, 80, 24)).contains("artık önizlemede yok"));
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
    }
}
