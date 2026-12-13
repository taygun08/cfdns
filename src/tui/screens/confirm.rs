//! O1 — Uygulama onayı ("evet"). Spesifikasyon v2 §4.10.
//!
//! P1'in üstüne itilen ekran; adım satırında ters renkli ` DEĞİŞİKLİK MODU ` etiketi (shell,
//! `Safety::Changes`). Onay kutusu içerikte DNS'i değiştiren pencere görünümüyle çizilir
//! (`BorderKind::Danger`: `Double` kenar + `⚠` başlık). Çok kurallı işte kural kırılımı
//! (2–3 kural: sütunlar; daha fazlası: tek satır), kapalı kurallar "Dokunulmayacak"ta.
//! `[ Uygula ]` girdi `confirm_ok` (trim + küçük harf = `evet`) olana kadar devre dışıdır.
//! Varsayılan güvenli seçenek `[ Vazgeç ]` (Esc). Fare yalnızca bu ekranı AÇAR; onay yine
//! "evet" yazmayı gerektirir.

use std::time::Duration;

use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::engine::ItemKind;
use crate::job::Job;
use crate::tui::action::{Action, Nav, Target};
use crate::tui::app::App;
use crate::tui::hit::{ButtonId, FieldId, HitMap, HitTarget, ScrollId};
use crate::tui::input::TextInput;
use crate::tui::modals::theme_of;
use crate::tui::plan_view::{confirm_ok, PlanView};
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::text::plan_text::{
    self, item_lost_parts, parse_run_id, per_rule_counts, rule_breakdown_line, summary_counts,
};
use crate::tui::text::{fmt_time_tr, pad, truncate, wrap_text};
use crate::tui::theme::{BorderKind, Theme, Tok};
use crate::tui::widgets::panel::{self, Panel};
use crate::tui::widgets::{empty, field, size_class, SizeClass};

const EVET: FieldId = FieldId("o1.evet");
const WARN_SCROLL: ScrollId = ScrollId("o1.warn");
/// Önizleme bu yaştan eskiyse yenileme önerilir.
const STALE: Duration = Duration::from_secs(15 * 60);

pub struct Confirm {
    input: TextInput,
    /// Odak metin alanında mı (değilse düğme çubuğunda).
    in_field: bool,
    /// "evet" olmadan onay denendi: alanın altında uyarı.
    tried: bool,
    warn_scroll: u16,
}

/// O1 — onay.
pub fn new() -> Box<dyn Screen> {
    Box::new(Confirm {
        input: TextInput::new(""),
        in_field: true,
        tried: false,
        warn_scroll: 0,
    })
}

/// Onay kutusundaki koşullu satır türü (stil için).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Danger,
    Warn,
    Info,
    Uncertain,
}

/// O1 kutusunun içeriği (saf; testli).
#[derive(Debug, Clone, Default)]
pub struct ConfirmCtx {
    pub profile: String,
    pub account_id: Option<String>,
    pub job: String,
    pub rollback_of: Option<String>,
    pub api_base: Option<String>,
    /// (işin hesabı, seçili)
    pub mismatch: Option<(String, String)>,
    pub token_inactive: Option<String>,
    pub age_min: Option<u64>,
    /// Önizleme başka hesapla hazırlandı: (önizlemenin hesabı, seçili hesap). Uygulanmaz.
    pub stale: Option<(String, String)>,
    /// Önizlenen iş (kural kırılımı ve kapalı kurallar için; geri almada `None`).
    pub rule_job: Option<Job>,
}

/// O1 kutusunun içeriği.
#[derive(Debug, Clone, Default)]
pub struct ConfirmBody {
    pub title: String,
    /// Uyarı, Hesap, İş, (Değişiklik), (Kurallar), Dokunulmayacak.
    pub fixed: Vec<String>,
    /// 2–3 kurallı işte kural kırılımı tablosu: ilk satır başlık, sonra işlem türü başına satır.
    /// Boşsa `fixed`'teki `Değişiklik  :` satırı yeterlidir.
    pub breakdown: Vec<String>,
    pub cond: Vec<(LineKind, String)>,
}

/// Kural kırılımı tablosu (2–3 kural): `İşlem  Sayı  K1 A taşıma  K2 …`. Sütun genişliği 14.
fn breakdown_table(pv: &PlanView, job: Option<&Job>, n_rules: usize) -> Vec<String> {
    let counts = per_rule_counts(&pv.plan, job, true);
    let all = summary_counts(&pv.plan, true);
    let head_of = |i: usize| -> String {
        let name = job
            .and_then(|j| j.rules.get(i))
            .map(|r| r.name.trim().to_string())
            .unwrap_or_default();
        truncate(format!("K{} {name}", i + 1).trim(), 13)
    };
    let mut head = format!("{}{}", pad("İşlem", 18), pad("Sayı", 6));
    for i in 0..n_rules {
        head.push_str(&pad(&head_of(i), 14));
    }
    let mut v = vec![head.trim_end().to_string()];
    type Get = fn(&plan_text::RuleCounts) -> usize;
    let kinds: [(&str, usize, Get); 3] = [
        ("+ Eklenecek", all.create, |c| c.create),
        ("~ Güncellenecek", all.update, |c| c.update),
        ("- SİLİNECEK", all.delete, |c| c.delete),
    ];
    for (label, total, get) in kinds {
        if total == 0 {
            continue;
        }
        let mut row = format!("{}{}", pad(label, 18), pad(&total.to_string(), 6));
        for i in 0..n_rules {
            let n = counts.get(i).map(get).unwrap_or(0);
            row.push_str(&pad(&n.to_string(), 14));
        }
        v.push(row.trim_end().to_string());
    }
    v
}

/// Başlık + sabit satırlar + (kural kırılımı) + koşullu satırlar.
pub fn confirm_lines(
    pv: &PlanView,
    ctx: &ConfirmCtx,
    warn_glyph: &str,
    err_glyph: &str,
    info_glyph: &str,
    rb_glyph: &str,
) -> ConfirmBody {
    let c = summary_counts(&pv.plan, true);
    let all = summary_counts(&pv.plan, false);
    let mut title = match &ctx.rollback_of {
        Some(r) => {
            let when = parse_run_id(r)
                .map(|(t, j)| format!("{j} ({})", fmt_time_tr(&t)))
                .unwrap_or_else(|| r.clone());
            format!("{rb_glyph} GERİ ALMA — {when} işleminin tersi")
        }
        None => "Değişiklikleri uygula".to_string(),
    };
    if c.delete > 0 && ctx.rollback_of.is_none() {
        title.push_str(" — SİLME içerir");
    }
    let mut fixed = vec![format!(
        "{warn_glyph} BU ADIM Cloudflare'deki DNS kayıtlarını GERÇEKTEN DEĞİŞTİRİR."
    )];
    fixed.push(match &ctx.account_id {
        Some(a) => format!("Hesap       : {} (Account ID: {a})", ctx.profile),
        None => format!("Hesap       : {}", ctx.profile),
    });
    fixed.push(format!(
        "İş          : {}",
        crate::tui::text::journal_text::job_display_name(&ctx.job)
    ));
    let mut ch = vec![];
    if c.create > 0 {
        ch.push(format!("+ {} eklenecek", c.create));
    }
    if c.update > 0 {
        ch.push(format!("~ {} güncellenecek", c.update));
    }
    if c.delete > 0 {
        ch.push(format!("- {} SİLİNECEK", c.delete));
    }
    // Kural kırılımı (geri almada yok): 2–3 kural tablo, daha fazlası tek satır.
    let job = ctx.rule_job.as_ref().filter(|_| ctx.rollback_of.is_none());
    let n_rules = if ctx.rollback_of.is_none() {
        plan_text::rule_count(&pv.plan, job)
    } else {
        0
    };
    let breakdown = if (2..=3).contains(&n_rules) {
        breakdown_table(pv, job, n_rules)
    } else {
        vec![]
    };
    if breakdown.is_empty() {
        fixed.push(format!(
            "Değişiklik  : {} alan adında   {}",
            c.zones_changed,
            ch.join("   ")
        ));
    }
    if n_rules > 3 {
        let counts = per_rule_counts(&pv.plan, job, true);
        fixed.push(format!(
            "Kurallar    : {}",
            rule_breakdown_line(&counts, job)
        ));
    }
    let unselected = (all.create + all.update + all.delete) - (c.create + c.update + c.delete);
    let mut untouched = vec![];
    if all.conflict_items > 0 {
        untouched.push(format!("{} çakışma", all.conflict_items));
    }
    if all.error_zones > 0 {
        untouched.push(format!("{} hata", all.error_zones));
    }
    let nochange = pv
        .plan
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::NoChange)
        .count();
    if nochange > 0 {
        untouched.push(format!("{nochange} zaten doğru"));
    }
    if all.skip > 0 {
        untouched.push(format!("{} atlandı", all.skip));
    }
    if unselected > 0 {
        untouched.push(format!("{unselected} seçilmedi"));
    }
    if let Some(j) = job.filter(|_| n_rules > 1) {
        let off: Vec<String> = j
            .rules
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.enabled)
            .map(|(i, _)| format!("K{}", i + 1))
            .collect();
        if !off.is_empty() {
            untouched.push(format!("{} kapalı", off.join(", ")));
        }
    }
    if !untouched.is_empty() {
        fixed.push(format!("Dokunulmayacak: {}", untouched.join(", ")));
    }
    // koşullu satırlar
    let mut cond = vec![];
    if c.delete > 0 {
        cond.push((LineKind::Danger, format!("- {} kayıt SİLİNECEK", c.delete)));
    }
    if ctx.rollback_of.is_none() {
        let lossy: Vec<(String, Vec<String>)> = pv
            .plan
            .selected_changes()
            .filter_map(|(_, it)| {
                let lp = item_lost_parts(it)?;
                lp.has_loss().then(|| {
                    (
                        it.zone_name.clone(),
                        lp.removed
                            .iter()
                            .map(|r| format!("{}=", r.split('=').next().unwrap_or(r)))
                            .collect(),
                    )
                })
            })
            .collect();
        if let Some((z, keys)) = lossy.first() {
            let more = if lossy.len() > 1 {
                format!(" ve {} alan adı daha", lossy.len() - 1)
            } else {
                String::new()
            };
            cond.push((
                LineKind::Warn,
                format!(
                    "{warn_glyph} {} güncellemede eski etiketler kaybolacak ({z}: {}{more})",
                    lossy.len(),
                    keys.join(", ")
                ),
            ));
        }
    }
    if let Some(b) = &ctx.api_base {
        cond.push((LineKind::Warn, format!("{warn_glyph} TEST SUNUCUSU: {b}")));
    }
    if let Some((a, b)) = &ctx.mismatch {
        cond.push((
            LineKind::Warn,
            format!("{warn_glyph} Bu iş {a} için yazılmış; {b}'e uygulanacak."),
        ));
    }
    if let Some((built, now)) = &ctx.stale {
        cond.push((
            LineKind::Danger,
            format!(
                "{err_glyph} Önizleme '{built}' hesabıyla hazırlandı ama seçili hesap '{now}'. Uygulanamaz: [ Vazgeç ] ile dönüp önizlemeyi yenileyin."
            ),
        ));
    }
    if ctx.token_inactive.is_some() {
        cond.push((
            LineKind::Danger,
            format!("{err_glyph} Token etkin değil — uygulama büyük olasılıkla başarısız olur."),
        ));
    }
    if let Some(m) = ctx.age_min {
        cond.push((
            LineKind::Info,
            format!(
                "{info_glyph} Önizleme {m} dk önce hazırlandı. Kapatıp [ Önizlemeyi yenile ] önerilir."
            ),
        ));
    }
    if ctx.rollback_of.is_some() {
        let unc = pv
            .plan
            .selected_changes()
            .filter(|(_, it)| plan_text::is_uncertain(it))
            .count();
        if unc > 0 {
            cond.push((
                LineKind::Uncertain,
                format!("? {unc} belirsiz kalem seçili"),
            ));
        }
    }
    ConfirmBody {
        title,
        fixed,
        breakdown,
        cond,
    }
}

const CLOSING: &str = "Bir şey ters giderse: Geçmiş › bu işlem › [ Geri al ]. Her değişiklik kaydedilir. Uygulamadan hemen önce her kayıt yeniden okunur; bu arada değişmiş olan kayda dokunulmaz.";

impl Confirm {
    fn ctx(app: &App, pv: &PlanView) -> ConfirmCtx {
        let rollback_of = pv.rollback.as_ref().map(|r| r.of_run.clone());
        // Hesap ve Account ID önizlemenin HAZIRLANDIĞI hesaptan (uygulama da onunla yapılır).
        let account_id = match &pv.rollback {
            Some(r) => r.job.account_id.clone(),
            None => app
                .effective_job_for(&pv.plan.profile)
                .and_then(|j| j.account_id)
                .or_else(|| {
                    app.config
                        .accounts
                        .get(&pv.plan.profile)
                        .and_then(|p| p.account_id.clone())
                }),
        };
        let job = match &pv.rollback {
            Some(_) => pv.plan.job_name.clone(),
            None => app
                .job
                .as_ref()
                .map(|j| j.job.name.clone())
                .unwrap_or_else(|| pv.plan.job_name.clone()),
        };
        ConfirmCtx {
            profile: pv.plan.profile.clone(),
            account_id,
            job,
            rollback_of: rollback_of.clone(),
            // `CFDNS_API_BASE` tam taban adresidir (ornek `http://127.0.0.1:8080/client/v4`);
            // ust seritteki metinle ayni gosterilir.
            api_base: crate::cf::api_base_override(),
            mismatch: if rollback_of.is_none() {
                app.job.as_ref().and_then(|j| {
                    let a = j.job.account.trim();
                    (!a.is_empty() && a != pv.plan.profile)
                        .then(|| (a.to_string(), pv.plan.profile.clone()))
                })
            } else {
                None
            },
            stale: app.plan_stale(),
            rule_job: if pv.rollback.is_none() {
                pv.job
                    .clone()
                    .or_else(|| app.effective_job_for(&pv.plan.profile))
            } else {
                None
            },
            token_inactive: app.token_inactive(),
            age_min: app
                .plan_built_at
                .map(|t| t.elapsed())
                .filter(|d| *d >= STALE)
                .map(|d| d.as_secs() / 60),
        }
    }

    fn try_apply(&mut self, app: &mut App) -> Nav {
        if !confirm_ok(self.input.value()) {
            self.tried = true;
            self.in_field = true;
            return Nav::Stay;
        }
        if app.apply_running() {
            app.set_warn("Başka bir uygulama sürüyor.");
            return Nav::Stay;
        }
        if app.start_apply() {
            Nav::Replace(Target::Applying)
        } else {
            Nav::Stay
        }
    }

    fn render_box(
        &mut self,
        f: &mut Frame,
        area: Rect,
        app: &App,
        pv: &PlanView,
        hits: &mut HitMap,
    ) {
        let theme = theme_of(app);
        let g = theme.g;
        let ctx = Self::ctx(app, pv);
        let body = confirm_lines(pv, &ctx, g.warn, g.err, g.info, g.rollback);
        let wide = size_class(f.area()) == SizeClass::Wide;
        let bw = area.width.saturating_sub(2).min(if wide { 90 } else { 78 });
        let iw = bw.saturating_sub(4) as usize;
        let closing = wrap_text(CLOSING, iw);
        // fixed + kırılım + [boş] + cond + [boş] + closing + [boş] + onay + uyarı
        let tail = closing.len() + 2;
        let content = body.fixed.len() + body.breakdown.len() + body.cond.len() + tail;
        let bh = (content as u16 + 3 + 2).min(area.height);
        let r = Rect::new(area.x + (area.width.saturating_sub(bw)) / 2, area.y, bw, bh);
        let inner = panel::render(
            f,
            r,
            &theme,
            hits,
            0,
            &Panel::new(&body.title)
                .kind(BorderKind::Danger)
                .bottom_right(Line::styled("Esc vazgeç", theme.dim())),
        );
        let ih = inner.height as usize;
        let mut blanks = 3usize;
        let fixed_n = body.fixed.len() + body.breakdown.len();
        let need = |b: usize| fixed_n + body.cond.len() + tail + b;
        while need(blanks) > ih && blanks > 0 {
            blanks -= 1;
        }
        let cond_room = ih.saturating_sub(fixed_n + tail + blanks);
        let mut y = inner.y;
        let x = inner.x;
        let put = |f: &mut Frame, y: u16, s: &str, st: Style| {
            f.buffer_mut()
                .set_line(x, y, &Line::styled(s.to_string(), st), inner.width);
        };
        // Uyarı, Hesap, İş; kırılım tablosu; kalan sabit satırlar (Değişiklik/Kurallar/Dokunulmayacak)
        for (i, l) in body.fixed.iter().enumerate() {
            let st = if i == 0 { theme.danger() } else { theme.base() };
            put(f, y, l, st);
            y += 1;
            if i == 2 {
                for (j, b) in body.breakdown.iter().enumerate() {
                    let st = if j == 0 {
                        theme.tok(Tok::Header)
                    } else {
                        theme.base()
                    };
                    put(f, y, &format!("  {b}"), st);
                    y += 1;
                }
            }
        }
        if blanks >= 3 {
            y += 1;
        }
        // koşullu satırlar (sığmazsa kaydırılır)
        let style = |k: LineKind| match k {
            LineKind::Danger => theme.danger(),
            LineKind::Warn => theme.warn(),
            LineKind::Uncertain => theme.uncertain(),
            LineKind::Info => theme.base(),
        };
        let cond = &body.cond;
        if cond.len() <= cond_room {
            self.warn_scroll = 0;
            for (k, l) in cond {
                put(f, y, l, style(*k));
                y += 1;
            }
        } else if cond_room > 0 {
            let head = format!(
                "{} {} uyarı (tekerlek ya da PgUp/PgDn ile kaydırın):",
                g.warn,
                cond.len()
            );
            put(f, y, &head, theme.warn());
            let room = cond_room - 1;
            let max = cond.len().saturating_sub(room) as u16;
            self.warn_scroll = self.warn_scroll.min(max);
            hits.add(
                Rect::new(inner.x, y, inner.width, cond_room as u16),
                0,
                HitTarget::Scroll(WARN_SCROLL),
            );
            y += 1;
            for (k, l) in cond.iter().skip(self.warn_scroll as usize).take(room) {
                put(f, y, &format!("  {l}"), style(*k));
                y += 1;
            }
        }
        if blanks >= 2 {
            y += 1;
        }
        for l in &closing {
            put(f, y, l, theme.base());
            y += 1;
        }
        if blanks >= 1 {
            y += 1;
        }
        // onay alanı
        let label = "Onaylamak için  evet  yazın:  ";
        f.buffer_mut().set_line(
            x,
            y,
            &Line::from(vec![
                Span::raw("Onaylamak için "),
                Span::styled(" evet ", theme.bold()),
                Span::raw(" yazın:  "),
            ]),
            inner.width,
        );
        let fx = x + crate::tui::widgets::width_of(label);
        let fw = field::render_input(
            f,
            Rect::new(fx, y, 14, 1),
            &theme,
            hits,
            0,
            EVET,
            &self.input,
            10,
            self.in_field,
            true,
        );
        if confirm_ok(self.input.value()) {
            field::render_status(
                f,
                fx + fw + 2,
                y,
                20,
                &theme,
                &field::FieldStatus::ok("onaylandı"),
            );
        }
        y += 1;
        if self.tried && !confirm_ok(self.input.value()) && y < inner.y + inner.height {
            put(
                f,
                y,
                &format!("{} Devam etmek için tam olarak evet yazın", g.warn),
                theme.warn(),
            );
        }
    }
}

impl Screen for Confirm {
    fn id(&self) -> ScreenId {
        ScreenId::ConfirmApply
    }

    fn step(&self, app: &App) -> StepLine {
        StepLine::flow(3, Safety::Changes)
            .rollback(app.plan.as_ref().is_some_and(|p| p.rollback.is_some()))
    }

    fn info(&self, app: &App) -> [String; 2] {
        let Some(pv) = app.plan.as_ref() else {
            return [
                "Uygulanacak bir önizleme yok.".into(),
                "→ Şimdi: [ Vazgeç ] ile dönün. Hiçbir şey değişmedi.".into(),
            ];
        };
        // Tek satirlik, SECILENLERE gore ozet (pencere govdesindeki "Değişiklik :" satiriyla
        // ayni sayilar); ayrintilar pencerede. Uzun onizleme cumlesi burada yarida kesilirdi.
        let sel = summary_counts(&pv.plan, true);
        let all = summary_counts(&pv.plan, false);
        let n = sel.create + sel.update + sel.delete;
        // (Geri alma kipi adim satirinda `↺ GERİ ALMA` ile zaten belirtilir.)
        let a = if n < all.create + all.update + all.delete {
            format!(
                "Seçtiğiniz {n} değişiklik ({} alan adı) uygulanacak; seçilmeyenler değişmez.",
                sel.zones_changed
            )
        } else {
            format!(
                "{n} değişiklik ({} alan adında) uygulanacak. Ayrıntılar aşağıdaki kutuda.",
                sel.zones_changed
            )
        };
        let [a, _] = super::preview::fit_two(&a, "");
        [
            a,
            "→ Şimdi: kutuya evet yazıp Enter'a basın. Vazgeçmek için Esc.".into(),
        ]
    }

    fn buttons(&self, app: &App) -> Vec<ButtonSpec> {
        let ok = confirm_ok(self.input.value());
        let has = app.plan.as_ref().is_some_and(|p| p.selected_count() > 0);
        let stale = app.plan_stale();
        vec![
            ButtonSpec::new("apply", "Uygula").danger().enabled_if(
                ok && has && stale.is_none(),
                if stale.is_some() {
                    "Önizleme başka hesapla hazırlandı; önce önizlemeyi yenileyin"
                } else if has {
                    "Devam etmek için tam olarak evet yazın"
                } else {
                    "Uygulanacak seçili satır yok"
                },
            ),
            ButtonSpec::new("cancel", "Vazgeç").primary(),
        ]
    }

    fn idle_message(&self, _app: &App) -> Option<String> {
        Some("\"evet\" yazıp Enter'a basın ya da [ Uygula ]'ya tıklayın.".into())
    }

    fn key_hint(&self, _app: &App) -> Option<String> {
        Some(" evet yazın ve Enter · Tab düğmeler · Esc vazgeç".into())
    }

    fn focus_in_text(&self) -> bool {
        self.in_field
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme: Theme = theme_of(app);
        match app.plan.as_ref() {
            Some(pv) if pv.selected_count() > 0 => self.render_box(f, area, app, pv, hits),
            _ => {
                empty::render(
                    f,
                    area,
                    &theme,
                    hits,
                    0,
                    "Uygulanacak seçili satır yok. [ Vazgeç ] ile önizlemeye dönüp en az bir satır seçin. Hiçbir şey değişmedi.",
                    &[],
                );
            }
        }
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        match act {
            Action::Tick => Nav::Stay,
            Action::Back | Action::Press(ButtonId("cancel")) => Nav::Pop,
            Action::Press(ButtonId("apply")) => self.try_apply(app),
            Action::FocusEnter { .. } => {
                self.in_field = true;
                Nav::Stay
            }
            Action::FocusNext | Action::FocusPrev => {
                // Alandan düğmelere (shell varsayılanı); düğmelerden dönünce FocusEnter.
                self.in_field = false;
                Nav::Ignored
            }
            Action::Click {
                target: HitTarget::Field(id),
                ..
            } if *id == EVET => {
                self.in_field = true;
                if let Some(c) = app.click_col {
                    self.input.click_at(c as usize, 10);
                }
                Nav::Stay
            }
            Action::Scroll {
                target: Some(t),
                lines,
            } if *t == WARN_SCROLL => {
                let v = self.warn_scroll as i32 + *lines as i32;
                self.warn_scroll = v.max(0) as u16;
                Nav::Stay
            }
            Action::PageUp => {
                self.warn_scroll = self.warn_scroll.saturating_sub(3);
                Nav::Stay
            }
            Action::PageDown => {
                self.warn_scroll = self.warn_scroll.saturating_add(3);
                Nav::Stay
            }
            Action::Up | Action::Down => {
                self.in_field = true;
                Nav::Stay
            }
            Action::Activate if self.in_field => self.try_apply(app),
            Action::Input(k) if self.in_field => {
                self.input.handle_key(*k);
                Nav::Stay
            }
            Action::Paste(s) if self.in_field => {
                self.input.paste(s);
                Nav::Stay
            }
            _ => Nav::Ignored,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AccountProfile, Config};
    use crate::tui::app::LoadedJob;
    use crate::tui::plan_view::tests::{dmarc_job, dmarc_plan, rules_job, sample_plan};
    use crate::tui::plan_view::RollbackCtx;
    use crate::tui::shell::Tui;
    use crate::tui::testkit::*;
    use crossterm::event::KeyCode;

    fn tui(plan: crate::engine::Plan) -> Tui {
        let mut t = test_tui();
        t.app.job = Some(LoadedJob {
            job: dmarc_job(),
            path: None,
            dirty: false,
        });
        t.app.plan = Some(PlanView::new(plan, None));
        push(&mut t, Target::Preview);
        push(&mut t, Target::ConfirmApply);
        t
    }

    #[test]
    fn account_switched_after_preview_blocks_apply_and_shows_plan_account() {
        let mut t = tui(dmarc_plan());
        let built = t.app.plan.as_ref().unwrap().plan.profile.clone();
        t.app.config.accounts.insert(
            "musteri".into(),
            crate::config::AccountProfile {
                account_id: Some("acc-MUSTERI-B".into()),
                ..Default::default()
            },
        );
        t.app.profile = Some("musteri".into());
        assert!(t.app.plan_stale().is_some());
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains(&format!("Önizleme '{built}' hesabıyla hazırlandı")),
            "{s}"
        );
        assert!(
            !s.contains("acc-MUSTERI-B"),
            "başka hesabın Account ID'si görünmemeli\n{s}"
        );
        assert!(s.contains("‹Uygula›"), "Uygula devre dışı\n{s}");
        assert!(!t.app.start_apply(), "uygulama başlatılmamalı");
        // Önizleme ekranında da uyarı + Uygula kapalı
        key(&mut t, crossterm::event::KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Preview));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            t.warnings()
                .iter()
                .any(|w| w.contains("seçili hesap 'musteri'")),
            "{:?}",
            t.warnings()
        );
        assert!(s.contains("[ Önizlemeyi yenile (Y) ]"), "{s}");
        assert!(s.contains("‹Uygula… (A)›"), "{s}");
    }

    #[test]
    fn confirm_renders_box_and_change_mode() {
        let mut t = tui(dmarc_plan());
        assert_invariants(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            row(&b, 1).contains("DEĞİŞİKLİK MODU") && row(&b, 1).contains("Adım 3/4: Onay"),
            "{s}"
        );
        assert!(row(&b, 1).contains("DEĞİŞTİRİR"), "{s}");
        assert!(s.contains("Değişiklikleri uygula"), "{s}");
        assert!(
            s.contains("BU ADIM Cloudflare'deki DNS kayıtlarını GERÇEKTEN DEĞİŞTİRİR."),
            "{s}"
        );
        assert!(s.contains("Hesap       : ornek"), "{s}");
        assert!(s.contains("İş          : dmarc-standart"), "{s}");
        assert!(
            s.contains("Değişiklik  : 3 alan adında   + 1 eklenecek   ~ 2 güncellenecek"),
            "{s}"
        );
        assert!(
            s.contains("Dokunulmayacak: 1 çakışma, 1 zaten doğru"),
            "{s}"
        );
        assert!(
            s.contains("1 güncellemede eski etiketler kaybolacak (zeta.com: rua=)"),
            "{s}"
        );
        assert!(s.contains("Onaylamak için  evet  yazın:"), "{s}");
        assert!(
            row(&b, 22).contains("‹Uygula›") && row(&b, 22).contains("[ Vazgeç ]"),
            "{}",
            row(&b, 22)
        );
        // odak metin alaninda
        assert!(t.stack.last().unwrap().focus_in_text());
    }

    #[test]
    fn confirm_modal_requires_evet() {
        let mut t = tui(dmarc_plan());
        // yanlis onay: uygulama baslamaz, uyari
        ch(&mut t, 'e');
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.top_id(), Some(ScreenId::ConfirmApply));
        assert!(t.app.apply.is_none());
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Devam etmek için tam olarak evet yazın"), "{s}");
        // "yes" de reddedilir
        ctrl(&mut t, 'u');
        for c in "yes".chars() {
            ch(&mut t, c);
        }
        key(&mut t, KeyCode::Enter);
        assert!(t.app.apply.is_none());
        // devre disi dugmeye tik: neden mesaj satirinda
        assert!(crate::tui::screens::preview::tests::click_last(
            &mut t,
            "‹Uygula›"
        ));
        assert_eq!(t.top_id(), Some(ScreenId::ConfirmApply));
        assert!(t
            .app
            .status
            .as_ref()
            .unwrap()
            .text
            .contains("tam olarak evet"));
        // " EVET " kabul (token yok → baslayamaz ama dugme etkin olur)
        ctrl(&mut t, 'u');
        t.on_paste(" EVET ");
        let b = render(&mut t, 80, 24);
        assert!(row(&b, 22).contains("[ Uygula ]"), "{}", row(&b, 22));
        assert!(text(&b).contains("onaylandı"));
        key(&mut t, KeyCode::Enter);
        assert_eq!(
            t.top_id(),
            Some(ScreenId::ConfirmApply),
            "token yok: baslamaz"
        );
        assert!(t.app.status.as_ref().unwrap().is_error());
        // Esc = Vazgec → P1
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Preview));
        assert!(t.app.plan.is_some());
    }

    #[tokio::test]
    async fn evet_starts_apply_and_opens_u1() {
        // Dogrudan token'li hesap: istemci kurulur; gunluk klasoru olusturulamaz (ag yok).
        let mut cfg = Config {
            log_dir: Some("/nonexistent/cfdns-test-logs".into()),
            ..Default::default()
        };
        cfg.accounts.insert(
            "ornek".into(),
            AccountProfile {
                api_token: Some("test-token".into()),
                ..Default::default()
            },
        );
        let (mut app, _rx) = App::new(crate::tui::TuiOptions {
            config: cfg,
            config_path: "/nonexistent/cfdns/config.toml".into(),
            job_path: None,
            profile: None,
        });
        app.ascii = false;
        app.profile = Some("ornek".into());
        app.job = Some(LoadedJob {
            job: dmarc_job(),
            path: None,
            dirty: false,
        });
        app.plan = Some(PlanView::new(dmarc_plan(), None));
        let mut t = Tui::new(app, None);
        push(&mut t, Target::Preview);
        push(&mut t, Target::ConfirmApply);
        for c in "evet".chars() {
            ch(&mut t, c);
        }
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.top_id(), Some(ScreenId::Applying));
        assert!(t.app.apply_running());
        assert_eq!(t.app.apply.as_ref().unwrap().total, 3);
        // U1'de Esc etkisiz
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Applying));
    }

    #[test]
    fn conditional_lines() {
        let mut p = sample_plan(); // silme icerir
        p.items[0].selected = true;
        let pv = PlanView::new(p, None);
        let ctx = ConfirmCtx {
            profile: "ornek".into(),
            account_id: Some("acc-ornek".into()),
            job: "x".into(),
            api_base: Some("http://127.0.0.1:18923/client/v4".into()),
            mismatch: Some(("musteri-x".into(), "ornek".into())),
            token_inactive: Some("disabled".into()),
            age_min: Some(23),
            ..Default::default()
        };
        let ConfirmBody {
            title, fixed, cond, ..
        } = confirm_lines(&pv, &ctx, "⚠", "✗", "ℹ", "↺");
        assert_eq!(title, "Değişiklikleri uygula — SİLME içerir");
        assert!(fixed[1].contains("(Account ID: acc-ornek)"));
        let all: Vec<&str> = cond.iter().map(|(_, s)| s.as_str()).collect();
        assert!(all.contains(&"- 1 kayıt SİLİNECEK"), "{all:?}");
        assert!(all
            .iter()
            .any(|s| s.contains("TEST SUNUCUSU: http://127.0.0.1:18923/client/v4")));
        assert!(all
            .iter()
            .any(|s| s.contains("Bu iş musteri-x için yazılmış; ornek'e uygulanacak.")));
        assert!(all.iter().any(|s| s.contains("Token etkin değil")));
        assert!(all
            .iter()
            .any(|s| s.contains("Önizleme 23 dk önce hazırlandı")));
        // geri alma: baslik + belirsiz satiri
        let mut p = dmarc_plan();
        p.items[1].note = "rollback (belirsiz kalem: x): y".into();
        let mut pv = PlanView::new(
            p,
            Some(RollbackCtx {
                of_run: "20261211T143818Z-dmarc-standart".into(),
                job: dmarc_job(),
            }),
        );
        pv.plan.items[1].selected = true;
        let ctx = ConfirmCtx {
            rollback_of: Some("20261211T143818Z-dmarc-standart".into()),
            ..Default::default()
        };
        let ConfirmBody { title, cond, .. } = confirm_lines(&pv, &ctx, "⚠", "✗", "ℹ", "↺");
        assert!(
            title.starts_with("↺ GERİ ALMA — dmarc-standart ("),
            "{title}"
        );
        assert!(
            cond.iter().any(|(_, s)| s == "? 1 belirsiz kalem seçili"),
            "{cond:?}"
        );
        // cok satir: kutu kaydirilir, panik yok
        let mut t = tui(sample_plan());
        t.app.plan_built_at = Some(std::time::Instant::now() - STALE - Duration::from_secs(60));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Önizleme 16 dk önce"), "{s}");
        let _ = render(&mut t, 120, 40);
    }

    fn tui_rules(job: crate::job::Job) -> Tui {
        let mut t = test_tui();
        let plan = crate::tui::plan_view::tests::plan_for(&job);
        t.app.job = Some(LoadedJob {
            job,
            path: None,
            dirty: false,
        });
        t.app.plan = Some(PlanView::new(plan, None));
        push(&mut t, Target::Preview);
        push(&mut t, Target::ConfirmApply);
        t
    }

    #[test]
    fn o1_double_border() {
        let mut t = tui(dmarc_plan());
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            row(&b, 4).starts_with(" ╔ ⚠ Değişiklikleri uygula ═"),
            "{s}"
        );
        assert!(row(&b, 4).ends_with("╗ "), "{s}");
        assert!(s.contains("║ ⚠ BU ADIM Cloudflare'deki"), "{s}");
        assert!(s.contains(" Esc vazgeç ╝"), "{s}");
        assert!(
            !s.contains('┏') && !s.contains('╭'),
            "tek kutu, Double: {s}"
        );
        // ASCII: Double yerine ASCII kenar, Unicode simge yok (assert_invariants da bakar)
        t.app.ascii = true;
        let s = text(&render(&mut t, 80, 24));
        assert!(!s.contains('╔'), "{s}");
        t.app.ascii = false;
        // 120x40: 90 sütun, ortalı
        let b = render(&mut t, 120, 40);
        let r = row(&b, 4);
        let x = r.chars().position(|c| c == '╔').unwrap();
        assert_eq!(x, 15, "{}", text(&b));
        let end = r.chars().position(|c| c == '╗').unwrap();
        assert_eq!(end - x, 89, "90 sütun");
    }

    #[test]
    fn o1_rule_breakdown() {
        // 4 kural (biri kapalı): tek satır kırılım + "K4 kapalı"
        let mut t = tui_rules(rules_job());
        assert_invariants(&mut t);
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Kurallar    : 1 'A taşıma' 4 · 2 'A'ya göre…' 1 · 3 'Eski IP i…' 4"),
            "{s}"
        );
        assert!(s.contains("Değişiklik  : 3 alan adında"), "{s}");
        assert!(s.contains("K4 kapalı"), "{s}");
        // 3 kural: sütunlu tablo (Değişiklik satırı yerine)
        let mut j = rules_job();
        j.rules.pop();
        let mut t = tui_rules(j);
        assert_invariants(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            s.contains("İşlem             Sayı  K1 A taşıma   K2 A'ya göre… K3 Eski IP i…"),
            "{s}"
        );
        assert!(
            s.contains("+ Eklenecek       4     0             0             4"),
            "{s}"
        );
        assert!(
            s.contains("~ Güncellenecek   5     4             1             0"),
            "{s}"
        );
        assert!(!s.contains("Değişiklik  :"), "{s}");
        assert!(!s.contains("SİLİNECEK"), "sıfır satır yazılmaz: {s}");
        assert!(s.contains("Onaylamak için  evet  yazın:"), "{s}");
        // yalnız seçililer sayılır
        let p = t.app.plan.as_mut().unwrap();
        for it in p.plan.items.iter_mut().filter(|i| i.rule_index == Some(2)) {
            it.selected = false;
        }
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("+ Eklenecek       0") || !s.contains("+ Eklenecek"),
            "{s}"
        );
        assert!(s.contains("4 seçilmedi"), "{s}");
        let _ = render(&mut t, 120, 40);
    }

    #[test]
    fn no_selection_shows_empty_state() {
        let mut t = test_tui();
        push(&mut t, Target::ConfirmApply);
        assert_invariants(&mut t);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Uygulanacak seçili satır yok"), "{s}");
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
    }
}
