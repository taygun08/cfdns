//! "hangisi"ne `*` yazma tuzagi ve "ikinci v=ETIKET kaydi" emniyeti (gercek kullanici raporu):
//! MX=mail.example.net olan domainlerde _dmarc TXT upsert'i, select = exact "*" ile kuruldu;
//! mevcut `v=DMARC1; p=quarantine; ...` secime uymadigi icin motor ikinci bir DMARC kaydi
//! olusturmayi planliyordu.
use cfdns::engine::{plan_zone, ItemKind, PlanItem};
use cfdns::job::{is_wildcard_misuse, select_covers_tag, txt_tag, Job, MatchExpr, MatchMode};
use cfdns::model::{DnsRecord, Zone};

fn parse(src: &str) -> Job {
    toml::from_str(src).unwrap_or_else(|e| panic!("{e}\n{src}"))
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
        proxied: None,
        priority: if t == "MX" { Some(10) } else { None },
        comment: None,
        extra: Default::default(),
    }
}
fn dump(items: &[PlanItem]) -> String {
    items
        .iter()
        .map(|i| format!("{:?} id={:?} {}", i.kind, i.record_id, i.note))
        .collect::<Vec<_>>()
        .join("\n")
}
fn kinds(items: &[PlanItem]) -> Vec<ItemKind> {
    items.iter().map(|i| i.kind).collect()
}

const DMARC_NEW: &str = "v=DMARC1; p=none; sp=none; adkim=r; aspf=r";
const DMARC_OLD: &str = "v=DMARC1; p=quarantine; sp=none; adkim=r; aspf=r";

/// Kullanicinin TUI'de kurdugu is, birebir (select = tam olarak "*").
fn user_job(select: &str) -> String {
    format!(
        r#"
name = "dmarc-standart-tui"
account = "ornek"
[[rules]]
[[rules.conditions]]
type = "MX"
name = "@"
content = {{ mode = "exact", value = "mail.example.net" }}
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "{DMARC_NEW}"
select = {select}
on_missing = "create"
on_duplicates = "conflict"
"#
    )
}

fn ornek_records(z: &str, extra: &[(&str, &str, &str)]) -> Vec<DnsRecord> {
    let mut v = vec![rec("mx", "MX", z, "mail.example.net")];
    for (i, (t, n, c)) in extra.iter().enumerate() {
        v.push(rec(&format!("r{i}"), t, n, c));
    }
    v
}

// --- 1) Dogrulama ------------------------------------------------------------------

#[test]
fn user_scenario_select_exact_star_is_rejected() {
    let j = parse(&user_job(r#"{ mode = "exact", value = "*" }"#));
    let issues = j.issues();
    let msg = issues
        .iter()
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(issues.len(), 1, "{msg}");
    assert!(
        msg.starts_with("Kural 1, Eylem 1: Hangisi (`select`):"),
        "{msg}"
    );
    assert!(
        msg.contains("'*' burada joker değil, içeriği tam olarak '*' olan kaydı arar"),
        "{msg}"
    );
    // `_dmarc` tek amacli TXT adi: oneri "fark etmez" (onceden `v=DMARC1` ile baslayan).
    assert!(
        msg.contains("mode=any (\"fark etmez\"; bu addaki her TXT aynı işin kaydıdır)"),
        "{msg}"
    );
    assert!(!msg.contains("mode=prefix"), "{msg}");
    assert!(j.validate().is_err());
    // Oneriyi uygulamak (select=any) isi gecerli kilar; "teke indir" ile de.
    assert!(parse(&user_job(r#"{ mode = "any" }"#)).validate().is_ok());
    let collapse = user_job(r#"{ mode = "any" }"#).replace(
        "on_duplicates = \"conflict\"",
        "on_duplicates = \"collapse\"",
    );
    assert!(parse(&collapse).validate().is_ok());
}

#[test]
fn wildcard_like_values_rejected_in_select_and_condition_but_not_regex() {
    for (mode, v) in [
        ("exact", "*"),
        ("prefix", "*"),
        ("contains", "*"),
        ("exact", " * "),
        ("exact", ".*"),
        ("exact", "%"),
        ("exact", "?"),
        ("contains", "**"),
    ] {
        let sel = format!(r#"{{ mode = "{mode}", value = "{v}" }}"#);
        let j = parse(&user_job(&sel));
        assert!(
            j.issues()
                .iter()
                .any(|i| i.message.contains("burada joker değil")),
            "select {mode} {v:?}"
        );
        // Kosul degerinde de
        let c = format!(
            r#"
name = "x"
account = "p"
[[rules]]
[[rules.conditions]]
type = "MX"
name = "@"
content = {{ mode = "{mode}", value = "{v}" }}
"#
        );
        let issues = parse(&c).issues();
        assert!(
            issues
                .iter()
                .any(|i| i.to_string().starts_with("Kural 1, Koşul 1: Değer")
                    && i.message.contains("mode=any")),
            "kosul {mode} {v:?}: {issues:?}"
        );
    }
    // Regex'te ".*" "herhangi" demektir: hata yok.
    let j = parse(&user_job(r#"{ mode = "regex", value = "^v=DMARC1" }"#));
    assert!(j.validate().is_ok(), "{:?}", j.issues());
    let c = parse(
        r#"
name = "x"
account = "p"
[[rules]]
[[rules.conditions]]
type = "MX"
name = "@"
content = { mode = "regex", value = ".*" }
"#,
    );
    assert!(c.validate().is_ok(), "{:?}", c.issues());
    // Gercek degerler etkilenmez; ad alanindaki "*" anlamini korur.
    let j = parse(
        r#"
name = "x"
account = "p"
[[rules]]
[[rules.conditions]]
type = "A"
name = "*"
content = { mode = "exact", value = "1.2.3.4" }
[[rules.actions]]
kind = "replace"
type = "A"
name = "*"
select = { mode = "contains", value = "1.2.3.*x" }
content = "5.6.7.8"
"#,
    );
    assert!(j.validate().is_ok(), "{:?}", j.issues());
}

#[test]
fn star_hint_depends_on_action() {
    let src = |kind: &str, t: &str, extra: &str| {
        format!(
            r#"
name = "x"
account = "p"
[[rules]]
[[rules.actions]]
kind = "{kind}"
type = "{t}"
name = "@"
select = {{ mode = "exact", value = "*" }}
{extra}
"#
        )
    };
    let msg = |s: String| {
        parse(&s)
            .issues()
            .iter()
            .map(|i| i.message.clone())
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(msg(src("upsert", "A", "content = \"1.2.3.4\"")).contains("mode=any (her değer)"));
    assert!(msg(src("upsert", "TXT", "content = \"v=spf1 -all\"")).contains("value=\"v=spf1\""));
    assert!(msg(src("delete", "A", "")).contains("\"her kayıt\" kabul edilmez"));
}

#[test]
fn helper_semantics() {
    assert_eq!(txt_tag(DMARC_NEW).as_deref(), Some("v=DMARC1"));
    assert_eq!(
        txt_tag("\"v=spf1 include:x -all\"").as_deref(),
        Some("v=spf1")
    );
    assert_eq!(
        txt_tag("v=DKIM1; k=rsa; p=MIGf").as_deref(),
        Some("v=DKIM1")
    );
    assert_eq!(txt_tag("v=STSv1; id=1").as_deref(), Some("v=STSv1"));
    assert_eq!(txt_tag("google-site-verification=abc"), None);
    assert_eq!(txt_tag("v="), None);
    let m = |mode, v: &str| MatchExpr {
        mode,
        value: v.into(),
        case_sensitive: false,
    };
    assert!(select_covers_tag(
        &m(MatchMode::Prefix, "v=DMARC1"),
        "v=DMARC1"
    ));
    assert!(select_covers_tag(
        &m(MatchMode::Prefix, "v=dmarc1;"),
        "v=DMARC1"
    ));
    assert!(select_covers_tag(&m(MatchMode::Any, ""), "v=DMARC1"));
    assert!(!select_covers_tag(
        &m(MatchMode::Exact, DMARC_OLD),
        "v=DMARC1"
    ));
    assert!(!select_covers_tag(
        &m(MatchMode::Prefix, "v=DMARC1; p=q"),
        "v=DMARC1"
    ));
    assert!(is_wildcard_misuse(&m(MatchMode::Exact, "*")));
    assert!(!is_wildcard_misuse(&m(MatchMode::Regex, ".*")));
    assert!(!is_wildcard_misuse(&m(MatchMode::Any, "*")));
    assert!(!is_wildcard_misuse(&m(MatchMode::Prefix, "v=*")));
}

// --- 2) Motor emniyeti -------------------------------------------------------------

#[test]
fn user_scenario_plan_zone_conflict_not_create() {
    // validate atlanarak (TUI/CLI dogrulamayi gecse bile) motor ikinci DMARC'i olusturmaz.
    let j = parse(&user_job(r#"{ mode = "exact", value = "*" }"#));
    let recs = ornek_records("beta.com", &[("TXT", "_dmarc.beta.com", DMARC_OLD)]);
    let (rep, items) = plan_zone(&j, &zone("beta.com"), &recs);
    assert!(rep.matched);
    let d = dump(&items);
    assert_eq!(kinds(&items), vec![ItemKind::Conflict], "{d}");
    let it = &items[0];
    assert!(!it.selected, "{d}");
    assert!(it.record_id.is_none(), "{d}");
    assert!(
        it.note.contains("Bu adda zaten bir v=DMARC1 kaydi var")
            && it.note.contains("p=quarantine")
            && it.note.contains("'hangisi' secimine uymadi")
            && it
                .note
                .contains("ikinci v=DMARC1 kaydi DMARC'i gecersiz kilar")
            && it.note.contains("'v=DMARC1 ile baslayan'"),
        "{d}"
    );
    assert_eq!(it.unmatched, vec![DMARC_OLD.to_string()]);
    // Tirnakli / buyuk-kucuk harf farkli mevcut kayit da ayni etiket sayilir.
    let recs = ornek_records(
        "zeta.com",
        &[(
            "TXT",
            "_dmarc.zeta.com",
            "\"V=dmarc1; p=quarantine; rua=mailto:d@zeta.com\"",
        )],
    );
    let (_, items) = plan_zone(&j, &zone("zeta.com"), &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Conflict], "{}", dump(&items));
}

#[test]
fn exact_other_value_also_guarded_and_prefix_select_updates() {
    // select baska bir tam deger: yine ikinci DMARC olusmaz.
    let j = parse(&user_job(
        r#"{ mode = "exact", value = "v=DMARC1; p=reject" }"#,
    ));
    assert!(j.validate().is_ok());
    let recs = ornek_records("beta.com", &[("TXT", "_dmarc.beta.com", DMARC_OLD)]);
    let (_, items) = plan_zone(&j, &zone("beta.com"), &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Conflict], "{}", dump(&items));
    // Dogru secim (v=DMARC1 ile baslayan): Update, Create yok.
    let j = parse(&user_job(r#"{ mode = "prefix", value = "v=DMARC1" }"#));
    let (_, items) = plan_zone(&j, &zone("beta.com"), &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Update], "{}", dump(&items));
    assert!(items[0].unmatched.is_empty());
}

#[test]
fn create_still_planned_when_no_dmarc_exists() {
    let j = parse(&user_job(r#"{ mode = "exact", value = "*" }"#));
    let recs = ornek_records("alpha.com.tr", &[]);
    let (_, items) = plan_zone(&j, &zone("alpha.com.tr"), &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Create], "{}", dump(&items));
    assert!(items[0].unmatched.is_empty());
}

#[test]
fn other_tag_at_same_name_does_not_block_dmarc_create() {
    // Ayni adda SPF (farkli etiket) ve dogrulama TXT'si var: DMARC olusturma etkilenmez ama
    // onizleme icin "secime uymayan" kayitlar listelenir.
    let j = parse(&user_job(r#"{ mode = "prefix", value = "v=DMARC1" }"#));
    let recs = ornek_records(
        "beta.com",
        &[
            ("TXT", "_dmarc.beta.com", "v=spf1 -all"),
            ("TXT", "_dmarc.beta.com", "baska-dogrulama=1"),
        ],
    );
    let (_, items) = plan_zone(&j, &zone("beta.com"), &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Create], "{}", dump(&items));
    assert_eq!(
        items[0].unmatched,
        vec!["v=spf1 -all".to_string(), "baska-dogrulama=1".to_string()]
    );
}

#[test]
fn spf_gets_same_guard() {
    let src = |sel: &str| {
        format!(
            r#"
name = "spf"
account = "p"
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "@"
content = "v=spf1 include:_spf.example.net -all"
select = {sel}
"#
        )
    };
    let recs = vec![
        rec("s1", "TXT", "beta.com", "\"v=spf1 ip4:192.0.2.1 -all\""),
        rec("g1", "TXT", "beta.com", "google-site-verification=abc"),
    ];
    let j = parse(&src(r#"{ mode = "exact", value = "*" }"#));
    assert!(j.validate().is_err());
    let (_, items) = plan_zone(&j, &zone("beta.com"), &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Conflict], "{}", dump(&items));
    assert!(
        items[0].note.contains("v=spf1 kaydi var")
            && items[0].note.contains("SPF'i gecersiz kilar"),
        "{}",
        dump(&items)
    );
    // Dogru secimle Update.
    let j = parse(&src(r#"{ mode = "prefix", value = "v=spf1" }"#));
    let (_, items) = plan_zone(&j, &zone("beta.com"), &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Update], "{}", dump(&items));
    // SPF yokken (yalniz dogrulama TXT'si) Create devam eder.
    let (_, items) = plan_zone(&j, &zone("beta.com"), &recs[1..]);
    assert_eq!(kinds(&items), vec![ItemKind::Create], "{}", dump(&items));
}

#[test]
fn record_deleted_earlier_in_same_plan_does_not_block_create() {
    // Kural 1 eski DMARC'i siliyor, Kural 2 yenisini ekliyor: emniyet engel olmaz.
    let src = format!(
        r#"
name = "yeniden"
account = "p"
[[rules]]
[[rules.actions]]
kind = "delete"
type = "TXT"
name = "_dmarc"
select = {{ mode = "contains", value = "p=quarantine" }}
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "{DMARC_NEW}"
select = {{ mode = "exact", value = "{DMARC_NEW}" }}
"#
    );
    let j = parse(&src);
    assert!(j.validate().is_ok(), "{:?}", j.issues());
    let recs = vec![rec("d1", "TXT", "_dmarc.beta.com", DMARC_OLD)];
    let (_, items) = plan_zone(&j, &zone("beta.com"), &recs);
    assert_eq!(
        kinds(&items),
        vec![ItemKind::Delete, ItemKind::Create],
        "{}",
        dump(&items)
    );
}

#[test]
fn two_actions_creating_same_tag_conflict() {
    let src = r#"
name = "iki"
account = "p"
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "v=DMARC1; p=none"
select = { mode = "exact", value = "v=DMARC1; p=none" }
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "v=DMARC1; p=reject"
select = { mode = "exact", value = "v=DMARC1; p=reject" }
"#;
    let j = parse(src);
    let (_, items) = plan_zone(&j, &zone("beta.com"), &[]);
    assert_eq!(
        kinds(&items),
        vec![ItemKind::Create, ItemKind::Conflict],
        "{}",
        dump(&items)
    );
}

#[test]
fn old_plan_json_without_unmatched_still_reads() {
    let raw = r#"{"zone_id":"z","zone_name":"a.com","rule_index":0,"action_index":0,
        "kind":"create","record_id":null,"before":null,
        "after":{"type":"TXT","name":"_dmarc.a.com","content":"\"v=DMARC1; p=none\"","ttl":1},
        "note":"x","selected":true}"#;
    let it: PlanItem = serde_json::from_str(raw).unwrap();
    assert!(it.unmatched.is_empty());
    // Bos liste yazilmaz (eski bicimle ayni cikti).
    let out = serde_json::to_string(&it).unwrap();
    assert!(!out.contains("unmatched"), "{out}");
}

/// jobs/dmarc-standart.toml artik `_dmarc`'ta "fark etmez" (select=any) + "teke indir" (collapse).
#[test]
fn ornek_example_job_any_collapse_behaviour() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("jobs/dmarc-standart.toml");
    let j = Job::load(&path).unwrap();
    // Mevcut p=quarantine: Update
    let recs = ornek_records("beta.com", &[("TXT", "_dmarc.beta.com", DMARC_OLD)]);
    let (_, items) = plan_zone(&j, &zone("beta.com"), &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Update], "{}", dump(&items));
    // Yok: Create
    let (_, items) = plan_zone(
        &j,
        &zone("alpha.com.tr"),
        &ornek_records("alpha.com.tr", &[]),
    );
    assert_eq!(kinds(&items), vec![ItemKind::Create], "{}", dump(&items));
    // Iki DMARC: artik Conflict degil — ilki guncellenir, ikincisi silinir (teke indir)
    let recs = ornek_records(
        "psi.com.tr",
        &[
            ("TXT", "_dmarc.psi.com.tr", "v=DMARC1; p=reject"),
            ("TXT", "_dmarc.psi.com.tr", "v=DMARC1; p=quarantine"),
        ],
    );
    let (_, items) = plan_zone(&j, &zone("psi.com.tr"), &recs);
    assert_eq!(
        kinds(&items),
        vec![ItemKind::Update, ItemKind::Delete],
        "{}",
        dump(&items)
    );
    assert_eq!(items[0].record_id.as_deref(), Some("r0"));
    assert_eq!(items[1].record_id.as_deref(), Some("r1"));
    assert!(items.iter().all(|i| i.selected), "{}", dump(&items));
    // DMARC + DMARC olmayan TXT (sahte verideki zeta.com): DMARC guncellenir, oteki TXT
    // SILINIR. Kabul edilen davranis: `_dmarc` yalniz DMARC icindir.
    let recs = ornek_records(
        "zeta.com",
        &[
            ("TXT", "_dmarc.zeta.com", DMARC_OLD),
            ("TXT", "_dmarc.zeta.com", "baska-dogrulama=1"),
        ],
    );
    let (_, items) = plan_zone(&j, &zone("zeta.com"), &recs);
    assert_eq!(
        kinds(&items),
        vec![ItemKind::Update, ItemKind::Delete],
        "{}",
        dump(&items)
    );
    assert_eq!(items[0].record_id.as_deref(), Some("r0"));
    assert!(
        items[1].note.contains("baska-dogrulama=1"),
        "{}",
        dump(&items)
    );
    // Yalniz DMARC olmayan TXT: o kayit DMARC'a cevrilir (ne olursa olsun guncellenir)
    let recs = ornek_records("teta.com", &[("TXT", "_dmarc.teta.com", "eski-not")]);
    let (_, items) = plan_zone(&j, &zone("teta.com"), &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Update], "{}", dump(&items));
    assert!(items[0].unmatched.is_empty());
}

// --- 3) Regresyon testleri ------------------------------------------------------------------

/// Kural 1 upsert (prefix v=DMARC1, create) + Kural 2 replace ("p=quarantine; v=DMARC1" ->
/// "v=DMARC1; p=quarantine"): sira ne olursa olsun adda iki v=DMARC1 PLANLANMAZ.
fn create_and_replace_job(replace_first: bool) -> Job {
    let upsert = format!(
        r#"
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "{DMARC_NEW}"
select = {{ mode = "prefix", value = "v=DMARC1" }}
on_missing = "create"
"#
    );
    let replace = r#"
[[rules]]
[[rules.actions]]
kind = "replace"
type = "TXT"
name = "_dmarc"
select = { mode = "contains", value = "v=DMARC1" }
content = "v=DMARC1; p=quarantine"
"#;
    let body = if replace_first {
        format!("{replace}{upsert}")
    } else {
        format!("{upsert}{replace}")
    };
    let j = parse(&format!("name = \"iki-kural\"\naccount = \"p\"\n{body}"));
    assert!(j.validate().is_ok(), "{:?}", j.issues());
    j
}

#[test]
fn create_then_replace_to_same_tag_conflicts() {
    let recs = vec![rec(
        "d",
        "TXT",
        "_dmarc.delta.org",
        "p=quarantine; v=DMARC1",
    )];
    let (_, items) = plan_zone(&create_and_replace_job(false), &zone("delta.org"), &recs);
    let d = dump(&items);
    assert_eq!(
        kinds(&items),
        vec![ItemKind::Create, ItemKind::Conflict],
        "{d}"
    );
    assert!(
        items[1]
            .note
            .contains("Kural 1 eylem #1 bu adda v=DMARC1 kaydi olusturuyor")
            && items[1].note.contains("ikinci v=DMARC1 kaydi olusurdu")
            && items[1].note.contains("DMARC'i gecersiz kilar"),
        "{d}"
    );
    assert!(!items[1].selected);
}

#[test]
fn replace_then_create_same_tag_conflicts() {
    let recs = vec![rec(
        "d",
        "TXT",
        "_dmarc.delta.org",
        "p=quarantine; v=DMARC1",
    )];
    let (_, items) = plan_zone(&create_and_replace_job(true), &zone("delta.org"), &recs);
    let d = dump(&items);
    assert_eq!(
        kinds(&items),
        vec![ItemKind::Update, ItemKind::Conflict],
        "{d}"
    );
    assert!(
        items[1]
            .note
            .contains("Kural 1 eylem #1 bu adda bir kaydi v=DMARC1'e ceviriyor"),
        "{d}"
    );
}

#[test]
fn quoted_star_is_rejected_too() {
    for v in [r#"\"*\""#, r#" \"*\" "#, r#"\"%\""#] {
        let j = parse(&user_job(&format!(
            r#"{{ mode = "exact", value = "{v}" }}"#
        )));
        assert!(
            j.issues()
                .iter()
                .any(|i| i.message.contains("burada joker değil")),
            "{v}: {:?}",
            j.issues()
        );
    }
}

#[test]
fn collapse_star_hint_does_not_suggest_any() {
    let j = parse(
        r#"
name = "x"
account = "p"
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "A"
name = "@"
content = "1.2.3.4"
select = { mode = "exact", value = "*" }
on_duplicates = "collapse"
"#,
    );
    let msg = j
        .issues()
        .iter()
        .map(|i| i.message.clone())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!msg.contains("mode=any (her değer) seçin"), "{msg}");
    assert!(
        msg.contains("on_duplicates'i collapse dışına alıp"),
        "{msg}"
    );
}

/// Ayni planda silinecek kayit "secime uymayan" diye listelenmez (yanlis "YANINA eklenir").
#[test]
fn record_deleted_in_plan_not_listed_as_unmatched() {
    let src = format!(
        r#"
name = "sil-ekle"
account = "p"
[[rules]]
[[rules.actions]]
kind = "delete"
type = "TXT"
name = "_dmarc"
select = {{ mode = "prefix", value = "v=DMARC1; p=quarantine" }}
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "{DMARC_NEW}"
select = {{ mode = "exact", value = "{DMARC_NEW}" }}
"#
    );
    let recs = vec![
        rec("d1", "TXT", "_dmarc.beta.com", DMARC_OLD),
        rec("g1", "TXT", "_dmarc.beta.com", "dogrulama=1"),
    ];
    let (_, items) = plan_zone(&parse(&src), &zone("beta.com"), &recs);
    assert_eq!(
        kinds(&items),
        vec![ItemKind::Delete, ItemKind::Create],
        "{}",
        dump(&items)
    );
    assert_eq!(items[1].unmatched, vec!["dogrulama=1".to_string()]);
}

/// Guncellemede seçime uymayan ikinci v=DMARC1 kaydi kalirsa kalem bunu tasir (not + unmatched).
#[test]
fn update_with_remaining_second_dmarc_is_warned() {
    let j = parse(&user_job(
        r#"{ mode = "exact", value = "v=DMARC1; p=reject" }"#,
    ));
    let recs = ornek_records(
        "psi.com.tr",
        &[
            ("TXT", "_dmarc.psi.com.tr", "v=DMARC1; p=reject"),
            ("TXT", "_dmarc.psi.com.tr", "v=DMARC1; p=quarantine"),
            ("TXT", "_dmarc.psi.com.tr", "dogrulama=1"),
        ],
    );
    let (_, items) = plan_zone(&j, &zone("psi.com.tr"), &recs);
    let d = dump(&items);
    assert_eq!(kinds(&items), vec![ItemKind::Update], "{d}");
    assert_eq!(
        items[0].unmatched,
        vec!["v=DMARC1; p=quarantine".to_string()],
        "{d}"
    );
    assert!(
        items[0]
            .note
            .contains("UYARI: bu adda 'hangisi' secimine uymayan 1 v=DMARC1 kaydi daha var")
            && items[0].note.contains("birden fazla v=DMARC1 kalir"),
        "{d}"
    );
    // Dogru secim (prefix) iki kaydi da secer: on_duplicates=conflict, uyari yok.
    let j = parse(&user_job(r#"{ mode = "prefix", value = "v=DMARC1" }"#));
    let (_, items) = plan_zone(&j, &zone("psi.com.tr"), &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Conflict], "{}", dump(&items));
    assert!(items[0].unmatched.is_empty());
}

/// Secime uymayan tek kayit zaten istenen degerde: Conflict degil NoChange; meta farkliysa
/// Conflict notu bunu soyler.
#[test]
fn unmatched_record_already_equal_is_nochange() {
    let j = parse(&user_job(
        r#"{ mode = "exact", value = "v=DMARC1; p=reject" }"#,
    ));
    let recs = ornek_records("gamma.net", &[("TXT", "_dmarc.gamma.net", DMARC_NEW)]);
    let (_, items) = plan_zone(&j, &zone("gamma.net"), &recs);
    let d = dump(&items);
    assert_eq!(kinds(&items), vec![ItemKind::NoChange], "{d}");
    assert_eq!(items[0].record_id.as_deref(), Some("r0"));
    assert!(items[0].note.contains("icerigi ayni; eklenmeyecek"), "{d}");
    // ttl farkli istenmis: yine eklenmez, Conflict + "zaten istenen degerde".
    let src = user_job(r#"{ mode = "exact", value = "v=DMARC1; p=reject" }"#).replace(
        "on_missing = \"create\"",
        "on_missing = \"create\"\nttl = 300",
    );
    let (_, items) = plan_zone(&parse(&src), &zone("gamma.net"), &recs);
    let d = dump(&items);
    assert_eq!(kinds(&items), vec![ItemKind::Conflict], "{d}");
    assert!(items[0].note.contains("zaten istenen degerde"), "{d}");
    // Iki kayit (biri ayni): Conflict (adda zaten iki DMARC var).
    let recs = ornek_records(
        "gamma.net",
        &[
            ("TXT", "_dmarc.gamma.net", DMARC_NEW),
            ("TXT", "_dmarc.gamma.net", DMARC_OLD),
        ],
    );
    let (_, items) = plan_zone(&j, &zone("gamma.net"), &recs);
    assert_eq!(kinds(&items), vec![ItemKind::Conflict], "{}", dump(&items));
}

// --- 4) Uygulama on kontrolu (sahte API) -----------------------------------------------

mod apply {
    use super::*;
    use cfdns::cf::CfClient;
    use cfdns::config::Auth;
    use cfdns::engine::{apply_plan, build_plan};
    use cfdns::journal::Journal;
    use serde_json::{json, Value};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use wiremock::matchers::any;
    use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

    struct Fake {
        recs: Arc<Mutex<Vec<Value>>>,
        n: Arc<Mutex<u32>>,
    }
    fn ok(result: Value) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(json!({
            "success": true, "errors": [], "messages": [], "result": result,
            "result_info": {"page": 1, "per_page": 50, "total_pages": 1, "count": 0, "total_count": 0}
        }))
    }
    impl Respond for Fake {
        fn respond(&self, req: &Request) -> ResponseTemplate {
            let p = req.url.path().to_string();
            let m = req.method.as_str();
            if p == "/zones" {
                return ok(json!([{"id":"z1","name":"beta.com","status":"active",
                    "account":{"id":"acc","name":"x"}}]));
            }
            if p == "/zones/z1/dns_records" && m == "GET" {
                let q: Vec<(String, String)> = req
                    .url
                    .query_pairs()
                    .map(|(a, b)| (a.into(), b.into()))
                    .collect();
                let get = |k: &str| q.iter().find(|(a, _)| a == k).map(|(_, b)| b.clone());
                let t = get("type");
                let n = get("name").or(get("name.exact"));
                let f: Vec<Value> = self
                    .recs
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|r| t.as_ref().is_none_or(|t| r["type"] == *t))
                    .filter(|r| n.as_ref().is_none_or(|n| r["name"] == *n))
                    .cloned()
                    .collect();
                return ok(json!(f));
            }
            if p == "/zones/z1/dns_records" && m == "POST" {
                let mut b: Value = serde_json::from_slice(&req.body).unwrap();
                let mut n = self.n.lock().unwrap();
                *n += 1;
                b["id"] = json!(format!("new{}", *n));
                self.recs.lock().unwrap().push(b.clone());
                return ok(b);
            }
            if let Some(id) = p.strip_prefix("/zones/z1/dns_records/") {
                let mut recs = self.recs.lock().unwrap();
                let pos = recs.iter().position(|r| r["id"] == id);
                return match (m, pos) {
                    ("GET", Some(i)) => ok(recs[i].clone()),
                    ("DELETE", Some(i)) => {
                        recs.remove(i);
                        ok(json!({"id": id}))
                    }
                    ("PATCH", Some(i)) => {
                        let b: Value = serde_json::from_slice(&req.body).unwrap();
                        for (k, v) in b.as_object().unwrap() {
                            recs[i][k] = v.clone();
                        }
                        ok(recs[i].clone())
                    }
                    _ => ResponseTemplate::new(404).set_body_json(json!({"success": false,
                        "errors": [{"code": 81044, "message": "Record does not exist."}],
                        "messages": [], "result": null})),
                };
            }
            ResponseTemplate::new(404)
        }
    }

    async fn server(recs: Vec<Value>) -> (MockServer, CfClient, Arc<Mutex<Vec<Value>>>) {
        let srv = MockServer::start().await;
        let recs = Arc::new(Mutex::new(recs));
        Mock::given(any())
            .respond_with(Fake {
                recs: recs.clone(),
                n: Arc::new(Mutex::new(0)),
            })
            .mount(&srv)
            .await;
        let client = CfClient::with_base_url(Auth::Token("t".into()), &srv.uri())
            .unwrap()
            .with_retry_base(Duration::from_millis(1));
        (srv, client, recs)
    }

    fn dmarcs(recs: &Arc<Mutex<Vec<Value>>>) -> Vec<String> {
        recs.lock()
            .unwrap()
            .iter()
            .filter(|r| r["type"] == "TXT" && r["name"] == "_dmarc.beta.com")
            .map(|r| normalize_content("TXT", r["content"].as_str().unwrap()))
            .filter(|c| c.to_ascii_lowercase().starts_with("v=dmarc1"))
            .collect()
    }
    use cfdns::model::normalize_content;

    /// Onizlemede silme kalemi kaldirilir (ya da silme basarisiz olur): ayni plandaki Create
    /// ikinci DMARC'i OLUSTURMAZ — on kontrol durdurur.
    #[tokio::test]
    async fn deselected_delete_blocks_create_at_apply() {
        let (_srv, client, recs) = server(vec![
            json!({"id":"d1","type":"TXT","name":"_dmarc.beta.com","content":DMARC_OLD,"ttl":1}),
        ])
        .await;
        let job = parse(&format!(
            r#"
name = "sil-ekle"
account = "p"
[[rules]]
[[rules.actions]]
kind = "delete"
type = "TXT"
name = "_dmarc"
select = {{ mode = "prefix", value = "v=DMARC1; p=quarantine" }}
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "{DMARC_NEW}"
select = {{ mode = "exact", value = "{DMARC_NEW}" }}
"#
        ));
        let mut plan = build_plan(&client, &job, "p", 2, None).await.unwrap();
        assert_eq!(
            kinds(&plan.items),
            vec![ItemKind::Delete, ItemKind::Create],
            "{}",
            dump(&plan.items)
        );
        plan.items[0].selected = false; // kullanici silmeyi kaldirdi
        let log = tempfile::tempdir().unwrap();
        let mut j = Journal::start(log.path(), "p", &job, &plan, None).unwrap();
        let rep = apply_plan(&client, &plan, &mut j, 4, None).await.unwrap();
        assert_eq!(rep.results.len(), 1);
        assert!(!rep.results[0].ok);
        assert!(
            rep.results[0]
                .message
                .contains("ayni isimde zaten bir v=DMARC1 kaydi var"),
            "{}",
            rep.results[0].message
        );
        assert!(!rep.results[0].message.starts_with("drift:"));
        assert_eq!(dmarcs(&recs), vec![DMARC_OLD.to_string()]);
    }

    /// Update bir kaydi v=DMARC1'e ceviriyor; plandan sonra adda baska bir v=DMARC1 olusmus:
    /// on kontrol guncellemeyi durdurur (ikinci DMARC olusmaz).
    #[tokio::test]
    async fn update_to_tag_blocked_when_other_dmarc_exists_at_apply() {
        let (_srv, client, recs) = server(vec![
            json!({"id":"d1","type":"TXT","name":"_dmarc.beta.com","content":"p=quarantine; v=DMARC1","ttl":1}),
        ])
        .await;
        let job = parse(
            r#"
name = "duzelt"
account = "p"
[[rules]]
[[rules.actions]]
kind = "replace"
type = "TXT"
name = "_dmarc"
select = { mode = "contains", value = "v=DMARC1" }
content = "v=DMARC1; p=quarantine"
"#,
        );
        let plan = build_plan(&client, &job, "p", 2, None).await.unwrap();
        assert_eq!(kinds(&plan.items), vec![ItemKind::Update]);
        recs.lock().unwrap().push(
            json!({"id":"x9","type":"TXT","name":"_dmarc.beta.com","content":DMARC_NEW,"ttl":1}),
        );
        let log = tempfile::tempdir().unwrap();
        let mut j = Journal::start(log.path(), "p", &job, &plan, None).unwrap();
        let rep = apply_plan(&client, &plan, &mut j, 4, None).await.unwrap();
        assert!(!rep.results[0].ok);
        assert!(
            rep.results[0]
                .message
                .contains("bu guncellemeyle ikinci v=DMARC1 kaydi olusurdu"),
            "{}",
            rep.results[0].message
        );
        assert_eq!(dmarcs(&recs), vec![DMARC_NEW.to_string()]);
        // Baska DMARC yokken ayni guncelleme uygulanir.
        recs.lock().unwrap().retain(|r| r["id"] != "x9");
        let log = tempfile::tempdir().unwrap();
        let mut j = Journal::start(log.path(), "p", &job, &plan, None).unwrap();
        let rep = apply_plan(&client, &plan, &mut j, 4, None).await.unwrap();
        assert!(rep.results[0].ok, "{}", rep.results[0].message);
        assert_eq!(dmarcs(&recs), vec!["v=DMARC1; p=quarantine".to_string()]);
    }
}
