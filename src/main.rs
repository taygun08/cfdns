//! cfdns CLI giris noktasi. Arguman yoksa TUI acilir.

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use anyhow::{bail, Context};
use clap::{Args, Parser, Subcommand};
use tokio::sync::mpsc::UnboundedSender;

use cfdns::cf::CfClient;
use cfdns::config::{AccountProfile, Config};
use cfdns::engine::{self, ItemKind, Plan, PlanItem, Progress};
use cfdns::job::{Job, ZoneSelector};
use cfdns::journal::{self, Journal};
use cfdns::model::normalize_name;
use cfdns::query;
use cfdns::tui;

#[derive(Parser)]
#[command(
    name = "cfdns",
    version,
    about = "Cloudflare hesaplarında toplu DNS kaydı denetleme/değiştirme aracı (TUI + CLI)",
    long_about = "Cloudflare hesaplarında toplu DNS kaydı denetleme/değiştirme aracı.\n\
                  Argümansız çalıştırılırsa TUI açılır. Ayrıntılar: README.md"
)]
struct Cli {
    /// Config dosyası (varsayılan: $CFDNS_CONFIG; yoksa Linux ~/.config/cfdns/config.toml,
    /// macOS ~/Library/Application Support/cfdns/config.toml, Windows %APPDATA%\cfdns\config.toml)
    #[arg(long, global = true, value_name = "PATH")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Etkileşimli arayüz (varsayılan)
    Tui {
        /// Başlangıçta yüklenecek job dosyası
        #[arg(long, value_name = "FILE")]
        job: Option<PathBuf>,
        /// Başlangıçta seçili profil
        #[arg(long, short = 'p')]
        profile: Option<String>,
        /// Fare desteğini kapat (terminalin kendi metin seçimi için; CFDNS_NO_MOUSE=1 ile aynı)
        #[arg(long)]
        no_mouse: bool,
    },
    /// Hesap profillerini yönet
    #[command(subcommand)]
    Profiles(ProfilesCmd),
    /// Token'ın erişebildiği Cloudflare hesaplarını listele
    Accounts {
        #[arg(long, short = 'p')]
        profile: String,
    },
    /// Zone listesi (--mx ile apex MX kayıtları da)
    Zones {
        #[arg(long, short = 'p')]
        profile: String,
        /// Tek hesaba kısıtla (varsayılan: profil account_id)
        #[arg(long)]
        account_id: Option<String>,
        /// Her zone'un apex MX kayıtlarını da getir
        #[arg(long)]
        mx: bool,
    },
    /// Tüm zone'larda kayıt ara (denetim için)
    Records(RecordsArgs),
    /// Dry-run: job'a göre plan üret, hiçbir şey değiştirme
    Plan {
        #[arg(long, value_name = "FILE")]
        job: PathBuf,
        /// Profil (varsayılan: job.account)
        #[arg(long, short = 'p')]
        profile: Option<String>,
        /// Planı JSON olarak stdout'a yaz
        #[arg(long)]
        json: bool,
        /// Planı JSON dosyasına da yaz
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
        /// Değişiklik olmayan kalemleri de göster
        #[arg(long)]
        all: bool,
    },
    /// Planı üret ve onayla uygula (tüm değişiklikler loglanır)
    Apply {
        #[arg(long, value_name = "FILE")]
        job: PathBuf,
        #[arg(long, short = 'p')]
        profile: Option<String>,
        /// Onay sorma
        #[arg(long)]
        yes: bool,
        /// Sadece bu zone'lara uygula (virgülle ayrılmış)
        #[arg(long, value_delimiter = ',', value_name = "ZONE,..")]
        only: Vec<String>,
    },
    /// Geçmiş run'ları listele
    Runs,
    /// Değişiklik logunu göster
    Log {
        /// Sadece bu run
        #[arg(long, value_name = "RUN_ID")]
        run: Option<String>,
        /// Son N kayıt (varsayılan: global logda 50, run'da hepsi)
        #[arg(short = 'n', long = "lines")]
        n: Option<usize>,
    },
    /// Bir run'ın başarılı değişikliklerini geri al
    Rollback {
        run_id: String,
        #[arg(long)]
        yes: bool,
        /// Profil (varsayılan: run'ın profili)
        #[arg(long, short = 'p')]
        profile: Option<String>,
    },
    /// Job dosyası yardımcıları
    #[command(subcommand)]
    Job(JobCmd),
}

#[derive(Subcommand)]
enum ProfilesCmd {
    /// Profilleri ve kimlik kaynağını listele (token gösterilmez)
    List,
    /// Profil ekle / güncelle
    Add {
        name: String,
        /// Token'ı okuyacak ortam değişkeninin adı (önerilen)
        #[arg(long, value_name = "VAR", conflicts_with = "token_stdin")]
        token_env: Option<String>,
        /// Token'ı stdin'den oku ve config'e yaz (Linux/macOS'ta dosya izni 600)
        #[arg(long)]
        token_stdin: bool,
        #[arg(long)]
        account_id: Option<String>,
        #[arg(long)]
        description: Option<String>,
        /// Var olan profilin üzerine yaz
        #[arg(long)]
        force: bool,
    },
    /// Token'ı Cloudflare'e doğrulat
    Verify { name: String },
}

#[derive(Subcommand)]
enum JobCmd {
    /// Örnek (yorumlu) job dosyası yaz
    New {
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        #[arg(long)]
        force: bool,
    },
}

#[derive(Args)]
struct RecordsArgs {
    #[arg(long, short = 'p')]
    profile: String,
    /// Kayıt tipi (A, MX, TXT, ...)
    #[arg(long = "type", short = 't', value_name = "TYPE")]
    record_type: String,
    /// İsim ('@' = apex, '_dmarc' -> _dmarc.<zone>)
    #[arg(long)]
    name: Option<String>,
    /// Zone glob listesi (virgülle), örn. "*.com.tr,ornek.com"
    #[arg(long, value_name = "GLOB")]
    zones: Option<String>,
    /// İçerik bu metni içersin (büyük/küçük harf duyarsız)
    #[arg(long, value_name = "S")]
    content_contains: Option<String>,
    #[arg(long)]
    account_id: Option<String>,
    /// JSON çıktı
    #[arg(long)]
    json: bool,
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli).await {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            clear_status();
            eprintln!("hata: {e:#}");
            ExitCode::from(1)
        }
    }
}

struct Ctx {
    config_path: PathBuf,
    config: Config,
}

impl Ctx {
    fn client(&self, profile: &str) -> anyhow::Result<(CfClient, &AccountProfile)> {
        let p = self.config.profile(profile)?;
        let auth = p.resolve_auth(profile)?;
        let client = CfClient::new(auth).context("Cloudflare istemcisi oluşturulamadı")?;
        warn_api_base_once();
        Ok((client, p))
    }
}

/// CFDNS_API_BASE ile resmi API disinda bir adres kullaniliyorsa bir kez uyar.
fn warn_api_base_once() {
    static WARNED: AtomicBool = AtomicBool::new(false);
    if let Some(b) = cfdns::cf::api_base_override() {
        if !WARNED.swap(true, Ordering::SeqCst) {
            clear_status();
            eprintln!(
                "UYARI: {} ayarlı — istekler Cloudflare yerine {b} adresine gidiyor (kimlik bilgisi dahil).",
                cfdns::cf::API_BASE_ENV
            );
        }
    }
}

/// Plan/rollback'te islenemeyen (conflict/hata) kalem varsa cikis kodu.
const EXIT_UNRESOLVED: u8 = 3;
/// Kullanici iptali (Ctrl+C).
const EXIT_CANCELLED: u8 = 130;

async fn run(cli: Cli) -> anyhow::Result<u8> {
    let config_path = cli.config.clone().unwrap_or_else(Config::default_path);
    let config = Config::load(&config_path)?;
    let ctx = Ctx {
        config_path,
        config,
    };

    match cli.cmd {
        None => run_tui(ctx, None, None).await,
        Some(Cmd::Tui {
            job,
            profile,
            no_mouse,
        }) => {
            if no_mouse {
                tui::set_no_mouse(true);
            }
            run_tui(ctx, job, profile).await
        }
        Some(Cmd::Profiles(c)) => cmd_profiles(ctx, c).await,
        Some(Cmd::Accounts { profile }) => cmd_accounts(&ctx, &profile).await,
        Some(Cmd::Zones {
            profile,
            account_id,
            mx,
        }) => cmd_zones(&ctx, &profile, account_id, mx).await,
        Some(Cmd::Records(a)) => cmd_records(&ctx, a).await,
        Some(Cmd::Plan {
            job,
            profile,
            json,
            out,
            all,
        }) => cmd_plan(&ctx, &job, profile, json, out, all).await,
        Some(Cmd::Apply {
            job,
            profile,
            yes,
            only,
        }) => cmd_apply(&ctx, &job, profile, yes, only).await,
        Some(Cmd::Runs) => cmd_runs(&ctx),
        Some(Cmd::Log { run, n }) => cmd_log(&ctx, run, n),
        Some(Cmd::Rollback {
            run_id,
            yes,
            profile,
        }) => cmd_rollback(&ctx, &run_id, yes, profile).await,
        Some(Cmd::Job(JobCmd::New { out, force })) => cmd_job_new(&out, force),
    }
}

async fn run_tui(
    ctx: Ctx,
    job_path: Option<PathBuf>,
    profile: Option<String>,
) -> anyhow::Result<u8> {
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        eprintln!(
            "hata: TUI için etkileşimli bir terminal gerekli (stdin/stdout TTY değil).\n\
             Betik/cron kullanımı için alt komutlar: cfdns --help (örn. cfdns plan --job ...)"
        );
        return Ok(2);
    }
    tui::run(tui::TuiOptions {
        config: ctx.config,
        config_path: ctx.config_path,
        job_path,
        profile,
    })
    .await?;
    if tui::apply_was_cancelled() {
        eprintln!("Uygulama kullanıcı tarafından yarıda kesildi; kalan kalemler uygulanmadı.");
        return Ok(EXIT_CANCELLED);
    }
    Ok(0)
}

// ---------------------------------------------------------------- profiles

async fn cmd_profiles(mut ctx: Ctx, c: ProfilesCmd) -> anyhow::Result<u8> {
    match c {
        ProfilesCmd::List => {
            eprintln!("config: {}", ctx.config_path.display());
            if ctx.config.accounts.is_empty() {
                println!("Hiç profil yok. Eklemek için: cfdns profiles add <ad> --token-env CF_API_TOKEN_<AD>");
                return Ok(0);
            }
            let rows: Vec<Vec<String>> = ctx
                .config
                .accounts
                .iter()
                .map(|(name, p)| {
                    vec![
                        name.clone(),
                        p.auth_source(name),
                        p.account_id.clone().unwrap_or_else(|| "-".into()),
                        p.description.clone().unwrap_or_default(),
                    ]
                })
                .collect();
            print_table(&["PROFİL", "KİMLİK", "ACCOUNT_ID", "AÇIKLAMA"], &rows);
            Ok(0)
        }
        ProfilesCmd::Add {
            name,
            token_env,
            token_stdin,
            account_id,
            description,
            force,
        } => {
            if name.is_empty()
                || !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                bail!("geçersiz profil adı '{name}': sadece harf, rakam, '-' ve '_' kullanın");
            }
            let existing = ctx.config.accounts.get(&name).cloned();
            if existing.is_some() && !force {
                bail!("'{name}' profili zaten var; güncellemek için --force kullanın");
            }
            let mut p = existing.clone().unwrap_or_default();
            if let Some(var) = token_env {
                let ok = var
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                    && var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                if !ok {
                    bail!("geçersiz ortam değişkeni adı: '{var}'");
                }
                p.api_token = None;
                p.api_token_env = Some(var);
            }
            if token_stdin {
                let token = read_secret_line("Cloudflare API token: ")?;
                if token.is_empty() {
                    bail!("stdin'den boş token okundu");
                }
                p.api_token = Some(token);
                p.api_token_env = None;
            }
            if account_id.is_some() {
                p.account_id = account_id;
            }
            if description.is_some() {
                p.description = description;
            }
            ctx.config.accounts.insert(name.clone(), p);
            ctx.config.save(&ctx.config_path)?;
            let p = &ctx.config.accounts[&name];
            println!(
                "Profil {}: {} ({})",
                if existing.is_some() {
                    "güncellendi"
                } else {
                    "eklendi"
                },
                name,
                ctx.config_path.display()
            );
            println!("Kimlik kaynağı: {}", p.auth_source(&name));
            if p.auth_source(&name).starts_with("eksik") {
                println!(
                    "Not: token henüz erişilebilir değil. Örn: {}",
                    cfdns::config::env_set_cmd(
                        &p.api_token_env
                            .clone()
                            .unwrap_or_else(|| cfdns::config::fallback_token_env(&name)),
                        "<token>"
                    )
                );
            }
            Ok(0)
        }
        ProfilesCmd::Verify { name } => {
            let (client, p) = ctx.client(&name)?;
            let status = client.verify_with_account(p.account_id.as_deref()).await?;
            println!("{name}: {status}");
            if cfdns::cf::is_active_status(&status) {
                Ok(0)
            } else {
                eprintln!("uyarı: token etkin değil ('{status}'); plan/apply 401/403 alacaktır");
                Ok(2)
            }
        }
    }
}

/// Gizli satir okur. stdin terminalse yankisiz (raw mod) okur; degilse (pipe) satir okur.
fn read_secret_line(prompt: &str) -> anyhow::Result<String> {
    let stdin = std::io::stdin();
    if !stdin.is_terminal() {
        let mut s = String::new();
        stdin.read_line(&mut s).context("stdin okunamadı")?;
        return Ok(s.trim().to_string());
    }
    eprint!("{prompt}");
    let _ = std::io::stderr().flush();
    let s = read_noecho().context("terminalden okunamadı")?;
    eprintln!();
    match s {
        Some(s) => Ok(s.trim().to_string()),
        None => bail!("iptal edildi"),
    }
}

/// Raw modda Enter'a kadar tuslari toplar (ekrana yazmaz). Ctrl+C/Esc: None.
fn read_noecho() -> std::io::Result<Option<String>> {
    use crossterm::event::{read, Event, KeyCode, KeyEventKind, KeyModifiers};
    struct RawGuard;
    impl Drop for RawGuard {
        fn drop(&mut self) {
            let _ = crossterm::terminal::disable_raw_mode();
        }
    }
    crossterm::terminal::enable_raw_mode()?;
    let _g = RawGuard;
    let mut s = String::new();
    loop {
        match read()? {
            Event::Key(k) if k.kind != KeyEventKind::Release => match k.code {
                KeyCode::Enter => return Ok(Some(s)),
                KeyCode::Esc => return Ok(None),
                KeyCode::Char('c') | KeyCode::Char('d')
                    if k.modifiers.contains(KeyModifiers::CONTROL) =>
                {
                    return Ok(None)
                }
                KeyCode::Backspace => {
                    s.pop();
                }
                KeyCode::Char(c) => s.push(c),
                _ => {}
            },
            Event::Paste(p) => s.push_str(&p),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- accounts / zones / records

async fn cmd_accounts(ctx: &Ctx, profile: &str) -> anyhow::Result<u8> {
    let (client, _) = ctx.client(profile)?;
    let accounts = client.list_accounts().await?;
    let rows: Vec<Vec<String>> = accounts
        .iter()
        .map(|a| vec![a.id.clone(), a.name.clone()])
        .collect();
    print_table(&["ACCOUNT_ID", "AD"], &rows);
    eprintln!("{} hesap", accounts.len());
    Ok(0)
}

async fn cmd_zones(
    ctx: &Ctx,
    profile: &str,
    account_id: Option<String>,
    mx: bool,
) -> anyhow::Result<u8> {
    let (client, p) = ctx.client(profile)?;
    let account_id = account_id.or_else(|| p.account_id.clone());
    status("Zone'lar listeleniyor...");
    let zones = query::list_zones_sorted(&client, account_id.as_deref()).await?;
    clear_status();

    if !mx {
        let rows: Vec<Vec<String>> = zones
            .iter()
            .map(|z| {
                vec![
                    z.name.clone(),
                    z.status.clone(),
                    query::account_label(z),
                    z.id.clone(),
                ]
            })
            .collect();
        print_table(&["ZONE", "DURUM", "HESAP", "ZONE_ID"], &rows);
        eprintln!("{} zone", zones.len());
        return Ok(0);
    }

    let results = query::zones_mx(&client, &zones, ctx.config.concurrency(), zone_progress).await;
    clear_status();

    let mut rows = Vec::new();
    let mut errors = 0;
    for r in &results {
        let mx = match &r.mx {
            Ok(recs) => query::mx_display(recs),
            Err(e) => {
                errors += 1;
                format!("HATA: {e}")
            }
        };
        rows.push(vec![
            r.zone.name.clone(),
            r.zone.status.clone(),
            query::account_label(&r.zone),
            mx,
        ]);
    }
    print_table(&["ZONE", "DURUM", "HESAP", "MX"], &rows);
    eprintln!(
        "{} zone{}",
        zones.len(),
        if errors > 0 {
            format!(", {errors} hata")
        } else {
            String::new()
        }
    );
    Ok(if errors > 0 { 2 } else { 0 })
}

async fn cmd_records(ctx: &Ctx, a: RecordsArgs) -> anyhow::Result<u8> {
    let (client, p) = ctx.client(&a.profile)?;
    let q = query::RecordSearch {
        record_type: a.record_type.clone(),
        name: a.name.clone(),
        zones: a.zones.clone(),
        content_contains: a.content_contains.clone(),
        account_id: a.account_id.clone().or_else(|| p.account_id.clone()),
    };

    status("Zone'lar listeleniyor...");
    let zones = query::search_zones(&client, &q).await?;
    clear_status();

    let res =
        query::search_records_in(&client, &q, &zones, ctx.config.concurrency(), zone_progress)
            .await;
    clear_status();

    if a.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&query::records_json(&res))?
        );
    } else {
        let rows: Vec<Vec<String>> = res
            .found
            .iter()
            .map(|(zone, r)| {
                vec![
                    zone.clone(),
                    r.record_type.clone(),
                    r.name.clone(),
                    if r.ttl == 1 {
                        "auto".into()
                    } else {
                        r.ttl.to_string()
                    },
                    query::record_content_display(r),
                ]
            })
            .collect();
        print_table(&["ZONE", "TİP", "İSİM", "TTL", "İÇERİK"], &rows);
    }
    eprintln!(
        "{} kayıt, {} zone'da (taranan: {})",
        res.found.len(),
        res.zones_with_records(),
        res.zones_scanned
    );
    for e in &res.errors {
        eprintln!("HATA: {e}");
    }
    Ok(if res.errors.is_empty() { 0 } else { 2 })
}

/// `query::for_each_zone` ilerlemesini durum satirina yazar.
fn zone_progress(done: usize, total: usize) {
    status(&format!("[{done}/{total}] zone tarandı"));
}

// ---------------------------------------------------------------- plan / apply

struct Prepared {
    job: Job,
    profile: String,
    client: CfClient,
    plan: Plan,
}

async fn prepare_plan(
    ctx: &Ctx,
    job_path: &Path,
    profile: Option<String>,
) -> anyhow::Result<Prepared> {
    let mut job = Job::load(job_path)?;
    let profile = profile.unwrap_or_else(|| job.account.clone());
    let (client, p) = ctx.client(&profile)?;
    // account_id onceligi: job.account_id > profile.account_id
    if job.account_id.is_none() {
        job.account_id = p.account_id.clone();
    }
    job.account = profile.clone();

    let (tx, h) = progress_reporter();
    let res = engine::build_plan(&client, &job, &profile, ctx.config.concurrency(), Some(tx)).await;
    let _ = h.await;
    let plan = res?;
    Ok(Prepared {
        job,
        profile,
        client,
        plan,
    })
}

async fn cmd_plan(
    ctx: &Ctx,
    job_path: &Path,
    profile: Option<String>,
    json: bool,
    out: Option<PathBuf>,
    all: bool,
) -> anyhow::Result<u8> {
    let pr = prepare_plan(ctx, job_path, profile).await?;
    if let Some(out) = &out {
        std::fs::write(out, serde_json::to_vec_pretty(&pr.plan)?)
            .with_context(|| format!("yazılamadı: {}", out.display()))?;
        eprintln!("Plan yazıldı: {}", out.display());
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&pr.plan)?);
    } else {
        print_plan(&pr.plan, Some(&pr.job), all, true);
        println!();
        println!(
            "Bu bir dry-run'dır; hiçbir kayıt değiştirilmedi. Uygulamak için: cfdns apply --job {}",
            job_path.display()
        );
    }
    Ok(unresolved_code(&pr.plan))
}

/// Planda conflict/hata kalemi varsa uyarir ve EXIT_UNRESOLVED dondurur.
fn unresolved_code(plan: &Plan) -> u8 {
    let c = plan.counts();
    if c.conflict + c.error > 0 {
        eprintln!(
            "uyarı: işlenemeyen kalem var (conflict {}, hata {}); bu zone'lar değiştirilmedi/değiştirilmeyecek",
            c.conflict, c.error
        );
        EXIT_UNRESOLVED
    } else {
        0
    }
}

async fn cmd_apply(
    ctx: &Ctx,
    job_path: &Path,
    profile: Option<String>,
    yes: bool,
    only: Vec<String>,
) -> anyhow::Result<u8> {
    let Prepared {
        job,
        profile,
        client,
        mut plan,
    } = prepare_plan(ctx, job_path, profile).await?;

    if !only.is_empty() {
        let wanted: Vec<String> = only
            .iter()
            .map(|z| normalize_name(z))
            .filter(|z| !z.is_empty())
            .collect();
        let missing: Vec<&String> = wanted
            .iter()
            .filter(|w| {
                !plan
                    .zones
                    .iter()
                    .any(|z| normalize_name(&z.zone.name) == **w)
            })
            .collect();
        if wanted.is_empty() || !missing.is_empty() {
            bail!(
                "--only içindeki zone(lar) planda yok: {} (yazım hatası? `cfdns plan --job ... --all` ile kontrol edin)",
                missing
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        for it in plan.items.iter_mut() {
            if !wanted.contains(&normalize_name(&it.zone_name)) {
                it.selected = false;
            }
        }
    }

    print_plan(&plan, Some(&job), false, false);
    let n = plan.selected_changes().count();
    if n == 0 {
        println!("\nUygulanacak değişiklik yok.");
        return Ok(unresolved_code(&plan));
    }
    println!();
    if !confirm(
        yes,
        &format!("{n} değişiklik '{profile}' profiline uygulanacak."),
    )? {
        println!("İptal edildi; hiçbir değişiklik yapılmadı.");
        return Ok(0);
    }

    let root = ctx.config.log_root();
    let mut journal = Journal::start(&root, &profile, &job, &plan, None)?;
    run_apply(ctx, &client, &plan, Some(&job), &mut journal).await
}

async fn run_apply(
    ctx: &Ctx,
    client: &CfClient,
    plan: &Plan,
    job: Option<&Job>,
    journal: &mut Journal,
) -> anyhow::Result<u8> {
    let run_id = journal.run_id.clone();
    eprintln!("run_id: {run_id}");
    let (tx, h) = progress_reporter();
    // Ctrl+C: yeni kalem baslatma, ucustakileri bitirip logla; ikinci Ctrl+C zorla cikar.
    let cancel = Arc::new(AtomicBool::new(false));
    let sig = {
        let cancel = cancel.clone();
        tokio::spawn(async move {
            if tokio::signal::ctrl_c().await.is_ok() {
                cancel.store(true, Ordering::SeqCst);
                clear_status();
                eprintln!(
                    "\nİptal isteniyor: yeni kalem başlatılmayacak, uçuştaki istekler tamamlanıp loglanıyor... \
                     (zorla çıkmak için tekrar Ctrl+C)"
                );
                if tokio::signal::ctrl_c().await.is_ok() {
                    eprintln!("Zorla çıkılıyor; uçuştaki kalemler journal'da 'niyet' olarak kalabilir (rollback bunları canlı durumla değerlendirir).");
                    std::process::exit(EXIT_CANCELLED as i32);
                }
            }
        })
    };
    let res = engine::apply_plan_cancellable(
        client,
        plan,
        journal,
        ctx.config.concurrency(),
        Some(tx),
        &cancel,
    )
    .await;
    sig.abort();
    let _ = h.await;
    let report = match res {
        Ok(r) => r,
        Err(e) => {
            let (ok, failed) = journal::load_run_summary(&journal.root, &run_id)
                .map(|s| (s.ok, s.failed))
                .unwrap_or((0, 0));
            let _ = journal.finish(ok, failed);
            return Err(e.context(format!(
                "uygulama yarıda kaldı (run_id {run_id}, log: {})",
                journal.run_dir.display()
            )));
        }
    };
    // summary.json'u apply_plan zaten yazdi (journal.finish).

    let failures: Vec<_> = report.results.iter().filter(|r| !r.ok).collect();
    if !failures.is_empty() {
        println!("\nBaşarısız kalemler:");
        let show_rule = job.is_some_and(Job::labels_rules);
        let rows: Vec<Vec<String>> = failures
            .iter()
            .map(|r| {
                let it = plan.items.get(r.index);
                let mut row = vec![
                    it.map(|i| i.zone_name.clone()).unwrap_or_default(),
                    it.map(|i| journal::kind_label(i.kind).to_string())
                        .unwrap_or_default(),
                    it.map(|i| item_type_name(i).1).unwrap_or_default(),
                    r.message.clone(),
                ];
                if show_rule {
                    row.insert(0, it.map(item_rule_cell).unwrap_or_default());
                }
                row
            })
            .collect();
        if show_rule {
            print_table(&["KURAL", "ZONE", "İŞLEM", "İSİM", "HATA"], &rows);
        } else {
            print_table(&["ZONE", "İŞLEM", "İSİM", "HATA"], &rows);
        }
    }
    let cancelled = report
        .results
        .iter()
        .filter(|r| !r.ok && r.message == engine::CANCELLED_MSG)
        .count();
    let c = plan.counts();
    println!();
    let mut line = format!(
        "Sonuç: {} başarılı, {} başarısız",
        report.ok,
        report.failed - cancelled
    );
    if cancelled > 0 {
        line.push_str(&format!(", {cancelled} iptal (uygulanmadı)"));
    }
    if c.conflict + c.error > 0 {
        line.push_str(&format!(
            " | işlenemeyen: {} conflict, {} hata (dokunulmadı)",
            c.conflict, c.error
        ));
    }
    println!("{line}");
    println!("run_id: {run_id}");
    println!("Run dizini: {}", journal.run_dir.display());
    println!(
        "Log: {}",
        journal::changes_log_path(&journal.root).display()
    );
    println!("Geri almak için: cfdns rollback {run_id}");
    Ok(if cancelled > 0 {
        EXIT_CANCELLED
    } else if report.failed > 0 {
        2
    } else if c.conflict + c.error > 0 {
        EXIT_UNRESOLVED
    } else {
        0
    })
}

fn confirm(yes: bool, what: &str) -> anyhow::Result<bool> {
    if yes {
        return Ok(true);
    }
    if !std::io::stdin().is_terminal() {
        bail!("onay gerekiyor ama stdin bir terminal değil; onaysız uygulamak için --yes kullanın");
    }
    eprint!("{what} Devam etmek için \"evet\" yazın: ");
    let _ = std::io::stderr().flush();
    let mut s = String::new();
    std::io::stdin()
        .read_line(&mut s)
        .context("stdin okunamadı")?;
    Ok(s.trim().to_lowercase() == "evet")
}

fn item_type_name(it: &PlanItem) -> (String, String) {
    if let Some(a) = &it.after {
        (a.record_type.clone(), a.name.clone())
    } else if let Some(b) = &it.before {
        (b.record_type.clone(), b.name.clone())
    } else {
        ("-".into(), "-".into())
    }
}

fn item_change_text(it: &PlanItem) -> String {
    let before = it
        .before
        .as_ref()
        .map(|b| journal::display_content(&b.record_type, &b.content));
    let after = it
        .after
        .as_ref()
        .map(|a| journal::display_content(&a.record_type, &a.content));
    let base = match it.kind {
        ItemKind::Create => format!("(yok) -> {}", after.unwrap_or_else(|| "-".into())),
        ItemKind::Update => format!(
            "{} -> {}",
            before.unwrap_or_else(|| "-".into()),
            after.unwrap_or_else(|| "-".into())
        ),
        ItemKind::Delete => format!("{} -> (silinecek)", before.unwrap_or_else(|| "-".into())),
        ItemKind::NoChange => before.or(after).unwrap_or_default(),
        ItemKind::Skip | ItemKind::Conflict | ItemKind::Error => String::new(),
    };
    match (base.is_empty(), it.note.trim().is_empty()) {
        (true, _) => it.note.trim().to_string(),
        (false, true) => base,
        (false, false) => format!("{base}  [{}]", it.note.trim()),
    }
}

/// Plan tablosundaki kural hucresi: `2` (kural no, 1 tabanli) ya da `-`.
fn item_rule_cell(it: &PlanItem) -> String {
    match (it.rule_index, it.action_index) {
        (Some(r), Some(a)) => format!("{}.{}", r + 1, a + 1),
        (Some(r), None) => (r + 1).to_string(),
        (None, Some(a)) => format!("1.{}", a + 1),
        (None, None) => "-".into(),
    }
}

/// `job` verilirse kurallar Turkce cumle olarak listelenir; birden fazla/adli kuralda
/// tabloya KURAL sutunu (`kural.eylem`) eklenir.
fn print_plan(plan: &Plan, job: Option<&Job>, all: bool, show_unmatched_hint: bool) {
    let c = plan.counts();
    println!(
        "İş: {}  Profil: {}  Plan zamanı: {}",
        plan.job_name,
        plan.profile,
        plan.created_at.format("%Y-%m-%d %H:%M:%SZ")
    );
    let show_rule = job.is_some_and(Job::labels_rules);
    if let Some(j) = job.filter(|j| !j.rules.is_empty()) {
        println!("Kurallar (hepsi her alan adının aynı ilk durumuna göre değerlendirilir):");
        for (i, r) in j.rules.iter().enumerate() {
            println!("  {}: {}", r.label(i), r.describe_tr());
        }
    }
    println!(
        "Zone: toplam {}, {} {}",
        c.zones_total,
        if show_rule {
            "en az bir kuralı sağlayan"
        } else {
            "koşulu sağlayan"
        },
        c.zones_matched
    );

    let mut matched: Vec<_> = plan.zones.iter().filter(|z| z.matched).collect();
    matched.sort_by(|a, b| a.zone.name.cmp(&b.zone.name));
    if !matched.is_empty() {
        println!("\nEşleşen zone'lar:");
        for z in &matched {
            if show_rule {
                // Kural basina bir satir (kural sonucu + kosul ayrintilari).
                println!("  {}", z.zone.name);
                for d in &z.details {
                    println!("      {d}");
                }
            } else {
                println!("  {}  {}", z.zone.name, z.details.join("; "));
            }
        }
    }
    let errs: Vec<_> = plan.zones.iter().filter(|z| z.error.is_some()).collect();
    if !errs.is_empty() {
        println!("\nHatalı zone'lar:");
        for z in errs {
            println!("  {}  {}", z.zone.name, z.error.as_deref().unwrap_or(""));
        }
    }

    let rows: Vec<Vec<String>> = plan
        .items
        .iter()
        .filter(|i| {
            all || i.kind.is_change() || matches!(i.kind, ItemKind::Conflict | ItemKind::Error)
        })
        .map(|i| {
            let (t, n) = item_type_name(i);
            let mut kind = journal::kind_label(i.kind).to_string();
            if i.kind.is_change() && !i.selected {
                kind.push_str(" (atlanacak)");
            }
            let mut row = vec![kind, i.zone_name.clone(), t, n, item_change_text(i)];
            if show_rule {
                row.insert(0, item_rule_cell(i));
            }
            row
        })
        .collect();
    println!();
    if rows.is_empty() {
        println!(
            "Gösterilecek kalem yok{}.",
            if all {
                ""
            } else {
                " (değişiklik/conflict/hata yok; hepsi için --all)"
            }
        );
    } else {
        if show_rule {
            print_table(
                &["KURAL", "İŞLEM", "ZONE", "TİP", "İSİM", "DEĞİŞİKLİK"],
                &rows,
            );
        } else {
            print_table(&["İŞLEM", "ZONE", "TİP", "İSİM", "DEĞİŞİKLİK"], &rows);
        }
    }
    println!();
    println!(
        "Özet: create {}, update {}, delete {}, değişiklik yok {}, atlandı {}, conflict {}, hata {} | seçili değişiklik: {}",
        c.create,
        c.update,
        c.delete,
        c.no_change,
        c.skip,
        c.conflict,
        c.error,
        plan.selected_changes().count()
    );
    if show_unmatched_hint && c.zones_total > c.zones_matched && !all {
        println!(
            "(Koşulu sağlamayan {} zone listelenmedi; JSON için --json)",
            c.zones_total - c.zones_matched
        );
    }
}

// ---------------------------------------------------------------- runs / log / rollback

fn cmd_runs(ctx: &Ctx) -> anyhow::Result<u8> {
    let root = ctx.config.log_root();
    let runs = journal::list_runs(&root)?;
    if runs.is_empty() {
        println!("Kayıtlı run yok ({}).", root.display());
        return Ok(0);
    }
    let rows: Vec<Vec<String>> = runs
        .iter()
        .map(|r| {
            vec![
                r.run_id.clone(),
                r.profile.clone(),
                r.job_name.clone(),
                r.started_at.format("%Y-%m-%d %H:%M:%SZ").to_string(),
                if r.finished_at.is_some() {
                    "bitti".into()
                } else {
                    "yarım".into()
                },
                r.ok.to_string(),
                r.failed.to_string(),
                r.rollback_of.clone().unwrap_or_else(|| "-".into()),
            ]
        })
        .collect();
    print_table(
        &[
            "RUN_ID",
            "PROFİL",
            "İŞ",
            "BAŞLANGIÇ",
            "DURUM",
            "OK",
            "HATA",
            "GERİ_ALINAN",
        ],
        &rows,
    );
    Ok(0)
}

fn cmd_log(ctx: &Ctx, run: Option<String>, n: Option<usize>) -> anyhow::Result<u8> {
    let root = ctx.config.log_root();
    let entries = match &run {
        Some(id) => {
            let mut v = journal::load_run_changes(&root, id)?;
            if let Some(n) = n {
                let start = v.len().saturating_sub(n);
                v.drain(..start);
            }
            v
        }
        None => journal::tail_changes(&root, n.unwrap_or(50))?,
    };
    if entries.is_empty() {
        println!("Kayıt yok.");
    }
    for e in &entries {
        println!("{}", journal::format_log_line(e));
    }
    eprintln!("Log: {}", journal::changes_log_path(&root).display());
    Ok(0)
}

async fn cmd_rollback(
    ctx: &Ctx,
    run_id: &str,
    yes: bool,
    profile: Option<String>,
) -> anyhow::Result<u8> {
    let root = ctx.config.log_root();
    let summary = journal::load_run_summary(&root, run_id)?;
    let profile = match profile {
        Some(p) => p,
        None if summary.profile != "?" => summary.profile.clone(),
        None => bail!("run'ın profili bilinmiyor; --profile ile belirtin"),
    };
    if summary.finished_at.is_none() {
        eprintln!(
            "uyarı: {run_id} yarım kalmış bir run; sonucu loglanmamış ('niyet') kalemler canlı durumla \
             değerlendirilir ve planda 'belirsiz kalem' olarak işaretlenir"
        );
    }
    let (_, bad) = journal::load_run_changes_lenient(&root, run_id)?;
    if !bad.is_empty() {
        eprintln!(
            "uyarı: {run_id} changes.jsonl içinde okunamayan {} satır atlandı (satır: {:?})",
            bad.len(),
            bad
        );
    }
    let (client, p) = ctx.client(&profile)?;
    status("Rollback planı hazırlanıyor...");
    let res = engine::build_rollback_plan(&client, &root, run_id, &profile).await;
    clear_status();
    let plan = res?;

    print_plan(&plan, None, false, false);
    let n = plan.selected_changes().count();
    if n == 0 {
        let c = plan.counts();
        if c.conflict + c.error > 0 {
            println!(
                "\nGeri alınabilecek değişiklik yok; {} kalem geri alınamadı (conflict {}, hata {}).",
                c.conflict + c.error,
                c.conflict,
                c.error
            );
            return Ok(EXIT_UNRESOLVED);
        }
        println!("\nGeri alınacak değişiklik yok.");
        return Ok(0);
    }
    println!();
    if !confirm(
        yes,
        &format!("{run_id} run'ının {n} değişikliği geri alınacak."),
    )? {
        println!("İptal edildi; hiçbir değişiklik yapılmadı.");
        return Ok(0);
    }

    let job = Job {
        name: if plan.job_name.trim().is_empty() {
            format!("rollback-{}", summary.job_name)
        } else {
            plan.job_name.clone()
        },
        description: Some(format!("{run_id} run'ının geri alınması")),
        account: profile.clone(),
        account_id: p.account_id.clone(),
        zones: ZoneSelector::default(),
        rules: vec![],
    };
    let mut journal = Journal::start(&root, &profile, &job, &plan, Some(run_id))?;
    run_apply(ctx, &client, &plan, None, &mut journal).await
}

// ---------------------------------------------------------------- job new

fn cmd_job_new(out: &Path, force: bool) -> anyhow::Result<u8> {
    if out.exists() && !force {
        bail!(
            "{} zaten var; üzerine yazmak için --force kullanın",
            out.display()
        );
    }
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("dizin oluşturulamadı: {}", dir.display()))?;
    }
    std::fs::write(out, query::JOB_TEMPLATE)
        .with_context(|| format!("yazılamadı: {}", out.display()))?;
    println!("Örnek job yazıldı: {}", out.display());
    println!("Sonraki adım: cfdns plan --job {}", out.display());
    Ok(0)
}

// ---------------------------------------------------------------- cikti yardimcilari

/// Stderr terminalse tek satirlik durum metni (uzerine yazilir).
fn status(s: &str) {
    if std::io::stderr().is_terminal() {
        eprint!("\r\x1b[2K{s}");
        let _ = std::io::stderr().flush();
    }
}

fn clear_status() {
    if std::io::stderr().is_terminal() {
        eprint!("\r\x1b[2K");
        let _ = std::io::stderr().flush();
    }
}

fn progress_reporter() -> (UnboundedSender<Progress>, tokio::task::JoinHandle<()>) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Progress>();
    let h = tokio::spawn(async move {
        let mut failed = 0usize;
        while let Some(p) = rx.recv().await {
            match p {
                Progress::ZonesListed { total } => {
                    status(&format!("{total} zone bulundu, taranıyor..."))
                }
                Progress::ZoneScanned {
                    zone, done, total, ..
                } => status(&format!("[{done}/{total}] tarandı: {zone}")),
                Progress::ApplyStarted { total } => status(&format!("Uygulanıyor: 0/{total}")),
                Progress::ItemApplied {
                    done, total, ok, ..
                } => {
                    if !ok {
                        failed += 1;
                    }
                    let f = if failed > 0 {
                        format!(" (başarısız: {failed})")
                    } else {
                        String::new()
                    };
                    status(&format!("Uygulanıyor: {done}/{total}{f}"));
                }
                Progress::Message(m) => {
                    clear_status();
                    eprintln!("{m}");
                }
            }
        }
        clear_status();
    });
    (tx, h)
}

/// Basit hizali tablo; son sutun doldurulmaz (uzun icerik satir kaydirsin).
fn print_table(headers: &[&str], rows: &[Vec<String>]) {
    let cols = headers.len();
    let mut w: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for r in rows {
        for (i, c) in r.iter().enumerate().take(cols) {
            w[i] = w[i].max(c.chars().count());
        }
    }
    let line = |cells: Vec<&str>| {
        let mut s = String::new();
        for (i, c) in cells.iter().enumerate() {
            if i + 1 == cells.len() {
                s.push_str(c);
            } else {
                s.push_str(c);
                s.push_str(&" ".repeat(w[i].saturating_sub(c.chars().count()) + 2));
            }
        }
        s.trim_end().to_string()
    };
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", line(headers.to_vec()));
    for r in rows {
        let _ = writeln!(out, "{}", line(r.iter().map(String::as_str).collect()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn job_template_parses() {
        let j: Job = toml::from_str(query::JOB_TEMPLATE).expect("sablon gecerli bir Job olmali");
        j.validate().unwrap();
        assert_eq!(j.name, "dmarc-standart");
        assert_eq!(j.account, "ornek");
        assert_eq!(j.rules.len(), 2);
        assert_eq!(j.rules[0].conditions.len(), 1);
        assert_eq!(j.rules[0].actions.len(), 1);
        assert!(j.rules[0].enabled && !j.rules[1].enabled);
        assert_eq!(j.rules[1].actions[0].for_each(), Some(1));
    }

    #[test]
    fn repo_job_parses() {
        let j: Job = toml::from_str(include_str!("../jobs/dmarc-standart.toml")).unwrap();
        assert_eq!(j.rules.len(), 1);
        assert_eq!(j.rules[0].actions.len(), 1);
    }

    #[test]
    fn readme_job_reference_parses() {
        let readme = include_str!("../README.md");
        let sec = readme
            .split("## İş dosyası referansı")
            .nth(1)
            .expect("bolum yok");
        let sec = sec.split("\n## ").next().unwrap();
        // Bolumdeki TUM toml bloklari gecerli is olmali.
        let mut n = 0;
        for block in sec.split("```toml\n").skip(1) {
            let block = block.split("```").next().unwrap();
            let j: Job = toml::from_str(block)
                .unwrap_or_else(|e| panic!("README toml blogu gecersiz: {e}\n{block}"));
            j.validate()
                .unwrap_or_else(|e| panic!("README toml blogu gecersiz: {e:#}\n{block}"));
            n += 1;
        }
        assert!(
            n >= 5,
            "README is referansinda en az 5 ornek bekleniyordu ({n})"
        );
    }

    #[test]
    fn rule_cell() {
        let mut it: PlanItem = serde_json::from_value(serde_json::json!({
            "zone_id": "z", "zone_name": "a.com", "action_index": 1, "kind": "create",
            "record_id": null, "before": null, "after": null, "note": "", "selected": true
        }))
        .unwrap();
        assert_eq!(item_rule_cell(&it), "1.2");
        it.rule_index = Some(2);
        assert_eq!(item_rule_cell(&it), "3.2");
        it.action_index = None;
        it.rule_index = None;
        assert_eq!(item_rule_cell(&it), "-");
    }

    #[test]
    fn parse_apply_only() {
        let c = Cli::try_parse_from([
            "cfdns",
            "apply",
            "--job",
            "j.toml",
            "--only",
            "a.com,b.com",
            "--yes",
        ])
        .unwrap();
        match c.cmd {
            Some(Cmd::Apply { only, yes, .. }) => {
                assert_eq!(only, vec!["a.com", "b.com"]);
                assert!(yes);
            }
            _ => panic!("apply bekleniyordu"),
        }
    }
}
