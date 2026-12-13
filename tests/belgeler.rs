//! Kullanici belgeleri (README.md ve docs/*.md) icin denetimler: belgelerdeki her `toml` blogu
//! gecerli bir is olmali, ornek DMARC isi `jobs/dmarc-standart.toml` ile ayni kurali uretmeli ve
//! goreli baglantilar (dosya + baslik capasi) gercekten var olan bir yeri gostermeli.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use cfdns::job::Job;

/// Denetlenen kullanici belgeleri (kok dizine gore). Tasarim belgeleri (docs/TUI-TASARIM*.md)
/// gelistirici notudur; burada yer almaz.
const BELGELER: &[&str] = &[
    "README.md",
    "docs/KURULUM.md",
    "docs/KULLANIM.md",
    "docs/IS-DOSYASI.md",
    "docs/CLI.md",
    "docs/GUVENLIK.md",
];

fn kok() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn oku(rel: &str) -> String {
    std::fs::read_to_string(kok().join(rel)).unwrap_or_else(|e| panic!("{rel} okunamadi: {e}"))
}

/// Belgedeki ```toml bloklarinin icerikleri.
fn toml_bloklari(md: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur: Option<String> = None;
    for line in md.lines() {
        let t = line.trim_start();
        match &mut cur {
            None if t.starts_with("```toml") => cur = Some(String::new()),
            Some(buf) if t.starts_with("```") => {
                out.push(std::mem::take(buf));
                cur = None;
            }
            Some(buf) => {
                buf.push_str(line);
                buf.push('\n');
            }
            None => {}
        }
    }
    assert!(cur.is_none(), "kapanmamis toml blogu");
    out
}

fn is_ayristir(rel: &str, block: &str) -> Job {
    let j: Job = toml::from_str(block)
        .unwrap_or_else(|e| panic!("{rel}: toml blogu gecersiz: {e}\n{block}"));
    j.validate()
        .unwrap_or_else(|e| panic!("{rel}: toml blogu gecersiz: {e:#}\n{block}"));
    j
}

#[test]
fn tum_belgelerdeki_toml_bloklari_gecerli_is() {
    for rel in BELGELER {
        for block in toml_bloklari(&oku(rel)) {
            is_ayristir(rel, &block);
        }
    }
}

#[test]
fn readme_ornekleri_test_ediliyor() {
    // README: DMARC + uc kisa ornek.
    let n = toml_bloklari(&oku("README.md")).len();
    assert!(n >= 4, "README'de en az 4 toml ornegi bekleniyordu ({n})");
}

#[test]
fn is_dosyasi_referansi_test_ediliyor() {
    // Tam referans + Ornek 1-5.
    let n = toml_bloklari(&oku("docs/IS-DOSYASI.md")).len();
    assert!(
        n >= 6,
        "IS-DOSYASI.md'de en az 6 toml ornegi bekleniyordu ({n})"
    );
}

#[test]
fn dmarc_ornekleri_jobs_dosyasiyla_ayni_kurali_uretir() {
    let repo: Job = toml::from_str(&oku("jobs/dmarc-standart.toml")).unwrap();
    let beklenen = serde_json::to_value(&repo.rules).unwrap();
    for rel in ["README.md", "docs/IS-DOSYASI.md"] {
        let j = toml_bloklari(&oku(rel))
            .iter()
            .map(|b| is_ayristir(rel, b))
            .find(|j| j.name == "dmarc-standart")
            .unwrap_or_else(|| panic!("{rel}: dmarc-standart ornegi yok"));
        assert_eq!(
            serde_json::to_value(&j.rules).unwrap(),
            beklenen,
            "{rel}: DMARC ornegi jobs/dmarc-standart.toml ile ayni kurali uretmeli"
        );
    }
}

/// GitHub'in baslik capasi: kucuk harf; harf, rakam, birlesik isaret, bosluk, `-` ve `_`
/// disindakiler silinir; bosluklar `-` olur. GitHub birlesik isaretleri (`\p{M}`) tutar:
/// "İ" kucuk harfe "i" + U+0307 olarak iner ve U+0307 capada kalir. Bu yuzden "İ" iceren
/// basliga "i" ile yazilmis bir baglanti GitHub'da calismaz; test de bunu yakalamali.
fn capa(baslik: &str) -> String {
    baslik
        .to_lowercase()
        .chars()
        .filter(|c| {
            c.is_alphanumeric() || birlesik_isaret(*c) || *c == ' ' || *c == '-' || *c == '_'
        })
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// Birlesik (combining) isaret mi? Belgelerde gecebilecek bloklar yeterli.
fn birlesik_isaret(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}'
        | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}')
}

#[test]
fn capa_github_ile_ayni() {
    assert_eq!(capa("Kural kavramı"), "kural-kavramı");
    assert_eq!(
        capa("Eşleşme: content ve select"),
        "eşleşme-content-ve-select"
    );
    // "İ" -> "i" + U+0307; GitHub U+0307'yi siler degil, tutar.
    assert_eq!(capa("İş düzenleyici"), "i\u{307}ş-düzenleyici");
    assert_ne!(capa("İş düzenleyici"), "iş-düzenleyici");
}

/// Kod bloklari disindaki basliklarin capalari.
fn capalar(md: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut kodda = false;
    for line in md.lines() {
        if line.trim_start().starts_with("```") {
            kodda = !kodda;
            continue;
        }
        if kodda {
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            let baslik = rest.trim_start_matches('#').trim().replace('`', "");
            out.insert(capa(&baslik));
        }
    }
    out
}

/// Kod bloklari ve satir ici kod disindaki `](hedef)` baglantilari.
fn baglantilar(md: &str) -> Vec<String> {
    let mut out = vec![];
    let mut kodda = false;
    for line in md.lines() {
        if line.trim_start().starts_with("```") {
            kodda = !kodda;
            continue;
        }
        if kodda {
            continue;
        }
        // Satir ici kodu at (`...`).
        let temiz: String = line
            .split('`')
            .enumerate()
            .filter(|(i, _)| i % 2 == 0)
            .map(|(_, s)| s)
            .collect();
        let mut s = temiz.as_str();
        while let Some(i) = s.find("](") {
            s = &s[i + 2..];
            if let Some(j) = s.find(')') {
                out.push(s[..j].to_string());
                s = &s[j + 1..];
            }
        }
    }
    out
}

#[test]
fn goreli_baglantilar_ve_capalar_var() {
    for rel in BELGELER {
        let md = oku(rel);
        let dir = Path::new(rel).parent().unwrap_or(Path::new(""));
        for hedef in baglantilar(&md) {
            if hedef.starts_with("http://") || hedef.starts_with("https://") {
                continue;
            }
            let (yol, capa_) = match hedef.split_once('#') {
                Some((y, c)) => (y, Some(c)),
                None => (hedef.as_str(), None),
            };
            let hedef_rel = if yol.is_empty() {
                PathBuf::from(rel)
            } else {
                dir.join(yol)
            };
            let tam = kok().join(&hedef_rel);
            assert!(tam.exists(), "{rel}: kirik baglanti {hedef} ({tam:?} yok)");
            if let Some(c) = capa_ {
                let hedef_md = std::fs::read_to_string(&tam).unwrap();
                assert!(
                    capalar(&hedef_md).contains(c),
                    "{rel}: {hedef} capasi {hedef_rel:?} icinde yok"
                );
            }
        }
    }
}
