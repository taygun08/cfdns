//! I1 — Kayıtlı işlerim (v2 §4.6: panel + tablo, kural sayısı, `eski biçim`
//! etiketi, "Bu iş ne yapar?" panelinde kural başına cümle). v1 §3.B I1 davranışı aynen korunur.
//!
//! - Liste: `app::job_dirs(&app.config_path)` + `app::scan_job_files(..)`; bellekteki
//!   kaydedilmemiş iş (`app.job` dosyasız/kirli) `●` ile (dosyasızsa en üstte).
//! - Dosyalar TOML olarak okunur; geçerli TOML ama `validate()` hatalıysa panel sorunları
//!   Türkçe gösterir (`[ Düzenle ]` etkin, `[ Önizle ]` devre dışı). Okunamayan dosya asla silinmez.
//! - Kirli iş varken başka iş açılırsa önce W-KAYIT ("devam et"), ardından kısa onay: "Başka işi aç".
//! - Ekran her öne geldiğinde liste yenilenir (`on_show`).

use std::path::{Path, PathBuf};

use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::Frame;

use crate::job::Job;
use crate::tui::action::{
    Action, AskSpec, EditorStart, FilePurpose, FileSpec, ModalKind, Nav, Prefill, StartPoint,
    Target,
};
use crate::tui::app::{job_dirs, scan_job_files, App, LoadedJob};
use crate::tui::hit::{ButtonId, HitMap, ListId};
use crate::tui::modals::theme_of;
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::screens::editor::preview_flow;
use crate::tui::text::job_text::{
    action_bullets_tr, job_sentence_tr, rule_sentence_tr, validation_issues,
};
use crate::tui::text::{truncate, wrap_text};
use crate::tui::theme::{Theme, Tok};
use crate::tui::widgets::check_list::{ListCursor, ListEvent};
use crate::tui::widgets::empty;
use crate::tui::widgets::panel::{self, Panel};
use crate::tui::widgets::table::{self, Column, TableSpec};
use ratatui::layout::{Constraint, Layout};
use ratatui::text::Span;

const LIST: ListId = ListId("i1.list");
const B_PREVIEW: ButtonId = ButtonId("i1.preview");
const B_EDIT: ButtonId = ButtonId("i1.edit");
const B_NEW: ButtonId = ButtonId("i1.new");
const B_REFRESH: ButtonId = ButtonId("i1.refresh");
const B_BACK: ButtonId = ButtonId("i1.back");
const B_OPEN: ButtonId = ButtonId("i1.open");
const B_EXAMPLE: ButtonId = ButtonId("i1.example");
const B_COPY: ButtonId = ButtonId("i1.copy");

/// Dosyanın okunma sonucu.
#[derive(Debug, Clone)]
pub enum Entry {
    Ok(Job),
    /// Geçerli TOML, `validate()` hatalı: (iş, Türkçe sorunlar).
    Invalid(Job, Vec<String>),
    /// Okunamadı / çözümlenemedi: hata metni.
    Unreadable(String),
}

#[derive(Debug, Clone)]
pub struct JobRow {
    pub path: Option<PathBuf>,
    pub entry: Entry,
    /// Bellekte kaydedilmemiş değişiklik (●).
    pub unsaved: bool,
    /// Dosya eski biçimde (en üstte `[[conditions]]`/`[[actions]]`).
    pub legacy: bool,
}

impl JobRow {
    fn job(&self) -> Option<&Job> {
        match &self.entry {
            Entry::Ok(j) | Entry::Invalid(j, _) => Some(j),
            Entry::Unreadable(_) => None,
        }
    }
}

/// Bir iş dosyasını okur (TOML + doğrulama ayrı).
pub fn read_entry(path: &Path) -> Entry {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => return Entry::Unreadable(format!("Dosya okunamadı: {e}")),
    };
    let job: Job = match toml::from_str(&text) {
        Ok(j) => j,
        Err(e) => return Entry::Unreadable(format!("TOML çözümlenemedi:\n{e}")),
    };
    match job.validate() {
        Ok(()) => Entry::Ok(job),
        Err(e) => {
            let v = validation_issues(&format!("{e:#}"))
                .into_iter()
                .map(|(_, m)| m)
                .collect();
            Entry::Invalid(job, v)
        }
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

/// Ev klasörünü `~` ile kısaltır.
fn short_path(p: &Path) -> String {
    if let Some(h) = dirs::home_dir() {
        if let Ok(rest) = p.strip_prefix(&h) {
            return format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display());
        }
    }
    p.display().to_string()
}

/// Ne yapılacak (kaydedilmemiş iş sorusundan sonra).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Intent {
    Preview,
    Edit,
    Copy,
    OpenFile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    List,
    Open,
    Example,
    Copy,
}

pub struct Jobs {
    select: Option<PathBuf>,
    rows: Vec<JobRow>,
    cursor: ListCursor,
    focus: Option<Focus>,
    loaded: bool,
    /// Kaydedilmemiş iş sorusu bekleyen eylem.
    pending: Option<(Option<PathBuf>, Intent)>,
    /// Son W-DOSYA kipi (cevap geldiğinde ne yapılacağı) + öncesindeki dosyalar.
    file_mode: Option<(FilePurpose, Vec<PathBuf>)>,
}

/// I1 — Kayıtlı işlerim. `select`: listede seçili gelecek dosya.
pub fn new(select: Option<PathBuf>) -> Box<dyn Screen> {
    Box::new(Jobs::new(select))
}

impl Jobs {
    pub fn new(select: Option<PathBuf>) -> Self {
        Jobs {
            select,
            rows: vec![],
            cursor: ListCursor::default(),
            focus: Some(Focus::List),
            loaded: false,
            pending: None,
            file_mode: None,
        }
    }

    fn files(app: &App) -> Vec<PathBuf> {
        scan_job_files(&job_dirs(&app.config_path))
    }

    /// Listeyi yeniden tarar; seçili dosya (ya da `select`) korunur.
    fn refresh(&mut self, app: &App) {
        let keep = self
            .select
            .take()
            .or_else(|| self.current().and_then(|r| r.path.clone()));
        let keep_mem = self.current().is_some_and(|r| r.path.is_none());
        // Bellekteki iş: kirliyse içeriği ondan gösterilir (●); dosyası listede yoksa (başka
        // klasörden açılmış ya da hiç kaydedilmemiş) en üste eklenir.
        let mem = app.job.as_ref();
        let entry_of = |j: &Job| match j.validate() {
            Ok(()) => Entry::Ok(j.clone()),
            Err(e) => Entry::Invalid(
                j.clone(),
                validation_issues(&format!("{e:#}"))
                    .into_iter()
                    .map(|(_, m)| m)
                    .collect(),
            ),
        };
        let mut rows: Vec<JobRow> = vec![];
        let mut mem_used = false;
        for p in Self::files(app) {
            let mine = mem.is_some_and(|m| m.path.as_deref().is_some_and(|mp| same_file(mp, &p)));
            mem_used |= mine;
            let dirty = mine && mem.is_some_and(|m| m.dirty);
            let entry = if dirty {
                entry_of(&mem.unwrap().job)
            } else {
                read_entry(&p)
            };
            let legacy = std::fs::read_to_string(&p)
                .map(|t| crate::tui::screens::editor::is_legacy_toml(&t))
                .unwrap_or(false);
            rows.push(JobRow {
                path: Some(p),
                entry,
                unsaved: dirty,
                legacy,
            });
        }
        if let (Some(m), false) = (mem, mem_used) {
            rows.insert(
                0,
                JobRow {
                    path: m.path.clone(),
                    entry: entry_of(&m.job),
                    unsaved: m.dirty || m.path.is_none(),
                    legacy: false,
                },
            );
        }
        self.rows = rows;
        let want = keep.or_else(|| app.job.as_ref().and_then(|j| j.path.clone()));
        let idx = match want {
            Some(p) => self
                .rows
                .iter()
                .position(|r| r.path.as_deref().is_some_and(|rp| same_file(rp, &p))),
            None if keep_mem => self.rows.iter().position(|r| r.path.is_none()),
            None => None,
        };
        self.cursor.cursor = idx.unwrap_or(0);
        self.cursor.offset = 0;
        self.cursor.clamp(self.rows.len());
        if self.cursor.view_h > 0 {
            self.cursor.ensure_visible();
        }
        self.loaded = true;
    }

    fn current(&self) -> Option<&JobRow> {
        self.rows.get(self.cursor.cursor)
    }

    /// Satır bellekteki iş mi (`app.job` ile aynı)?
    fn is_loaded_row(r: &JobRow, app: &App) -> bool {
        match (&app.job, &r.path) {
            (Some(j), None) => j.path.is_none(),
            (Some(j), Some(p)) => j.path.as_deref().is_some_and(|jp| same_file(jp, p)),
            _ => false,
        }
    }

    fn preview_state(&self) -> (bool, String) {
        match self.current().map(|r| &r.entry) {
            None => (false, "Önce bir iş seçin".into()),
            Some(Entry::Unreadable(_)) => (false, "Dosya okunamadı".into()),
            Some(Entry::Invalid(..)) => (
                false,
                "İş tanımında sorun var; önce [ Düzenle ] ile düzeltin".into(),
            ),
            Some(Entry::Ok(_)) => (true, String::new()),
        }
    }

    fn edit_state(&self) -> (bool, String) {
        match self.current().map(|r| &r.entry) {
            None => (false, "Önce bir iş seçin".into()),
            Some(Entry::Unreadable(_)) => (false, "Dosya okunamadı".into()),
            Some(_) => (true, String::new()),
        }
    }

    /// Seçili satırı `app.job`'a yükler (gerekirse önce W-KAYIT). `None`: yüklendi;
    /// `Some(nav)`: yüklenmedi, bu gezinme uygulanır.
    fn load_selected(&mut self, app: &mut App, intent: Intent) -> Option<Nav> {
        let Some(r) = self.current().cloned() else {
            return Some(Nav::Stay);
        };
        if Self::is_loaded_row(&r, app) {
            return None;
        }
        if let Some(j) = app.job.as_ref().filter(|j| j.dirty) {
            let name = j.job.name.clone();
            let target = r.job().map(|j| j.name.clone()).unwrap_or_default();
            self.pending = Some((r.path.clone(), intent));
            return Some(Nav::Modal(ModalKind::Unsaved {
                job: name,
                then: Box::new(Nav::Modal(confirm_open(&target, intent))),
            }));
        }
        self.load_row(&r, app)
    }

    /// Satırı `app.job`'a yükler. `None`: yüklendi.
    fn load_row(&mut self, r: &JobRow, app: &mut App) -> Option<Nav> {
        let path = r.path.clone()?;
        match &r.entry {
            Entry::Ok(_) => app.load_job(&path).err().map(|_| Nav::Stay),
            Entry::Invalid(job, _) => {
                // Doğrulaması hatalı iş: düzenlemek için yine yüklenir (Core load_job reddeder).
                app.job = Some(LoadedJob {
                    job: job.clone(),
                    path: Some(path.clone()),
                    dirty: false,
                });
                app.set_warn(format!(
                    "İş yüklendi ama tanımında sorun var: {}",
                    path.display()
                ));
                None
            }
            Entry::Unreadable(_) => {
                app.set_warn("Dosya okunamadı");
                Some(Nav::Stay)
            }
        }
    }

    fn run(&mut self, intent: Intent, app: &mut App) -> Nav {
        match intent {
            Intent::OpenFile => return self.open_file(app),
            Intent::Preview => {
                let (ok, why) = self.preview_state();
                if !ok {
                    app.set_warn(why);
                    return Nav::Stay;
                }
            }
            Intent::Edit | Intent::Copy => {
                let (ok, why) = self.edit_state();
                if !ok {
                    app.set_warn(why);
                    return Nav::Stay;
                }
            }
        }
        if let Some(nav) = self.load_selected(app, intent) {
            return nav;
        }
        Self::after_load(intent, app)
    }

    fn after_load(intent: Intent, app: &mut App) -> Nav {
        match intent {
            Intent::Preview => preview_flow(app),
            Intent::Edit => Nav::Push(Target::Editor(EditorStart::EditLoaded { focus: None })),
            Intent::Copy => Nav::Push(Target::Editor(EditorStart::CopyLoaded)),
            Intent::OpenFile => Nav::Stay,
        }
    }

    fn open_file(&mut self, app: &mut App) -> Nav {
        if let Some(j) = app.job.as_ref().filter(|j| j.dirty) {
            self.pending = Some((None, Intent::OpenFile));
            return Nav::Modal(ModalKind::Unsaved {
                job: j.job.name.clone(),
                then: Box::new(Nav::Modal(file_spec_open())),
            });
        }
        self.file_mode = Some((FilePurpose::OpenJob, vec![]));
        Nav::Modal(file_spec_open())
    }

    fn render_panel(&self, f: &mut Frame, area: Rect, theme: &Theme, app: &App) -> u16 {
        let g = theme.g;
        let w = area.width as usize;
        let mut lines: Vec<(String, ratatui::style::Style)> = vec![];
        match self.current() {
            None => {}
            Some(r) => match &r.entry {
                Entry::Ok(j) => {
                    if j.rules.len() > 1 {
                        for (i, r) in j.rules.iter().enumerate() {
                            let on = if r.enabled { g.on } else { g.off };
                            let off = if r.enabled { "" } else { " (kapalı)" };
                            let name = if r.name.trim().is_empty() {
                                String::new()
                            } else {
                                format!("{}{off}: ", r.name.trim())
                            };
                            let text =
                                format!("{} {on} {name}{}", i + 1, rule_sentence_tr(r, r.scope(j)));
                            for l in wrap_text(&text, w) {
                                lines.push((l, if r.enabled { theme.base() } else { theme.dim() }));
                            }
                        }
                    } else {
                        for l in wrap_text(&job_sentence_tr(j), w) {
                            lines.push((l, theme.base()));
                        }
                    }
                    if let Some(a) = j.primary_actions().first() {
                        for b in action_bullets_tr(a).into_iter().take(2) {
                            for l in wrap_text(&format!("{} {b}", g.bullet), w) {
                                lines.push((l, theme.dim()));
                            }
                        }
                    }
                    if let Some(d) = j.description.as_deref().filter(|d| !d.trim().is_empty()) {
                        for l in wrap_text(&format!("Açıklama: {d}"), w) {
                            lines.push((l, theme.base()));
                        }
                    }
                    if let Some(p) = &app.profile {
                        if !j.account.trim().is_empty() && &j.account != p {
                            for l in wrap_text(
                                &format!(
                                    "{} Bu iş '{}' hesabı için yazılmış; önizleme seçili hesapla ('{p}') yapılır.",
                                    g.warn, j.account
                                ),
                                w,
                            ) {
                                lines.push((l, theme.warn()));
                            }
                        }
                    }
                }
                Entry::Invalid(_, issues) => {
                    lines.push((
                        format!("{} İş tanımında {} sorun var:", g.err, issues.len()),
                        theme.danger(),
                    ));
                    for i in issues {
                        for l in wrap_text(&format!("  {i}"), w) {
                            lines.push((l, theme.danger()));
                        }
                    }
                    lines.push((
                        "[ Düzenle ] ile kural düzenleyicide düzeltebilirsiniz.".into(),
                        theme.base(),
                    ));
                }
                Entry::Unreadable(e) => {
                    lines.push((format!("{} Bu dosya okunamadı:", g.err), theme.danger()));
                    for l in e.lines().take(4) {
                        lines.push((
                            format!("  {}", truncate(l, w.saturating_sub(2))),
                            theme.danger(),
                        ));
                    }
                    lines.push((
                        "Dosyayı bir metin düzenleyicide düzeltip [ Yenile ]'ye basın.".into(),
                        theme.base(),
                    ));
                }
            },
        }
        if self.rows.iter().any(|r| r.unsaved) {
            lines.insert(
                0,
                (
                    format!("{} = kaydedilmemiş değişiklik var", g.dot),
                    theme.dim(),
                ),
            );
        }
        // Sığmayan açıklama kesilmez: son satır "devamı var" der.
        let h = area.height as usize;
        if lines.len() > h && h > 0 {
            let more = lines.len() - (h - 1);
            lines.truncate(h - 1);
            lines.push((
                format!("… +{more} satır daha · tamamı [ Düzenle ] ya da Önizle'de"),
                theme.dim(),
            ));
        }
        let mut y = 0u16;
        for (l, st) in lines {
            if y >= area.height {
                break;
            }
            f.buffer_mut()
                .set_line(area.x, area.y + y, &Line::styled(l, st), area.width);
            y += 1;
        }
        y
    }

    /// Tablo satırı: İş adı, Kural (`4 (1○)`), Hesap, Dosya (+ `eski biçim`, `✗ n sorun`).
    fn row_cells(r: &JobRow, theme: &Theme) -> Vec<Line<'static>> {
        let (name, acc, rules) = match &r.entry {
            Entry::Ok(j) | Entry::Invalid(j, _) => {
                let off = j.rules.iter().filter(|r| !r.enabled).count();
                let n = if off > 0 {
                    format!("{} ({off}{})", j.rules.len(), theme.g.off)
                } else {
                    j.rules.len().to_string()
                };
                (j.name.clone(), j.account.clone(), n)
            }
            Entry::Unreadable(_) => (
                r.path
                    .as_ref()
                    .and_then(|p| p.file_stem())
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default(),
                format!("{} okunamadı", theme.g.err),
                "—".into(),
            ),
        };
        let mut file = match &r.path {
            Some(p) => short_path(p),
            None => "(kaydedilmedi)".into(),
        };
        if r.legacy {
            file.push_str("  eski biçim");
        }
        let file = match &r.entry {
            Entry::Invalid(_, v) => format!("{file}  {} {} sorun", theme.g.err, v.len()),
            _ => file,
        };
        let st = match r.entry {
            Entry::Unreadable(_) => theme.danger(),
            _ => theme.base(),
        };
        vec![
            Line::from(Span::styled(
                format!(
                    "{name}{}",
                    if r.unsaved {
                        format!(" {}", theme.g.dot)
                    } else {
                        String::new()
                    }
                ),
                st,
            )),
            Line::raw(rules),
            Line::from(Span::styled(acc, st)),
            Line::from(Span::styled(file, st)),
        ]
    }

    /// Liste panelinin alt kenar düğmeleri.
    fn edge_buttons(&self) -> Vec<ButtonSpec> {
        let copy_ok = self.current().is_some_and(|r| r.job().is_some());
        let mk = |id: ButtonId, l: &str| ButtonSpec {
            id,
            ..ButtonSpec::new("", l)
        };
        let mut v = vec![
            mk(B_OPEN, "Başka dosya aç…"),
            mk(B_EXAMPLE, "Örnek dosya yaz…"),
        ];
        if !self.rows.is_empty() {
            v.push(
                mk(B_COPY, "Kopyasını düzenle")
                    .enabled_if(copy_ok, "Okunamayan dosya kopyalanamaz."),
            );
        }
        v
    }
}

fn file_spec_open() -> ModalKind {
    ModalKind::File(FileSpec {
        purpose: FilePurpose::OpenJob,
        suggested: "jobs/".into(),
        then: None,
    })
}

fn confirm_open(name: &str, intent: Intent) -> ModalKind {
    let (line, label) = match intent {
        Intent::Preview => (
            format!("\"{name}\" işi açılıp önizlenecek. Önizleme hiçbir şeyi değiştirmez."),
            "Aç ve önizle",
        ),
        Intent::Edit => (
            format!("\"{name}\" işi düzenlemek için açılacak."),
            "Aç ve düzenle",
        ),
        Intent::Copy => (
            format!("\"{name}\" işinin kopyası düzenlenecek."),
            "Kopyasını düzenle",
        ),
        Intent::OpenFile => ("Başka bir iş dosyası açılacak.".to_string(), "Dosya aç"),
    };
    ModalKind::Ask(AskSpec {
        id: "i1.open_other",
        title: "Başka işi aç".into(),
        lines: vec![line],
        safe: (ButtonId("i1.open_other.no"), "Vazgeç".into()),
        danger: (ButtonId("i1.open_other.yes"), label.into()),
    })
}

impl Screen for Jobs {
    fn id(&self) -> ScreenId {
        ScreenId::Jobs
    }

    fn step(&self, _app: &App) -> StepLine {
        StepLine::from_menu("Kayıtlı işlerim", Safety::NoChange)
    }

    fn info(&self, _app: &App) -> [String; 2] {
        [
            "İş, \"EĞER … İSE …\" kurallarından oluşan bir tariftir (jobs/ klasörü).".into(),
            if self.rows.is_empty() {
                "→ Şimdi: [ Yeni (N) ] ile bir kural yazmaya başlayın ya da bir dosya açın.".into()
            } else {
                "→ Şimdi: bir iş seçip [ Önizle ]'ye basın; önizleme hiçbir şeyi değiştirmez."
                    .into()
            },
        ]
    }

    fn warnings(&self, app: &App) -> Vec<String> {
        let mut v = vec![];
        if let (Some(r), Some(p)) = (self.current(), &app.profile) {
            if let Some(j) = r.job() {
                if !Self::is_loaded_row(r, app) && !j.account.trim().is_empty() && &j.account != p {
                    v.push(format!(
                        "Bu iş '{}' hesabı için yazılmış; seçili hesap '{p}'",
                        j.account
                    ));
                }
            }
        }
        v
    }

    fn buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        let (pv, pw) = self.preview_state();
        let (ev, ew) = self.edit_state();
        vec![
            ButtonSpec::new(B_PREVIEW.0, "Önizle")
                .key('P')
                .primary()
                .enabled_if(pv, pw),
            ButtonSpec::new(B_EDIT.0, "Düzenle")
                .key('E')
                .enabled_if(ev, ew),
            ButtonSpec::new(B_NEW.0, "Yeni").key('N'),
            ButtonSpec::new(B_REFRESH.0, "Yenile").key('Y'),
            ButtonSpec::new(B_BACK.0, "Geri"),
        ]
    }

    fn idle_message(&self, _app: &App) -> Option<String> {
        Some("Önizle: neyin değişeceğini gösterir, hiçbir şeyi değiştirmez.".into())
    }

    fn key_hint(&self, _app: &App) -> Option<String> {
        Some(" ↑↓ hareket · Enter önizle · Tab sonraki · Esc geri · F1 yardım".into())
    }

    fn inline_buttons(&self, _app: &App) -> Vec<ButtonSpec> {
        self.edge_buttons()
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        if !self.loaded {
            self.refresh(app);
        }
        let edges = self.edge_buttons();
        let bottom_focus = match self.focus {
            Some(Focus::Open) => Some(B_OPEN),
            Some(Focus::Example) => Some(B_EXAMPLE),
            Some(Focus::Copy) => Some(B_COPY),
            _ => None,
        };
        let title = format!("Kayıtlı işlerim {}", self.rows.len());
        if self.rows.is_empty() {
            let inner = panel::render(
                f,
                area,
                &theme,
                hits,
                0,
                &Panel::new(&title)
                    .focused(true)
                    .bottom(&edges)
                    .bottom_focus(bottom_focus),
            );
            empty::render(
                f,
                inner,
                &theme,
                hits,
                0,
                "Henüz kayıtlı bir işiniz yok. [ Yeni (N) ] ile bir kural yazmaya başlayın. cfdns, ./jobs klasöründeki .toml dosyalarını burada gösterir.",
                &[],
            );
            return;
        }
        let list_h = (self.rows.len() as u16 + 1).clamp(2, 7) + 2;
        let [la, pa] =
            Layout::vertical([Constraint::Length(list_h), Constraint::Fill(1)]).areas(area);
        let inner = panel::render(
            f,
            la,
            &theme,
            hits,
            0,
            &Panel::new(&title)
                .focused(true)
                .bottom(&edges)
                .bottom_focus(bottom_focus),
        );
        const COLS: [Column; 4] = [
            Column::new("İş adı", Constraint::Length(18)),
            Column::new("Kural", Constraint::Length(7)),
            Column::new("Hesap", Constraint::Length(12)),
            Column::new("Dosya", Constraint::Fill(1)),
        ];
        let rows: Vec<Vec<Line>> = self
            .rows
            .iter()
            .map(|r| Self::row_cells(r, &theme))
            .collect();
        table::render(
            f,
            inner,
            &theme,
            hits,
            0,
            &TableSpec {
                list: LIST,
                columns: &COLS,
                rows,
                focused: self.focus == Some(Focus::List),
                scrollbar: table::ScrollbarAt::Border(la),
                ..Default::default()
            },
            &mut self.cursor,
        );
        if self.rows.len() > self.cursor.view_h {
            panel::bottom_right(
                f,
                la,
                Line::from(Span::styled(
                    crate::tui::widgets::scrollbar::position_text(
                        self.rows.len(),
                        self.cursor.offset,
                        self.cursor.view_h,
                    ),
                    theme.tok(Tok::Muted),
                )),
            );
        }
        if pa.height >= 3 {
            let pi = panel::render(f, pa, &theme, hits, 0, &Panel::new("Bu iş ne yapar?"));
            self.render_panel(f, pi, &theme, app);
        }
    }

    fn on_show(&mut self, app: &mut App) -> Nav {
        self.refresh(app);
        Nav::Stay
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        if !self.loaded {
            self.refresh(app);
        }
        let order: Vec<Focus> = if self.rows.is_empty() {
            vec![Focus::Open, Focus::Example]
        } else {
            vec![Focus::List, Focus::Open, Focus::Example, Focus::Copy]
        };
        match act {
            Action::ModalAnswer { modal, button } => {
                return match (*modal, button.0) {
                    ("i1.open_other", "i1.open_other.yes") => {
                        let Some((path, intent)) = self.pending.take() else {
                            return Nav::Stay;
                        };
                        if intent == Intent::OpenFile {
                            self.file_mode = Some((FilePurpose::OpenJob, vec![]));
                            return Nav::Modal(file_spec_open());
                        }
                        // Kullanıcı kaydetti ya da vazgeçti: seçili işi yükle.
                        let Some(r) = self.rows.iter().find(|r| r.path == path).cloned() else {
                            return Nav::Stay;
                        };
                        match self.load_row(&r, app) {
                            None => Self::after_load(intent, app),
                            Some(n) => n,
                        }
                    }
                    ("file", "ok") => {
                        let before = self.file_mode.take();
                        self.select = None;
                        match before {
                            Some((FilePurpose::ExampleJob, old)) => {
                                let new = Self::files(app).into_iter().find(|p| !old.contains(p));
                                self.select = new;
                            }
                            _ => {
                                self.select = app.job.as_ref().and_then(|j| j.path.clone());
                            }
                        }
                        self.refresh(app);
                        Nav::Stay
                    }
                    _ => Nav::Stay,
                };
            }
            Action::FocusEnter { from_end } => {
                self.focus = Some(if *from_end {
                    *order.last().unwrap()
                } else {
                    order[0]
                });
                return Nav::Stay;
            }
            Action::FocusNext | Action::FocusPrev => {
                let fwd = matches!(act, Action::FocusNext);
                let pos = self.focus.and_then(|f| order.iter().position(|o| *o == f));
                let next = match (pos, fwd) {
                    (None, true) => Some(0),
                    (None, false) => Some(order.len() - 1),
                    (Some(p), true) if p + 1 < order.len() => Some(p + 1),
                    (Some(p), false) if p > 0 => Some(p - 1),
                    _ => None,
                };
                return match next {
                    Some(i) => {
                        self.focus = Some(order[i]);
                        Nav::Stay
                    }
                    None => {
                        self.focus = None;
                        Nav::Ignored
                    }
                };
            }
            Action::Press(b) => {
                return match *b {
                    B_PREVIEW => self.run(Intent::Preview, app),
                    B_EDIT => self.run(Intent::Edit, app),
                    B_COPY => self.run(Intent::Copy, app),
                    B_NEW => Nav::Push(Target::Editor(EditorStart::New {
                        start: StartPoint::Blank,
                        prefill: Prefill::default(),
                    })),
                    B_REFRESH => {
                        self.refresh(app);
                        app.set_info(format!("Liste yenilendi: {} iş.", self.rows.len()));
                        Nav::Stay
                    }
                    B_BACK => Nav::Pop,
                    B_OPEN => self.open_file(app),
                    B_EXAMPLE => {
                        self.file_mode = Some((FilePurpose::ExampleJob, Self::files(app)));
                        Nav::Modal(ModalKind::File(FileSpec {
                            purpose: FilePurpose::ExampleJob,
                            suggested: "jobs/ornek.toml".into(),
                            then: None,
                        }))
                    }
                    _ => Nav::Stay,
                };
            }
            _ => {}
        }
        // Odaktaki satır içi düğme
        if matches!(act, Action::Activate | Action::Toggle) {
            let b = match self.focus {
                Some(Focus::Open) => Some(B_OPEN),
                Some(Focus::Example) => Some(B_EXAMPLE),
                Some(Focus::Copy) => Some(B_COPY),
                _ => None,
            };
            if let Some(b) = b {
                return self.on_action(&Action::Press(b), app);
            }
        }
        if self.rows.is_empty() {
            return match act {
                Action::Activate => Nav::Ignored,
                Action::Back => Nav::Ignored,
                _ => Nav::Stay,
            };
        }
        let n = self.rows.len();
        match self.cursor.handle(act, LIST, n) {
            ListEvent::Activate(_) => {
                self.focus = Some(Focus::List);
                self.run(Intent::Preview, app)
            }
            ListEvent::Moved | ListEvent::Scrolled => {
                if matches!(act, Action::Click { .. }) || matches!(act, Action::Up | Action::Down) {
                    self.focus = Some(Focus::List);
                }
                Nav::Stay
            }
            ListEvent::Toggle(_) => Nav::Stay,
            ListEvent::None => match act {
                Action::Activate | Action::Back => Nav::Ignored,
                _ => Nav::Stay,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::testkit::*;
    use crossterm::event::KeyCode;

    /// I1'i geçici klasördeki iş dosyalarıyla açar (config yolu tempdir'de: `<dir>/jobs`).
    fn tui_with_jobs(files: &[(&str, &str)]) -> (crate::tui::shell::Tui, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let jobs = dir.path().join("jobs");
        std::fs::create_dir_all(&jobs).unwrap();
        for (n, c) in files {
            std::fs::write(jobs.join(n), c).unwrap();
        }
        let mut t = test_tui();
        t.app.config_path = dir.path().join("config.toml");
        (t, dir)
    }

    const DMARC_TOML: &str = include_str!("../../../jobs/dmarc-standart.toml");

    #[test]
    fn jobs_screen_lists_files_and_renders_80x24() {
        let bad_toml = "name = \"bozuk\"\naccount = \n";
        let invalid = "name = \"sorunlu\"\naccount = \"ornek\"\n[[actions]]\nkind = \"upsert\"\ntype = \"TXT\"\nname = \"@\"\ncontent = \"x\"\non_duplicates = \"collapse\"\n";
        let (mut t, dir) = tui_with_jobs(&[
            ("dmarc-standart.toml", DMARC_TOML),
            ("bozuk.toml", bad_toml),
            ("sorunlu.toml", invalid),
        ]);
        push(
            &mut t,
            Target::Jobs {
                select: Some(dir.path().join("jobs/dmarc-standart.toml")),
            },
        );
        assert_eq!(t.top_id(), Some(ScreenId::Jobs));
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            row(&b, 1).contains("Ana menü › Kayıtlı işlerim · Bu ekranda hiçbir şey değişmez"),
            "{s}"
        );
        assert!(s.contains("dmarc-standart"), "{s}");
        assert!(s.contains("bozuk"), "{s}");
        assert!(s.contains("✗ okunamadı"), "{s}");
        assert!(s.contains("sorunlu"), "{s}");
        assert!(s.contains("╭ Bu iş ne yapar?"), "{s}");
        // dmarc-standart seçili: iş cümlesi
        assert!(s.contains("mail.example.net"), "{s}");
        assert!(
            s.contains("[ Önizle (P) ]  [ Düzenle (E) ]  [ Yeni (N) ]  [ Yenile (Y) ]  [ Geri ]"),
            "{s}"
        );
        assert!(s.contains("[Başka dosya aç…]"), "{s}");
        assert_invariants(&mut t);
    }

    #[test]
    fn unreadable_and_invalid_files_disable_buttons() {
        let invalid = "name = \"sorunlu\"\naccount = \"ornek\"\n[[actions]]\nkind = \"upsert\"\ntype = \"TXT\"\nname = \"@\"\ncontent = \"x\"\non_duplicates = \"collapse\"\nselect = { mode = \"any\" }\n";
        let (mut t, dir) =
            tui_with_jobs(&[("a-bozuk.toml", "isim = [\n"), ("b-sorunlu.toml", invalid)]);
        push(
            &mut t,
            Target::Jobs {
                select: Some(dir.path().join("jobs/a-bozuk.toml")),
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("✗ Bu dosya okunamadı:"), "{s}");
        assert!(s.contains("‹Önizle (P)›"), "{s}");
        assert!(s.contains("‹Düzenle (E)›"), "{s}");
        assert!(s.contains("Yenile ]'ye basın"), "{s}");
        // P: devre dışı → uyarı, ekran değişmez
        ch(&mut t, 'p');
        assert_eq!(t.top_id(), Some(ScreenId::Jobs));
        assert!(t
            .app
            .status
            .as_ref()
            .unwrap()
            .text
            .contains("Dosya okunamadı"));
        assert!(
            dir.path().join("jobs/a-bozuk.toml").exists(),
            "dosya asla silinmez"
        );
        // Sonraki: validate hatalı
        key(&mut t, KeyCode::Down);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("✗ İş tanımında 1 sorun var:"), "{s}");
        // @'da TXT "fark etmez" + "teke indir" hâlâ geçersiz (SPF/doğrulama TXT'leri silinirdi).
        assert!(s.contains("Değişiklik 1: \"İlkini güncelle"), "{s}");
        assert!(s.contains("‹Önizle (P)›"), "{s}");
        assert!(s.contains("[ Düzenle (E) ]"), "{s}");
        // Düzenle: E1'de açılır, iş yüklü (geçersiz hâliyle)
        ch(&mut t, 'e');
        assert_eq!(t.top_id(), Some(ScreenId::Editor));
        assert_eq!(t.app.job.as_ref().unwrap().job.name, "sorunlu");
        let s = text(&render(&mut t, 80, 24));
        // E1 sorunu parçada ve satırın altında gösterir; Önizle devre dışı.
        // 80x24'te cümle (uyarı satırlarıyla) sığmaz: hata parçada ✗ ve "Şimdi" satırında.
        assert!(s.contains("→ Şimdi: Kural 1, E1 eksik/hatalı"), "{s}");
        assert!(s.contains("[ilkini güncelle, diğerlerini SİL] ✗"), "{s}");
        // Dosyada `select = { mode = "any" }` açıkça yazılı: seçim parçada ⚠ ile görünür.
        assert!(s.contains("[⚠ değeri ne olursa]"), "{s}");
        assert!(s.contains("‹Önizle (P)›"), "{s}");
    }

    #[test]
    fn empty_state_and_example_file() {
        let (mut t, dir) = tui_with_jobs(&[]);
        // ./jobs çalışma klasöründe olabilir; boş durumu yalnız liste boşken bekleriz.
        push(&mut t, Target::Jobs { select: None });
        let s = text(&render(&mut t, 80, 24));
        let empty_case = !s.contains("╭ Bu iş ne yapar?");
        if empty_case {
            assert!(s.contains("Henüz kayıtlı bir işiniz yok."), "{s}");
            assert!(s.contains("‹Önizle (P)›"), "{s}");
        }
        assert_invariants(&mut t);
        // Örnek dosya yaz → W-DOSYA
        assert!(click_label(&mut t, "[Örnek dosya yaz…]"));
        assert_eq!(t.modal_id(), Some("file"));
        let _ = dir;
    }

    #[test]
    fn mismatched_job_warns_and_preview_asks() {
        let other = DMARC_TOML.replace("account = \"ornek\"", "account = \"musteri-x\"");
        let (mut t, dir) = tui_with_jobs(&[("x.toml", &other)]);
        t.app.config.accounts.insert(
            "musteri-x".into(),
            crate::config::AccountProfile {
                api_token_env: Some("CF_TOKEN_MX_YOK".into()),
                ..Default::default()
            },
        );
        push(
            &mut t,
            Target::Jobs {
                select: Some(dir.path().join("jobs/x.toml")),
            },
        );
        let b = render(&mut t, 80, 24);
        assert!(
            row(&b, 4).contains("Bu iş 'musteri-x' hesabı için yazılmış; seçili hesap 'ornek'"),
            "{}",
            text(&b)
        );
        ch(&mut t, 'p');
        assert_eq!(t.modal_id(), Some("mismatch"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Hesap uyuşmazlığı"), "{s}");
        assert!(s.contains("musteri-x hesabına geç"), "{s}");
        assert!(s.contains("ornek ile devam et"), "{s}");
        // Esc: pencere kapanır, hiçbir şey olmaz
        key(&mut t, KeyCode::Esc);
        assert!(t.modal.is_none());
        assert_eq!(t.top_id(), Some(ScreenId::Jobs));
        // Hesaba geç: seçili hesap değişir (token yok → önizleme başlamaz, hata mesajı)
        ch(&mut t, 'p');
        key(&mut t, KeyCode::Enter);
        assert!(t.modal.is_none());
        assert_eq!(t.app.profile.as_deref(), Some("musteri-x"));
        assert_eq!(t.top_id(), Some(ScreenId::Jobs));
    }

    #[test]
    fn dirty_job_asks_before_opening_another() {
        let other = DMARC_TOML.replace("dmarc-standart", "ikinci");
        let (mut t, dir) = tui_with_jobs(&[("a.toml", DMARC_TOML), ("b.toml", &other)]);
        let a = dir.path().join("jobs/a.toml");
        t.app.load_job(&a).unwrap();
        t.app.job.as_mut().unwrap().dirty = true;
        push(
            &mut t,
            Target::Jobs {
                select: Some(dir.path().join("jobs/b.toml")),
            },
        );
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("●"), "kirli iş işaretli: {s}");
        assert!(s.contains("kaydedilmemiş değişiklik var"), "{s}");
        // b seçili → Düzenle → W-KAYIT
        ch(&mut t, 'e');
        assert_eq!(t.modal_id(), Some("unsaved"));
        // Kaydetmeden devam et → "Başka işi aç" onayı → Aç ve düzenle
        assert!(click_label(&mut t, "[ Kaydetmeden devam et ]"));
        assert_eq!(t.modal_id(), Some("i1.open_other"));
        assert!(click_label(&mut t, "[ Aç ve düzenle ]"));
        assert_eq!(t.top_id(), Some(ScreenId::Editor));
        assert_eq!(t.app.job.as_ref().unwrap().job.name, "ikinci");
    }

    #[test]
    fn read_entry_kinds() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.toml");
        assert!(matches!(read_entry(&p), Entry::Unreadable(_)));
        std::fs::write(&p, DMARC_TOML).unwrap();
        assert!(matches!(read_entry(&p), Entry::Ok(_)));
        std::fs::write(&p, "name = \"\"\naccount = \"p\"\n").unwrap();
        match read_entry(&p) {
            Entry::Invalid(_, v) => assert_eq!(v, vec!["İşin adı boş olamaz.".to_string()]),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn open_other_file_and_copy() {
        let (mut t, dir) = tui_with_jobs(&[]);
        let other = dir.path().join("baska.toml");
        std::fs::write(&other, DMARC_TOML.replace("dmarc-standart", "baska-is")).unwrap();
        push(&mut t, Target::Jobs { select: None });
        assert!(click_label(&mut t, "[Başka dosya aç…]"));
        assert_eq!(t.modal_id(), Some("file"));
        ctrl(&mut t, 'u');
        for c in other.display().to_string().chars() {
            ch(&mut t, c);
        }
        key(&mut t, KeyCode::Enter);
        assert!(t.modal.is_none(), "{}", text(&render(&mut t, 80, 24)));
        assert_eq!(t.app.job.as_ref().unwrap().job.name, "baska-is");
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("baska-is"), "{s}");
        assert_invariants(&mut t);
        // Kopyasını düzenle → E1'de "-kopya"
        assert!(click_label(&mut t, "[Kopyasını düzenle]"));
        assert_eq!(t.top_id(), Some(ScreenId::Editor));
        assert!(text(&render(&mut t, 80, 24)).contains("baska-is-kopya"));
        let _ = render(&mut t, 120, 40);
    }
}
