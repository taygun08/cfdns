//! Adversarial dogrulama bulgulari icin regresyon testleri.
//! Durumlu sahte Cloudflare (wiremock `Respond`) + gercek CfClient/engine/journal.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cfdns::cf::CfClient;
use cfdns::config::Auth;
use cfdns::engine::{
    apply_plan, apply_plan_cancellable, build_plan, build_rollback_plan, ItemKind, Plan, PlanItem,
    CANCELLED_MSG, UNCERTAIN_MARK,
};
use cfdns::job::Job;
use cfdns::journal::{self, load_run_changes, ChangeEntry, Journal, Phase};
use cfdns::model::{normalize_content, DnsRecord, RecordPayload};
use serde_json::{json, Value};
use wiremock::matchers::any;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const DMARC: &str = "v=DMARC1; p=none; sp=none; adkim=r; aspf=r";

// ---------------------------------------------------------------- sahte CF

#[derive(Clone, Copy, Debug, PartialEq)]
enum Inject {
    /// Istegi uygula ama yerine bu durum kodunu dondur (yanit kayboldu).
    ApplyThen(u16),
    /// Istegi uygulama, bu durum kodunu dondur.
    Fail(u16),
}

#[derive(Default)]
struct State {
    zones: Vec<(String, String)>,
    /// (zone_id, kayit)
    records: Vec<(String, Value)>,
    next: u32,
    /// (method, injection) — eslesen ilk istekte tuketilir.
    injects: VecDeque<(String, Inject)>,
    /// GET /dns_records/{id} gecikmesi.
    get_delay: Duration,
    /// (method, path, body)
    log: Vec<(String, String, Value)>,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<State>>);

fn env(result: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "success": true, "errors": [], "messages": [], "result": result,
        "result_info": {"page": 1, "per_page": 1000, "total_pages": 1}
    }))
}

fn err(status: u16, code: i64, msg: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(json!({
        "success": false, "errors": [{"code": code, "message": msg}], "messages": [], "result": null
    }))
}

impl Fake {
    fn add_zone(&self, id: &str, name: &str) {
        self.0.lock().unwrap().zones.push((id.into(), name.into()));
    }
    fn add(&self, zone: &str, r: Value) {
        self.0.lock().unwrap().records.push((zone.into(), r));
    }
    fn inject(&self, m: &str, i: Inject) {
        self.0.lock().unwrap().injects.push_back((m.into(), i));
    }
    fn records(&self, zone: &str) -> Vec<Value> {
        self.0
            .lock()
            .unwrap()
            .records
            .iter()
            .filter(|(z, _)| z == zone)
            .map(|(_, r)| r.clone())
            .collect()
    }
    fn log(&self) -> Vec<(String, String, Value)> {
        self.0.lock().unwrap().log.clone()
    }

    fn handle(&self, req: &Request) -> ResponseTemplate {
        let m = req.method.to_string();
        let path = req.url.path().to_string();
        let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
        let mut st = self.0.lock().unwrap();
        st.log.push((m.clone(), path.clone(), body.clone()));
        let inject = st
            .injects
            .iter()
            .position(|(im, _)| *im == m)
            .and_then(|i| st.injects.remove(i))
            .map(|(_, i)| i);
        if let Some(Inject::Fail(code)) = inject {
            return err(code, 10000, "enjekte hata");
        }
        let seg: Vec<&str> = path.trim_matches('/').split('/').collect();
        let resp = match (m.as_str(), seg.as_slice()) {
            ("GET", ["zones"]) => env(Value::Array(
                st.zones
                    .iter()
                    .map(|(id, n)| json!({"id": id, "name": n, "status": "active"}))
                    .collect(),
            )),
            ("GET", ["user", "tokens", "verify"]) => err(401, 1000, "Invalid API Token"),
            ("GET", ["accounts", acc, "tokens", "verify"]) if *acc == "acc-ok" => {
                env(json!({"id": "t", "status": "active"}))
            }
            ("GET", ["zones", z, "dns_records"]) => {
                let q: Vec<(String, String)> = req
                    .url
                    .query_pairs()
                    .map(|(a, b)| (a.into_owned(), b.into_owned()))
                    .collect();
                let get = |k: &str| q.iter().find(|(a, _)| a == k).map(|(_, b)| b.clone());
                let (t, n) = (get("type"), get("name"));
                env(Value::Array(
                    st.records
                        .iter()
                        .filter(|(zz, r)| {
                            zz == z
                                && t.as_deref().is_none_or(|t| r["type"] == t)
                                && n.as_deref().is_none_or(|n| r["name"] == n)
                        })
                        .map(|(_, r)| r.clone())
                        .collect(),
                ))
            }
            ("GET", ["zones", z, "dns_records", id]) => {
                let found = st
                    .records
                    .iter()
                    .find(|(zz, r)| zz == z && r["id"] == *id)
                    .map(|(_, r)| r.clone());
                let delay = st.get_delay;
                match found {
                    Some(r) => env(r).set_delay(delay),
                    None => err(404, 81044, "Record does not exist."),
                }
            }
            ("POST", ["zones", z, "dns_records"]) => {
                let t = body["type"].as_str().unwrap_or("").to_string();
                let n = body["name"].as_str().unwrap_or("").to_string();
                let clash = st.records.iter().any(|(zz, r)| {
                    zz == z
                        && r["name"] == n.as_str()
                        && (t == "CNAME"
                            || (matches!(t.as_str(), "A" | "AAAA") && r["type"] == "CNAME"))
                });
                if clash {
                    err(
                        400,
                        81053,
                        "An A, AAAA, or CNAME record with that host already exists.",
                    )
                } else {
                    st.next += 1;
                    let mut r = body.clone();
                    r["id"] = json!(format!("new{}", st.next));
                    if r.get("comment").is_none() {
                        r["comment"] = Value::Null;
                    }
                    st.records.push((z.to_string(), r.clone()));
                    env(r)
                }
            }
            ("PATCH", ["zones", z, "dns_records", id]) => {
                match st
                    .records
                    .iter_mut()
                    .find(|(zz, r)| zz == z && r["id"] == *id)
                {
                    Some((_, r)) => {
                        for (k, v) in body.as_object().unwrap() {
                            if k == "comment" && v.as_str() == Some("") {
                                r[k] = Value::Null;
                            } else {
                                r[k] = v.clone();
                            }
                        }
                        env(r.clone())
                    }
                    None => err(404, 81044, "Record does not exist."),
                }
            }
            ("DELETE", ["zones", z, "dns_records", id]) => {
                let before = st.records.len();
                st.records.retain(|(zz, r)| !(zz == z && r["id"] == *id));
                if st.records.len() < before {
                    env(json!({"id": id}))
                } else {
                    err(404, 81044, "Record does not exist.")
                }
            }
            _ => err(404, 7000, "no route"),
        };
        match inject {
            Some(Inject::ApplyThen(code)) => {
                err(code, 10001, "enjekte: islendi ama yanit kayboldu")
            }
            _ => resp,
        }
    }
}

struct Handler(Fake);
impl Respond for Handler {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        self.0.handle(req)
    }
}

async fn start(fake: &Fake) -> (MockServer, CfClient) {
    let srv = MockServer::start().await;
    Mock::given(any())
        .respond_with(Handler(fake.clone()))
        .mount(&srv)
        .await;
    let c = CfClient::with_base_url(Auth::Token("T-regresyon".into()), &srv.uri())
        .unwrap()
        .with_retry_base(Duration::from_millis(1));
    (srv, c)
}

fn rec(id: &str, t: &str, name: &str, content: &str) -> Value {
    json!({"id": id, "type": t, "name": name, "content": content, "ttl": 1,
           "proxied": false, "comment": null})
}

fn job(src: &str) -> Job {
    let j: Job = toml::from_str(src).unwrap();
    j.validate().unwrap();
    j
}

fn dmarc_job(extra: &str) -> Job {
    job(&format!(
        r#"
name = "dmarc-standart"
account = "ornek"
[[conditions]]
type = "MX"
content = {{ mode = "exact", value = "mail.example.net" }}
[[actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "{DMARC}"
select = {{ mode = "prefix", value = "v=DMARC1" }}
{extra}
"#
    ))
}

fn ornek_zone(fake: &Fake, id: &str, name: &str) {
    fake.add_zone(id, name);
    fake.add(
        id,
        json!({"id": format!("mx-{id}"), "type": "MX", "name": name,
                        "content": "mail.example.net", "ttl": 1, "priority": 10}),
    );
}

async fn plan_and_apply(
    c: &CfClient,
    j: &Job,
    root: &Path,
    conc: usize,
) -> (Plan, cfdns::engine::ApplyReport, String) {
    let plan = build_plan(c, j, "ornek", conc, None).await.unwrap();
    let mut jr = Journal::start(root, "ornek", j, &plan, None).unwrap();
    let rep = apply_plan(c, &plan, &mut jr, conc, None).await.unwrap();
    (plan, rep, jr.run_id.clone())
}

fn phases(root: &Path, run: &str) -> Vec<(ItemKind, Phase, String)> {
    load_run_changes(root, run)
        .unwrap()
        .into_iter()
        .map(|e| (e.kind, e.phase, e.message))
        .collect()
}

// ---------------------------------------------------------------- cf-api

#[tokio::test]
async fn delete_retry_after_lost_response_counts_as_success() {
    let fake = Fake::default();
    fake.add(
        "z1",
        rec("r1", "TXT", "_dmarc.a.com", "\"v=DMARC1; p=reject\""),
    );
    fake.inject("DELETE", Inject::ApplyThen(502));
    let (_srv, c) = start(&fake).await;
    c.delete_dns_record("z1", "r1").await.unwrap();
    assert!(fake.records("z1").is_empty());
    // Ilk denemede 404 ise (kayit zaten yoktu) hata kalir.
    let e = c.delete_dns_record("z1", "r1").await.unwrap_err();
    assert!(e.to_string().contains("81044"), "{e}");
}

#[tokio::test]
async fn verify_falls_back_to_account_token() {
    let fake = Fake::default();
    let (_srv, c) = start(&fake).await;
    assert!(c.verify().await.is_err());
    assert_eq!(
        c.verify_with_account(Some("acc-ok")).await.unwrap(),
        "active"
    );
    let e = c.verify_with_account(Some("acc-yok")).await.unwrap_err();
    assert!(e.to_string().contains("hesap token"), "{e}");
    assert!(c.verify_with_account(None).await.is_err());
}

// ---------------------------------------------------------------- belirsiz sonuclar

#[tokio::test]
async fn post_5xx_after_server_side_create_is_done_and_rollbackable() {
    let fake = Fake::default();
    ornek_zone(&fake, "z1", "a.com");
    fake.inject("POST", Inject::ApplyThen(502));
    let (_srv, c) = start(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let (_, rep, run) = plan_and_apply(&c, &dmarc_job(""), dir.path(), 4).await;
    assert_eq!((rep.ok, rep.failed), (1, 0), "{:?}", rep.results);
    assert!(rep.results[0].message.contains("dogrulandi"));
    let ph = phases(dir.path(), &run);
    assert_eq!(ph[1].1, Phase::Done);
    // POST tekrar denenmedi (cift kayit yok)
    assert_eq!(fake.log().iter().filter(|(m, ..)| m == "POST").count(), 1);

    let rb = build_rollback_plan(&c, dir.path(), &run, "ornek")
        .await
        .unwrap();
    assert_eq!(rb.items.len(), 1);
    assert_eq!(rb.items[0].kind, ItemKind::Delete);
}

#[tokio::test]
async fn post_5xx_without_create_is_uncertain_failed_and_skipped_in_rollback() {
    let fake = Fake::default();
    ornek_zone(&fake, "z1", "a.com");
    fake.inject("POST", Inject::Fail(502));
    let (_srv, c) = start(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let (_, rep, run) = plan_and_apply(&c, &dmarc_job(""), dir.path(), 4).await;
    assert_eq!(rep.failed, 1);
    assert!(rep.results[0].message.contains(UNCERTAIN_MARK));
    let rb = build_rollback_plan(&c, dir.path(), &run, "ornek")
        .await
        .unwrap();
    assert_eq!(rb.items.len(), 1);
    assert_eq!(rb.items[0].kind, ItemKind::Skip);
    assert!(
        rb.items[0].note.contains("belirsiz"),
        "{}",
        rb.items[0].note
    );
}

#[tokio::test]
async fn delete_with_lost_response_is_done_and_rollback_recreates() {
    let fake = Fake::default();
    ornek_zone(&fake, "z1", "a.com");
    fake.add(
        "z1",
        rec(
            "d1",
            "TXT",
            "_dmarc.a.com",
            "\"v=DMARC1; p=none; sp=none; adkim=r; aspf=r\"",
        ),
    );
    fake.add(
        "z1",
        rec("d2", "TXT", "_dmarc.a.com", "\"v=DMARC1; p=reject\""),
    );
    // Ilk DELETE islenir ama yanit kaybolur; tekrar denemede 404 gelir.
    fake.inject("DELETE", Inject::ApplyThen(502));
    let (_srv, c) = start(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let j = dmarc_job("on_duplicates = \"collapse\"");
    let (plan, rep, run) = plan_and_apply(&c, &j, dir.path(), 4).await;
    assert_eq!(
        plan.items.iter().map(|i| i.kind).collect::<Vec<_>>(),
        vec![ItemKind::NoChange, ItemKind::Delete]
    );
    assert_eq!((rep.ok, rep.failed), (1, 0), "{:?}", rep.results);
    // Rollback: silinen p=reject geri gelir; kalan DMARC run'in kendi icerigi -> Conflict degil.
    let rb = build_rollback_plan(&c, dir.path(), &run, "ornek")
        .await
        .unwrap();
    assert_eq!(rb.items[0].kind, ItemKind::Create, "{}", rb.items[0].note);
}

#[tokio::test]
async fn orphan_intent_is_evaluated_by_rollback() {
    let fake = Fake::default();
    ornek_zone(&fake, "z1", "a.com");
    fake.add(
        "z1",
        rec("d1", "TXT", "_dmarc.a.com", "\"v=DMARC1; p=reject\""),
    );
    let (_srv, c) = start(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let j = dmarc_job("");
    let plan = build_plan(&c, &j, "ornek", 1, None).await.unwrap();
    let item = &plan.items[0];
    assert_eq!(item.kind, ItemKind::Update);
    // Apply yarida kesildi: sadece niyet yazildi ama PATCH Cloudflare'e ulasti.
    let mut jr = Journal::start(dir.path(), "ornek", &j, &plan, None).unwrap();
    jr.record(&entry(&jr.run_id, item, Phase::Intent)).unwrap();
    c.update_dns_record("z1", "d1", item.after.as_ref().unwrap())
        .await
        .unwrap();
    let run = jr.run_id.clone();
    drop(jr);
    let rb = build_rollback_plan(&c, dir.path(), &run, "ornek")
        .await
        .unwrap();
    assert_eq!(rb.items.len(), 1);
    assert_eq!(rb.items[0].kind, ItemKind::Update);
    assert!(rb.items[0].note.contains("belirsiz"));
    assert_eq!(
        normalize_content("TXT", &rb.items[0].after.as_ref().unwrap().content),
        "v=DMARC1; p=reject"
    );
}

fn entry(run: &str, item: &PlanItem, phase: Phase) -> ChangeEntry {
    ChangeEntry {
        ts: chrono::Utc::now(),
        run_id: run.into(),
        profile: "ornek".into(),
        job_name: "dmarc-standart".into(),
        zone_id: item.zone_id.clone(),
        zone_name: item.zone_name.clone(),
        kind: item.kind,
        phase,
        record_id: item.record_id.clone(),
        before: item.before.clone(),
        requested: item.after.clone(),
        after: None,
        message: "niyet".into(),
    }
}

// ---------------------------------------------------------------- rollback dogrulugu

#[tokio::test]
async fn rollback_delete_conflicts_with_foreign_dmarc() {
    let fake = Fake::default();
    ornek_zone(&fake, "z1", "a.com");
    fake.add(
        "z1",
        rec("d1", "TXT", "_dmarc.a.com", "\"v=DMARC1; p=reject\""),
    );
    let (_srv, c) = start(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let j = job(r#"
name = "sil"
account = "ornek"
[[actions]]
kind = "delete"
type = "TXT"
name = "_dmarc"
select = { mode = "prefix", value = "v=DMARC1" }
"#);
    let (_, rep, run) = plan_and_apply(&c, &j, dir.path(), 1).await;
    assert_eq!(rep.ok, 1);
    // Biri farkli bir DMARC olusturdu
    fake.add(
        "z1",
        rec("x9", "TXT", "_dmarc.a.com", "\"v=DMARC1; p=quarantine\""),
    );
    let rb = build_rollback_plan(&c, dir.path(), &run, "ornek")
        .await
        .unwrap();
    assert_eq!(rb.items[0].kind, ItemKind::Conflict, "{}", rb.items[0].note);
    assert!(rb.selected_changes().next().is_none());
}

#[tokio::test]
async fn rollback_clears_comment_added_by_run() {
    let fake = Fake::default();
    ornek_zone(&fake, "z1", "a.com");
    ornek_zone(&fake, "z2", "b.com");
    fake.add(
        "z1",
        rec("d1", "TXT", "_dmarc.a.com", "\"v=DMARC1; p=reject\""),
    );
    // b.com: icerik zaten dogru; run sadece yorum ekler.
    fake.add(
        "z2",
        rec("d2", "TXT", "_dmarc.b.com", &format!("\"{DMARC}\"")),
    );
    let (_srv, c) = start(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let j = dmarc_job("comment = \"cfdns\"");
    let (_, rep, run) = plan_and_apply(&c, &j, dir.path(), 2).await;
    assert_eq!(rep.ok, 2, "{:?}", rep.results);
    let rb = build_rollback_plan(&c, dir.path(), &run, "ornek")
        .await
        .unwrap();
    assert!(
        rb.items.iter().all(|i| i.kind == ItemKind::Update),
        "{:?}",
        rb.items
            .iter()
            .map(|i| (&i.kind, &i.note))
            .collect::<Vec<_>>()
    );
    let mut jr = Journal::start(dir.path(), "ornek", &j, &rb, Some(&run)).unwrap();
    let rr = apply_plan(&c, &rb, &mut jr, 2, None).await.unwrap();
    assert_eq!(rr.ok, 2, "{:?}", rr.results);
    for z in ["z1", "z2"] {
        let d = fake
            .records(z)
            .into_iter()
            .find(|r| r["type"] == "TXT")
            .unwrap();
        assert!(d["comment"].is_null(), "{z}: {d}");
    }
    let a = fake
        .records("z1")
        .into_iter()
        .find(|r| r["type"] == "TXT")
        .unwrap();
    assert_eq!(
        normalize_content("TXT", a["content"].as_str().unwrap()),
        "v=DMARC1; p=reject"
    );
}

#[tokio::test]
async fn rollback_order_kept_for_same_name_with_concurrency() {
    let fake = Fake::default();
    fake.add_zone("z1", "a.com");
    fake.add("z1", rec("c1", "CNAME", "www.a.com", "x.example.net"));
    fake.0.lock().unwrap().get_delay = Duration::from_millis(150);
    let (_srv, c) = start(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let j = job(r#"
name = "cname-to-a"
account = "ornek"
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
    let (_, rep, run) = plan_and_apply(&c, &j, dir.path(), 4).await;
    assert_eq!((rep.ok, rep.failed), (2, 0), "{:?}", rep.results);
    let rb = build_rollback_plan(&c, dir.path(), &run, "ornek")
        .await
        .unwrap();
    assert_eq!(
        rb.items.iter().map(|i| i.kind).collect::<Vec<_>>(),
        vec![ItemKind::Delete, ItemKind::Create]
    );
    let mut jr = Journal::start(dir.path(), "ornek", &j, &rb, Some(&run)).unwrap();
    let rr = apply_plan(&c, &rb, &mut jr, 4, None).await.unwrap();
    assert_eq!((rr.ok, rr.failed), (1 + 1, 0), "{:?}", rr.results);
    let now = fake.records("z1");
    assert_eq!(now.len(), 1);
    assert_eq!(now[0]["type"], "CNAME");
}

// ---------------------------------------------------------------- precheck

#[tokio::test]
async fn update_precheck_detects_ttl_drift() {
    let fake = Fake::default();
    ornek_zone(&fake, "z1", "a.com");
    fake.add(
        "z1",
        rec("d1", "TXT", "_dmarc.a.com", "\"v=DMARC1; p=reject\""),
    );
    let (_srv, c) = start(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let j = dmarc_job("");
    let plan = build_plan(&c, &j, "ornek", 1, None).await.unwrap();
    // Plandan sonra operator TTL'i degistirdi
    fake.0
        .lock()
        .unwrap()
        .records
        .iter_mut()
        .for_each(|(_, r)| {
            if r["id"] == "d1" {
                r["ttl"] = json!(3600);
            }
        });
    let mut jr = Journal::start(dir.path(), "ornek", &j, &plan, None).unwrap();
    let rep = apply_plan(&c, &plan, &mut jr, 1, None).await.unwrap();
    assert_eq!(rep.failed, 1);
    assert!(
        rep.results[0].message.contains("drift"),
        "{}",
        rep.results[0].message
    );
    assert!(fake.log().iter().all(|(m, ..)| m != "PATCH"));
}

#[tokio::test]
async fn create_precheck_uses_action_select() {
    let fake = Fake::default();
    fake.add_zone("z1", "a.com");
    let (_srv, c) = start(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let j = job(r#"
name = "gsv"
account = "ornek"
[[actions]]
kind = "upsert"
type = "TXT"
name = "@"
content = "google-site-verification=ABC"
select = { mode = "prefix", value = "google-site-verification=" }
"#);
    let plan = build_plan(&c, &j, "ornek", 1, None).await.unwrap();
    assert_eq!(plan.items[0].kind, ItemKind::Create);
    fake.add(
        "z1",
        rec("g1", "TXT", "a.com", "\"google-site-verification=XYZ\""),
    );
    let mut jr = Journal::start(dir.path(), "ornek", &j, &plan, None).unwrap();
    let rep = apply_plan(&c, &plan, &mut jr, 1, None).await.unwrap();
    assert_eq!(rep.failed, 1);
    assert!(
        rep.results[0].message.contains("secime"),
        "{}",
        rep.results[0].message
    );
    assert_eq!(fake.records("z1").len(), 1);
}

// ---------------------------------------------------------------- iptal / journal

#[tokio::test]
async fn cancelled_apply_starts_nothing_and_finishes_run() {
    let fake = Fake::default();
    ornek_zone(&fake, "z1", "a.com");
    ornek_zone(&fake, "z2", "b.com");
    let (_srv, c) = start(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let j = dmarc_job("");
    let plan = build_plan(&c, &j, "ornek", 1, None).await.unwrap();
    let mut jr = Journal::start(dir.path(), "ornek", &j, &plan, None).unwrap();
    let cancel = AtomicBool::new(true);
    let rep = apply_plan_cancellable(&c, &plan, &mut jr, 2, None, &cancel)
        .await
        .unwrap();
    assert_eq!((rep.ok, rep.failed), (0, 2));
    assert!(rep.results.iter().all(|r| r.message == CANCELLED_MSG));
    assert!(fake.log().iter().all(|(m, ..)| m == "GET"));
    assert!(load_run_changes(dir.path(), &jr.run_id).unwrap().is_empty());
    let s = journal::load_run_summary(dir.path(), &jr.run_id).unwrap();
    assert!(s.finished_at.is_some());
}

#[tokio::test]
async fn corrupt_middle_line_does_not_block_rollback() {
    let fake = Fake::default();
    ornek_zone(&fake, "z1", "a.com");
    ornek_zone(&fake, "z2", "b.com");
    let (_srv, c) = start(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let (_, rep, run) = plan_and_apply(&c, &dmarc_job(""), dir.path(), 1).await;
    assert_eq!(rep.ok, 2);
    // Ortaya bozuk satir sok
    let p = dir.path().join("runs").join(&run).join("changes.jsonl");
    let text = std::fs::read_to_string(&p).unwrap();
    let mut lines: Vec<&str> = text.lines().collect();
    lines.insert(2, "{\"yarim\":");
    std::fs::write(&p, lines.join("\n") + "\n").unwrap();
    let (entries, bad) = journal::load_run_changes_lenient(dir.path(), &run).unwrap();
    assert_eq!(bad, vec![3]);
    assert_eq!(entries.len(), 4);
    let rb = build_rollback_plan(&c, dir.path(), &run, "ornek")
        .await
        .unwrap();
    assert_eq!(rb.selected_changes().count(), 2);
}

#[test]
fn delete_log_line_depends_on_phase() {
    let before = DnsRecord {
        id: "d1".into(),
        record_type: "TXT".into(),
        name: "_dmarc.a.com".into(),
        content: "\"v=DMARC1; p=reject\"".into(),
        ttl: 1,
        proxied: None,
        priority: None,
        comment: None,
        extra: Default::default(),
    };
    let mk = |phase| ChangeEntry {
        ts: chrono::Utc::now(),
        run_id: "r".into(),
        profile: "p".into(),
        job_name: "j".into(),
        zone_id: "z".into(),
        zone_name: "a.com".into(),
        kind: ItemKind::Delete,
        phase,
        record_id: Some("d1".into()),
        before: Some(before.clone()),
        requested: None::<RecordPayload>,
        after: None,
        message: String::new(),
    };
    assert!(journal::format_log_line(&mk(Phase::Done)).contains("-> (silindi)"));
    assert!(journal::format_log_line(&mk(Phase::Intent)).contains("-> (silinecek)"));
    assert!(journal::format_log_line(&mk(Phase::Failed)).contains("-> (silinemedi)"));
}

// ---------------------------------------------------------------- motor v2: kurallar (e2e)

const RULES_JOB: &str = r#"
name = "cok-kurallı"
account = "ornek"

[[rules]]
name = "A taşı"
[[rules.actions]]
kind = "replace"
type = "A"
name = "*"
select = { mode = "exact", value = "203.0.113.10" }
content = "198.51.100.20"

[[rules]]
name = "işaretle"
[[rules.conditions]]
type = "A"
name = "*"
content = { mode = "exact", value = "203.0.113.10" }
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "{match.sub}"
content = "eski-ip={match.content}"
select = { mode = "prefix", value = "eski-ip=" }
for_each = 1

[[rules]]
name = "DMARC yoksa"
[[rules.conditions]]
type = "TXT"
name = "_dmarc"
quantifier = "none"
content = { mode = "prefix", value = "v=DMARC1" }
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "v=DMARC1; p=none; rua=mailto:d@{zone}"
select = { mode = "prefix", value = "v=DMARC1" }

[[rules]]
name = "kapalı"
enabled = false
[[rules.actions]]
kind = "delete"
type = "A"
name = "*"
select = { mode = "exact", value = "5.5.5.5" }
"#;

/// Fake'teki kayitlarin (tip, isim, normalize icerik) kumesi.
fn snapshot(fake: &Fake, zone: &str) -> Vec<(String, String, String)> {
    let mut v: Vec<(String, String, String)> = fake
        .records(zone)
        .iter()
        .map(|r| {
            let t = r["type"].as_str().unwrap().to_string();
            let c = normalize_content(&t, r["content"].as_str().unwrap());
            (t, r["name"].as_str().unwrap().to_string(), c)
        })
        .collect();
    v.sort();
    v
}

#[tokio::test]
async fn multi_rule_job_plan_apply_rollback() {
    let fake = Fake::default();
    fake.add_zone("z1", "a.com");
    fake.add_zone("z2", "b.com");
    fake.add("z1", rec("a1", "A", "a.com", "203.0.113.10"));
    fake.add("z1", rec("a2", "A", "www.a.com", "203.0.113.10"));
    fake.add("z1", rec("a3", "A", "api.a.com", "9.9.9.9"));
    fake.add("z2", rec("b1", "A", "b.com", "5.5.5.5"));
    fake.add(
        "z2",
        rec("b2", "TXT", "_dmarc.b.com", "\"v=DMARC1; p=reject\""),
    );
    let (_srv, c) = start(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let before_a = snapshot(&fake, "z1");
    let before_b = snapshot(&fake, "z2");

    let j = job(RULES_JOB);
    assert_eq!(j.rules.len(), 4);
    let plan = build_plan(&c, &j, "ornek", 2, None).await.unwrap();
    let got: Vec<(&str, ItemKind, Option<usize>)> = plan
        .items
        .iter()
        .map(|i| (i.zone_name.as_str(), i.kind, i.rule_index))
        .collect();
    assert_eq!(
        got,
        [
            ("a.com", ItemKind::Update, Some(0)),
            ("a.com", ItemKind::Update, Some(0)),
            ("a.com", ItemKind::Create, Some(1)),
            ("a.com", ItemKind::Create, Some(1)),
            ("a.com", ItemKind::Create, Some(2)),
            ("b.com", ItemKind::Skip, Some(0)),
        ],
        "{:#?}",
        plan.items
    );
    assert!(plan.items[2].note.starts_with("Kural 2 'işaretle' — "));
    let za = &plan.zones[0];
    assert!(za.matched);
    assert_eq!(za.details.len(), 4, "{:?}", za.details);
    assert!(za.details[3].contains("KAPALI"));
    // b.com: sadece kosulsuz kural 1 "eslesti" (degistirilecek kayit yok -> Skip)
    assert!(plan.zones[1].matched);
    assert!(plan.zones[1].details[2].starts_with("Kural 3 'DMARC yoksa': HAYIR"));
    assert_eq!(plan.selected_changes().count(), 5);

    // ---- apply
    let mut jr = Journal::start(dir.path(), "ornek", &j, &plan, None).unwrap();
    let run = jr.run_id.clone();
    let rep = apply_plan(&c, &plan, &mut jr, 3, None).await.unwrap();
    assert_eq!((rep.ok, rep.failed), (5, 0), "{:#?}", rep.results);
    let after = snapshot(&fake, "z1");
    for want in [
        ("A", "a.com", "198.51.100.20"),
        ("A", "www.a.com", "198.51.100.20"),
        ("A", "api.a.com", "9.9.9.9"),
        ("TXT", "a.com", "eski-ip=203.0.113.10"),
        ("TXT", "www.a.com", "eski-ip=203.0.113.10"),
        (
            "TXT",
            "_dmarc.a.com",
            "v=DMARC1; p=none; rua=mailto:d@a.com",
        ),
    ] {
        let w = (want.0.to_string(), want.1.to_string(), want.2.to_string());
        assert!(after.contains(&w), "{w:?} yok: {after:?}");
    }
    assert_eq!(after.len(), 6);
    assert_eq!(snapshot(&fake, "z2"), before_b, "b.com degismemeli");
    // journal mesajlari kural etiketini tasir; job.toml [[rules]] bicimindedir
    let entries = load_run_changes(dir.path(), &run).unwrap();
    assert_eq!(entries.len(), 10);
    assert!(entries
        .iter()
        .any(|e| e.message.contains("Kural 3 'DMARC yoksa'")));
    let saved =
        std::fs::read_to_string(dir.path().join("runs").join(&run).join("job.toml")).unwrap();
    assert!(saved.contains("[[rules]]"), "{saved}");
    let saved_job: Job = toml::from_str(&saved).unwrap();
    assert_eq!(saved_job.rules.len(), 4);
    let saved_plan = journal::load_run_plan(dir.path(), &run).unwrap();
    assert_eq!(saved_plan.items[4].rule_index, Some(2));

    // ---- rollback
    let rb = build_rollback_plan(&c, dir.path(), &run, "ornek")
        .await
        .unwrap();
    let mut rk: Vec<ItemKind> = rb.items.iter().map(|i| i.kind).collect();
    rk.sort_by_key(|k| format!("{k:?}"));
    assert_eq!(
        rk,
        [
            ItemKind::Delete,
            ItemKind::Delete,
            ItemKind::Delete,
            ItemKind::Update,
            ItemKind::Update
        ]
    );
    assert!(rb.items.iter().all(|i| i.rule_index.is_none()));
    let mut rbj = Journal::start(dir.path(), "ornek", &j, &rb, Some(&run)).unwrap();
    let rr = apply_plan(&c, &rb, &mut rbj, 2, None).await.unwrap();
    assert_eq!((rr.ok, rr.failed), (5, 0), "{:#?}", rr.results);
    assert_eq!(
        snapshot(&fake, "z1"),
        before_a,
        "rollback ilk duruma dondurmeli"
    );
    assert_eq!(snapshot(&fake, "z2"), before_b);
}

#[tokio::test]
async fn create_precheck_uses_rendered_select_from_plan_item() {
    // select'te {zone}: job.toml'daki ham select ("site={zone}") eslesmez, kalemdeki
    // render edilmis select ("site=a.com") eslesir -> cift kayit uretilmez.
    let fake = Fake::default();
    fake.add_zone("z1", "a.com");
    let (_srv, c) = start(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let j = job(r#"
name = "site"
account = "ornek"
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "@"
content = "site={zone} ok"
select = { mode = "prefix", value = "site={zone}" }
"#);
    let plan = build_plan(&c, &j, "ornek", 1, None).await.unwrap();
    assert_eq!(plan.items[0].kind, ItemKind::Create);
    assert_eq!(plan.items[0].select.as_ref().unwrap().value, "site=a.com");
    fake.add("z1", rec("s1", "TXT", "a.com", "\"site=a.com baska\""));
    let mut jr = Journal::start(dir.path(), "ornek", &j, &plan, None).unwrap();
    let rep = apply_plan(&c, &plan, &mut jr, 1, None).await.unwrap();
    assert_eq!(rep.failed, 1);
    assert!(
        rep.results[0].message.contains("secime"),
        "{}",
        rep.results[0].message
    );
    assert_eq!(fake.records("z1").len(), 1);
}

#[tokio::test]
async fn old_plan_items_without_select_fall_back_to_job_toml() {
    // Eski plan kalemi (rule_index/select yok): run'in job.toml'undaki select kullanilir.
    let fake = Fake::default();
    fake.add_zone("z1", "a.com");
    let (_srv, c) = start(&fake).await;
    let dir = tempfile::tempdir().unwrap();
    let j = job(r#"
name = "gsv"
account = "ornek"
[[actions]]
kind = "upsert"
type = "TXT"
name = "@"
content = "google-site-verification=ABC"
select = { mode = "prefix", value = "google-site-verification=" }
"#);
    let mut plan = build_plan(&c, &j, "ornek", 1, None).await.unwrap();
    for it in plan.items.iter_mut() {
        it.select = None;
        it.rule_index = None;
    }
    fake.add(
        "z1",
        rec("g1", "TXT", "a.com", "\"google-site-verification=XYZ\""),
    );
    let mut jr = Journal::start(dir.path(), "ornek", &j, &plan, None).unwrap();
    let rep = apply_plan(&c, &plan, &mut jr, 1, None).await.unwrap();
    assert_eq!(rep.failed, 1);
    assert!(rep.results[0].message.contains("secime"));
    assert_eq!(fake.records("z1").len(), 1);
}
