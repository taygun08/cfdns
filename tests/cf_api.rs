//! CfClient entegrasyon testleri (wiremock).

use std::time::Duration;

use cfdns::cf::{CfClient, CfError, RecordQuery};
use cfdns::config::Auth;
use cfdns::model::RecordPayload;
use serde_json::{json, Value};
use wiremock::matchers::{body_json, header, method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TOKEN: &str = "cok-gizli-token-123";

fn client(server: &MockServer) -> CfClient {
    CfClient::with_base_url(Auth::Token(TOKEN.into()), &server.uri())
        .unwrap()
        .with_retry_base(Duration::from_millis(1))
}

fn ok(result: Value) -> Value {
    json!({"success": true, "errors": [], "messages": [], "result": result})
}

fn ok_paged(result: Value, page: u32, total_pages: u32) -> Value {
    let count = result.as_array().map(|a| a.len()).unwrap_or(0);
    json!({
        "success": true, "errors": [], "messages": [], "result": result,
        "result_info": {"page": page, "per_page": 50, "total_pages": total_pages, "count": count, "total_count": 99}
    })
}

fn rec(id: &str, t: &str, name: &str, content: &str) -> Value {
    json!({"id": id, "type": t, "name": name, "content": content, "ttl": 1, "proxied": false, "zone_id": "z1"})
}

#[tokio::test]
async fn zones_paginated_with_account_filter() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/zones"))
        .and(query_param("page", "1"))
        .and(query_param("per_page", "50"))
        .and(query_param("account.id", "acc1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_paged(
            json!([{"id": "z1", "name": "a.com", "status": "active", "account": {"id": "acc1", "name": "Ornek"}}]),
            1,
            2,
        )))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/zones"))
        .and(query_param("page", "2"))
        .and(query_param("account.id", "acc1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_paged(
            json!([{"id": "z2", "name": "b.com", "status": "active"}]),
            2,
            2,
        )))
        .expect(1)
        .mount(&server)
        .await;

    let zones = client(&server).list_zones(Some("acc1")).await.unwrap();
    assert_eq!(zones.len(), 2);
    assert_eq!(zones[0].name, "a.com");
    assert_eq!(zones[0].account.as_ref().unwrap().id, "acc1");
    assert_eq!(zones[1].id, "z2");
}

#[tokio::test]
async fn zones_without_account_has_no_filter() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/zones"))
        .and(query_param_is_missing("account.id"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_paged(json!([]), 1, 0)))
        .expect(1)
        .mount(&server)
        .await;
    let zones = client(&server).list_zones(None).await.unwrap();
    assert!(zones.is_empty());
}

#[tokio::test]
async fn dns_records_paginated_with_filters() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/zones/z1/dns_records"))
        .and(query_param("page", "1"))
        .and(query_param("per_page", "1000"))
        .and(query_param("type", "TXT"))
        .and(query_param("name", "_dmarc.a.com"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_paged(
            json!([rec("r1", "TXT", "_dmarc.a.com", "\"v=DMARC1; p=reject\"")]),
            1,
            2,
        )))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/zones/z1/dns_records"))
        .and(query_param("page", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_paged(
            json!([rec("r2", "TXT", "_dmarc.a.com", "other")]),
            2,
            2,
        )))
        .expect(1)
        .mount(&server)
        .await;

    let q = RecordQuery {
        record_type: Some("txt".into()),
        name: Some("_dmarc.a.com".into()),
    };
    let recs = client(&server).list_dns_records("z1", &q).await.unwrap();
    assert_eq!(recs.len(), 2);
    assert_eq!(recs[0].id, "r1");
    assert_eq!(recs[1].content, "other");
    // bilinmeyen alanlar extra'da korunur
    assert_eq!(recs[0].extra.get("zone_id"), Some(&json!("z1")));
}

#[tokio::test]
async fn success_false_is_api_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/accounts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "success": false,
            "errors": [{"code": 9109, "message": "Invalid access token"}, {"code": 6003, "message": "Invalid request headers"}],
            "messages": [], "result": null
        })))
        .mount(&server)
        .await;
    let err = client(&server).list_accounts().await.unwrap_err();
    match &err {
        CfError::Api { status, messages } => {
            assert_eq!(*status, 200);
            assert_eq!(
                messages,
                "9109: Invalid access token; 6003: Invalid request headers"
            );
        }
        e => panic!("Api hatasi beklenirdi: {e:?}"),
    }
    let s = format!("{err} {err:?}");
    assert!(!s.contains(TOKEN));
}

#[tokio::test]
async fn http_400_with_errors_is_api_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/zones/z1/dns_records"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "success": false, "errors": [{"code": 81057, "message": "Record already exists."}], "messages": [], "result": null
        })))
        .expect(1)
        .mount(&server)
        .await;
    let p = payload();
    let err = client(&server)
        .create_dns_record("z1", &p)
        .await
        .unwrap_err();
    match err {
        CfError::Api { status, messages } => {
            assert_eq!(status, 400);
            assert!(messages.contains("81057"));
        }
        e => panic!("Api hatasi beklenirdi: {e:?}"),
    }
}

#[tokio::test]
async fn retry_after_429_then_success() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/accounts"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/accounts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok_paged(
            json!([{"id": "a1", "name": "Ornek Hesap"}]),
            1,
            1,
        )))
        .expect(1)
        .mount(&server)
        .await;
    let accs = client(&server).list_accounts().await.unwrap();
    assert_eq!(accs.len(), 1);
    assert_eq!(accs[0].name, "Ornek Hesap");
}

#[tokio::test]
async fn post_retried_on_429() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/zones/z1/dns_records"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/zones/z1/dns_records"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok(rec(
            "new1",
            "TXT",
            "_dmarc.a.com",
            "\"v=DMARC1\"",
        ))))
        .expect(1)
        .mount(&server)
        .await;
    let r = client(&server)
        .create_dns_record("z1", &payload())
        .await
        .unwrap();
    assert_eq!(r.id, "new1");
}

#[tokio::test]
async fn post_not_retried_on_500() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/zones/z1/dns_records"))
        .respond_with(ResponseTemplate::new(500).set_body_string("internal"))
        .expect(1)
        .mount(&server)
        .await;
    let err = client(&server)
        .create_dns_record("z1", &payload())
        .await
        .unwrap_err();
    match err {
        CfError::Api { status, .. } => assert_eq!(status, 500),
        e => panic!("Api hatasi beklenirdi: {e:?}"),
    }
    // drop sirasinda expect(1) dogrulanir; acikca da kontrol et
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn get_retried_500_then_200() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/zones/z1/dns_records/r1"))
        .respond_with(ResponseTemplate::new(500))
        .up_to_n_times(2)
        .expect(2)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/zones/z1/dns_records/r1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok(rec(
            "r1",
            "MX",
            "a.com",
            "mail.example.net",
        ))))
        .expect(1)
        .mount(&server)
        .await;
    let r = client(&server)
        .get_dns_record("z1", "r1")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r.content, "mail.example.net");
}

#[tokio::test]
async fn get_gives_up_after_max_attempts() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/accounts"))
        .respond_with(ResponseTemplate::new(503))
        .expect(5)
        .mount(&server)
        .await;
    let err = client(&server).list_accounts().await.unwrap_err();
    assert!(matches!(err, CfError::Api { status: 503, .. }));
}

#[tokio::test]
async fn get_record_404_is_none() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/zones/z1/dns_records/yok"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({
            "success": false, "errors": [{"code": 81044, "message": "Record does not exist."}], "messages": [], "result": null
        })))
        .expect(1)
        .mount(&server)
        .await;
    let r = client(&server).get_dns_record("z1", "yok").await.unwrap();
    assert!(r.is_none());
}

#[tokio::test]
async fn get_record_code_81044_is_none() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/zones/z1/dns_records/yok"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "success": false, "errors": [{"code": 81044, "message": "Record does not exist."}], "messages": [], "result": null
        })))
        .mount(&server)
        .await;
    assert!(client(&server)
        .get_dns_record("z1", "yok")
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn bearer_auth_header_and_verify() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/user/tokens/verify"))
        .and(header("authorization", format!("Bearer {TOKEN}").as_str()))
        .and(header(
            "user-agent",
            concat!("cfdns/", env!("CARGO_PKG_VERSION")),
        ))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(ok(json!({"id": "t1", "status": "active"}))),
        )
        .expect(1)
        .mount(&server)
        .await;
    let c = client(&server);
    assert_eq!(c.verify().await.unwrap(), "active");
    assert!(!format!("{c:?}").contains(TOKEN));
}

#[tokio::test]
async fn global_key_headers_and_verify() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/user"))
        .and(header("x-auth-email", "ops@example.com"))
        .and(header("x-auth-key", "globalkey42"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(ok(json!({"id": "u1", "email": "ops@example.com"}))),
        )
        .expect(1)
        .mount(&server)
        .await;
    let c = CfClient::with_base_url(
        Auth::GlobalKey {
            email: "ops@example.com".into(),
            key: "globalkey42".into(),
        },
        &server.uri(),
    )
    .unwrap();
    assert_eq!(c.verify().await.unwrap(), "active");
    assert!(server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .all(|r| !r.headers.contains_key("authorization")));
}

#[tokio::test]
async fn verify_invalid_token_error_has_no_token() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/user/tokens/verify"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "success": false, "errors": [{"code": 1000, "message": "Invalid API Token"}], "messages": [], "result": null
        })))
        .mount(&server)
        .await;
    let err = client(&server).verify().await.unwrap_err();
    assert!(matches!(err, CfError::Api { status: 401, .. }));
    assert!(!format!("{err} {err:?}").contains(TOKEN));
}

fn payload() -> RecordPayload {
    RecordPayload {
        record_type: "TXT".into(),
        name: "_dmarc.a.com".into(),
        content: "\"v=DMARC1; p=none; sp=none; adkim=r; aspf=r\"".into(),
        ttl: 1,
        proxied: None,
        priority: None,
        comment: Some("cfdns".into()),
    }
}

#[tokio::test]
async fn patch_sends_payload_body() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/zones/z1/dns_records/r1"))
        .and(body_json(json!({
            "type": "TXT",
            "name": "_dmarc.a.com",
            "content": "\"v=DMARC1; p=none; sp=none; adkim=r; aspf=r\"",
            "ttl": 1,
            "comment": "cfdns"
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok(rec(
            "r1",
            "TXT",
            "_dmarc.a.com",
            "\"v=DMARC1; p=none; sp=none; adkim=r; aspf=r\"",
        ))))
        .expect(1)
        .mount(&server)
        .await;
    let r = client(&server)
        .update_dns_record("z1", "r1", &payload())
        .await
        .unwrap();
    assert_eq!(r.id, "r1");
}

#[tokio::test]
async fn delete_record_ok() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/zones/z1/dns_records/r1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok(json!({"id": "r1"}))))
        .expect(1)
        .mount(&server)
        .await;
    client(&server).delete_dns_record("z1", "r1").await.unwrap();
}

#[tokio::test]
async fn new_uses_env_base_url() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/user/tokens/verify"))
        .respond_with(ResponseTemplate::new(200).set_body_json(ok(json!({"status": "active"}))))
        .expect(1)
        .mount(&server)
        .await;
    // Bu test dosyasinda CFDNS_API_BASE'i okuyan baska test yok.
    std::env::set_var("CFDNS_API_BASE", server.uri());
    let c = CfClient::new(Auth::Token(TOKEN.into())).unwrap();
    std::env::remove_var("CFDNS_API_BASE");
    assert_eq!(c.base_url(), server.uri());
    assert_eq!(c.verify().await.unwrap(), "active");
}
