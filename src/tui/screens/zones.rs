//! D1 — Alan adlarım (`zones`, `zones --mx`, `--account-id`) (v2 §4.5: alan
//! adları `Table` + kaydırma çubuğu + MX okunurken `LineGauge`; seçili satır paneli).
//!
//! - Önce alan adı listesi okunur (`QueryKind::Zones`, CLI `zones`); "E-posta sunucusunu (MX)
//!   göster" kutusu açıksa ve alan adı sayısı ≤ 200 ise ardından MX okunur (`QueryKind::ZonesMx`,
//!   CLI `zones --mx`). Daha fazlasında kutu kapalı başlar ve yanında kaç istek yapılacağı yazar.
//! - Sonuçlar Core tarafından `app.zone_cache` / `app.mx_cache`'e yazılır (düzenleyici önerileri).
//! - Hiçbir şey DEĞİŞMEZ: yalnız okuma. MX okuması `[ Durdur ]` ile iptal edilebilir.

use std::collections::BTreeMap;

use ratatui::layout::{Constraint, Rect};
use ratatui::text::Line;
use ratatui::Frame;

use super::accounts::kit::{content_focus, put, step_focus};
use crate::model::{normalize_content, DnsRecord, Zone};
use crate::query::{account_label, mx_display, ZoneMx};
use crate::tui::action::{Action, EditorStart, Nav, Prefill, RecordsPrefill, StartPoint, Target};
use crate::tui::app::{App, BgMsg, QueryKind, QueryResult, StatusLevel};
use crate::tui::hit::{ButtonId, FieldId, HitMap, HitTarget, ListId};
use crate::tui::input::TextInput;
use crate::tui::modals::theme_of;
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::text::accounts_text::{zone_status_long_tr, zone_status_tr};
use crate::tui::text::{first_line, mask_secrets, truncate, with_ek_i};
use crate::tui::widgets::button_bar::render_inline;
use crate::tui::widgets::check_list::{ListCursor, ListEvent};
use crate::tui::widgets::field::render_input;
use crate::tui::widgets::radio::render_checkbox;
use crate::tui::widgets::table::{self, Column, TableSpec};
use crate::tui::widgets::{empty, gauge, panel, row, scrollbar, sub, width_of};

const LIST: ListId = ListId("zones.list");
const ID_SEARCH: FieldId = FieldId("zones.search");
const ID_MX: FieldId = FieldId("zones.mx");
const ID_ACC: FieldId = FieldId("zones.account_id");
const BTN_ADV: ButtonId = ButtonId("zones.adv");
const BTN_APPLY: ButtonId = ButtonId("zones.apply");
const BTN_STOP: ButtonId = ButtonId("zones.stop");
const BTN_CLEAR: ButtonId = ButtonId("zones.clear");
const BTN_ACCOUNTS: ButtonId = ButtonId("zones.accounts");
const BTN_RETRY: ButtonId = ButtonId("zones.retry");
/// Bu sayıdan fazla alan adında MX kutusu kapalı başlar.
pub const MX_AUTO_LIMIT: usize = 200;
const SEARCH_W: u16 = 14;
const ACC_W: u16 = 34;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ZF {
    Search,
    Mx,
    List,
    Adv,
    AccountId,
    Apply,
}

/// Satır verisi: alan adı + (okunduysa) MX kayıtları.
#[derive(Debug, Clone)]
pub struct ZoneRow {
    pub zone: Zone,
    /// `None` = MX okunmadı; `Some(Err)` = okunamadı.
    pub mx: Option<Result<Vec<DnsRecord>, String>>,
}

/// Süren sorgu aşaması.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Idle,
    Zones,
    Mx,
}

pub struct Zones {
    search: TextInput,
    mx_on: bool,
    /// Kullanıcı kutuya dokundu mu? (Dokunmadıysa >200'de otomatik kapanır.)
    mx_touched: bool,
    adv_open: bool,
    account_id: TextInput,
    /// Son sorgunun account_id'si (Uygula ile değişir).
    acc_used: Option<String>,
    rows: Option<Vec<ZoneRow>>,
    error: Option<String>,
    stage: Stage,
    gen: u64,
    cursor: ListCursor,
    focus: ZF,
    started: bool,
    just_shown: bool,
}

/// D1 — Alan adlarım.
pub fn new() -> Box<dyn Screen> {
    Box::new(Zones::new())
}

impl Default for Zones {
    fn default() -> Self {
        Self::new()
    }
}

/// Satırın ilk (en düşük öncelikli) MX sunucusu.
pub fn first_mx(recs: &[DnsRecord]) -> Option<String> {
    let mut v: Vec<&DnsRecord> = recs.iter().collect();
    v.sort_by_key(|r| r.priority.unwrap_or(0));
    v.first().map(|r| normalize_content("MX", &r.content))
}

/// MX dağılımı: ilk MX sunucusuna göre sayım (çoktan aza), MX'siz alan adları `(yok)`.
pub fn mx_distribution(rows: &[ZoneRow]) -> Vec<(String, usize)> {
    let mut m: BTreeMap<String, usize> = BTreeMap::new();
    for r in rows {
        if let Some(Ok(v)) = &r.mx {
            let k = first_mx(v).unwrap_or_else(|| "(yok)".into());
            *m.entry(k).or_default() += 1;
        }
    }
    let mut v: Vec<(String, usize)> = m.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

impl Zones {
    fn new() -> Self {
        Zones {
            search: TextInput::default(),
            mx_on: true,
            mx_touched: false,
            adv_open: false,
            account_id: TextInput::default(),
            acc_used: None,
            rows: None,
            error: None,
            stage: Stage::Idle,
            gen: 0,
            cursor: ListCursor::default(),
            focus: ZF::List,
            started: false,
            just_shown: false,
        }
    }

    /// Hesap ayarındaki Account ID ile ilk değerleri hazırlar (CLI: `--account-id` > profil).
    fn init_from(&mut self, app: &App) {
        let acc = app.profile_account_id().filter(|a| !a.trim().is_empty());
        self.account_id.set(acc.as_deref().unwrap_or(""));
        self.acc_used = acc;
    }

    fn start_zones(&mut self, app: &mut App) {
        self.started = true;
        self.error = None;
        self.gen = app.start_query(QueryKind::Zones {
            account_id: self.acc_used.clone(),
        });
        self.stage = if self.gen == 0 {
            self.error = Some(start_error(app));
            Stage::Idle
        } else {
            Stage::Zones
        };
    }

    fn start_mx(&mut self, app: &mut App) {
        self.error = None;
        self.gen = app.start_query(QueryKind::ZonesMx {
            account_id: self.acc_used.clone(),
        });
        self.stage = if self.gen == 0 {
            self.error = Some(start_error(app));
            Stage::Idle
        } else {
            Stage::Mx
        };
    }

    /// Önbellekte bu hesap + account_id için veri varsa kullanır.
    fn load_cached(&mut self, app: &App) -> bool {
        let p = app.profile.clone().unwrap_or_default();
        if self.mx_on {
            if let Some(c) = &app.mx_cache {
                if c.profile == p && c.account_id == self.acc_used {
                    self.rows = Some(rows_from_mx(&c.zones));
                    return true;
                }
            }
            return false;
        }
        if let Some(c) = &app.zone_cache {
            if c.profile == p && c.account_id == self.acc_used {
                self.rows = Some(
                    c.zones
                        .iter()
                        .map(|z| ZoneRow {
                            zone: z.clone(),
                            mx: None,
                        })
                        .collect(),
                );
                return true;
            }
        }
        false
    }

    fn refresh(&mut self, app: &mut App) {
        self.rows = None;
        self.start_zones(app);
    }

    fn stop(&mut self, app: &mut App) {
        app.cancel_query();
        let was_mx = self.stage == Stage::Mx;
        self.stage = Stage::Idle;
        if was_mx {
            self.mx_on = false;
            self.mx_touched = true;
            app.set_info("MX okuması durduruldu. Hiçbir şey değişmedi.");
        } else {
            app.set_info("Okuma durduruldu. Hiçbir şey değişmedi.");
        }
    }

    fn toggle_mx(&mut self, app: &mut App) {
        self.mx_on = !self.mx_on;
        self.mx_touched = true;
        if self.mx_on {
            let have = self
                .rows
                .as_ref()
                .is_some_and(|r| !r.is_empty() && r.iter().all(|x| x.mx.is_some()));
            if !have && self.stage == Stage::Idle {
                self.start_mx(app);
            }
        } else if self.stage == Stage::Mx {
            app.cancel_query();
            self.stage = Stage::Idle;
        }
    }

    fn apply_account(&mut self, app: &mut App) {
        let v = self.account_id.trimmed();
        self.acc_used = if v.is_empty() { None } else { Some(v) };
        self.refresh(app);
    }

    fn filtered(&self) -> Vec<usize> {
        let Some(rows) = &self.rows else {
            return vec![];
        };
        let q = self.search.trimmed().to_lowercase();
        rows.iter()
            .enumerate()
            .filter(|(_, r)| {
                q.is_empty()
                    || r.zone.name.to_lowercase().contains(&q)
                    || r.mx
                        .as_ref()
                        .and_then(|m| m.as_ref().ok())
                        .is_some_and(|m| mx_display(m).to_lowercase().contains(&q))
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn selected(&self) -> Option<&ZoneRow> {
        let f = self.filtered();
        let i = *f.get(self.cursor.cursor)?;
        self.rows.as_ref()?.get(i)
    }

    fn stops(&self) -> Vec<ZF> {
        let mut v = vec![ZF::Search, ZF::Mx];
        if !self.filtered().is_empty() {
            v.push(ZF::List);
        }
        v.push(ZF::Adv);
        if self.adv_open {
            v.push(ZF::AccountId);
            v.push(ZF::Apply);
        }
        v
    }

    fn dmarc_target(&self) -> Option<Target> {
        let mx = self
            .selected()?
            .mx
            .as_ref()?
            .as_ref()
            .ok()
            .and_then(|v| first_mx(v))?;
        Some(Target::Editor(EditorStart::New {
            start: StartPoint::Dmarc,
            prefill: Prefill {
                dmarc_mx: Some(mx),
                ..Default::default()
            },
        }))
    }

    fn dmarc_reason(&self) -> &'static str {
        match self.selected() {
            None => "Listede seçili alan adı yok",
            Some(r) => match &r.mx {
                None => {
                    "MX gösterilmiyor: önce \"E-posta sunucusunu (MX) göster\" kutusunu işaretleyin"
                }
                Some(Err(_)) => "Bu alan adının MX kaydı okunamadı",
                Some(Ok(_)) => "Bu alan adında MX yok",
            },
        }
    }

    fn records_target(&self) -> Option<Target> {
        let z = self.selected()?.zone.name.clone();
        Some(Target::Records {
            prefill: RecordsPrefill { zones: Some(z) },
        })
    }

    fn row_cells(&self, r: &ZoneRow, ascii: bool) -> Vec<Line<'static>> {
        let mx = match &r.mx {
            None if self.mx_on => "…".to_string(),
            None => String::new(),
            Some(Ok(v)) if v.is_empty() => "(yok)".into(),
            Some(Ok(v)) => mx_display(v),
            Some(Err(_)) => "✗ okunamadı".into(),
        };
        vec![
            Line::raw(r.zone.name.clone()),
            Line::raw(zone_status_tr(&r.zone.status, ascii)),
            Line::raw(mx),
        ]
    }

    fn panel_lines(&self, app: &App, width: usize) -> Vec<String> {
        let g = theme_of(app).g;
        let rows = self.rows.as_deref().unwrap_or(&[]);
        let mut v = vec![];
        if let Some(r) = self.selected() {
            let acc = account_label(&r.zone);
            v.push(format!(
                "Durum: {} · Cloudflare hesabı: {acc} · Kimlik: {}",
                zone_status_long_tr(&r.zone.status),
                truncate(&r.zone.id, 7)
            ));
            v.push(match &r.mx {
                None => "MX: (gösterilmiyor — kutuyu işaretleyin)".into(),
                Some(Ok(m)) if m.is_empty() => "MX: (yok — bu alan adına e-posta gelmiyor)".into(),
                Some(Ok(m)) => format!("MX: {}", mx_display(m)),
                Some(Err(e)) => format!("MX: {} okunamadı: {}", g.err, mask_secrets(first_line(e))),
            });
        }
        // MX dagilimi kendi satirinda; sigmayan degerler "… +N diğer" (yarim kalmaz).
        let dist = mx_distribution(rows);
        let errs = rows.iter().filter(|r| matches!(r.mx, Some(Err(_)))).count();
        if !dist.is_empty() {
            let mut line = "MX dağılımı:".to_string();
            let mut shown = 0;
            for (i, (h, n)) in dist.iter().enumerate() {
                let part = format!("{}{h} {n}", if i == 0 { " " } else { " · " });
                let rest = dist.len() - i - 1;
                let tail = if rest > 0 {
                    format!(" … +{rest} diğer")
                } else {
                    String::new()
                };
                if width_of(&line) + width_of(&part) + width_of(&tail) > width as u16 {
                    break;
                }
                line.push_str(&part);
                shown += 1;
            }
            if shown < dist.len() {
                line.push_str(&format!(" … +{} diğer", dist.len() - shown));
            }
            if errs > 0 {
                line.push_str(&format!(" · okunamayan: {errs}"));
            }
            v.push(line);
        }
        let note = format!(
            "\"{} bekliyor\" (kurulumu bitmemiş) alan adları işlere varsayılan girmez.",
            if theme_of(app).ascii { "o" } else { "○" }
        );
        v.push(note);
        v
    }
}

fn start_error(app: &App) -> String {
    app.status
        .as_ref()
        .filter(|s| s.level == StatusLevel::Error)
        .map(|s| s.text.clone())
        .unwrap_or_else(|| "Sorgu başlatılamadı.".into())
}

fn rows_from_mx(v: &[ZoneMx]) -> Vec<ZoneRow> {
    v.iter()
        .map(|z| ZoneRow {
            zone: z.zone.clone(),
            mx: Some(z.mx.clone()),
        })
        .collect()
}

impl Screen for Zones {
    fn id(&self) -> ScreenId {
        ScreenId::Zones
    }

    fn step(&self, _app: &App) -> StepLine {
        StepLine::from_menu("Alan adlarım", Safety::NoChange)
    }

    fn info(&self, _app: &App) -> [String; 2] {
        [
            "Hesaptaki alan adları (domain) ve e-postaların gittiği sunucular (MX).".into(),
            "→ Şimdi: aramayla daraltın; bir satırdan iş başlatabilirsiniz.".into(),
        ]
    }

    fn buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        let dmarc_ok = self.dmarc_target().is_some();
        vec![
            ButtonSpec::new("dmarc", "DMARC işi başlat")
                .key('N')
                .primary()
                .enabled_if(dmarc_ok, self.dmarc_reason()),
            ButtonSpec::new("records", "Kayıtlarını ara")
                .key('/')
                .enabled_if(self.selected().is_some(), "Listede seçili alan adı yok"),
            ButtonSpec::new("refresh", "Yenile").key('Y'),
            ButtonSpec::new("back", "Geri"),
        ]
    }

    fn idle_message(&self, _app: &App) -> Option<String> {
        Some("Arama hem alan adında hem MX değerinde arar.".into())
    }

    fn key_hint(&self, _app: &App) -> Option<String> {
        Some(" ↑↓ hareket · Enter kayıtlarını ara · Tab sonraki · Esc geri · F1 yardım".into())
    }

    fn focus_in_text(&self) -> bool {
        matches!(self.focus, ZF::Search | ZF::AccountId)
    }

    fn on_show(&mut self, app: &mut App) -> Nav {
        self.just_shown = true;
        if !self.started {
            self.started = true;
            self.init_from(app);
            if !self.load_cached(app) {
                self.start_zones(app);
            }
        } else if self.stage != Stage::Idle && app.query_gen() != self.gen {
            // Başka bir ekranın sorgusu bizimkini iptal etti: kaldığımız aşamayı yeniden başlat.
            match self.stage {
                Stage::Mx => self.start_mx(app),
                _ => self.start_zones(app),
            }
        }
        Nav::Stay
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let g = theme.g;
        let w = area.width;
        // r0: arama + MX kutusu + sayaç
        let r0 = row(area, 0);
        put(f, r0, 1, 0, "Ara:", theme.base());
        let sw = render_input(
            f,
            sub(r0, 6, w.saturating_sub(6)),
            &theme,
            hits,
            0,
            ID_SEARCH,
            &self.search,
            SEARCH_W,
            self.focus == ZF::Search,
            true,
        );
        let cx = 6 + sw + 2;
        let cw = render_checkbox(
            f,
            sub(r0, cx, w.saturating_sub(cx)),
            &theme,
            hits,
            0,
            ID_MX,
            "E-posta sunucusunu (MX) göster",
            self.mx_on,
            self.focus == ZF::Mx,
            true,
        );
        let total = self.rows.as_ref().map_or(0, Vec::len);
        let shown = self.filtered().len();
        let count = if self.rows.is_none() {
            String::new()
        } else if !self.mx_on && total > MX_AUTO_LIMIT && !self.mx_touched {
            format!("({total} istek yapılır)")
        } else if self.search.is_blank() {
            format!("{total} alan adı")
        } else {
            format!("{total} alan adından {}", with_ek_i(shown as u64))
        };
        // Sigmazsa kisa bicim (kesik "67 alan adından 6'" yerine "6/67").
        let count = if cx + cw + 2 + width_of(&count) > w && !self.search.is_blank() {
            format!("{shown}/{total}")
        } else {
            count
        };
        let x = (cx + cw + 2).max(w.saturating_sub(width_of(&count) + 1));
        put(f, r0, x, 0, &count, theme.base());

        // Gelişmiş satır(lar)ı alttan
        let adv_h: u16 = if self.adv_open { 2 } else { 1 };
        let adv_y = area.height.saturating_sub(adv_h);
        // Seçili alan adı paneli: 2 kenar + 4 satır
        let panel_h = 6u16.min(adv_y.saturating_sub(4));
        let panel_y = adv_y.saturating_sub(panel_h);
        let list_y = 1u16;
        let list_h = panel_y.saturating_sub(list_y);

        // Alan adları paneli (tablo / boş durumlar)
        let filtered = self.filtered();
        let la = Rect::new(area.x, area.y + list_y, w, list_h);
        let list_focus = content_focus(app) && self.focus == ZF::List;
        let content = panel::render(
            f,
            la,
            &theme,
            hits,
            0,
            &panel::Panel::new("Alan adları").focused(list_focus),
        );
        if let Some(e) = &self.error {
            let text = format!(
                "{} Alan adları alınamadı: {}. Hiçbir şey değişmedi.",
                g.err,
                mask_secrets(first_line(e))
            );
            empty::render(
                f,
                content,
                &theme,
                hits,
                0,
                &text,
                &[(BTN_RETRY, "Tekrar dene"), (BTN_ACCOUNTS, "Hesaplar")],
            );
        } else if self.rows.is_none() && self.stage != Stage::Idle {
            let text = format!("{} Cloudflare'den alan adları okunuyor…", g.ellipsis);
            empty::render(f, content, &theme, hits, 0, &text, &[]);
        } else if self.rows.is_none() {
            empty::render(
                f,
                content,
                &theme,
                hits,
                0,
                "Alan adları henüz okunmadı. Okumak hiçbir şeyi değiştirmez.",
                &[(BTN_RETRY, "Şimdi oku")],
            );
        } else if total == 0 {
            empty::render(
                f,
                content,
                &theme,
                hits,
                0,
                "Bu hesapta alan adı yok ya da token alan adlarını görme iznine (Zone · Read) \
                 sahip değil.",
                &[(BTN_ACCOUNTS, "Hesaplar")],
            );
        } else if filtered.is_empty() {
            let text = format!("'{}' ile eşleşen alan adı yok.", self.search.trimmed());
            empty::render(
                f,
                content,
                &theme,
                hits,
                0,
                &text,
                &[(BTN_CLEAR, "Aramayı temizle")],
            );
        } else {
            const COLS: [Column; 3] = [
                Column::new("Alan adı", Constraint::Length(20)),
                Column::new("Durum", Constraint::Length(11)),
                Column::new("E-posta sunucusu (MX)", Constraint::Fill(1)),
            ];
            let rows = self.rows.as_deref().unwrap_or(&[]);
            let mut cells = vec![];
            let mut styles = vec![];
            for &i in &filtered {
                let r = &rows[i];
                styles.push(match (&r.mx, r.zone.status.as_str()) {
                    (Some(Err(_)), _) => theme.danger(),
                    (_, "active") => theme.base(),
                    _ => theme.dim(),
                });
                cells.push(self.row_cells(r, theme.ascii));
            }
            let n = cells.len();
            table::render(
                f,
                content,
                &theme,
                hits,
                0,
                &TableSpec {
                    list: LIST,
                    columns: &COLS,
                    rows: cells,
                    row_style: styles,
                    focused: list_focus,
                    scrollbar: table::ScrollbarAt::Border(la),
                    ..Default::default()
                },
                &mut self.cursor,
            );
            if self.stage == Stage::Idle {
                panel::bottom_right(
                    f,
                    la,
                    Line::raw(scrollbar::position_text(
                        n,
                        self.cursor.offset,
                        self.cursor.view_h,
                    )),
                );
            }
        }
        // MX okunurken panel başlığında ilerleme (sayıyla).
        if let (Stage::Mx, Some((d, t))) = (self.stage, app.query_progress) {
            let gw = 26u16;
            if la.width > gw + 20 && la.height > 0 {
                let r = Rect::new(la.x + la.width - gw - 2, la.y, gw, 1);
                f.render_widget(ratatui::widgets::Clear, r);
                gauge::line(f, Rect::new(r.x + 1, r.y, gw - 2, 1), &theme, d, t, "MX");
            }
        }

        // Seçili alan adı paneli
        let title = self
            .selected()
            .map(|r| r.zone.name.clone())
            .unwrap_or_else(|| "Seçili alan adı".into());
        let pa = Rect::new(area.x, area.y + panel_y, w, panel_h);
        let pin = panel::render(f, pa, &theme, hits, 0, &panel::Panel::new(&title));
        let mut lines: Vec<String> = vec![];
        let tw = pin.width as usize;
        for l in self.panel_lines(app, tw) {
            lines.extend(crate::tui::text::wrap_text(&l, tw));
        }
        let progress_line = self.stage != Stage::Idle;
        let max_lines = (pin.height as usize).saturating_sub(usize::from(progress_line));
        for (py, l) in (0u16..).zip(lines.into_iter().take(max_lines)) {
            put(f, pin, 0, py, &l, theme.base());
        }
        if progress_line && pin.height > 0 {
            let y = pin.height - 1;
            let txt = match (self.stage, app.query_progress) {
                (Stage::Mx, Some((d, t))) => format!("MX kayıtları okunuyor… {d}/{t}"),
                (Stage::Mx, None) => "MX kayıtları okunuyor…".to_string(),
                _ => "Alan adları okunuyor…".to_string(),
            };
            let tw = put(f, pin, 0, y, &txt, theme.base());
            render_inline(
                f,
                pin.x + tw + 2,
                pin.y + y,
                pin.width.saturating_sub(tw + 2),
                &theme,
                hits,
                0,
                BTN_STOP,
                "Durdur",
                false,
                true,
            );
        }

        // Gelişmiş
        if adv_y < area.height {
            let label = format!(
                "Gelişmiş: Account ID {}",
                if self.adv_open { g.open } else { g.closed }
            );
            let bw = render_inline(
                f,
                area.x + 1,
                area.y + adv_y,
                w.saturating_sub(1),
                &theme,
                hits,
                0,
                BTN_ADV,
                &label,
                self.focus == ZF::Adv,
                true,
            );
            if self.adv_open {
                put(
                    f,
                    area,
                    1 + bw + 2,
                    adv_y,
                    "(boş = tümü; varsayılan: hesap ayarındaki)",
                    theme.dim(),
                );
                let r = row(area, adv_y + 1);
                put(f, r, 3, 0, "Account ID", theme.base());
                let fw = render_input(
                    f,
                    sub(r, 14, w.saturating_sub(14)),
                    &theme,
                    hits,
                    0,
                    ID_ACC,
                    &self.account_id,
                    ACC_W,
                    self.focus == ZF::AccountId,
                    true,
                );
                render_inline(
                    f,
                    r.x + 14 + fw + 2,
                    r.y,
                    w.saturating_sub(14 + fw + 2),
                    &theme,
                    hits,
                    0,
                    BTN_APPLY,
                    "Uygula",
                    self.focus == ZF::Apply,
                    true,
                );
            } else if let Some(a) = &self.acc_used {
                put(
                    f,
                    area,
                    1 + bw + 2,
                    adv_y,
                    &format!("(kısıt: {a})"),
                    theme.dim(),
                );
            }
        }
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        let stops = self.stops();
        if !stops.contains(&self.focus) {
            // Liste yoksa yazı alanı değil onay kutusu: harf kısayolları (Y, N, /) çalışır.
            self.focus = if stops.contains(&ZF::List) {
                ZF::List
            } else {
                ZF::Mx
            };
        }
        let n = self.filtered().len();
        match act {
            Action::Tick | Action::ModalAnswer { .. } => Nav::Stay,
            Action::FocusEnter { from_end } => {
                if std::mem::take(&mut self.just_shown) && !*from_end && stops.contains(&self.focus)
                {
                    return Nav::Stay;
                }
                self.focus = if *from_end {
                    *stops.last().unwrap_or(&ZF::Search)
                } else {
                    stops[0]
                };
                Nav::Stay
            }
            Action::FocusNext => match step_focus(&stops, self.focus, true) {
                Some(f) => {
                    self.focus = f;
                    Nav::Stay
                }
                None => Nav::Ignored,
            },
            Action::FocusPrev => match step_focus(&stops, self.focus, false) {
                Some(f) => {
                    self.focus = f;
                    Nav::Stay
                }
                None => Nav::Ignored,
            },
            Action::Back if self.focus == ZF::Search && !self.search.is_blank() => {
                self.search.clear();
                self.cursor = ListCursor::default();
                Nav::Stay
            }
            Action::Press(ButtonId("dmarc")) => match self.dmarc_target() {
                Some(t) => Nav::Push(t),
                None => Nav::Stay,
            },
            Action::Press(ButtonId("records")) => match self.records_target() {
                Some(t) => Nav::Push(t),
                None => Nav::Stay,
            },
            Action::Press(ButtonId("refresh")) | Action::Press(BTN_RETRY) => {
                self.refresh(app);
                Nav::Stay
            }
            Action::Press(ButtonId("back")) => Nav::Pop,
            Action::Press(BTN_STOP) => {
                self.stop(app);
                Nav::Stay
            }
            Action::Press(BTN_CLEAR) => {
                self.search.clear();
                self.cursor = ListCursor::default();
                self.focus = ZF::Search;
                Nav::Stay
            }
            Action::Press(BTN_ACCOUNTS) => Nav::Push(Target::Accounts),
            Action::Press(BTN_ADV) => {
                self.adv_open = !self.adv_open;
                self.focus = if self.adv_open {
                    ZF::AccountId
                } else {
                    ZF::Adv
                };
                Nav::Stay
            }
            Action::Press(BTN_APPLY) => {
                self.apply_account(app);
                Nav::Stay
            }
            Action::Click {
                target: HitTarget::Field(id),
                ..
            } if *id == ID_SEARCH || *id == ID_ACC => {
                let (fz, w) = if *id == ID_SEARCH {
                    (ZF::Search, SEARCH_W)
                } else {
                    (ZF::AccountId, ACC_W)
                };
                self.focus = fz;
                let col = app.click_col.unwrap_or(0) as usize;
                let inp = if fz == ZF::Search {
                    &mut self.search
                } else {
                    &mut self.account_id
                };
                inp.click_at(col, w as usize);
                Nav::Stay
            }
            Action::Click {
                target: HitTarget::Toggle(ID_MX),
                ..
            } => {
                self.focus = ZF::Mx;
                self.toggle_mx(app);
                Nav::Stay
            }
            Action::Input(k) if matches!(self.focus, ZF::Search | ZF::AccountId) => {
                if self.focus == ZF::Search {
                    if self.search.handle_key(*k) {
                        self.cursor = ListCursor::default();
                    }
                } else {
                    self.account_id.handle_key(*k);
                }
                Nav::Stay
            }
            Action::Paste(s) if matches!(self.focus, ZF::Search | ZF::AccountId) => {
                if self.focus == ZF::Search {
                    self.search.paste(s);
                    self.cursor = ListCursor::default();
                } else {
                    self.account_id.paste(s);
                }
                Nav::Stay
            }
            Action::Activate if self.focus == ZF::Search => {
                self.focus = if n > 0 { ZF::List } else { ZF::Mx };
                Nav::Stay
            }
            Action::Activate if self.focus == ZF::AccountId => {
                self.apply_account(app);
                Nav::Stay
            }
            Action::Activate | Action::Toggle if self.focus == ZF::Mx => {
                self.toggle_mx(app);
                Nav::Stay
            }
            Action::Activate | Action::Toggle if self.focus == ZF::Adv => {
                self.on_action(&Action::Press(BTN_ADV), app)
            }
            Action::Activate | Action::Toggle if self.focus == ZF::Apply => {
                self.apply_account(app);
                Nav::Stay
            }
            other => {
                if matches!(other, Action::Up | Action::Down)
                    && !matches!(self.focus, ZF::List)
                    && n > 0
                {
                    self.focus = ZF::List;
                    return Nav::Stay;
                }
                match self.cursor.handle(other, LIST, n) {
                    ListEvent::Activate(_) => match self.records_target() {
                        Some(t) => Nav::Push(t),
                        None => Nav::Stay,
                    },
                    ListEvent::None => match other {
                        Action::Click { .. } | Action::Input(_) | Action::Toggle => Nav::Stay,
                        _ => Nav::Ignored,
                    },
                    _ => {
                        if matches!(other, Action::Click { .. }) {
                            self.focus = ZF::List;
                        }
                        Nav::Stay
                    }
                }
            }
        }
    }

    fn on_bg(&mut self, msg: &BgMsg, app: &mut App) -> Nav {
        let BgMsg::Query { gen, result } = msg else {
            return Nav::Stay;
        };
        if *gen != self.gen || self.gen == 0 {
            return Nav::Stay;
        }
        let stage = self.stage;
        self.stage = Stage::Idle;
        match result {
            Ok(QueryResult::Zones(z)) => {
                if self.focus == ZF::Mx && !z.is_empty() {
                    self.focus = ZF::List;
                }
                self.rows = Some(
                    z.iter()
                        .map(|z| ZoneRow {
                            zone: z.clone(),
                            mx: None,
                        })
                        .collect(),
                );
                self.cursor.clamp(self.filtered().len());
                if self.mx_on {
                    if !self.mx_touched && z.len() > MX_AUTO_LIMIT {
                        self.mx_on = false;
                    } else if !z.is_empty() {
                        self.start_mx(app);
                    }
                }
            }
            Ok(QueryResult::ZonesMx(v)) => {
                self.rows = Some(rows_from_mx(v));
                self.cursor.clamp(self.filtered().len());
            }
            Ok(_) => {}
            Err(e) => {
                if stage == Stage::Mx && self.rows.is_some() {
                    app.set_error(format!(
                        "MX kayıtları okunamadı: {}",
                        mask_secrets(first_line(e))
                    ));
                    self.mx_on = false;
                } else {
                    self.error = Some(e.clone());
                }
            }
        }
        Nav::Stay
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::Account;
    use crate::tui::shell::Tui;
    use crate::tui::testkit::*;
    use crossterm::event::KeyCode;

    pub fn zone(name: &str, status: &str) -> Zone {
        Zone {
            id: format!("{name}-id-9be41c"),
            name: name.into(),
            status: status.into(),
            account: Some(Account {
                id: "acc".into(),
                name: "Ornek Hesap".into(),
            }),
        }
    }

    pub fn mx(prio: u16, host: &str) -> DnsRecord {
        serde_json::from_value(serde_json::json!({
            "id": format!("mx-{host}-{prio}"),
            "type": "MX",
            "name": "x",
            "content": host,
            "ttl": 1,
            "priority": prio,
        }))
        .unwrap()
    }

    fn sample() -> Vec<ZoneRow> {
        let mail = || Some(Ok(vec![mx(10, "mail.example.net")]));
        vec![
            ZoneRow {
                zone: zone("alpha.com.tr", "active"),
                mx: mail(),
            },
            ZoneRow {
                zone: zone("beta.com", "active"),
                mx: mail(),
            },
            ZoneRow {
                zone: zone("gmail-li.org", "active"),
                mx: Some(Ok(vec![
                    mx(1, "aspmx.l.google.com"),
                    mx(5, "alt1.aspmx.l.google.com"),
                ])),
            },
            ZoneRow {
                zone: zone("kappa.org", "pending"),
                mx: mail(),
            },
            ZoneRow {
                zone: zone("bos.net", "active"),
                mx: Some(Ok(vec![])),
            },
            ZoneRow {
                zone: zone("hata.net", "active"),
                mx: Some(Err("Cloudflare API hatasi (HTTP 403): yetki".into())),
            },
        ]
    }

    fn d1(rows: Option<Vec<ZoneRow>>) -> Tui {
        let mut t = test_tui();
        let mut z = Zones::new();
        z.started = true;
        z.rows = rows;
        t.stack.push(Box::new(z));
        t
    }

    #[test]
    fn d1_renders_mx_on_and_panel() {
        let mut t = d1(Some(sample()));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Ana menü › Alan adlarım · Bu ekranda hiçbir şey değişmez"),
            "{s}"
        );
        assert!(s.contains("[x] E-posta sunucusunu (MX) göster"), "{s}");
        assert!(s.contains("6 alan adı"), "{s}");
        assert!(
            s.contains("alpha.com.tr         ✓ etkin     10 mail.example.net"),
            "{s}"
        );
        assert!(s.contains("kappa.org            ○ bekliyor"), "{s}");
        assert!(s.contains("✗ okunamadı"), "{s}");
        assert!(s.contains("╭ alpha.com.tr"), "{s}");
        assert!(
            s.contains("Durum: etkin (active) · Cloudflare hesabı: Ornek Hesap"),
            "{s}"
        );
        assert!(s.contains("MX: 10 mail.example.net"), "{s}");
        assert!(s.contains("mail.example.net 3"), "{s}");
        assert!(s.contains("[ Gelişmiş: Account ID ▸ ]"), "{s}");
        assert!(s.contains("[ DMARC işi başlat (N) ]"), "{s}");
        assert!(s.contains("[ Kayıtlarını ara (/) ]"), "{s}");
        assert_invariants(&mut t);
    }

    #[test]
    fn d1_search_filters_and_empty_states() {
        let mut t = d1(Some(sample()));
        assert!(click_label(&mut t, "[ ____"));
        for c in "example".chars() {
            ch(&mut t, c);
        }
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("6 alan adından 3'ü"), "{s}");
        assert!(!s.contains("gmail-li.org"), "{s}");
        // MX değerinde de arar
        key(&mut t, KeyCode::Esc); // aramayı temizler
        for c in "google".chars() {
            ch(&mut t, c);
        }
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("gmail-li.org"), "{s}");
        assert!(s.contains("6 alan adından 1'i"), "{s}");
        // Eşleşme yok
        for c in "zzz".chars() {
            ch(&mut t, c);
        }
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("'googlezzz' ile eşleşen alan adı yok."), "{s}");
        assert!(s.contains("[ Aramayı temizle ]"), "{s}");
        assert!(s.contains("‹DMARC işi başlat (N)›"), "{s}");
        assert!(click_label(&mut t, "[ Aramayı temizle ]"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("alpha.com.tr"), "{s}");
        // Hesapta alan adı yok
        let mut t = d1(Some(vec![]));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Bu hesapta alan adı yok"), "{s}");
        assert!(s.contains("[ Hesaplar ]"), "{s}");
        assert_invariants(&mut t);
        // Okunmadı (durduruldu)
        let mut t = d1(None);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Alan adları henüz okunmadı."), "{s}");
        assert!(s.contains("[ Şimdi oku ]"), "{s}");
        assert_invariants(&mut t);
        // Yükleniyor
        let mut t = test_tui();
        let mut z = Zones::new();
        z.started = true;
        z.stage = Stage::Zones;
        z.gen = 77;
        t.stack.push(Box::new(z));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Cloudflare'den alan adları okunuyor"), "{s}");
        assert!(s.contains("Alan adları okunuyor…  [ Durdur ]"), "{s}");
        assert_invariants(&mut t);
    }

    #[test]
    fn d1_dmarc_and_records_targets() {
        let mut t = d1(Some(sample()));
        // alpha.com.tr seçili → DMARC işi: Editor(New{Dmarc, dmarc_mx})
        let z = Zones {
            rows: Some(sample()),
            ..Zones::new()
        };
        match z.dmarc_target() {
            Some(Target::Editor(EditorStart::New {
                start: StartPoint::Dmarc,
                prefill,
            })) => assert_eq!(prefill.dmarc_mx.as_deref(), Some("mail.example.net")),
            other => panic!("{other:?}"),
        }
        match z.records_target() {
            Some(Target::Records { prefill }) => {
                assert_eq!(prefill.zones.as_deref(), Some("alpha.com.tr"))
            }
            other => panic!("{other:?}"),
        }
        // Enter = kayıtlarını ara → D2
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.top_id(), Some(ScreenId::Records));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("alpha.com.tr"), "D2 alan adı dolu gelir\n{s}");
        key(&mut t, KeyCode::Esc);
        // MX'siz satırda DMARC devre dışı
        let mut t = d1(Some(sample()));
        for _ in 0..4 {
            key(&mut t, KeyCode::Down);
        }
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("╭ bos.net"), "{s}");
        assert!(s.contains("‹DMARC işi başlat (N)›"), "{s}");
        ch(&mut t, 'n');
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Bu alan adında MX yok"), "{s}");
        // MX'li satırda DMARC → E1
        key(&mut t, KeyCode::Home);
        ch(&mut t, 'n');
        assert!(t.top_id() == Some(ScreenId::Editor));
    }

    #[test]
    fn d1_mx_off_progress_and_gen_filter() {
        // MX kapalı: yalnız alan adları
        let mut t = test_tui();
        t.app.cancel_query();
        let g = t.app.query_gen();
        let mut z = Zones::new();
        z.started = true;
        z.mx_on = false;
        z.mx_touched = true;
        z.stage = Stage::Zones;
        z.gen = g;
        t.stack.push(Box::new(z));
        // eski nesil yok sayılır
        bg(
            &mut t,
            BgMsg::Query {
                gen: g - 1,
                result: Ok(QueryResult::Zones(vec![zone("eski.com", "active")])),
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(!s.contains("eski.com"), "{s}");
        bg(
            &mut t,
            BgMsg::Query {
                gen: g,
                result: Ok(QueryResult::Zones(vec![
                    zone("a.com", "active"),
                    zone("b.com", "pending"),
                ])),
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("[ ] E-posta sunucusunu (MX) göster"), "{s}");
        assert!(s.contains("a.com"), "{s}");
        assert!(s.contains("MX: (gösterilmiyor"), "{s}");
        assert!(s.contains("‹DMARC işi başlat (N)›"), "{s}");
        assert_invariants(&mut t);
        // MX okunurken ilerleme + Durdur
        let mut t = test_tui();
        let mut z = Zones::new();
        z.started = true;
        z.rows = Some(vec![ZoneRow {
            zone: zone("a.com", "active"),
            mx: None,
        }]);
        z.stage = Stage::Mx;
        z.gen = 99;
        t.stack.push(Box::new(z));
        t.app.query_progress = Some((34, 66));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("MX kayıtları okunuyor… 34/66"), "{s}");
        assert!(s.contains("[ Durdur ]"), "{s}");
        assert_invariants(&mut t);
        assert!(click_label(&mut t, "[ Durdur ]"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("[ ] E-posta sunucusunu (MX) göster"), "{s}");
        assert!(s.contains("MX okuması durduruldu"), "{s}");
    }

    #[test]
    fn d1_error_and_advanced_account_id() {
        let mut t = test_tui();
        let mut z = Zones::new();
        z.started = true;
        z.error = Some(
            "Cloudflare API hatasi (HTTP 403): Bearer abcdefabcdefabcdefabcdefabcdefabcdef".into(),
        );
        t.stack.push(Box::new(z));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("✗ Alan adları alınamadı"), "{s}");
        assert!(!s.contains("abcdefabcdef"), "{s}");
        assert!(s.contains("[ Tekrar dene ]"), "{s}");
        assert_invariants(&mut t);
        let mut t = d1(Some(sample()));
        assert!(click_label(&mut t, "[ Gelişmiş: Account ID ▸ ]"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("[ Gelişmiş: Account ID ▾ ]"), "{s}");
        assert!(
            s.contains("(boş = tümü; varsayılan: hesap ayarındaki)"),
            "{s}"
        );
        assert!(s.contains("[ Uygula ]"), "{s}");
        assert_invariants(&mut t);
        for c in "acc-x".chars() {
            ch(&mut t, c);
        }
        assert!(click_label(&mut t, "[ Uygula ]"));
        // Uygula: yeniden okuma başlatılmaya çalışılır (test ortamında token yok → hata)
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("alınamadı") || s.contains("okunuyor"), "{s}");
    }

    #[test]
    fn mx_distribution_counts_first_mx() {
        let d = mx_distribution(&sample());
        assert_eq!(d[0], ("mail.example.net".to_string(), 3));
        assert!(d.contains(&("aspmx.l.google.com".to_string(), 1)));
        assert!(d.contains(&("(yok)".to_string(), 1)));
        assert_eq!(first_mx(&[mx(20, "b"), mx(10, "a")]).as_deref(), Some("a"));
    }

    /// v2 görünümü: odak paneli + tablo başlığı + konum; MX okunurken başlıkta LineGauge;
    /// 80x24 ve 120x40.
    #[test]
    fn d1_v2_snapshots() {
        let mut t = d1(Some(sample()));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("┏▶ Alan adları"), "{s}");
        assert!(
            s.contains("Alan adı             Durum       E-posta sunucusu (MX)"),
            "{s}"
        );
        assert!(s.contains("1-6 / 6"), "{s}");
        let big = text(&render(&mut t, 120, 40));
        assert!(big.contains("╭ alpha.com.tr"), "{big}");
        assert!(big.contains("hata.net"), "{big}");
        assert_invariants(&mut t);
        let mut t = test_tui();
        let mut z = Zones::new();
        z.started = true;
        z.rows = Some(vec![ZoneRow {
            zone: zone("a.com", "active"),
            mx: None,
        }]);
        z.stage = Stage::Mx;
        z.gen = 99;
        t.stack.push(Box::new(z));
        t.app.query_progress = Some((34, 66));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("34 / 66 MX ━"), "{s}");
    }
}
