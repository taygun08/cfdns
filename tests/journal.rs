//! journal.rs davranis testleri (tempfile kokunde).

use std::io::Write;

use cfdns::engine::{ItemKind, Plan, PlanItem};
use cfdns::job::Job;
use cfdns::journal::{self, ChangeEntry, Journal, Phase};
use cfdns::model::{DnsRecord, RecordPayload};

fn job(name: &str) -> Job {
    toml::from_str(&format!(
        r#"
name = "{name}"
account = "ornek"

[[conditions]]
type = "MX"
content = {{ mode = "exact", value = "mail.example.net" }}

[[actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "v=DMARC1; p=none; sp=none; adkim=r; aspf=r"
select = {{ mode = "prefix", value = "v=DMARC1" }}
"#
    ))
    .unwrap()
}

fn rec(id: &str, content: &str) -> DnsRecord {
    DnsRecord {
        id: id.into(),
        record_type: "TXT".into(),
        name: "_dmarc.ornek.com".into(),
        content: content.into(),
        ttl: 1,
        proxied: None,
        priority: None,
        comment: None,
        extra: Default::default(),
    }
}

fn payload(content: &str) -> RecordPayload {
    RecordPayload {
        record_type: "TXT".into(),
        name: "_dmarc.ornek.com".into(),
        content: content.into(),
        ttl: 1,
        proxied: None,
        priority: None,
        comment: None,
    }
}

fn plan(job_name: &str) -> Plan {
    Plan {
        job_name: job_name.into(),
        profile: "ornek".into(),
        created_at: chrono::Utc::now(),
        zones: vec![],
        items: vec![PlanItem {
            zone_id: "z1".into(),
            zone_name: "ornek.com".into(),
            rule_index: Some(0),
            action_index: Some(0),
            kind: ItemKind::Update,
            record_id: Some("abc".into()),
            before: Some(rec("abc", "\"v=DMARC1; p=reject\"")),
            after: Some(payload("\"v=DMARC1; p=none; sp=none; adkim=r; aspf=r\"")),
            note: "test".into(),
            selected: true,
            select: None,
            unmatched: vec![],
        }],
    }
}

fn entry(j: &Journal, phase: Phase, msg: &str) -> ChangeEntry {
    ChangeEntry {
        ts: chrono::Utc::now(),
        run_id: j.run_id.clone(),
        profile: "ornek".into(),
        job_name: "dmarc-standart".into(),
        zone_id: "z1".into(),
        zone_name: "ornek.com".into(),
        kind: ItemKind::Update,
        phase,
        record_id: Some("abc".into()),
        before: Some(rec("abc", "\"v=DMARC1; p=reject\"")),
        requested: Some(payload("\"v=DMARC1; p=none\"")),
        after: (phase == Phase::Done).then(|| rec("abc", "\"v=DMARC1; p=none\"")),
        message: msg.into(),
    }
}

#[test]
fn start_creates_layout_and_unique_run_ids() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let j1 = Journal::start(
        root,
        "ornek",
        &job("DMARC Standart"),
        &plan("dmarc-standart"),
        None,
    )
    .unwrap();
    let j2 = Journal::start(
        root,
        "ornek",
        &job("DMARC Standart"),
        &plan("dmarc-standart"),
        None,
    )
    .unwrap();
    let j3 = Journal::start(
        root,
        "ornek",
        &job("DMARC Standart"),
        &plan("dmarc-standart"),
        None,
    )
    .unwrap();

    assert!(j1.run_id.ends_with("-dmarc-standart"), "{}", j1.run_id);
    assert_eq!(j1.run_id.len(), "20261211T100000Z-dmarc-standart".len());
    // Ayni saniyede ise -2, -3 eki; her durumda benzersiz
    assert_ne!(j1.run_id, j2.run_id);
    assert_ne!(j2.run_id, j3.run_id);
    if j1.run_id[..16] == j2.run_id[..16] {
        assert_eq!(j2.run_id, format!("{}-2", j1.run_id));
    }

    assert!(j1.run_dir.join("job.toml").is_file());
    assert!(j1.run_dir.join("plan.json").is_file());
    assert!(root.join("changes.jsonl").is_file());
    assert!(root.join("changes.log").is_file());
    assert_eq!(j1.profile(), "ornek");
    assert_eq!(j1.job_name(), "DMARC Standart");

    // job.toml geri okunabilir
    let back: Job =
        toml::from_str(&std::fs::read_to_string(j1.run_dir.join("job.toml")).unwrap()).unwrap();
    assert_eq!(back.name, "DMARC Standart");
    assert_eq!(back.rules.len(), 1);
    assert_eq!(back.rules[0].actions.len(), 1);

    let p = journal::load_run_plan(root, &j1.run_id).unwrap();
    assert_eq!(p.items.len(), 1);
    assert_eq!(p.items[0].record_id.as_deref(), Some("abc"));
}

#[test]
fn record_roundtrip_and_log_line() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut j = Journal::start(
        root,
        "ornek",
        &job("dmarc-standart"),
        &plan("dmarc-standart"),
        None,
    )
    .unwrap();
    j.record(&entry(&j, Phase::Intent, "")).unwrap();
    j.record(&entry(&j, Phase::Done, "tamam")).unwrap();

    let back = journal::load_run_changes(root, &j.run_id).unwrap();
    assert_eq!(back.len(), 2);
    assert_eq!(back[0].phase, Phase::Intent);
    assert_eq!(back[1].phase, Phase::Done);
    assert_eq!(
        back[1].after.as_ref().unwrap().content,
        "\"v=DMARC1; p=none\""
    );
    assert_eq!(back[1].before.as_ref().unwrap().id, "abc");

    let log = std::fs::read_to_string(root.join("changes.log")).unwrap();
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2);
    let expected_tail = format!(
        "[{}] ornek ornek.com UPDATE done TXT _dmarc.ornek.com \"v=DMARC1; p=reject\" -> \"v=DMARC1; p=none\" (id=abc) tamam",
        j.run_id
    );
    assert!(lines[1].ends_with(&expected_tail), "{}", lines[1]);
    assert!(lines[1].as_bytes()[19] == b'Z', "{}", lines[1]); // 2026-12-11T10:00:00Z

    // global jsonl de ayni kayitlari icerir
    let global = journal::tail_changes(root, 10).unwrap();
    assert_eq!(global.len(), 2);

    // finish -> summary
    let s = j.finish(1, 0).unwrap();
    assert!(s.finished_at.is_some());
    let s2 = journal::load_run_summary(root, &j.run_id).unwrap();
    assert_eq!((s2.ok, s2.failed), (1, 0));
}

#[test]
fn truncated_last_line_is_tolerated() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut j = Journal::start(root, "p", &job("x"), &plan("x"), None).unwrap();
    j.record(&entry(&j, Phase::Done, "")).unwrap();
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(j.run_dir.join("changes.jsonl"))
        .unwrap();
    f.write_all(b"{\"ts\":\"2026-").unwrap();
    assert_eq!(journal::load_run_changes(root, &j.run_id).unwrap().len(), 1);
}

#[test]
fn tail_changes_last_n_skips_broken() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(journal::tail_changes(root, 5).unwrap().is_empty()); // dosya yok
    let mut j = Journal::start(root, "p", &job("x"), &plan("x"), None).unwrap();
    for i in 0..10 {
        j.record(&entry(&j, Phase::Done, &format!("m{i}"))).unwrap();
    }
    // bozuk satir ekle, sonra iki gecerli kayit daha
    std::fs::OpenOptions::new()
        .append(true)
        .open(root.join("changes.jsonl"))
        .unwrap()
        .write_all(b"bozuk satir\n")
        .unwrap();
    j.record(&entry(&j, Phase::Done, "m10")).unwrap();
    j.record(&entry(&j, Phase::Failed, "m11")).unwrap();

    let t = journal::tail_changes(root, 3).unwrap();
    let msgs: Vec<&str> = t.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(msgs, vec!["m10", "m11"]); // son 3 satirdan biri bozuk
    let t = journal::tail_changes(root, 4).unwrap();
    let msgs: Vec<&str> = t.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(msgs, vec!["m9", "m10", "m11"]);
    assert_eq!(journal::tail_changes(root, 100).unwrap().len(), 12);
    assert!(journal::tail_changes(root, 0).unwrap().is_empty());
}

#[test]
fn list_runs_newest_first_and_without_summary() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(journal::list_runs(root).unwrap().is_empty());

    // Elle olusturulmus eski run'lar (summary.json yok)
    for id in ["20250101T000000Z-eski", "20260601T120000Z-orta"] {
        let d = root.join("runs").join(id);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("plan.json"), serde_json::to_vec(&plan(id)).unwrap()).unwrap();
    }
    let mut j = Journal::start(
        root,
        "ornek",
        &job("yeni"),
        &plan("yeni"),
        Some("20260601T120000Z-orta"),
    )
    .unwrap();
    j.record(&entry(&j, Phase::Done, "")).unwrap();
    j.record(&entry(&j, Phase::Failed, "")).unwrap();
    // finish cagrilmadi: sayilar changes.jsonl'den gelir

    let runs = journal::list_runs(root).unwrap();
    let ids: Vec<&str> = runs.iter().map(|r| r.run_id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            j.run_id.as_str(),
            "20260601T120000Z-orta",
            "20250101T000000Z-eski"
        ]
    );
    assert!(runs[0].finished_at.is_none());
    assert_eq!((runs[0].ok, runs[0].failed), (1, 1));
    assert_eq!(
        runs[0].rollback_of.as_deref(),
        Some("20260601T120000Z-orta")
    );
    assert_eq!(runs[1].job_name, "20260601T120000Z-orta");
    assert_eq!(runs[1].profile, "ornek");
    assert!(runs[2].finished_at.is_none());

    j.finish(1, 1).unwrap();
    let runs = journal::list_runs(root).unwrap();
    assert!(runs[0].finished_at.is_some());
}
