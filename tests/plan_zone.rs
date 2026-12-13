//! `engine::plan_zone` senaryo testleri (saf, ag erisimi yok).

use std::path::Path;

use cfdns::engine::{plan_zone, ItemKind, PlanItem};
use cfdns::job::Job;
use cfdns::model::{DnsRecord, Zone};

const DMARC: &str = "v=DMARC1; p=none; sp=none; adkim=r; aspf=r";

/// jobs/dmarc-standart.toml: `_dmarc`'ta "hangisi = fark etmez" (select=any) + "teke indir"
/// (on_duplicates=collapse).
fn ornek_job() -> Job {
    Job::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("jobs/dmarc-standart.toml")).unwrap()
}

/// Eski (dar) bicim: yalniz `v=DMARC1` ile baslayanlar, birden fazlaysa cakisma.
fn ornek_prefix_conflict_job() -> Job {
    let mut j = ornek_job();
    if let cfdns::job::Action::Upsert {
        select,
        on_duplicates,
        ..
    } = &mut j.rules[0].actions[0]
    {
        *select = Some(cfdns::job::MatchExpr {
            mode: cfdns::job::MatchMode::Prefix,
            value: "v=DMARC1".into(),
            case_sensitive: false,
        });
        *on_duplicates = cfdns::job::OnDuplicates::Conflict;
    }
    j.validate().unwrap();
    j
}

fn job(src: &str) -> Job {
    let j: Job = toml::from_str(src).unwrap();
    j.validate().unwrap();
    j
}

fn zone(name: &str) -> Zone {
    Zone {
        id: format!("z-{name}"),
        name: name.into(),
        status: "active".into(),
        account: None,
    }
}

fn rec(id: &str, t: &str, name: &str, content: &str) -> DnsRecord {
    DnsRecord {
        id: id.into(),
        record_type: t.into(),
        name: name.into(),
        content: content.into(),
        ttl: 1,
        proxied: Some(false),
        priority: if t == "MX" { Some(10) } else { None },
        comment: None,
        extra: Default::default(),
    }
}

fn kinds(items: &[PlanItem]) -> Vec<ItemKind> {
    items.iter().map(|i| i.kind).collect()
}

fn ornek_mx(z: &str) -> DnsRecord {
    rec("mx1", "MX", z, "mail.example.net")
}

#[test]
fn ornek_no_dmarc_creates_quoted() {
    let z = zone("ornek.com.tr");
    let recs = vec![
        ornek_mx("ornek.com.tr"),
        rec("a1", "A", "ornek.com.tr", "1.2.3.4"),
    ];
    let (rep, items) = plan_zone(&ornek_job(), &z, &recs);
    assert!(rep.matched);
    assert_eq!(rep.details.len(), 1);
    assert!(rep.details[0].contains("EVET"), "{:?}", rep.details);
    assert_eq!(kinds(&items), vec![ItemKind::Create]);
    let it = &items[0];
    assert!(it.selected);
    assert_eq!(it.action_index, Some(0));
    let a = it.after.as_ref().unwrap();
    assert_eq!(a.record_type, "TXT");
    assert_eq!(a.name, "_dmarc.ornek.com.tr");
    assert_eq!(a.content, format!("\"{DMARC}\""));
    assert_eq!(a.ttl, 1);
    assert!(it.note.contains("DMARC olusturulacak"), "{}", it.note);
}

#[test]
fn ornek_different_dmarc_updates_and_keeps_ttl() {
    let z = zone("ornek.com");
    let mut d = rec("d1", "TXT", "_dmarc.ornek.com", "\"v=DMARC1; p=reject\"");
    d.ttl = 3600;
    d.comment = Some("eski".into());
    let recs = vec![ornek_mx("ornek.com"), d];
    let (_, items) = plan_zone(&ornek_job(), &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Update]);
    let it = &items[0];
    assert_eq!(it.record_id.as_deref(), Some("d1"));
    assert_eq!(it.before.as_ref().unwrap().id, "d1");
    let a = it.after.as_ref().unwrap();
    assert_eq!(a.ttl, 3600);
    assert_eq!(a.comment.as_deref(), Some("eski"));
    assert_eq!(a.content, format!("\"{DMARC}\""));
    assert_eq!(a.name, "_dmarc.ornek.com");
    assert!(
        it.note
            .contains("DMARC guncellenecek: v=DMARC1; p=reject -> v=DMARC1; p=none"),
        "{}",
        it.note
    );
}

#[test]
fn ornek_same_dmarc_quoted_or_not_is_nochange() {
    let z = zone("ornek.com");
    for content in [
        DMARC.to_string(),
        format!("\"{DMARC}\""),
        "\"v=DMARC1; p=none; \" \"sp=none; adkim=r; aspf=r\"".to_string(),
    ] {
        let recs = vec![
            ornek_mx("ornek.com"),
            rec("d1", "TXT", "_dmarc.ornek.com", &content),
        ];
        let (_, items) = plan_zone(&ornek_job(), &z, &recs);
        assert_eq!(kinds(&items), vec![ItemKind::NoChange], "{content}");
        assert!(!items[0].selected);
    }
}

#[test]
fn two_dmarc_collapsed_by_ornek_conflict_with_prefix_select() {
    let z = zone("ornek.com");
    let recs = vec![
        ornek_mx("ornek.com"),
        rec("d1", "TXT", "_dmarc.ornek.com", "v=DMARC1; p=reject"),
        rec("d2", "TXT", "_dmarc.ornek.com", "v=DMARC1; p=quarantine"),
    ];
    // dmarc-standart (fark etmez + teke indir): ilk DMARC guncellenir, ikincisi silinir
    let (_, items) = plan_zone(&ornek_job(), &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Update, ItemKind::Delete]);
    assert_eq!(items[0].record_id.as_deref(), Some("d1"));
    assert_eq!(items[1].record_id.as_deref(), Some("d2"));
    // Dar secim + "cakisma say" (on_duplicates varsayilani): dokunulmaz, raporlanir
    let (_, items) = plan_zone(&ornek_prefix_conflict_job(), &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Conflict]);
    assert!(!items[0].selected);
    assert!(
        items[0].note.contains("2 eslesen kayit"),
        "{}",
        items[0].note
    );
}

#[test]
fn two_dmarc_collapse() {
    let mut j = ornek_job();
    if let cfdns::job::Action::Upsert { on_duplicates, .. } = &mut j.rules[0].actions[0] {
        *on_duplicates = cfdns::job::OnDuplicates::Collapse;
    }
    let z = zone("ornek.com");
    let recs = vec![
        ornek_mx("ornek.com"),
        rec("d1", "TXT", "_dmarc.ornek.com", "v=DMARC1; p=reject"),
        rec("d2", "TXT", "_dmarc.ornek.com", "v=DMARC1; p=quarantine"),
    ];
    let (_, items) = plan_zone(&j, &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Update, ItemKind::Delete]);
    assert_eq!(items[0].record_id.as_deref(), Some("d1"));
    assert_eq!(items[1].record_id.as_deref(), Some("d2"));
    assert!(items.iter().all(|i| i.selected));

    // Biri zaten dogruysa o korunur (NoChange), digeri silinir.
    let recs = vec![
        ornek_mx("ornek.com"),
        rec("d1", "TXT", "_dmarc.ornek.com", "v=DMARC1; p=reject"),
        rec("d2", "TXT", "_dmarc.ornek.com", DMARC),
    ];
    let (_, items) = plan_zone(&j, &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::NoChange, ItemKind::Delete]);
    assert_eq!(items[0].record_id.as_deref(), Some("d2"));
    assert_eq!(items[1].record_id.as_deref(), Some("d1"));
}

#[test]
fn non_ornek_mx_not_matched() {
    let z = zone("baska.com");
    let recs = vec![rec("mx1", "MX", "baska.com", "aspmx.l.google.com")];
    let (rep, items) = plan_zone(&ornek_job(), &z, &recs);
    assert!(!rep.matched);
    assert!(rep.details[0].contains("HAYIR"), "{:?}", rep.details);
    assert!(items.is_empty());

    // Ornek MX alt alan adindaysa (apex degil) eslesmez.
    let recs = vec![rec("mx1", "MX", "mail.baska.com", "mail.example.net")];
    assert!(!plan_zone(&ornek_job(), &z, &recs).0.matched);
}

#[test]
fn mx_case_and_trailing_dot_matches() {
    let z = zone("ornek.com");
    let recs = vec![rec("mx1", "mx", "Ornek.COM", "Mail.Example.NET.")];
    let (rep, items) = plan_zone(&ornek_job(), &z, &recs);
    assert!(rep.matched);
    assert_eq!(kinds(&items), vec![ItemKind::Create]);
}

/// `_dmarc`'ta DMARC olmayan TXT: dar secimde (v=DMARC1 ile baslayan) dokunulmaz; dmarc-standart
/// ("fark etmez" + "teke indir") ise _dmarc'ta ne varsa DMARC'a cevirir, fazlasini SILER.
#[test]
fn other_txt_at_dmarc_prefix_untouched_any_collapse_replaced() {
    let z = zone("ornek.com");
    let other = rec("t1", "TXT", "_dmarc.ornek.com", "\"baska-dogrulama=xyz\"");
    let d = rec("d1", "TXT", "_dmarc.ornek.com", "v=DMARC1; p=reject");
    let pj = ornek_prefix_conflict_job();
    // Dar secim, DMARC yok: sadece olusturma; diger TXT'ye dokunulmaz.
    let (_, items) = plan_zone(&pj, &z, &[ornek_mx("ornek.com"), other.clone()]);
    assert_eq!(kinds(&items), vec![ItemKind::Create]);
    assert!(items.iter().all(|i| i.record_id.as_deref() != Some("t1")));
    // Dar secim, DMARC var: sadece DMARC guncellenir.
    let (_, items) = plan_zone(&pj, &z, &[ornek_mx("ornek.com"), other.clone(), d.clone()]);
    assert_eq!(kinds(&items), vec![ItemKind::Update]);
    assert_eq!(items[0].record_id.as_deref(), Some("d1"));

    // dmarc-standart, DMARC yok: _dmarc'taki TXT ne olursa olsun DMARC'a cevrilir.
    let (_, items) = plan_zone(&ornek_job(), &z, &[ornek_mx("ornek.com"), other.clone()]);
    assert_eq!(kinds(&items), vec![ItemKind::Update]);
    assert_eq!(items[0].record_id.as_deref(), Some("t1"));
    // dmarc-standart, DMARC + baska TXT (sahte verideki zeta.com): DMARC kalir (guncellenir),
    // DMARC olmayan TXT SILINIR — _dmarc adinda oldugu icin kabul edilen davranis.
    let (_, items) = plan_zone(&ornek_job(), &z, &[ornek_mx("ornek.com"), other, d]);
    assert_eq!(kinds(&items), vec![ItemKind::Update, ItemKind::Delete]);
    assert_eq!(items[0].record_id.as_deref(), Some("d1"));
    assert_eq!(items[1].record_id.as_deref(), Some("t1"));
    assert!(
        items[1].note.contains("baska-dogrulama=xyz"),
        "{}",
        items[1].note
    );
}

/// `_dmarc`'ta select=any + collapse: "ne olursa olsun guncellensin" senaryolari.
#[test]
fn dmarc_any_collapse_scenarios() {
    let j = job(r#"
name = "dmarc-her-durum"
account = "p"
[[actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "v=DMARC1; p=none"
select = { mode = "any" }
on_duplicates = "collapse"
"#);
    let z = zone("ornek.com");
    let n = "_dmarc.ornek.com";
    let ids = |items: &[PlanItem]| -> Vec<(ItemKind, Option<String>)> {
        items
            .iter()
            .map(|i| (i.kind, i.record_id.clone()))
            .collect()
    };
    // (a) tek kayit, p=quarantine -> Update
    let (_, items) = plan_zone(&j, &z, &[rec("d1", "TXT", n, "v=DMARC1; p=quarantine")]);
    assert_eq!(ids(&items), [(ItemKind::Update, Some("d1".into()))]);
    assert_eq!(
        items[0].after.as_ref().unwrap().content,
        "\"v=DMARC1; p=none\""
    );
    assert!(items[0].unmatched.is_empty());
    // (b) iki DMARC -> 1 Update + 1 Delete (ikinci v=DMARC1 korumasi tetiklenmez)
    let (_, items) = plan_zone(
        &j,
        &z,
        &[
            rec("d1", "TXT", n, "v=DMARC1; p=reject"),
            rec("d2", "TXT", n, "v=DMARC1; p=quarantine"),
        ],
    );
    assert_eq!(
        ids(&items),
        [
            (ItemKind::Update, Some("d1".into())),
            (ItemKind::Delete, Some("d2".into()))
        ]
    );
    assert!(items.iter().all(|i| i.selected && i.unmatched.is_empty()));
    assert!(!items[0].note.contains("UYARI"), "{}", items[0].note);
    // (c) DMARC olmayan cop TXT -> Update (ne olursa olsun)
    let (_, items) = plan_zone(&j, &z, &[rec("t1", "TXT", n, "eski-not")]);
    assert_eq!(ids(&items), [(ItemKind::Update, Some("t1".into()))]);
    assert!(
        items[0].note.contains("eski-not -> v=DMARC1; p=none"),
        "{}",
        items[0].note
    );
    // (c2) cop TXT ONCE, DMARC sonra: DMARC kalir (guncellenir), cop silinir. Cop kayit
    // secilseydi Update "ikinci DMARC" cakismasina duser, DMARC silinir ve adda DMARC kalmazdi.
    let (_, items) = plan_zone(
        &j,
        &z,
        &[
            rec("t1", "TXT", n, "eski-not"),
            rec("d1", "TXT", n, "v=DMARC1; p=reject"),
        ],
    );
    assert_eq!(
        ids(&items),
        [
            (ItemKind::Update, Some("d1".into())),
            (ItemKind::Delete, Some("t1".into()))
        ]
    );
    // (c3) cop + zaten dogru DMARC: dogru olan korunur (NoChange), cop silinir
    let (_, items) = plan_zone(
        &j,
        &z,
        &[
            rec("t1", "TXT", n, "eski-not"),
            rec("d1", "TXT", n, "v=DMARC1; p=none"),
        ],
    );
    assert_eq!(
        ids(&items),
        [
            (ItemKind::NoChange, Some("d1".into())),
            (ItemKind::Delete, Some("t1".into()))
        ]
    );
    // (d) hic yok -> Create
    let (_, items) = plan_zone(&j, &z, &[]);
    assert_eq!(ids(&items), [(ItemKind::Create, None)]);
    assert!(items[0].unmatched.is_empty());
    // (e) zaten dogru -> NoChange
    let (_, items) = plan_zone(&j, &z, &[rec("d1", "TXT", n, "\"v=DMARC1; p=none\"")]);
    assert_eq!(ids(&items), [(ItemKind::NoChange, Some("d1".into()))]);
    // Baska addaki TXT'lere (@'daki SPF) dokunulmaz
    let (_, items) = plan_zone(&j, &z, &[rec("s1", "TXT", "ornek.com", "v=spf1 -all")]);
    assert_eq!(ids(&items), [(ItemKind::Create, None)]);
}

#[test]
fn apex_txt_collapse_any_rejected_any_alone_allowed() {
    let src = |dup: &str| {
        format!(
            "name = \"x\"\naccount = \"p\"\n[[actions]]\nkind = \"upsert\"\ntype = \"TXT\"\n\
             name = \"@\"\ncontent = \"v=spf1 -all\"\nselect = {{ mode = \"any\" }}\non_duplicates = \"{dup}\"\n"
        )
    };
    let e = toml::from_str::<Job>(&src("collapse"))
        .unwrap()
        .validate()
        .unwrap_err()
        .to_string();
    assert!(e.contains("collapse ile select=any"), "{e}");
    assert!(toml::from_str::<Job>(&src("conflict"))
        .unwrap()
        .validate()
        .is_ok());
    let dm = src("collapse").replace("name = \"@\"", "name = \"_dmarc\"");
    assert!(toml::from_str::<Job>(&dm).unwrap().validate().is_ok());
}

#[test]
fn on_missing_skip() {
    let mut j = ornek_job();
    if let cfdns::job::Action::Upsert { on_missing, .. } = &mut j.rules[0].actions[0] {
        *on_missing = cfdns::job::OnMissing::Skip;
    }
    let (_, items) = plan_zone(&j, &zone("ornek.com"), &[ornek_mx("ornek.com")]);
    assert_eq!(kinds(&items), vec![ItemKind::Skip]);
    assert!(!items[0].selected);
}

const QJOB: &str = r#"
name = "q"
account = "p"
[[conditions]]
type = "MX"
quantifier = "QUANT"
content = { mode = "exact", value = "mail.example.net" }
[[actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "v=DMARC1; p=none"
select = { mode = "prefix", value = "v=DMARC1" }
"#;

#[test]
fn quantifier_all_and_none() {
    let z = zone("ornek.com");
    let both = vec![
        ornek_mx("ornek.com"),
        rec("mx2", "MX", "ornek.com", "yedek.mx.com"),
    ];
    let only = vec![ornek_mx("ornek.com")];
    let other = vec![rec("mx2", "MX", "ornek.com", "yedek.mx.com")];

    let all = job(&QJOB.replace("QUANT", "all"));
    assert!(!plan_zone(&all, &z, &both).0.matched);
    assert!(plan_zone(&all, &z, &only).0.matched);
    assert!(!plan_zone(&all, &z, &[]).0.matched);

    let none = job(&QJOB.replace("QUANT", "none"));
    assert!(!plan_zone(&none, &z, &both).0.matched);
    assert!(plan_zone(&none, &z, &other).0.matched);
    let (rep, items) = plan_zone(&none, &z, &[]);
    assert!(rep.matched);
    assert_eq!(kinds(&items), vec![ItemKind::Create]);
}

#[test]
fn replace_mx_migration() {
    let j = job(r#"
name = "mx-tasi"
account = "p"
[[actions]]
kind = "replace"
type = "MX"
select = { mode = "exact", value = "eski.mx.net" }
content = "yeni.mx.net"
"#);
    let z = zone("ornek.com");
    let mut m1 = rec("m1", "MX", "ornek.com", "ESKI.mx.net.");
    m1.priority = Some(20);
    let recs = vec![
        m1,
        rec("m2", "MX", "sub.ornek.com", "eski.mx.net"),
        rec("m3", "MX", "ornek.com", "baska.mx.net"),
    ];
    let (rep, items) = plan_zone(&j, &z, &recs);
    assert!(rep.matched); // kosul yoksa her zone eslesir
    assert_eq!(kinds(&items), vec![ItemKind::Update, ItemKind::Update]);
    assert_eq!(items[0].record_id.as_deref(), Some("m1"));
    let a = items[0].after.as_ref().unwrap();
    assert_eq!(a.content, "yeni.mx.net");
    assert_eq!(a.priority, Some(20)); // priority korunur
    assert_eq!(items[1].record_id.as_deref(), Some("m2"));

    // Eski hedefli kayit yoksa Skip.
    let (_, items) = plan_zone(&j, &z, &[rec("m1", "MX", "ornek.com", "baska.mx.net")]);
    assert_eq!(kinds(&items), vec![ItemKind::Skip]);
}

#[test]
fn delete_with_select() {
    let j = job(r#"
name = "spf-sil"
account = "p"
[[actions]]
kind = "delete"
type = "TXT"
name = "@"
select = { mode = "contains", value = "include:eski.net" }
"#);
    let z = zone("ornek.com");
    let recs = vec![
        rec("t1", "TXT", "ornek.com", "\"v=spf1 include:eski.net -all\""),
        rec("t2", "TXT", "ornek.com", "\"v=spf1 include:yeni.net -all\""),
        rec(
            "t3",
            "TXT",
            "www.ornek.com",
            "\"v=spf1 include:eski.net -all\"",
        ),
    ];
    let (_, items) = plan_zone(&j, &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Delete]);
    assert_eq!(items[0].record_id.as_deref(), Some("t1"));
    assert!(items[0].selected);
}

#[test]
fn two_actions_same_record_second_conflicts() {
    let j = job(r#"
name = "cift"
account = "p"
[[actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "v=DMARC1; p=none"
select = { mode = "prefix", value = "v=DMARC1" }
[[actions]]
kind = "delete"
type = "TXT"
name = "_dmarc"
select = { mode = "contains", value = "p=reject" }
"#);
    let z = zone("ornek.com");
    let recs = vec![rec("d1", "TXT", "_dmarc.ornek.com", "v=DMARC1; p=reject")];
    let (_, items) = plan_zone(&j, &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Update, ItemKind::Conflict]);
    assert!(!items[1].selected);
    assert_eq!(items[1].action_index, Some(1));
}

#[test]
fn mx_upsert_create_default_priority_and_zone_template() {
    let j = job(r#"
name = "mx-ekle"
account = "p"
[[actions]]
kind = "upsert"
type = "mx"
name = "@"
content = "mx.{zone}"
"#);
    let (_, items) = plan_zone(&j, &zone("ornek.com"), &[]);
    assert_eq!(kinds(&items), vec![ItemKind::Create]);
    let a = items[0].after.as_ref().unwrap();
    assert_eq!(a.record_type, "MX");
    assert_eq!(a.name, "ornek.com");
    assert_eq!(a.content, "mx.ornek.com");
    assert_eq!(a.priority, Some(10));
}

#[test]
fn deterministic_output() {
    let z = zone("ornek.com");
    let recs = vec![
        ornek_mx("ornek.com"),
        rec("d1", "TXT", "_dmarc.ornek.com", "v=DMARC1; p=reject"),
    ];
    let a = serde_json::to_string(&plan_zone(&ornek_job(), &z, &recs).1).unwrap();
    let b = serde_json::to_string(&plan_zone(&ornek_job(), &z, &recs).1).unwrap();
    assert_eq!(a, b);
}

/// Regresyon: `@`'da TXT upsert'te `select` YAZILMAZSA (ortuk any) is gecersiz;
/// aksi halde CLI'da hicbir uyari olmadan `google-site-verification` kaydi SPF'e cevrilirdi.
/// Bilerek `select = { mode = "any" }` yazmak gecerli (TUI ⚠ uyarir); `_dmarc`'ta ortuk any serbest.
#[test]
fn apex_txt_implicit_select_rejected_explicit_any_allowed() {
    let src = |name: &str, sel: &str| {
        format!(
            "name = \"x\"\naccount = \"p\"\n[[actions]]\nkind = \"upsert\"\ntype = \"TXT\"\n\
             name = \"{name}\"\ncontent = \"v=spf1 include:_spf.example.net -all\"\n{sel}"
        )
    };
    let e = toml::from_str::<Job>(&src("@", ""))
        .unwrap()
        .validate()
        .unwrap_err()
        .to_string();
    assert!(e.contains("`select` açıkça belirtilmeli"), "{e}");
    assert!(
        e.contains("mode=prefix value=\"v=spf1\""),
        "öneri içerikten: {e}"
    );
    // Dar secim: dogrulama TXT'sine dokunulmaz, SPF eklenir.
    let narrow = job(&src(
        "@",
        "select = { mode = \"prefix\", value = \"v=spf1\" }",
    ));
    let z = zone("apx.com");
    let recs = vec![rec(
        "t1",
        "TXT",
        "apx.com",
        "\"google-site-verification=abc123\"",
    )];
    let (_, items) = plan_zone(&narrow, &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Create]);
    // Acikca yazilmis any: bilincli secim, gecerli (eskisi gibi tek kaydi gunceller).
    let any = job(&src("@", "select = { mode = \"any\" }"));
    let (_, items) = plan_zone(&any, &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Update]);
    // Tek amacli adda ortuk any serbest.
    assert!(toml::from_str::<Job>(&src("_dmarc", ""))
        .unwrap()
        .validate()
        .is_ok());
}

/// Regresyon: `_dmarc`'ta CNAME (devredilmis DMARC) varken TXT eklenemez; plan
/// "1 ekleme" yerine cakisma gosterir. CNAME'in kendisine dokunulmaz.
#[test]
fn cname_at_dmarc_blocks_txt_create() {
    let z = zone("cn.com");
    let recs = vec![
        ornek_mx("cn.com"),
        rec("c1", "CNAME", "_dmarc.cn.com", "cn.com.dmarc.vendor.net"),
    ];
    let (rep, items) = plan_zone(&ornek_job(), &z, &recs);
    assert!(rep.matched);
    assert_eq!(kinds(&items), vec![ItemKind::Conflict]);
    let it = &items[0];
    assert!(it.before.is_none());
    assert!(it.note.contains("CNAME var"), "{}", it.note);
    assert!(it.note.contains("cn.com.dmarc.vendor.net"), "{}", it.note);
    // Baska adda CNAME engel degil.
    let recs = vec![
        ornek_mx("cn.com"),
        rec("c1", "CNAME", "www.cn.com", "cn.com"),
    ];
    let (_, items) = plan_zone(&ornek_job(), &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Create]);
    // on_missing=skip ise zaten eklenmez: Skip kalir.
    let mut j = ornek_job();
    if let cfdns::job::Action::Upsert { on_missing, .. } = &mut j.rules[0].actions[0] {
        *on_missing = cfdns::job::OnMissing::Skip;
    }
    let recs = vec![
        ornek_mx("cn.com"),
        rec("c1", "CNAME", "_dmarc.cn.com", "cn.com.dmarc.vendor.net"),
    ];
    let (_, items) = plan_zone(&j, &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Skip]);
}

/// CNAME -> A gecisi: ayni iste once CNAME silinip sonra A eklenirse CNAME engeli uygulanmaz.
#[test]
fn cname_deleted_in_same_plan_does_not_block_create() {
    let j = job(r#"
name = "cname-to-a"
account = "p"
[[actions]]
kind = "delete"
type = "CNAME"
name = "www"
select = { mode = "exact", value = "x.example.net" }
[[actions]]
kind = "upsert"
type = "A"
name = "www"
content = "192.0.2.10"
"#);
    let z = zone("a.com");
    let recs = vec![rec("c1", "CNAME", "www.a.com", "x.example.net")];
    let (_, items) = plan_zone(&j, &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Delete, ItemKind::Create]);
    // CNAME'i silmeyen is: A eklenmez, cakisma.
    let j = job(r#"
name = "a"
account = "p"
[[actions]]
kind = "upsert"
type = "A"
name = "www"
content = "192.0.2.10"
"#);
    let (_, items) = plan_zone(&j, &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Conflict]);
}

/// Regresyon: `_dmarc`'ta "fark etmez" ile secilen DMARC OLMAYAN TXT notlarda "DMARC"
/// diye anilmaz (silme notu ve cakisma notu); gercek DMARC kayitlari yine "DMARC".
#[test]
fn non_dmarc_txt_at_dmarc_not_labelled_dmarc() {
    let z = zone("zeta.com");
    let recs = vec![
        ornek_mx("zeta.com"),
        rec("d1", "TXT", "_dmarc.zeta.com", "\"v=DMARC1; p=reject\""),
        rec("t1", "TXT", "_dmarc.zeta.com", "\"baska-dogrulama=1\""),
    ];
    // teke indir: DMARC kalir (guncellenir), oteki TXT silinir.
    let (_, items) = plan_zone(&ornek_job(), &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Update, ItemKind::Delete]);
    let del = &items[1];
    assert_eq!(
        del.note,
        "TXT _dmarc.zeta.com silinecek (collapse, fazla kayit): baska-dogrulama=1"
    );
    // iki DMARC: silinen de DMARC'tir.
    let recs2 = vec![
        ornek_mx("zeta.com"),
        rec("d1", "TXT", "_dmarc.zeta.com", "\"v=DMARC1; p=reject\""),
        rec("d2", "TXT", "_dmarc.zeta.com", "\"v=DMARC1; p=quarantine\""),
    ];
    let (_, items) = plan_zone(&ornek_job(), &z, &recs2);
    assert!(
        items[1].note.starts_with("DMARC silinecek (collapse"),
        "{}",
        items[1].note
    );
    // cakisma say + fark etmez: "2 DMARC" denmez.
    let mut j = ornek_job();
    if let cfdns::job::Action::Upsert { on_duplicates, .. } = &mut j.rules[0].actions[0] {
        *on_duplicates = cfdns::job::OnDuplicates::Conflict;
    }
    let (_, items) = plan_zone(&j, &z, &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Conflict]);
    assert!(
        items[0]
            .note
            .starts_with("TXT _dmarc.zeta.com: 2 eslesen kayit var"),
        "{}",
        items[0].note
    );
    let (_, items) = plan_zone(&j, &z, &recs2);
    assert!(
        items[0].note.starts_with("DMARC: 2 eslesen kayit var"),
        "{}",
        items[0].note
    );
}
