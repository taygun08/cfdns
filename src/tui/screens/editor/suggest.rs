//! Değer önerileri (§3.9 "Öneri özeti"): önbellekteki kayıtlardan bir kez türetilir.
//! `type → content → {alan adı sayısı, kayıt sayısı, örnek adlar}`, `type → kısa ad → alan adı
//! sayısı`, `type → alan adı sayısı`. Önce kapsamdakiler, sonra tüm hesap; en çok görülen üstte.

use std::collections::{BTreeMap, BTreeSet};

use super::live::RecordCache;
use crate::job::{relative_name, same_type, NamePattern, ZoneSelector};
use crate::model::normalize_content;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValueStat {
    pub content: String,
    pub zones: BTreeSet<String>,
    pub records: usize,
    pub names: BTreeSet<String>,
}

/// Önbellekten türetilen özet.
#[derive(Debug, Clone, Default)]
pub struct Summary {
    /// TİP → içerik → istatistik.
    pub values: BTreeMap<String, BTreeMap<String, ValueStat>>,
    /// TİP → kısa ad → alan adları.
    pub subs: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    /// TİP → alan adları.
    pub types: BTreeMap<String, BTreeSet<String>>,
}

impl Summary {
    pub fn build(c: &RecordCache) -> Summary {
        let mut s = Summary::default();
        for (z, recs) in c.ok_zones() {
            for r in recs {
                let t = r.record_type.to_ascii_uppercase();
                let content = normalize_content(&r.record_type, &r.content);
                let sub = relative_name(&r.name, &z.name);
                let v = s
                    .values
                    .entry(t.clone())
                    .or_default()
                    .entry(content.clone())
                    .or_insert_with(|| ValueStat {
                        content,
                        ..Default::default()
                    });
                v.zones.insert(z.name.clone());
                v.records += 1;
                v.names.insert(sub.clone());
                s.subs
                    .entry(t.clone())
                    .or_default()
                    .entry(sub)
                    .or_default()
                    .insert(z.name.clone());
                s.types.entry(t).or_default().insert(z.name.clone());
            }
        }
        s
    }

    /// Bir tipte kaç alan adında kayıt var.
    pub fn type_zones(&self, t: &str) -> usize {
        self.types
            .get(&t.trim().to_ascii_uppercase())
            .map(|z| z.len())
            .unwrap_or(0)
    }

    /// Bir tipte bu kısa adın görüldüğü alan adı sayısı.
    pub fn sub_zones(&self, t: &str, sub: &str) -> usize {
        self.subs
            .get(&t.trim().to_ascii_uppercase())
            .and_then(|m| m.get(sub))
            .map(|z| z.len())
            .unwrap_or(0)
    }

    /// En sık kısa adlar.
    pub fn top_subs(&self, t: &str, n: usize) -> Vec<(String, usize)> {
        let mut v: Vec<(String, usize)> = self
            .subs
            .get(&t.trim().to_ascii_uppercase())
            .map(|m| m.iter().map(|(k, z)| (k.clone(), z.len())).collect())
            .unwrap_or_default();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v.truncate(n);
        v
    }
}

/// Tip + ad desenine uyan değerler. `scope`: yalnız bu kapsamdaki alan adları (None = tümü).
/// Dönüş: en çok görülen üstte (içerik, alan adı sayısı, kayıt sayısı, örnek adlar).
pub fn values(
    c: &RecordCache,
    rtype: &str,
    name: &str,
    scope: Option<&ZoneSelector>,
    n: usize,
) -> Vec<ValueStat> {
    let mut m: BTreeMap<String, ValueStat> = BTreeMap::new();
    for (z, recs) in c.ok_zones() {
        if scope.is_some_and(|s| !s.matches(&z.name, &z.status)) {
            continue;
        }
        let pat = NamePattern::parse(if name.trim().is_empty() { "*" } else { name }, &z.name);
        for r in recs {
            if !same_type(&r.record_type, rtype) || !pat.matches(&r.name, &z.name) {
                continue;
            }
            let content = normalize_content(&r.record_type, &r.content);
            let v = m.entry(content.clone()).or_insert_with(|| ValueStat {
                content,
                ..Default::default()
            });
            v.zones.insert(z.name.clone());
            v.records += 1;
            v.names.insert(relative_name(&r.name, &z.name));
        }
    }
    let mut v: Vec<ValueStat> = m.into_values().collect();
    v.sort_by(|a, b| {
        b.zones
            .len()
            .cmp(&a.zones.len())
            .then(b.records.cmp(&a.records))
            .then(a.content.cmp(&b.content))
    });
    v.truncate(n);
    v
}

/// Bir alan adında desene uyan adlar (`alpha.com.tr'de uyan adlar: @, www`).
pub fn names_in_zone(c: &RecordCache, zone: &str, rtype: &str, name: &str) -> Vec<String> {
    let mut out = BTreeSet::new();
    for (z, recs) in c.ok_zones() {
        if z.name != zone {
            continue;
        }
        let pat = NamePattern::parse(name, &z.name);
        for r in recs {
            if same_type(&r.record_type, rtype) && pat.matches(&r.name, &z.name) {
                out.insert(relative_name(&r.name, &z.name));
            }
        }
    }
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::screens::editor::tests::f_kural_cache;

    #[test]
    fn summary_and_values_from_cache() {
        let c = f_kural_cache();
        let s = Summary::build(&c);
        assert_eq!(s.type_zones("A"), 5);
        assert_eq!(s.sub_zones("A", "www"), 2);
        let v = values(&c, "A", "*", None, 5);
        assert_eq!(v[0].content, "203.0.113.10");
        assert_eq!(v[0].zones.len(), 4, "{v:?}");
        let scope = ZoneSelector {
            include: vec!["ornek.com.tr".into()],
            ..Default::default()
        };
        let v = values(&c, "A", "@", Some(&scope), 5);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].records, 1);
        assert_eq!(
            names_in_zone(&c, "alpha.com.tr", "A", "*"),
            vec!["@".to_string(), "www".to_string()]
        );
    }
}
