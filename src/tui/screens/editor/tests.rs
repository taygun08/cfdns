//! E1 testleri.

use std::time::Instant;

use super::live::RecordCache;
use crate::model::{DnsRecord, Zone};

fn rec(id: &str, t: &str, name: &str, content: &str) -> DnsRecord {
    DnsRecord {
        id: id.into(),
        record_type: t.into(),
        name: name.into(),
        content: content.into(),
        ttl: 1,
        proxied: None,
        priority: if t == "MX" { Some(10) } else { None },
        comment: None,
        extra: Default::default(),
    }
}

/// F-KURAL (§7.2) kayıtları.
pub fn f_kural() -> Vec<(Zone, Vec<DnsRecord>)> {
    let z = |id: &str, n: &str, st: &str| Zone {
        id: id.into(),
        name: n.into(),
        status: st.into(),
        account: None,
    };
    vec![
        (
            z("z1", "alpha.com.tr", "active"),
            vec![
                rec("a1", "A", "alpha.com.tr", "203.0.113.10"),
                rec("a2", "A", "www.alpha.com.tr", "203.0.113.10"),
                rec("a3", "MX", "alpha.com.tr", "mail.example.net"),
                rec("a4", "TXT", "alpha.com.tr", "v=spf1 ip4:203.0.113.10 -all"),
            ],
        ),
        (
            z("z2", "beta.com", "active"),
            vec![
                rec("b1", "A", "beta.com", "198.51.100.20"),
                rec("b2", "A", "www.beta.com", "203.0.113.10"),
            ],
        ),
        (
            z("z3", "ornek.com.tr", "active"),
            vec![
                rec("o1", "A", "ornek.com.tr", "203.0.113.10"),
                DnsRecord {
                    comment: Some("eski".into()),
                    ..rec("o2", "TXT", "ornek.com.tr", "v=spf1 ip4:192.0.2.1 -all")
                },
                rec("o3", "TXT", "ornek.com.tr", "google-site-verification=abc"),
            ],
        ),
        (
            z("z4", "delta.org", "active"),
            vec![rec("d1", "A", "delta.org", "192.0.2.50")],
        ),
        (
            z("z5", "eta.com", "pending"),
            vec![rec("e1", "A", "eta.com", "203.0.113.10")],
        ),
    ]
}

pub fn f_kural_cache() -> RecordCache {
    RecordCache {
        profile: "ornek".into(),
        account_id: None,
        zones: f_kural().into_iter().map(|(z, r)| (z, Ok(r))).collect(),
        at: Instant::now(),
        complete: true,
    }
}

// ---------------------------------------------------------------------------
// Ortak yardımcılar

use crossterm::event::{KeyCode, MouseButton, MouseEventKind};

use super::{live, Editor};
use crate::engine::ItemKind;
use crate::job::{Action as JAction, Job, Rule};
use crate::tui::action::EditorStart;
use crate::tui::app::LoadedJob;
use crate::tui::screen::ScreenId;
use crate::tui::shell::Tui;
#[allow(unused_imports)]
use crate::tui::testkit::key_ev;
use crate::tui::testkit::{
    assert_invariants, ch, click_label, ctrl, find, key, mouse, render, test_tui, text,
};

fn load(name: &str) -> Job {
    Job::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("jobs")
            .join(name),
    )
    .unwrap()
}

fn typ(t: &mut Tui, s: &str) {
    for c in s.chars() {
        ch(t, c);
    }
}

fn is_editor(t: &Tui) -> bool {
    t.top_id() == Some(ScreenId::Editor)
}

#[derive(serde::Serialize)]
struct Parts<'a> {
    conditions: &'a [crate::job::Condition],
    actions: Vec<JAction>,
}

/// Kuralın anlamı: koşullar + eylemler (DEĞİŞTİR/SİL'de `name = "*"` ≡ ad yok) ve etkin kapsam.
fn meaning(job: &Job, i: usize) -> (String, String) {
    let r: &Rule = &job.rules[i];
    let actions = r
        .actions
        .iter()
        .cloned()
        .map(|a| match a {
            JAction::Replace {
                record_type,
                name,
                select,
                content,
                ttl,
                for_each,
            } => JAction::Replace {
                record_type,
                name: name.filter(|n| n != "*"),
                select,
                content,
                ttl,
                for_each,
            },
            JAction::Delete {
                record_type,
                name,
                select,
                for_each,
            } => JAction::Delete {
                record_type,
                name: name.filter(|n| n != "*"),
                select,
                for_each,
            },
            a => a,
        })
        .collect();
    (
        toml::to_string(&Parts {
            conditions: &r.conditions,
            actions,
        })
        .unwrap(),
        toml::to_string(r.scope(job)).unwrap(),
    )
}

/// Planın değişiklikleri: (alan adı, tür, kayıt adı, yeni değer).
fn changes(job: &Job) -> Vec<(String, ItemKind, String, String)> {
    let res = live::run(job, None, &f_kural_cache(), None);
    let mut v: Vec<_> = res
        .items
        .iter()
        .filter(|i| i.kind.is_change() || i.kind == ItemKind::Conflict)
        .map(|i| {
            let name = i
                .after
                .as_ref()
                .map(|a| a.name.clone())
                .or_else(|| i.before.as_ref().map(|b| b.name.clone()))
                .unwrap_or_default();
            let content = i
                .after
                .as_ref()
                .map(|a| a.content.trim_matches('"').to_string())
                .unwrap_or_default();
            (i.zone_name.clone(), i.kind, name, content)
        })
        .collect();
    v.sort_by(|a, b| (&a.0, &a.2).cmp(&(&b.0, &b.2)));
    v
}

/// Önizle/Kaydet ilk kez: iş adı sorulur (geçmişte ve işlem numarasında görünür). `name`
/// verilirse yazılır (öneri seçili gelir; ilk tuş yerine yazar), sonra Enter.
fn name_ok(t: &mut Tui, name: Option<&str>) {
    let s = text(&render(t, 80, 24));
    assert!(s.contains("İş · Ad"), "iş adı sorulur:\n{s}");
    if let Some(n) = name {
        typ(t, n);
    }
    key(t, KeyCode::Enter);
}

/// S + (yol) + Enter ile kaydeder; yazılan dosyayı okur.
fn save_via_s(t: &mut Tui, dir: &std::path::Path) -> Job {
    ch(t, 's');
    assert_eq!(t.modal_id(), Some("file"), "S kaydet penceresini açar");
    ctrl(t, 'u');
    let p = dir.join("kayit.toml");
    typ(t, p.to_str().unwrap());
    key(t, KeyCode::Enter);
    assert!(t.modal.is_none(), "kaydedildi");
    let s = std::fs::read_to_string(&p).unwrap();
    assert!(s.contains("[[rules]]"), "{s}");
    Job::load(&p).unwrap()
}

// ---------------------------------------------------------------------------
// Kabul senaryoları (§3.12)

#[test]
fn accept_a1_any_zone_a_record() {
    let mut t = test_tui();
    let mut n = 0;
    let mut k = |t: &mut Tui, c: KeyCode| {
        key(t, c);
        n += 1;
    };
    ch(&mut t, '1');
    let s = text(&render(&mut t, 80, 24));
    assert!(is_editor(&t), "{s}");
    assert!(s.contains("Başlangıç noktası seçin"), "{s}");
    assert!(s.contains("▶ Boş kural"), "ilk seçenek Boş kural:\n{s}");
    k(&mut t, KeyCode::Down);
    k(&mut t, KeyCode::Enter);
    let s = text(&render(&mut t, 80, 24));
    assert!(
        s.contains("Kural 1 · K1 · Değer"),
        "yürüyüş K1 değerini açar:\n{s}"
    );
    typ(&mut t, "203.0.113.10");
    k(&mut t, KeyCode::Enter);
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("E1 · Seçim"), "{s}");
    assert!(
        s.contains("[ 203.0.113.10"),
        "K1'deki değer dolu gelir:\n{s}"
    );
    k(&mut t, KeyCode::Enter);
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("E1 · Yeni değer"), "{s}");
    typ(&mut t, "198.51.100.20");
    k(&mut t, KeyCode::Enter);
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("✓ geçerli"), "{s}");
    assert!(
        s.contains("→ Şimdi: [ Önizle ] ile neyin değişeceğini görün."),
        "{s}"
    );
    assert!(
        s.contains("[DEĞİŞTİR] [her ad] adlı [A] kayıtlarından [tam olarak 203.0.113.10]"),
        "{s}"
    );
    assert_invariants(&mut t);
    // P: önizleme akışı (taslak app.job'a yazılır; sahte hesapta tarama başlamaz)
    ch(&mut t, 'p');
    name_ok(&mut t, None); // öneri: kural adından "a-tasima"
    let total = n + 3; // '1' + 'P' + ad (Enter)
    assert_eq!(total, 8, "8 tuş + 2 değer");
    assert_eq!(t.app.job.as_ref().unwrap().job.name, "a-tasima");
    let job = t.app.job.clone().unwrap().job;
    let file = load("ornek-a-kaydi-degistir.toml");
    assert_eq!(meaning(&job, 0), meaning(&file, 0));
    let ch_ = changes(&job);
    assert_eq!(ch_, changes(&file));
    let names: Vec<(&str, &str)> = ch_.iter().map(|c| (c.0.as_str(), c.2.as_str())).collect();
    assert_eq!(
        names,
        vec![
            ("alpha.com.tr", "alpha.com.tr"),
            ("alpha.com.tr", "www.alpha.com.tr"),
            ("beta.com", "www.beta.com"),
            ("ornek.com.tr", "ornek.com.tr"),
        ]
    );
    assert!(ch_.iter().all(|c| c.1 == ItemKind::Update));
    // Koşul yalnız rapor içindir: K1 alpha/beta/ornek'te EVET, delta'da HAYIR.
    let r = live::run(&job, Some(0), &f_kural_cache(), None);
    let yes: Vec<&str> = r
        .rows
        .iter()
        .filter(|x| x.outcome == live::Outcome::Yes)
        .map(|x| x.zone.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(yes, vec!["alpha.com.tr", "beta.com", "ornek.com.tr"]);
    // S + Enter ile kaydedilen dosya da anlamca eşit
    let dir = tempfile::tempdir().unwrap();
    let saved = save_via_s(&mut t, dir.path());
    assert_eq!(meaning(&saved, 0), meaning(&file, 0));
}

#[test]
fn accept_a2_cross_rule() {
    let mut t = test_tui();
    let mut n = 1;
    ch(&mut t, '1');
    for c in [KeyCode::Down, KeyCode::Down, KeyCode::Enter] {
        key(&mut t, c);
        n += 1;
    }
    let s = text(&render(&mut t, 80, 24));
    assert!(
        s.contains("Kural 1 · Hangi alan adlarında?"),
        "yürüyüş kapsamla başlar:\n{s}"
    );
    typ(&mut t, "ornek.com.tr");
    key(&mut t, KeyCode::Enter);
    n += 1;
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("EĞER [ornek.com.tr alan adında]"), "{s}");
    assert!(s.contains("K1 · Değer"), "{s}");
    typ(&mut t, "203.0.113.10");
    key(&mut t, KeyCode::Enter);
    n += 1;
    typ(
        &mut t,
        "v=spf1 ip4:203.0.113.10 include:_spf.google.com -all",
    );
    key(&mut t, KeyCode::Enter);
    n += 1;
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("Hangisi"), "{s}");
    assert!(s.contains("[ v=spf1"), "önek önerisi dolu gelir:\n{s}");
    key(&mut t, KeyCode::Enter);
    n += 1;
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("✓ geçerli"), "{s}");
    ch(&mut t, 'p');
    name_ok(&mut t, None);
    n += 2;
    assert_eq!(n, 10, "10 tuş + 3 değer");
    let job = t.app.job.clone().unwrap().job;
    let file = load("ornek-capraz-kural.toml");
    assert_eq!(
        meaning(&job, 0),
        meaning(&file, 0),
        "yalnızca 1. kural; kapsam kuralda"
    );
    let c = changes(&job);
    assert_eq!(c.len(), 1, "{c:?}");
    assert_eq!(c[0].0, "ornek.com.tr");
    assert_eq!(c[0].1, ItemKind::Update);
    assert_eq!(
        c[0].3,
        "v=spf1 ip4:203.0.113.10 include:_spf.google.com -all"
    );
    // google-site-verification'a dokunulmaz
    let res = live::run(&job, None, &f_kural_cache(), None);
    assert!(!res.items.iter().any(|i| i
        .before
        .as_ref()
        .is_some_and(|b| b.content.contains("google-site"))
        && i.kind.is_change()));
}

#[test]
fn accept_a4_without_template() {
    let mut t = test_tui();
    let mut n = 1;
    let mut k = |t: &mut Tui, c: KeyCode| {
        key(t, c);
        n += 1;
    };
    ch(&mut t, '1');
    k(&mut t, KeyCode::Enter); // Boş kural
    let s = text(&render(&mut t, 80, 24));
    assert!(
        s.contains("[+ Koşul ekle]") && s.contains("[+ Eylem ekle]"),
        "{s}"
    );
    assert!(!s.contains("Kural 1 · "), "yürüyüş yok:\n{s}");
    k(&mut t, KeyCode::Enter); // kapsam
    typ(&mut t, "ornek.com.tr");
    k(&mut t, KeyCode::Enter);
    k(&mut t, KeyCode::Enter); // [+ Koşul ekle]
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("K1 · Kayıt tipi"), "{s}");
    typ(&mut t, "A");
    k(&mut t, KeyCode::Enter);
    k(&mut t, KeyCode::Enter); // ad @
    typ(&mut t, "203.0.113.10");
    k(&mut t, KeyCode::Enter);
    k(&mut t, KeyCode::Enter); // [+ Eylem ekle]
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("E1 · Eylem türü"), "{s}");
    k(&mut t, KeyCode::Enter); // AYARLA
    typ(&mut t, "TXT");
    k(&mut t, KeyCode::Enter);
    k(&mut t, KeyCode::Enter); // ad @
    typ(
        &mut t,
        "v=spf1 ip4:203.0.113.10 include:_spf.google.com -all",
    );
    k(&mut t, KeyCode::Enter);
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("Hangisi"), "{s}");
    k(&mut t, KeyCode::Enter);
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("✓ geçerli"), "{s}");
    ch(&mut t, 'p');
    name_ok(&mut t, Some("spf-guncelle"));
    assert_eq!(n + 2, 16, "16 tuş + 6 değer");
    assert_eq!(t.app.job.as_ref().unwrap().job.name, "spf-guncelle");
    let job = t.app.job.clone().unwrap().job;
    let file = load("ornek-capraz-kural.toml");
    assert_eq!(meaning(&job, 0), meaning(&file, 0));
    assert_eq!(changes(&job).len(), 1);
}

#[test]
fn accept_a3_for_each() {
    let mut t = test_tui();
    let mut n = 1;
    ch(&mut t, '1');
    for c in [KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::Enter] {
        key(&mut t, c);
        n += 1;
    }
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("K1 · Değer"), "{s}");
    typ(&mut t, "203.0.113.10");
    key(&mut t, KeyCode::Enter);
    n += 1;
    let s = text(&render(&mut t, 80, 24));
    assert!(
        s.contains("alpha.com.tr'yi bulursa") || s.contains("için:"),
        "canlı örnek:\n{s}"
    );
    typ(&mut t, "tasinacak-ip={match.content} zone={zone}");
    key(&mut t, KeyCode::Enter);
    n += 1;
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("[ tasinacak-ip="), "önek önerisi:\n{s}");
    key(&mut t, KeyCode::Enter);
    n += 1;
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("✓ geçerli"), "{s}");
    assert!(
        s.contains("örn. K1 www.alpha.com.tr'yi bulursa → TXT www.alpha.com.tr"),
        "{s}"
    );
    ch(&mut t, 'p');
    name_ok(&mut t, None);
    n += 2;
    assert_eq!(n, 10, "10 tuş + 2 değer");
    let job = t.app.job.clone().unwrap().job;
    let file = load("ornek-her-eslesme.toml");
    assert_eq!(meaning(&job, 0), meaning(&file, 0));
    let c = changes(&job);
    assert_eq!(c, changes(&file));
    assert_eq!(c.len(), 4);
    assert!(c.iter().all(|x| x.1 == ItemKind::Create));
    assert!(c.contains(&(
        "alpha.com.tr".into(),
        ItemKind::Create,
        "alpha.com.tr".into(),
        "tasinacak-ip=203.0.113.10 zone=alpha.com.tr".into()
    )));
    // Her kalemin notunda kural adı (motor v2 notu).
    let res = live::run(&job, None, &f_kural_cache(), None);
    assert!(res
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Create)
        .all(|i| i.note.contains("Kural 1 'Her eşleşme'")));
}

#[test]
fn accept_a5_mouse() {
    let mut t = test_tui();
    let mut clicks = 0;
    let b = render(&mut t, 80, 24);
    let s = text(&b);
    // Ana menünün 1. öğesi (metni G1'e ait: "Yeni …")
    let (x, y) = find(&b, "1  ")
        .or_else(|| find(&b, "Yeni"))
        .unwrap_or_else(|| panic!("{s}"));
    mouse(&mut t, MouseEventKind::Down(MouseButton::Left), x + 3, y);
    mouse(&mut t, MouseEventKind::Up(MouseButton::Left), x + 3, y);
    clicks += 1;
    if !is_editor(&t) {
        // Menü tek tıkta yalnız seçer: ikinci tık açar.
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), x + 3, y);
        mouse(&mut t, MouseEventKind::Up(MouseButton::Left), x + 3, y);
    }
    assert!(is_editor(&t));
    // çift tık
    assert!(click_label(&mut t, "A kaydı IP'sini değiştir"));
    assert!(click_label(&mut t, "A kaydı IP'sini değiştir"));
    clicks += 1;
    typ(&mut t, "203.0.113.10");
    assert!(click_label(&mut t, "[Tamam]"));
    assert!(click_label(&mut t, "[Tamam]"));
    typ(&mut t, "198.51.100.20");
    assert!(click_label(&mut t, "[Tamam]"));
    clicks += 3;
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("✓ geçerli"), "{s}");
    assert!(click_label(&mut t, "[ Önizle (P) ]"), "{s}");
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("İş · Ad"), "{s}");
    assert!(click_label(&mut t, "[Tamam]"), "{s}");
    clicks += 2;
    assert_eq!(clicks, 7);
    let job = t.app.job.clone().unwrap().job;
    assert_eq!(
        meaning(&job, 0),
        meaning(&load("ornek-a-kaydi-degistir.toml"), 0)
    );
}

// ---------------------------------------------------------------------------
// Ekran durumları, fare, doğrulama, canlı deneme

use super::state::{Focus, View};
use crate::tui::action::Action;
use crate::tui::draft::{
    check, ActDraft, ActField, ActKind, CheckCtx, ChipId, CondDraft, Fix, JobDraft, Level,
    RuleDraft, ZoneDraft,
};
use crate::tui::screen::Screen;

/// Yüklü işle açılmış E1 (alanlar push'tan önce ayarlanır).
fn tui_with(job: Job, setup: impl FnOnce(&mut Editor, &mut crate::tui::app::App)) -> Tui {
    let mut t = test_tui();
    t.app.job = Some(LoadedJob {
        job,
        path: None,
        dirty: false,
    });
    let mut ed = Editor::new(EditorStart::EditLoaded { focus: None });
    ed.on_show(&mut t.app);
    setup(&mut ed, &mut t.app);
    t.stack.push(Box::new(ed));
    t
}

fn app() -> crate::tui::app::App {
    let mut a = crate::tui::testkit::test_app();
    a.profile = Some("ornek".into());
    a
}

fn editor_for(job: Job) -> (Editor, crate::tui::app::App) {
    let mut a = app();
    a.job = Some(LoadedJob {
        job,
        path: None,
        dirty: false,
    });
    let mut ed = Editor::new(EditorStart::EditLoaded { focus: None });
    ed.on_show(&mut a);
    (ed, a)
}

#[test]
fn editor_snapshots_all_views_and_sizes() {
    type Setup = fn(&mut Editor, &mut crate::tui::app::App);
    let cases: Vec<(&str, &str, Setup, &[&str])> = vec![
        (
            "for_each",
            "ornek-her-eslesme.toml",
            |_, _| {},
            &["K1'in bulduğu HER kayıt için", "örn. K1"],
        ),
        (
            "iş",
            "ornek-capraz-kural.toml",
            |e, _| e.goto_tab(0),
            &["Ne yapar?", "Kurallar", "Kapsam"],
        ),
        (
            "tablo",
            "ornek-capraz-kural.toml",
            |e, _| e.view = View::Table,
            &["Karşılaştırma", "Hangisi"],
        ),
        (
            "canlı",
            "ornek-a-kaydi-degistir.toml",
            |e, _| {
                e.cache = Some(f_kural_cache());
                e.view = View::Live;
                e.focus = Focus::Body;
            },
            &["güncellenecek", "önbellek"],
        ),
        (
            "toml",
            "ornek-capraz-kural.toml",
            |e, _| e.view = View::Toml,
            &["[[rules]]", "[[rules.conditions]]"],
        ),
        (
            "eski",
            "dmarc-standart.toml",
            |_, _| {},
            &["[_dmarc]", "[MX]"],
        ),
    ];
    for (label, file, setup, needles) in cases {
        for (w, h) in [(80u16, 24u16), (100, 30), (120, 40)] {
            let mut t = tui_with(load(file), setup);
            let b = render(&mut t, w, h);
            let s = text(&b);
            assert!(s.contains("cfdns"), "{label} {w}x{h}:\n{s}");
            // Canlı sekmesi Wide'da ayrı panel: aranacak metin her boyutta görünür.
            for n in needles {
                assert!(s.contains(n), "{label} {w}x{h}: '{n}' yok:\n{s}");
            }
            if w == 120 {
                assert!(
                    s.contains("Seçili parça") || s.contains("Kurallar"),
                    "{label} wide:\n{s}"
                );
                assert!(s.contains("Canlı deneme"), "{label} wide:\n{s}");
            }
            if w == 80 {
                assert_invariants(&mut t);
            }
        }
    }
}

#[test]
fn new_job_and_error_state_80x24_and_120x40() {
    let mut t = test_tui();
    ch(&mut t, '1');
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("[> Ekle <]") || s.contains("Ekle"), "{s}");
    assert!(s.contains("‹Önizle (P)›"), "{s}");
    assert!(s.contains("Kural eklemek DNS'e dokunmaz"), "{s}");
    assert_invariants(&mut t);
    let s = text(&render(&mut t, 120, 40));
    assert!(s.contains("Başlangıç noktası seçin"), "{s}");
    // Çapraz kural; yürüyüşü Esc ile bitir: eksikler [? …] olarak kalır.
    key(&mut t, KeyCode::Down);
    key(&mut t, KeyCode::Down);
    key(&mut t, KeyCode::Enter);
    key(&mut t, KeyCode::Esc);
    assert!(is_editor(&t), "Esc yalnız pencereyi kapatır");
    let s = text(&render(&mut t, 80, 24));
    assert!(
        s.contains("[? IP]") && s.contains("[? yeni değer]") && s.contains("[? seçin]"),
        "{s}"
    );
    // 80x24'te @'daki TXT "fark etmez" uyarısıyla cümle panele sığmaz: yalnız odaktaki satırın
    // sorunları açılır; ilk sorun "Şimdi" satırında söylenir.
    assert!(
        s.contains("→ Şimdi: Kural 1, K1 \"değer\" eksik/hatalı"),
        "{s}"
    );
    assert!(
        s.contains("‹Önizle (P)›") && s.contains("‹Kaydet (S)›"),
        "{s}"
    );
    // K1 değeri + E1 yeni değeri + E1 "hangisi" seçilmemiş (@'da TXT: varsayılan "fark
    // etmez" bilerek seçilmedikçe hata).
    assert!(s.contains("Çapraz kural ✗3"), "şeritte hata sayısı:\n{s}");
    assert_invariants(&mut t);
    let s = text(&render(&mut t, 120, 40));
    assert!(s.contains("✗ K1 değeri boş"), "{s}");
    assert!(s.contains("✗ E1 yeni değeri boş"), "{s}");
    assert!(s.contains("✗ TXT'de \"hangisi\" seçilmeli"), "{s}");
    // Kilit yok: P basılınca neden söylenir, iş kaybolmaz.
    ch(&mut t, 'p');
    let st = t
        .app
        .status
        .as_ref()
        .map(|s| s.text.clone())
        .unwrap_or_default();
    assert!(st.contains("sorun var"), "{st}");
    let s = text(&render(&mut t, 120, 40));
    assert!(s.contains("Seçili parça"), "{s}");
    // Esc: kaydedilmemiş iş → W-KAYIT
    key(&mut t, KeyCode::Esc);
    assert_eq!(t.modal_id(), Some("unsaved"));
}

#[test]
fn popups_render_at_80x24_and_keep_single_focus() {
    let mut t = tui_with(load("ornek-capraz-kural.toml"), |_, _| {});
    // Değer parçasına git ve aç: Tab ile sırayla
    let b = render(&mut t, 80, 24);
    let (x, y) = find(&b, "[tam olarak 203.0.113.10]").unwrap_or_else(|| panic!("{}", text(&b)));
    mouse(&mut t, MouseEventKind::Down(MouseButton::Left), x + 2, y);
    mouse(&mut t, MouseEventKind::Up(MouseButton::Left), x + 2, y);
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("Kural 1 · K1 · Değer"), "{s}");
    assert!(
        s.contains("Nasıl karşılaştırılsın?") && s.contains("Büyük/küçük harf"),
        "{s}"
    );
    assert!(s.contains("Tamam yalnızca taslağı değiştirir"), "{s}");
    assert!(s.matches('┏').count() <= 1, "{s}");
    // Katman 2: dışarı tık yok sayılır
    mouse(&mut t, MouseEventKind::Down(MouseButton::Left), 0, 5);
    mouse(&mut t, MouseEventKind::Up(MouseButton::Left), 0, 5);
    assert!(text(&render(&mut t, 80, 24)).contains("K1 · Değer"));
    let s = text(&render(&mut t, 120, 40));
    assert!(s.contains("K1 · Değer"), "{s}");
    key(&mut t, KeyCode::Esc);
    // Katman 1: nicelik penceresi parçanın altında; dışarı tık kapatır, değer değişmez.
    let b = render(&mut t, 80, 24);
    let (x, y) = find(&b, "[en az biri]").unwrap_or_else(|| panic!("{}", text(&b)));
    mouse(&mut t, MouseEventKind::Down(MouseButton::Left), x + 2, y);
    mouse(&mut t, MouseEventKind::Up(MouseButton::Left), x + 2, y);
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains("Kaç kayıt uymalı?"), "{s}");
    key(&mut t, KeyCode::Down);
    mouse(&mut t, MouseEventKind::Down(MouseButton::Left), 1, 6);
    let s = text(&render(&mut t, 80, 24));
    assert!(!s.contains("Kaç kayıt uymalı?"), "{s}");
    assert!(s.contains("[en az biri]"), "değer değişmedi:\n{s}");
}

#[test]
fn every_chip_opens_its_popup() {
    let (mut ed, mut a) = editor_for(load("ornek-capraz-kural.toml"));
    let chips = ed.chips_of(0);
    assert!(chips.len() >= 12, "{chips:?}");
    for c in chips {
        ed.popup = None;
        let _ = ed.open_chip(0, c, &mut a);
        match c {
            ChipId::AddCond | ChipId::AddAct | ChipId::Enabled => {}
            _ => assert!(ed.popup.is_some(), "{c:?} pencere açmadı"),
        }
        ed.popup = None;
        ed.end_walk();
    }
    // Ek ayarlar (Tüm ayarlar penceresinden): TTL, öncelik, not, proxy, tekrar
    for f in [
        ActField::Ttl,
        ActField::Priority,
        ActField::Comment,
        ActField::Proxied,
        ActField::Repeat,
        ActField::Missing,
        ActField::Dup,
    ] {
        ed.popup = None;
        let _ = ed.open_chip(0, ChipId::Act(0, f), &mut a);
        assert!(ed.popup.is_some(), "{f:?}");
    }
}

#[test]
fn settings_popup_edits_hidden_field_and_reopens() {
    let (mut ed, mut a) = editor_for(load("ornek-capraz-kural.toml"));
    ed.open_settings(0, crate::tui::draft::RowRef::Act(0), 0);
    // TTL satırına in ve aç
    let Some(super::Popup::Settings(sp)) = &ed.popup else {
        panic!()
    };
    let ttl_row = sp.ordered().iter().position(|r| r.label == "TTL").unwrap();
    for _ in 0..ttl_row {
        ed.on_action(&Action::Down, &mut a);
    }
    ed.on_action(&Action::Activate, &mut a);
    assert!(matches!(&ed.popup, Some(super::Popup::Text(p)) if p.title.contains("TTL")));
    for c in "300".chars() {
        ed.on_action(
            &Action::Input(key_ev(
                KeyCode::Char(c),
                crossterm::event::KeyModifiers::NONE,
            )),
            &mut a,
        );
    }
    ed.on_action(&Action::Activate, &mut a);
    assert_eq!(ed.draft.rules[0].acts[0].ttl, "300");
    assert!(
        matches!(&ed.popup, Some(super::Popup::Settings(_))),
        "Tüm ayarlar yeniden açılır"
    );
    // Gizli alan (proxy, TXT'de) yine de ayarlanabilir → kart ✗ + öneri
    ed.popup = None;
    ed.edit(|d| d.rules[0].acts[0].proxied = Some(true));
    ed.refresh_issues(&a);
    let e = ed
        .issues
        .iter()
        .find(|i| i.chip == Some(ChipId::Act(0, ActField::Proxied)))
        .unwrap();
    assert!(e.msg.contains("Proxy yalnız A, AAAA ve CNAME"));
    assert_eq!(e.fixes, vec![Fix::RemoveProxied { act: 0 }]);
}

/// §3.8 tablosu: her satır için ileti ve öneri düğmesi.
#[test]
fn check_table() {
    let job_with = |r: RuleDraft| JobDraft {
        rules: vec![r],
        ..Default::default()
    };
    let msgs = |d: &JobDraft| check(d, &CheckCtx::default());
    let has = |d: &JobDraft, needle: &str| {
        let is = msgs(d);
        assert!(
            is.iter().any(|i| i.msg.contains(needle)),
            "'{needle}' yok: {is:#?}"
        );
        is.into_iter().find(|i| i.msg.contains(needle)).unwrap()
    };
    // Zorunlu parça boş
    has(
        &job_with(RuleDraft {
            conds: vec![CondDraft::default()],
            ..Default::default()
        }),
        "K1 değeri boş: yazın ya da \"değeri ne olursa\" seçin.",
    );
    // Regex derlenmiyor
    has(
        &job_with(RuleDraft {
            conds: vec![CondDraft {
                mode: crate::job::MatchMode::Regex,
                value: "(".into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        "Düzenli ifade hatalı",
    );
    // AYARLA adında desen → öneri
    let i = has(
        &job_with(RuleDraft {
            conds: vec![CondDraft {
                value: "1.2.3.4".into(),
                ..Default::default()
            }],
            acts: vec![ActDraft {
                name: "*".into(),
                content: "1.2.3.4".into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        "AYARLA'da ad tek bir kayıt olmalı",
    );
    assert_eq!(i.fixes, vec![Fix::ForEachSub { act: 0 }]);
    // DEĞİŞTİR'de seçim any
    has(
        &job_with(RuleDraft {
            acts: vec![ActDraft {
                kind: ActKind::Replace,
                content: "x".into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        "Hangi kayıtlar?",
    );
    // TXT AYARLA'da (@) "hangisi" SEÇİLMEMİŞ (varsayılan "fark etmez") → HATA + önek önerisi
    // (iş dosyasında yazılmamış `select` gibi: doğrulama TXT'leri sessizce ezilirdi).
    let i = has(
        &job_with(RuleDraft {
            acts: vec![ActDraft {
                rtype: "TXT".into(),
                content: "v=spf1 -all".into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        "TXT'de \"hangisi\" seçilmeli",
    );
    assert_eq!(i.level, Level::Error);
    assert_eq!(
        i.fixes,
        vec![Fix::SelectPrefix {
            act: 0,
            prefix: "v=spf1".into()
        }]
    );
    // Bilerek seçilmiş "fark etmez" → UYARI (hata değil) + önek önerisi
    let i = has(
        &job_with(RuleDraft {
            acts: vec![ActDraft {
                rtype: "TXT".into(),
                content: "v=spf1 -all".into(),
                sel_set: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
        "\"Fark etmez\": bu addaki TÜM TXT'ler",
    );
    assert_eq!(i.level, Level::Warn);
    assert_eq!(
        i.fixes,
        vec![Fix::SelectPrefix {
            act: 0,
            prefix: "v=spf1".into()
        }]
    );
    // @'da TXT collapse + any hâlâ HATA (SPF/doğrulama TXT'leri silinirdi)
    let i = has(
        &job_with(RuleDraft {
            acts: vec![ActDraft {
                rtype: "TXT".into(),
                content: "v=spf1 -all".into(),
                on_dup: crate::job::OnDuplicates::Collapse,
                ..Default::default()
            }],
            ..Default::default()
        }),
        "diğerlerini SİL",
    );
    assert_eq!(i.level, Level::Error);
    // collapse + any
    has(
        &job_with(RuleDraft {
            acts: vec![ActDraft {
                content: "1.2.3.4".into(),
                on_dup: crate::job::OnDuplicates::Collapse,
                ..Default::default()
            }],
            ..Default::default()
        }),
        "diğerlerini SİL",
    );
    // Proxy
    has(
        &job_with(RuleDraft {
            acts: vec![ActDraft {
                rtype: "MX".into(),
                content: "mx.".into(),
                proxied: Some(true),
                ..Default::default()
            }],
            ..Default::default()
        }),
        "Proxy yalnız A, AAAA ve CNAME",
    );
    // TTL aralık dışı
    has(
        &job_with(RuleDraft {
            acts: vec![ActDraft {
                content: "1.2.3.4".into(),
                ttl: "5".into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        "TTL 1 (otomatik) ya da 30–86400",
    );
    // {match.*} for_each yok → K1 için aç
    let i = has(
        &job_with(RuleDraft {
            conds: vec![CondDraft {
                value: "1.2.3.4".into(),
                ..Default::default()
            }],
            acts: vec![ActDraft {
                rtype: "TXT".into(),
                name: "{match.sub}".into(),
                content: "x=1".into(),
                sel_mode: crate::job::MatchMode::Prefix,
                sel_value: "x=".into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        "yalnızca \"her kayıt için\" açıkken çalışır",
    );
    assert_eq!(
        i.fixes,
        vec![Fix::ForEach {
            act: 0,
            cond: Some(0)
        }]
    );
    // for_each geçersiz
    let i = has(
        &job_with(RuleDraft {
            conds: vec![
                CondDraft {
                    value: "1".into(),
                    ..Default::default()
                },
                CondDraft {
                    value: "2".into(),
                    ..Default::default()
                },
            ],
            acts: vec![ActDraft {
                content: "1.2.3.4".into(),
                for_each: Some(3),
                ..Default::default()
            }],
            ..Default::default()
        }),
        "\"K3'ün her kaydı\" seçili ama bu kuralda 2 koşul var.",
    );
    assert_eq!(
        i.fixes,
        vec![
            Fix::ForEach { act: 0, cond: None },
            Fix::ForEach {
                act: 0,
                cond: Some(1)
            }
        ]
    );
    // {old} DEĞİŞTİR dışında
    has(
        &job_with(RuleDraft {
            acts: vec![ActDraft {
                content: "{old}".into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        "{old} yalnızca DEĞİŞTİR'de",
    );
    // {n} grup yetersiz
    has(
        &job_with(RuleDraft {
            acts: vec![ActDraft {
                kind: ActKind::Replace,
                content: "{2}".into(),
                sel_mode: crate::job::MatchMode::Regex,
                sel_value: "^(a)$".into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        "{2} için seçim düzenli ifade olmalı",
    );
    // Kapsam: geçersiz glob, listede yok (⚠)
    has(
        &job_with(RuleDraft {
            zones: Some(ZoneDraft {
                include: vec!["[a".into()],
                ..Default::default()
            }),
            ..Default::default()
        }),
        "Geçersiz desen",
    );
    let d = job_with(RuleDraft {
        zones: Some(ZoneDraft {
            include: vec!["ornek.cm".into()],
            ..Default::default()
        }),
        ..Default::default()
    });
    let is = check(
        &d,
        &CheckCtx {
            zones: Some(vec![("ornek.com".into(), "active".into())]),
        },
    );
    assert!(
        is.iter().any(|i| i.level == Level::Warn
            && i.msg.contains("\"ornek.cm\" alan adlarınız arasında yok")),
        "{is:#?}"
    );
    // Koşulsuz (⚠), boş kural (⚠), kapalı kural (bilgi)
    has(
        &job_with(RuleDraft {
            acts: vec![ActDraft {
                content: "1.2.3.4".into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        "Kural koşulsuz",
    );
    has(&job_with(RuleDraft::default()), "Kural boş");
    has(
        &job_with(RuleDraft {
            enabled: false,
            ..Default::default()
        }),
        "○ kapalı",
    );
    // İki eylem aynı kayda; sonraki kural öncekinin değiştirdiğine bakıyor (⚠)
    let a = ActDraft {
        content: "1.2.3.4".into(),
        ..Default::default()
    };
    let d = JobDraft {
        rules: vec![
            RuleDraft {
                acts: vec![a.clone()],
                ..Default::default()
            },
            RuleDraft {
                conds: vec![CondDraft {
                    value: "1.2.3.4".into(),
                    ..Default::default()
                }],
                acts: vec![a],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let is = msgs(&d);
    let w = is
        .iter()
        .find(|i| i.msg.contains("aynı A kayıtlarına dokunabilir"))
        .unwrap();
    assert_eq!(w.fixes, vec![Fix::GotoRule(0)]);
    assert!(is.iter().any(|i| i
        .msg
        .contains("Kural 2, Kural 1'in değiştirdiği A kayıtlarına bakıyor")));
    // Motor iletisi: TUI'nin bilmediği satırda da görünür (bilinmeyen yer tutucu → TUI ✗).
    has(
        &job_with(RuleDraft {
            acts: vec![ActDraft {
                content: "{match.foo}".into(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        "Bilinmeyen yer tutucu",
    );
}

#[test]
fn fix_button_enables_for_each_and_row_moves_renumber() {
    let (mut ed, mut a) = editor_for(load("ornek-her-eslesme.toml"));
    // Elle kurma: for_each'i kaldır → ✗ + [ K1 için aç ] → öneri düğmesi for_each = 1 yapar.
    ed.edit(|d| d.rules[0].acts[0].for_each = None);
    ed.refresh_issues(&a);
    let s = ed.sentence_for(0, None, None, "");
    assert_eq!(
        s.fixes,
        vec![Fix::ForEach {
            act: 0,
            cond: Some(0)
        }]
    );
    ed.on_action(
        &Action::Press(crate::tui::text::rule_text::FIX_IDS[0]),
        &mut a,
    );
    assert_eq!(ed.draft.rules[0].acts[0].for_each, Some(1));
    // Yeni koşul ekle, sonra K2'yi yukarı taşı: for_each referansı güncellenir ve söylenir.
    ed.edit(|d| {
        d.rules[0].conds.push(CondDraft {
            rtype: "MX".into(),
            value: "x".into(),
            ..Default::default()
        })
    });
    ed.move_row(0, crate::tui::draft::RowRef::Cond(1), true, &mut a);
    assert_eq!(ed.draft.rules[0].acts[0].for_each, Some(2));
    let st = a.status.as_ref().unwrap().text.clone();
    assert!(
        st.contains("K2 artık K1") && st.contains("\"her kayıt\" ayarı da güncellendi"),
        "{st}"
    );
    // Silinen koşul: referans kalır, ✗ + iki öneri
    ed.edit(|d| d.rules[0].remove_cond(1));
    ed.refresh_issues(&a);
    let e = ed
        .issues
        .iter()
        .find(|i| i.chip == Some(ChipId::Act(0, ActField::Repeat)))
        .unwrap();
    assert_eq!(e.fixes.len(), 2);
}

#[test]
fn rules_add_copy_move_toggle_delete_and_undo() {
    let (mut ed, mut a) = editor_for(load("ornek-capraz-kural.toml"));
    assert_eq!(ed.draft.rules.len(), 2);
    ed.goto_tab(1);
    ed.on_action(&Action::Press(super::E_COPY), &mut a);
    assert_eq!(ed.draft.rules.len(), 3);
    assert_eq!(ed.tab, 2);
    ed.on_action(&Action::Press(super::E_DOWN), &mut a);
    assert_eq!(ed.tab, 3);
    ed.on_action(&Action::Press(super::E_TOGGLE), &mut a);
    assert!(!ed.draft.rules[2].enabled);
    let before = ed.draft.clone();
    ed.on_action(&Action::Press(super::E_DEL), &mut a);
    assert_eq!(ed.draft.rules.len(), 2);
    ed.undo(&mut a);
    assert_eq!(ed.draft, before, "silinen kural geri gelir");
    ed.redo(&mut a);
    assert_eq!(ed.draft.rules.len(), 2);
    // Başlangıç… penceresi: "Seçili kuralı çoğalt" dahil 10 seçenek
    ed.goto_tab(1);
    ed.on_action(&Action::Press(super::B_START), &mut a);
    let Some(super::Popup::Choice(c)) = &ed.popup else {
        panic!()
    };
    assert_eq!(c.items.len(), 10);
    assert_eq!(c.items[9].title, "Seçili kuralı çoğalt");
    // + Kural (N): başlangıç listesi açılır, "Boş kural" önceden seçili; Enter ekler
    ed.popup = None;
    ed.on_action(&Action::Press(super::B_ADD), &mut a);
    let Some(super::Popup::Choice(c)) = &ed.popup else {
        panic!("N başlangıç listesini açar")
    };
    assert_eq!(c.selected(), 0);
    assert_eq!(c.items[0].title, "Boş kural");
    ed.on_action(&Action::Activate, &mut a);
    assert_eq!(ed.draft.rules.len(), 3);
    assert_eq!(ed.tab, 2);
    assert!(ed.draft.rules[1].conds.is_empty() && ed.draft.rules[1].acts.is_empty());
    // Boş kural seçiliyken B + şablon: yeni kural eklenmez, boş kural doldurulur
    ed.on_action(&Action::Press(super::B_START), &mut a);
    ed.on_action(&Action::Down, &mut a);
    ed.on_action(&Action::Activate, &mut a);
    ed.popup = None;
    ed.end_walk();
    assert_eq!(ed.draft.rules.len(), 3, "boş kural yerinde dolduruldu");
    assert!(!ed.draft.rules[1].conds.is_empty());
    ed.undo(&mut a);
    // Bağlaç ve nicelik (VEYA, hiçbiri) pencerelerden
    ed.goto_tab(1);
    ed.edit(|d| {
        d.rules[0].conds.push(CondDraft {
            value: "x".into(),
            ..Default::default()
        })
    });
    let _ = ed.open_chip(0, ChipId::Join(1), &mut a);
    ed.on_action(&Action::Down, &mut a);
    ed.on_action(&Action::Activate, &mut a);
    assert_eq!(ed.draft.rules[0].join, crate::job::CondJoin::Any);
    let _ = ed.open_chip(
        0,
        ChipId::Cond(0, crate::tui::draft::CondField::Quant),
        &mut a,
    );
    ed.on_action(&Action::End, &mut a);
    ed.on_action(&Action::Activate, &mut a);
    assert_eq!(
        ed.draft.rules[0].conds[0].quant,
        crate::job::Quantifier::None
    );
}

#[test]
fn legacy_open_save_same_plan() {
    let dir = tempfile::tempdir().unwrap();
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("jobs/dmarc-standart.toml");
    let p = dir.path().join("dmarc-standart.toml");
    std::fs::copy(&src, &p).unwrap();
    let job = Job::load(&p).unwrap();
    let mut t = test_tui();
    t.app.job = Some(LoadedJob {
        job: job.clone(),
        path: Some(p.clone()),
        dirty: false,
    });
    crate::tui::testkit::push(
        &mut t,
        crate::tui::action::Target::Editor(EditorStart::EditLoaded { focus: None }),
    );
    let st = t
        .app
        .status
        .as_ref()
        .map(|s| s.text.clone())
        .unwrap_or_default();
    assert!(st.contains("eski biçimde; Kural 1 olarak açıldı"), "{st}");
    // Kendi dosyasına kaydet (değişiklik yok): S
    ch(&mut t, 's');
    let s = std::fs::read_to_string(&p).unwrap();
    assert!(
        s.contains("[[rules]]") && !s.contains("\n[[conditions]]"),
        "{s}"
    );
    let saved = Job::load(&p).unwrap();
    assert_eq!(changes(&saved), changes(&job));
    assert_eq!(meaning(&saved, 0), meaning(&job, 0));
}

#[test]
fn draft_roundtrip_examples_same_plan() {
    for f in [
        "dmarc-standart.toml",
        "ornek-a-kaydi-degistir.toml",
        "ornek-capraz-kural.toml",
        "ornek-her-eslesme.toml",
    ] {
        let j = load(f);
        let d = JobDraft::from_job(&j);
        let back = d.to_job(&j.account).unwrap();
        let again: Job = toml::from_str(&back.to_toml().unwrap()).unwrap();
        assert_eq!(changes(&again), changes(&j), "{f}");
    }
}

#[test]
fn live_rule_view_disabled_report_and_out_of_scope() {
    let job = load("ornek-capraz-kural.toml");
    let c = f_kural_cache();
    let r = live::run(&job, Some(0), &c, None);
    assert_eq!(r.matched, 1);
    assert_eq!(r.update, 1);
    // Kapalı kural: geçici olarak açılır
    let mut j2 = job.clone();
    j2.rules[0].enabled = false;
    let r = live::run(&j2, Some(0), &c, None);
    assert!(r.temp_enabled);
    assert_eq!(r.update, 1);
    // Rapor kuralı (eylemsiz) + kapsam dışı
    let mut j3 = job.clone();
    j3.rules[0].actions.clear();
    j3.zones.include = vec!["*".into()];
    j3.rules[0].zones = Some(crate::job::ZoneSelector {
        include: vec!["ornek.com.tr".into()],
        ..Default::default()
    });
    let r = live::run(&j3, Some(0), &c, None);
    assert!(r
        .rows
        .iter()
        .any(|x| x.zone == "alpha.com.tr" && x.outcome == live::Outcome::OutOfScope));
    assert!(r
        .rows
        .iter()
        .any(|x| x.zone == "ornek.com.tr" && x.outcome == live::Outcome::Yes));
}

#[test]
fn cache_is_memory_only_and_debug_hides_records() {
    let c = f_kural_cache();
    let d = format!("{c:?}");
    assert!(!d.contains("203.0.113.10") && !d.contains("v=spf1"), "{d}");
    // Okuma sonucu önbelleğe: alan adları app.zone_cache'ten, hatalı alan adı Err.
    let (mut ed, mut a) = editor_for(load("ornek-a-kaydi-degistir.toml"));
    a.zone_cache = Some(crate::tui::app::ZoneCache {
        profile: "ornek".into(),
        account_id: None,
        zones: f_kural().into_iter().map(|(z, _)| z).collect(),
        at: Instant::now(),
    });
    let found = f_kural()
        .into_iter()
        .filter(|(z, _)| z.name != "delta.org")
        .flat_map(|(z, r)| r.into_iter().map(move |x| (z.name.clone(), x)))
        .collect();
    let r = crate::query::RecordSearchResult {
        found,
        errors: vec!["delta.org: 403".into()],
        zones_scanned: 5,
    };
    ed.fill_cache(&mut a, &r, false);
    let c = ed.cache.as_ref().unwrap();
    assert_eq!(c.zones.len(), 5);
    assert!(!c.complete);
    assert!(c
        .zones
        .iter()
        .any(|(z, r)| z.name == "delta.org" && r.is_err()));
    let st = a.status.as_ref().unwrap().text.clone();
    assert!(st.contains("diske yazılmadı"), "{st}");
    // Canlı sonuç = aynı kayıtlarla plan
    ed.refresh_live(&a);
    assert!(ed.live_res.is_some());
}

/// Wiremock: kayıt okuma yalnızca GET'tir (W-ONBELLEK'in yaptığı sorgu).
#[tokio::test]
async fn cache_read_only_requests() {
    use wiremock::matchers::{method, path_regex};
    use wiremock::{Mock, MockServer, ResponseTemplate};
    let srv = MockServer::start().await;
    let ok = |v: serde_json::Value| {
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "success": true, "errors": [], "messages": [], "result": v,
            "result_info": {"page": 1, "per_page": 50, "total_pages": 1, "count": 0, "total_count": 0}
        }))
    };
    let zones: Vec<serde_json::Value> = f_kural()
        .iter()
        .map(|(z, _)| serde_json::json!({"id": z.id, "name": z.name, "status": z.status}))
        .collect();
    Mock::given(method("GET"))
        .and(path_regex("^/zones$"))
        .respond_with(ok(serde_json::Value::Array(zones)))
        .mount(&srv)
        .await;
    for (z, recs) in f_kural() {
        Mock::given(method("GET"))
            .and(path_regex(format!("^/zones/{}/dns_records$", z.id)))
            .respond_with(ok(serde_json::to_value(&recs).unwrap()))
            .mount(&srv)
            .await;
    }
    for m in ["POST", "PUT", "PATCH", "DELETE"] {
        Mock::given(method(m))
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(&srv)
            .await;
    }
    let client = crate::cf::CfClient::with_base_url(
        crate::config::Auth::Token("smoke-token-123".into()),
        &srv.uri(),
    )
    .unwrap();
    let q = crate::query::RecordSearch {
        record_type: String::new(),
        name: None,
        zones: None,
        content_contains: None,
        account_id: None,
    };
    let r = crate::query::search_records(&client, &q, 4, |_, _| {})
        .await
        .unwrap();
    assert_eq!(r.found.len(), 11);
    // Canlı deneme = build_plan (aynı kayıtlarla), dört örnek iş için.
    for f in [
        "dmarc-standart.toml",
        "ornek-a-kaydi-degistir.toml",
        "ornek-capraz-kural.toml",
        "ornek-her-eslesme.toml",
    ] {
        let job = load(f);
        let plan = crate::engine::build_plan(&client, &job, "ornek", 4, None)
            .await
            .unwrap();
        let live = live::run(&job, None, &f_kural_cache(), None);
        let key = |items: &[crate::engine::PlanItem]| {
            let mut v: Vec<String> = items
                .iter()
                .map(|i| {
                    format!(
                        "{}|{:?}|{:?}|{:?}|{:?}|{}",
                        i.zone_name,
                        i.kind,
                        i.rule_index,
                        i.action_index,
                        i.after.as_ref().map(|a| (&a.name, &a.content)),
                        i.note
                    )
                })
                .collect();
            v.sort();
            v
        };
        assert_eq!(
            key(&plan.items),
            key(&live.items),
            "{f}: canlı deneme = build_plan"
        );
    }
}

/// Çekirdek tuşları (v2 keymap): Alt+↑↓ kuralı taşır, Ctrl+Z/Y taslakta geri/ileri, F5
/// Cümle ⇄ Canlı. Shell üzerinden gerçek tuş olaylarıyla da ulaşır.
#[test]
fn core_keys_move_undo_redo_f5() {
    use crossterm::event::KeyModifiers;
    let job = load("ornek-capraz-kural.toml");
    let (n0, n1) = (job.rules[0].name.clone(), job.rules[1].name.clone());
    let (mut ed, mut a) = editor_for(job.clone());
    ed.goto_tab(1);
    // Alt+↓ (odak kural şeridinde): kural 1 aşağı taşınır
    let act = crate::tui::action::keymap(
        &crate::tui::testkit::key_ev(KeyCode::Down, KeyModifiers::ALT),
        false,
    )
    .unwrap();
    ed.focus = super::Focus::Strip;
    ed.on_action(&act, &mut a);
    assert_eq!(ed.draft.rules[0].name, n1);
    assert_eq!(ed.draft.rules[1].name, n0);
    ed.on_action(&Action::Undo, &mut a);
    assert_eq!(ed.draft.rules[0].name, n0, "Ctrl+Z taşımayı geri alır");
    ed.on_action(&Action::Redo, &mut a);
    assert_eq!(ed.draft.rules[0].name, n1, "Ctrl+Y yeniden uygular");
    // F5: Cümle ⇄ Canlı (dar/orta düzen)
    ed.view = super::View::Sentence;
    ed.on_action(&Action::FKey(5), &mut a);
    assert_eq!(ed.view, super::View::Live);
    ed.on_action(&Action::FKey(5), &mut a);
    assert_eq!(ed.view, super::View::Sentence);
    // Shell yolu: gerçek Ctrl+Z tuşu E1'e Undo olarak ulaşır
    let mut t = tui_with(job, |ed, _| ed.goto_tab(1));
    ctrl(&mut t, 'z');
    let st = t
        .app
        .status
        .as_ref()
        .map(|s| s.text.clone())
        .unwrap_or_default();
    assert!(st.contains("Taslakta geri alınacak adım yok"), "{st}");
}

/// P1 `[ İşi düzenle ]` → E1: seçili satırın kuralı ve eylemi odakta açılır.
#[test]
fn preview_focus_opens_rule_and_action() {
    use crate::tui::action::EditorFocus;
    let mut a = app();
    a.job = Some(LoadedJob {
        job: load("ornek-capraz-kural.toml"),
        path: None,
        dirty: false,
    });
    let mut ed = Editor::new(EditorStart::EditLoaded {
        focus: Some(EditorFocus {
            rule: 1,
            action: Some(0),
        }),
    });
    ed.on_show(&mut a);
    assert_eq!(ed.tab, 2, "Kural 2 seçili");
    assert!(matches!(
        ed.focus,
        super::Focus::Chip(ChipId::Act(0, crate::tui::draft::ActField::Kind))
    ));
    // Yığındaki E1'e dönüş: `app.editor_focus` bir kez alınır
    ed.goto_tab(1);
    a.editor_focus = Some(EditorFocus {
        rule: 1,
        action: None,
    });
    ed.on_show(&mut a);
    assert_eq!(ed.tab, 2);
    assert!(a.editor_focus.is_none());
}

/// Okunmuş kayıtlar E1'den çıkıp yeniden girince (aynı hesap) yeniden kullanılır; başka
/// hesapta kullanılmaz.
#[test]
fn record_cache_survives_leaving_editor() {
    let mut a = app();
    a.record_cache = Some(f_kural_cache());
    a.job = Some(LoadedJob {
        job: load("ornek-a-kaydi-degistir.toml"),
        path: None,
        dirty: false,
    });
    let mut ed = Editor::new(EditorStart::EditLoaded { focus: None });
    ed.on_show(&mut a);
    assert!(ed.cache.is_some());
    a.profile = Some("baska".into());
    let mut ed = Editor::new(EditorStart::EditLoaded { focus: None });
    ed.on_show(&mut a);
    assert!(ed.cache.is_none(), "başka hesabın kayıtları kullanılmaz");
}

/// Canlı deneme `[Alan adı seç…]`: desenle alt küme; boş = hepsi; uymayan desen seçimi değiştirmez.
#[test]
fn live_zone_subset_picker() {
    let (mut ed, mut a) = editor_for(load("ornek-a-kaydi-degistir.toml"));
    ed.cache = Some(f_kural_cache());
    ed.goto_tab(1);
    ed.view = super::View::Live;
    let all = {
        ed.refresh_live(&a);
        ed.live_res.as_ref().unwrap().rows.len()
    };
    ed.on_action(&Action::Press(super::E_ZONES), &mut a);
    assert!(matches!(ed.popup, Some(super::Popup::Text(_))));
    typ_ed(&mut ed, &mut a, "*.org, beta.com");
    ed.on_action(&Action::Activate, &mut a);
    assert!(ed.popup.is_none());
    let only = ed.live_only.clone().expect("alt küme");
    assert_eq!(
        only.into_iter().collect::<Vec<_>>(),
        vec!["beta.com".to_string(), "delta.org".to_string()]
    );
    ed.refresh_live(&a);
    let rows = ed.live_res.as_ref().unwrap().rows.len();
    assert!(rows < all, "{rows} < {all}");
    // Uymayan desen: seçim değişmez
    ed.on_action(&Action::Press(super::E_ZONES), &mut a);
    typ_ed(&mut ed, &mut a, "yok.example");
    ed.on_action(&Action::Activate, &mut a);
    assert_eq!(ed.live_only.as_ref().map(|s| s.len()), Some(2));
    // Boş: hepsi
    ed.on_action(&Action::Press(super::E_ZONES), &mut a);
    ed.on_action(
        &Action::Input(crate::tui::testkit::key_ev(
            KeyCode::Char('u'),
            crossterm::event::KeyModifiers::CONTROL,
        )),
        &mut a,
    );
    ed.on_action(&Action::Activate, &mut a);
    assert!(ed.live_only.is_none());
}

fn typ_ed(ed: &mut Editor, a: &mut crate::tui::app::App, s: &str) {
    for c in s.chars() {
        ed.on_action(
            &Action::Input(crate::tui::testkit::key_ev(
                KeyCode::Char(c),
                crossterm::event::KeyModifiers::NONE,
            )),
            a,
        );
    }
}

/// Kabuk penceresi (W-DOSYA) açıkken E1 paneli odak kenarıyla (`┏`) çizilmez.
#[test]
fn shell_modal_unfocuses_editor_panel() {
    let mut t = tui_with(load("ornek-capraz-kural.toml"), |ed, _| ed.goto_tab(1));
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains('┏'), "odak panelde:\n{s}");
    ctrl(&mut t, 's');
    assert!(t.modal.is_some(), "W-DOSYA açıldı");
    let s = text(&render(&mut t, 80, 24));
    assert!(!s.contains('┏'), "pencere açıkken panel odaksız:\n{s}");
}

/// Wide (120x40): alttaki Canlı deneme panelinde `[Kayıtları oku… (Y)]` gerçek düğmedir; `Y`
/// kısayolu ve Tab sırası ona ulaşır (gizli kısayol yok).
#[test]
fn wide_live_panel_buttons_reachable() {
    let mut t = tui_with(load("ornek-capraz-kural.toml"), |ed, _| ed.goto_tab(1));
    let s = text(&render(&mut t, 120, 40));
    assert!(s.contains("[Kayıtları oku… (Y)]"), "{s}");
    assert_eq!(s.matches('┏').count(), 1, "tek odak paneli:\n{s}");
    ch(&mut t, 'y');
    let s = text(&render(&mut t, 120, 40));
    assert!(
        s.contains("Kayıtları okuyalım mı?"),
        "Y W-ONBELLEK'i açar:\n{s}"
    );
}

/// Canlı "Not" sütunu Türkçedir ve kaynağı söyler; "her kayıt için" eyleminde bulunan ad yazar.
#[test]
fn live_note_names_rule_and_each_record() {
    let (mut ed, a) = editor_for(load("ornek-her-eslesme.toml"));
    ed.cache = Some(f_kural_cache());
    ed.goto_tab(1);
    ed.refresh_live(&a);
    let res = ed.live_res.clone().expect("canlı sonuç");
    let notes: Vec<String> = res
        .rows
        .iter()
        .filter_map(|r| r.item.as_ref())
        .map(|it| ed.live_note(it))
        .collect();
    assert!(
        notes.iter().any(|n| n.contains("· E1 · her kayıt: www")),
        "{notes:?}"
    );
    assert!(
        notes.iter().all(|n| !n.contains("guncellenecek")),
        "{notes:?}"
    );
}

// ---------------------------------------------------------------------------
// Final düzeltme turu: regresyon testleri

fn rules_toml(rules: &str) -> Job {
    let j: Job = toml::from_str(&format!("name = \"t\"\naccount = \"ornek\"\n{rules}")).unwrap();
    j.validate().unwrap();
    j
}

/// Canlı deneme, adlı ve VE/olumsuz koşullu kuralda önizlemeyle aynı eşleşmeyi verir
/// (alt koşulun ": EVET" metni kuralı EVET saydırmaz).
#[test]
fn live_named_and_rules_match_preview() {
    let cases = [
        // VE: iki A değeri aynı alan adında (yalnız beta.com)
        r#"[[rules]]
name = "Iki kosul"
[[rules.conditions]]
type = "A"
name = "*"
content = { mode = "exact", value = "203.0.113.10" }
[[rules.conditions]]
type = "A"
name = "*"
content = { mode = "exact", value = "198.51.100.20" }
"#,
        // VE + hiçbiri (olumsuz): MX posta... ve DMARC yok (yalnız alpha)
        r#"[[rules]]
name = "DMARC"
[[rules.conditions]]
type = "MX"
name = "@"
content = { mode = "exact", value = "mail.example.net" }
[[rules.conditions]]
type = "TXT"
name = "_dmarc"
quantifier = "none"
content = { mode = "prefix", value = "v=DMARC1" }
"#,
        // VEYA
        r#"[[rules]]
name = "Veya"
match = "any"
[[rules.conditions]]
type = "A"
name = "@"
content = { mode = "exact", value = "192.0.2.50" }
[[rules.conditions]]
type = "MX"
name = "@"
"#,
    ];
    let c = f_kural_cache();
    for (src, want) in cases.iter().zip([1usize, 1, 2]) {
        let job = rules_toml(src);
        let res = live::run(&job, Some(0), &c, None);
        let mut plan_yes = 0;
        for (z, recs) in &c.zones {
            if !job.in_scope(&z.name, &z.status) {
                continue;
            }
            let (rep, _) = crate::engine::plan_zone(&job, z, recs.as_ref().unwrap());
            if rep.matched {
                plan_yes += 1;
            }
        }
        assert_eq!(res.matched, plan_yes, "{src}");
        assert_eq!(res.matched, want, "{src}");
        // "neden?" Türkçe: İngilizce motor terimi yok
        for r in &res.rows {
            assert!(
                !r.why.contains(" any ") && !r.why.contains("exact") && !r.why.contains("kayit"),
                "{}",
                r.why
            );
        }
    }
}

/// Kuralsız işte canlı deneme "eşleşti" demez.
#[test]
fn live_without_rules_is_empty() {
    let mut job = load("ornek-capraz-kural.toml");
    job.rules.clear();
    let r = live::run(&job, None, &f_kural_cache(), None);
    assert_eq!(r.matched, 0);
    assert!(r.rows.is_empty());
}

/// Kapsam penceresi: listede Space işaretler, Enter Tamam; aramak seçimi değiştirmez;
/// "Yalnız şunlar" boşken Tamam kapanmaz.
#[test]
fn scope_popup_space_marks_enter_ok_and_empty_selection_blocks() {
    use super::popups::scope::{SFocus, ScopePop};
    use super::popups::PopResult;
    let zones = vec![
        ("alpha.com.tr".to_string(), "active".to_string()),
        ("beta.com".to_string(), "active".to_string()),
    ];
    let mut p = ScopePop::new(Some(0), None, Some(zones.clone()));
    assert!(p.use_default);
    p.focus = SFocus::Search;
    for c in "alpha".chars() {
        p.handle(&Action::Input(crate::tui::testkit::key_ev(
            KeyCode::Char(c),
            crossterm::event::KeyModifiers::NONE,
        )));
    }
    assert!(p.use_default, "aramak seçimi değiştirmez");
    p.focus = SFocus::List;
    assert_eq!(p.handle(&Action::Toggle), PopResult::Stay);
    assert!(p.checked.contains("alpha.com.tr"));
    assert_eq!(
        p.handle(&Action::Activate),
        PopResult::Done,
        "Enter = Tamam"
    );
    assert!(p.checked.contains("alpha.com.tr"), "Enter seçimi kaldırmaz");
    assert!(p.hint().contains("Space işaretle"));
    // Boş "Yalnız şunlar"
    let mut p = ScopePop::new(Some(0), None, Some(zones));
    p.use_default = false;
    p.focus = SFocus::Ok;
    assert!(p.empty_selection());
    assert_eq!(p.handle(&Action::Activate), PopResult::Stay);
}

/// Yeni eylemin ilk penceresinde Vazgeç: yarım eylem taslakta kalmaz.
#[test]
fn cancel_first_walk_popup_removes_new_row() {
    let (mut ed, mut a) = editor_for(load("ornek-capraz-kural.toml"));
    ed.goto_tab(2);
    let n = ed.draft.rules[1].acts.len();
    let depth = ed.undo.depth();
    ed.on_action(&Action::Press(super::E_ACT), &mut a);
    assert!(ed.popup.is_some());
    assert_eq!(ed.draft.rules[1].acts.len(), n + 1);
    ed.on_action(&Action::Back, &mut a);
    assert!(ed.popup.is_none());
    assert_eq!(ed.draft.rules[1].acts.len(), n, "eklenen eylem geri alındı");
    assert_eq!(ed.undo.depth(), depth);
    // Koşul da aynı
    ed.on_action(&Action::Press(super::E_COND), &mut a);
    ed.on_action(&Action::Back, &mut a);
    assert_eq!(ed.undo.depth(), depth);
}

/// E1'i doğrudan çizer (kabuksuz).
fn render_ed(ed: &mut Editor, a: &crate::tui::app::App, w: u16, h: u16) -> ratatui::buffer::Buffer {
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
    let mut hits = crate::tui::hit::HitMap::default();
    term.draw(|f| {
        let area = f.area();
        ed.render_all(f, area, a, &mut hits);
    })
    .unwrap();
    term.backend().buffer().clone()
}

/// Parçaya bağlı pencere açıkken terminal küçülür: panik yok, pencere alana sığar.
#[test]
fn anchored_popup_survives_terminal_shrink() {
    let mut job = load("ornek-a-kaydi-degistir.toml");
    let c = job.rules[0].conditions[0].clone();
    for _ in 0..15 {
        job.rules[0].conditions.push(c.clone());
    }
    let (mut ed, mut a) = editor_for(job);
    ed.goto_tab(1);
    ed.focus = Focus::Chip(ChipId::Cond(15, crate::tui::draft::CondField::Quant));
    render_ed(&mut ed, &a, 80, 60);
    ed.on_action(&Action::Activate, &mut a);
    assert!(ed.popup.is_some());
    render_ed(&mut ed, &a, 80, 60);
    let s = text(&render_ed(&mut ed, &a, 80, 24));
    assert!(s.contains("Kaç kayıt uymalı"), "{s}");
}

/// "Şimdi değil" + kural silme sonrası Tamam: eski "Tüm ayarlar" açılmaz, panik yok.
#[test]
fn stale_reopen_settings_cleared() {
    let (mut ed, mut a) = editor_for(load("ornek-capraz-kural.toml"));
    ed.open_settings(1, crate::tui::draft::RowRef::Cond(0), 2);
    ed.reopen_settings = Some((1, crate::tui::draft::RowRef::Cond(0), 2));
    let p = ed.popup.take().unwrap();
    ed.popup_button(p, super::popups::consent::C_LATER, &mut a);
    assert!(ed.reopen_settings.is_none());
    // Silme de temizler
    ed.reopen_settings = Some((1, crate::tui::draft::RowRef::Cond(0), 2));
    ed.goto_tab(2);
    ed.on_action(&Action::Press(super::E_DEL), &mut a);
    assert!(ed.reopen_settings.is_none());
    ed.goto_tab(1);
    ed.focus = Focus::Chip(ChipId::Cond(0, crate::tui::draft::CondField::Quant));
    ed.on_action(&Action::Activate, &mut a);
    ed.on_action(&Action::Activate, &mut a);
    assert!(ed.popup.is_none());
    ed.open_settings(9, crate::tui::draft::RowRef::Cond(0), 0); // yok: sessizce döner
}

/// Örnek dosya yazmak kaydedilmemiş değişiklik korumasını silmez.
#[test]
fn example_file_answer_keeps_unsaved() {
    let (mut ed, mut a) = editor_for(load("ornek-capraz-kural.toml"));
    ed.path = Some(std::path::PathBuf::from("/tmp/yok/is.toml"));
    ed.after_saved(&mut a);
    ed.edit(|d| d.name = "degisti".into());
    assert!(ed.unsaved(&a).is_some());
    ed.goto_tab(0);
    ed.on_action(&Action::Press(super::E_EXAMPLE), &mut a);
    ed.on_action(
        &Action::ModalAnswer {
            modal: "file",
            button: crate::tui::hit::ButtonId("ok"),
        },
        &mut a,
    );
    assert!(ed.unsaved(&a).is_some(), "örnek dosya iş kaydı sayılmaz");
}

/// Taşan panelde (kısıtlı cümle) öneri düğmesi ekrandaki satırın önerisini uygular.
#[test]
fn fix_button_uses_drawn_restricted_sentence() {
    let (mut ed, mut a) = editor_for(load("ornek-her-eslesme.toml"));
    ed.edit(|d| {
        let r = &mut d.rules[0];
        r.acts[0].for_each = Some(5); // E1: ✗ (önerileri var)
        let mut e2 = r.acts[0].clone();
        e2.for_each = None;
        e2.name = "@".into();
        e2.rtype = "TXT".into();
        e2.content = "v=spf1 -all".into();
        e2.sel_mode = crate::job::MatchMode::Any; // ✗ TXT'de seçim gerekli → önek önerisi
        r.acts.push(e2);
    });
    ed.refresh_issues(&a);
    ed.goto_tab(1);
    ed.geo.overflow = true;
    ed.geo.only_row = Some(crate::tui::draft::RowRef::Act(1));
    let fe_before = ed.draft.rules[0].acts[0].for_each;
    let s = ed.sentence_for(0, None, ed.only_row(), "");
    assert!(!s.fixes.is_empty(), "E2'nin önerisi çizilir");
    ed.on_action(
        &Action::Press(crate::tui::text::rule_text::FIX_IDS[0]),
        &mut a,
    );
    assert_eq!(
        ed.draft.rules[0].acts[0].for_each, fe_before,
        "görünmeyen E1 değişmez"
    );
    assert_ne!(
        ed.draft.rules[0].acts[1].sel_mode,
        crate::job::MatchMode::Any
    );
}

/// E1 tepede değilken biten okuma sonucu kaybolmaz; iptal edilen okuma "sürüyor"da kalmaz.
#[test]
fn record_read_recovered_or_reset_on_show() {
    let (mut ed, mut a) = editor_for(load("ornek-capraz-kural.toml"));
    let zones: Vec<Zone> = f_kural().into_iter().map(|(z, _)| z).collect();
    a.zone_cache = Some(crate::tui::app::ZoneCache {
        profile: "ornek".into(),
        account_id: a.profile_account_id(),
        zones: zones.clone(),
        at: Instant::now(),
    });
    let found = f_kural()
        .into_iter()
        .flat_map(|(z, r)| r.into_iter().map(move |x| (z.name.clone(), x)))
        .collect();
    ed.cache_step = super::CacheStep::Records {
        gen: 77,
        scope_only: false,
    };
    a.last_records = Some((
        77,
        crate::query::RecordSearchResult {
            found,
            errors: vec![],
            zones_scanned: 5,
        },
    ));
    ed.on_show(&mut a);
    assert_eq!(ed.cache_step, super::CacheStep::Idle);
    assert!(ed.cache.is_some(), "sonuç alındı");
    // İptal edilmiş okuma
    ed.cache_step = super::CacheStep::Records {
        gen: 99,
        scope_only: false,
    };
    ed.on_show(&mut a);
    assert_eq!(ed.cache_step, super::CacheStep::Idle);
}

/// Okuma sürerken [Durdur (D)] her yerleşimde düğme; Esc okumayı durdurur.
#[test]
fn stop_reading_by_keyboard_and_on_leave() {
    let (mut ed, mut a) = editor_for(load("ornek-capraz-kural.toml"));
    ed.goto_tab(1);
    ed.cache_step = super::CacheStep::Records {
        gen: 1,
        scope_only: false,
    };
    let e = ed.live_edges();
    assert_eq!(e[0].id, super::E_STOP);
    assert!(e[0].enabled);
    ed.on_action(&Action::Back, &mut a);
    assert_eq!(ed.cache_step, super::CacheStep::Idle);
}

/// Hesap değişince okunmuş kayıtlar (başka hesabın) bırakılır.
#[test]
fn cache_dropped_when_account_changes() {
    let (mut ed, mut a) = editor_for(load("ornek-capraz-kural.toml"));
    ed.cache = Some(f_kural_cache());
    a.profile = Some("musteri2".into());
    ed.on_show(&mut a);
    assert!(ed.cache.is_none());
    assert!(ed.live_res.is_none());
}

/// Okuma bitince açık pencere ezilmez.
#[test]
fn read_finish_does_not_replace_open_popup() {
    let (mut ed, mut a) = editor_for(load("ornek-capraz-kural.toml"));
    ed.goto_tab(1);
    ed.focus = Focus::Chip(ChipId::RuleName);
    ed.on_action(&Action::Activate, &mut a);
    assert!(matches!(ed.popup, Some(super::Popup::Text(_))));
    ed.after_cache = Some((0, ChipId::Cond(0, crate::tui::draft::CondField::Value)));
    let title = ed.popup.as_ref().unwrap().title();
    let zones: Vec<Zone> = f_kural().into_iter().map(|(z, _)| z).collect();
    a.zone_cache = Some(crate::tui::app::ZoneCache {
        profile: "ornek".into(),
        account_id: a.profile_account_id(),
        zones,
        at: Instant::now(),
    });
    ed.fill_cache(
        &mut a,
        &crate::query::RecordSearchResult {
            found: vec![],
            errors: vec![],
            zones_scanned: 0,
        },
        false,
    );
    assert_eq!(ed.popup.as_ref().unwrap().title(), title);
}

/// Değer yazılıp ↓ ile [Kayıtları oku…] seçilip Enter: yazılan değer taslağa yazılır.
#[test]
fn typed_value_kept_when_read_button_pressed() {
    let (mut ed, mut a) = editor_for(load("ornek-capraz-kural.toml"));
    ed.cache = None;
    ed.goto_tab(1);
    ed.focus = Focus::Chip(ChipId::Cond(0, crate::tui::draft::CondField::Value));
    ed.on_action(&Action::Activate, &mut a);
    ctrl_ed(&mut ed, &mut a, 'u');
    typ_ed(&mut ed, &mut a, "1.2.3.4");
    ed.on_action(&Action::Down, &mut a);
    ed.on_action(&Action::Activate, &mut a);
    assert!(
        matches!(ed.popup, Some(super::Popup::Consent(_))),
        "W-ONBELLEK"
    );
    assert_eq!(ed.draft.rules[0].conds[0].value, "1.2.3.4");
}

fn ctrl_ed(ed: &mut Editor, a: &mut crate::tui::app::App, c: char) {
    ed.on_action(
        &Action::Input(crate::tui::testkit::key_ev(
            KeyCode::Char(c),
            crossterm::event::KeyModifiers::CONTROL,
        )),
        a,
    );
}

/// Tablo: başlık parçasından ↓ satırlara iner; satırda Alt+↑ satırı (kuralı değil) taşır.
#[test]
fn table_down_enters_rows_and_alt_up_moves_row() {
    let (mut ed, mut a) = editor_for(load("ornek-capraz-kural.toml"));
    ed.goto_tab(1);
    ed.edit(|d| {
        let c = d.rules[0].conds[0].clone();
        d.rules[0].conds.push(crate::tui::draft::CondDraft {
            rtype: "MX".into(),
            ..c
        });
    });
    ed.view = View::Table;
    ed.focus = Focus::Chip(super::table_view::TOP_CHIPS[3]);
    ed.on_action(&Action::Down, &mut a);
    assert_eq!(ed.focus, Focus::Body);
    assert_eq!(ed.tcell.0, 0);
    ed.tcell.0 = 1;
    let rules_before: Vec<String> = ed.draft.rules.iter().map(|r| r.name.clone()).collect();
    ed.on_action(&Action::Move { up: true }, &mut a);
    let rules_after: Vec<String> = ed.draft.rules.iter().map(|r| r.name.clone()).collect();
    assert_eq!(rules_before, rules_after, "kural sırası değişmez");
    assert_eq!(ed.draft.rules[0].conds[0].rtype, "MX", "K2 yukarı çıktı");
    assert_eq!(ed.tcell.0, 0);
    assert_eq!(ed.focus, Focus::Body);
}

/// F5 (dar ekran): Canlı sekmesinde odak tabloda (görünmeyen parçada kalmaz).
#[test]
fn f5_live_focus_on_table() {
    let (mut ed, mut a) = editor_for(load("ornek-capraz-kural.toml"));
    ed.goto_tab(1);
    render_ed(&mut ed, &a, 80, 24);
    ed.on_action(&Action::FKey(5), &mut a);
    assert_eq!(ed.view, View::Live);
    assert_eq!(ed.focus, Focus::Body);
}

/// Pencere alt kenarındaki odaktaki düğme `[Tamam]` biçiminde kalır (`]` kesilmez).
#[test]
fn popup_edge_button_focus_keeps_bracket() {
    let (mut ed, mut a) = editor_for(load("ornek-capraz-kural.toml"));
    ed.goto_tab(1);
    ed.focus = Focus::Chip(ChipId::RuleName);
    ed.on_action(&Action::Activate, &mut a);
    ed.on_action(&Action::FocusNext, &mut a);
    let s = text(&render_ed(&mut ed, &a, 80, 24));
    assert!(s.contains("[Tamam]"), "{s}");
    assert!(!s.contains("[ Tamam"), "{s}");
}

/// W-KAYIT "Kaydet ve çık": geçersiz taslak işin KENDİ dosyasının üzerine yazılmaz;
/// *.taslak.toml önerilir.
#[test]
fn unsaved_save_never_overwrites_own_file_with_invalid_draft() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("her.toml");
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("jobs/ornek-her-eslesme.toml"),
    )
    .unwrap();
    std::fs::write(&path, &src).unwrap();
    let job = Job::load(&path).unwrap();
    let mut t = test_tui();
    t.app.job = Some(LoadedJob {
        job,
        path: Some(path.clone()),
        dirty: false,
    });
    let mut ed = Editor::new(EditorStart::EditLoaded { focus: None });
    ed.on_show(&mut t.app);
    ed.edit(|d| d.rules[0].remove_cond(0)); // for_each artık geçersiz
    t.stack.push(Box::new(ed));
    ctrl(&mut t, 'c');
    assert_eq!(t.modal_id(), Some("unsaved"));
    assert!(click_label(&mut t, "Kaydet ve çık"));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        src,
        "dosya bozulmadı"
    );
    assert_eq!(t.modal_id(), Some("file"));
    let s = text(&render(&mut t, 80, 24));
    assert!(s.contains(".taslak.toml"), "{s}");
    assert!(!t.app.should_quit);
}

// ---------------------------------------------------------------------------
// "hangisi"ne `*` yazma tuzağı (gerçek kullanıcı raporu)

/// Kullanıcının senaryosu: örnek DMARC işinde "hangisi" = tam olarak `*`. Taslak denetimi
/// "hangisi" parçasını ✗ işaretler; `_dmarc` tek amaçlı ad olduğundan öneri düğmesi
/// "fark etmez" yapar (bu addaki her TXT DMARC'tır; iş "teke indir" ile kullanılır).
#[test]
fn star_select_is_error_with_any_fix_on_dmarc() {
    let (mut ed, mut a) = editor_for(load("dmarc-standart.toml"));
    ed.edit(|d| {
        let act = &mut d.rules[0].acts[0];
        act.sel_mode = crate::job::MatchMode::Exact;
        act.sel_value = "*".into();
    });
    ed.refresh_issues(&a);
    let e = ed
        .issues
        .iter()
        .find(|i| i.chip == Some(ChipId::Act(0, ActField::Select)) && i.is_error())
        .expect("hangisi ✗");
    assert!(
        e.msg.starts_with(
            "Hangisi: '*' burada joker değil, içeriği tam olarak '*' olan kaydı arar. Her kaydı kastettiyseniz"
        ),
        "{}",
        e.msg
    );
    assert!(
        e.msg
            .ends_with("\"fark etmez\" seçin (bu addaki her TXT aynı işin kaydıdır)."),
        "{}",
        e.msg
    );
    assert_eq!(e.fixes, vec![Fix::SelectAny { act: 0 }]);
    assert_eq!(e.fixes[0].label(), "Öneri: fark etmez");
    // Öneri düğmesi
    let s = ed.sentence_for(0, None, None, "");
    let n = s
        .fixes
        .iter()
        .position(|f| matches!(f, Fix::SelectAny { .. }))
        .unwrap();
    ed.on_action(
        &Action::Press(crate::tui::text::rule_text::FIX_IDS[n]),
        &mut a,
    );
    let act = &ed.draft.rules[0].acts[0];
    assert_eq!(act.sel_mode, crate::job::MatchMode::Any);
    assert_eq!(act.sel_value, "");
    ed.refresh_issues(&a);
    // `_dmarc`'ta "fark etmez" + "teke indir": ne hata ne uyarı
    assert!(ed.issues.is_empty(), "{:?}", ed.issues);
}

/// `@`'da (tek amaçlı olmayan ad) TXT `*` yazılırsa öneri hâlâ `"v=ETIKET" ile başlayan`.
#[test]
fn star_select_on_apex_txt_keeps_prefix_fix() {
    let d = JobDraft {
        rules: vec![RuleDraft {
            acts: vec![ActDraft {
                rtype: "TXT".into(),
                content: "v=spf1 include:_spf.ornek.com -all".into(),
                sel_mode: crate::job::MatchMode::Exact,
                sel_value: "*".into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let all = check(&d, &CheckCtx::default());
    let e = all
        .iter()
        .find(|i| i.msg.contains("burada joker değil"))
        .unwrap_or_else(|| panic!("{all:?}"));
    assert_eq!(
        e.fixes,
        vec![Fix::SelectPrefix {
            act: 0,
            prefix: "v=spf1".into()
        }]
    );
}

#[test]
fn star_checks_table() {
    use crate::job::MatchMode;
    let job_with = |r: RuleDraft| JobDraft {
        rules: vec![r],
        ..Default::default()
    };
    let find = |d: &JobDraft, needle: &str| {
        check(d, &CheckCtx::default())
            .into_iter()
            .find(|i| i.msg.contains(needle))
            .unwrap_or_else(|| panic!("{needle}: {:?}", check(d, &CheckCtx::default())))
    };
    // Koşul değeri: herhangi
    let mut d = job_with(RuleDraft {
        conds: vec![CondDraft {
            rtype: "TXT".into(),
            name: "_dmarc".into(),
            mode: MatchMode::Prefix,
            value: "*".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    let i = find(
        &d,
        "K1 değeri: '*' burada joker değil, '*' ile başlayan kaydı arar.",
    );
    assert_eq!(i.level, Level::Error);
    assert_eq!(
        i.chip,
        Some(ChipId::Cond(0, crate::tui::draft::CondField::Value))
    );
    assert_eq!(i.fixes, vec![Fix::CondAny { cond: 0 }]);
    assert!(i.fixes[0].apply(&mut d.rules[0]));
    assert_eq!(d.rules[0].conds[0].mode, MatchMode::Any);
    assert!(!check(&d, &CheckCtx::default()).iter().any(|i| i.is_error()));
    // Düzenli ifadede `.*` sorun değil
    let d = job_with(RuleDraft {
        conds: vec![CondDraft {
            mode: MatchMode::Regex,
            value: ".*".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    assert!(!check(&d, &CheckCtx::default())
        .iter()
        .any(|i| i.msg.contains("joker")));
    // A AYARLA: her değer
    let mut d = job_with(RuleDraft {
        acts: vec![ActDraft {
            content: "1.2.3.4".into(),
            sel_mode: MatchMode::Contains,
            sel_value: "*".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    let i = find(
        &d,
        "Hangisi: '*' burada joker değil, içinde '*' geçen kaydı arar.",
    );
    assert_eq!(i.fixes, vec![Fix::SelectAny { act: 0 }]);
    assert!(i.fixes[0].apply(&mut d.rules[0]));
    assert_eq!(d.rules[0].acts[0].sel_mode, MatchMode::Any);
    // SİL: "her kayıt" yok → öneri yok
    let d = job_with(RuleDraft {
        acts: vec![ActDraft {
            kind: ActKind::Delete,
            sel_mode: MatchMode::Exact,
            sel_value: "%".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    let i = find(&d, "'%' burada joker değil");
    assert!(i.fixes.is_empty());
    // TXT AYARLA, v=DMARC1 değeri, "hangisi" etiketi kapsamıyor → UYARI + aynı öneri
    let mk = |mode, v: &str| {
        job_with(RuleDraft {
            acts: vec![ActDraft {
                rtype: "TXT".into(),
                name: "_dmarc".into(),
                content: "v=DMARC1; p=none".into(),
                sel_mode: mode,
                sel_value: v.into(),
                ..Default::default()
            }],
            ..Default::default()
        })
    };
    let d = mk(MatchMode::Exact, "v=DMARC1; p=quarantine");
    let i = find(&d, "etiketini kapsamıyor");
    assert_eq!(i.level, Level::Warn);
    assert_eq!(i.chip, Some(ChipId::Act(0, ActField::Select)));
    assert_eq!(
        i.fixes,
        vec![Fix::SelectPrefix {
            act: 0,
            prefix: "v=DMARC1".into()
        }]
    );
    assert!(!check(&d, &CheckCtx::default()).iter().any(|i| i.is_error()));
    for ok in [
        mk(MatchMode::Prefix, "v=DMARC1"),
        mk(MatchMode::Prefix, "v=dmarc1;"),
        mk(MatchMode::Regex, "^v=DMARC1"),
    ] {
        assert!(
            !check(&ok, &CheckCtx::default())
                .iter()
                .any(|i| i.chip == Some(ChipId::Act(0, ActField::Select))),
            "{:?}",
            check(&ok, &CheckCtx::default())
        );
    }
    // `*` hata verirken ayrıca uyarı tekrarlanmaz
    let d = mk(MatchMode::Exact, "*");
    let all = check(&d, &CheckCtx::default());
    assert!(!all.iter().any(|i| i.msg.contains("kapsamıyor")), "{all:?}");
    assert_eq!(all.iter().filter(|i| i.is_error()).count(), 1, "{all:?}");
}

/// "hangisi" penceresi: tam olarak kipinde yalnızca `*` yazınca pencerede anında uyarı ve
/// F2 ile (`_dmarc` tek amaçlı ad) "fark etmez"e çevirme; ad penceresinde `*` uyarı vermez.
#[test]
fn select_popup_star_warning_and_f2_fix() {
    use crate::job::MatchMode;
    let (mut ed, mut a) = editor_for(load("dmarc-standart.toml"));
    ed.edit(|d| {
        let act = &mut d.rules[0].acts[0];
        act.sel_mode = MatchMode::Exact;
        act.sel_value = "x".into();
    });
    ed.goto_tab(1);
    let _ = ed.open_chip(0, ChipId::Act(0, ActField::Select), &mut a);
    {
        let Some(super::Popup::Text(p)) = &ed.popup else {
            panic!("hangisi penceresi")
        };
        assert_eq!(p.mode, MatchMode::Exact);
        assert!(p.star_warning().is_empty());
    }
    typ_ed(&mut ed, &mut a, "*");
    {
        let Some(super::Popup::Text(p)) = &ed.popup else {
            panic!()
        };
        assert_eq!(p.input.value(), "*");
        let w = p.star_warning();
        assert_eq!(
            w,
            vec![
                "⚠ '*' burada joker değil, içeriği tam olarak '*' olan kaydı arar.".to_string(),
                "  Her kaydı mı kastettiniz? [ F2: fark etmez ]".to_string(),
            ]
        );
    }
    // Ekranda görünür (80x24)
    let s = text(&render_ed(&mut ed, &a, 80, 24));
    assert!(s.contains("burada joker değil"), "{s}");
    assert!(s.contains("[ F2: fark etmez ]"), "{s}");
    // F2: tek tuşla öneri
    ed.on_action(&Action::FKey(2), &mut a);
    {
        let Some(super::Popup::Text(p)) = &ed.popup else {
            panic!()
        };
        assert_eq!(p.mode, MatchMode::Any);
        assert_eq!(p.input.value(), "");
        assert!(p.star_warning().is_empty());
    }
    ed.on_action(&Action::Activate, &mut a);
    let act = &ed.draft.rules[0].acts[0];
    assert_eq!((act.sel_mode, act.sel_value.as_str()), (MatchMode::Any, ""));

    // Koşul değeri: F2 → herhangi
    ed.popup = None;
    let _ = ed.open_chip(
        0,
        ChipId::Cond(0, crate::tui::draft::CondField::Value),
        &mut a,
    );
    typ_ed(&mut ed, &mut a, "*");
    {
        let Some(super::Popup::Text(p)) = &ed.popup else {
            panic!()
        };
        assert!(
            p.star_warning()[1].contains("[ F2: herhangi"),
            "{:?}",
            p.star_warning()
        );
    }
    ed.on_action(&Action::FKey(2), &mut a);
    ed.on_action(&Action::Activate, &mut a);
    assert_eq!(ed.draft.rules[0].conds[0].mode, MatchMode::Any);

    // Ad penceresinde `*` "her ad"dır: uyarı yok, F2 bir şey yapmaz.
    ed.popup = None;
    let _ = ed.open_chip(
        0,
        ChipId::Cond(0, crate::tui::draft::CondField::Name),
        &mut a,
    );
    typ_ed(&mut ed, &mut a, "*");
    ed.on_action(&Action::FKey(2), &mut a);
    let Some(super::Popup::Text(p)) = &ed.popup else {
        panic!()
    };
    assert!(p.star_warning().is_empty());
    assert_eq!(p.input.value(), "*");
}

/// Önizleme ayrıntısı: eklenecek kalemde aynı adda seçime uymayan kayıt "(yok)" ile gizlenmez.
#[test]
fn unmatched_line_and_second_tag_conflict_texts() {
    use crate::tui::text::plan_text::{conflict_explanation_tr, item_note_tr, unmatched_line_tr};
    let ref_job = load("dmarc-standart.toml");
    // dmarc-standart artık "fark etmez" + "teke indir": _dmarc'taki v=spf1 de DMARC'a çevrilir.
    let mut job = ref_job.clone();
    if let JAction::Upsert {
        select,
        on_duplicates,
        ..
    } = &mut job.rules[0].actions[0]
    {
        *select = Some(crate::job::MatchExpr {
            mode: crate::job::MatchMode::Prefix,
            value: "v=DMARC1".into(),
            case_sensitive: false,
        });
        *on_duplicates = crate::job::OnDuplicates::Conflict;
    }
    let mut j2 = job.clone();
    if let JAction::Upsert { select, .. } = &mut j2.rules[0].actions[0] {
        *select = Some(crate::job::MatchExpr::exact("*"));
    }
    let z = Zone {
        id: "z".into(),
        name: "beta.com".into(),
        status: "active".into(),
        account: None,
    };
    let recs = vec![
        rec("m", "MX", "beta.com", "mail.example.net"),
        rec("s", "TXT", "_dmarc.beta.com", "v=spf1 -all"),
    ];
    let (_, items) = crate::engine::plan_zone(&job, &z, &recs);
    assert_eq!(items[0].kind, ItemKind::Create);
    let l = unmatched_line_tr(&items[0]).unwrap();
    assert!(
        l.starts_with("Bu adda 1 TXT kaydı var ama \"hangisi\" seçimine uymadı: v=spf1 -all"),
        "{l}"
    );
    assert_eq!(item_note_tr(&items[0], false), "⚠ adda 1 TXT daha var");
    // Gerçek dmarc-standart ("fark etmez"): _dmarc'taki TXT ne olursa olsun güncellenir.
    let (_, items) = crate::engine::plan_zone(&ref_job, &z, &recs);
    assert_eq!(items[0].kind, ItemKind::Update, "{:?}", items[0].note);
    assert!(items[0].unmatched.is_empty());
    assert!(unmatched_line_tr(&items[0]).is_none());
    // Kullanıcının senaryosu: motor çakışması Türkçe anlatılır.
    let recs = vec![
        rec("m", "MX", "beta.com", "mail.example.net"),
        rec("d", "TXT", "_dmarc.beta.com", "v=DMARC1; p=quarantine"),
    ];
    let (_, items) = crate::engine::plan_zone(&j2, &z, &recs);
    assert_eq!(items[0].kind, ItemKind::Conflict);
    assert_eq!(item_note_tr(&items[0], false), "adda zaten v=DMARC1 var");
    let ex = conflict_explanation_tr(&items[0], Some(&j2)).join("\n");
    assert!(
        ex.contains("Bu adda zaten bir v=DMARC1 kaydı var ama \"hangisi\" seçimine (tam olarak \"*\" olan) uymadı")
            && ex.contains("EKLENMEYECEK")
            && ex.contains("Mevcut kayıt 1: v=DMARC1; p=quarantine")
            && ex.contains("\"v=DMARC1\" ile başlayan yapın; mevcut kayıt güncellenir"),
        "{ex}"
    );
    // Aynı adda iki DMARC: "birden fazlaysa" ayarı da söylenir.
    let mut recs2 = recs.clone();
    recs2.push(rec("d2", "TXT", "_dmarc.beta.com", "v=DMARC1; p=reject"));
    let (_, items) = crate::engine::plan_zone(&j2, &z, &recs2);
    let ex = conflict_explanation_tr(&items[0], Some(&j2)).join("\n");
    assert!(
        ex.contains("Mevcut kayıt 2: v=DMARC1; p=reject")
            && ex.contains("bu adda 2 v=DMARC1 kaydı olduğu için"),
        "{ex}"
    );
}

// ---------------------------------------------------------------------------
// `*` tuzağı / ikinci v=ETIKET (regresyon)

/// DEĞİŞTİR/SİL "hangisi" penceresinde `*` uyarısının ikinci satırı pencereye sarılır;
/// asıl bilgi ("her kayıt kabul edilmez") kesilmez (80x24 ve 120x40).
#[test]
fn delete_select_star_hint_wraps_in_popup() {
    use crate::job::MatchMode;
    let (mut ed, mut a) = editor_for(load("dmarc-standart.toml"));
    ed.edit(|d| {
        let act = &mut d.rules[0].acts[0];
        act.kind = ActKind::Delete;
        act.sel_mode = MatchMode::Exact;
        act.sel_value = "x".into();
    });
    ed.goto_tab(1);
    let _ = ed.open_chip(0, ChipId::Act(0, ActField::Select), &mut a);
    typ_ed(&mut ed, &mut a, "*");
    for (w, h, inner) in [(80u16, 24u16, 72u16), (120, 40, 86)] {
        {
            let Some(super::Popup::Text(p)) = &ed.popup else {
                panic!("hangisi penceresi")
            };
            let lines = p.star_lines(inner);
            assert!(lines.len() >= 3, "{lines:?}");
            for l in &lines {
                assert!(
                    crate::tui::widgets::width_of(l) <= inner,
                    "{w}x{h}: {l:?} > {inner}"
                );
            }
            let joined = lines.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ");
            assert!(joined.contains("\"her kayıt\" kabul edilmez"), "{joined}");
        }
        let s = text(&render_ed(&mut ed, &a, w, h));
        assert!(s.contains("edilmez."), "{w}x{h}\n{s}");
    }
}

/// "Birden fazlaysa: diğerlerini SİL" + `*`: "her değer" önerilmez (collapse + any yasak);
/// "kayıt yoksa: atla" iken etiket uyarısı çıkmaz (ikinci kayıt eklenmez).
#[test]
fn star_fix_respects_collapse_and_skip() {
    use crate::job::{MatchMode, OnDuplicates, OnMissing};
    let job_with = |a: ActDraft| JobDraft {
        rules: vec![RuleDraft {
            acts: vec![a],
            ..Default::default()
        }],
        ..Default::default()
    };
    // A AYARLA + collapse + `*`
    let d = job_with(ActDraft {
        content: "1.2.3.4".into(),
        sel_mode: MatchMode::Exact,
        sel_value: "*".into(),
        on_dup: OnDuplicates::Collapse,
        ..Default::default()
    });
    let all = check(&d, &CheckCtx::default());
    let i = all
        .iter()
        .find(|i| i.msg.contains("burada joker değil"))
        .unwrap_or_else(|| panic!("{all:?}"));
    assert!(i.fixes.is_empty(), "{:?}", i.fixes);
    assert!(i.msg.contains("diğerlerini SİL\" dışına alıp"), "{}", i.msg);
    let (_, fix) = crate::tui::draft::star_select_fix(0, &d.rules[0].acts[0]);
    assert_eq!(fix, None);
    // Varsayılan (çakışma say): öneri yine "her değer"
    let d2 = job_with(ActDraft {
        on_dup: OnDuplicates::Conflict,
        ..d.rules[0].acts[0].clone()
    });
    let (_, fix) = crate::tui::draft::star_select_fix(0, &d2.rules[0].acts[0]);
    assert_eq!(fix, Some(Fix::SelectAny { act: 0 }));

    // TXT AYARLA, select tam olarak (dar) + kayıt yoksa: atla → uyarı yok
    let mk = |m: OnMissing| {
        job_with(ActDraft {
            rtype: "TXT".into(),
            name: "_dmarc".into(),
            content: "v=DMARC1; p=none".into(),
            sel_mode: MatchMode::Exact,
            sel_value: "v=DMARC1; p=quarantine".into(),
            on_missing: m,
            ..Default::default()
        })
    };
    let skip = check(&mk(OnMissing::Skip), &CheckCtx::default());
    assert!(
        !skip.iter().any(|i| i.msg.contains("kapsamıyor")),
        "{skip:?}"
    );
    let create = check(&mk(OnMissing::Create), &CheckCtx::default());
    assert!(
        create.iter().any(|i| i.msg.contains("kapsamıyor")),
        "{create:?}"
    );
}

/// Güncellemede adda kalan ikinci v=DMARC1 önizlemede söylenir (Not + ayrıntı satırı);
/// içeriği zaten istenen değerde olan seçim dışı kayıt "zaten doğru" sayılır.
#[test]
fn update_keeps_second_dmarc_is_warned_and_same_content_is_nochange() {
    use crate::tui::text::plan_text::{item_note_tr, unmatched_line_tr};
    let mut job = load("dmarc-standart.toml");
    if let JAction::Upsert { select, .. } = &mut job.rules[0].actions[0] {
        *select = Some(crate::job::MatchExpr::exact("v=DMARC1; p=reject"));
    }
    let z = Zone {
        id: "z".into(),
        name: "psi.com.tr".into(),
        status: "active".into(),
        account: None,
    };
    let recs = vec![
        rec("m", "MX", "psi.com.tr", "mail.example.net"),
        rec("d1", "TXT", "_dmarc.psi.com.tr", "v=DMARC1; p=reject"),
        rec("d2", "TXT", "_dmarc.psi.com.tr", "v=DMARC1; p=quarantine"),
    ];
    let (_, items) = crate::engine::plan_zone(&job, &z, &recs);
    assert_eq!(items[0].kind, ItemKind::Update, "{}", items[0].note);
    assert_eq!(item_note_tr(&items[0], false), "⚠ adda 1 v=DMARC1 daha var");
    let l = unmatched_line_tr(&items[0]).unwrap();
    assert!(
        l.starts_with(
            "Bu adda \"hangisi\" seçimine uymayan 1 v=DMARC1 kaydı daha var: v=DMARC1; p=quarantine — güncelleme uygulansa da adda birden fazla v=DMARC1 kalır (DMARC geçersiz olur)"
        ),
        "{l}"
    );
    // Seçim dışı tek kayıt zaten istenen değerde: NoChange, "zaten doğru".
    let target = match &job.rules[0].actions[0] {
        JAction::Upsert { content, .. } => content.clone(),
        _ => unreachable!(),
    };
    let recs = vec![
        rec("m", "MX", "psi.com.tr", "mail.example.net"),
        rec("d1", "TXT", "_dmarc.psi.com.tr", &target),
    ];
    let (_, items) = crate::engine::plan_zone(&job, &z, &recs);
    assert_eq!(items[0].kind, ItemKind::NoChange, "{}", items[0].note);
    assert_eq!(item_note_tr(&items[0], false), "zaten doğru (seçim dışı)");
}

/// Bir eylem ada v=DMARC1 eklerken öteki aynı adda başka kaydı v=DMARC1'e çeviriyorsa: çakışma
/// Türkçe anlatılır (Not: "adda zaten v=DMARC1 var").
#[test]
fn tag_clash_conflict_is_explained() {
    use crate::tui::text::plan_text::{
        conflict_explanation_tr, is_tag_clash_conflict, item_note_tr,
    };
    let job: Job = toml::from_str(
        r#"
name = "e1"
account = "p"
[[rules]]
[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "v=DMARC1; p=none"
select = { mode = "prefix", value = "v=DMARC1" }
[[rules]]
[[rules.actions]]
kind = "replace"
type = "TXT"
name = "_dmarc"
select = { mode = "contains", value = "v=DMARC1" }
content = "v=DMARC1; p=quarantine"
"#,
    )
    .unwrap();
    let z = Zone {
        id: "z".into(),
        name: "delta.org".into(),
        status: "active".into(),
        account: None,
    };
    let recs = vec![rec(
        "d",
        "TXT",
        "_dmarc.delta.org",
        "p=quarantine; v=DMARC1",
    )];
    let (_, items) = crate::engine::plan_zone(&job, &z, &recs);
    assert_eq!(items[1].kind, ItemKind::Conflict, "{}", items[1].note);
    assert!(is_tag_clash_conflict(&items[1]));
    assert_eq!(item_note_tr(&items[1], false), "adda zaten v=DMARC1 var");
    let ex = conflict_explanation_tr(&items[1], Some(&job)).join("\n");
    assert!(
        ex.contains("Bu değişiklik bu ada bir v=DMARC1 kaydı yazacaktı")
            && ex.contains(
                "iki v=DMARC1 kaydı olursa DMARC geçersiz olur; bu yüzden DOKUNULMAYACAK"
            )
            && ex.contains("eylemleri teke indirin"),
        "{ex}"
    );
}

// ---------------------------------------------------------------------------
// Regresyon: _dmarc "fark etmez"

fn apex_txt_job(select: &str) -> Job {
    toml::from_str(&format!(
        "name = \"spf\"\naccount = \"p\"\n[[rules]]\n[[rules.actions]]\nkind = \"upsert\"\ntype = \"TXT\"\n\
         name = \"@\"\ncontent = \"v=spf1 -all\"\n{select}"
    ))
    .unwrap()
}

/// Bulgu 6 + 1: `@`'da TXT "hangisi" — dosyada yazılmamış `select` taslakta "seçilmemiş"tir
/// (✗, `[? seçin]`, kaydedilirken de yazılmaz); pencerede "fark etmez" bilerek seçilince parça
/// `[⚠ değeri ne olursa]` gösterir ve yalnız uyarı kalır (dosyaya açıkça yazılır).
#[test]
fn apex_txt_any_unset_is_error_and_deliberate_is_warning() {
    use crate::job::MatchMode;
    let (mut ed, mut a) = editor_for(apex_txt_job(""));
    assert!(!ed.draft.rules[0].acts[0].sel_set);
    ed.refresh_issues(&a);
    let e = ed
        .issues
        .iter()
        .find(|i| i.chip == Some(ChipId::Act(0, ActField::Select)))
        .unwrap_or_else(|| panic!("{:?}", ed.issues));
    assert_eq!(e.level, Level::Error);
    assert!(e.msg.contains("TXT'de \"hangisi\" seçilmeli"), "{}", e.msg);
    let s = ed.sentence_for(0, None, None, "");
    let txt = s
        .pieces
        .iter()
        .map(|p| match p {
            crate::tui::widgets::sentence::Piece::Chip { text, .. } => format!("[{text}]"),
            _ => String::new(),
        })
        .collect::<String>();
    assert!(txt.contains("[seçin]"), "{txt}");
    // Kaydedilen iş: select yazılmaz → motor da reddeder (CLI ile aynı karar).
    let j = ed.draft.to_job_lenient("p");
    assert!(matches!(
        &j.rules[0].actions[0],
        JAction::Upsert { select: None, .. }
    ));
    assert!(j.validate().is_err());
    assert!(ed.draft.to_job("p").is_err());

    // Pencere seçilmemiş "fark etmez"de önekle açılır; "fark etmez"i bilerek seç (Enter).
    ed.goto_tab(1);
    let _ = ed.open_chip(0, ChipId::Act(0, ActField::Select), &mut a);
    {
        let Some(super::Popup::Text(p)) = &mut ed.popup else {
            panic!("hangisi penceresi")
        };
        assert_eq!(p.mode, MatchMode::Prefix);
        assert_eq!(p.input.value(), "v=spf1");
        p.mode = MatchMode::Any;
    }
    ed.on_action(&Action::Activate, &mut a);
    let act = &ed.draft.rules[0].acts[0];
    assert!(act.sel_set);
    assert_eq!((act.sel_mode, act.sel_value.as_str()), (MatchMode::Any, ""));
    ed.refresh_issues(&a);
    assert!(!ed.issues.iter().any(|i| i.is_error()), "{:?}", ed.issues);
    assert!(ed
        .issues
        .iter()
        .any(|i| i.level == Level::Warn && i.msg.contains("\"Fark etmez\"")));
    let s = ed.sentence_for(0, None, None, "");
    let txt = s
        .pieces
        .iter()
        .map(|p| match p {
            crate::tui::widgets::sentence::Piece::Chip { text, .. } => format!("[{text}]"),
            _ => String::new(),
        })
        .collect::<String>();
    assert!(txt.contains("[⚠ değeri ne olursa]"), "{txt}");
    let j = ed.draft.to_job("p").unwrap();
    assert!(matches!(
        &j.rules[0].actions[0],
        JAction::Upsert { select: Some(m), .. } if m.mode == MatchMode::Any
    ));
    j.validate().unwrap();
    // Bilerek seçilmiş "fark etmez" pencere yeniden açılınca korunur.
    let _ = ed.open_chip(0, ChipId::Act(0, ActField::Select), &mut a);
    {
        let Some(super::Popup::Text(p)) = &ed.popup else {
            panic!("hangisi penceresi")
        };
        assert_eq!(p.mode, MatchMode::Any);
    }
    ed.popup = None;
    // Dosyada açıkça yazılmış any: taslakta "seçilmiş" (uyarı, hata değil).
    let (mut ed, a) = editor_for(apex_txt_job("select = { mode = \"any\" }"));
    assert!(ed.draft.rules[0].acts[0].sel_set);
    ed.refresh_issues(&a);
    assert!(!ed.issues.iter().any(|i| i.is_error()), "{:?}", ed.issues);
}

/// Bulgu 5: "hangisi" penceresinde "fark etmez"de Anlamı satırı düzgün Türkçe; `_dmarc`'ta
/// pencere "fark etmez" ile açılır (tek amaçlı ad).
#[test]
fn select_popup_any_meaning_is_proper_turkish() {
    use crate::job::MatchMode;
    let (mut ed, mut a) = editor_for(load("dmarc-standart.toml"));
    ed.goto_tab(1);
    let _ = ed.open_chip(0, ChipId::Act(0, ActField::Select), &mut a);
    let _ = render_ed(&mut ed, &a, 100, 30); // önizleme çizimde güncellenir
    let Some(super::Popup::Text(p)) = &ed.popup else {
        panic!("hangisi penceresi")
    };
    assert_eq!(p.mode, MatchMode::Any);
    assert!(
        p.preview
            .iter()
            .any(|l| l == "Anlamı: _dmarc adlı TXT kayıtlarının hepsi (değeri ne olursa olsun)."),
        "{:?}",
        p.preview
    );
    assert!(
        !p.preview.iter().any(|l| l.contains("olursa olanlar")),
        "{:?}",
        p.preview
    );
    // Koşul penceresi "herhangi"de: "en az biri değeri ne olursa ise" değil.
    ed.popup = None;
    ed.edit(|d| {
        d.rules[0].conds[0].mode = MatchMode::Any;
        d.rules[0].conds[0].value.clear();
    });
    let _ = ed.open_chip(
        0,
        ChipId::Cond(0, crate::tui::draft::CondField::Value),
        &mut a,
    );
    let _ = render_ed(&mut ed, &a, 100, 30);
    let Some(super::Popup::Text(p)) = &ed.popup else {
        panic!("değer penceresi")
    };
    if p.mode == MatchMode::Any {
        assert!(
            p.preview
                .iter()
                .any(|l| l == "Anlamı: @ adlı MX kaydı varsa (değeri ne olursa olsun)."),
            "{:?}",
            p.preview
        );
    }
    assert!(
        !p.preview.iter().any(|l| l.contains("olursa ise")),
        "{:?}",
        p.preview
    );
}

/// Bulgu 3: "teke indir" Anlamı satırında kayıt SİLİNECEĞİ söylenir; `_dmarc`'ta "fark etmez" ile
/// DMARC olmayan TXT'lerin de dahil olduğu belirtilir.
#[test]
fn meaning_mentions_collapse_deletes() {
    use crate::job::{MatchMode, OnDuplicates, OnMissing};
    let d = crate::tui::draft::JobDraft::from_job(&load("dmarc-standart.toml"));
    let m = crate::tui::text::rule_text::meaning(&d.rules[0]);
    assert!(
        m.ends_with(
            "_dmarc adlı TXT kaydı yeni değere getirilir; birden çok kayıt varsa biri güncellenir, \
             diğerleri SİLİNİR (değeri ne olursa olsun: bu addaki her TXT dahil)."
        ),
        "{m}"
    );
    let mut r = d.rules[0].clone();
    r.acts[0].sel_mode = MatchMode::Prefix;
    r.acts[0].sel_value = "v=DMARC1".into();
    let m = crate::tui::text::rule_text::meaning(&r);
    assert!(
        m.ends_with(
            "_dmarc adlı TXT kayıtlarından \"v=DMARC1\" ile başlayan olan yeni değere getirilir; \
             birden çok kayıt varsa biri güncellenir, diğerleri SİLİNİR."
        ),
        "{m}"
    );
    r.acts[0].on_dup = OnDuplicates::UpdateAll;
    r.acts[0].on_missing = OnMissing::Skip;
    let m = crate::tui::text::rule_text::meaning(&r);
    assert!(
        m.ends_with("(kayıt yoksa eklenmez); birden çok kayıt varsa hepsi yeni değere getirilir."),
        "{m}"
    );
    r.acts[0].on_dup = OnDuplicates::Conflict;
    let m = crate::tui::text::rule_text::meaning(&r);
    assert!(!m.contains("SİLİNİR") && !m.contains("birden çok"), "{m}");
}
