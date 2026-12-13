//! E1 iç durumu: odak, görünüm, taslakta geri/ileri yığını, yürüyüş.

use crate::job::MatchMode;
use crate::tui::draft::{ActDraft, ActField, ActKind, ChipId, JobDraft};
use crate::tui::hit::ButtonId;

/// Kural panelinin görünümü (kenara gömülü sekmeler).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Sentence,
    Table,
    Live,
    Toml,
}

impl View {
    pub fn title(self) -> &'static str {
        match self {
            View::Sentence => "Cümle",
            View::Table => "Tablo",
            View::Live => "Canlı",
            View::Toml => "TOML",
        }
    }
}

/// Odak (Tab sırası: şerit/sol tablo → başlık → sekmeler → parçalar/gövde → kenar düğmeleri).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// Kural şeridi (Narrow) / sol Kurallar tablosu (Medium, Wide).
    Strip,
    /// Panel başlığı (kural adı).
    Title,
    /// Panel sekmeleri.
    Views,
    Chip(ChipId),
    /// Gövde: başlangıç listesi, İş'in kurallar tablosu, Tablo/Canlı/TOML içeriği.
    Body,
    Edge(ButtonId),
}

/// Taslakta geri / ileri (Ctrl+Z / Ctrl+Y). En az 100 adım; silinen kural da geri gelir.
#[derive(Debug, Clone, Default)]
pub struct Undo {
    back: Vec<JobDraft>,
    fwd: Vec<JobDraft>,
}

pub const UNDO_MAX: usize = 200;

impl Undo {
    /// Değişiklikten ÖNCEKİ hâli kaydeder.
    pub fn push(&mut self, before: JobDraft) {
        if self.back.last() == Some(&before) {
            return;
        }
        self.back.push(before);
        if self.back.len() > UNDO_MAX {
            self.back.remove(0);
        }
        self.fwd.clear();
    }

    pub fn undo(&mut self, cur: &JobDraft) -> Option<JobDraft> {
        let prev = self.back.pop()?;
        self.fwd.push(cur.clone());
        Some(prev)
    }

    pub fn redo(&mut self, cur: &JobDraft) -> Option<JobDraft> {
        let next = self.fwd.pop()?;
        self.back.push(cur.clone());
        Some(next)
    }

    /// Son kaydı (değişiklikten önceki hâli) ileri yığınına koymadan geri alır: hemen
    /// vazgeçilen ekleme (ör. yeni eylemin ilk penceresinde Esc) iz bırakmaz.
    pub fn drop_last(&mut self) -> Option<JobDraft> {
        self.back.pop()
    }

    pub fn can_undo(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.fwd.is_empty()
    }

    pub fn depth(&self) -> usize {
        self.back.len()
    }
}

/// Yeni eylem satırının yürüyüşünde tür seçildikten sonraki adımlar (§3.7):
/// Tip → Ad → (DEĞİŞTİR/SİL: Seçim) → (AYARLA/DEĞİŞTİR: Yeni değer).
pub fn act_walk_after_kind(ai: usize, a: &ActDraft) -> Vec<ChipId> {
    let mut v = vec![
        ChipId::Act(ai, ActField::Type),
        ChipId::Act(ai, ActField::Name),
    ];
    if a.kind != ActKind::Upsert {
        v.push(ChipId::Act(ai, ActField::Select));
    }
    if a.kind != ActKind::Delete {
        v.push(ChipId::Act(ai, ActField::Content));
    }
    v
}

/// AYARLA + TXT'de "hangisi" değerden önerilir (yeni değerden sonra).
pub fn needs_select_after_content(a: &ActDraft) -> bool {
    a.kind == ActKind::Upsert && a.is_txt() && a.sel_mode == MatchMode::Any
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::draft::RuleDraft;

    #[test]
    fn undo_redo_100_steps_and_deleted_rule_returns() {
        let mut u = Undo::default();
        let mut d = JobDraft::default();
        d.rules.push(RuleDraft {
            name: "silinecek".into(),
            ..Default::default()
        });
        for i in 0..120 {
            u.push(d.clone());
            d.name = format!("ad-{i}");
        }
        // Kuralı sil
        u.push(d.clone());
        d.rules.clear();
        let mut cur = d.clone();
        cur = u.undo(&cur).unwrap();
        assert_eq!(cur.rules[0].name, "silinecek");
        for _ in 0..100 {
            cur = u.undo(&cur).unwrap();
        }
        assert_eq!(cur.name, "ad-19");
        for _ in 0..101 {
            cur = u.redo(&cur).unwrap();
        }
        assert!(cur.rules.is_empty());
        assert!(!u.can_redo());
    }
}
