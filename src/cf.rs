//! Cloudflare API v4 istemcisi.
//!
//! - Butun liste uclari sayfalanir (`result_info.total_pages`).
//! - 429 ve 5xx yanitlarinda ustel geri cekilme ile yeniden dener (Retry-After'a uyar).
//!   POST (create) sadece 429'da tekrar denenir: 5xx/baglanti hatasinda cift kayit riski var.
//! - `success: false` yanitlari `CfError::Api` olarak, `errors[]` mesajlariyla doner.
//! - Token hicbir hata mesajinda / Debug ciktisinda yer almaz.

use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, RETRY_AFTER, USER_AGENT};
use reqwest::Method;
use serde::de::DeserializeOwned;
use serde::Deserialize;

use crate::config::Auth;
use crate::model::{Account, DnsRecord, RecordPayload, Zone};

pub const DEFAULT_BASE_URL: &str = "https://api.cloudflare.com/client/v4";

/// Base URL override ortam degiskeni (test/smoke icin).
pub const API_BASE_ENV: &str = "CFDNS_API_BASE";

/// Istek basina toplam deneme sayisi (ilk deneme dahil).
pub const MAX_ATTEMPTS: u32 = 5;
/// Ustel geri cekilme tabani (varsayilan).
pub const DEFAULT_RETRY_BASE: Duration = Duration::from_millis(500);
/// Geri cekilme ust siniri.
const MAX_BACKOFF: Duration = Duration::from_secs(8);
/// Retry-After ust siniri. Cloudflare global limit asiminda 5 dk blok uygular
/// (retry-after <= 300); blok bitmeden tum denemelerin tukenmemesi icin 310 sn.
pub const MAX_RETRY_AFTER: Duration = Duration::from_secs(310);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

const ZONES_PER_PAGE: u32 = 50;
const ACCOUNTS_PER_PAGE: u32 = 50;
const RECORDS_PER_PAGE: u32 = 1000;
/// Sonsuz donguye karsi sayfa ust siniri.
const MAX_PAGES: u32 = 10_000;
/// Cloudflare "record not found" hata kodu.
const CODE_RECORD_NOT_FOUND: i64 = 81044;

#[derive(Debug, thiserror::Error)]
pub enum CfError {
    #[error("Cloudflare API hatasi (HTTP {status}): {messages}")]
    Api { status: u16, messages: String },
    #[error("HTTP hatasi: {0}")]
    Http(#[from] reqwest::Error),
    #[error("yanit cozumlenemedi: {0}")]
    Decode(String),
}

pub type CfResult<T> = Result<T, CfError>;

/// Kayit listeleme filtresi. Bos alanlar filtre uygulanmaz demektir.
#[derive(Debug, Clone, Default)]
pub struct RecordQuery {
    pub record_type: Option<String>,
    /// Tam FQDN eslesmesi.
    pub name: Option<String>,
}

#[derive(Clone)]
pub struct CfClient {
    inner: Arc<Inner>,
}

#[derive(Clone)]
struct Inner {
    /// Auth basliklari default header olarak (sensitive) gomulu.
    http: reqwest::Client,
    base_url: String,
    kind: AuthKind,
    retry_base: Duration,
    max_attempts: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AuthKind {
    Token,
    GlobalKey,
}

impl std::fmt::Debug for CfClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CfClient")
            .field("base_url", &self.inner.base_url)
            .finish_non_exhaustive()
    }
}

// --- Yanit zarfi ---

#[derive(Debug, Deserialize)]
struct Envelope {
    #[serde(default)]
    success: Option<bool>,
    #[serde(default)]
    errors: Vec<ApiMessage>,
    #[serde(default)]
    result: serde_json::Value,
    #[serde(default)]
    result_info: Option<ResultInfo>,
}

#[derive(Debug, Deserialize)]
struct ApiMessage {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    message: String,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct ResultInfo {
    #[serde(default)]
    page: Option<u32>,
    #[serde(default)]
    per_page: Option<u32>,
    #[serde(default)]
    total_pages: Option<u32>,
    #[serde(default)]
    count: Option<u32>,
    #[serde(default)]
    total_count: Option<u64>,
}

/// Ham HTTP yaniti (retry sonrasi son yanit).
struct Raw {
    status: u16,
    body: String,
    /// Bu yanit kacinci denemede alindi (1 = ilk).
    attempts: u32,
}

impl Raw {
    /// Zarfi cozer; HTTP>=400 veya success=false ise `CfError::Api`.
    fn envelope(&self) -> CfResult<Envelope> {
        match serde_json::from_str::<Envelope>(&self.body) {
            Ok(env) => {
                if self.status >= 400 || env.success == Some(false) {
                    Err(CfError::Api {
                        status: self.status,
                        messages: format_errors(&env.errors, self.status),
                    })
                } else {
                    Ok(env)
                }
            }
            Err(e) => {
                if self.status >= 400 {
                    Err(CfError::Api {
                        status: self.status,
                        messages: body_snippet(&self.body, self.status),
                    })
                } else {
                    Err(CfError::Decode(format!("JSON zarfi okunamadi: {e}")))
                }
            }
        }
    }

    fn has_error_code(&self, code: i64) -> bool {
        serde_json::from_str::<Envelope>(&self.body)
            .map(|env| env.errors.iter().any(|m| m.code == Some(code)))
            .unwrap_or(false)
    }
}

fn format_errors(errors: &[ApiMessage], status: u16) -> String {
    if errors.is_empty() {
        return format!("HTTP {status} (hata ayrintisi yok)");
    }
    errors
        .iter()
        .map(|m| match m.code {
            Some(c) => format!("{c}: {}", m.message),
            None => m.message.clone(),
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn body_snippet(body: &str, status: u16) -> String {
    let b = body.trim();
    if b.is_empty() {
        return format!("HTTP {status} (bos yanit)");
    }
    let snip: String = b.chars().take(200).collect();
    if snip.len() < b.len() {
        format!("{snip}...")
    } else {
        snip
    }
}

fn decode<T: DeserializeOwned>(v: serde_json::Value, what: &str) -> CfResult<T> {
    serde_json::from_value(v).map_err(|e| CfError::Decode(format!("{what}: {e}")))
}

/// Retry-After (saniye) basligi. HTTP-date bicimi desteklenmez (geri cekilmeye duser).
fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let v = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    let secs: f64 = v.parse().ok()?;
    if !secs.is_finite() || secs < 0.0 {
        return None;
    }
    Some(Duration::from_secs_f64(secs).min(MAX_RETRY_AFTER))
}

fn auth_headers(auth: &Auth) -> CfResult<(HeaderMap, AuthKind)> {
    let bad = || CfError::Api {
        status: 0,
        messages: "kimlik bilgisi gecersiz karakter iceriyor (token/anahtar kontrol edin)".into(),
    };
    let mut h = HeaderMap::new();
    let kind = match auth {
        Auth::Token(t) => {
            let mut v =
                HeaderValue::from_str(&format!("Bearer {}", t.trim())).map_err(|_| bad())?;
            v.set_sensitive(true);
            h.insert(AUTHORIZATION, v);
            AuthKind::Token
        }
        Auth::GlobalKey { email, key } => {
            let e = HeaderValue::from_str(email.trim()).map_err(|_| bad())?;
            let mut k = HeaderValue::from_str(key.trim()).map_err(|_| bad())?;
            k.set_sensitive(true);
            h.insert("X-Auth-Email", e);
            h.insert("X-Auth-Key", k);
            AuthKind::GlobalKey
        }
    };
    h.insert(
        USER_AGENT,
        HeaderValue::from_static(concat!("cfdns/", env!("CARGO_PKG_VERSION"))),
    );
    Ok((h, kind))
}

/// `CFDNS_API_BASE` ayarliysa (ve resmi adresten farkliysa) degeri.
/// CLI/TUI bunu kullaniciya uyari olarak gosterir. Birim testlerinde her zaman None
/// (ekran goruntuleri ortamdan bagimsiz kalsin); istemcinin adres secimi etkilenmez.
pub fn api_base_override() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    let b = std::env::var(API_BASE_ENV).ok()?;
    let b = b.trim().trim_end_matches('/');
    (!b.is_empty() && b != DEFAULT_BASE_URL).then(|| b.to_string())
}

/// Override adresi guvenli mi? `https://` her zaman; `http://` sadece loopback icin.
pub fn check_base_url(base: &str) -> Result<(), String> {
    let b = base.trim();
    let lower = b.to_ascii_lowercase();
    if lower.starts_with("https://") {
        return Ok(());
    }
    let Some(rest) = lower.strip_prefix("http://") else {
        return Err(format!(
            "{API_BASE_ENV} gecersiz: '{b}' (https:// ya da loopback icin http:// olmali)"
        ));
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    let loopback = host == "localhost"
        || host == "::1"
        || host
            .parse::<std::net::Ipv4Addr>()
            .is_ok_and(|ip| ip.is_loopback());
    if loopback {
        Ok(())
    } else {
        Err(format!(
            "{API_BASE_ENV}='{b}' reddedildi: kimlik bilgisi sifresiz HTTP ile sadece loopback adrese gonderilebilir"
        ))
    }
}

/// Token durum metni etkin mi? (`/tokens/verify` -> "active")
pub fn is_active_status(s: &str) -> bool {
    s.trim().eq_ignore_ascii_case("active")
}

impl CfClient {
    /// `CFDNS_API_BASE` ayarliysa onu, degilse resmi API adresini kullanir.
    /// Override `http://` ise sadece loopback adrese izin verilir (token sizmasin).
    pub fn new(auth: Auth) -> CfResult<Self> {
        match std::env::var(API_BASE_ENV) {
            Ok(b) if !b.trim().is_empty() => {
                check_base_url(&b).map_err(|m| CfError::Api {
                    status: 0,
                    messages: m,
                })?;
                Self::with_base_url(auth, b.trim())
            }
            _ => Self::with_base_url(auth, DEFAULT_BASE_URL),
        }
    }

    /// Testlerde wiremock adresi verilir.
    pub fn with_base_url(auth: Auth, base_url: &str) -> CfResult<Self> {
        let (headers, kind) = auth_headers(&auth)?;
        let http = reqwest::Client::builder()
            .default_headers(headers)
            .timeout(REQUEST_TIMEOUT)
            .connect_timeout(CONNECT_TIMEOUT)
            .build()?;
        Ok(CfClient {
            inner: Arc::new(Inner {
                http,
                base_url: base_url.trim_end_matches('/').to_string(),
                kind,
                retry_base: DEFAULT_RETRY_BASE,
                max_attempts: MAX_ATTEMPTS,
            }),
        })
    }

    /// Ustel geri cekilme tabanini degistirir (testlerde kisa tutmak icin).
    pub fn with_retry_base(self, base: Duration) -> Self {
        let mut inner = Arc::unwrap_or_clone(self.inner);
        inner.retry_base = base;
        CfClient {
            inner: Arc::new(inner),
        }
    }

    /// Kullanilan base URL.
    pub fn base_url(&self) -> &str {
        &self.inner.base_url
    }

    fn backoff(&self, attempt: u32) -> Duration {
        // attempt 1'den baslar: base, 2*base, 4*base, ...
        let factor = 1u32 << (attempt.saturating_sub(1)).min(16);
        self.inner
            .retry_base
            .saturating_mul(factor)
            .min(MAX_BACKOFF)
    }

    /// Istegi retry politikasiyla gonderir; son yaniti ham olarak dondurur.
    async fn execute(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<&serde_json::Value>,
    ) -> CfResult<Raw> {
        let url = format!("{}{}", self.inner.base_url, path);
        // POST idempotent degil: sadece 429'da tekrar.
        let retry_5xx_and_io = method != Method::POST;
        let max = self.inner.max_attempts.max(1);
        let mut attempt = 0u32;
        loop {
            attempt += 1;
            let mut req = self.inner.http.request(method.clone(), &url);
            if !query.is_empty() {
                req = req.query(query);
            }
            if let Some(b) = body {
                req = req.json(b);
            }
            let resp = match req.send().await {
                Ok(r) => r,
                Err(e) => {
                    if retry_5xx_and_io && attempt < max {
                        tokio::time::sleep(self.backoff(attempt)).await;
                        continue;
                    }
                    return Err(CfError::Http(e));
                }
            };
            let status = resp.status().as_u16();
            let retryable = status == 429 || (retry_5xx_and_io && status >= 500);
            if retryable && attempt < max {
                let wait = retry_after(resp.headers()).unwrap_or_else(|| self.backoff(attempt));
                drop(resp);
                tokio::time::sleep(wait).await;
                continue;
            }
            match resp.text().await {
                Ok(body) => {
                    return Ok(Raw {
                        status,
                        body,
                        attempts: attempt,
                    })
                }
                Err(e) => {
                    if retry_5xx_and_io && attempt < max {
                        tokio::time::sleep(self.backoff(attempt)).await;
                        continue;
                    }
                    return Err(CfError::Http(e));
                }
            }
        }
    }

    async fn call<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<&serde_json::Value>,
    ) -> CfResult<T> {
        let raw = self.execute(method, path, query, body).await?;
        let env = raw.envelope()?;
        decode(env.result, path)
    }

    /// Sayfali GET: `page` 1'den `result_info.total_pages`'e kadar.
    async fn get_paged<T: DeserializeOwned>(
        &self,
        path: &str,
        base_query: &[(&str, String)],
        per_page: u32,
    ) -> CfResult<Vec<T>> {
        let mut out = Vec::new();
        let mut page = 1u32;
        loop {
            let mut q: Vec<(&str, String)> = base_query.to_vec();
            q.push(("page", page.to_string()));
            q.push(("per_page", per_page.to_string()));
            let raw = self.execute(Method::GET, path, &q, None).await?;
            let env = raw.envelope()?;
            let items: Vec<T> = decode(env.result, path)?;
            let got = items.len();
            out.extend(items);
            let total_pages = env
                .result_info
                .as_ref()
                .and_then(|i| i.total_pages)
                .unwrap_or(1);
            if page >= total_pages || got == 0 || page >= MAX_PAGES {
                break;
            }
            page += 1;
        }
        Ok(out)
    }

    /// Token dogrulama: token ise `GET /user/tokens/verify`, global key ise `GET /user`.
    /// Donus: insan-okur durum metni (orn. "active").
    pub async fn verify(&self) -> CfResult<String> {
        match self.inner.kind {
            AuthKind::Token => {
                let v: serde_json::Value = self
                    .call(Method::GET, "/user/tokens/verify", &[], None)
                    .await?;
                Ok(v.get("status")
                    .and_then(|s| s.as_str())
                    .unwrap_or("bilinmiyor")
                    .to_string())
            }
            AuthKind::GlobalKey => {
                let _: serde_json::Value = self.call(Method::GET, "/user", &[], None).await?;
                Ok("active".to_string())
            }
        }
    }

    /// Hesap sahipli (account-owned) token dogrulamasi:
    /// `GET /accounts/{account_id}/tokens/verify`.
    pub async fn verify_account(&self, account_id: &str) -> CfResult<String> {
        let v: serde_json::Value = self
            .call(
                Method::GET,
                &format!("/accounts/{account_id}/tokens/verify"),
                &[],
                None,
            )
            .await?;
        Ok(v.get("status")
            .and_then(|s| s.as_str())
            .unwrap_or("bilinmiyor")
            .to_string())
    }

    /// Profil dogrulamasi: once kullanici token'i olarak (`verify`), API hatasi
    /// alinir ve `account_id` biliniyorsa hesap token'i olarak (`verify_account`) dener.
    pub async fn verify_with_account(&self, account_id: Option<&str>) -> CfResult<String> {
        self.verify_with_account_via(account_id)
            .await
            .map(|(s, _)| s)
    }

    /// `verify_with_account` + hangi uc noktanin basarili oldugu: `true` = hesap token'i
    /// (`/accounts/{id}/tokens/verify`), `false` = kullanici token'i (`/user/tokens/verify`).
    pub async fn verify_with_account_via(
        &self,
        account_id: Option<&str>,
    ) -> CfResult<(String, bool)> {
        let first = self.verify().await;
        let acc = account_id.map(str::trim).filter(|a| !a.is_empty());
        match (first, acc) {
            (Err(CfError::Api { status, messages }), Some(acc))
                if self.inner.kind == AuthKind::Token =>
            {
                match self.verify_account(acc).await {
                    Ok(s) => Ok((s, true)),
                    Err(e2) => Err(CfError::Api {
                        status,
                        messages: format!(
                            "{messages} (hesap token'i olarak da dogrulanamadi: {e2})"
                        ),
                    }),
                }
            }
            (r, _) => r.map(|s| (s, false)),
        }
    }

    pub async fn list_accounts(&self) -> CfResult<Vec<Account>> {
        self.get_paged("/accounts", &[], ACCOUNTS_PER_PAGE).await
    }

    /// `account_id` verilirse `account.id=` filtresi uygulanir.
    pub async fn list_zones(&self, account_id: Option<&str>) -> CfResult<Vec<Zone>> {
        let mut q = Vec::new();
        if let Some(a) = account_id.filter(|a| !a.is_empty()) {
            q.push(("account.id", a.to_string()));
        }
        self.get_paged("/zones", &q, ZONES_PER_PAGE).await
    }

    pub async fn list_dns_records(
        &self,
        zone_id: &str,
        q: &RecordQuery,
    ) -> CfResult<Vec<DnsRecord>> {
        let mut query = Vec::new();
        if let Some(t) = q.record_type.as_deref().filter(|t| !t.is_empty()) {
            query.push(("type", t.to_ascii_uppercase()));
        }
        if let Some(n) = q.name.as_deref().filter(|n| !n.is_empty()) {
            query.push(("name", n.to_string()));
        }
        self.get_paged(
            &format!("/zones/{zone_id}/dns_records"),
            &query,
            RECORDS_PER_PAGE,
        )
        .await
    }

    pub async fn create_dns_record(&self, zone_id: &str, p: &RecordPayload) -> CfResult<DnsRecord> {
        let body = serde_json::to_value(p).map_err(|e| CfError::Decode(format!("payload: {e}")))?;
        self.call(
            Method::POST,
            &format!("/zones/{zone_id}/dns_records"),
            &[],
            Some(&body),
        )
        .await
    }

    /// PATCH — sadece payload'daki alanlari degistirir.
    pub async fn update_dns_record(
        &self,
        zone_id: &str,
        record_id: &str,
        p: &RecordPayload,
    ) -> CfResult<DnsRecord> {
        let body = serde_json::to_value(p).map_err(|e| CfError::Decode(format!("payload: {e}")))?;
        self.call(
            Method::PATCH,
            &format!("/zones/{zone_id}/dns_records/{record_id}"),
            &[],
            Some(&body),
        )
        .await
    }

    pub async fn delete_dns_record(&self, zone_id: &str, record_id: &str) -> CfResult<()> {
        let raw = self
            .execute(
                Method::DELETE,
                &format!("/zones/{zone_id}/dns_records/{record_id}"),
                &[],
                None,
            )
            .await?;
        // Onceki deneme sunucuda islenmis ama yaniti kaybolmus olabilir: yeniden
        // denemede "kayit yok" gelirse silme basarilidir.
        if raw.attempts > 1 && (raw.status == 404 || raw.has_error_code(CODE_RECORD_NOT_FOUND)) {
            return Ok(());
        }
        raw.envelope()?;
        Ok(())
    }

    /// Tek kayit okuma (rollback drift kontrolu icin). Bulunamazsa Ok(None).
    pub async fn get_dns_record(
        &self,
        zone_id: &str,
        record_id: &str,
    ) -> CfResult<Option<DnsRecord>> {
        let path = format!("/zones/{zone_id}/dns_records/{record_id}");
        let raw = self.execute(Method::GET, &path, &[], None).await?;
        if raw.status == 404 || raw.has_error_code(CODE_RECORD_NOT_FOUND) {
            return Ok(None);
        }
        let env = raw.envelope()?;
        if env.result.is_null() {
            return Ok(None);
        }
        decode(env.result, &path).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_is_capped() {
        let c = CfClient::with_base_url(Auth::Token("t".into()), "http://x/").unwrap();
        assert_eq!(c.base_url(), "http://x");
        assert_eq!(c.backoff(1), Duration::from_millis(500));
        assert_eq!(c.backoff(2), Duration::from_secs(1));
        assert_eq!(c.backoff(5), Duration::from_secs(8));
        assert_eq!(c.backoff(30), Duration::from_secs(8));
    }

    #[test]
    fn retry_after_cap_covers_cloudflare_block() {
        let mut h = HeaderMap::new();
        h.insert(RETRY_AFTER, HeaderValue::from_static("300"));
        assert_eq!(retry_after(&h), Some(Duration::from_secs(300)));
        h.insert(RETRY_AFTER, HeaderValue::from_static("99999"));
        assert_eq!(retry_after(&h), Some(MAX_RETRY_AFTER));
        assert!(MAX_RETRY_AFTER >= Duration::from_secs(300));
    }

    #[test]
    fn base_url_safety() {
        assert!(check_base_url("https://api.example.com/v4").is_ok());
        assert!(check_base_url("http://127.0.0.1:8080").is_ok());
        assert!(check_base_url("http://localhost:1/x").is_ok());
        assert!(check_base_url("http://[::1]:9/").is_ok());
        assert!(check_base_url("http://10.0.0.5:8080").is_err());
        assert!(check_base_url("http://evil.example.com").is_err());
        assert!(check_base_url("ftp://127.0.0.1").is_err());
        assert!(is_active_status("active") && !is_active_status("disabled"));
    }

    #[test]
    fn error_format() {
        let raw = Raw {
            attempts: 1,
            status: 400,
            body: r#"{"success":false,"errors":[{"code":1004,"message":"bad"},{"code":9,"message":"x"}],"result":null}"#.into(),
        };
        match raw.envelope() {
            Err(CfError::Api { status, messages }) => {
                assert_eq!(status, 400);
                assert_eq!(messages, "1004: bad; 9: x");
            }
            _ => panic!("Api hatasi beklenirdi"),
        }
    }

    #[test]
    fn bad_token_chars_do_not_leak() {
        let err =
            CfClient::with_base_url(Auth::Token("gizli\ntoken".into()), "http://x").unwrap_err();
        let s = format!("{err} {err:?}");
        assert!(!s.contains("gizli"));
    }
}
