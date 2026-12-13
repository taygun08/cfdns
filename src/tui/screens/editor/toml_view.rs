//! TOML sekmesi: kuralın (ya da tüm işin) dosyaya yazılacak hali — salt okunur, kaydırılabilir.
//! Taslak geçersizse sorunlar `# ✗ …` yorum satırlarıyla gösterilir. Kaydedince dosya hep
//! `[[rules]]` biçiminde yazılır.

use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::Frame;

use super::{Editor, TOML};
use crate::tui::app::App;
use crate::tui::hit::{HitMap, HitTarget};
use crate::tui::theme::{Theme, Tok};
use crate::tui::widgets::panel;
use crate::tui::widgets::scrollbar;

#[derive(serde::Serialize)]
struct RulesOnly<'a> {
    rules: Vec<&'a crate::job::Rule>,
}

impl Editor {
    /// Seçili kuralın TOML satırları (`[[rules]] …`).
    pub fn rule_toml_lines(&self, app: &App) -> Vec<String> {
        let job = self.draft.to_job_lenient(&self.account(app));
        let Some(ri) = self.rule_idx() else {
            return job
                .to_toml()
                .unwrap_or_default()
                .lines()
                .map(String::from)
                .collect();
        };
        let mut out: Vec<String> = self
            .issues
            .iter()
            .filter(|i| i.rule == Some(ri) && i.is_error())
            .map(|i| format!("# ✗ {}", i.msg))
            .collect();
        let r = &job.rules[ri];
        let s = toml::to_string_pretty(&RulesOnly { rules: vec![r] }).unwrap_or_default();
        out.extend(s.lines().map(String::from));
        out
    }

    /// Sekmede gösterilen satırlar.
    pub fn toml_lines(&self, app: &App) -> Vec<String> {
        if self.toml_all {
            let job = self.draft.to_job_lenient(&self.account(app));
            let mut out: Vec<String> = self
                .issues
                .iter()
                .filter(|i| i.is_error())
                .map(|i| format!("# ✗ {}", crate::tui::draft::issue_place(i) + ": " + &i.msg))
                .collect();
            out.extend(job.to_toml().unwrap_or_default().lines().map(String::from));
            out
        } else {
            self.rule_toml_lines(app)
        }
    }

    pub(super) fn render_toml(
        &mut self,
        f: &mut Frame,
        outer: Rect,
        inner: Rect,
        app: &App,
        t: &Theme,
        hits: &mut HitMap,
    ) {
        let lines = self.toml_lines(app);
        let n = lines.len();
        let h = inner.height as usize;
        self.toml_cur.view_h = h;
        let max_off = n.saturating_sub(h);
        // İmleç = ilk görünen satır (salt okunur metin).
        self.toml_cur.offset = self.toml_cur.cursor.min(max_off);
        self.toml_cur.cursor = self.toml_cur.offset;
        let w = inner.width.saturating_sub(1);
        for (i, l) in lines.iter().skip(self.toml_cur.offset).take(h).enumerate() {
            let st = if l.starts_with("# ✗") {
                t.danger()
            } else if l.starts_with('[') {
                t.bold()
            } else {
                t.base()
            };
            f.buffer_mut().set_line(
                inner.x,
                inner.y + i as u16,
                &Line::from(Span::styled(l.clone(), st)),
                w,
            );
        }
        hits.add(inner, 0, HitTarget::Scroll(TOML.scroll_id()));
        if n > h {
            scrollbar::render(
                f,
                outer,
                t,
                hits,
                0,
                TOML.scroll_id(),
                n,
                self.toml_cur.offset,
                h,
            );
            panel::bottom_right(
                f,
                outer,
                Line::from(Span::styled(
                    scrollbar::position_text(n, self.toml_cur.offset, h),
                    t.tok(Tok::Muted),
                )),
            );
        }
    }
}
