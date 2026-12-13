//! Motor v2 guvenlik/dogruluk bulgularinin regresyon testleri (final duzeltme turu).
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cfdns::cf::CfClient;
use cfdns::config::Auth;
use cfdns::engine::{apply_plan, build_plan, plan_zone, ItemKind, PlanItem};
use cfdns::job::Job;
use cfdns::journal::Journal;
use cfdns::model::{normalize_content, DnsRecord, Zone};
use serde_json::{json, Value};
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

fn parse(src: &str) -> Job {
    toml::from_str(src).unwrap_or_else(|e| panic!("{e}\n{src}"))
}
fn job(src: &str) -> Job {
    let j = parse(src);
    j.validate().unwrap_or_else(|e| panic!("{e:#}\n{src}"));
    j
}
fn invalid(src: &str) -> String {
    let j = parse(src);
    format!("{:#}", j.validate().expect_err("gecersiz olmali"))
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
        priority: None,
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
fn ids(items: &[PlanItem], k: ItemKind) -> Vec<String> {
    items
        .iter()
        .filter(|i| i.kind == k)
        .map(|i| i.record_id.clone().unwrap_or_default())
        .collect()
}

// --- Eski bicim: "*" v1'deki gibi yalniz joker kayit --------------------------------

#[test]
fn legacy_star_name_is_literal_wildcard_record() {
    let j = job(r#"
name = "eski-joker-sil"
account = "p"
[[actions]]
kind = "delete"
type = "A"
name = "*"
select = { mode = "exact", value = "1.2.3.4" }
"#);
    let recs = vec![
        rec("wild", "A", "*.ornek.com", "1.2.3.4"),
        rec("apex", "A", "ornek.com", "1.2.3.4"),
        rec("www", "A", "www.ornek.com", "1.2.3.4"),
    ];
    let (_, items) = plan_zone(&j, &zone("ornek.com"), &recs);
    assert_eq!(
        ids(&items, ItemKind::Delete),
        vec!["wild"],
        "{}",
        dump(&items)
    );
}

#[test]
fn legacy_glob_condition_stays_literal() {
    let j = job(r#"
name = "eski-kosul"
account = "p"
[[conditions]]
type = "A"
name = "*.mail"
[[actions]]
kind = "upsert"
type = "TXT"
name = "@"
content = "x=1"
select = { mode = "prefix", value = "x=" }
"#);
    let (rep, _) = plan_zone(
        &j,
        &zone("ornek.com"),
        &[rec("a", "A", "a.mail.ornek.com", "1.1.1.1")],
    );
    assert!(!rep.matched, "{:?}", rep.details);
    let (rep, _) = plan_zone(
        &j,
        &zone("ornek.com"),
        &[rec("w", "A", "*.mail.ornek.com", "1.1.1.1")],
    );
    assert!(rep.matched, "{:?}", rep.details);
}

#[test]
fn legacy_upsert_star_creates_wildcard_record() {
    let j = job(r#"
name = "eski-joker-upsert"
account = "p"
[[actions]]
kind = "upsert"
type = "A"
name = "*"
content = "1.2.3.4"
"#);
    let (_, items) = plan_zone(&j, &zone("ornek.com"), &[]);
    assert_eq!(items[0].kind, ItemKind::Create, "{}", dump(&items));
    assert_eq!(items[0].after.as_ref().unwrap().name, "*.ornek.com");
    // kaydedip yeniden yukleyince ayni anlam (rules bicimi, "[*]")
    let again: Job = toml::from_str(&j.to_toml().unwrap()).unwrap();
    again.validate().unwrap();
    let (_, items2) = plan_zone(&again, &zone("ornek.com"), &[]);
    assert_eq!(items2[0].after.as_ref().unwrap().name, "*.ornek.com");
}

// --- {zone} kosul adinda, {a,b}, regex niceleyicisi, yanlis yer tutucu ---------------

#[test]
fn zone_placeholder_in_condition_name_is_rendered() {
    let j = job(r#"
name = "zone-ad"
account = "p"
[[rules]]
[[rules.conditions]]
type = "A"
name = "mail.{zone}"
quantifier = "none"
[[rules.actions]]
kind = "delete"
type = "MX"
name = "@"
select = { mode = "exact", value = "mail.{zone}" }
"#);
    let recs = vec![
        rec("a", "A", "mail.ornek.com", "1.1.1.1"),
        rec("mx", "MX", "ornek.com", "mail.ornek.com"),
    ];
    let (rep, items) = plan_zone(&j, &zone("ornek.com"), &recs);
    assert!(!rep.matched, "{:?}", rep.details);
    assert!(ids(&items, ItemKind::Delete).is_empty());
    // any: kayit varsa tetiklenir
    let j2 = job(r#"
name = "zone-ad2"
account = "p"
[[rules]]
[[rules.conditions]]
type = "A"
name = "{zone}."
"#);
    let (rep, _) = plan_zone(
        &j2,
        &zone("ornek.com"),
        &[rec("x", "A", "ornek.com", "1.1.1.1")],
    );
    assert!(rep.matched, "{:?}", rep.details);
}

#[test]
fn brace_alternation_and_typo_placeholders_rejected() {
    let e = invalid(
        r#"
name = "alt"
account = "p"
[[rules]]
[[rules.conditions]]
type = "A"
name = "{www,api}"
quantifier = "none"
"#,
    );
    assert!(e.contains("seçenek sözdizimi"), "{e}");
    let e = invalid(
        r#"
name = "alt2"
account = "p"
[[rules]]
[[rules.actions]]
kind = "delete"
type = "A"
name = "{www,api}*"
select = { mode = "exact", value = "1.2.3.4" }
"#,
    );
    assert!(e.contains("seçenek sözdizimi"), "{e}");
    let e = invalid(
        r#"
name = "typo"
account = "p"
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "v=DMARC1; p=none; rua=mailto:dmarc@{Zone}"
select = { mode = "prefix", value = "v=DMARC1" }
"#,
    );
    assert!(e.contains("bilinmeyen yer tutucu `{Zone}`"), "{e}");
    assert!(e.contains("küçük harfle"), "{e}");
}

#[test]
fn regex_quantifiers_are_not_placeholders() {
    job(r#"
name = "rx"
account = "p"
[[rules]]
[[rules.conditions]]
type = "A"
name = "*"
content = { mode = "regex", value = '^10\.\d{1}\.' }
[[rules.actions]]
kind = "replace"
type = "A"
name = "*"
select = { mode = "regex", value = '^10\.0\.0\.(\d{2})$' }
content = "10.1.0.{1}"
"#);
}

// --- Kurallar arasi / for_each Create cakismasi -------------------------------------

#[test]
fn two_rules_create_same_place_conflict() {
    let j = job(r#"
name = "spf"
account = "p"
[[rules]]
name = "SPF ekle"
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "@"
content = "v=spf1 ip4:1.1.1.1 -all"
select = { mode = "prefix", value = "v=spf1" }
[[rules]]
name = "SPF yoksa varsayılan"
[[rules.conditions]]
type = "TXT"
name = "@"
quantifier = "none"
content = { mode = "prefix", value = "v=spf1" }
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "@"
content = "v=spf1 ip4:2.2.2.2 -all"
select = { mode = "prefix", value = "v=spf1" }
"#);
    let (_, items) = plan_zone(&j, &zone("ornek.com"), &[]);
    let kinds: Vec<_> = items.iter().map(|i| i.kind).collect();
    assert_eq!(
        kinds,
        vec![ItemKind::Create, ItemKind::Conflict],
        "{}",
        dump(&items)
    );
    assert!(items[1].note.contains("Kural 1"), "{}", items[1].note);
}

#[test]
fn for_each_two_creates_same_place_conflict() {
    let j = job(r#"
name = "fe"
account = "p"
[[rules]]
[[rules.conditions]]
type = "A"
name = "www"
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "{match.sub}"
content = "ip={match.content}"
select = { mode = "prefix", value = "ip=" }
for_each = 1
"#);
    let recs = vec![
        rec("a1", "A", "www.ornek.com", "10.0.0.1"),
        rec("a2", "A", "www.ornek.com", "10.0.0.2"),
    ];
    let (_, items) = plan_zone(&j, &zone("ornek.com"), &recs);
    let kinds: Vec<_> = items.iter().map(|i| i.kind).collect();
    assert_eq!(
        kinds,
        vec![ItemKind::Create, ItemKind::Conflict],
        "{}",
        dump(&items)
    );
}

// --- {match.sub} apex bilesik isimde, mutlak isim zone disinda ------------------------

#[test]
fn match_sub_apex_in_compound_name() {
    let j = job(r#"
name = "meta"
account = "p"
[[rules]]
[[rules.conditions]]
type = "A"
name = "*"
content = { mode = "exact", value = "1.2.3.4" }
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_meta.{match.sub}"
content = "meta=1"
select = { mode = "prefix", value = "meta=" }
for_each = 1
"#);
    let recs = vec![
        rec("apex", "A", "ornek.com", "1.2.3.4"),
        rec("www", "A", "www.ornek.com", "1.2.3.4"),
    ];
    let (_, items) = plan_zone(&j, &zone("ornek.com"), &recs);
    let names: Vec<_> = items
        .iter()
        .filter_map(|i| i.after.as_ref().map(|a| a.name.clone()))
        .collect();
    assert_eq!(
        names,
        vec!["_meta.ornek.com", "_meta.www.ornek.com"],
        "{}",
        dump(&items)
    );
}

#[test]
fn upsert_absolute_name_outside_zone_is_conflict() {
    let j = job(r#"
name = "dis"
account = "p"
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "A"
name = "www.baska.com."
content = "1.2.3.4"
"#);
    let (_, items) = plan_zone(&j, &zone("ornek.com"), &[]);
    assert_eq!(items[0].kind, ItemKind::Conflict, "{}", dump(&items));
    assert!(items[0].note.contains("disinda"), "{}", items[0].note);
}

// --- for_each: saglanmayan kosul, isimsiz delete -------------------------------------

#[test]
fn for_each_on_false_condition_under_any_join_skips() {
    let j = job(r#"
name = "veya"
account = "p"
[[rules]]
match = "any"
[[rules.conditions]]
type = "A"
name = "*"
quantifier = "all"
content = { mode = "exact", value = "1.2.3.4" }
[[rules.conditions]]
type = "MX"
name = "@"
[[rules.actions]]
kind = "delete"
type = "A"
name = "{match.sub}"
select = { mode = "exact", value = "1.2.3.4" }
for_each = 1
"#);
    let recs = vec![
        rec("www", "A", "www.ornek.com", "1.2.3.4"),
        rec("api", "A", "api.ornek.com", "5.6.7.8"),
        rec("mx", "MX", "ornek.com", "mx.ornek.com"),
    ];
    let (rep, items) = plan_zone(&j, &zone("ornek.com"), &recs);
    assert!(rep.matched);
    assert!(ids(&items, ItemKind::Delete).is_empty(), "{}", dump(&items));
    assert_eq!(items[0].kind, ItemKind::Skip);
    assert!(items[0].note.contains("saglanmadi"), "{}", items[0].note);
}

#[test]
fn for_each_delete_without_name_limited_to_matched_record() {
    let j = job(r#"
name = "eski-sil"
account = "p"
[[rules]]
[[rules.conditions]]
type = "A"
name = "eski-*"
[[rules.actions]]
kind = "delete"
type = "A"
select = { mode = "exact", value = "{match.content}" }
for_each = 1
"#);
    let recs = vec![
        rec("old", "A", "eski-web.ornek.com", "1.2.3.4"),
        rec("www", "A", "www.ornek.com", "1.2.3.4"),
        rec("apex", "A", "ornek.com", "1.2.3.4"),
    ];
    let (_, items) = plan_zone(&j, &zone("ornek.com"), &recs);
    assert_eq!(
        ids(&items, ItemKind::Delete),
        vec!["old"],
        "{}",
        dump(&items)
    );
}

// --- {old} TXT bastaki tirnak ------------------------------------------------------

#[test]
fn old_placeholder_txt_leading_quote_kept_whole() {
    let j = job(r#"
name = "old-ek"
account = "p"
[[rules]]
[[rules.actions]]
kind = "replace"
type = "TXT"
name = "@"
select = { mode = "contains", value = "token" }
content = "{old} ek=1"
"#);
    let recs = vec![rec("t", "TXT", "ornek.com", r#""\"a\" token=xyz""#)];
    let (_, items) = plan_zone(&j, &zone("ornek.com"), &recs);
    let written = &items[0].after.as_ref().unwrap().content;
    assert_eq!(normalize_content("TXT", written), r#""a" token=xyz ek=1"#);
    assert!(
        items[0].note.ends_with(r#"-> "a" token=xyz ek=1"#),
        "{}",
        items[0].note
    );
}

// --- Yapisal kural sonucu (canli deneme bunu kullanir) ---------------------------------

#[test]
fn rule_reports_structured_outcome() {
    let j = job(r#"
name = "dmarc"
account = "p"
[[rules]]
name = "DMARC"
[[rules.conditions]]
type = "MX"
name = "@"
content = { mode = "exact", value = "mail.example.net" }
[[rules.conditions]]
type = "TXT"
name = "_dmarc"
quantifier = "none"
content = { mode = "prefix", value = "v=DMARC1" }
"#);
    // MX yok, DMARC yok: K1 HAYIR, K2 EVET -> kural HAYIR (detay satirinda ": EVET" gecse de)
    let (rep, _) = plan_zone(
        &j,
        &zone("beta.com"),
        &[rec("m", "MX", "beta.com", "mx.baska.net")],
    );
    assert!(!rep.matched);
    assert_eq!(rep.rules.len(), 1);
    assert_eq!(rep.rules[0].matched, Some(false));
    assert!(!rep.rules[0].conditions[0].ok);
    assert!(rep.rules[0].conditions[1].ok);
    assert_eq!(rep.rules[0].conditions[1].found, "kayıt yok");
    assert!(rep.details[0].contains(": EVET"), "{:?}", rep.details);
}

// --- Rollback: ayni run'da silinip ayni icerikle yeniden olusturulan kayit --------------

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
            return ok(
                json!([{"id":"z1","name":"ornek.com","status":"active","account":{"id":"acc","name":"x"}}]),
            );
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
            let all = self.recs.lock().unwrap().clone();
            let f: Vec<Value> = all
                .into_iter()
                .filter(|r| t.as_ref().is_none_or(|t| r["type"] == *t))
                .filter(|r| n.as_ref().is_none_or(|n| r["name"] == *n))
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
                    "errors": [{"code": 81044, "message": "Record does not exist."}], "messages": [], "result": null})),
            };
        }
        ResponseTemplate::new(404)
    }
}

#[tokio::test]
async fn rollback_delete_then_recreate_same_content_restores_record() {
    let srv = MockServer::start().await;
    let recs = Arc::new(Mutex::new(vec![
        json!({"id":"r1","type":"A","name":"www.ornek.com","content":"1.2.3.4","ttl":1,"proxied":false}),
    ]));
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
    let job: Job = job(r#"
name = "sil-yeniden"
account = "p"
[[rules]]
name = "eski www sil"
[[rules.actions]]
kind = "delete"
type = "A"
name = "www"
select = { mode = "exact", value = "1.2.3.4" }
[[rules]]
name = "www A olustur (proxied)"
[[rules.actions]]
kind = "upsert"
type = "A"
name = "www"
content = "1.2.3.4"
select = { mode = "exact", value = "9.9.9.9" }
proxied = true
"#);
    let plan = build_plan(&client, &job, "p", 2, None).await.unwrap();
    let log = tempfile::tempdir().unwrap();
    let mut j = Journal::start(log.path(), "p", &job, &plan, None).unwrap();
    let rep = apply_plan(&client, &plan, &mut j, 4, None).await.unwrap();
    assert!(rep.results.iter().all(|r| r.ok));
    let run_id = rep.run_id.clone();

    // İlerleme: kayıt sayısı + her kayıt okununca bir olay (ekran donmuş görünmez).
    let (ptx, mut prx) = tokio::sync::mpsc::unbounded_channel();
    let rb = cfdns::engine::build_rollback_plan_with(&client, log.path(), &run_id, "p", Some(&ptx))
        .await
        .unwrap();
    let mut evs = vec![];
    while let Ok(e) = prx.try_recv() {
        evs.push(e);
    }
    assert!(matches!(
        evs.first(),
        Some(cfdns::engine::Progress::ZonesListed { total: 2 })
    ));
    assert_eq!(
        evs.iter()
            .filter(|e| matches!(e, cfdns::engine::Progress::ZoneScanned { .. }))
            .count(),
        2
    );
    let kinds: Vec<_> = rb.items.iter().map(|i| i.kind).collect();
    assert_eq!(
        kinds,
        vec![ItemKind::Delete, ItemKind::Create],
        "{}",
        dump(&rb.items)
    );
    let mut j2 = Journal::start(log.path(), "p", &job, &rb, Some(&run_id)).unwrap();
    let rep2 = apply_plan(&client, &rb, &mut j2, 4, None).await.unwrap();
    assert!(rep2.results.iter().all(|r| r.ok));
    let after: Vec<Value> = recs.lock().unwrap().clone();
    let a: Vec<_> = after.iter().filter(|r| r["type"] == "A").collect();
    assert_eq!(a.len(), 1, "{after:?}");
    assert_eq!(a[0]["content"], "1.2.3.4");
    assert_eq!(a[0]["proxied"], false);
}
