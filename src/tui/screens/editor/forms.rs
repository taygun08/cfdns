//! "Tüm ayarlar" satırları (v1 `cond_form.rs` / `action_form.rs` mantığının yerine): bir koşulun
//! ya da eylemin BÜTÜN alanları, seçili tür/tipte anlamı olmayanlar nedenleriyle.

use super::popups::settings::SetRow;
use crate::tui::draft::{
    ActDraft, ActField, ActKind, ChipId, CondDraft, CondField, DraftIssue, RowRef,
};
use crate::tui::text::rule_text::{
    dup_text, match_text, missing_text, quant_text, repeat_text, ttl_text,
};

fn err(issues: &[DraftIssue], rule: usize, chip: ChipId) -> bool {
    issues
        .iter()
        .any(|i| i.rule == Some(rule) && i.chip == Some(chip) && i.is_error())
}

/// Koşul satırının ayarları.
pub fn cond_rows(rule: usize, ci: usize, c: &CondDraft, issues: &[DraftIssue]) -> Vec<SetRow> {
    let id = |f| ChipId::Cond(ci, f);
    let row = |label: &str, value: String, desc: &str, f| SetRow {
        label: label.into(),
        value,
        desc: desc.into(),
        chip: id(f),
        hidden: None,
        error: err(issues, rule, id(f)),
    };
    vec![
        row(
            "Kayıt tipi",
            c.rtype.trim().to_ascii_uppercase(),
            "A, AAAA, MX, TXT…",
            CondField::Type,
        ),
        row(
            "Kayıt adı",
            c.name.clone(),
            "@ alan adı · * her ad · desen · sonda nokta tam ad",
            CondField::Name,
        ),
        row(
            "Karşılaştırma",
            match_text(c.mode, &c.value, c.case),
            "değer ve harf duyarlılığı",
            CondField::Value,
        ),
        row(
            "Kaç kayıt uymalı",
            quant_text(c.quant).into(),
            "en az biri / hepsi / hiçbiri (olumsuz)",
            CondField::Quant,
        ),
    ]
}

/// Eylem satırının ayarları; bu tür/tipte anlamsız olanlar `hidden` ile.
pub fn act_rows(rule: usize, ai: usize, a: &ActDraft, issues: &[DraftIssue]) -> Vec<SetRow> {
    let id = |f| ChipId::Act(ai, f);
    let mk = |label: &str, value: String, desc: &str, f, hidden: Option<&str>| SetRow {
        label: label.into(),
        value,
        desc: desc.into(),
        chip: id(f),
        hidden: hidden.map(|s| s.to_string()),
        error: err(issues, rule, id(f)),
    };
    let up = a.kind == ActKind::Upsert;
    let del = a.kind == ActKind::Delete;
    let proxiable = matches!(
        a.rtype.trim().to_ascii_uppercase().as_str(),
        "A" | "AAAA" | "CNAME"
    );
    let prio_types = matches!(
        a.rtype.trim().to_ascii_uppercase().as_str(),
        "MX" | "SRV" | "URI"
    );
    let not_up = "yalnız AYARLA";
    let t = a.rtype.trim().to_ascii_uppercase();
    vec![
        mk(
            "İşlem",
            a.kind.label_tr().into(),
            "AYARLA / DEĞİŞTİR / SİL",
            ActField::Kind,
            None,
        ),
        mk("Kayıt tipi", t.clone(), "", ActField::Type, None),
        mk(
            "Kayıt adı",
            if a.name.trim().is_empty() && !up {
                "her ad".into()
            } else {
                a.name.clone()
            },
            "AYARLA'da tek ad; DEĞİŞTİR/SİL'de desen",
            ActField::Name,
            None,
        ),
        mk(
            "Yeni değer",
            a.content.clone(),
            "yer tutucular: {zone} {old} {match.*}",
            ActField::Content,
            del.then_some("SİL'de yeni değer yok"),
        ),
        mk(
            "Hangi kayıt (seçim)",
            match_text(a.sel_mode, &a.sel_value, a.sel_case),
            "dokunulacak mevcut kayıt",
            ActField::Select,
            None,
        ),
        mk(
            "Kayıt yoksa",
            missing_text(a.on_missing).into(),
            "ekle / dokunma",
            ActField::Missing,
            (!up).then_some(not_up),
        ),
        mk(
            "Birden çoksa",
            dup_text(a.on_dup).into(),
            "çakışma / ilkini güncelle + SİL / hepsi",
            ActField::Dup,
            (!up).then_some(not_up),
        ),
        mk(
            "Tekrar",
            repeat_text(a.for_each),
            "ya da bir koşulun her kaydı",
            ActField::Repeat,
            None,
        ),
        mk(
            "TTL",
            ttl_text(&a.ttl),
            "yeni kayıtta otomatik",
            ActField::Ttl,
            del.then_some("SİL'de TTL yok"),
        ),
        mk(
            "Öncelik",
            if a.priority.trim().is_empty() {
                "—".into()
            } else {
                a.priority.clone()
            },
            "yalnız MX/SRV/URI",
            ActField::Priority,
            if !up {
                Some(not_up)
            } else if !prio_types {
                Some("yalnız MX/SRV/URI")
            } else {
                None
            },
        ),
        mk(
            "Not (yorum)",
            if a.comment.trim().is_empty() {
                "—".into()
            } else {
                a.comment.clone()
            },
            "Cloudflare yorumu",
            ActField::Comment,
            (!up).then_some(not_up),
        ),
        mk(
            "Proxy",
            match a.proxied {
                None => "değişmez".into(),
                Some(true) => "açık".into(),
                Some(false) => "kapalı".into(),
            },
            "yalnız A/AAAA/CNAME",
            ActField::Proxied,
            if !up {
                Some(not_up)
            } else if !proxiable && a.proxied.is_none() {
                Some("yalnız A/AAAA/CNAME (bu eylem başka tip)")
            } else {
                None
            },
        ),
    ]
}

/// Satır başlığı: `Kural 2 · E1 · Tüm ayarlar`.
pub fn title(rule: usize, row: RowRef) -> String {
    match row {
        RowRef::Cond(c) => format!("Kural {} · K{} · Tüm ayarlar", rule + 1, c + 1),
        RowRef::Act(a) => format!("Kural {} · E{} · Tüm ayarlar", rule + 1, a + 1),
        _ => format!("Kural {} · Tüm ayarlar", rule + 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_fields_listed_with_reasons() {
        let a = ActDraft {
            kind: ActKind::Upsert,
            rtype: "TXT".into(),
            ..Default::default()
        };
        let rows = act_rows(0, 0, &a, &[]);
        let proxy = rows.iter().find(|r| r.label == "Proxy").unwrap();
        assert!(proxy.hidden.as_deref().unwrap().contains("A/AAAA/CNAME"));
        let prio = rows.iter().find(|r| r.label == "Öncelik").unwrap();
        assert!(prio.hidden.is_some());
        let d = ActDraft {
            kind: ActKind::Delete,
            ..a
        };
        let rows = act_rows(0, 0, &d, &[]);
        assert!(rows
            .iter()
            .find(|r| r.label == "Yeni değer")
            .unwrap()
            .hidden
            .is_some());
        assert_eq!(rows.len(), 12, "eylemin bütün alanları");
        assert_eq!(cond_rows(0, 0, &CondDraft::default(), &[]).len(), 4);
    }
}
