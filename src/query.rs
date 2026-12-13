//! Salt okuma sorgulari (CLI `zones`, `zones --mx`, `records`) ve ornek is sablonu.
//!
//! CLI (`main.rs`) ve TUI ayni fonksiyonlari kullanir; CLI ciktisi bu modul tasinmadan
//! once ile birebir aynidir. Hicbir fonksiyon Cloudflare'de bir sey DEGISTIRMEZ.

use std::future::Future;

use futures::StreamExt;

use crate::cf::{CfClient, CfResult, RecordQuery};
use crate::job::{self, ZoneSelector};
use crate::journal;
use crate::model::{normalize_content, normalize_name, DnsRecord, Zone};

/// `cfdns job new` ve TUI "Örnek dosya yaz" ile yazilan yorumlu ornek is (kurallar bicimi).
pub const JOB_TEMPLATE: &str = r#"# cfdns iş tanımı (job). Tüm alanlar: README.md -> "İş dosyası referansı"
#
# Akış: cfdns plan --job bu-dosya.toml   (dry-run, hiçbir şey değişmez)
#       cfdns apply --job bu-dosya.toml  (onay ister, her değişiklik loglanır)
#
# Bir iş sırayla değerlendirilen KURALLARDAN oluşur:  EĞER <koşullar> İSE → <eylemler>
# - Tüm kurallar her alan adının AYNI ilk durumuna göre değerlendirilir; bir kuralın
#   planladığı değişiklik sonraki kuralın koşulunu etkilemez.
# - İki eylem aynı kaydı hedeflerse ikincisi "conflict" olur ve uygulanmaz.

# Log'larda görünen iş adı
name = "dmarc-standart"
description = "MX=mail.example.net olan domainlerde _dmarc TXT -> p=none relaxed"
# config.toml içindeki profil adı (--profile ile ezilebilir)
account = "ornek"
# Token birden fazla Cloudflare hesabına erişiyorsa tek hesaba kısıtla:
# account_id = "0123456789abcdef0123456789abcdef"

# Tüm kurallar için varsayılan kapsam (bir kural kendi [rules.zones] tablosunu verebilir)
[zones]
# Glob listesi: "*", "*.com.tr", "ornek.com"
include = ["*"]
exclude = []
# Sadece 'active' durumdaki zone'lar
active_only = true

# ---------------------------------------------------------------- Kural 1
[[rules]]
name = "DMARC standardı"
enabled = true                 # false = kural atlanır
match = "all"                  # all = koşulların HEPSİ (VE) | any = EN AZ BİRİ (VEYA)
# Bu kurala özel kapsam (yoksa yukarıdaki [zones]):
# zones = { include = ["*.com.tr"], exclude = [] }

[[rules.conditions]]
type = "MX"
# Kayıt ismi deseni: "@" apex | "*" her isim (apex dahil) | "www" | "*.mail" | "srv-*"
#                    | "x.ornek.com." (sonda nokta = mutlak isim)
name = "@"
quantifier = "any"             # any | all | none (none = "böyle bir kayıt YOK")
# mode: any | exact | prefix | contains | regex
content = { mode = "exact", value = "mail.example.net" }

[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"                # -> _dmarc.<zone> (upsert'te isim somut olmalı, desen olamaz)
content = "v=DMARC1; p=none; sp=none; adkim=r; aspf=r"   # {zone} yer tutucusu kullanılabilir
# Sadece DMARC kayıtlarına dokun (aynı isimdeki başka TXT'lere değil)
select = { mode = "prefix", value = "v=DMARC1" }
on_missing = "create"          # create | skip
on_duplicates = "conflict"     # conflict | collapse | update_all
# ttl = 3600                   # yoksa: güncellemede mevcut korunur, oluşturmada auto
# comment = "cfdns dmarc-standart"

# ---------------------------------------------------------------- Kural 2 (örnek, kapalı)
# A kaydı 1.2.3.4 olan HER isim için aynı isimdeki TXT'yi yaz (for_each).
[[rules]]
name = "eski IP işaretle"
enabled = false

[[rules.conditions]]
type = "A"
name = "*"
content = { mode = "exact", value = "1.2.3.4" }

[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "{match.sub}"           # eşleşen kaydın zone'a göreli adı (apex: "@")
content = "eski-ip={match.content}"
select = { mode = "prefix", value = "eski-ip=" }
for_each = 1                   # koşul 1'in eşleştirdiği her kayıt için ayrı uygulanır

# --- Diğer eylem örnekleri ---
#
# Her alan adında A 1.2.3.4 -> 5.6.7.8 (tüm isimler):
# [[rules.actions]]
# kind = "replace"
# type = "A"
# name = "*"
# select = { mode = "exact", value = "1.2.3.4" }
# content = "5.6.7.8"
#
# SPF'te ~all -> -all (regex yakalama grubu {1}; {old} = mevcut içerik):
# [[rules.actions]]
# kind = "replace"
# type = "TXT"
# name = "@"
# select = { mode = "regex", value = "^(v=spf1 .*) ~all$" }
# content = "{1} -all"
#
# Belirli kayıtları silme:
# [[rules.actions]]
# kind = "delete"
# type = "TXT"
# name = "@"
# select = { mode = "contains", value = "eski-dogrulama=" }
"#;

/// Zone'lar uzerinde siniri `concurrency` olan paralel islem; sonuc sirasi `zones` ile ayni.
/// Her tamamlanan zone'da `on_progress(done, total)` cagrilir.
pub async fn for_each_zone<T, F, Fut>(
    zones: &[Zone],
    concurrency: usize,
    f: F,
    mut on_progress: impl FnMut(usize, usize),
) -> Vec<T>
where
    F: Fn(Zone) -> Fut,
    Fut: Future<Output = T>,
{
    let total = zones.len();
    let mut done = 0usize;
    let mut out: Vec<(usize, T)> = Vec::with_capacity(total);
    let mut stream = futures::stream::iter(zones.iter().cloned().enumerate())
        .map(|(i, z)| {
            let fut = f(z);
            async move { (i, fut.await) }
        })
        .buffer_unordered(concurrency.max(1));
    while let Some(r) = stream.next().await {
        done += 1;
        on_progress(done, total);
        out.push(r);
    }
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, t)| t).collect()
}

/// Zone listesi, ada gore sirali.
pub async fn list_zones_sorted(client: &CfClient, account_id: Option<&str>) -> CfResult<Vec<Zone>> {
    let mut zones = client.list_zones(account_id).await?;
    zones.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(zones)
}

/// Bir zone'un apex MX kayitlari (ya da okuma hatasi).
#[derive(Debug, Clone)]
pub struct ZoneMx {
    pub zone: Zone,
    /// Oncelik + normalize icerige gore sirali MX kayitlari; hata metni (token icermez).
    pub mx: Result<Vec<DnsRecord>, String>,
}

/// Her zone icin apex MX kayitlarini okur (CLI `zones --mx`).
pub async fn zones_mx(
    client: &CfClient,
    zones: &[Zone],
    concurrency: usize,
    on_progress: impl FnMut(usize, usize),
) -> Vec<ZoneMx> {
    let results = for_each_zone(
        zones,
        concurrency,
        |z| {
            let client = client.clone();
            async move {
                let q = RecordQuery {
                    record_type: Some("MX".into()),
                    name: Some(normalize_name(&z.name)),
                };
                client.list_dns_records(&z.id, &q).await
            }
        },
        on_progress,
    )
    .await;
    zones
        .iter()
        .zip(results)
        .map(|(z, r)| ZoneMx {
            zone: z.clone(),
            mx: r
                .map(|mut recs| {
                    sort_mx(&mut recs);
                    recs
                })
                .map_err(|e| e.to_string()),
        })
        .collect()
}

fn sort_mx(recs: &mut [DnsRecord]) {
    recs.sort_by_key(|r| (r.priority.unwrap_or(0), normalize_content("MX", &r.content)));
}

/// MX listesinin tek satirlik gosterimi: `"10 a.b, 20 c.d"`; kayit yoksa `"-"`.
pub fn mx_display(recs: &[DnsRecord]) -> String {
    let mut recs = recs.to_vec();
    sort_mx(&mut recs);
    let v: Vec<String> = recs
        .iter()
        .map(|r| {
            format!(
                "{} {}",
                r.priority.unwrap_or(0),
                normalize_content("MX", &r.content)
            )
        })
        .collect();
    if v.is_empty() {
        "-".into()
    } else {
        v.join(", ")
    }
}

/// Zone'un Cloudflare hesap adi (yoksa `-`).
pub fn account_label(z: &Zone) -> String {
    z.account
        .as_ref()
        .map(|a| a.name.clone())
        .unwrap_or_else(|| "-".into())
}

/// CLI `records` filtresi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordSearch {
    /// Kayit tipi (zorunlu; buyuk harfe cevrilir).
    pub record_type: String,
    /// `@`, `_dmarc`, `www` ... (`job::resolve_name` ile tam ada cevrilir).
    pub name: Option<String>,
    /// Virgullu zone glob listesi (`None` = hepsi). Bekleyen zone'lar DAHIL.
    pub zones: Option<String>,
    /// Icerik bu metni icersin (harf duyarsiz, normalize icerikte).
    pub content_contains: Option<String>,
    /// Tek hesaba kisitla (`None` = kisit yok; CLI'de profil account_id'si buraya gelir).
    pub account_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct RecordSearchResult {
    /// (zone adi, kayit)
    pub found: Vec<(String, DnsRecord)>,
    /// `"<zone>: <hata>"`
    pub errors: Vec<String>,
    pub zones_scanned: usize,
}

impl RecordSearchResult {
    /// Kayit bulunan farkli zone sayisi.
    pub fn zones_with_records(&self) -> usize {
        let s: std::collections::BTreeSet<&str> =
            self.found.iter().map(|(z, _)| z.as_str()).collect();
        s.len()
    }
}

/// Zone listesini alip (secilen glob'lara uyanlar) her birinde kayit arar.
/// `on_listed(n)` zone listesi alininca, `on_progress(done, total)` her zone'da cagrilir.
pub async fn search_records(
    client: &CfClient,
    q: &RecordSearch,
    concurrency: usize,
    on_progress: impl FnMut(usize, usize),
) -> CfResult<RecordSearchResult> {
    let zones = search_zones(client, q).await?;
    Ok(search_records_in(client, q, &zones, concurrency, on_progress).await)
}

/// `search_records`'un zone listeleme adimi (CLI durum satiri icin ayri).
pub async fn search_zones(client: &CfClient, q: &RecordSearch) -> CfResult<Vec<Zone>> {
    let selector = ZoneSelector {
        include: match &q.zones {
            Some(g) => g
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            None => vec!["*".into()],
        },
        exclude: vec![],
        active_only: false,
    };
    let mut zones: Vec<Zone> = client
        .list_zones(q.account_id.as_deref())
        .await?
        .into_iter()
        .filter(|z| selector.matches(&z.name, &z.status))
        .collect();
    zones.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(zones)
}

/// `search_records`'un tarama adimi: verilen zone'larda kayitlari okuyup suzer.
pub async fn search_records_in(
    client: &CfClient,
    q: &RecordSearch,
    zones: &[Zone],
    concurrency: usize,
    on_progress: impl FnMut(usize, usize),
) -> RecordSearchResult {
    let rtype = q.record_type.trim().to_ascii_uppercase();
    let results = for_each_zone(
        zones,
        concurrency,
        |z| {
            let client = client.clone();
            let rq = RecordQuery {
                record_type: Some(rtype.clone()),
                name: q.name.as_deref().map(|n| job::resolve_name(n, &z.name)),
            };
            async move { client.list_dns_records(&z.id, &rq).await }
        },
        on_progress,
    )
    .await;

    let needle = q.content_contains.as_deref().map(|s| s.to_lowercase());
    let mut found: Vec<(String, DnsRecord)> = Vec::new();
    let mut errors = Vec::new();
    for (z, r) in zones.iter().zip(results) {
        match r {
            Ok(recs) => {
                for r in recs {
                    let keep = needle.as_deref().is_none_or(|n| {
                        normalize_content(&r.record_type, &r.content)
                            .to_lowercase()
                            .contains(n)
                    });
                    if keep {
                        found.push((z.name.clone(), r));
                    }
                }
            }
            Err(e) => errors.push(format!("{}: {e}", z.name)),
        }
    }
    RecordSearchResult {
        found,
        errors,
        zones_scanned: zones.len(),
    }
}

/// CLI `records --json` ciktisi: `[{ "zone": ..., "record": {...} }, ...]`.
pub fn records_json(r: &RecordSearchResult) -> serde_json::Value {
    serde_json::Value::Array(
        r.found
            .iter()
            .map(|(zone, rec)| serde_json::json!({ "zone": zone, "record": rec }))
            .collect(),
    )
}

/// Kaydin icerigini okunur bicimde verir (TXT tirnaklari birlestirilir, MX/SRV'de oncelik basta).
pub fn record_content_display(r: &DnsRecord) -> String {
    let c = match r.record_type.to_ascii_uppercase().as_str() {
        "TXT" | "SPF" => journal::display_content(&r.record_type, &r.content),
        _ => r.content.clone(),
    };
    match r.priority {
        Some(p)
            if matches!(
                r.record_type.to_ascii_uppercase().as_str(),
                "MX" | "SRV" | "URI"
            ) =>
        {
            format!("{p} {c}")
        }
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(t: &str, content: &str, prio: Option<u16>) -> DnsRecord {
        DnsRecord {
            id: "r1".into(),
            record_type: t.into(),
            name: "ornek.com".into(),
            content: content.into(),
            ttl: 1,
            proxied: None,
            priority: prio,
            comment: None,
            extra: Default::default(),
        }
    }

    #[test]
    fn mx_display_sorts_and_handles_empty() {
        assert_eq!(mx_display(&[]), "-");
        let v = vec![
            rec("MX", "yedek.example.net.", Some(20)),
            rec("MX", "mail.example.net", Some(10)),
        ];
        assert_eq!(mx_display(&v), "10 mail.example.net, 20 yedek.example.net");
    }

    #[test]
    fn records_json_matches_cli_shape() {
        let r = RecordSearchResult {
            found: vec![("ornek.com".into(), rec("TXT", "\"v=DMARC1; p=none\"", None))],
            errors: vec![],
            zones_scanned: 3,
        };
        let v = records_json(&r);
        let arr = v.as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["zone"], "ornek.com");
        assert_eq!(arr[0]["record"]["type"], "TXT");
        assert_eq!(arr[0]["record"]["id"], "r1");
        assert_eq!(r.zones_with_records(), 1);
        assert_eq!(
            record_content_display(&rec("MX", "a.b", Some(10))),
            "10 a.b"
        );
        assert_eq!(
            record_content_display(&rec("TXT", "\"v=DMARC1; \" \"p=none\"", None)),
            "\"v=DMARC1; p=none\""
        );
        assert!(toml::from_str::<crate::job::Job>(JOB_TEMPLATE).is_ok());
    }
}
