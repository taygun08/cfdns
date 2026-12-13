//! D2 — DNS kaydı ara (`records`: tip, isim, glob, içerik, `--account-id`, `--json`)
//! (v2 §4.5: "Arama" paneli, sonuç `Table`'ı, "Tam içerik" paneli; seçili satırda
//! `[ Bundan kural yap ]` → kayıt K1 olur, düzenleyici açılır).
//!
//! Arama CLI `records` ile birebir aynı mantıkla yapılır (`query::search_records`; bekleyen alan
//! adları dahil, `active_only=false`). Hiçbir şey DEĞİŞMEZ. JSON çıktısı CLI `--json` ile aynıdır
//! (`query::records_json`).

use ratatui::layout::{Constraint, Rect};
use ratatui::text::Line;
use ratatui::Frame;

use super::accounts::kit::{content_focus, put, step_focus};
use crate::job::{Condition, MatchExpr, MatchMode, Quantifier, KNOWN_RECORD_TYPES};
use crate::model::{normalize_content, DnsRecord};
use crate::query::{record_content_display, records_json, RecordSearch, RecordSearchResult};
use crate::tui::action::{
    Action, EditorStart, FilePurpose, FileSpec, ModalKind, Nav, Prefill, RecordsPrefill,
    StartPoint, Target,
};
use crate::tui::app::{App, BgMsg, QueryKind, QueryResult, StatusLevel};
use crate::tui::hit::{ButtonId, FieldId, HitMap, HitTarget, ListId};
use crate::tui::input::TextInput;
use crate::tui::modals::theme_of;
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::text::accounts_text::glob_error_tr;
use crate::tui::text::{first_line, mask_secrets, wrap_text};
use crate::tui::theme::BorderKind;
use crate::tui::widgets::button_bar::render_inline;
use crate::tui::widgets::check_list::{ListCursor, ListEvent};
use crate::tui::widgets::field::{render_input, render_status, FieldStatus};
use crate::tui::widgets::select::{self, SelectEvent, SelectState};
use crate::tui::widgets::table::{self, Column, TableSpec};
use crate::tui::widgets::{empty, gauge, panel, row, scrollbar, sub, width_of};

const LIST: ListId = ListId("records.list");
const ID_TYPE: FieldId = FieldId("records.type");
const ID_NAME: FieldId = FieldId("records.name");
const ID_ZONES: FieldId = FieldId("records.zones");
const ID_CONTENT: FieldId = FieldId("records.content");
const ID_ACC: FieldId = FieldId("records.account_id");
const BTN_ADV: ButtonId = ButtonId("records.adv");
const BTN_STOP: ButtonId = ButtonId("records.stop");
const BTN_CLEAR: ButtonId = ButtonId("records.clear");
const BTN_SEARCH: ButtonId = ButtonId("search");
/// Seçili sonuç satırındaki `[ Bundan kural yap ]`.
pub const BTN_RULE: ButtonId = ButtonId("records.rule");
const NAME_W: u16 = 14;
const ZONES_W: u16 = 16;
const CONTENT_W: u16 = 16;
const ACC_W: u16 = 18;
/// Tip kutusu: `[ TXT    ▾]` (metin 6 + çerçeve 5).
const TYPE_W: u16 = 6;
const TYPE_BOX_W: u16 = TYPE_W + 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RF {
    Type,
    Name,
    Zones,
    Content,
    Adv,
    AccountId,
    Search,
    List,
    /// Seçili satırdaki `[ Bundan kural yap ]`.
    Rule,
}

pub struct Records {
    rtype: SelectState,
    name: TextInput,
    zones: TextInput,
    content: TextInput,
    adv_open: bool,
    account_id: TextInput,
    result: Option<RecordSearchResult>,
    error: Option<String>,
    loading: bool,
    gen: u64,
    cursor: ListCursor,
    focus: RF,
    started: bool,
    just_shown: bool,
}

/// D2 — DNS kaydı ara.
pub fn new(prefill: RecordsPrefill) -> Box<dyn Screen> {
    Box::new(Records::new(prefill))
}

impl Records {
    fn new(prefill: RecordsPrefill) -> Self {
        let types: Vec<String> = KNOWN_RECORD_TYPES.iter().map(|s| s.to_string()).collect();
        let txt = types.iter().position(|t| t == "TXT").unwrap_or(0);
        let zones = prefill.zones.unwrap_or_else(|| "*".into());
        Records {
            rtype: SelectState::new(types, txt),
            name: TextInput::default(),
            zones: TextInput::new(&zones),
            content: TextInput::default(),
            adv_open: false,
            account_id: TextInput::default(),
            result: None,
            error: None,
            loading: false,
            gen: 0,
            cursor: ListCursor::default(),
            focus: RF::Name,
            started: false,
            just_shown: false,
        }
    }

    fn record_type(&self) -> String {
        self.rtype.value().unwrap_or("TXT").to_string()
    }

    fn glob_error(&self) -> Option<String> {
        glob_error_tr(self.zones.value())
    }

    /// Formdan CLI `records` sorgusu.
    pub fn query(&self) -> RecordSearch {
        let opt = |t: &TextInput| {
            let v = t.trimmed();
            (!v.is_empty()).then_some(v)
        };
        RecordSearch {
            record_type: self.record_type(),
            name: opt(&self.name),
            zones: opt(&self.zones),
            content_contains: opt(&self.content),
            account_id: opt(&self.account_id),
        }
    }

    /// `[ Bunlarla iş başlat ]` için ilk koşul (içerik boşsa mod "fark etmez").
    pub fn condition(&self) -> Condition {
        let v = self.content.trimmed();
        Condition {
            record_type: self.record_type(),
            name: self.name.trimmed(),
            content: MatchExpr {
                mode: if v.is_empty() {
                    MatchMode::Any
                } else {
                    MatchMode::Contains
                },
                value: v,
                case_sensitive: false,
            },
            quantifier: Quantifier::Any,
        }
    }

    fn search(&mut self, app: &mut App) {
        if let Some(e) = self.glob_error() {
            app.set_warn(format!("{e} — önce alan adı desenini düzeltin."));
            self.focus = RF::Zones;
            return;
        }
        self.started = true;
        self.error = None;
        self.gen = app.start_query(QueryKind::Records(self.query()));
        self.loading = self.gen != 0;
        if self.gen == 0 {
            self.error = Some(
                app.status
                    .as_ref()
                    .filter(|s| s.level == StatusLevel::Error)
                    .map(|s| s.text.clone())
                    .unwrap_or_else(|| "Sorgu başlatılamadı.".into()),
            );
        } else {
            self.cursor = ListCursor::default();
        }
    }

    fn stop(&mut self, app: &mut App) {
        app.cancel_query();
        self.loading = false;
        app.set_info("Arama durduruldu. Hiçbir şey değişmedi.");
    }

    fn clear_filters(&mut self) {
        self.name.clear();
        self.content.clear();
        self.zones.set("*");
        self.result = None;
        self.error = None;
        self.cursor = ListCursor::default();
        self.focus = RF::Name;
    }

    fn row_count(&self) -> usize {
        self.result
            .as_ref()
            .map_or(0, |r| r.found.len() + r.errors.len())
    }

    fn selected_record(&self) -> Option<&(String, DnsRecord)> {
        self.result.as_ref()?.found.get(self.cursor.cursor)
    }

    fn stops(&self) -> Vec<RF> {
        let mut v = vec![RF::Type, RF::Name, RF::Zones, RF::Content, RF::Adv];
        if self.adv_open {
            v.push(RF::AccountId);
        }
        v.push(RF::Search);
        if self.row_count() > 0 {
            v.push(RF::List);
        }
        if self.selected_record().is_some() {
            v.push(RF::Rule);
        }
        v
    }

    /// Sonuç panelinin alt kenarındaki düğme (yalnız sonuç varken).
    fn edge_buttons(&self) -> Vec<ButtonSpec> {
        if self.row_count() == 0 {
            return vec![];
        }
        vec![ButtonSpec {
            id: BTN_RULE,
            ..ButtonSpec::new("", "Bundan kural yap").key('K').enabled_if(
                self.selected_record().is_some(),
                "Önce bulunan bir kaydı seçin (hata satırından kural yapılamaz).",
            )
        }]
    }

    /// `[ Bundan kural yap ]` hedefi: seçili kayıt K1 (tip, ad, tam değer) olan yeni iş.
    pub fn rule_target(&self) -> Option<Target> {
        let (zone, rec) = self.selected_record()?;
        Some(Target::Editor(EditorStart::New {
            start: StartPoint::Report,
            prefill: Prefill {
                condition: Some(rule_condition(zone, rec)),
                ..Default::default()
            },
        }))
    }

    fn input_mut(&mut self, f: RF) -> Option<(&mut TextInput, u16)> {
        match f {
            RF::Name => Some((&mut self.name, NAME_W)),
            RF::Zones => Some((&mut self.zones, ZONES_W)),
            RF::Content => Some((&mut self.content, CONTENT_W)),
            RF::AccountId => Some((&mut self.account_id, ACC_W)),
            _ => None,
        }
    }

    fn json_spec(&self) -> Option<ModalKind> {
        let r = self.result.as_ref()?;
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M");
        Some(ModalKind::File(FileSpec {
            purpose: FilePurpose::ExportJson(records_json(r)),
            suggested: format!(
                "records-{}-{stamp}.json",
                self.record_type().to_ascii_lowercase()
            ),
            then: None,
        }))
    }

    fn summary(&self, app: &App) -> String {
        if self.loading {
            return match app.query_progress {
                Some((d, t)) => format!("Taranıyor {d}/{t}"),
                None => "Taranıyor…".into(),
            };
        }
        match &self.result {
            None => "Sonuçlar".into(),
            Some(r) => {
                let mut s = format!(
                    "{} kayıt bulundu, {} alan adında ({} alan adı tarandı)",
                    r.found.len(),
                    r.zones_with_records(),
                    r.zones_scanned
                );
                if !r.errors.is_empty() {
                    s.push_str(&format!(" · {} hata", r.errors.len()));
                }
                s
            }
        }
    }
}

/// `"<alan adı>: <hata>"` → (alan adı, `✗ okunamadı`, ilk satır).
fn error_cells(e: &str, err_glyph: &str) -> [String; 3] {
    let (z, rest) = e.split_once(": ").unwrap_or((e, ""));
    [
        z.to_string(),
        format!("{err_glyph} okunamadı"),
        mask_secrets(first_line(rest)),
    ]
}

/// Bulunan kayıttan koşul: tip, alan adına göre ad (`@`, `www`; başka alan adındaysa mutlak
/// `ad.`), tam değer (motorla aynı normalleştirme), "en az biri".
pub fn rule_condition(zone: &str, rec: &DnsRecord) -> Condition {
    let n = rec.name.trim_end_matches('.').to_ascii_lowercase();
    let z = zone.trim_end_matches('.').to_ascii_lowercase();
    let name = if n == z {
        "@".to_string()
    } else if let Some(sub) = n.strip_suffix(&format!(".{z}")) {
        sub.to_string()
    } else {
        format!("{n}.")
    };
    Condition {
        record_type: rec.record_type.to_ascii_uppercase(),
        name,
        content: MatchExpr {
            mode: MatchMode::Exact,
            value: normalize_content(&rec.record_type, &rec.content),
            case_sensitive: false,
        },
        quantifier: Quantifier::Any,
    }
}

fn meta_line(r: &DnsRecord) -> String {
    let ttl = if r.ttl <= 1 {
        "otomatik".to_string()
    } else {
        format!("{} sn", r.ttl)
    };
    let proxy = match r.proxied {
        None => "—",
        Some(true) => "açık",
        Some(false) => "kapalı",
    };
    let comment = r
        .comment
        .as_deref()
        .filter(|c| !c.trim().is_empty())
        .unwrap_or("—");
    format!("TTL: {ttl} · Proxy: {proxy} · Yorum: {comment}")
}

impl Screen for Records {
    fn id(&self) -> ScreenId {
        ScreenId::Records
    }

    fn step(&self, _app: &App) -> StepLine {
        StepLine::from_menu("DNS kaydı ara", Safety::NoChange)
    }

    fn info(&self, _app: &App) -> [String; 2] {
        [
            "Tüm alan adlarınızda belirli DNS kayıtlarını bulur. Örn: TXT + _dmarc.".into(),
            "→ Şimdi: kayıt tipini seçin, isterseniz filtreleri doldurun, [ Ara ]'ya basın.".into(),
        ]
    }

    fn buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        let has = self.result.as_ref().is_some_and(|r| !r.found.is_empty());
        let json_reason = if self.result.is_none() {
            "Önce arama yapın"
        } else {
            "Kaydedilecek sonuç yok"
        };
        vec![
            ButtonSpec::new("search", "Ara").primary().enabled_if(
                self.glob_error().is_none(),
                "Önce alan adı desenini düzeltin",
            ),
            ButtonSpec::new("json", "JSON kaydet…")
                .key('J')
                .enabled_if(has, json_reason),
            ButtonSpec::new("job", "Bunlarla iş başlat")
                .key('N')
                .enabled_if(
                !self.name.is_blank(),
                "Önce İsim alanını doldurun (koşul bir kayıt adı ister; @ = alan adının kendisi)",
            ),
            ButtonSpec::new("back", "Geri"),
        ]
    }

    fn inline_buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        self.edge_buttons()
    }

    fn key_hint(&self, _app: &App) -> Option<String> {
        Some(" Tab alanlar/liste · Enter ara · ↑↓ sonuç · Esc geri · F1 yardım".into())
    }

    fn focus_in_text(&self) -> bool {
        self.rtype.open
            || matches!(
                self.focus,
                RF::Name | RF::Zones | RF::Content | RF::AccountId
            )
    }

    fn on_show(&mut self, app: &mut App) -> Nav {
        self.just_shown = true;
        if !self.started && self.account_id.is_blank() {
            if let Some(a) = app.profile_account_id().filter(|a| !a.trim().is_empty()) {
                self.account_id.set(&a);
            }
        }
        if self.loading && app.query_gen() != self.gen {
            // Başka bir ekranın sorgusu bizimkini iptal etti: aramayı yeniden başlat.
            self.search(app);
        }
        Nav::Stay
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let g = theme.g;
        let full = area;
        let form_h = if self.adv_open { 7 } else { 6 };
        let form_outer = Rect::new(full.x, full.y, full.width, form_h.min(full.height));
        let form_focus = content_focus(app) && !matches!(self.focus, RF::List | RF::Rule);
        let area = panel::render(
            f,
            form_outer,
            &theme,
            hits,
            0,
            &panel::Panel::new("Arama").focused(form_focus).flush(true),
        );
        let w = area.width;
        // r0: tip + isim
        let r0 = row(area, 0);
        put(f, r0, 1, 0, "Kayıt tipi", theme.base());
        // r1: alan adları
        let r1 = row(area, 1);
        put(f, r1, 1, 0, "Alan adları", theme.base());
        let zw = render_input(
            f,
            sub(r1, 13, w.saturating_sub(13)),
            &theme,
            hits,
            0,
            ID_ZONES,
            &self.zones,
            ZONES_W,
            self.focus == RF::Zones,
            true,
        );
        match self.glob_error() {
            Some(e) => render_status(
                f,
                r1.x + 13 + zw + 2,
                r1.y,
                w.saturating_sub(13 + zw + 2),
                &theme,
                &FieldStatus::err(e),
            ),
            None => {
                put(
                    f,
                    r1,
                    13 + zw + 2,
                    0,
                    "(* = hepsi; *.com.tr; virgülle birden çok)",
                    theme.dim(),
                );
            }
        }
        // r2: içerik
        let r2 = row(area, 2);
        put(f, r2, 1, 0, "İçerik şunu içersin", theme.base());
        let cw = render_input(
            f,
            sub(r2, 21, w.saturating_sub(21)),
            &theme,
            hits,
            0,
            ID_CONTENT,
            &self.content,
            CONTENT_W,
            self.focus == RF::Content,
            true,
        );
        put(
            f,
            r2,
            21 + cw + 2,
            0,
            "(büyük/küçük harf fark etmez)",
            theme.dim(),
        );
        // r3: gelişmiş + Ara
        let label = format!(
            "Gelişmiş: Account ID {}",
            if self.adv_open { g.open } else { g.closed }
        );
        let r3 = row(area, 3);
        let bw = render_inline(
            f,
            r3.x + 1,
            r3.y,
            w.saturating_sub(1),
            &theme,
            hits,
            0,
            BTN_ADV,
            &label,
            self.focus == RF::Adv,
            true,
        );
        if !self.adv_open {
            if let Some(a) = Some(self.account_id.trimmed()).filter(|a| !a.is_empty()) {
                put(f, r3, 1 + bw + 2, 0, &format!("(kısıt: {a})"), theme.dim());
            }
        }
        let ax = w.saturating_sub(9);
        render_inline(
            f,
            r3.x + ax,
            r3.y,
            9,
            &theme,
            hits,
            0,
            BTN_SEARCH,
            "Ara",
            self.focus == RF::Search,
            self.glob_error().is_none(),
        );
        if self.adv_open {
            let r = row(area, 4);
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
                self.focus == RF::AccountId,
                true,
            );
            put(
                f,
                r,
                14 + fw + 2,
                0,
                "(boş = tümü; varsayılan: hesap ayarındaki)",
                theme.dim(),
            );
        }
        // Sonuçlar paneli
        // Tam içerik paneli içeriği kadar (en çok 5 satır): kalan yükseklik sonuç tablosuna.
        let detail_h = if self.result.is_some() && self.row_count() > 0 {
            let need = match self.selected_record() {
                Some((_, rec)) => {
                    wrap_text(
                        &record_content_display(rec),
                        full.width.saturating_sub(2) as usize,
                    )
                    .len() as u16
                        + 1
                }
                None => 1,
            };
            (need + 2).clamp(3, 5)
        } else {
            0
        };
        let rest_y = form_outer.y + form_outer.height;
        let rest_h = (full.y + full.height).saturating_sub(rest_y);
        let list_outer = Rect::new(
            full.x,
            rest_y,
            full.width,
            rest_h.saturating_sub(detail_h.min(rest_h.saturating_sub(4))),
        );
        let summary = self.summary(app);
        let list_focus = content_focus(app) && self.focus == RF::List;
        // Kenar düğmesi: seçili kayıttan kural (kısayol K, Tab ile de odaklanır).
        let edge = self.edge_buttons();
        let list_area = panel::render(
            f,
            list_outer,
            &theme,
            hits,
            0,
            &panel::Panel::new(&summary)
                .focused(list_focus || (content_focus(app) && self.focus == RF::Rule))
                .bottom(&edge)
                .bottom_focus((content_focus(app) && self.focus == RF::Rule).then_some(BTN_RULE)),
        );
        if self.loading && list_outer.height > 0 {
            // Başlığın hemen sağında [ Durdur ].
            let tw = width_of(&panel::title_text(&theme, BorderKind::Idle, &summary));
            let x = list_outer.x + 1 + tw + 1;
            render_inline(
                f,
                x,
                list_outer.y,
                (list_outer.x + list_outer.width).saturating_sub(x + 1),
                &theme,
                hits,
                0,
                BTN_STOP,
                "Durdur",
                false,
                true,
            );
        }
        let n = self.row_count();
        if let Some(e) = &self.error {
            let text = format!(
                "{} Arama yapılamadı: {}. Hiçbir şey değişmedi.",
                g.err,
                mask_secrets(first_line(e))
            );
            empty::render(
                f,
                list_area,
                &theme,
                hits,
                0,
                &text,
                &[(BTN_SEARCH, "Tekrar dene")],
            );
        } else if self.loading && self.result.is_none() {
            let t = format!(
                "{} Alan adları taranıyor; bitince sonuçlar burada görünür.",
                g.ellipsis
            );
            let used = empty::render(f, list_area, &theme, hits, 0, &t, &[]);
            if let Some((d, tot)) = app.query_progress {
                if used < list_area.height {
                    gauge::line(
                        f,
                        Rect::new(
                            list_area.x + 2,
                            list_area.y + used,
                            list_area.width.saturating_sub(2),
                            1,
                        ),
                        &theme,
                        d,
                        tot,
                        "alan adı tarandı",
                    );
                }
            }
        } else if self.result.is_none() {
            empty::render(
                f,
                list_area,
                &theme,
                hits,
                0,
                "Henüz arama yapılmadı. Kayıt tipini seçip [ Ara ]'ya basın; hiçbir şey değişmez. \
                 Bekleyen (kurulumu bitmemiş) alan adları da taranır.",
                &[],
            );
        } else if n == 0 {
            empty::render(
                f,
                list_area,
                &theme,
                hits,
                0,
                "Hiç kayıt bulunamadı. İpucu: isim alanına alan adının tamamını değil yalnız \
                 başını yazın (_dmarc, @, www).",
                &[(BTN_CLEAR, "Filtreleri temizle")],
            );
        } else if let Some(r) = &self.result {
            const COLS: [Column; 3] = [
                Column::new("Alan adı", Constraint::Length(15)),
                Column::new("Ad", Constraint::Length(21)),
                Column::new("İçerik", Constraint::Fill(1)),
            ];
            let mut rows: Vec<Vec<Line>> = vec![];
            let mut styles = vec![];
            for (z, rec) in &r.found {
                rows.push(vec![
                    Line::raw(z.clone()),
                    Line::raw(rec.name.clone()),
                    Line::raw(record_content_display(rec)),
                ]);
                styles.push(theme.base());
            }
            for e in &r.errors {
                rows.push(error_cells(e, g.err).into_iter().map(Line::raw).collect());
                styles.push(theme.danger());
            }
            table::render(
                f,
                list_area,
                &theme,
                hits,
                0,
                &TableSpec {
                    list: LIST,
                    columns: &COLS,
                    rows,
                    row_style: styles,
                    focused: list_focus,
                    scrollbar: table::ScrollbarAt::Border(list_outer),
                    ..Default::default()
                },
                &mut self.cursor,
            );
            panel::bottom_right(
                f,
                list_outer,
                Line::raw(scrollbar::position_text(
                    n,
                    self.cursor.offset,
                    self.cursor.view_h,
                )),
            );
        }
        // Tam içerik
        let list_end = list_outer.y + list_outer.height;
        if detail_h > 0 && list_end + 3 <= full.y + full.height {
            let pa = Rect::new(
                full.x,
                list_end,
                full.width,
                (full.y + full.height).saturating_sub(list_end),
            );
            let pin = panel::render(f, pa, &theme, hits, 0, &panel::Panel::new("Tam içerik"));
            let (lines, meta) = match (self.selected_record(), &self.result) {
                (Some((_, rec)), _) => (record_content_display(rec), Some(meta_line(rec))),
                (None, Some(r)) => {
                    let i = self.cursor.cursor.saturating_sub(r.found.len());
                    (
                        r.errors.get(i).map(|e| mask_secrets(e)).unwrap_or_default(),
                        None,
                    )
                }
                _ => (String::new(), None),
            };
            let max = (pin.height as usize).saturating_sub(usize::from(meta.is_some()));
            let wrapped = wrap_text(&lines, pin.width as usize);
            let more = wrapped.len() > max;
            let used = wrapped.len().min(max);
            for (yy, (i, l)) in (0u16..).zip(wrapped.into_iter().take(max).enumerate()) {
                let l = if more && i + 1 == max {
                    format!("{l} {}", g.ellipsis)
                } else {
                    l
                };
                put(f, pin, 0, yy, &l, theme.base());
            }
            if let Some(m) = meta {
                put(f, pin, 0, used as u16, &m, theme.dim());
            }
        }
        // r0: isim (tip kutusunun genişliği sabit: 6 + 5)
        let r0 = row(area, 0);
        let nx = 12 + TYPE_BOX_W + 3;
        put(f, r0, nx, 0, "İsim", theme.base());
        let nw = render_input(
            f,
            sub(r0, nx + 5, w.saturating_sub(nx + 5)),
            &theme,
            hits,
            0,
            ID_NAME,
            &self.name,
            NAME_W,
            self.focus == RF::Name,
            true,
        );
        put(
            f,
            r0,
            nx + 5 + nw + 2,
            0,
            "(@ = alan adının kendisi)",
            theme.dim(),
        );
        // Tip kutusu en son çizilir: açık liste (katman 1) alanların üstünde kalır.
        select::render(
            f,
            sub(r0, 12, w.saturating_sub(12)),
            &theme,
            hits,
            ID_TYPE,
            &self.rtype,
            TYPE_W,
            self.focus == RF::Type,
            true,
        );
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        // Açık tip listesi önce
        if self.rtype.open {
            match self.rtype.handle(act, ID_TYPE) {
                SelectEvent::Ignored => {}
                _ => return Nav::Stay,
            }
        }
        let stops = self.stops();
        if !stops.contains(&self.focus) {
            self.focus = RF::Name;
        }
        let n = self.row_count();
        match act {
            Action::Tick | Action::ModalAnswer { .. } => Nav::Stay,
            Action::FocusEnter { from_end } => {
                if std::mem::take(&mut self.just_shown) && !*from_end {
                    return Nav::Stay;
                }
                self.focus = if *from_end {
                    *stops.last().unwrap_or(&RF::Search)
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
            Action::Press(ButtonId("search")) => {
                self.search(app);
                Nav::Stay
            }
            Action::Press(ButtonId("json")) => match self.json_spec() {
                Some(m) => Nav::Modal(m),
                None => Nav::Stay,
            },
            Action::Press(ButtonId("job")) => Nav::Push(Target::Editor(EditorStart::New {
                start: StartPoint::Blank,
                prefill: Prefill {
                    condition: Some(self.condition()),
                    ..Default::default()
                },
            })),
            Action::Press(ButtonId("back")) => Nav::Pop,
            Action::Press(BTN_RULE) => match self.rule_target() {
                Some(t) => Nav::Push(t),
                None => Nav::Stay,
            },
            Action::Activate | Action::Toggle if self.focus == RF::Rule => {
                self.on_action(&Action::Press(BTN_RULE), app)
            }
            Action::Press(BTN_STOP) => {
                self.stop(app);
                Nav::Stay
            }
            Action::Press(BTN_CLEAR) => {
                self.clear_filters();
                Nav::Stay
            }
            Action::Press(BTN_ADV) => {
                self.adv_open = !self.adv_open;
                self.focus = if self.adv_open {
                    RF::AccountId
                } else {
                    RF::Adv
                };
                Nav::Stay
            }
            Action::Click {
                target: HitTarget::Field(ID_TYPE),
                ..
            } => {
                self.focus = RF::Type;
                self.rtype.open();
                Nav::Stay
            }
            Action::Click {
                target: HitTarget::Field(id),
                ..
            } => {
                let fid = match *id {
                    ID_NAME => RF::Name,
                    ID_ZONES => RF::Zones,
                    ID_CONTENT => RF::Content,
                    ID_ACC => RF::AccountId,
                    _ => return Nav::Stay,
                };
                self.focus = fid;
                let col = app.click_col.unwrap_or(0) as usize;
                if let Some((inp, w)) = self.input_mut(fid) {
                    inp.click_at(col, w as usize);
                }
                Nav::Stay
            }
            Action::Activate | Action::Toggle if self.focus == RF::Type => {
                self.rtype.open();
                Nav::Stay
            }
            Action::Input(k) if self.focus == RF::Type => {
                if let crossterm::event::KeyCode::Char(_) = k.code {
                    self.rtype.open();
                    self.rtype.handle(act, ID_TYPE);
                }
                Nav::Stay
            }
            Action::Activate | Action::Toggle if self.focus == RF::Adv => {
                self.on_action(&Action::Press(BTN_ADV), app)
            }
            Action::Input(k) => {
                let cur = self.focus;
                if let Some((inp, _)) = self.input_mut(cur) {
                    inp.handle_key(*k);
                }
                Nav::Stay
            }
            Action::Paste(s) => {
                let cur = self.focus;
                if let Some((inp, _)) = self.input_mut(cur) {
                    let k = inp.paste(s);
                    if k > 1 {
                        app.set_info(format!("{k} satır birleştirildi"));
                    }
                }
                Nav::Stay
            }
            other => {
                if matches!(other, Action::Up | Action::Down) && self.focus != RF::List {
                    if n > 0 && matches!(other, Action::Down) {
                        self.focus = RF::List;
                    }
                    return Nav::Stay;
                }
                match self.cursor.handle(other, LIST, n) {
                    // Enter: arama (birincil düğme)
                    ListEvent::Activate(_) => Nav::Ignored,
                    ListEvent::None => match other {
                        Action::Click { .. } | Action::Toggle => Nav::Stay,
                        _ => Nav::Ignored,
                    },
                    _ => {
                        if matches!(other, Action::Click { .. }) {
                            self.focus = RF::List;
                        }
                        Nav::Stay
                    }
                }
            }
        }
    }

    fn on_bg(&mut self, msg: &BgMsg, _app: &mut App) -> Nav {
        let BgMsg::Query { gen, result } = msg else {
            return Nav::Stay;
        };
        if *gen != self.gen || self.gen == 0 {
            return Nav::Stay;
        }
        self.loading = false;
        match result {
            Ok(QueryResult::Records(r)) => {
                self.result = Some(r.clone());
                self.error = None;
                self.cursor = ListCursor::default();
            }
            Ok(_) => {}
            Err(e) => self.error = Some(e.clone()),
        }
        Nav::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::shell::Tui;
    use crate::tui::testkit::*;
    use crossterm::event::KeyCode;

    fn txt(zone: &str, content: &str) -> (String, DnsRecord) {
        (
            zone.to_string(),
            serde_json::from_value(serde_json::json!({
                "id": format!("r-{zone}"),
                "type": "TXT",
                "name": format!("_dmarc.{zone}"),
                "content": content,
                "ttl": 1,
            }))
            .unwrap(),
        )
    }

    fn sample() -> RecordSearchResult {
        RecordSearchResult {
            found: vec![
                txt("beta.com", "v=DMARC1; p=reject"),
                txt(
                    "omega.com.tr",
                    "v=DMARC1; p=reject; rua=mailto:dmarc@omega.com.tr; ruf=mailto:x@y",
                ),
            ],
            errors: vec!["hata.net: Cloudflare API hatasi (HTTP 403): yetki".into()],
            zones_scanned: 66,
        }
    }

    fn d2(result: Option<RecordSearchResult>) -> Tui {
        let mut t = test_tui();
        let mut r = Records::new(RecordsPrefill::default());
        r.name.set("_dmarc");
        r.content.set("p=reject");
        r.started = result.is_some();
        r.result = result;
        t.stack.push(Box::new(r));
        t
    }

    #[test]
    fn d2_renders_results_and_detail() {
        let mut t = d2(Some(sample()));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Ana menü › DNS kaydı ara · Bu ekranda hiçbir şey değişmez"),
            "{s}"
        );
        assert!(s.contains("Kayıt tipi [ TXT"), "{s}");
        assert!(s.contains("İsim [ _dmarc"), "{s}");
        assert!(s.contains("Alan adları [ *"), "{s}");
        assert!(
            s.contains("(* = hepsi; *.com.tr; virgülle birden çok)"),
            "{s}"
        );
        assert!(s.contains("İçerik şunu içersin [ p=reject"), "{s}");
        assert!(
            s.contains("╭ 2 kayıt bulundu, 2 alan adında (66 alan adı tarandı) · 1 hata"),
            "{s}"
        );
        assert!(s.contains("· 1 hata"), "{s}");
        assert!(
            s.contains("beta.com        _dmarc.beta.com       \"v=DMARC1; p=reject\""),
            "{s}"
        );
        assert!(
            s.contains("hata.net        ✗ okunamadı           Cloudflare API hatasi (HTTP 403)"),
            "{s}"
        );
        assert!(s.contains("╭ Tam içerik"), "{s}");
        assert!(s.contains("TTL: otomatik · Proxy: — · Yorum: —"), "{s}");
        assert!(s.contains("[ JSON kaydet… (J) ]"), "{s}");
        assert!(s.contains("[ Bunlarla iş başlat (N) ]"), "{s}");
        assert_invariants(&mut t);
        // İkinci satıra tık: uzun içerik tam görünür
        assert!(click_label(&mut t, "omega.com.tr    _dmarc"));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("rua=mailto:dmarc@omega.com.tr; ruf=mailto:x@y"),
            "{s}"
        );
    }

    #[test]
    fn d2_empty_error_and_glob_validation() {
        // Arama yapılmadı
        let mut t = d2(None);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Henüz arama yapılmadı."), "{s}");
        assert!(s.contains("‹JSON kaydet… (J)›"), "{s}");
        assert_invariants(&mut t);
        // Sonuç yok
        let mut t = d2(Some(RecordSearchResult {
            found: vec![],
            errors: vec![],
            zones_scanned: 66,
        }));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Hiç kayıt bulunamadı. İpucu:"), "{s}");
        assert!(s.contains("[ Filtreleri temizle ]"), "{s}");
        assert_invariants(&mut t);
        assert!(click_label(&mut t, "[ Filtreleri temizle ]"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Henüz arama yapılmadı."), "{s}");
        assert!(!s.contains("p=reject"), "{s}");
        // Geçersiz glob: Ara devre dışı
        let mut t = d2(None);
        assert!(click_label(&mut t, "*______"));
        for c in ",[abc".chars() {
            ch(&mut t, c);
        }
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("✗ Geçersiz desen '[abc': '[' kapanmamış"), "{s}");
        assert!(s.contains("‹Ara›"), "{s}");
        // Sorgu hatası (token yok): hata metni
        let mut t = d2(None);
        assert!(click_label(&mut t, "[ Ara ]  "));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Arama yapılamadı") || s.contains("Taranıyor"),
            "{s}"
        );
    }

    #[test]
    fn d2_type_select_json_and_job_prefill() {
        let mut t = d2(Some(sample()));
        // Tip: tıkla → açılır, "mx" yaz → MX seç
        assert!(click_label(&mut t, "[ TXT"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("AAAA"), "açılır liste\n{s}");
        assert!(t.stack.last().unwrap().focus_in_text());
        ch(&mut t, 'm');
        ch(&mut t, 'x');
        key(&mut t, KeyCode::Enter);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Kayıt tipi [ MX"), "{s}");
        // JSON kaydet → W-DOSYA önerisi records-mx-…json
        ch(&mut t, 'j');
        assert_eq!(t.modal_id(), Some("file"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Arama sonuçlarını kaydet (JSON)"), "{s}");
        assert!(s.contains("records-mx-"), "{s}");
        key(&mut t, KeyCode::Esc);
        // Bunlarla iş başlat → Boş şablon + koşul
        let r = Records {
            name: TextInput::new("_dmarc"),
            content: TextInput::new("p=reject"),
            ..Records::new(RecordsPrefill::default())
        };
        let c = r.condition();
        assert_eq!(c.record_type, "TXT");
        assert_eq!(c.name, "_dmarc");
        assert_eq!(c.content.mode, MatchMode::Contains);
        assert_eq!(c.content.value, "p=reject");
        let r2 = Records {
            name: TextInput::new("@"),
            ..Records::new(RecordsPrefill::default())
        };
        assert_eq!(r2.condition().content.mode, MatchMode::Any);
        // Sorgu CLI ile aynı alanlar
        let q = r.query();
        assert_eq!(q.record_type, "TXT");
        assert_eq!(q.name.as_deref(), Some("_dmarc"));
        assert_eq!(q.zones.as_deref(), Some("*"));
        assert_eq!(q.content_contains.as_deref(), Some("p=reject"));
        assert_eq!(q.account_id, None);
        ch(&mut t, 'n');
        assert!(t.top_id() == Some(ScreenId::Editor));
    }

    #[test]
    fn d2_json_equals_cli_and_gen_filter_and_prefill() {
        let r = sample();
        let v = records_json(&r);
        assert_eq!(v.as_array().unwrap().len(), 2);
        assert_eq!(v[0]["zone"], "beta.com");
        assert_eq!(v[0]["record"]["type"], "TXT");
        // D1'den: alan adı dolu gelir
        let mut t = test_tui();
        push(
            &mut t,
            Target::Records {
                prefill: RecordsPrefill {
                    zones: Some("alpha.com.tr".into()),
                },
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Alan adları [ alpha.com.tr"), "{s}");
        assert_invariants(&mut t);
        // gen: eski sonuç yok sayılır
        let mut t = test_tui();
        t.app.cancel_query();
        let g = t.app.query_gen();
        let mut sc = Records::new(RecordsPrefill::default());
        sc.loading = true;
        sc.gen = g;
        sc.started = true;
        t.stack.push(Box::new(sc));
        t.app.query_progress = Some((34, 66));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("╭ Taranıyor 34/66 ─[ Durdur ]"), "{s}");
        assert!(s.contains("[ Durdur ]"), "{s}");
        assert_invariants(&mut t);
        bg(
            &mut t,
            BgMsg::Query {
                gen: g - 1,
                result: Ok(QueryResult::Records(sample())),
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(!s.contains("beta.com"), "{s}");
        bg(
            &mut t,
            BgMsg::Query {
                gen: g,
                result: Ok(QueryResult::Records(sample())),
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("beta.com"), "{s}");
    }

    /// `[ Bundan kural yap ]`: seçili kayıt K1 (tip, göreli ad, tam değer) olur; Boş başlangıç +
    /// `Prefill.condition` ile düzenleyici açılır. Kenar düğmesi K kısayolu, Tab ve fareyle.
    #[test]
    fn d2_rule_from_record() {
        let mut t = d2(Some(sample()));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("[Bundan kural yap (K)]"), "{s}");
        let sc = Records {
            result: Some(sample()),
            ..Records::new(RecordsPrefill::default())
        };
        match sc.rule_target() {
            Some(Target::Editor(EditorStart::New {
                start: StartPoint::Report,
                prefill,
            })) => {
                let c = prefill.condition.expect("koşul dolu");
                assert_eq!(c.record_type, "TXT");
                assert_eq!(c.name, "_dmarc");
                assert_eq!(c.content.mode, MatchMode::Exact);
                assert_eq!(c.content.value, "v=DMARC1; p=reject");
                assert_eq!(c.quantifier, Quantifier::Any);
            }
            other => panic!("{other:?}"),
        }
        // Ad çevirisi: alan adının kendisi @, başka alan adı mutlak
        let (_, mut rec) = txt("beta.com", "x");
        rec.name = "beta.com".into();
        assert_eq!(rule_condition("beta.com", &rec).name, "@");
        rec.name = "mx.baska.net".into();
        assert_eq!(rule_condition("beta.com", &rec).name, "mx.baska.net.");
        // Kısayol K (odak listede) → düzenleyici (E1, Rapor başlangıç noktası)
        assert!(click_label(&mut t, "beta.com        _dmarc"));
        assert!(!t.stack.last().unwrap().focus_in_text());
        ch(&mut t, 'k');
        assert!(t.top_id() == Some(ScreenId::Editor));
        // Fare: kenar düğmesine tık
        let mut t = d2(Some(sample()));
        assert!(click_label(&mut t, "[Bundan kural yap (K)]"));
        assert!(t.top_id() == Some(ScreenId::Editor));
        // Hata satırı seçiliyken devre dışı
        let mut sc = Records {
            result: Some(sample()),
            ..Records::new(RecordsPrefill::default())
        };
        sc.cursor.cursor = 2;
        assert!(sc.rule_target().is_none());
        assert!(!sc.edge_buttons()[0].enabled);
    }

    /// v2 görünümü 80x24 ve 120x40: Arama paneli, sonuç tablosu başlığı, Tam içerik paneli.
    #[test]
    fn d2_v2_snapshots() {
        let mut t = d2(Some(sample()));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("┏▶ Arama"), "{s}");
        assert!(
            s.contains("Alan adı        Ad                    İçerik"),
            "{s}"
        );
        assert!(s.contains("1-3 / 3"), "{s}");
        let big = text(&render(&mut t, 120, 40));
        assert!(big.contains("╭ Tam içerik"), "{big}");
        assert!(big.contains("omega.com.tr"), "{big}");
        assert_invariants(&mut t);
    }
}
