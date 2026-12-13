//! Hesap metinleri: token kaynağı (`auth_source_tr`), bağlantı durumu
//! (`verify_state_tr`, `verify_view`, `verify_lines_tr`), Cloudflare hata sınıflandırması
//! (`cf_error_tr`), alan adı durumu ve glob hatalarının Türkçesi. Saf fonksiyonlar, tablo testli.
//!
//! Token/anahtar DEĞERİ hiçbir metne girmez: girdiler yalnız kaynak tarifi (`env:X`), durum
//! (`active`) ve hata metnidir; hata metinleri gösterilmeden önce `mask_secrets` uygulanır.

use crate::config::AccountProfile;
use crate::tui::app::VerifyState;
use crate::tui::text::{first_line, mask_secrets};

/// `AccountProfile::auth_source` çıktısının Türkçesi (token değeri asla yazılmaz).
pub fn auth_source_tr(src: &str) -> String {
    if src == "config" {
        return "Ayar dosyasında (gizli)".into();
    }
    if src.ends_with("(global key)") {
        return "E-posta + Global API Key (eski yöntem)".into();
    }
    if let Some(v) = src.strip_prefix("env:") {
        return format!("Ortam değişkeni {v}");
    }
    if let Some(rest) = src.strip_prefix("eksik (") {
        return format!("Ortam değişkeni {} (tanımsız)", missing_var(rest));
    }
    src.to_string()
}

/// `eksik (X tanımsız)` içinden `X`.
fn missing_var(rest: &str) -> &str {
    rest.trim_end_matches(')').trim_end_matches(" tanımsız")
}

/// Bir hesabın bağlantı durumunun sınıflandırılmış hâli (ekranlar buna göre yazar).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyView {
    /// Hiç test edilmedi.
    Untested,
    /// `… deneniyor`
    Pending,
    /// Token geçerli ve etkin.
    Active(String),
    /// Token tanınıyor ama etkin değil (`is_active_status` false).
    Inactive(String),
    /// Token'ın okunacağı ortam değişkeni bu terminalde tanımlı değil.
    EnvMissing(String),
    /// Cloudflare token'ı reddetti (HTTP 401/403). `account_hint`: hesaba ait (account-owned)
    /// token olabilir ve hesapta Account ID yok.
    Rejected { account_hint: bool },
    /// Cloudflare'e ulaşılamadı (ağ / zaman aşımı).
    Network,
    /// Diğer hatalar (ilk satır, sırlar maskeli).
    Other(String),
}

/// Hata metninin kaba sınıfı: `"auth"` (401/403), `"net"` (ağ), `"missing"` (kimlik yok), `"other"`.
pub fn cf_error_kind(e: &str) -> &'static str {
    let l = e.to_lowercase();
    if l.contains("http 401") || l.contains("http 403") {
        "auth"
    } else if l.contains("kimlik bilgisi bulunamad")
        || l.contains("tanımsız")
        || l.contains("tanimsiz")
        || l.contains("token yok")
    {
        "missing"
    } else if l.contains("http hatasi")
        || l.contains("http hatası")
        || l.contains("error sending request")
        || l.contains("timed out")
        || l.contains("zaman aşımı")
        || l.contains("dns error")
        || l.contains("connection")
    {
        "net"
    } else {
        "other"
    }
}

/// Hesabın durumunu sınıflandırır. `profile`: ayar dosyasındaki hesap (kaynak ve Account ID için).
pub fn verify_view(
    name: &str,
    profile: Option<&AccountProfile>,
    v: Option<&VerifyState>,
) -> VerifyView {
    let src = profile.map(|p| p.auth_source(name)).unwrap_or_default();
    let missing = src
        .strip_prefix("eksik (")
        .map(|r| missing_var(r).to_string());
    match v {
        Some(VerifyState::Pending) => VerifyView::Pending,
        Some(VerifyState::Ok(s)) if crate::cf::is_active_status(s) => VerifyView::Active(s.clone()),
        Some(VerifyState::Ok(s)) => VerifyView::Inactive(s.clone()),
        Some(VerifyState::Failed(e)) => match (missing, cf_error_kind(e)) {
            (Some(var), _) => VerifyView::EnvMissing(var),
            (None, "auth") => {
                let is_token = profile.is_some_and(|p| p.email.as_deref().unwrap_or("").is_empty());
                let no_acc = profile
                    .and_then(|p| p.account_id.as_deref())
                    .is_none_or(|a| a.trim().is_empty());
                VerifyView::Rejected {
                    account_hint: is_token && no_acc,
                }
            }
            (None, "net") => VerifyView::Network,
            (None, "missing") => VerifyView::EnvMissing(crate::config::fallback_token_env(name)),
            (None, _) => VerifyView::Other(mask_secrets(first_line(e))),
        },
        None => match missing {
            Some(var) => VerifyView::EnvMissing(var),
            None => VerifyView::Untested,
        },
    }
}

/// Kısa durum metni (simge + metin) — H1 "Durum" sütunu.
pub fn view_short_tr(v: &VerifyView) -> String {
    match v {
        VerifyView::Untested => "· test edilmedi".into(),
        VerifyView::Pending => "… deneniyor".into(),
        VerifyView::Active(s) => format!("✓ bağlı ({s})"),
        VerifyView::Inactive(_) => "⚠ etkin değil".into(),
        VerifyView::EnvMissing(_) => "✗ token yok".into(),
        VerifyView::Rejected { .. } => "✗ reddedildi".into(),
        VerifyView::Network | VerifyView::Other(_) => "✗ bağlanamadı".into(),
    }
}

/// Uzun durum satırları — K4 "Bağlantı testi sonucu" ve H1 seçili hesap paneli.
pub fn verify_lines_tr(v: &VerifyView) -> Vec<String> {
    match v {
        VerifyView::Untested => vec!["· Henüz test edilmedi. [ Test et (T) ] ile deneyin.".into()],
        VerifyView::Pending => vec!["… Cloudflare'e soruluyor…".into()],
        VerifyView::Active(s) => vec![format!("✓ Token geçerli ve etkin ({s}).")],
        VerifyView::Inactive(s) => vec![format!(
            "⚠ Token tanınıyor ama etkin değil ('{s}'). Önizleme ve uygulama başarısız olur."
        )],
        VerifyView::EnvMissing(var) => vec![format!(
            "✗ {var} tanımlı değil. Terminalde {} yazıp cfdns'i yeniden başlatın.",
            crate::config::env_set_cmd(var, "<token>")
        )],
        VerifyView::Rejected { account_hint } => {
            let mut v = vec![
                "✗ Cloudflare token'ı reddetti. Yanlış kopyalanmış ya da iptal edilmiş olabilir."
                    .to_string(),
            ];
            if *account_hint {
                v.push(
                    "ℹ Token bir hesaba aitse (account-owned): [ Hesabı düzenle ] › Gelişmiş › \
                     Account ID girin (Cloudflare panelinde sağ altta)."
                        .into(),
                );
            }
            v
        }
        VerifyView::Network => vec![
            "✗ Cloudflare'e ulaşılamadı. İnternet bağlantınızı kontrol edip [ Tekrar dene (T) ]."
                .into(),
        ],
        VerifyView::Other(e) => vec![format!("✗ Bağlantı testi başarısız: {e}")],
    }
}

/// Doğrulama durumunun kısa metni (profil bilgisi olmadan; simge + metin).
pub fn verify_state_tr(v: Option<&VerifyState>) -> String {
    match v {
        None => "· test edilmedi".into(),
        Some(VerifyState::Pending) => "… deneniyor".into(),
        Some(VerifyState::Ok(s)) if crate::cf::is_active_status(s) => format!("✓ bağlı ({s})"),
        Some(VerifyState::Ok(_)) => "⚠ etkin değil".into(),
        Some(VerifyState::Failed(e)) => cf_error_tr(e),
    }
}

/// Cloudflare/kimlik hatasının kısa Türkçe karşılığı.
pub fn cf_error_tr(e: &str) -> String {
    match cf_error_kind(e) {
        "missing" => "✗ token yok".into(),
        "auth" => "✗ reddedildi".into(),
        _ => "✗ bağlanamadı".into(),
    }
}

/// Alan adı durumunun kısa metni (D1 "Durum" sütunu). `ascii`: `○` yerine `o`.
pub fn zone_status_tr(status: &str, ascii: bool) -> String {
    match status.trim().to_ascii_lowercase().as_str() {
        "active" => format!("{} etkin", if ascii { "OK" } else { "✓" }),
        "pending" => format!("{} bekliyor", if ascii { "o" } else { "○" }),
        "initializing" => "· hazırlanıyor".into(),
        "moved" => "· taşındı".into(),
        "deactivated" => "· kapalı".into(),
        "read only" => "· salt okunur".into(),
        other => format!("· {other}"),
    }
}

/// Alan adı durumunun uzun metni (D1 paneli): `etkin (active)`.
pub fn zone_status_long_tr(status: &str) -> String {
    let s = status.trim().to_ascii_lowercase();
    let tr = match s.as_str() {
        "active" => "etkin",
        "pending" => "bekliyor (kurulumu bitmemiş)",
        "initializing" => "hazırlanıyor",
        "moved" => "taşındı",
        "deactivated" => "kapalı",
        "read only" => "salt okunur",
        _ => return status.to_string(),
    };
    format!("{tr} ({s})")
}

/// Alan adı deseni (glob, virgüllü liste) doğrulaması — CLI `records --zones` ile aynı ayrıştırma.
/// Hata: `Geçersiz desen: '[' kapanmamış` gibi Türkçe metin.
pub fn glob_error_tr(list: &str) -> Option<String> {
    for part in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if let Err(e) = globset::GlobBuilder::new(part).build() {
            use globset::ErrorKind as K;
            let why = match e.kind() {
                K::UnclosedClass => "'[' kapanmamış".to_string(),
                K::UnclosedAlternates => "'{' kapanmamış".to_string(),
                K::UnopenedAlternates => "'}' için açılan '{' yok".to_string(),
                K::NestedAlternates => "iç içe { } kullanılamaz".to_string(),
                K::InvalidRange(a, b) => format!("geçersiz aralık {a}-{b}"),
                K::DanglingEscape => "sonda tek başına '\\' var".to_string(),
                K::InvalidRecursive => "'**' yalnız tek başına kullanılabilir".to_string(),
                _ => "çözümlenemedi".to_string(),
            };
            return Some(format!("Geçersiz desen '{part}': {why}"));
        }
    }
    None
}

/// Hesap adı kuralı (CLI `profiles add` ile aynı): harf, rakam, `-`, `_`.
pub fn valid_profile_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Ortam değişkeni adı kuralı (CLI `--token-env` ile aynı): harf/`_` ile başlar; harf, rakam, `_`.
pub fn valid_env_name(s: &str) -> bool {
    s.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_source_texts() {
        assert_eq!(auth_source_tr("config"), "Ayar dosyasında (gizli)");
        assert_eq!(auth_source_tr("env:CF_X"), "Ortam değişkeni CF_X");
        assert_eq!(
            auth_source_tr("env:CF_K (global key)"),
            "E-posta + Global API Key (eski yöntem)"
        );
        assert_eq!(
            auth_source_tr("config (global key)"),
            "E-posta + Global API Key (eski yöntem)"
        );
        assert_eq!(
            auth_source_tr("eksik (CF_TOKEN_MX tanımsız)"),
            "Ortam değişkeni CF_TOKEN_MX (tanımsız)"
        );
        assert_eq!(verify_state_tr(None), "· test edilmedi");
    }

    #[test]
    fn verify_classification_table() {
        let tok = AccountProfile {
            api_token: Some("gizli-token-degeri".into()),
            ..Default::default()
        };
        let tok_acc = AccountProfile {
            api_token: Some("gizli".into()),
            account_id: Some("acc-1".into()),
            ..Default::default()
        };
        let env_missing = AccountProfile {
            api_token_env: Some("CFDNS_TEST_A_YOK_1234".into()),
            ..Default::default()
        };
        let f = |e: &str| VerifyState::Failed(e.into());
        let cases: Vec<(&AccountProfile, Option<VerifyState>, VerifyView, &str)> = vec![
            (&tok, None, VerifyView::Untested, "· test edilmedi"),
            (
                &tok,
                Some(VerifyState::Pending),
                VerifyView::Pending,
                "… deneniyor",
            ),
            (
                &tok,
                Some(VerifyState::Ok("active".into())),
                VerifyView::Active("active".into()),
                "✓ bağlı (active)",
            ),
            (
                &tok,
                Some(VerifyState::Ok("disabled".into())),
                VerifyView::Inactive("disabled".into()),
                "⚠ etkin değil",
            ),
            (
                &tok,
                Some(f(
                    "Cloudflare API hatasi (HTTP 401): [1000] Invalid API Token",
                )),
                VerifyView::Rejected { account_hint: true },
                "✗ reddedildi",
            ),
            (
                &tok_acc,
                Some(f("Cloudflare API hatasi (HTTP 403): yetki yok")),
                VerifyView::Rejected {
                    account_hint: false,
                },
                "✗ reddedildi",
            ),
            (
                &tok,
                Some(f("HTTP hatasi: error sending request for url")),
                VerifyView::Network,
                "✗ bağlanamadı",
            ),
            (
                &env_missing,
                Some(f("'x' profili için Cloudflare kimlik bilgisi bulunamadı")),
                VerifyView::EnvMissing("CFDNS_TEST_A_YOK_1234".into()),
                "✗ token yok",
            ),
            (
                &env_missing,
                None,
                VerifyView::EnvMissing("CFDNS_TEST_A_YOK_1234".into()),
                "✗ token yok",
            ),
            (
                &tok,
                Some(f(
                    "yanit cozumlenemedi: Bearer abcdefabcdefabcdefabcdefabcdefabcdef",
                )),
                VerifyView::Other("yanit cozumlenemedi: Bearer ***".into()),
                "✗ bağlanamadı",
            ),
        ];
        for (p, st, want, short) in cases {
            let v = verify_view("x", Some(p), st.as_ref());
            assert_eq!(v, want, "{st:?}");
            assert_eq!(view_short_tr(&v), short);
            let lines = verify_lines_tr(&v).join("\n");
            assert!(!lines.is_empty());
            assert!(!lines.contains("gizli"), "{lines}");
        }
        assert!(
            verify_lines_tr(&VerifyView::Rejected { account_hint: true })[1]
                .contains("Account ID girin")
        );
        assert!(verify_lines_tr(&VerifyView::EnvMissing("CF_X".into()))[0]
            .contains(&crate::config::env_set_cmd("CF_X", "<token>")));
        assert!(verify_lines_tr(&VerifyView::Network)[0].contains("Tekrar dene (T)"));
        assert_eq!(
            cf_error_tr("Cloudflare API hatasi (HTTP 401): x"),
            "✗ reddedildi"
        );
        assert_eq!(cf_error_tr("HTTP hatasi: zaman aşımı"), "✗ bağlanamadı");
    }

    #[test]
    fn zone_status_and_globs() {
        assert_eq!(zone_status_tr("active", false), "✓ etkin");
        assert_eq!(zone_status_tr("pending", false), "○ bekliyor");
        assert_eq!(zone_status_tr("pending", true), "o bekliyor");
        assert_eq!(zone_status_long_tr("active"), "etkin (active)");
        assert_eq!(glob_error_tr("*, *.com.tr,ornek.com"), None);
        assert_eq!(glob_error_tr(""), None);
        let e = glob_error_tr("*.com, [abc").unwrap();
        assert!(e.contains("'[' kapanmamış"), "{e}");
        assert!(glob_error_tr("{a,b").unwrap().contains("'{' kapanmamış"));
        assert!(valid_profile_name("ornek-hesap_2"));
        assert!(!valid_profile_name("ornek hesap"));
        assert!(!valid_profile_name(""));
        assert!(valid_env_name("CF_API_TOKEN_X"));
        assert!(!valid_env_name("1CF"));
        assert!(!valid_env_name("CF-X"));
    }
}
