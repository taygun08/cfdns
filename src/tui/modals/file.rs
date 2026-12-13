//! W-DOSYA — dosyaya kaydet / dosya ac.
//!
//! Kurallar: var olan dosyanin uzerine YAZILMAZ (`✗ Bu dosya zaten var; başka bir ad girin.`,
//! Kaydet devre disi). Istisnalar: isin kendi dosyasi (`✓ İşin kendi dosyası güncellenecek`) ve
//! "Örnek iş dosyası yaz" kipi (CLI `job new --force`: `⚠ Bu dosya var` + "üzerine yazılsın mı?").
//! `~` genisletilir; goreli yol calisma dizinine goredir.

use std::path::{Path, PathBuf};

use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::Frame;

use super::{theme_of, Dialog, DialogButton, LAYER};
use crate::tui::action::{Action, FilePurpose, FileSpec, ModalResult, Nav};
use crate::tui::app::{App, StatusLevel};
use crate::tui::hit::{ButtonId, FieldId, HitMap, HitTarget};
use crate::tui::input::TextInput;
use crate::tui::screen::Modal;
use crate::tui::widgets::field::{render_input, render_status, FieldStatus};

pub struct FileModal {
    spec: FileSpec,
    input: TextInput,
    /// "İş dosyası aç": aday dosya listesinde imlec (None = liste odakta degil).
    pick: Option<usize>,
    /// 0 = metin alani, 1.. = dugmeler
    focus: usize,
    dlg: Dialog,
    /// Ornek is kipinde "üzerine yazılsın mı?" adimi.
    confirm_overwrite: bool,
    error: Option<String>,
}

pub fn title(p: &FilePurpose) -> &'static str {
    match p {
        FilePurpose::SaveJob => "İş tanımını kaydet",
        FilePurpose::ExportPlan => "Önizlemeyi dosyaya kaydet (JSON)",
        FilePurpose::ExportJson(_) => "Arama sonuçlarını kaydet (JSON)",
        FilePurpose::ExampleJob => "Örnek iş dosyası yaz",
        FilePurpose::OpenJob => "İş dosyası aç",
    }
}

/// `~` genisletme.
pub fn expand_path(s: &str) -> PathBuf {
    let s = s.trim();
    // `~/` her sistemde; Windows'ta `~\` de kabul edilir.
    let rest = s
        .strip_prefix("~/")
        .or_else(|| s.strip_prefix("~\\").filter(|_| cfg!(windows)));
    if let Some(rest) = rest {
        if let Some(h) = dirs::home_dir() {
            return h.join(rest);
        }
    }
    PathBuf::from(s)
}

/// Klasoru ekranda gosterir: gercek (mutlak) yol, ev dizini `~` ile kisaltilir.
fn folder_text(dir: Option<&Path>) -> String {
    let d = dir.map(Path::to_path_buf).unwrap_or_default();
    let abs = if d.is_absolute() {
        d
    } else {
        std::env::current_dir().map(|c| c.join(&d)).unwrap_or(d)
    };
    let abs = PathBuf::from(
        abs.to_string_lossy()
            .trim_end_matches("/.")
            .trim_end_matches("\\.")
            .trim_end_matches(['/', std::path::MAIN_SEPARATOR])
            .to_string(),
    );
    let s = match dirs::home_dir().and_then(|h| abs.strip_prefix(&h).ok().map(Path::to_path_buf)) {
        Some(r) if r.as_os_str().is_empty() => "~".to_string(),
        Some(r) => format!("~{}{}", std::path::MAIN_SEPARATOR, r.display()),
        None => abs.display().to_string(),
    };
    // Uzun yol baştan kısaltılır: sonu (klasörün adı) ve "klasörüne yazılacak" görünür kalır.
    let n = s.chars().count();
    let s = if n > 28 {
        format!("…{}", s.chars().skip(n - 27).collect::<String>())
    } else {
        s
    };
    format!("{s}/")
}

/// Klasordeki (ya da yazilan onekle baslayan) `.toml` dosyalari (W-DOSYA "İş dosyası aç").
pub fn open_candidates(raw: &str) -> Vec<PathBuf> {
    let raw = raw.trim();
    let path = expand_path(if raw.is_empty() { "." } else { raw });
    let (dir, prefix) = if path.is_dir() {
        (path.clone(), String::new())
    } else {
        let d = path
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let pre = path
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        (d, pre)
    };
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return vec![];
    };
    let mut v: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "toml"))
        .filter(|p| {
            p.file_name()
                .is_some_and(|f| f.to_string_lossy().starts_with(&prefix))
        })
        .collect();
    v.sort();
    // `./x` yerine `x`; kullanicinin yazdigi klasor biciminde kalsin.
    v.into_iter()
        .map(|p| p.strip_prefix("./").map(Path::to_path_buf).unwrap_or(p))
        .collect()
}

/// Kaydedilen is dosyasi "Kayıtlı işlerim" listesinde gorunur mu (is klasorlerinden birinde mi)?
fn in_job_dirs(app: &App, path: &Path) -> bool {
    let parent = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let canon = |p: &Path| {
        let abs = if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|c| c.join(p))
                .unwrap_or(p.to_path_buf())
        };
        abs.canonicalize().unwrap_or(abs)
    };
    let pc = canon(&parent);
    crate::tui::app::job_dirs(&app.config_path)
        .iter()
        .any(|d| canon(d) == pc)
}

/// Anlik kontrol satiri. (seviye, metin, kaydet etkin mi)
pub fn check_path(app: &App, p: &FilePurpose, raw: &str) -> FieldStatus {
    let raw = raw.trim();
    if raw.is_empty() {
        return FieldStatus::err("Dosya yolu boş olamaz.");
    }
    let path = expand_path(raw);
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .map(Path::to_path_buf);
    let dir_txt = folder_text(dir.as_deref());
    if let FilePurpose::OpenJob = p {
        if path.is_file() {
            return FieldStatus::ok("Dosya bulundu");
        }
        let n = open_candidates(raw).len();
        if path.is_dir() {
            return if n > 0 {
                FieldStatus::warn(format!(
                    "Bu bir klasör: içindeki {n} iş dosyasından birini ↓ ile seçin"
                ))
            } else {
                FieldStatus::err("Bu klasörde iş dosyası (.toml) yok")
            };
        }
        return if n > 0 {
            FieldStatus::warn(format!("Tam ad değil: {n} eşleşen dosya var, ↓ ile seçin"))
        } else {
            FieldStatus::err("Dosya bulunamadı")
        };
    }
    if path.exists() {
        let own = matches!(p, FilePurpose::SaveJob)
            && app.job.as_ref().and_then(|j| j.path.as_deref()) == Some(path.as_path());
        if own {
            return FieldStatus::ok("İşin kendi dosyası güncellenecek");
        }
        if matches!(p, FilePurpose::ExampleJob) {
            return FieldStatus::warn("Bu dosya var");
        }
        return FieldStatus::err("Bu dosya zaten var; başka bir ad girin.");
    }
    match &dir {
        Some(d) if !d.exists() => FieldStatus::warn(format!("{dir_txt} klasörü oluşturulacak")),
        Some(d)
            if std::fs::metadata(d)
                .map(|m| m.permissions().readonly())
                .unwrap_or(false) =>
        {
            FieldStatus::err("Bu klasöre yazma izni yok")
        }
        _ => FieldStatus::ok(format!("{dir_txt} klasörüne yazılacak (yeni dosya)")),
    }
}

pub fn modal(spec: FileSpec) -> FileModal {
    let action = if matches!(spec.purpose, FilePurpose::OpenJob) {
        "Aç"
    } else {
        "Kaydet"
    };
    let mut dlg = Dialog::new(
        title(&spec.purpose),
        vec![],
        vec![
            DialogButton::new("ok", action),
            DialogButton::new("cancel", "Vazgeç"),
        ],
        1,
    );
    dlg.width = 70;
    FileModal {
        // Kaydetme yollari onerilir: oneri secili baslar (ilk tus yerine yazar).
        input: if matches!(spec.purpose, FilePurpose::OpenJob) {
            TextInput::new(&spec.suggested)
        } else {
            TextInput::prefilled(&spec.suggested)
        },
        pick: None,
        spec,
        focus: 0,
        dlg,
        confirm_overwrite: false,
        error: None,
    }
}

impl FileModal {
    fn candidates(&self) -> Vec<PathBuf> {
        if !matches!(self.spec.purpose, FilePurpose::OpenJob) {
            return vec![];
        }
        if expand_path(self.input.value()).is_file() {
            return vec![];
        }
        open_candidates(self.input.value())
    }

    fn pick_path(&mut self, i: usize) {
        if let Some(p) = self.candidates().get(i) {
            self.input = TextInput::new(&p.display().to_string());
            self.error = None;
        }
        self.pick = None;
        self.focus = 0;
    }

    fn body(&self) -> Vec<String> {
        let mut l = vec!["Dosya yolu:".to_string()];
        if self.confirm_overwrite {
            l = vec![
                "Dosya var; üzerine yazılsın mı?".into(),
                self.input.trimmed(),
            ];
        }
        l
    }

    fn submit(&mut self, app: &mut App) -> ModalResult {
        let st = check_path(app, &self.spec.purpose, self.input.value());
        if st.level == StatusLevel::Error {
            self.error = Some(st.text);
            return ModalResult::Stay;
        }
        let path = expand_path(self.input.value());
        let res = match &self.spec.purpose {
            FilePurpose::SaveJob => app.save_job(&path),
            FilePurpose::ExportPlan => match app.plan_json() {
                Some(v) => app.write_json_new(&path, &v),
                None => Err("Kaydedilecek önizleme yok.".into()),
            },
            FilePurpose::ExportJson(v) => {
                let v = v.clone();
                app.write_json_new(&path, &v)
            }
            FilePurpose::ExampleJob => {
                if path.exists() && !self.confirm_overwrite {
                    self.confirm_overwrite = true;
                    self.dlg.buttons[0].label = "Üzerine yaz".into();
                    self.dlg.buttons[0].danger = true;
                    self.dlg.focus = 1;
                    self.focus = 2;
                    return ModalResult::Stay;
                }
                app.write_example_job(&path, self.confirm_overwrite)
            }
            FilePurpose::OpenJob => app.load_job(&path),
        };
        match res {
            Ok(()) => match self.spec.then.take() {
                Some(n) => ModalResult::CloseThen(*n),
                None => ModalResult::Answer(ButtonId("ok")),
            },
            Err(e) => {
                self.error = Some(e);
                ModalResult::Stay
            }
        }
    }
}

impl Modal for FileModal {
    fn id(&self) -> &'static str {
        "file"
    }
    fn focus_in_text(&self) -> bool {
        self.focus == 0 && !self.confirm_overwrite
    }
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        self.dlg.lines = self.body();
        self.dlg.focus = if self.focus == 0 {
            usize::MAX
        } else {
            self.focus - 1
        };
        let cands = self.candidates();
        let shown = cands.len().min(5);
        let (_, r) = self
            .dlg
            .render_with(f, area, &theme, hits, 4 + shown as u16);
        if r.height == 0 {
            return;
        }
        if !self.confirm_overwrite {
            let fr = Rect::new(r.x + 1, r.y, r.width.saturating_sub(2), 1);
            render_input(
                f,
                fr,
                &theme,
                hits,
                LAYER,
                FieldId("file.path"),
                &self.input,
                fr.width.saturating_sub(4),
                self.focus == 0,
                true,
            );
            let st = match &self.error {
                Some(e) => FieldStatus::err(e.clone()),
                None => check_path(app, &self.spec.purpose, self.input.value()),
            };
            if r.height > 1 {
                render_status(f, r.x + 1, r.y + 1, r.width.saturating_sub(2), &theme, &st);
            }
            if r.height > 2 && matches!(self.spec.purpose, FilePurpose::SaveJob) {
                let path = expand_path(self.input.value());
                let hint = if in_job_dirs(app, &path) {
                    "Bu klasördeki işler \"Kayıtlı işlerim\" listesinde görünür."
                } else {
                    "Bu klasör listede görünmez; sonra \"Başka dosya aç…\" ile açabilirsiniz."
                };
                f.buffer_mut().set_line(
                    r.x + 1,
                    r.y + 2,
                    &Line::styled(hint, theme.dim()),
                    r.width.saturating_sub(2),
                );
            }
            if r.height > 2 && !cands.is_empty() {
                // Aday dosyalar: tik ya da ↓ + Enter ile secilir (dosya secici).
                for (i, p) in cands.iter().take(shown).enumerate() {
                    let y = r.y + 2 + i as u16;
                    if y >= r.y + r.height {
                        break;
                    }
                    let cur = self.pick == Some(i);
                    let t = format!("{} {}", if cur { theme.g.cursor } else { " " }, p.display());
                    let rr = Rect::new(r.x + 1, y, r.width.saturating_sub(2), 1);
                    f.buffer_mut().set_line(
                        rr.x,
                        rr.y,
                        &Line::styled(t, if cur { theme.selected() } else { theme.base() }),
                        rr.width,
                    );
                    hits.add(
                        rr,
                        LAYER,
                        HitTarget::Row {
                            list: crate::tui::hit::ListId("file.pick"),
                            index: i,
                        },
                    );
                }
                if cands.len() > shown {
                    let y = r.y + 2 + shown as u16;
                    if y < r.y + r.height {
                        f.buffer_mut().set_line(
                            r.x + 1,
                            y,
                            &Line::styled(
                                format!(
                                    "  … {} dosya daha (adın başını yazın)",
                                    cands.len() - shown
                                ),
                                theme.dim(),
                            ),
                            r.width.saturating_sub(2),
                        );
                    }
                }
            }
            if r.height > 2 && matches!(self.spec.purpose, FilePurpose::ExportPlan) {
                f.buffer_mut().set_line(
                    r.x + 1,
                    r.y + 2,
                    &Line::styled(
                        "Teknik biçimde (JSON) kaydedilir. Hiçbir şey değişmez.",
                        theme.dim(),
                    ),
                    r.width.saturating_sub(2),
                );
            }
        }
        // Kaydet: hatali yolda devre disi gorunur
        let st = check_path(app, &self.spec.purpose, self.input.value());
        self.dlg.buttons[0].enabled = st.level != StatusLevel::Error;
    }
    fn on_action(&mut self, act: &Action, app: &mut App) -> ModalResult {
        let n = self.dlg.buttons.len() + 1;
        // Aday dosya listesi (İş dosyası aç): ↓/↑ gezinir, Enter secer, tik secer.
        let nc = self.candidates().len().min(5);
        if let Action::Click {
            target: HitTarget::Row { list, index },
            ..
        } = act
        {
            if list.0 == "file.pick" {
                self.pick_path(*index);
                return ModalResult::Stay;
            }
        }
        if nc > 0 && self.focus == 0 {
            match (act, self.pick) {
                (Action::Down, None) => {
                    self.pick = Some(0);
                    return ModalResult::Stay;
                }
                (Action::Down, Some(i)) => {
                    self.pick = Some((i + 1).min(nc - 1));
                    return ModalResult::Stay;
                }
                (Action::Up, Some(0)) => {
                    self.pick = None;
                    return ModalResult::Stay;
                }
                (Action::Up, Some(i)) => {
                    self.pick = Some(i - 1);
                    return ModalResult::Stay;
                }
                (Action::Activate | Action::Toggle, Some(i)) => {
                    self.pick_path(i);
                    return ModalResult::Stay;
                }
                (Action::Back, Some(_)) => {
                    self.pick = None;
                    return ModalResult::Stay;
                }
                _ => {}
            }
        }
        if !matches!(act, Action::Tick) {
            self.pick = None;
        }
        match act {
            Action::FocusNext | Action::Down => {
                self.focus = (self.focus + 1) % n;
                if self.confirm_overwrite && self.focus == 0 {
                    self.focus = 1;
                }
                ModalResult::Stay
            }
            Action::FocusPrev | Action::Up => {
                self.focus = (self.focus + n - 1) % n;
                if self.confirm_overwrite && self.focus == 0 {
                    self.focus = n - 1;
                }
                ModalResult::Stay
            }
            Action::Back => ModalResult::Close,
            Action::Click {
                target: HitTarget::Field(FieldId("file.path")),
                ..
            } => {
                self.focus = 0;
                if let Some(c) = app.click_col {
                    self.input.click_at(c as usize, 60);
                }
                ModalResult::Stay
            }
            Action::Input(k) if self.focus == 0 => {
                self.input.handle_key(*k);
                self.error = None;
                ModalResult::Stay
            }
            Action::Paste(s) if self.focus == 0 => {
                self.input.paste(s);
                self.error = None;
                ModalResult::Stay
            }
            Action::Activate if self.focus == 0 => self.submit(app),
            Action::Activate | Action::Toggle => {
                if self.focus == 1 {
                    self.submit(app)
                } else {
                    ModalResult::Close
                }
            }
            Action::Left | Action::Right if self.focus > 0 => {
                self.focus = if self.focus == 1 { 2 } else { 1 };
                ModalResult::Stay
            }
            Action::Press(ButtonId("ok")) => self.submit(app),
            Action::Press(_) => ModalResult::Close,
            _ => ModalResult::Stay,
        }
    }
}

/// `FileSpec` kisa yolu.
pub fn spec(purpose: FilePurpose, suggested: impl Into<String>, then: Option<Nav>) -> FileSpec {
    FileSpec {
        purpose,
        suggested: suggested.into(),
        then: then.map(Box::new),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::testkit::test_app;

    #[test]
    fn folder_text_is_real_folder_and_not_doubled() {
        let app = test_app();
        let st = check_path(&app, &FilePurpose::ExportPlan, "plan-xyz-test-yok.json");
        assert!(!st.text.contains("klasörüne klasörüne"), "{}", st.text);
        assert!(
            st.text.ends_with("/ klasörüne yazılacak (yeni dosya)"),
            "{}",
            st.text
        );
        assert!(!st.text.starts_with("çalışma"), "{}", st.text);
    }

    #[test]
    fn open_lists_toml_files_in_folder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.toml"), "x").unwrap();
        std::fs::write(dir.path().join("a.toml"), "x").unwrap();
        std::fs::write(dir.path().join("c.txt"), "x").unwrap();
        let d = format!("{}/", dir.path().display());
        let c = open_candidates(&d);
        assert_eq!(c.len(), 2);
        assert!(c[0].ends_with("a.toml"));
        let app = test_app();
        let st = check_path(&app, &FilePurpose::OpenJob, &d);
        assert_eq!(st.level, StatusLevel::Warn, "{}", st.text);
        assert!(st.text.contains("2 iş dosyası"), "{}", st.text);
        // önek: "<dir>/b" → b.toml
        let c = open_candidates(&format!("{d}b"));
        assert_eq!(c.len(), 1);
        // pencerede ↓ + Enter ile seçilir
        let mut m = modal(spec(FilePurpose::OpenJob, d.clone(), None));
        let mut app = test_app();
        m.on_action(&Action::Down, &mut app);
        m.on_action(&Action::Activate, &mut app);
        assert!(m.input.value().ends_with("a.toml"), "{}", m.input.value());
    }
}
