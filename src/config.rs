//! Hesap profilleri ve dizin ayarlari.
//!
//! Varsayilan konum `dirs::config_dir()/cfdns/config.toml` (CFDNS_CONFIG ile override):
//! - Linux: `~/.config/cfdns/config.toml` (`$XDG_CONFIG_HOME` varsa onun altinda)
//! - macOS: `~/Library/Application Support/cfdns/config.toml`
//! - Windows: `%APPDATA%\cfdns\config.toml`
//!
//! Log koku `dirs::data_dir()/cfdns`: Linux `~/.local/share/cfdns`, macOS ve Windows'ta
//! ayar dosyasiyla ayni klasor.
//!
//! ```toml
//! # log_dir = "/home/kullanici/cfdns-logs"   # varsayilan: yukaridaki log koku
//! # concurrency = 4
//!
//! [accounts.ornek]
//! api_token_env = "CF_TOKEN_ORNEK"   # tercih edilen: token ortam degiskeninden
//! # api_token = "..."                     # veya dogrudan (dosya izni 600 olmali)
//! # account_id = "..."                    # opsiyonel: tek hesaba kisitla
//!
//! [accounts.eski]
//! email = "x@y.com"
//! api_key_env = "CF_GLOBAL_KEY_ESKI"      # Global API Key (onerilmez)
//! ```

use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Config yolu icin ortam degiskeni.
pub const CONFIG_ENV: &str = "CFDNS_CONFIG";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub log_dir: Option<PathBuf>,
    /// Ayni anda calisan API istegi sayisi (varsayilan 4).
    #[serde(default)]
    pub concurrency: Option<usize>,
    #[serde(default)]
    pub accounts: BTreeMap<String, AccountProfile>,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct AccountProfile {
    #[serde(default)]
    pub api_token: Option<String>,
    #[serde(default)]
    pub api_token_env: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub api_key_env: Option<String>,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

// Debug: token/key degerleri asla yazilmaz.
impl std::fmt::Debug for AccountProfile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mask = |o: &Option<String>| o.as_ref().map(|_| "***");
        f.debug_struct("AccountProfile")
            .field("api_token", &mask(&self.api_token))
            .field("api_token_env", &self.api_token_env)
            .field("email", &self.email)
            .field("api_key", &mask(&self.api_key))
            .field("api_key_env", &self.api_key_env)
            .field("account_id", &self.account_id)
            .field("description", &self.description)
            .finish()
    }
}

/// Cozulmus kimlik bilgisi.
#[derive(Clone)]
pub enum Auth {
    Token(String),
    GlobalKey { email: String, key: String },
}

impl std::fmt::Debug for Auth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Auth::Token(_) => write!(f, "Auth::Token(***)"),
            Auth::GlobalKey { email, .. } => write!(f, "Auth::GlobalKey({email}, ***)"),
        }
    }
}

impl Config {
    pub fn default_path() -> PathBuf {
        if let Some(p) = std::env::var_os(CONFIG_ENV) {
            if !p.is_empty() {
                return PathBuf::from(p);
            }
        }
        base_dir(dirs::config_dir(), ".config")
            .join("cfdns")
            .join("config.toml")
    }

    /// Dosya yoksa bos Config dondurur (hata degil).
    pub fn load(path: &Path) -> anyhow::Result<Config> {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
            Err(e) => {
                return Err(e).with_context(|| format!("config okunamadı: {}", path.display()))
            }
        };
        let cfg: Config = toml::from_str(&text)
            .with_context(|| format!("config çözümlenemedi: {}", path.display()))?;
        if let Some(w) = insecure_plaintext_warning(path, &cfg) {
            eprintln!("{w}");
        }
        Ok(cfg)
    }

    /// Kaydeder; Unix'te dosya iznini 0600 yapar, ust dizini olusturur.
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        let text = toml::to_string_pretty(self).context("config TOML'a çevrilemedi")?;
        let dir = match path.parent() {
            Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
            _ => PathBuf::from("."),
        };
        std::fs::create_dir_all(&dir)
            .with_context(|| format!("dizin oluşturulamadı: {}", dir.display()))?;

        // Atomik yazim: ayni dizinde gecici dosya (0600) + rename.
        let file_name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "config.toml".into());
        let tmp = dir.join(format!(".{file_name}.tmp-{}", std::process::id()));
        let res = (|| -> anyhow::Result<()> {
            let mut opts = std::fs::OpenOptions::new();
            opts.write(true).create(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let mut f = opts
                .open(&tmp)
                .with_context(|| format!("dosya yazılamadı: {}", tmp.display()))?;
            set_private(&tmp)?;
            f.write_all(b"# cfdns yapilandirmasi (cfdns tarafindan yazildi)\n\n")?;
            f.write_all(text.as_bytes())?;
            f.sync_all()?;
            std::fs::rename(&tmp, path)
                .with_context(|| format!("config kaydedilemedi: {}", path.display()))?;
            Ok(())
        })();
        if res.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        res?;
        set_private(path)
    }

    /// Log koku: `log_dir` > `dirs::data_dir()/cfdns` (Linux `~/.local/share/cfdns`).
    pub fn log_root(&self) -> PathBuf {
        match &self.log_dir {
            Some(d) if !d.as_os_str().is_empty() => expand_tilde(d),
            _ => base_dir(dirs::data_dir(), ".local/share").join("cfdns"),
        }
    }

    pub fn concurrency(&self) -> usize {
        self.concurrency.unwrap_or(4).clamp(1, 16)
    }

    pub fn profile(&self, name: &str) -> anyhow::Result<&AccountProfile> {
        if let Some(p) = self.accounts.get(name) {
            return Ok(p);
        }
        if self.accounts.is_empty() {
            anyhow::bail!(
                "'{name}' profili bulunamadı: hiç profil tanımlı değil. \
                 `cfdns profiles add {name} --token-env CF_API_TOKEN_{}` ile ekleyin.",
                env_suffix(name)
            );
        }
        let names: Vec<&str> = self.accounts.keys().map(String::as_str).collect();
        anyhow::bail!(
            "'{name}' profili bulunamadı. Mevcut profiller: {}",
            names.join(", ")
        )
    }
}

impl AccountProfile {
    /// Oncelik: api_token > api_token_env > (email + api_key|api_key_env).
    /// Ayrica profil adindan turetilen `CF_API_TOKEN_<PROFIL_BUYUK>` env'i son care olarak denenir.
    pub fn resolve_auth(&self, profile_name: &str) -> anyhow::Result<Auth> {
        if let Some(t) = non_empty(&self.api_token) {
            return Ok(Auth::Token(t));
        }
        if let Some(t) = self.api_token_env.as_deref().and_then(env_value) {
            return Ok(Auth::Token(t));
        }
        if let Some(email) = non_empty(&self.email) {
            let key = non_empty(&self.api_key)
                .or_else(|| self.api_key_env.as_deref().and_then(env_value));
            if let Some(key) = key {
                return Ok(Auth::GlobalKey { email, key });
            }
        }
        let fallback = fallback_token_env(profile_name);
        if let Some(t) = env_value(&fallback) {
            return Ok(Auth::Token(t));
        }

        // Hicbiri yok: ne yapilmasi gerektigini anlat.
        let mut hints = Vec::new();
        if let Some(var) = self
            .api_token_env
            .as_deref()
            .filter(|v| !v.trim().is_empty())
        {
            hints.push(format!(
                "config'te api_token_env = \"{var}\" tanımlı ama bu ortam değişkeni boş/yok: `{}`",
                env_set_cmd(var, "<token>")
            ));
        }
        if non_empty(&self.email).is_some() {
            match self.api_key_env.as_deref().filter(|v| !v.trim().is_empty()) {
                Some(var) => hints.push(format!(
                    "global key için `{}`",
                    env_set_cmd(var, "<global-api-key>")
                )),
                None => hints.push("email tanımlı ama api_key / api_key_env yok".to_string()),
            }
        }
        if self.api_token_env.as_deref().map(str::trim) != Some(fallback.as_str()) {
            hints.push(format!("`{}`", env_set_cmd(&fallback, "<token>")));
        }
        hints.push(format!(
            "ya da config'teki [accounts.{profile_name}] bölümüne `api_token_env = \"DEGISKEN_ADI\"` ekleyin"
        ));
        anyhow::bail!(
            "'{profile_name}' profili için Cloudflare kimlik bilgisi bulunamadı. Çözüm: {}",
            hints.join("; ")
        )
    }

    /// Kimlik bilgisinin nereden gelecegini (DEGERI DEGIL) anlatan kisa metin:
    /// `config`, `env:CF_...`, `eksik` (+ aciklama). `resolve_auth` ile ayni oncelik.
    pub fn auth_source(&self, profile_name: &str) -> String {
        if non_empty(&self.api_token).is_some() {
            return "config".into();
        }
        if let Some(var) = self.api_token_env.as_deref() {
            if env_value(var).is_some() {
                return format!("env:{var}");
            }
        }
        if non_empty(&self.email).is_some() {
            if non_empty(&self.api_key).is_some() {
                return "config (global key)".into();
            }
            if let Some(var) = self.api_key_env.as_deref() {
                if env_value(var).is_some() {
                    return format!("env:{var} (global key)");
                }
            }
        }
        let fallback = fallback_token_env(profile_name);
        if env_value(&fallback).is_some() {
            return format!("env:{fallback}");
        }
        let wanted = self
            .api_token_env
            .as_deref()
            .or(self.api_key_env.as_deref())
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(&fallback);
        format!("eksik ({wanted} tanımsız)")
    }
}

/// Bu sistemde (bu terminal oturumu icin) ortam degiskeni tanimlama komutu, gosterim icin.
/// Unix kabuklari: `export AD='deger'`; Windows (PowerShell): `$env:AD='deger'`.
pub fn env_set_cmd(var: &str, value: &str) -> String {
    if cfg!(windows) {
        format!("$env:{var}='{value}'")
    } else {
        format!("export {var}='{value}'")
    }
}

/// Ortam degiskenini kalici yapma ipucu (kisa, tek satir).
pub fn env_persist_hint(var: &str) -> String {
    if cfg!(windows) {
        format!("(Kalıcı olsun diye: setx {var} \"<token>\" ve yeni terminal açın.)")
    } else {
        format!("(Kalıcı olsun diye export {var}=… satırını ~/.zshrc'ye ekleyin.)")
    }
}

/// Profil adindan turetilen son-care token degiskeni: `CF_API_TOKEN_<AD>`
/// (buyuk harf, harf/rakam disi karakterler `_`).
pub fn fallback_token_env(profile_name: &str) -> String {
    format!("CF_API_TOKEN_{}", env_suffix(profile_name))
}

fn env_suffix(profile_name: &str) -> String {
    profile_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn non_empty(o: &Option<String>) -> Option<String> {
    o.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Bos string ya da tanimsiz env yok sayilir.
fn env_value(var: &str) -> Option<String> {
    let var = var.trim();
    if var.is_empty() {
        return None;
    }
    std::env::var(var)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn base_dir(d: Option<PathBuf>, home_rel: &str) -> PathBuf {
    d.or_else(|| dirs::home_dir().map(|h| h.join(home_rel)))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn expand_tilde(p: &Path) -> PathBuf {
    if let Ok(rest) = p.strip_prefix("~") {
        if let Some(h) = dirs::home_dir() {
            return h.join(rest);
        }
    }
    p.to_path_buf()
}

#[cfg(unix)]
fn set_private(path: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
        .with_context(|| format!("dosya izni ayarlanamadı: {}", path.display()))
}

#[cfg(not(unix))]
fn set_private(_path: &Path) -> anyhow::Result<()> {
    Ok(())
}

/// Dosya grup/diger tarafindan okunabiliyorsa VE duz metin token/key iceriyorsa uyari metni.
fn insecure_plaintext_warning(path: &Path, cfg: &Config) -> Option<String> {
    let has_secret = cfg
        .accounts
        .values()
        .any(|a| non_empty(&a.api_token).is_some() || non_empty(&a.api_key).is_some());
    if !has_secret {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path).ok()?.permissions().mode();
        if mode & 0o077 != 0 {
            return Some(format!(
                "uyarı: {} başka kullanıcılar tarafından okunabilir (izin {:o}) ve düz metin token/key içeriyor. \
                 `chmod 600 {}` çalıştırın ya da api_token_env kullanın.",
                path.display(),
                mode & 0o777,
                path.display()
            ));
        }
        None
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token_of(a: Auth) -> String {
        match a {
            Auth::Token(t) => t,
            Auth::GlobalKey { email, key } => format!("{email}:{key}"),
        }
    }

    #[test]
    fn missing_file_is_empty_config() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = Config::load(&dir.path().join("yok.toml")).unwrap();
        assert!(cfg.accounts.is_empty());
    }

    #[test]
    fn save_load_roundtrip_and_mode_0600() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("alt/dizin/config.toml");
        let mut cfg = Config {
            concurrency: Some(8),
            ..Default::default()
        };
        cfg.accounts.insert(
            "ornek".into(),
            AccountProfile {
                api_token_env: Some("CF_TOKEN_X".into()),
                account_id: Some("acc1".into()),
                ..Default::default()
            },
        );
        cfg.save(&path).unwrap();
        let back = Config::load(&path).unwrap();
        assert_eq!(back.concurrency, Some(8));
        let p = back.profile("ornek").unwrap();
        assert_eq!(p.api_token_env.as_deref(), Some("CF_TOKEN_X"));
        assert_eq!(p.account_id.as_deref(), Some("acc1"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
            // mevcut dosya genis izinliyse de kayitta 0600'e cekilir
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
            back.save(&path).unwrap();
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[cfg(unix)]
    #[test]
    fn warns_on_world_readable_plaintext() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.toml");
        std::fs::write(&path, "[accounts.a]\napi_token = \"gizli\"\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let cfg = Config::load(&path).unwrap();
        let w = insecure_plaintext_warning(&path, &cfg).expect("uyari bekleniyordu");
        assert!(!w.contains("gizli"));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(insecure_plaintext_warning(&path, &cfg).is_none());
        // token yoksa izin genis olsa da uyari yok
        std::fs::write(&path, "[accounts.a]\napi_token_env = \"X\"\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let cfg = Config::load(&path).unwrap();
        assert!(insecure_plaintext_warning(&path, &cfg).is_none());
    }

    #[test]
    fn profile_not_found_lists_profiles() {
        let mut cfg = Config::default();
        let e = cfg.profile("yok").unwrap_err().to_string();
        assert!(e.contains("profiles add"), "{e}");
        cfg.accounts.insert("bir".into(), AccountProfile::default());
        cfg.accounts.insert("iki".into(), AccountProfile::default());
        let e = cfg.profile("yok").unwrap_err().to_string();
        assert!(e.contains("bir, iki"), "{e}");
    }

    #[test]
    fn log_root_default_and_override() {
        let mut cfg = Config::default();
        assert!(cfg.log_root().ends_with("cfdns"));
        cfg.log_dir = Some(PathBuf::from("/tmp/x-logs"));
        assert_eq!(cfg.log_root(), PathBuf::from("/tmp/x-logs"));
    }

    #[test]
    fn fallback_env_name() {
        assert_eq!(fallback_token_env("ornek"), "CF_API_TOKEN_ORNEK");
        assert_eq!(
            fallback_token_env("eski-hesap.2"),
            "CF_API_TOKEN_ESKI_HESAP_2"
        );
    }

    #[test]
    fn resolve_auth_priority() {
        // Benzersiz env adlari (paralel testlerle cakismasin)
        let tok_env = "CFDNS_TEST_RA_TOKEN_91";
        let key_env = "CFDNS_TEST_RA_KEY_91";
        let prof = "cfdns-test-ra-91";
        let fb = fallback_token_env(prof);
        std::env::set_var(tok_env, "env-token");
        std::env::set_var(key_env, "env-key");
        std::env::set_var(&fb, "fallback-token");

        let mut p = AccountProfile {
            api_token: Some("cfg-token".into()),
            api_token_env: Some(tok_env.into()),
            email: Some("a@b.c".into()),
            api_key_env: Some(key_env.into()),
            ..Default::default()
        };
        assert_eq!(token_of(p.resolve_auth(prof).unwrap()), "cfg-token");
        assert_eq!(p.auth_source(prof), "config");

        p.api_token = Some("  ".into()); // bos -> yok sayilir
        assert_eq!(token_of(p.resolve_auth(prof).unwrap()), "env-token");
        assert_eq!(p.auth_source(prof), format!("env:{tok_env}"));

        std::env::set_var(tok_env, ""); // bos env -> yok sayilir
        assert_eq!(token_of(p.resolve_auth(prof).unwrap()), "a@b.c:env-key");

        p.email = None;
        assert_eq!(token_of(p.resolve_auth(prof).unwrap()), "fallback-token");
        assert_eq!(p.auth_source(prof), format!("env:{fb}"));

        std::env::remove_var(&fb);
        let e = p.resolve_auth(prof).unwrap_err().to_string();
        assert!(e.contains(&env_set_cmd(&fb, "<token>")), "{e}");
        assert!(e.contains(&env_set_cmd(tok_env, "<token>")), "{e}");
        assert!(e.contains("api_token_env"), "{e}");
        assert!(p.auth_source(prof).starts_with("eksik"));

        std::env::remove_var(tok_env);
        std::env::remove_var(key_env);
    }

    #[test]
    fn env_set_cmd_per_os() {
        let c = env_set_cmd("CF_X", "<token>");
        if cfg!(windows) {
            assert_eq!(c, "$env:CF_X='<token>'");
        } else {
            assert_eq!(c, "export CF_X='<token>'");
        }
    }

    #[test]
    fn debug_hides_secrets() {
        let p = AccountProfile {
            api_token: Some("COK-GIZLI".into()),
            api_key: Some("KEY-GIZLI".into()),
            ..Default::default()
        };
        let s = format!("{p:?}");
        assert!(!s.contains("GIZLI"), "{s}");
        let a = Auth::Token("COK-GIZLI".into());
        assert!(!format!("{a:?}").contains("GIZLI"));
    }

    #[test]
    fn example_config_parses() {
        let cfg: Config = toml::from_str(include_str!("../config.example.toml")).unwrap();
        assert!(cfg.accounts.contains_key("ornek"));
    }
}
