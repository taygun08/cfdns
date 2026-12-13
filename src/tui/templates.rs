//! Başlangıç noktaları (şablonlar). Spesifikasyon §3.7.
//!
//! Bir başlangıç noktası yalnızca **bir kural ekler** ve hiçbir alanı kilitlemez; döndürdüğü
//! yürüyüş ([`rule`]) boş parçaların pencerelerini sırayla açtırır. v1 §4.3 varsayılanları
//! (DMARC değeri, `v=spf1` seçimi, …) korunur.
//!
//! [`StartPoint`] `action.rs`'te tanımlıdır (`EditorStart::New{start, ..}`); burada yeniden
//! dışa verilir.

use crate::job::{Job, MatchMode, OnDuplicates, OnMissing};
use crate::tui::action::Prefill;
pub use crate::tui::action::StartPoint;
use crate::tui::draft::{
    ActDraft, ActField, ActKind, ChipId, CondDraft, CondField, JobDraft, RuleDraft,
};

/// Örnek DMARC senaryosunun varsayılan MX'i ve DMARC değeri.
pub const DMARC_MX: &str = "mail.example.net";
pub const DMARC_VALUE: &str = "v=DMARC1; p=none; sp=none; adkim=r; aspf=r";

/// Listede görünüş sırası (ilk seçenek "Boş kural").
pub const ALL: [StartPoint; 9] = [
    StartPoint::Blank,
    StartPoint::ARecord,
    StartPoint::Cross,
    StartPoint::ForEach,
    StartPoint::Dmarc,
    StartPoint::Spf,
    StartPoint::Mx,
    StartPoint::Delete,
    StartPoint::Report,
];

/// (başlık, kısa açıklama).
pub fn title(s: StartPoint) -> (&'static str, &'static str) {
    match s {
        StartPoint::Blank => ("Boş kural", "Her parçayı kendiniz seçersiniz"),
        StartPoint::ARecord => (
            "A kaydı IP'sini değiştir",
            "Her alan adında A: eski IP → yeni IP",
        ),
        StartPoint::Cross => (
            "Çapraz: X ise Y'yi ayarla",
            "Bir kayda bak, başka bir kaydı değiştir",
        ),
        StartPoint::ForEach => (
            "Bulunan her kayıt için …",
            "K1'in bulduğu her kayda ayrı değişiklik",
        ),
        StartPoint::Dmarc => ("DMARC'ı standartlaştır", "MX sunucusuna göre _dmarc TXT"),
        StartPoint::Spf => ("SPF'i güncelle", "@ adlı \"v=spf1 …\" TXT kaydı"),
        StartPoint::Mx => ("MX sunucusunu değiştir", "Eski e-posta sunucusu → yeni"),
        StartPoint::Delete => ("Kayıt sil", "Seçtiğiniz kayıtları siler"),
        StartPoint::Report => ("Yalnız bul (rapor)", "Eylemsiz kural: kimde var, listeler"),
    }
}

fn cond(t: &str, name: &str, mode: MatchMode, v: &str, hint: &str) -> CondDraft {
    CondDraft {
        rtype: t.into(),
        name: name.into(),
        mode,
        value: v.into(),
        value_hint: hint.into(),
        ..Default::default()
    }
}

/// "Yalnız bul (rapor)" başlangıcının kural adı (eylem eklenince kaldırılır).
pub const REPORT_NAME: &str = "Rapor";

/// Başlangıç noktasının kuralı ve yürüyüşü (sırayla açılacak parçalar).
pub fn rule(s: StartPoint, prefill: &Prefill) -> (RuleDraft, Vec<ChipId>) {
    use ActField as AF;
    use CondField as CF;
    let c = |f| ChipId::Cond(0, f);
    let a = |f| ChipId::Act(0, f);
    match s {
        StartPoint::Blank => {
            let mut r = RuleDraft::default();
            if let Some(pc) = &prefill.condition {
                r.conds.push(CondDraft::from_cond(pc));
            }
            (r, vec![])
        }
        StartPoint::ARecord => (
            RuleDraft {
                name: "A taşıma".into(),
                conds: vec![cond("A", "*", MatchMode::Exact, "", "eski IP")],
                acts: vec![ActDraft {
                    kind: ActKind::Replace,
                    rtype: "A".into(),
                    name: String::new(),
                    sel_mode: MatchMode::Exact,
                    sel_hint: "eski IP".into(),
                    content_hint: "yeni IP".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            vec![c(CF::Value), a(AF::Select), a(AF::Content)],
        ),
        StartPoint::Cross => (
            RuleDraft {
                name: "Çapraz kural".into(),
                conds: vec![cond("A", "@", MatchMode::Exact, "", "IP")],
                acts: vec![ActDraft {
                    kind: ActKind::Upsert,
                    rtype: "TXT".into(),
                    name: "@".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            vec![ChipId::Scope, c(CF::Value), a(AF::Content), a(AF::Select)],
        ),
        StartPoint::ForEach => (
            RuleDraft {
                name: "Her eşleşme".into(),
                conds: vec![cond("A", "*", MatchMode::Exact, "", "değer")],
                acts: vec![ActDraft {
                    kind: ActKind::Upsert,
                    rtype: "TXT".into(),
                    name: "{match.sub}".into(),
                    for_each: Some(1),
                    ..Default::default()
                }],
                ..Default::default()
            },
            vec![c(CF::Value), a(AF::Content), a(AF::Select)],
        ),
        StartPoint::Dmarc => {
            let mx = prefill
                .dmarc_mx
                .as_deref()
                .map(|s| s.trim().trim_end_matches('.').to_string())
                .filter(|s| !s.is_empty());
            let mut walk = vec![];
            if mx.is_none() {
                walk.push(c(CF::Value));
            }
            walk.push(a(AF::Content));
            (
                RuleDraft {
                    name: "DMARC".into(),
                    conds: vec![cond(
                        "MX",
                        "@",
                        MatchMode::Exact,
                        mx.as_deref().unwrap_or(""),
                        "e-posta sunucusu",
                    )],
                    acts: vec![ActDraft {
                        kind: ActKind::Upsert,
                        rtype: "TXT".into(),
                        name: "_dmarc".into(),
                        content: DMARC_VALUE.into(),
                        // `_dmarc` yalnız DMARC içindir: içerik ne olursa olsun güncellenir,
                        // birden fazlaysa teke indirilir (iki DMARC kaydı DMARC'ı geçersiz kılar).
                        sel_mode: MatchMode::Any,
                        sel_set: true,
                        on_dup: OnDuplicates::Collapse,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                walk,
            )
        }
        StartPoint::Spf => (
            RuleDraft {
                name: "SPF".into(),
                acts: vec![ActDraft {
                    kind: ActKind::Upsert,
                    rtype: "TXT".into(),
                    name: "@".into(),
                    sel_mode: MatchMode::Prefix,
                    sel_value: "v=spf1".into(),
                    on_missing: OnMissing::Create,
                    content_hint: "yeni SPF".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            vec![a(AF::Content)],
        ),
        StartPoint::Mx => (
            RuleDraft {
                name: "MX taşıma".into(),
                acts: vec![ActDraft {
                    kind: ActKind::Replace,
                    rtype: "MX".into(),
                    name: String::new(),
                    sel_mode: MatchMode::Exact,
                    sel_hint: "eski sunucu".into(),
                    content_hint: "yeni sunucu".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            vec![a(AF::Select), a(AF::Content)],
        ),
        StartPoint::Delete => (
            RuleDraft {
                name: "Silme".into(),
                acts: vec![ActDraft {
                    kind: ActKind::Delete,
                    rtype: String::new(),
                    name: String::new(),
                    sel_mode: MatchMode::Exact,
                    sel_hint: "silinecek değer".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            vec![a(AF::Type), a(AF::Name), a(AF::Select)],
        ),
        StartPoint::Report => {
            let (conds, walk) = match &prefill.condition {
                Some(pc) => (vec![CondDraft::from_cond(pc)], vec![]),
                None => (
                    vec![CondDraft {
                        rtype: String::new(),
                        ..cond("", "@", MatchMode::Exact, "", "değer")
                    }],
                    vec![c(CF::Type), c(CF::Name), c(CF::Value)],
                ),
            };
            (
                RuleDraft {
                    name: REPORT_NAME.into(),
                    conds,
                    ..Default::default()
                },
                walk,
            )
        }
    }
}

/// Başlangıç noktasının tek kurallı tam `Job` hali (testler ve örnekler kullanır).
/// DMARC başlangıç noktası `jobs/dmarc-standart.toml` ile aynı kural içeriğini üretir.
pub fn job(sp: StartPoint, account: &str, prefill: &Prefill) -> Job {
    let (mut r, _) = rule(sp, prefill);
    if sp == StartPoint::Dmarc && r.conds[0].value.is_empty() {
        r.conds[0].value = DMARC_MX.into();
    }
    // v1 dosyalarıyla aynı görünüm: adsız kural (plan notunda "Kural 1" öneki çıkmaz).
    r.name = String::new();
    let (name, desc) = match sp {
        StartPoint::Dmarc => (
            "dmarc-standart",
            format!("MX={} olan alan adlarında DMARC → p=none", r.conds[0].value),
        ),
        StartPoint::Spf => ("spf-guncelle", "SPF kaydını yeni değere getir".to_string()),
        StartPoint::Mx => ("mx-tasima", "MX ? → ?".to_string()),
        StartPoint::ARecord => ("ip-degistir", "A ? → ?".to_string()),
        StartPoint::Delete => ("kayit-sil", "? ? kayıtlarını sil".to_string()),
        _ => ("yeni-is", String::new()),
    };
    let d = JobDraft {
        name: name.into(),
        description: desc,
        account: Some(account.to_string()),
        rules: vec![r],
        ..Default::default()
    };
    d.to_job_lenient(account)
}

/// DMARC değerinde `p=` (ve `sp=`) politikasını değiştirir; diğer etiketlere dokunmaz.
pub fn set_dmarc_policy(value: &str, policy: &str) -> String {
    let mut tags: Vec<(String, String)> = value
        .split(';')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| match t.split_once('=') {
            Some((k, v)) => (k.trim().to_string(), v.trim().to_string()),
            None => (t.to_string(), String::new()),
        })
        .collect();
    if !tags
        .first()
        .is_some_and(|(k, v)| k.eq_ignore_ascii_case("v") && v.eq_ignore_ascii_case("DMARC1"))
    {
        tags.insert(0, ("v".into(), "DMARC1".into()));
    }
    let mut has_p = false;
    let mut has_sp = false;
    for (k, v) in tags.iter_mut() {
        if k.eq_ignore_ascii_case("p") {
            *v = policy.into();
            has_p = true;
        } else if k.eq_ignore_ascii_case("sp") {
            *v = policy.into();
            has_sp = true;
        }
    }
    if !has_p {
        tags.insert(1, ("p".into(), policy.into()));
    }
    if !has_sp {
        let at = tags
            .iter()
            .position(|(k, _)| k.eq_ignore_ascii_case("p"))
            .map(|i| i + 1)
            .unwrap_or(tags.len());
        tags.insert(at, ("sp".into(), policy.into()));
    }
    tags.iter()
        .map(|(k, v)| {
            if v.is_empty() {
                k.clone()
            } else {
                format!("{k}={v}")
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::draft::{check, CheckCtx, Level};

    #[test]
    fn dmarc_template_matches_ornek_rules() {
        let j = job(StartPoint::Dmarc, "ornek", &Prefill::default());
        let ref_job = Job::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("jobs/dmarc-standart.toml"),
        )
        .unwrap();
        #[derive(serde::Serialize)]
        struct R<'a> {
            rules: &'a [crate::job::Rule],
        }
        let r = |j: &Job| toml::to_string(&R { rules: &j.rules }).unwrap();
        assert_eq!(r(&j), r(&ref_job));
        // `_dmarc`'ta "hangisi = fark etmez" + "teke indir" (kullanıcı isteği: ne olursa olsun
        // güncellensin); doğrulama temiz.
        let crate::job::Action::Upsert {
            select,
            on_duplicates,
            on_missing,
            ..
        } = &j.rules[0].actions[0]
        else {
            panic!("upsert bekleniyordu")
        };
        assert_eq!(select.as_ref().map(|s| s.mode), Some(MatchMode::Any));
        assert_eq!(*on_duplicates, OnDuplicates::Collapse);
        assert_eq!(*on_missing, OnMissing::Create);
        let pre = Prefill {
            dmarc_mx: Some("mail.example.net".into()),
            ..Default::default()
        };
        let (r0, _) = rule(StartPoint::Dmarc, &pre);
        let d = JobDraft {
            name: "dmarc".into(),
            account: Some("ornek".into()),
            rules: vec![r0],
            ..Default::default()
        };
        let issues = check(&d, &CheckCtx::default());
        assert!(issues.is_empty(), "{issues:?}");
        assert_eq!(
            toml::to_string(&j.zones).unwrap(),
            toml::to_string(&ref_job.zones).unwrap()
        );
    }

    /// §3.7: her başlangıç noktasının kuralı ve yürüyüşü.
    #[test]
    fn walk_sequences() {
        use ActField as AF;
        use CondField as CF;
        let p = Prefill::default();
        let w = |s| rule(s, &p).1;
        assert!(w(StartPoint::Blank).is_empty());
        assert_eq!(
            w(StartPoint::ARecord),
            vec![
                ChipId::Cond(0, CF::Value),
                ChipId::Act(0, AF::Select),
                ChipId::Act(0, AF::Content)
            ]
        );
        assert_eq!(
            w(StartPoint::Cross),
            vec![
                ChipId::Scope,
                ChipId::Cond(0, CF::Value),
                ChipId::Act(0, AF::Content),
                ChipId::Act(0, AF::Select)
            ]
        );
        assert_eq!(
            w(StartPoint::ForEach),
            vec![
                ChipId::Cond(0, CF::Value),
                ChipId::Act(0, AF::Content),
                ChipId::Act(0, AF::Select)
            ]
        );
        assert_eq!(
            w(StartPoint::Dmarc),
            vec![ChipId::Cond(0, CF::Value), ChipId::Act(0, AF::Content)]
        );
        let pre = Prefill {
            dmarc_mx: Some("mx.ornek.net.".into()),
            ..Default::default()
        };
        let (r, walk) = rule(StartPoint::Dmarc, &pre);
        assert_eq!(r.conds[0].value, "mx.ornek.net");
        assert_eq!(walk, vec![ChipId::Act(0, AF::Content)]);
        assert_eq!(w(StartPoint::Spf), vec![ChipId::Act(0, AF::Content)]);
        assert_eq!(
            w(StartPoint::Mx),
            vec![ChipId::Act(0, AF::Select), ChipId::Act(0, AF::Content)]
        );
        assert_eq!(
            w(StartPoint::Delete),
            vec![
                ChipId::Act(0, AF::Type),
                ChipId::Act(0, AF::Name),
                ChipId::Act(0, AF::Select)
            ]
        );
        assert_eq!(
            w(StartPoint::Report),
            vec![
                ChipId::Cond(0, CF::Type),
                ChipId::Cond(0, CF::Name),
                ChipId::Cond(0, CF::Value)
            ]
        );
        // Hiçbir başlangıç noktası bir şey kilitlemez: hepsi düzenlenebilir taslak üretir ve
        // boş parçalar yalnızca hata olarak görünür (engellemez).
        for s in ALL {
            let (r, _) = rule(s, &p);
            let d = JobDraft {
                rules: vec![r],
                ..Default::default()
            };
            let _ = check(&d, &CheckCtx::default())
                .iter()
                .filter(|i| i.level == Level::Error)
                .count();
        }
    }

    #[test]
    fn dmarc_policy_edit() {
        assert_eq!(
            set_dmarc_policy(DMARC_VALUE, "quarantine"),
            "v=DMARC1; p=quarantine; sp=quarantine; adkim=r; aspf=r"
        );
    }
}
