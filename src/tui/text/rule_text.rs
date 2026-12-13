//! Kural cümlesi (§3.4). Saf fonksiyonlar, tablo testli.
//!
//! [`sentence`] bir kuralı `widgets::sentence` parçalarına çevirir:
//!
//! ```text
//! EĞER [kapsam]
//! K1   [@] adlı [A] kayıtlarından [en az biri] [tam olarak 203.0.113.10] ise  […]
//! İSE  E1 [AYARLA] [@] adlı [TXT] kaydı → [v=spf1 …]                       […]
//!         hangisi [? seçin] · yoksa [ekle] · birden çoksa [çakışma say]
//! ```
//!
//! Parça kimliği (`Piece::Chip::index`) dönen `chips` dizisindeki sıradır; her parçanın
//! [`ChipId`]'si oradadır. Öneri düğmeleri `fixes` sırasıyla [`FIX_IDS`] kimliklerini kullanır.

use crate::job::{single_purpose_txt_name, MatchMode, OnDuplicates, OnMissing, Quantifier};
use crate::tui::draft::{
    ActDraft, ActField, ActKind, ChipId, CondDraft, CondField, DraftIssue, Fix, Level, RowRef,
    RuleDraft, ZoneDraft,
};
use crate::tui::hit::ButtonId;
use crate::tui::widgets::sentence::{ChipState, Piece};

/// Öneri düğmesi kimlikleri (cümledeki sırayla).
pub const FIX_IDS: [ButtonId; 12] = [
    ButtonId("ed.fix.0"),
    ButtonId("ed.fix.1"),
    ButtonId("ed.fix.2"),
    ButtonId("ed.fix.3"),
    ButtonId("ed.fix.4"),
    ButtonId("ed.fix.5"),
    ButtonId("ed.fix.6"),
    ButtonId("ed.fix.7"),
    ButtonId("ed.fix.8"),
    ButtonId("ed.fix.9"),
    ButtonId("ed.fix.10"),
    ButtonId("ed.fix.11"),
];

/// Cümle bağlamı.
#[derive(Debug, Clone, Default)]
pub struct SentCtx<'a> {
    pub rule_index: usize,
    pub focus: Option<ChipId>,
    /// İşin bütün sorunları (bu kuralınkiler süzülür).
    pub issues: &'a [DraftIssue],
    /// İşin kapsamının metni (`tüm etkin alan adları · 66`).
    pub job_scope: String,
    /// `Some(row)`: yalnız bu satırın hata satırları açık (panel taşıyor; diğerleri sayaçla).
    pub only_row: Option<RowRef>,
    /// Örnek satırı için alan adı (kapsamdaki ilk ad).
    pub example_zone: Option<String>,
    /// Anlamı satırı yazılsın mı?
    pub meaning: bool,
}

/// Cümle çıktısı.
#[derive(Debug, Clone, Default)]
pub struct Sentence {
    pub pieces: Vec<Piece>,
    pub chips: Vec<ChipId>,
    pub fixes: Vec<Fix>,
}

impl Sentence {
    pub fn index_of(&self, c: ChipId) -> Option<usize> {
        self.chips.iter().position(|x| *x == c)
    }
}

// ---------------------------------------------------------------------------
// Parça metinleri (§3.4 tablosu)
// ---------------------------------------------------------------------------

/// Kapsam parçası.
pub fn scope_text(z: Option<&ZoneDraft>) -> String {
    let Some(z) = z else {
        return "her alan adında".into();
    };
    let inc: Vec<&str> = z
        .include
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    let globby = inc.iter().any(|g| g.contains(['*', '?', '[', '{']));
    let mut s = if inc.is_empty() {
        "hiçbir alan adında".to_string()
    } else if inc.contains(&"*") {
        "her alan adında".to_string()
    } else if globby {
        format!("{} alan adlarında", inc.join(", "))
    } else if inc.len() == 1 {
        format!("{} alan adında", inc[0])
    } else if inc.len() == 2 {
        format!("{} alan adında: {}, {}", inc.len(), inc[0], inc[1])
    } else {
        format!("{} alan adında: {}, {}, …", inc.len(), inc[0], inc[1])
    };
    if !z.exclude.is_empty() {
        s.push_str(&format!(" ({} hariç)", z.exclude.join(", ")));
    }
    if !z.active_only {
        s.push_str(" (bekleyenler dahil)");
    }
    s
}

/// Değer / seçim parçası (`tam olarak 1.2.3.4`, `"v=spf1" ile başlayan`, …).
pub fn match_text(mode: MatchMode, value: &str, case: bool) -> String {
    let v = value.trim();
    let mut s = match mode {
        MatchMode::Any => "değeri ne olursa".to_string(),
        MatchMode::Exact => format!("tam olarak {v}"),
        MatchMode::Prefix => format!("\"{v}\" ile başlayan"),
        MatchMode::Contains => format!("\"{v}\" içeren"),
        MatchMode::Regex => format!("regex /{value}/"),
    };
    if case && mode != MatchMode::Any {
        s.push_str(" (harf duyarlı)");
    }
    s
}

/// "<ad> <TIP> kayıtlarından <seçim> olanlar" kalıbı; "fark etmez"de (Any) bu kalıp bozuk Türkçe
/// verir ("değeri ne olursa olanlar"): `<ad> <TIP> kayıtlarının hepsi (değeri ne olursa olsun)`.
pub fn records_with(nd: &str, t: &str, mode: MatchMode, value: &str, case: bool) -> String {
    if mode == MatchMode::Any {
        format!("{nd} {t} kayıtlarının hepsi (değeri ne olursa olsun)")
    } else {
        format!(
            "{nd} {t} kayıtlarından {} olanlar",
            match_text(mode, value, case)
        )
    }
}

pub fn mode_label(m: MatchMode) -> &'static str {
    match m {
        MatchMode::Exact => "tam olarak",
        MatchMode::Prefix => "… ile başlayan",
        MatchMode::Contains => "… içeren",
        MatchMode::Regex => "düzenli ifade",
        MatchMode::Any => "fark etmez",
    }
}

pub fn quant_text(q: Quantifier) -> &'static str {
    match q {
        Quantifier::Any => "en az biri",
        Quantifier::All => "hepsi",
        Quantifier::None => "hiçbiri",
    }
}

pub fn missing_text(m: OnMissing) -> &'static str {
    match m {
        OnMissing::Create => "ekle",
        OnMissing::Skip => "dokunma",
    }
}

pub fn dup_text(d: OnDuplicates) -> &'static str {
    match d {
        OnDuplicates::Conflict => "çakışma say",
        OnDuplicates::Collapse => "ilkini güncelle, diğerlerini SİL",
        OnDuplicates::UpdateAll => "hepsini güncelle",
    }
}

/// TTL parçası: boş = `değişmez` (yeni kayıtta otomatik).
pub fn ttl_text(t: &str) -> String {
    match t.trim() {
        "" => "değişmez".into(),
        "1" => "otomatik".into(),
        x => format!("{x} sn"),
    }
}

pub fn repeat_text(fe: Option<usize>) -> String {
    match fe {
        None => "alan adı başına bir kez".into(),
        Some(crate::tui::draft::FOR_EACH_LOST) => "? silinen koşulun her kaydı".into(),
        Some(k) => format!("K{k}{} bulduğu HER kayıt için", super::ek_in(k as u64)),
    }
}

/// Eylem adı parçası (DEĞİŞTİR/SİL'de boş ya da `*` = `her ad`; koşuldakiyle aynı etiket).
pub fn act_name_text(a: &ActDraft) -> (String, bool) {
    let n = a.name.trim();
    if n.is_empty() || (n == "*" && a.kind != ActKind::Upsert) {
        if a.kind == ActKind::Upsert {
            ("ad".into(), true)
        } else if a.for_each.is_some() {
            ("bulunan ad".into(), false)
        } else {
            ("her ad".into(), false)
        }
    } else {
        (n.to_string(), false)
    }
}

/// Koşul adı parçası: `*` = `her ad` (eylemdekiyle aynı etiket; joker kayıt `[*]` ile
/// karışmaz).
pub fn cond_name_text(n: &str) -> String {
    match n.trim() {
        "" => "ad".into(),
        "*" => "her ad".into(),
        n => n.into(),
    }
}

/// Cümle içi ad öbeği: `@ adlı` / `herhangi bir addaki`.
pub fn named(n: &str) -> String {
    match n.trim() {
        "*" => "herhangi bir addaki".into(),
        "" => "@ adlı".into(),
        n => format!("{n} adlı"),
    }
}

/// Mutlak ad (sonda nokta) için soluk not.
fn abs_note(n: &str) -> Option<&'static str> {
    (n.trim().ends_with('.') && n.trim().len() > 1).then_some("(tam ad)")
}

// ---------------------------------------------------------------------------
// Cümle
// ---------------------------------------------------------------------------

struct B<'a> {
    out: Sentence,
    ctx: &'a SentCtx<'a>,
    muted: bool,
}

impl B<'_> {
    fn word(&mut self, s: &str) {
        self.out.pieces.push(Piece::Word(s.into()));
    }
    fn note(&mut self, s: &str) {
        self.out.pieces.push(Piece::Note(s.into()));
    }
    fn brk(&mut self) {
        self.out.pieces.push(Piece::Break);
    }
    fn indent(&mut self, n: u16) {
        self.out.pieces.push(Piece::Indent(n));
    }
    fn chip(&mut self, id: ChipId, text: String, empty: bool) {
        let err = self
            .ctx
            .issues
            .iter()
            .any(|i| i.rule == Some(self.ctx.rule_index) && i.chip == Some(id) && i.is_error());
        let state = if self.ctx.focus == Some(id) {
            ChipState::Focus
        } else if empty {
            ChipState::Empty
        } else if err {
            ChipState::Error
        } else if self.muted {
            ChipState::Muted
        } else {
            ChipState::Normal
        };
        let index = self.out.chips.len();
        self.out.chips.push(id);
        self.out.pieces.push(Piece::Chip { index, text, state });
    }
    /// Satırın sorunları (hata satırları + öneri düğmeleri; uyarılar soluk).
    fn issues(&mut self, row: RowRef) {
        if let Some(only) = self.ctx.only_row {
            if only != row && row != RowRef::Rule {
                return;
            }
        }
        let list: Vec<DraftIssue> = self
            .ctx
            .issues
            .iter()
            .filter(|i| i.rule == Some(self.ctx.rule_index) && i.row == row)
            .cloned()
            .collect();
        for i in list {
            match i.level {
                Level::Error => self
                    .out
                    .pieces
                    .push(Piece::ErrorLine(format!("✗ {}", i.msg))),
                Level::Warn => {
                    self.brk();
                    self.note(&format!("⚠ {}", i.msg));
                }
                Level::Info => {
                    self.brk();
                    self.note(&i.msg);
                }
            }
            for f in i.fixes {
                let n = self.out.fixes.len();
                if n < FIX_IDS.len() {
                    self.out.pieces.push(Piece::FixBtn {
                        id: FIX_IDS[n],
                        label: f.label(),
                    });
                    self.out.fixes.push(f);
                }
            }
            if i.level != Level::Error {
                self.brk();
            }
        }
    }
}

/// Kuralın cümlesi.
pub fn sentence(r: &RuleDraft, ctx: &SentCtx) -> Sentence {
    let mut b = B {
        out: Sentence::default(),
        ctx,
        muted: !r.enabled,
    };
    // EĞER [kapsam]
    b.indent(0);
    b.word("EĞER");
    b.indent(5);
    b.chip(ChipId::Scope, scope_text(r.zones.as_ref()), false);
    if r.zones.is_none() && !ctx.job_scope.is_empty() {
        b.note(&format!("(iş kapsamı: {})", ctx.job_scope));
    }
    if r.conds.is_empty() {
        b.note("(koşul yok: kapsamdaki her alan adı)");
        b.chip(ChipId::AddCond, "+ Koşul ekle".into(), false);
    }
    b.issues(RowRef::Scope);
    b.brk();
    // Koşullar
    for (ci, c) in r.conds.iter().enumerate() {
        cond_line(&mut b, r, ci, c);
    }
    // Eylemler
    if r.acts.is_empty() {
        b.indent(0);
        b.word("İSE");
        b.indent(5);
        b.note("(eylem yok: yalnızca rapor)");
        b.chip(ChipId::AddAct, "+ Eylem ekle".into(), false);
        b.brk();
    }
    for (ai, a) in r.acts.iter().enumerate() {
        act_line(&mut b, r, ai, a);
    }
    b.indent(0);
    b.issues(RowRef::Rule);
    if ctx.meaning {
        b.indent(0);
        b.brk();
        b.note(&format!("Anlamı: {}", meaning(r)));
    }
    b.out
}

fn cond_line(b: &mut B, r: &RuleDraft, ci: usize, c: &CondDraft) {
    b.indent(0);
    b.word(&format!("K{}", ci + 1));
    b.indent(5);
    if ci > 0 {
        let j = match r.join {
            crate::job::CondJoin::All => "VE",
            crate::job::CondJoin::Any => "VEYA",
        };
        b.chip(ChipId::Join(ci), j.into(), false);
    }
    let name = c.name.trim();
    b.chip(
        ChipId::Cond(ci, CondField::Name),
        cond_name_text(name),
        name.is_empty(),
    );
    if let Some(n) = abs_note(name) {
        b.note(n);
    }
    b.word("adlı");
    let t = c.rtype.trim().to_ascii_uppercase();
    b.chip(
        ChipId::Cond(ci, CondField::Type),
        if t.is_empty() {
            c.type_hint.clone()
        } else {
            t.clone()
        },
        t.is_empty(),
    );
    b.word("kayıtlarından");
    b.chip(
        ChipId::Cond(ci, CondField::Quant),
        quant_text(c.quant).into(),
        false,
    );
    let empty = c.mode != MatchMode::Any && c.value.trim().is_empty();
    b.chip(
        ChipId::Cond(ci, CondField::Value),
        if empty {
            c.value_hint.clone()
        } else {
            match_text(c.mode, &c.value, c.case)
        },
        empty,
    );
    let neg = c.quant == Quantifier::None;
    b.word(if neg { "uymuyorsa" } else { "ise" });
    b.chip(ChipId::Menu(RowRef::Cond(ci)), "…".into(), false);
    if neg {
        let n = if name.is_empty() { "@" } else { name };
        b.note(&format!(
            "(= {n} adında hiç böyle {} kaydı YOKSA)",
            if t.is_empty() { "?" } else { &t }
        ));
    }
    b.issues(RowRef::Cond(ci));
    b.brk();
}

fn act_line(b: &mut B, r: &RuleDraft, ai: usize, a: &ActDraft) {
    let af = |f| ChipId::Act(ai, f);
    b.indent(0);
    if ai == 0 {
        b.word("İSE");
    }
    b.indent(5);
    b.word(&format!("E{}", ai + 1));
    b.indent(8);
    if a.for_each.is_some() {
        b.chip(af(ActField::Repeat), repeat_text(a.for_each), false);
    }
    b.chip(af(ActField::Kind), a.kind.label_tr().into(), false);
    let (n, n_empty) = act_name_text(a);
    b.chip(af(ActField::Name), n, n_empty);
    if let Some(x) = abs_note(&a.name) {
        b.note(x);
    }
    b.word("adlı");
    let t = a.rtype.trim().to_ascii_uppercase();
    b.chip(
        af(ActField::Type),
        if t.is_empty() {
            a.type_hint.clone()
        } else {
            t.clone()
        },
        t.is_empty(),
    );
    let sel_empty = a.sel_mode != MatchMode::Any && a.sel_value.trim().is_empty();
    let sel_text = if sel_empty {
        a.sel_hint.clone()
    } else {
        match_text(a.sel_mode, &a.sel_value, a.sel_case)
    };
    let content_empty = a.content.trim().is_empty();
    let content = if content_empty {
        a.content_hint.clone()
    } else {
        a.content.clone()
    };
    match a.kind {
        ActKind::Upsert => {
            b.word("kaydı");
            b.word("→");
            b.chip(af(ActField::Content), content, content_empty);
            b.chip(ChipId::Menu(RowRef::Act(ai)), "…".into(), false);
            b.brk();
            b.word("hangisi");
            // TXT'de "fark etmez" yalnız `_dmarc` gibi tek amaçlı adlarda doğal seçimdir. Diğer
            // adlarda seçilmemiş (yeni eylemin varsayılanı) "fark etmez" parçası "[? seçin]";
            // bilerek seçilmişse seçim görünür, ⚠ ile ("tüm TXT'ler").
            let txt_any =
                a.sel_mode == MatchMode::Any && a.is_txt() && !single_purpose_txt_name(&a.name);
            let (text, empty) = match (txt_any, a.sel_set) {
                (true, false) => (a.sel_hint.clone(), true),
                (true, true) => (format!("⚠ {sel_text}"), false),
                _ => (sel_text, sel_empty),
            };
            b.chip(af(ActField::Select), text, empty);
            b.word("·");
            b.word("yoksa");
            b.chip(
                af(ActField::Missing),
                missing_text(a.on_missing).into(),
                false,
            );
            b.word("·");
            b.word("birden çoksa");
            b.chip(af(ActField::Dup), dup_text(a.on_dup).into(), false);
        }
        ActKind::Replace => {
            b.word("kayıtlarından");
            b.chip(af(ActField::Select), sel_text, sel_empty);
            b.word("olanları");
            b.word("→");
            b.chip(af(ActField::Content), content, content_empty);
            b.chip(ChipId::Menu(RowRef::Act(ai)), "…".into(), false);
        }
        ActKind::Delete => {
            b.word("kayıtlarından");
            b.chip(af(ActField::Select), sel_text, sel_empty);
            b.word("olanları");
            b.chip(ChipId::Menu(RowRef::Act(ai)), "…".into(), false);
        }
    }
    // Ek ayarlar: yalnız varsayılan dışındakiler
    let mut extras: Vec<(ActField, String, &str)> = vec![];
    if a.kind != ActKind::Delete && !a.ttl.trim().is_empty() {
        extras.push((ActField::Ttl, ttl_text(&a.ttl), "TTL"));
    }
    if a.kind == ActKind::Upsert {
        if let Some(p) = a.proxied {
            extras.push((
                ActField::Proxied,
                if p { "açık" } else { "kapalı" }.into(),
                "proxy",
            ));
        }
        if !a.priority.trim().is_empty() {
            extras.push((ActField::Priority, a.priority.trim().into(), "öncelik"));
        }
        if !a.comment.trim().is_empty() {
            extras.push((ActField::Comment, a.comment.trim().into(), "not"));
        }
    }
    if !extras.is_empty() {
        b.brk();
        for (i, (f, v, lbl)) in extras.into_iter().enumerate() {
            if i > 0 {
                b.word("·");
            }
            b.word(lbl);
            b.chip(af(f), v, false);
        }
    }
    // for_each örnek satırı
    if let Some(k) = a.for_each {
        if let Some(c) = r.conds.get(k.wrapping_sub(1)) {
            b.brk();
            b.note(&for_each_example(k, c, a, b.ctx.example_zone.as_deref()));
        }
    }
    b.issues(RowRef::Act(ai));
    b.brk();
}

/// `örn. K1 www.alpha.com.tr'yi bulursa → TXT www.alpha.com.tr` (motorla aynı yer tutucu
/// çözümü: `render_placeholders`).
pub fn for_each_example(k: usize, c: &CondDraft, a: &ActDraft, zone: Option<&str>) -> String {
    use crate::job::{render_placeholders, Escape, MatchVars, PlaceholderVars};
    let zone = zone.unwrap_or("alpha.com.tr");
    let cn = c.name.trim();
    let sub = if cn.is_empty() || cn == "*" || cn.contains(['*', '?', '[']) {
        "www".to_string()
    } else {
        cn.to_string()
    };
    let fqdn = crate::job::resolve_name(&sub, zone);
    let vars = PlaceholderVars {
        matched: Some(MatchVars {
            name: fqdn.clone(),
            sub: crate::job::relative_name(&fqdn, zone),
            content: if c.value.trim().is_empty() {
                "…".into()
            } else {
                c.value.trim().to_string()
            },
            record_type: c.rtype.trim().to_ascii_uppercase(),
        }),
        ..PlaceholderVars::zone(zone)
    };
    let name = render_placeholders(a.name.trim(), &vars, Escape::None);
    // DEĞİŞTİR/SİL'de ad boşsa motor eylemi bulunan kaydın adıyla sınırlar.
    let target = if name.is_empty() && a.kind != ActKind::Upsert {
        fqdn.clone()
    } else {
        crate::job::resolve_name(if name.is_empty() { "@" } else { &name }, zone)
    };
    let t = a.rtype.trim().to_ascii_uppercase();
    let mut s = format!("örn. K{k} {fqdn}'yi bulursa → {t} {target}");
    if a.kind != ActKind::Delete && !a.content.trim().is_empty() {
        let v = render_placeholders(&a.content, &vars, Escape::None);
        s.push_str(&format!(" = \"{v}\""));
    }
    s
}

/// `Anlamı:` cümlesi.
pub fn meaning(r: &RuleDraft) -> String {
    let rule = r.to_rule();
    let scope = match &r.zones {
        None => "işin kapsamındaki her alan adında".to_string(),
        Some(z) => scope_text(Some(z)),
    };
    let mut s = scope;
    if !rule.conditions.is_empty() {
        let sep = match r.join {
            crate::job::CondJoin::All => " ve ",
            crate::job::CondJoin::Any => " ya da ",
        };
        let parts: Vec<String> = r
            .conds
            .iter()
            .map(|c| {
                let t = c.rtype.trim().to_ascii_uppercase();
                let all = c.name.trim() == "*";
                let n = if c.name.trim().is_empty() {
                    "@"
                } else {
                    c.name.trim()
                };
                let nd = named(c.name.trim());
                let m = match_text(c.mode, &c.value, c.case);
                match (c.quant, c.mode) {
                    (Quantifier::None, MatchMode::Any) if all => {
                        format!("hiçbir adda {t} kaydı yoksa")
                    }
                    (Quantifier::None, MatchMode::Any) => format!("{n} adında hiç {t} kaydı yoksa"),
                    (Quantifier::None, _) => {
                        format!("{nd} {t} kayıtlarından hiçbiri {m} değilse")
                    }
                    (_, MatchMode::Any) if all => format!("herhangi bir adda {t} kaydı varsa"),
                    (_, MatchMode::Any) => format!("{n} adında en az bir {t} kaydı varsa"),
                    (q, _) => format!("{nd} {t} kayıtlarından {} {m} ise", quant_text(q)),
                }
            })
            .collect();
        s.push_str(&format!(", {}", parts.join(sep)));
    }
    if r.acts.is_empty() {
        s.push_str(": yalnızca rapor (değişiklik yapılmaz).");
        return s;
    }
    let acts: Vec<String> = r
        .acts
        .iter()
        .map(|a| {
            let t = a.rtype.trim().to_ascii_uppercase();
            let each = a
                .for_each
                .map(|k| format!("K{k}{} bulduğu her kayıt için ", super::ek_in(k as u64)))
                .unwrap_or_default();
            let (n, _) = act_name_text(a);
            let nd = match n.as_str() {
                "her ad" => "herhangi bir addaki".to_string(),
                "bulunan ad" => "bulunan addaki".to_string(),
                _ => format!("{n} adlı"),
            };
            match a.kind {
                ActKind::Upsert => {
                    let mut s = if a.sel_mode == MatchMode::Any {
                        format!("{each}{nd} {t} kaydı yeni değere getirilir")
                    } else {
                        format!(
                            "{each}{nd} {t} kayıtlarından {} olan yeni değere getirilir",
                            match_text(a.sel_mode, &a.sel_value, a.sel_case)
                        )
                    };
                    if a.on_missing == OnMissing::Skip {
                        s.push_str(" (kayıt yoksa eklenmez)");
                    }
                    // "Teke indir" kayıt SİLER: Anlamı satırı bunu açıkça söylemeli.
                    match a.on_dup {
                        OnDuplicates::Collapse => {
                            s.push_str(
                                "; birden çok kayıt varsa biri güncellenir, diğerleri SİLİNİR",
                            );
                            if a.sel_mode == MatchMode::Any && a.is_txt() {
                                s.push_str(&format!(
                                    " (değeri ne olursa olsun: bu addaki her {t} dahil)"
                                ));
                            }
                        }
                        OnDuplicates::UpdateAll => {
                            s.push_str("; birden çok kayıt varsa hepsi yeni değere getirilir")
                        }
                        OnDuplicates::Conflict => {}
                    }
                    s
                }
                ActKind::Replace => format!(
                    "{each}{} yeni değere getirilir",
                    records_with(&nd, &t, a.sel_mode, &a.sel_value, a.sel_case)
                ),
                ActKind::Delete => format!(
                    "{each}{} SİLİNİR",
                    records_with(&nd, &t, a.sel_mode, &a.sel_value, a.sel_case)
                ),
            }
        })
        .collect();
    format!("{s}: {}.", acts.join("; "))
}

/// Yer tutucuların açıklamaları (yeni değer penceresi): (belirteç, anlamı, ne zaman).
pub const PLACEHOLDERS: [(&str, &str, &str); 7] = [
    ("{zone}", "alan adı", "her yerde"),
    ("{old}", "kaydın mevcut değeri", "yalnız DEĞİŞTİR'de"),
    (
        "{1}",
        "regex yakalama grubu (… {9})",
        "DEĞİŞTİR + regex seçim",
    ),
    (
        "{match.sub}",
        "bulunan kaydın kısa adı",
        "yalnız \"her kayıt için\"",
    ),
    (
        "{match.name}",
        "bulunan kaydın tam adı",
        "yalnız \"her kayıt için\"",
    ),
    (
        "{match.content}",
        "bulunan kaydın değeri",
        "yalnız \"her kayıt için\"",
    ),
    (
        "{match.type}",
        "bulunan kaydın tipi",
        "yalnız \"her kayıt için\"",
    ),
];

/// Yer tutucu bu eylemde kullanılabilir mi? `Err(neden)`.
pub fn placeholder_ok(tok: &str, a: &ActDraft) -> Result<(), &'static str> {
    if tok.starts_with("{match.") {
        return if a.for_each.is_some() {
            Ok(())
        } else {
            Err("yalnız \"her kayıt için\"")
        };
    }
    match tok {
        "{old}" if a.kind != ActKind::Replace => Err("yalnız DEĞİŞTİR'de"),
        "{1}" if a.kind != ActKind::Replace || a.sel_mode != MatchMode::Regex => {
            Err("DEĞİŞTİR + regex seçim")
        }
        _ => Ok(()),
    }
}

/// Şerit sekmesinin metni: `● 2 A'ya göre SPF ✗1`.
pub fn strip_label(
    r: &RuleDraft,
    i: usize,
    errors: usize,
    g_on: &str,
    g_off: &str,
    g_ok: &str,
    g_err: &str,
) -> String {
    let st = if !r.enabled {
        String::new()
    } else if errors > 0 {
        format!(" {g_err}{errors}")
    } else {
        format!(" {g_ok}")
    };
    format!(
        "{} {} {}{st}",
        if r.enabled { g_on } else { g_off },
        i + 1,
        crate::tui::text::truncate(&r.display_name(), 18)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::draft::{check, CheckCtx, JobDraft};
    use crate::tui::widgets::sentence::Piece;

    fn text_of(s: &Sentence) -> String {
        let mut out = String::new();
        for p in &s.pieces {
            match p {
                Piece::Word(w) | Piece::Note(w) | Piece::ErrorLine(w) => {
                    out.push_str(w);
                    out.push(' ');
                }
                Piece::Chip { text, state, .. } => {
                    out.push_str(&crate::tui::widgets::sentence::chip_text(text, *state, "✗"));
                    out.push(' ');
                }
                Piece::Break => out.push('\n'),
                Piece::FixBtn { label, .. } => out.push_str(&format!("[ {label} ] ")),
                Piece::Indent(_) => {}
            }
        }
        out
    }

    fn sent(r: &RuleDraft) -> String {
        let d = JobDraft {
            rules: vec![r.clone()],
            ..Default::default()
        };
        let is = check(&d, &CheckCtx::default());
        text_of(&sentence(
            r,
            &SentCtx {
                issues: &is,
                job_scope: "tüm etkin alan adları · 66".into(),
                ..Default::default()
            },
        ))
    }

    /// §3.4 parça metinleri.
    #[test]
    fn chip_text_table() {
        assert_eq!(scope_text(None), "her alan adında");
        let z = |inc: &[&str], exc: &[&str], act: bool| ZoneDraft {
            include: inc.iter().map(|s| s.to_string()).collect(),
            exclude: exc.iter().map(|s| s.to_string()).collect(),
            active_only: act,
        };
        assert_eq!(
            scope_text(Some(&z(&["ornek.com.tr"], &[], true))),
            "ornek.com.tr alan adında"
        );
        assert_eq!(
            scope_text(Some(&z(&["a.com", "b.com", "c.com"], &[], true))),
            "3 alan adında: a.com, b.com, …"
        );
        assert_eq!(
            scope_text(Some(&z(&["*.com.tr"], &["test-*"], true))),
            "*.com.tr alan adlarında (test-* hariç)"
        );
        assert_eq!(
            scope_text(Some(&z(&["*"], &[], false))),
            "her alan adında (bekleyenler dahil)"
        );
        assert_eq!(match_text(MatchMode::Any, "", false), "değeri ne olursa");
        assert_eq!(
            match_text(MatchMode::Exact, "1.2.3.4", false),
            "tam olarak 1.2.3.4"
        );
        assert_eq!(
            match_text(MatchMode::Prefix, "v=spf1", false),
            "\"v=spf1\" ile başlayan"
        );
        assert_eq!(
            match_text(MatchMode::Contains, "google", false),
            "\"google\" içeren"
        );
        assert_eq!(
            match_text(MatchMode::Regex, "^10\\.", false),
            "regex /^10\\./"
        );
        assert_eq!(
            match_text(MatchMode::Exact, "X", true),
            "tam olarak X (harf duyarlı)"
        );
        assert_eq!(quant_text(Quantifier::None), "hiçbiri");
        assert_eq!(missing_text(OnMissing::Skip), "dokunma");
        assert_eq!(
            dup_text(OnDuplicates::Collapse),
            "ilkini güncelle, diğerlerini SİL"
        );
        assert_eq!(ttl_text(""), "değişmez");
        assert_eq!(ttl_text("1"), "otomatik");
        assert_eq!(ttl_text("300"), "300 sn");
    }

    /// §3.4 satır kalıpları.
    #[test]
    fn sentence_table() {
        // Koşul yok, eylem yok
        let s = sent(&RuleDraft::default());
        assert!(
            s.contains("EĞER [her alan adında] (iş kapsamı: tüm etkin alan adları · 66)"),
            "{s}"
        );
        assert!(
            s.contains("(koşul yok: kapsamdaki her alan adı) [+ Koşul ekle]"),
            "{s}"
        );
        assert!(
            s.contains("İSE (eylem yok: yalnızca rapor) [+ Eylem ekle]"),
            "{s}"
        );
        assert!(s.contains("Kural boş"), "{s}");
        // Koşul + AYARLA (çapraz)
        let (r, _) = crate::tui::templates::rule(
            crate::tui::templates::StartPoint::Cross,
            &Default::default(),
        );
        let s = sent(&r);
        assert!(
            s.contains("K1 [@] adlı [A] kayıtlarından [en az biri] [? IP] ise […]"),
            "{s}"
        );
        assert!(
            s.contains("İSE E1 [AYARLA] [@] adlı [TXT] kaydı → [? yeni değer] […]"),
            "{s}"
        );
        assert!(
            s.contains("hangisi [? seçin] · yoksa [ekle] · birden çoksa [çakışma say]"),
            "{s}"
        );
        // Olumsuz koşul + VEYA
        let mut r2 = r.clone();
        r2.conds[0].value = "203.0.113.10".into();
        r2.conds.push(CondDraft {
            rtype: "MX".into(),
            quant: Quantifier::None,
            mode: MatchMode::Any,
            ..Default::default()
        });
        r2.join = crate::job::CondJoin::Any;
        let s = sent(&r2);
        assert!(
            s.contains(
                "K2 [VEYA] [@] adlı [MX] kayıtlarından [hiçbiri] [değeri ne olursa] uymuyorsa"
            ),
            "{s}"
        );
        assert!(s.contains("(= @ adında hiç böyle MX kaydı YOKSA)"), "{s}");
        // DEĞİŞTİR + her ad, SİL
        let (r3, _) = crate::tui::templates::rule(
            crate::tui::templates::StartPoint::ARecord,
            &Default::default(),
        );
        let s = sent(&r3);
        assert!(
            s.contains(
                "E1 [DEĞİŞTİR] [her ad] adlı [A] kayıtlarından [? eski IP] olanları → [? yeni IP]"
            ),
            "{s}"
        );
        let (r4, _) = crate::tui::templates::rule(
            crate::tui::templates::StartPoint::Delete,
            &Default::default(),
        );
        let s = sent(&r4);
        assert!(
            s.contains("[SİL] [her ad] adlı [? tip] kayıtlarından [? silinecek değer] olanları"),
            "{s}"
        );
        // Tekrar + örnek + ek ayarlar
        let (mut r5, _) = crate::tui::templates::rule(
            crate::tui::templates::StartPoint::ForEach,
            &Default::default(),
        );
        r5.conds[0].value = "203.0.113.10".into();
        r5.acts[0].content = "tasinacak-ip={match.content} zone={zone}".into();
        r5.acts[0].ttl = "300".into();
        let s = sent(&r5);
        assert!(
            s.contains("[K1'in bulduğu HER kayıt için] [AYARLA] [{match.sub}] adlı [TXT]"),
            "{s}"
        );
        assert!(
            s.contains("örn. K1 www.alpha.com.tr'yi bulursa → TXT www.alpha.com.tr = \"tasinacak-ip=203.0.113.10 zone=alpha.com.tr\""),
            "{s}"
        );
        assert!(s.contains("TTL [300 sn]"), "{s}");
        // Hata satırı + öneri düğmesi
        r5.acts[0].content = "v=spf1 -all".into();
        r5.acts[0].sel_mode = MatchMode::Any;
        // Seçilmemiş (varsayılan) "fark etmez": parça boş, hata + öneri.
        let s = sent(&r5);
        assert!(s.contains("hangisi [? seçin]"), "{s}");
        assert!(s.contains("✗ TXT'de \"hangisi\" seçilmeli"), "{s}");
        assert!(s.contains("[ Öneri: \"v=spf1\" ile başlayan ]"), "{s}");
        // Bilerek seçilmiş "fark etmez": seçim parçada ⚠ ile görünür, uyarı (hata değil).
        r5.acts[0].sel_set = true;
        let s = sent(&r5);
        assert!(s.contains("hangisi [⚠ değeri ne olursa]"), "{s}");
        assert!(
            s.contains("⚠ \"Fark etmez\": bu addaki TÜM TXT'ler (SPF, doğrulama kayıtları …)"),
            "{s}"
        );
        assert!(!s.contains('✗'), "uyarı, hata değil:\n{s}");
        assert!(s.contains("[ Öneri: \"v=spf1\" ile başlayan ]"), "{s}");
        // `_dmarc`'ta "fark etmez" doğal seçim: parça dolu, uyarı yok
        let mut r6 = r5.clone();
        r6.enabled = true;
        r6.acts[0].for_each = None;
        r6.acts[0].name = "_dmarc".into();
        r6.acts[0].content = "v=DMARC1; p=none".into();
        r6.acts[0].on_dup = OnDuplicates::Collapse;
        let s = sent(&r6);
        assert!(
            s.contains("hangisi [değeri ne olursa] · yoksa [ekle] · birden çoksa [ilkini güncelle, diğerlerini SİL]"),
            "{s}"
        );
        assert!(!s.contains('⚠') && !s.contains('✗'), "{s}");
        // Kapalı kural bilgisi
        r5.enabled = false;
        assert!(sent(&r5).contains("○ kapalı: önizlemede ve uygulamada atlanır"));
    }
}
