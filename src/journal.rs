//! Degisiklik kaydi.
//!
//! Dizin yapisi (`root` = config.log_root()):
//! ```text
//! root/
//!   changes.jsonl              # TUM run'larin append-only birlesik kaydi (her satir ChangeEntry)
//!   changes.log                # ayni bilginin insan-okur hali
//!   runs/<run_id>/
//!     job.toml                 # calisan is tanimi
//!     plan.json                # uygulanan plan (secimler dahil)
//!     changes.jsonl            # bu run'in kayitlari
//!     summary.json             # RunSummary (finish ile yazilir)
//! ```
//! run_id bicimi: `YYYYMMDDTHHMMSSZ-<job-slug>` (+ cakismada `-2`, `-3`...).
//! Her `record` cagrisi dosyaya hemen yazilir ve flush edilir (crash'te kayip olmasin).

use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::engine::{ItemKind, Plan};
use crate::job::Job;
use crate::model::{normalize_content, DnsRecord, RecordPayload};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// API cagrisindan hemen once (niyet).
    Intent,
    /// Cagri basarili.
    Done,
    /// Cagri basarisiz.
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeEntry {
    pub ts: chrono::DateTime<chrono::Utc>,
    pub run_id: String,
    pub profile: String,
    pub job_name: String,
    pub zone_id: String,
    pub zone_name: String,
    pub kind: ItemKind,
    pub phase: Phase,
    pub record_id: Option<String>,
    pub before: Option<DnsRecord>,
    /// Istenen hal.
    pub requested: Option<RecordPayload>,
    /// API'nin dondurdugu son hal (Done icin).
    pub after: Option<DnsRecord>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunSummary {
    pub run_id: String,
    pub profile: String,
    pub job_name: String,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub finished_at: Option<chrono::DateTime<chrono::Utc>>,
    pub ok: usize,
    pub failed: usize,
    /// Rollback run'i ise kaynak run.
    pub rollback_of: Option<String>,
}

pub struct Journal {
    pub run_id: String,
    pub root: PathBuf,
    pub run_dir: PathBuf,
    summary: RunSummary,
    run_changes: File,
    global_jsonl: File,
    global_log: File,
}

const RUNS_DIR: &str = "runs";
const CHANGES_JSONL: &str = "changes.jsonl";
const CHANGES_LOG: &str = "changes.log";
const PLAN_JSON: &str = "plan.json";
const SUMMARY_JSON: &str = "summary.json";
const JOB_TOML: &str = "job.toml";

impl Journal {
    /// Run klasorunu olusturur; job.toml ve plan.json yazar.
    pub fn start(
        root: &Path,
        profile: &str,
        job: &Job,
        plan: &Plan,
        rollback_of: Option<&str>,
    ) -> anyhow::Result<Journal> {
        let runs = root.join(RUNS_DIR);
        std::fs::create_dir_all(&runs)
            .with_context(|| format!("log dizini oluşturulamadı: {}", runs.display()))?;

        let started_at = chrono::Utc::now();
        let base = format!(
            "{}-{}",
            started_at.format("%Y%m%dT%H%M%SZ"),
            slug(&job.name)
        );
        // create_dir atomik: ayni anda iki surec ayni id'yi alamaz.
        let mut run_id = None;
        for n in 1..=9999u32 {
            let id = if n == 1 {
                base.clone()
            } else {
                format!("{base}-{n}")
            };
            match std::fs::create_dir(runs.join(&id)) {
                Ok(()) => {
                    run_id = Some(id);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    return Err(e).with_context(|| {
                        format!("run dizini oluşturulamadı: {}", runs.join(&id).display())
                    })
                }
            }
        }
        let run_id = run_id.context("benzersiz run_id üretilemedi")?;
        let run_dir = runs.join(&run_id);

        // job.toml (TOML'a cevrilemezse JSON yedegi)
        match toml::to_string_pretty(job) {
            Ok(t) => write_atomic(&run_dir.join(JOB_TOML), t.as_bytes())?,
            Err(_) => write_atomic(&run_dir.join("job.json"), &serde_json::to_vec_pretty(job)?)?,
        }
        write_atomic(&run_dir.join(PLAN_JSON), &serde_json::to_vec_pretty(plan)?)?;

        let summary = RunSummary {
            run_id: run_id.clone(),
            profile: profile.to_string(),
            job_name: job.name.clone(),
            started_at,
            finished_at: None,
            ok: 0,
            failed: 0,
            rollback_of: rollback_of.map(str::to_string),
        };
        // Yarim kalan run'larda da rollback_of bilgisi kaybolmasin.
        write_atomic(
            &run_dir.join(SUMMARY_JSON),
            &serde_json::to_vec_pretty(&summary)?,
        )?;

        Ok(Journal {
            run_changes: open_append(&run_dir.join(CHANGES_JSONL))?,
            global_jsonl: open_append(&root.join(CHANGES_JSONL))?,
            global_log: open_append(&root.join(CHANGES_LOG))?,
            run_id,
            root: root.to_path_buf(),
            run_dir,
            summary,
        })
    }

    /// Hem run'in hem global `changes.jsonl` + `changes.log` dosyasina ekler (fsync/flush).
    pub fn record(&mut self, entry: &ChangeEntry) -> anyhow::Result<()> {
        let mut json = serde_json::to_string(entry).context("kayıt JSON'a çevrilemedi")?;
        json.push('\n');
        let mut line = format_log_line(entry);
        line.push('\n');
        append_line(&mut self.run_changes, json.as_bytes()).with_context(|| {
            format!("yazılamadı: {}", self.run_dir.join(CHANGES_JSONL).display())
        })?;
        append_line(&mut self.global_jsonl, json.as_bytes())
            .with_context(|| format!("yazılamadı: {}", self.root.join(CHANGES_JSONL).display()))?;
        append_line(&mut self.global_log, line.as_bytes())
            .with_context(|| format!("yazılamadı: {}", self.root.join(CHANGES_LOG).display()))?;
        Ok(())
    }

    /// summary.json yazar.
    pub fn finish(&mut self, ok: usize, failed: usize) -> anyhow::Result<RunSummary> {
        self.summary.finished_at = Some(chrono::Utc::now());
        self.summary.ok = ok;
        self.summary.failed = failed;
        write_atomic(
            &self.run_dir.join(SUMMARY_JSON),
            &serde_json::to_vec_pretty(&self.summary)?,
        )?;
        Ok(self.summary.clone())
    }

    pub fn profile(&self) -> &str {
        &self.summary.profile
    }

    pub fn job_name(&self) -> &str {
        &self.summary.job_name
    }
}

/// Yeni -> eski sirali run listesi (summary.json olmayanlar da `finished_at: None` ile listelenir).
pub fn list_runs(root: &Path) -> anyhow::Result<Vec<RunSummary>> {
    let runs = root.join(RUNS_DIR);
    let rd = match std::fs::read_dir(&runs) {
        Ok(rd) => rd,
        Err(e) if is_missing_under(root, &e) => return Ok(vec![]),
        Err(e) => return Err(e).with_context(|| format!("okunamadı: {}", runs.display())),
    };
    let mut out = Vec::new();
    for ent in rd {
        let ent = ent?;
        if !ent.file_type()?.is_dir() {
            continue;
        }
        let run_id = ent.file_name().to_string_lossy().into_owned();
        out.push(load_summary_or_derive(&ent.path(), &run_id));
    }
    // run_id zaman damgasiyla baslar; ayni saniyede started_at, sonra id belirler.
    out.sort_by(|a, b| {
        ts_prefix(&b.run_id)
            .cmp(ts_prefix(&a.run_id))
            .then(b.started_at.cmp(&a.started_at))
            .then(b.run_id.cmp(&a.run_id))
    });
    Ok(out)
}

/// Run'in kayitlari. Bozuk satirlar (crash/disk dolu sonrasi yarim yazim) atlanir;
/// sayisini gormek icin [`load_run_changes_lenient`].
pub fn load_run_changes(root: &Path, run_id: &str) -> anyhow::Result<Vec<ChangeEntry>> {
    Ok(load_run_changes_lenient(root, run_id)?.0)
}

/// Run'in kayitlari + atlanan bozuk satir numaralari (1 tabanli).
/// Bozuk satir yuzunden saglam `done` kayitlari kaybolmasin (rollback calissin) diye
/// hata yerine atlanir; cagiran taraf uyari gostermelidir.
pub fn load_run_changes_lenient(
    root: &Path,
    run_id: &str,
) -> anyhow::Result<(Vec<ChangeEntry>, Vec<usize>)> {
    let dir = run_dir(root, run_id)?;
    let path = dir.join(CHANGES_JSONL);
    let bytes = match std::fs::read(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((vec![], vec![])),
        Err(e) => return Err(e).with_context(|| format!("okunamadı: {}", path.display())),
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut out = Vec::new();
    let mut bad = Vec::new();
    for (i, l) in text.lines().enumerate() {
        if l.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<ChangeEntry>(l) {
            Ok(e) => out.push(e),
            Err(_) => bad.push(i + 1),
        }
    }
    Ok((out, bad))
}

pub fn load_run_plan(root: &Path, run_id: &str) -> anyhow::Result<Plan> {
    let path = run_dir(root, run_id)?.join(PLAN_JSON);
    let bytes = std::fs::read(&path).with_context(|| format!("okunamadı: {}", path.display()))?;
    serde_json::from_slice(&bytes)
        .with_context(|| format!("plan çözümlenemedi: {}", path.display()))
}

/// Global `changes.jsonl`'in son `n` kaydi (log goruntuleyici icin).
pub fn tail_changes(root: &Path, n: usize) -> anyhow::Result<Vec<ChangeEntry>> {
    if n == 0 {
        return Ok(vec![]);
    }
    let path = root.join(CHANGES_JSONL);
    let lines = match tail_lines(&path, n) {
        Ok(l) => l,
        Err(e) if is_missing_under(root, &e) => return Ok(vec![]),
        Err(e) => return Err(e).with_context(|| format!("okunamadı: {}", path.display())),
    };
    Ok(lines
        .iter()
        .filter_map(|l| serde_json::from_str::<ChangeEntry>(l).ok())
        .collect())
}

/// Log kokunun altindaki bir yol "henuz yok" mu? (Bos gecmis olarak gosterilir.)
/// Kok var ama klasor degilse (ornegin bir dosya) bu bir hatadir: Unix bunu ENOTDIR ile
/// bildirir, Windows ise ayni durumda NotFound dondurur; burada iki sistem esitlenir.
fn is_missing_under(root: &Path, e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::NotFound && !std::fs::metadata(root).is_ok_and(|m| !m.is_dir())
}

// ---- pub yardimcilar ----

/// `runs/<run_id>` yolu; run_id'yi dogrular (yol gecisi yok) ve varligini kontrol eder.
pub fn run_dir(root: &Path, run_id: &str) -> anyhow::Result<PathBuf> {
    if run_id.is_empty()
        || run_id.starts_with('.')
        || run_id.contains(['/', '\\'])
        || run_id.contains("..")
    {
        anyhow::bail!("geçersiz run_id: '{run_id}'");
    }
    let dir = root.join(RUNS_DIR).join(run_id);
    if !dir.is_dir() {
        anyhow::bail!(
            "run bulunamadı: '{run_id}' ({}). `cfdns runs` ile listeleyin.",
            dir.display()
        );
    }
    Ok(dir)
}

/// Tek run'in ozeti (summary.json yoksa plan/changes'den turetilir).
pub fn load_run_summary(root: &Path, run_id: &str) -> anyhow::Result<RunSummary> {
    let dir = run_dir(root, run_id)?;
    Ok(load_summary_or_derive(&dir, run_id))
}

/// Global `changes.log` yolu.
pub fn changes_log_path(root: &Path) -> PathBuf {
    root.join(CHANGES_LOG)
}

/// `ItemKind` icin buyuk harf etiket (CREATE, UPDATE, ...).
pub fn kind_label(k: ItemKind) -> &'static str {
    match k {
        ItemKind::Create => "CREATE",
        ItemKind::Update => "UPDATE",
        ItemKind::Delete => "DELETE",
        ItemKind::NoChange => "NOCHANGE",
        ItemKind::Skip => "SKIP",
        ItemKind::Conflict => "CONFLICT",
        ItemKind::Error => "ERROR",
    }
}

pub fn phase_label(p: Phase) -> &'static str {
    match p {
        Phase::Intent => "intent",
        Phase::Done => "done",
        Phase::Failed => "failed",
    }
}

/// Icerigi tek satir, tirnak icinde gosterir (TXT parcalari birlestirilir).
pub fn display_content(record_type: &str, content: &str) -> String {
    let c = normalize_content(record_type, content)
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\n', '\r'], " ");
    format!("\"{c}\"")
}

/// `changes.log` satiri:
/// `2026-12-11T10:00:00Z [run_id] profil zone KIND phase TYPE name "eski" -> "yeni" (id=..) mesaj`
pub fn format_log_line(e: &ChangeEntry) -> String {
    let ts = e.ts.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let (rtype, name) = if let Some(r) = &e.requested {
        (r.record_type.as_str(), r.name.as_str())
    } else if let Some(b) = &e.before {
        (b.record_type.as_str(), b.name.as_str())
    } else if let Some(a) = &e.after {
        (a.record_type.as_str(), a.name.as_str())
    } else {
        ("-", "-")
    };
    let old = e
        .before
        .as_ref()
        .map(|b| display_content(&b.record_type, &b.content))
        .unwrap_or_else(|| "-".into());
    let new = match e.kind {
        ItemKind::Delete => match e.phase {
            Phase::Done => "(silindi)".to_string(),
            Phase::Intent => "(silinecek)".to_string(),
            Phase::Failed => "(silinemedi)".to_string(),
        },
        _ => e
            .requested
            .as_ref()
            .map(|r| display_content(&r.record_type, &r.content))
            .or_else(|| {
                e.after
                    .as_ref()
                    .map(|a| display_content(&a.record_type, &a.content))
            })
            .unwrap_or_else(|| "-".into()),
    };
    let id = e
        .record_id
        .as_deref()
        .or(e.after.as_ref().map(|a| a.id.as_str()))
        .unwrap_or("-");
    let mut s = format!(
        "{ts} [{}] {} {} {} {} {rtype} {name} {old} -> {new} (id={id})",
        e.run_id,
        e.profile,
        e.zone_name,
        kind_label(e.kind),
        phase_label(e.phase),
    );
    let msg = e.message.replace(['\n', '\r'], " ");
    if !msg.trim().is_empty() {
        s.push(' ');
        s.push_str(msg.trim());
    }
    s
}

// ---- ic yardimcilar ----

fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if !s.ends_with('-') {
            s.push('-');
        }
    }
    let s: String = s.trim_matches('-').chars().take(48).collect();
    let s = s.trim_end_matches('-').to_string();
    if s.is_empty() {
        "job".into()
    } else {
        s
    }
}

fn ts_prefix(run_id: &str) -> &str {
    run_id.split('-').next().unwrap_or(run_id)
}

fn parse_run_ts(run_id: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::NaiveDateTime::parse_from_str(ts_prefix(run_id), "%Y%m%dT%H%M%SZ")
        .ok()
        .map(|n| n.and_utc())
}

fn load_summary_or_derive(dir: &Path, run_id: &str) -> RunSummary {
    let from_file = std::fs::read(dir.join(SUMMARY_JSON))
        .ok()
        .and_then(|b| serde_json::from_slice::<RunSummary>(&b).ok());
    if let Some(s) = &from_file {
        if s.finished_at.is_some() {
            return s.clone();
        }
    }
    // Bitmemis/ozetsiz run: sayilari changes.jsonl'den hesapla.
    let (ok, failed) = count_results(&dir.join(CHANGES_JSONL));
    if let Some(mut s) = from_file {
        s.ok = ok;
        s.failed = failed;
        return s;
    }
    let plan = std::fs::read(dir.join(PLAN_JSON))
        .ok()
        .and_then(|b| serde_json::from_slice::<Plan>(&b).ok());
    let started_at = parse_run_ts(run_id)
        .or(plan.as_ref().map(|p| p.created_at))
        .unwrap_or(chrono::DateTime::UNIX_EPOCH);
    RunSummary {
        run_id: run_id.to_string(),
        profile: plan
            .as_ref()
            .map(|p| p.profile.clone())
            .unwrap_or_else(|| "?".into()),
        job_name: plan
            .as_ref()
            .map(|p| p.job_name.clone())
            .unwrap_or_else(|| "?".into()),
        started_at,
        finished_at: None,
        ok,
        failed,
        rollback_of: None,
    }
}

fn count_results(path: &Path) -> (usize, usize) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return (0, 0);
    };
    let mut ok = 0;
    let mut failed = 0;
    for l in text.lines() {
        if let Ok(e) = serde_json::from_str::<ChangeEntry>(l) {
            match e.phase {
                Phase::Done => ok += 1,
                Phase::Failed => failed += 1,
                Phase::Intent => {}
            }
        }
    }
    (ok, failed)
}

fn open_append(path: &Path) -> anyhow::Result<File> {
    OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(path)
        .with_context(|| format!("log dosyası açılamadı: {}", path.display()))
}

/// Tek write_all (O_APPEND ile satirlar karismaz) + flush + sync_data.
/// - Dosya '\n' ile bitmiyorsa (onceki yarim yazim) once satir sonu eklenir; boylece
///   yarim satir yeni kaydi bozmaz.
/// - Yazim yarida kalirsa (disk dolu vb.) eklenen kisim geri kesilir.
fn append_line(f: &mut File, bytes: &[u8]) -> std::io::Result<()> {
    let len = f.metadata()?.len();
    let mut needs_nl = false;
    if len > 0 {
        let mut last = [0u8; 1];
        f.seek(SeekFrom::Start(len - 1))?;
        f.read_exact(&mut last)?;
        needs_nl = last[0] != b'\n';
    }
    let res = (|| {
        if needs_nl {
            f.write_all(b"\n")?;
        }
        f.write_all(bytes)?;
        f.flush()?;
        f.sync_data()
    })();
    if res.is_err() {
        if let Ok(m) = f.metadata() {
            if m.len() > len {
                let _ = f.set_len(len);
            }
        }
    }
    res
}

fn write_atomic(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let tmp = path.with_extension(format!(
        "{}.tmp",
        path.extension().and_then(|e| e.to_str()).unwrap_or("")
    ));
    let res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res.with_context(|| format!("yazılamadı: {}", path.display()))
}

/// Dosyanin son `n` bos olmayan satiri (sondan bloklar halinde okur).
fn tail_lines(path: &Path, n: usize) -> std::io::Result<Vec<String>> {
    const CHUNK: u64 = 64 * 1024;
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let mut pos = len;
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let newlines = buf.iter().filter(|&&b| b == b'\n').count();
        if pos == 0 || newlines > n {
            break;
        }
        let step = CHUNK.min(pos);
        pos -= step;
        f.seek(SeekFrom::Start(pos))?;
        let mut chunk = vec![0u8; step as usize];
        f.read_exact(&mut chunk)?;
        chunk.extend_from_slice(&buf);
        buf = chunk;
    }
    // Dosyanin basindan okumadiysak ilk parca (ilk '\n'e kadar) yarim olabilir.
    if pos > 0 {
        let cut = buf
            .iter()
            .position(|&b| b == b'\n')
            .map_or(buf.len(), |i| i + 1);
        buf.drain(..cut);
    }
    let text = String::from_utf8_lossy(&buf);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(n);
    Ok(lines[start..].iter().map(|s| s.to_string()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_basic() {
        assert_eq!(slug("dmarc-standart"), "dmarc-standart");
        assert_eq!(slug("  DMARC Standart / v2!! "), "dmarc-standart-v2");
        assert_eq!(slug("çğü"), "job");
    }

    #[test]
    fn tail_lines_small_and_chunked() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("f");
        let body: String = (0..20000).map(|i| format!("satir-{i}\n")).collect();
        std::fs::write(&p, body).unwrap();
        let l = tail_lines(&p, 3).unwrap();
        assert_eq!(l, vec!["satir-19997", "satir-19998", "satir-19999"]);
        let l = tail_lines(&p, 15000).unwrap();
        assert_eq!(l.len(), 15000);
        assert_eq!(l[0], "satir-5000");
        let l = tail_lines(&p, 50000).unwrap();
        assert_eq!(l.len(), 20000);
        assert_eq!(l[0], "satir-0");
    }

    #[test]
    fn partial_line_does_not_corrupt_next_record() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.jsonl");
        std::fs::write(&p, b"{\"yarim\":").unwrap();
        let mut f = open_append(&p).unwrap();
        append_line(&mut f, b"{\"tam\":1}\n").unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert_eq!(text, "{\"yarim\":\n{\"tam\":1}\n");
        append_line(&mut f, b"{\"tam\":2}\n").unwrap();
        assert!(std::fs::read_to_string(&p)
            .unwrap()
            .ends_with("1}\n{\"tam\":2}\n"));
    }

    #[test]
    fn run_id_validation() {
        let dir = tempfile::tempdir().unwrap();
        assert!(run_dir(dir.path(), "../x").is_err());
        assert!(run_dir(dir.path(), "a/b").is_err());
        assert!(run_dir(dir.path(), "yok").is_err());
    }
}
