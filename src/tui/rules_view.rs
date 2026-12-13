//! Kural görünümü yardımcıları (§6.3): plan kalemini, alan adı raporunu ve günlük kaydını
//! kurala bağlar. P1/O1/U1/U2 (G2), G2 işlem ayrıntısı (G1) ve E1 aynı kaynağı kullanır.
//!
//! Hepsi saf; motor değişikliği gerektirmez (§5.4). Gövdeler `text::plan_text`'tedir.

pub use crate::tui::text::plan_text::{
    item_rule, per_rule_counts, rule_count, rule_label, rule_outcomes, short_label, RuleCounts,
    RuleOutcome,
};

/// Plan notundan kural indeksi (0 tabanlı): `"Kural 2 'A taşıma': …"` → `Some(1)`.
/// Eski notlarda (kural öneki yok) `None`.
pub fn rule_from_note(note: &str) -> Option<usize> {
    let r = note.strip_prefix("Kural ")?;
    r.split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse::<usize>()
        .ok()?
        .checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_from_note_reads_prefix() {
        assert_eq!(
            rule_from_note("Kural 2 'A taşıma': A @ güncellenir"),
            Some(1)
        );
        assert_eq!(rule_from_note("Kural 1: x"), Some(0));
        assert_eq!(rule_from_note("Kural 0: x"), None);
        assert_eq!(rule_from_note("_dmarc TXT güncellenir"), None);
        assert_eq!(rule_label(None, 2), "Kural 3");
    }
}
