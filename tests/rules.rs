//! Motor v2: kurallar (rules) — `engine::plan_zone` senaryo testleri (saf, ag erisimi yok).

use std::path::Path;

use cfdns::engine::{plan_zone, ItemKind, Plan, PlanItem, ZoneReport};
use cfdns::job::{IssueLoc, Job, MatchMode};
use cfdns::model::{normalize_content, DnsRecord, Zone};

const X: &str = "203.0.113.10";
const Y: &str = "198.51.100.20";

fn repo_job(name: &str) -> Job {
    Job::load(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("jobs")
            .join(name),
    )
    .unwrap()
}

fn job(src: &str) -> Job {
    let j: Job = toml::from_str(src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    j.validate().unwrap_or_else(|e| panic!("{e:#}\n{src}"));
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

fn ids(items: &[PlanItem]) -> Vec<Option<&str>> {
    items.iter().map(|i| i.record_id.as_deref()).collect()
}

fn after_content(it: &PlanItem) -> String {
    let a = it.after.as_ref().unwrap();
    normalize_content(&a.record_type, &a.content)
}

fn plan(j: &Job, z: &str, recs: &[DnsRecord]) -> (ZoneReport, Vec<PlanItem>) {
    plan_zone(j, &zone(z), recs)
}

// ---------------------------------------------------------------- geriye uyum

const LEGACY_V2: &str = r#"
name = "dmarc-standart"
description = "MX=mail.example.net olan domainlerde _dmarc TXT -> p=none relaxed (_dmarc'ta ne varsa guncellenir, birden fazlaysa teke indirilir)"
account = "ornek"

[zones]
include = ["*"]

[[rules]]
[[rules.conditions]]
type = "MX"
name = "@"
quantifier = "any"
content = { mode = "exact", value = "mail.example.net" }

[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "v=DMARC1; p=none; sp=none; adkim=r; aspf=r"
select = { mode = "any" }
on_missing = "create"
on_duplicates = "collapse"
"#;

#[test]
fn legacy_format_normalizes_to_same_plan() {
    let legacy = repo_job("dmarc-standart.toml");
    let v2 = job(LEGACY_V2);
    let saved: Job = toml::from_str(&legacy.to_toml().unwrap()).unwrap();
    let scenarios: Vec<(&str, Vec<DnsRecord>)> = vec![
        ("a.com", vec![rec("m", "MX", "a.com", "mail.example.net")]),
        (
            "b.com",
            vec![
                rec("m", "MX", "b.com", "mail.example.net."),
                rec("d", "TXT", "_dmarc.b.com", "\"v=DMARC1; p=reject\""),
            ],
        ),
        (
            "c.com",
            vec![
                rec("m", "MX", "c.com", "mail.example.net"),
                rec("d1", "TXT", "_dmarc.c.com", "v=DMARC1; p=reject"),
                rec("d2", "TXT", "_dmarc.c.com", "v=DMARC1; p=none"),
            ],
        ),
        ("d.com", vec![rec("m", "MX", "d.com", "mx.google.com")]),
    ];
    for (z, recs) in &scenarios {
        let a = plan(&legacy, z, recs);
        let b = plan(&v2, z, recs);
        let c = plan(&saved, z, recs);
        let ja = serde_json::to_string(&a).unwrap();
        assert_eq!(ja, serde_json::to_string(&b).unwrap(), "{z}");
        assert_eq!(ja, serde_json::to_string(&c).unwrap(), "{z}");
        // eski bicimde not/ayrinti metinleri kural etiketi tasimaz
        for it in &a.1 {
            assert!(!it.note.contains("Kural"), "{}", it.note);
            assert_eq!(it.rule_index, Some(0));
            assert_eq!(it.action_index, Some(0));
        }
        assert!(a.0.details.iter().all(|d| !d.starts_with("Kural")));
    }
    // c.com: iki DMARC (ikisi de hedeften farkli) -> "teke indir": ilki guncellenir, ikincisi
    // silinir (onceden on_duplicates=conflict ile Conflict idi)
    let (_, items) = plan(&legacy, "c.com", &scenarios[2].1);
    let k: Vec<_> = items
        .iter()
        .map(|i| (i.kind, i.record_id.as_deref()))
        .collect();
    assert_eq!(
        k,
        [
            (ItemKind::Update, Some("d1")),
            (ItemKind::Delete, Some("d2"))
        ]
    );
    // Create kaleminde render edilmis select saklanir ("fark etmez")
    let (_, items) = plan(&legacy, "a.com", &scenarios[0].1);
    let sel = items[0].select.as_ref().unwrap();
    assert_eq!((sel.mode, sel.value.as_str()), (MatchMode::Any, ""));
}

#[test]
fn old_plan_and_journal_json_still_parse() {
    // rule_index / select alanlari olmayan eski plan.json kalemi
    let old_plan = serde_json::json!({
        "job_name": "dmarc-standart", "profile": "p", "created_at": "2026-01-01T00:00:00Z",
        "zones": [{"zone": {"id": "z", "name": "a.com", "status": "active"},
                   "matched": true, "details": ["MX @ any exact \"x\": EVET [x]"], "error": null}],
        "items": [{
            "zone_id": "z", "zone_name": "a.com", "action_index": 0, "kind": "create",
            "record_id": null, "before": null,
            "after": {"type": "TXT", "name": "_dmarc.a.com", "content": "\"v=DMARC1\"", "ttl": 1},
            "note": "DMARC olusturulacak", "selected": true
        }]
    });
    let p: Plan = serde_json::from_value(old_plan).unwrap();
    let it = &p.items[0];
    assert_eq!(it.rule_index, None);
    assert!(it.select.is_none());
    // None -> kural 0 kabul edilir
    let j = repo_job("dmarc-standart.toml");
    assert!(j.action_at(it.rule_index, 0).is_some());
    assert!(j.action_at(Some(1), 0).is_none());
    // yeni kalem JSON'a yazilip geri okunur
    let back: PlanItem = serde_json::from_str(&serde_json::to_string(it).unwrap()).unwrap();
    assert_eq!(back.action_index, Some(0));

    // Eski journal satiri (degismeyen ChangeEntry bicimi) okunur
    let line = r#"{"ts":"2026-01-01T00:00:00Z","run_id":"r","profile":"p","job_name":"j","zone_id":"z","zone_name":"a.com","kind":"create","phase":"done","record_id":"n1","before":null,"requested":{"type":"TXT","name":"_dmarc.a.com","content":"\"v=DMARC1\"","ttl":1},"after":null,"message":"uygulandi"}"#;
    let e: cfdns::journal::ChangeEntry = serde_json::from_str(line).unwrap();
    assert_eq!(e.zone_name, "a.com");
}

// ---------------------------------------------------------------- kullanici ornekleri

fn a_zone(z: &str) -> Vec<DnsRecord> {
    vec![
        rec("a-apex", "A", z, X),
        rec("a-www", "A", &format!("www.{z}"), X),
        rec("a-api", "A", &format!("api.{z}"), "9.9.9.9"),
        rec("a-new", "A", &format!("new.{z}"), Y),
        rec("t1", "TXT", z, "\"v=spf1 -all\""),
    ]
}

#[test]
fn example1_any_domain_a_x_to_y() {
    let j = repo_job("ornek-a-kaydi-degistir.toml");
    for z in ["a.com", "b.com.tr"] {
        let (rep, items) = plan(&j, z, &a_zone(z));
        assert!(rep.matched);
        // sadece X olan A'lar guncellenir; 9.9.9.9 ve zaten Y olana dokunulmaz
        assert_eq!(kinds(&items), [ItemKind::Update, ItemKind::Update], "{z}");
        assert_eq!(ids(&items), [Some("a-apex"), Some("a-www")]);
        assert!(items.iter().all(|i| after_content(i) == Y));
        assert!(items
            .iter()
            .all(|i| i.note.starts_with("Kural 1 'A taşıma' — ")));
    }
    // Hic X yok: kural eslesmez, kalem yok
    let only_y = vec![rec("a", "A", "c.com", Y)];
    let (rep, items) = plan(&j, "c.com", &only_y);
    assert!(!rep.matched);
    assert!(items.is_empty());
    assert!(rep.details[0].contains("HAYIR"), "{:?}", rep.details);

    // select hem X hem Y'yi kapsarsa: Y olanlar NoChange (secilmez), X olanlar Update
    let j2 = job(&format!(
        r#"
name = "a"
account = "p"
[[rules]]
[[rules.actions]]
kind = "replace"
type = "A"
name = "*"
select = {{ mode = "regex", value = '^(203\.0\.113\.10|198\.51\.100\.20)$' }}
content = "{Y}"
"#
    ));
    let (_, items) = plan(&j2, "a.com", &a_zone("a.com"));
    assert_eq!(
        kinds(&items),
        [ItemKind::Update, ItemKind::Update, ItemKind::NoChange]
    );
    assert_eq!(ids(&items)[2], Some("a-new"));
    assert!(!items[2].selected);
}

#[test]
fn example2_cross_rule_only_in_x_domain() {
    let j = repo_job("ornek-capraz-kural.toml");
    let recs = |z: &str, a: &str| {
        vec![
            rec("a", "A", z, a),
            rec("spf", "TXT", z, "\"v=spf1 include:eski.net -all\""),
            rec("ver", "TXT", z, "\"google-site-verification=x\""),
            rec("dm", "TXT", &format!("_dmarc.{z}"), "\"v=DMARC1; p=none\""),
        ]
    };
    // x domaininde A @ = x -> SPF guncellenir, dogrulama TXT'sine dokunulmaz
    let (rep, items) = plan(&j, "ornek.com.tr", &recs("ornek.com.tr", X));
    assert!(rep.matched);
    assert_eq!(kinds(&items), [ItemKind::Update]);
    assert_eq!(items[0].record_id.as_deref(), Some("spf"));
    assert_eq!(
        after_content(&items[0]),
        "v=spf1 ip4:203.0.113.10 include:_spf.google.com -all"
    );
    assert_eq!(items[0].rule_index, Some(0));
    assert!(items[0].note.starts_with("Kural 1 'A'ya göre SPF' — "));
    // kural bazli ayrinti satirlari
    assert_eq!(rep.details.len(), 2, "{:?}", rep.details);
    assert!(
        rep.details[0].starts_with("Kural 1 'A'ya göre SPF': EVET — A @ any exact"),
        "{:?}",
        rep.details
    );
    assert!(rep.details[1].starts_with("Kural 2 'DMARC yoksa ekle': HAYIR"));

    // A @ x degil -> kural 1 eslesmez
    let (rep, items) = plan(&j, "ornek.com.tr", &recs("ornek.com.tr", "1.1.1.1"));
    assert!(!rep.matched);
    assert!(items.is_empty());

    // Baska domain: A @ = x olsa da kapsam disi
    let (rep, items) = plan(&j, "baska.com", &recs("baska.com", X));
    assert!(!rep.matched);
    assert!(items.is_empty());
    assert!(rep.details.iter().all(|d| d.contains("kapsam dışı")));
    assert!(!j.in_scope("baska.com", "active"));
    assert!(j.in_scope("ornek.com.tr", "active"));

    // DMARC yoksa ikinci kural da devreye girer (olumsuz kosul)
    let mut r = recs("ornek.com.tr", X);
    r.retain(|x| x.id != "dm");
    let (_, items) = plan(&j, "ornek.com.tr", &r);
    assert_eq!(kinds(&items), [ItemKind::Update, ItemKind::Create]);
    assert_eq!(items[1].rule_index, Some(1));
    assert_eq!(
        after_content(&items[1]),
        "v=DMARC1; p=none; rua=mailto:dmarc@ornek.com.tr"
    );
}

// ---------------------------------------------------------------- VE / VEYA / olumsuz

const OR_JOB: &str = r#"
name = "veya"
account = "p"
[[rules]]
match = "MATCH"
[[rules.conditions]]
type = "MX"
content = { mode = "contains", value = "google.com" }
[[rules.conditions]]
type = "TXT"
content = { mode = "prefix", value = "v=spf1" }
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_isaret"
content = "eslesti"
select = { mode = "exact", value = "eslesti" }
"#;

#[test]
fn and_or_join() {
    let only_mx = vec![rec("m", "MX", "a.com", "aspmx.l.google.com")];
    let both = vec![
        rec("m", "MX", "a.com", "aspmx.l.google.com"),
        rec("t", "TXT", "a.com", "v=spf1 -all"),
    ];
    let none: Vec<DnsRecord> = vec![rec("m", "MX", "a.com", "mx.baska.net")];

    let and = job(&OR_JOB.replace("MATCH", "all"));
    assert!(!plan(&and, "a.com", &only_mx).0.matched);
    assert!(plan(&and, "a.com", &both).0.matched);

    let or = job(&OR_JOB.replace("MATCH", "any"));
    let (rep, items) = plan(&or, "a.com", &only_mx);
    assert!(rep.matched);
    assert_eq!(kinds(&items), [ItemKind::Create]);
    assert!(plan(&or, "a.com", &both).0.matched);
    assert!(!plan(&or, "a.com", &none).0.matched);
}

#[test]
fn negative_condition_none() {
    let j = job(r#"
name = "spf-yoksa"
account = "p"
[[rules]]
[[rules.conditions]]
type = "TXT"
name = "@"
quantifier = "none"
content = { mode = "prefix", value = "v=spf1" }
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "@"
content = "v=spf1 -all"
select = { mode = "prefix", value = "v=spf1" }
"#);
    // SPF yok (baska TXT var) -> olustur
    let (rep, items) = plan(&j, "a.com", &[rec("v", "TXT", "a.com", "dogrulama=1")]);
    assert!(rep.matched);
    assert_eq!(kinds(&items), [ItemKind::Create]);
    // SPF var -> eslesmez
    let (rep, items) = plan(&j, "a.com", &[rec("s", "TXT", "a.com", "v=spf1 ~all")]);
    assert!(!rep.matched);
    assert!(items.is_empty());
    // alt alandaki SPF apex kosulunu etkilemez
    assert!(
        plan(&j, "a.com", &[rec("s", "TXT", "x.a.com", "v=spf1 ~all")])
            .0
            .matched
    );
}

// ---------------------------------------------------------------- isim desenleri

#[test]
fn star_and_glob_names() {
    let recs = vec![
        rec("r1", "A", "a.com", X),
        rec("r2", "A", "srv-1.a.com", X),
        rec("r3", "A", "srv-2.a.com", X),
        rec("r4", "A", "web.a.com", X),
        rec("r5", "A", "x.mail.a.com", X),
        rec("r6", "A", "mail.a.com", X),
    ];
    let del = |name: &str| {
        job(&format!(
            "name = \"g\"\naccount = \"p\"\n[[rules]]\n[[rules.actions]]\nkind = \"delete\"\n\
             type = \"A\"\nname = \"{name}\"\nselect = {{ mode = \"exact\", value = \"{X}\" }}\n"
        ))
    };
    let hit = |name: &str| -> Vec<String> {
        plan(&del(name), "a.com", &recs)
            .1
            .iter()
            .filter(|i| i.kind == ItemKind::Delete)
            .map(|i| i.record_id.clone().unwrap())
            .collect()
    };
    assert_eq!(hit("*"), ["r1", "r2", "r3", "r4", "r5", "r6"]);
    assert_eq!(hit("@"), ["r1"]);
    assert_eq!(hit("srv-*"), ["r2", "r3"]);
    assert_eq!(hit("*.mail"), ["r5"]);
    assert_eq!(hit("web"), ["r4"]);
    assert_eq!(hit("mail.a.com."), ["r6"]);
    assert!(hit("yok-*").is_empty());
    // eslesme yoksa Skip notunda desen gorunur
    let (_, items) = plan(&del("yok-*"), "a.com", &recs);
    assert_eq!(kinds(&items), [ItemKind::Skip]);
    assert!(items[0].note.contains("yok-*"), "{}", items[0].note);

    // Kosulda glob: srv-* A kayitlarinin HEPSI X mi?
    let c = job(&format!(
        r#"
name = "c"
account = "p"
[[rules]]
[[rules.conditions]]
type = "A"
name = "srv-*"
quantifier = "all"
content = {{ mode = "exact", value = "{X}" }}
"#
    ));
    let (rep, _) = plan(&c, "a.com", &recs);
    assert!(rep.matched);
    assert!(rep.details[0].contains("srv-1="), "{:?}", rep.details);
    let mut r2 = recs.clone();
    r2.push(rec("r7", "A", "srv-3.a.com", "1.1.1.1"));
    assert!(!plan(&c, "a.com", &r2).0.matched);
}

// ---------------------------------------------------------------- for_each

const FOR_EACH: &str = r#"
name = "fe"
account = "p"
[[rules]]
name = "isaretle"
[[rules.conditions]]
type = "A"
name = "*"
content = { mode = "exact", value = "203.0.113.10" }
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "{match.sub}"
content = "CONTENT"
select = { mode = "prefix", value = "ip=" }
for_each = 1
"#;

#[test]
fn for_each_upserts_per_match() {
    let j = job(&FOR_EACH.replace(
        "CONTENT",
        "ip={match.content} n={match.name} t={match.type}",
    ));
    let recs = vec![
        rec("r1", "A", "a.com", X),
        rec("r2", "A", "www.a.com", X),
        rec("r3", "A", "api.a.com", X),
        rec("r4", "A", "db.a.com", "10.0.0.1"),
        // api'de zaten dogru isaret var -> NoChange
        rec(
            "t3",
            "TXT",
            "api.a.com",
            "\"ip=203.0.113.10 n=api.a.com t=A\"",
        ),
        // www'de eski isaret -> Update
        rec("t2", "TXT", "www.a.com", "\"ip=1.1.1.1\""),
    ];
    let (rep, items) = plan(&j, "a.com", &recs);
    assert!(rep.matched);
    assert_eq!(
        kinds(&items),
        [ItemKind::Create, ItemKind::Update, ItemKind::NoChange]
    );
    let a = items[0].after.as_ref().unwrap();
    assert_eq!(a.name, "a.com");
    assert_eq!(after_content(&items[0]), "ip=203.0.113.10 n=a.com t=A");
    assert_eq!(items[1].record_id.as_deref(), Some("t2"));
    assert_eq!(after_content(&items[1]), "ip=203.0.113.10 n=www.a.com t=A");
    assert_eq!(items[2].record_id.as_deref(), Some("t3"));
    // db (10.0.0.1) icin kalem yok
    assert!(items.iter().all(|i| !i.note.contains("db.a.com")));
    assert!(items
        .iter()
        .all(|i| i.rule_index == Some(0) && i.action_index == Some(0)));
}

#[test]
fn for_each_three_matches_three_creates_and_dedupe() {
    let j = job(&FOR_EACH.replace("CONTENT", "ip=eski"));
    let recs = vec![
        rec("r1", "A", "a.com", X),
        rec("r2", "A", "www.a.com", X),
        rec("r3", "A", "api.a.com", X),
        // ayni isimde ikinci eslesme (round-robin): ayni hedefe render -> tekillesir
        rec("r4", "A", "api.a.com", X),
    ];
    let (_, items) = plan(&j, "a.com", &recs);
    assert_eq!(kinds(&items), [ItemKind::Create; 3]);
    let names: Vec<&str> = items
        .iter()
        .map(|i| i.after.as_ref().unwrap().name.as_str())
        .collect();
    assert_eq!(names, ["a.com", "www.a.com", "api.a.com"]);

    // Ornekler ayni kaydi farkli icerikle hedeflerse: ikincisi Conflict
    let j2 = job(&FOR_EACH.replace("CONTENT", "ip={match.content}"));
    let recs = vec![
        rec("r1", "A", "www.a.com", X),
        rec("r2", "A", "www.a.com", X), // ayni icerik: tekillesir
        rec("t", "TXT", "www.a.com", "ip=0.0.0.0"),
    ];
    let (_, items) = plan(&j2, "a.com", &recs);
    assert_eq!(kinds(&items), [ItemKind::Update]);

    let j3 = job(&FOR_EACH.replace("CONTENT", "ip={match.content}").replace(
        r#"content = { mode = "exact", value = "203.0.113.10" }"#,
        r#"content = { mode = "any" }"#,
    ));
    let recs = vec![
        rec("r1", "A", "www.a.com", X),
        rec("r2", "A", "www.a.com", Y),
        rec("t", "TXT", "www.a.com", "ip=0.0.0.0"),
    ];
    let (_, items) = plan(&j3, "a.com", &recs);
    assert_eq!(kinds(&items), [ItemKind::Update, ItemKind::Conflict]);
    assert!(
        items[1].note.contains("ayni eylemin baska bir eslesmesi"),
        "{}",
        items[1].note
    );
}

#[test]
fn for_each_without_matches_is_skip_and_replace_by_match() {
    // VEYA'da kosul 2 saglanir ama for_each=1'in eslesmesi yok -> Skip
    let j = job(r#"
name = "fe2"
account = "p"
[[rules]]
match = "any"
[[rules.conditions]]
type = "A"
name = "*"
content = { mode = "exact", value = "203.0.113.10" }
[[rules.conditions]]
type = "MX"
[[rules.actions]]
kind = "delete"
type = "TXT"
name = "{match.sub}"
select = { mode = "exact", value = "isaret={match.content}" }
for_each = 1
"#);
    let (rep, items) = plan(&j, "a.com", &[rec("m", "MX", "a.com", "mx.a.com")]);
    assert!(rep.matched);
    assert_eq!(kinds(&items), [ItemKind::Skip]);
    assert!(
        items[0].note.contains("for_each: kosul 1"),
        "{}",
        items[0].note
    );

    // eslesme var: ayni isimdeki isaret TXT'si silinir, digerleri kalir
    let recs = vec![
        rec("a1", "A", "www.a.com", X),
        rec("t1", "TXT", "www.a.com", "isaret=203.0.113.10"),
        rec("t2", "TXT", "www.a.com", "baska"),
        rec("t3", "TXT", "a.com", "isaret=203.0.113.10"),
    ];
    let (_, items) = plan(&j, "a.com", &recs);
    assert_eq!(kinds(&items), [ItemKind::Delete]);
    assert_eq!(items[0].record_id.as_deref(), Some("t1"));
    // render edilmis select kalemde
    assert_eq!(
        items[0].select.as_ref().unwrap().value,
        "isaret=203.0.113.10"
    );

    // joker kayit eslesmesi: {match.sub} = "*" desen olarak degil literal yorumlanir
    let recs = vec![
        rec("a1", "A", "*.a.com", X),
        rec("t1", "TXT", "*.a.com", "isaret=203.0.113.10"),
        rec("t2", "TXT", "www.a.com", "isaret=203.0.113.10"),
    ];
    let (_, items) = plan(&j, "a.com", &recs);
    assert_eq!(ids(&items), [Some("t1")]);
}

// ---------------------------------------------------------------- {old} / {1}

#[test]
fn replace_with_old_and_capture_groups() {
    let j = job(r#"
name = "spf"
account = "p"
[[rules]]
[[rules.actions]]
kind = "replace"
type = "TXT"
name = "@"
select = { mode = "regex", value = '^(v=spf1 .*) ~all$' }
content = "{1} -all"
[[rules.actions]]
kind = "replace"
type = "CNAME"
name = "*"
select = { mode = "contains", value = "eski-cdn.net" }
content = "yeni-cdn.net"
[[rules.actions]]
kind = "replace"
type = "TXT"
name = "_not"
select = { mode = "prefix", value = "v=" }
content = "{old}; ek=1"
"#);
    let recs = vec![
        rec(
            "s1",
            "TXT",
            "a.com",
            "\"v=spf1 include:_spf.google.com ~all\"",
        ),
        rec("s2", "TXT", "a.com", "\"v=spf1 -all\""),
        rec("c1", "CNAME", "www.a.com", "a.eski-cdn.net."),
        rec("n1", "TXT", "_not.a.com", "\"v=1\""),
    ];
    let (_, items) = plan(&j, "a.com", &recs);
    assert_eq!(kinds(&items), [ItemKind::Update; 3]);
    assert_eq!(items[0].record_id.as_deref(), Some("s1"));
    assert_eq!(
        after_content(&items[0]),
        "v=spf1 include:_spf.google.com -all"
    );
    assert_eq!(
        items[0].after.as_ref().unwrap().content,
        "\"v=spf1 include:_spf.google.com -all\"",
        "TXT tirnakli yazilir"
    );
    assert_eq!(after_content(&items[1]), "yeni-cdn.net");
    assert_eq!(after_content(&items[2]), "v=1; ek=1");
}

// ---------------------------------------------------------------- kurallar arasi

#[test]
fn two_rules_same_record_second_conflicts() {
    let j = job(r#"
name = "cift"
account = "p"
[[rules]]
name = "tasi"
[[rules.actions]]
kind = "replace"
type = "A"
name = "*"
select = { mode = "exact", value = "203.0.113.10" }
content = "198.51.100.20"
[[rules]]
name = "sil"
[[rules.actions]]
kind = "delete"
type = "A"
name = "www"
select = { mode = "exact", value = "203.0.113.10" }
"#);
    let recs = vec![rec("a1", "A", "a.com", X), rec("a2", "A", "www.a.com", X)];
    let (rep, items) = plan(&j, "a.com", &recs);
    assert_eq!(
        kinds(&items),
        [ItemKind::Update, ItemKind::Update, ItemKind::Conflict]
    );
    let c = &items[2];
    assert_eq!(c.record_id.as_deref(), Some("a2"));
    assert_eq!((c.rule_index, c.action_index), (Some(1), Some(0)));
    assert!(!c.selected);
    assert!(c.note.starts_with("Kural 2 'sil' — "), "{}", c.note);
    assert!(
        c.note
            .contains("kayit Kural 1 eylem #1 tarafindan zaten hedeflendi"),
        "{}",
        c.note
    );
    assert_eq!(rep.details.len(), 2);
}

#[test]
fn rules_see_same_initial_state() {
    let j = job(&format!(
        r#"
name = "ilk-durum"
account = "p"
[[rules]]
[[rules.actions]]
kind = "replace"
type = "A"
name = "@"
select = {{ mode = "exact", value = "{X}" }}
content = "{Y}"
[[rules]]
[[rules.conditions]]
type = "A"
content = {{ mode = "exact", value = "{X}" }}
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_tasindi"
content = "evet"
select = {{ mode = "exact", value = "evet" }}
"#
    ));
    let (rep, items) = plan(&j, "a.com", &[rec("a", "A", "a.com", X)]);
    assert!(rep.matched);
    assert_eq!(kinds(&items), [ItemKind::Update, ItemKind::Create]);
    assert_eq!(items[1].rule_index, Some(1));
}

#[test]
fn disabled_rule_and_rule_scope_and_report_only_rule() {
    let j = job(&format!(
        r#"
name = "kapsam"
account = "p"
[zones]
include = ["*.com"]

[[rules]]
name = "kapali"
enabled = false
[[rules.actions]]
kind = "delete"
type = "A"
name = "*"
select = {{ mode = "exact", value = "{X}" }}

[[rules]]
name = "sadece tr"
zones = {{ include = ["*.com.tr"] }}
[[rules.actions]]
kind = "replace"
type = "A"
name = "*"
select = {{ mode = "exact", value = "{X}" }}
content = "{Y}"

[[rules]]
name = "rapor"
[[rules.conditions]]
type = "A"
name = "*"
content = {{ mode = "exact", value = "{X}" }}
"#
    ));
    // .com: kural 1 kapali, kural 2 kapsam disi, kural 3 (eylemsiz) eslesir
    let (rep, items) = plan(&j, "a.com", &[rec("a", "A", "a.com", X)]);
    assert!(rep.matched);
    assert!(items.is_empty(), "{items:?}");
    assert_eq!(rep.details.len(), 3, "{:?}", rep.details);
    assert_eq!(rep.details[0], "Kural 1 'kapali': KAPALI (atlandı)");
    assert_eq!(rep.details[1], "Kural 2 'sadece tr': kapsam dışı (atlandı)");
    assert!(rep.details[2].starts_with("Kural 3 'rapor': EVET — A * any exact"));

    // .com.tr: kural 2'nin kendi kapsami, job.zones'a ragmen gecerli; kural 3 job.zones disi
    let (rep, items) = plan(&j, "a.com.tr", &[rec("a", "A", "a.com.tr", X)]);
    assert!(rep.matched);
    assert_eq!(kinds(&items), [ItemKind::Update]);
    assert_eq!(items[0].rule_index, Some(1));
    assert!(rep.details[2].contains("kapsam dışı"));

    // build_plan zone suzmesi: kapsamlarin birlesimi (kapali kural haric)
    assert!(j.in_scope("a.com", "active"));
    assert!(j.in_scope("a.com.tr", "active"));
    assert!(!j.in_scope("a.net", "active"));
    // eslesmeyen eylemsiz kural: matched false
    let (rep, _) = plan(&j, "b.com", &[rec("a", "A", "b.com", Y)]);
    assert!(!rep.matched);
}

#[test]
fn empty_job_matches_everything_without_items() {
    let j = job("name = \"bos\"\naccount = \"p\"\n");
    assert!(j.rules.is_empty());
    let (rep, items) = plan(&j, "a.com", &[]);
    assert!(rep.matched && items.is_empty() && rep.details.is_empty());
}

#[test]
fn zone_placeholder_in_select_is_rendered_per_zone() {
    let j = job(r#"
name = "site"
account = "p"
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "@"
content = "site={zone} ok"
select = { mode = "prefix", value = "site={zone}" }
"#);
    let recs = vec![
        rec("t1", "TXT", "a.com", "site=a.com eski"),
        rec("t2", "TXT", "a.com", "site=b.com eski"),
    ];
    let (_, items) = plan(&j, "a.com", &recs);
    assert_eq!(kinds(&items), [ItemKind::Update]);
    assert_eq!(items[0].record_id.as_deref(), Some("t1"));
    assert_eq!(items[0].select.as_ref().unwrap().value, "site=a.com");
}

#[test]
fn validate_messages_are_rule_based() {
    let src = r#"
name = "x"
account = "p"
[[rules]]
[[rules]]
name = "ikinci"
[[rules.conditions]]
type = "AXX"
[[rules.actions]]
kind = "upsert"
type = "A"
name = "@"
content = "{match.content}"
"#;
    let j: Job = toml::from_str(src).unwrap();
    let e = j.validate().unwrap_err().to_string();
    assert!(
        e.contains("Kural 2, Koşul 1: bilinmeyen kayıt tipi `AXX`"),
        "{e}"
    );
    assert!(
        e.contains("Kural 2, Eylem 1: `{match.content}` yer tutucusu yalnızca `for_each` ile"),
        "{e}"
    );
    let is = j.issues();
    assert_eq!(is.len(), 2);
    assert_eq!(is[0].loc, IssueLoc::Condition { rule: 2, cond: 1 });
    assert_eq!(is[1].loc, IssueLoc::Action { rule: 2, action: 1 });
}

#[test]
fn describe_tr_for_repo_examples() {
    let j = repo_job("ornek-capraz-kural.toml");
    assert_eq!(
        j.rules[0].describe_tr(),
        "EĞER A kaydı (@) = 203.0.113.10 İSE → TXT @ kaydını \"v=spf1 ip4:203.0.113.10 include:_spf.go …\" yap (yalnızca \"v=spf1\" ile başlayan kayıtlar)"
    );
    assert_eq!(
        j.rules[1].describe_tr(),
        "EĞER \"v=DMARC1\" ile başlayan TXT kaydı (_dmarc) YOK İSE → TXT _dmarc kaydını \"v=DMARC1; p=none; rua=mailto:dmarc@{zon …\" yap (yalnızca \"v=DMARC1\" ile başlayan kayıtlar)"
    );
    let fe = repo_job("ornek-her-eslesme.toml");
    assert!(fe.rules[0]
        .describe_tr()
        .ends_with("— koşul 1 eşleşmelerinin her biri için"));
}
