//! Uctan uca senaryo: sahte Cloudflare (wiremock) + gercek CfClient/engine/journal.
//! dmarc-standart job'u -> build_plan -> apply_plan -> journal dosyalari -> rollback.
//! Is `_dmarc`'ta "hangisi = fark etmez" + "teke indir" (select=any, collapse) kullanir:
//! `_dmarc`'taki TXT ne olursa olsun DMARC'a cevrilir, fazlasi silinir.

use std::path::Path;
use std::time::Duration;

use cfdns::cf::CfClient;
use cfdns::config::Auth;
use cfdns::engine::{apply_plan, build_plan, build_rollback_plan, ItemKind, Plan};
use cfdns::job::Job;
use cfdns::journal::{list_runs, load_run_changes, load_run_summary, Journal, Phase, RunSummary};
use serde_json::{json, Value};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const TOKEN: &str = "GIZLI-TOKEN-e2e-123";
const ACC: &str = "acc-ornek";
const DMARC: &str = "v=DMARC1; p=none; sp=none; adkim=r; aspf=r";

fn envelope(result: Value, page: u32, total_pages: u32) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "success": true, "errors": [], "messages": [], "result": result,
        "result_info": {"page": page, "per_page": 50, "total_pages": total_pages,
                        "count": 0, "total_count": 0}
    }))
}

fn ok(result: Value) -> ResponseTemplate {
    envelope(result, 1, 1)
}

fn zone(id: &str, name: &str, status: &str) -> Value {
    json!({"id": id, "name": name, "status": status, "account": {"id": ACC, "name": "ORNEK"}})
}

fn rec(id: &str, t: &str, name: &str, content: &str, ttl: u32) -> Value {
    let mut v = json!({"id": id, "type": t, "name": name, "content": content, "ttl": ttl,
                       "proxied": false, "proxiable": false});
    if t == "MX" {
        v["priority"] = json!(10);
    }
    v
}

fn ornek_job() -> Job {
    let mut j =
        Job::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("jobs/dmarc-standart.toml")).unwrap();
    j.account_id = Some(ACC.into());
    j
}

fn client(srv: &MockServer) -> CfClient {
    CfClient::with_base_url(Auth::Token(TOKEN.into()), &srv.uri())
        .unwrap()
        .with_retry_base(Duration::from_millis(1))
}

async fn mount_records(srv: &MockServer, zone_id: &str, records: Value) {
    Mock::given(method("GET"))
        .and(path(format!("/zones/{zone_id}/dns_records")))
        .respond_with(ok(records))
        .mount(srv)
        .await;
}

async fn mount_get(srv: &MockServer, zone_id: &str, record: Value) {
    let id = record["id"].as_str().unwrap().to_string();
    Mock::given(method("GET"))
        .and(path(format!("/zones/{zone_id}/dns_records/{id}")))
        .respond_with(ok(record))
        .mount(srv)
        .await;
}

/// Sahte hesap: 8 zone, 2 sayfa.
async fn mount_account(srv: &MockServer) {
    let page1 = json!([
        zone("za", "a.com", "active"),
        zone("zb", "b.com", "active"),
        zone("zc", "c.com", "active"),
        zone("zd", "d.com", "active"),
    ]);
    let page2 = json!([
        zone("ze", "e.com", "active"),
        zone("zf", "f.com", "active"),
        zone("zg", "g.com", "pending"),
        zone("zh", "h.com", "active"),
    ]);
    for (p, body) in [("1", page1), ("2", page2)] {
        Mock::given(method("GET"))
            .and(path("/zones"))
            .and(query_param("page", p))
            .and(query_param("per_page", "50"))
            .and(query_param("account.id", ACC))
            .respond_with(envelope(body, p.parse().unwrap(), 2))
            .expect(1)
            .mount(srv)
            .await;
    }

    // a.com: MX mail.example.net, DMARC yok -> Create
    mount_records(
        srv,
        "za",
        json!([
            rec("ma", "MX", "a.com", "mail.example.net", 1),
            rec("aa", "A", "a.com", "1.2.3.4", 1),
        ]),
    )
    .await;
    // b.com: MX sonda noktali, farkli DMARC (ttl 3600 + comment) -> Update
    let mut bd = rec("db1", "TXT", "_dmarc.b.com", "\"v=DMARC1; p=reject\"", 3600);
    bd["comment"] = json!("eski dmarc");
    mount_records(
        srv,
        "zb",
        json!([rec("mb", "MX", "b.com", "mail.example.net.", 1), bd]),
    )
    .await;
    // c.com: MX buyuk harf, tirnakli hedefle ayni DMARC -> NoChange
    mount_records(
        srv,
        "zc",
        json!([
            rec("mc", "MX", "c.com", "MAIL.EXAMPLE.NET", 1),
            rec("dc1", "TXT", "_dmarc.c.com", &format!("\"{DMARC}\""), 1),
        ]),
    )
    .await;
    // d.com: baska MX -> eslesmez
    mount_records(
        srv,
        "zd",
        json!([
            rec("md", "MX", "d.com", "mx.google.com", 1),
            rec("dd1", "TXT", "_dmarc.d.com", "\"v=DMARC1; p=reject\"", 1),
        ]),
    )
    .await;
    // e.com: 2 DMARC -> teke indir: ilki Update, ikincisi Delete
    mount_records(
        srv,
        "ze",
        json!([
            rec("me", "MX", "e.com", "mail.example.net", 1),
            rec("de1", "TXT", "_dmarc.e.com", "\"v=DMARC1; p=reject\"", 1),
            rec(
                "de2",
                "TXT",
                "_dmarc.e.com",
                "\"v=DMARC1; p=quarantine\"",
                1
            ),
        ]),
    )
    .await;
    // f.com: _dmarc altinda DMARC olmayan TXT var, DMARC yok -> "fark etmez": o TXT DMARC'a
    // cevrilir (Update). `_dmarc` yalniz DMARC icindir; oradaki dogrulama TXT'si gecersizdir.
    mount_records(
        srv,
        "zf",
        json!([
            rec("mf", "MX", "f.com", "mail.example.net", 1),
            rec(
                "vf",
                "TXT",
                "_dmarc.f.com",
                "\"google-site-verification=x\"",
                1
            ),
        ]),
    )
    .await;
    // g.com pending: active_only ile hic taranmamali
    Mock::given(method("GET"))
        .and(path("/zones/zg/dns_records"))
        .respond_with(ok(json!([rec("mg", "MX", "g.com", "mail.example.net", 1)])))
        .expect(0)
        .mount(srv)
        .await;
    // h.com: Update planlanir ama uygulama aninda kayit degismis olur (drift)
    mount_records(
        srv,
        "zh",
        json!([
            rec("mh", "MX", "h.com", "mail.example.net", 1),
            rec(
                "dh1",
                "TXT",
                "_dmarc.h.com",
                "\"v=DMARC1; p=quarantine\"",
                1
            ),
        ]),
    )
    .await;
}

fn writes(reqs: &[Request]) -> Vec<(String, String, Value)> {
    reqs.iter()
        .filter(|r| r.method.as_str() != "GET")
        .map(|r| {
            let body = if r.body.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&r.body).unwrap()
            };
            (r.method.to_string(), r.url.path().to_string(), body)
        })
        .collect()
}

fn kinds(plan: &Plan) -> Vec<(&str, ItemKind)> {
    plan.items
        .iter()
        .map(|i| (i.zone_name.as_str(), i.kind))
        .collect()
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[tokio::test]
async fn ornek_dmarc_end_to_end() {
    let srv = MockServer::start().await;
    mount_account(&srv).await;
    let cf = client(&srv);
    let job = ornek_job();

    // ---- 1) Plan ----
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let plan = build_plan(&cf, &job, "ornek", 4, Some(tx)).await.unwrap();
    let mut events = 0;
    while rx.try_recv().is_ok() {
        events += 1;
    }
    assert_eq!(events, 1 + 7, "ZonesListed + 7 ZoneScanned");

    let zone_names: Vec<&str> = plan.zones.iter().map(|z| z.zone.name.as_str()).collect();
    assert_eq!(
        zone_names,
        ["a.com", "b.com", "c.com", "d.com", "e.com", "f.com", "h.com"]
    );
    let matched: Vec<&str> = plan
        .zones
        .iter()
        .filter(|z| z.matched)
        .map(|z| z.zone.name.as_str())
        .collect();
    assert_eq!(
        matched,
        ["a.com", "b.com", "c.com", "e.com", "f.com", "h.com"]
    );
    assert_eq!(
        kinds(&plan),
        [
            ("a.com", ItemKind::Create),
            ("b.com", ItemKind::Update),
            ("c.com", ItemKind::NoChange),
            ("e.com", ItemKind::Update),
            ("e.com", ItemKind::Delete),
            ("f.com", ItemKind::Update),
            ("h.com", ItemKind::Update),
        ]
    );
    let c = plan.counts();
    assert_eq!((c.zones_total, c.zones_matched), (7, 6));
    assert_eq!(
        (
            c.create,
            c.update,
            c.no_change,
            c.conflict,
            c.delete,
            c.error
        ),
        (1, 4, 1, 0, 1, 0)
    );
    assert_eq!(plan.selected_changes().count(), 6);

    let a = plan.items[0].after.as_ref().unwrap();
    assert_eq!(
        (a.record_type.as_str(), a.name.as_str()),
        ("TXT", "_dmarc.a.com")
    );
    assert_eq!(a.content, format!("\"{DMARC}\""));
    assert_eq!(a.ttl, 1);
    let b = &plan.items[1];
    assert_eq!(b.record_id.as_deref(), Some("db1"));
    assert_eq!(b.after.as_ref().unwrap().ttl, 3600);
    // e.com: iki DMARC teke iner — ilk DMARC guncellenir, ikincisi silinir
    assert_eq!(plan.items[3].record_id.as_deref(), Some("de1"));
    assert_eq!(plan.items[4].record_id.as_deref(), Some("de2"));
    assert!(
        plan.items[4].note.contains("collapse"),
        "{}",
        plan.items[4].note
    );
    // f.com: `_dmarc`'taki DMARC olmayan TXT de ("fark etmez") DMARC'a cevrilir
    assert_eq!(plan.items[5].record_id.as_deref(), Some("vf"));
    assert_eq!(
        plan.items[5].after.as_ref().unwrap().content,
        format!("\"{DMARC}\"")
    );

    // ---- 2) Apply ----
    mount_get(&srv, "zb", {
        let mut v = rec("db1", "TXT", "_dmarc.b.com", "\"v=DMARC1; p=reject\"", 3600);
        v["comment"] = json!("eski dmarc");
        v
    })
    .await;
    mount_get(
        &srv,
        "ze",
        rec("de1", "TXT", "_dmarc.e.com", "\"v=DMARC1; p=reject\"", 1),
    )
    .await;
    mount_get(
        &srv,
        "ze",
        rec(
            "de2",
            "TXT",
            "_dmarc.e.com",
            "\"v=DMARC1; p=quarantine\"",
            1,
        ),
    )
    .await;
    mount_get(
        &srv,
        "zf",
        rec(
            "vf",
            "TXT",
            "_dmarc.f.com",
            "\"google-site-verification=x\"",
            1,
        ),
    )
    .await;
    // drift: plandan sonra h.com DMARC'i baskasi degistirmis
    mount_get(
        &srv,
        "zh",
        rec("dh1", "TXT", "_dmarc.h.com", "\"v=DMARC1; p=reject\"", 1),
    )
    .await;
    Mock::given(method("POST"))
        .and(path("/zones/za/dns_records"))
        .respond_with(ok(rec(
            "new-a",
            "TXT",
            "_dmarc.a.com",
            &format!("\"{DMARC}\""),
            1,
        )))
        .expect(1)
        .mount(&srv)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/zones/ze/dns_records/de1"))
        .respond_with(ok(rec(
            "de1",
            "TXT",
            "_dmarc.e.com",
            &format!("\"{DMARC}\""),
            1,
        )))
        .expect(1)
        .mount(&srv)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/zones/ze/dns_records/de2"))
        .respond_with(ok(json!({"id": "de2"})))
        .expect(1)
        .mount(&srv)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/zones/zf/dns_records/vf"))
        .respond_with(ok(rec(
            "vf",
            "TXT",
            "_dmarc.f.com",
            &format!("\"{DMARC}\""),
            1,
        )))
        .expect(1)
        .mount(&srv)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/zones/zb/dns_records/db1"))
        .respond_with(ok({
            let mut v = rec("db1", "TXT", "_dmarc.b.com", &format!("\"{DMARC}\""), 3600);
            v["comment"] = json!("eski dmarc");
            v
        }))
        .expect(1)
        .mount(&srv)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/zones/zh/dns_records/dh1"))
        .respond_with(ok(json!({})))
        .expect(0)
        .mount(&srv)
        .await;

    let log = tempfile::tempdir().unwrap();
    let root = log.path();
    let mut journal = Journal::start(root, "ornek", &job, &plan, None).unwrap();
    let run_id = journal.run_id.clone();
    let report = apply_plan(&cf, &plan, &mut journal, 3, None).await.unwrap();
    assert_eq!(report.run_id, run_id);
    assert_eq!((report.ok, report.failed), (5, 1), "{:#?}", report.results);
    let h = report.results.iter().find(|r| r.index == 6).unwrap();
    assert!(!h.ok && h.message.contains("drift"), "{}", h.message);

    // Giden yazma istekleri
    let reqs = srv.received_requests().await.unwrap();
    let mut w = writes(&reqs);
    w.sort_by(|x, y| x.1.cmp(&y.1));
    assert_eq!(w.len(), 5, "{w:#?}");
    let (m, p, body) = &w[0];
    assert_eq!((m.as_str(), p.as_str()), ("POST", "/zones/za/dns_records"));
    assert_eq!(
        body,
        &json!({"type": "TXT", "name": "_dmarc.a.com", "content": format!("\"{DMARC}\""), "ttl": 1})
    );
    let (m, p, body) = &w[1];
    assert_eq!(
        (m.as_str(), p.as_str()),
        ("PATCH", "/zones/zb/dns_records/db1")
    );
    assert_eq!(body["type"], "TXT");
    assert_eq!(body["name"], "_dmarc.b.com");
    assert_eq!(body["content"], format!("\"{DMARC}\""));
    assert_eq!(body["ttl"], 3600, "ttl korunmali");
    assert_eq!(body["comment"], "eski dmarc", "comment korunmali");
    let (m, p, body) = &w[2];
    assert_eq!(
        (m.as_str(), p.as_str()),
        ("PATCH", "/zones/ze/dns_records/de1")
    );
    assert_eq!(body["content"], format!("\"{DMARC}\""));
    let (m, p, _) = &w[3];
    assert_eq!(
        (m.as_str(), p.as_str()),
        ("DELETE", "/zones/ze/dns_records/de2")
    );
    let (m, p, body) = &w[4];
    assert_eq!(
        (m.as_str(), p.as_str()),
        ("PATCH", "/zones/zf/dns_records/vf")
    );
    assert_eq!(body["name"], "_dmarc.f.com");
    assert_eq!(body["content"], format!("\"{DMARC}\""));
    // Token yalnizca Authorization basliginda
    for r in &reqs {
        assert_eq!(
            r.headers.get("authorization").unwrap().to_str().unwrap(),
            format!("Bearer {TOKEN}")
        );
        assert!(!r.url.as_str().contains(TOKEN));
    }

    // ---- 3) Journal dosyalari ----
    let run_dir = root.join("runs").join(&run_id);
    let entries = load_run_changes(root, &run_id).unwrap();
    assert_eq!(entries.len(), 12, "6 kalem x (Intent + sonuc)");
    let n = |ph: Phase| entries.iter().filter(|e| e.phase == ph).count();
    assert_eq!(
        (n(Phase::Intent), n(Phase::Done), n(Phase::Failed)),
        (6, 5, 1)
    );
    for zn in ["a.com", "b.com", "f.com", "h.com"] {
        let z: Vec<Phase> = entries
            .iter()
            .filter(|e| e.zone_name == zn)
            .map(|e| e.phase)
            .collect();
        let last = if zn == "h.com" {
            Phase::Failed
        } else {
            Phase::Done
        };
        assert_eq!(z, [Phase::Intent, last], "{zn}");
    }
    // e.com: iki kalem (Update + Delete), ikisi de tamam
    let ez: Vec<(ItemKind, Phase)> = entries
        .iter()
        .filter(|e| e.zone_name == "e.com" && e.phase == Phase::Done)
        .map(|e| (e.kind, e.phase))
        .collect();
    assert_eq!(ez.len(), 2, "{ez:?}");
    assert!(ez.iter().any(|x| x.0 == ItemKind::Update));
    assert!(ez.iter().any(|x| x.0 == ItemKind::Delete));
    let done_a = entries
        .iter()
        .find(|e| e.zone_name == "a.com" && e.phase == Phase::Done)
        .unwrap();
    assert_eq!(done_a.kind, ItemKind::Create);
    assert_eq!(done_a.after.as_ref().unwrap().id, "new-a");
    assert!(entries
        .iter()
        .all(|e| e.run_id == run_id && e.profile == "ornek"));
    let done_b = entries
        .iter()
        .find(|e| e.zone_name == "b.com" && e.phase == Phase::Done)
        .unwrap();
    assert_eq!(
        done_b.before.as_ref().unwrap().content,
        "\"v=DMARC1; p=reject\""
    );

    let global_jsonl = read(&root.join("changes.jsonl"));
    assert_eq!(global_jsonl.lines().count(), 12);
    assert_eq!(read(&run_dir.join("changes.jsonl")), global_jsonl);
    let human = read(&root.join("changes.log"));
    assert_eq!(human.lines().count(), 12);
    for zn in ["a.com", "b.com", "e.com", "f.com", "h.com"] {
        assert!(human.contains(zn), "changes.log {zn} icermeli:\n{human}");
    }
    let saved_plan: Plan = serde_json::from_str(&read(&run_dir.join("plan.json"))).unwrap();
    assert_eq!(saved_plan.items.len(), plan.items.len());
    let saved_job: Job = toml::from_str(&read(&run_dir.join("job.toml"))).unwrap();
    assert_eq!(saved_job.name, "dmarc-standart");
    let summary: RunSummary = serde_json::from_str(&read(&run_dir.join("summary.json"))).unwrap();
    assert_eq!((summary.ok, summary.failed), (5, 1));
    assert!(summary.finished_at.is_some());
    assert!(summary.rollback_of.is_none());
    for f in ["changes.jsonl", "changes.log"] {
        assert!(!read(&root.join(f)).contains(TOKEN));
    }
    for f in ["changes.jsonl", "plan.json", "job.toml", "summary.json"] {
        assert!(!read(&run_dir.join(f)).contains(TOKEN));
    }

    // expect(..) kontrolleri reset'ten once (g.com taranmadi, h.com'a PATCH gitmedi, 2 sayfa)
    srv.verify().await;

    // ---- 4) Rollback ----
    srv.reset().await;
    mount_get(
        &srv,
        "za",
        rec("new-a", "TXT", "_dmarc.a.com", &format!("\"{DMARC}\""), 1),
    )
    .await;
    mount_get(
        &srv,
        "ze",
        rec("de1", "TXT", "_dmarc.e.com", &format!("\"{DMARC}\""), 1),
    )
    .await;
    // de2 geri alinirken adda yalniz bu run'in yazdigi DMARC var (yabanci kayit degil)
    mount_records(
        &srv,
        "ze",
        json!([rec(
            "de1",
            "TXT",
            "_dmarc.e.com",
            &format!("\"{DMARC}\""),
            1
        )]),
    )
    .await;
    mount_get(&srv, "zf", rec("vf", "TXT", "_dmarc.f.com", DMARC, 1)).await;
    mount_get(&srv, "zb", {
        let mut v = rec("db1", "TXT", "_dmarc.b.com", &format!("\"{DMARC}\""), 3600);
        v["comment"] = json!("eski dmarc");
        v
    })
    .await;
    let rb = build_rollback_plan(&cf, root, &run_id, "ornek")
        .await
        .unwrap();
    assert_eq!(rb.job_name, "rollback-dmarc-standart");
    let mut rk: Vec<(&str, ItemKind, bool)> = rb
        .items
        .iter()
        .map(|i| (i.zone_name.as_str(), i.kind, i.selected))
        .collect();
    rk.sort_by_key(|x| (x.0, format!("{:?}", x.1)));
    assert_eq!(
        rk,
        [
            ("a.com", ItemKind::Delete, true),
            ("b.com", ItemKind::Update, true),
            ("e.com", ItemKind::Create, true),
            ("e.com", ItemKind::Update, true),
            ("f.com", ItemKind::Update, true),
        ],
        "h.com (Failed) rollback'e girmemeli"
    );
    // Silinen ikinci DMARC aynen geri gelir, cevrilen dogrulama TXT'si eski haline doner
    let e_cr = rb
        .items
        .iter()
        .find(|i| i.zone_name == "e.com" && i.kind == ItemKind::Create)
        .unwrap();
    assert_eq!(
        e_cr.after.as_ref().unwrap().content,
        "\"v=DMARC1; p=quarantine\""
    );
    let f_upd = rb.items.iter().find(|i| i.zone_name == "f.com").unwrap();
    assert_eq!(
        f_upd.after.as_ref().unwrap().content,
        "\"google-site-verification=x\""
    );
    let a_del = rb.items.iter().find(|i| i.zone_name == "a.com").unwrap();
    assert_eq!(a_del.record_id.as_deref(), Some("new-a"));
    let b_upd = rb.items.iter().find(|i| i.zone_name == "b.com").unwrap();
    let back = b_upd.after.as_ref().unwrap();
    assert_eq!(back.content, "\"v=DMARC1; p=reject\"");
    assert_eq!(back.ttl, 3600);
    assert_eq!(back.comment.as_deref(), Some("eski dmarc"));

    // Rollback'i uygula: ayri run, rollback_of ile
    Mock::given(method("DELETE"))
        .and(path("/zones/za/dns_records/new-a"))
        .respond_with(ok(json!({"id": "new-a"})))
        .expect(1)
        .mount(&srv)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/zones/ze/dns_records/de1"))
        .respond_with(ok(rec(
            "de1",
            "TXT",
            "_dmarc.e.com",
            "\"v=DMARC1; p=reject\"",
            1,
        )))
        .expect(1)
        .mount(&srv)
        .await;
    Mock::given(method("POST"))
        .and(path("/zones/ze/dns_records"))
        .respond_with(ok(rec(
            "de2-geri",
            "TXT",
            "_dmarc.e.com",
            "\"v=DMARC1; p=quarantine\"",
            1,
        )))
        .expect(1)
        .mount(&srv)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/zones/zf/dns_records/vf"))
        .respond_with(ok(rec(
            "vf",
            "TXT",
            "_dmarc.f.com",
            "\"google-site-verification=x\"",
            1,
        )))
        .expect(1)
        .mount(&srv)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/zones/zb/dns_records/db1"))
        .respond_with(ok({
            let mut v = rec("db1", "TXT", "_dmarc.b.com", "\"v=DMARC1; p=reject\"", 3600);
            v["comment"] = json!("eski dmarc");
            v
        }))
        .expect(1)
        .mount(&srv)
        .await;
    let mut rb_job = job.clone();
    rb_job.name = rb.job_name.clone();
    let mut rb_journal = Journal::start(root, "ornek", &rb_job, &rb, Some(&run_id)).unwrap();
    let rb_id = rb_journal.run_id.clone();
    assert_ne!(rb_id, run_id);
    let rb_rep = apply_plan(&cf, &rb, &mut rb_journal, 2, None)
        .await
        .unwrap();
    assert_eq!((rb_rep.ok, rb_rep.failed), (5, 0), "{:#?}", rb_rep.results);
    let patch = writes(&srv.received_requests().await.unwrap())
        .into_iter()
        .find(|w| w.0 == "PATCH" && w.1.ends_with("/db1"))
        .unwrap();
    assert_eq!(patch.2["content"], "\"v=DMARC1; p=reject\"");
    assert_eq!(patch.2["ttl"], 3600);

    srv.verify().await;

    let rb_sum = load_run_summary(root, &rb_id).unwrap();
    assert_eq!(rb_sum.rollback_of.as_deref(), Some(run_id.as_str()));
    assert_eq!((rb_sum.ok, rb_sum.failed), (5, 0));
    assert_eq!(list_runs(root).unwrap().len(), 2);
    assert_eq!(read(&root.join("changes.jsonl")).lines().count(), 12 + 10);
}

#[tokio::test]
async fn create_skipped_when_dmarc_appeared_after_plan() {
    // Plan: a.com icin Create; uygulamadan once baskasi DMARC eklemis -> cift kayit yok.
    let srv = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/zones"))
        .respond_with(ok(json!([zone("za", "a.com", "active")])))
        .mount(&srv)
        .await;
    mount_records(
        &srv,
        "za",
        json!([rec("ma", "MX", "a.com", "mail.example.net", 1)]),
    )
    .await;
    let cf = client(&srv);
    let job = ornek_job();
    let plan = build_plan(&cf, &job, "ornek", 1, None).await.unwrap();
    assert_eq!(kinds(&plan), [("a.com", ItemKind::Create)]);

    srv.reset().await;
    mount_records(
        &srv,
        "za",
        json!([
            rec("ma", "MX", "a.com", "mail.example.net", 1),
            rec("x1", "TXT", "_dmarc.a.com", "\"v=DMARC1; p=reject\"", 1),
        ]),
    )
    .await;
    Mock::given(method("POST"))
        .respond_with(ok(json!({})))
        .expect(0)
        .mount(&srv)
        .await;
    let log = tempfile::tempdir().unwrap();
    let mut journal = Journal::start(log.path(), "ornek", &job, &plan, None).unwrap();
    let rep = apply_plan(&cf, &plan, &mut journal, 1, None).await.unwrap();
    assert_eq!((rep.ok, rep.failed), (0, 1));
    assert!(
        rep.results[0].message.contains("drift"),
        "{}",
        rep.results[0].message
    );
    let entries = load_run_changes(log.path(), &rep.run_id).unwrap();
    let phases: Vec<Phase> = entries.iter().map(|e| e.phase).collect();
    assert_eq!(phases, [Phase::Intent, Phase::Failed]);
}
