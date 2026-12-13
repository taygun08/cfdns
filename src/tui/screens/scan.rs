//! P0 — Önizleme hazırlanıyor (tarama; geri alma taraması da). Spesifikasyon v2
//! §4.7. Görünüm: "Okunuyor" paneli (`gauge::block`, sayıyla; çok kurallı işte kural sayısı
//! sağ üstte) ve "Son okunanlar" paneli (en yenisi altta).
//!
//! Tarama ÇAĞIRAN ekranda (`app.start_plan()` / `app.start_rollback(..)`) başlatılır; bu ekran
//! yalnızca `app.scan`'i izler. Bitince `Nav::Replace(Target::Preview)`; hata → W-HATA
//! (`[ Tekrar dene ]` / `[ Kapat ]` = geri). `[ Durdur ]`/Esc: `app.cancel_task()` (gen artar,
//! geç gelen sonuçlar yok sayılır) + geri. Bu ekranda hiçbir şey DEĞİŞMEZ; Cloudflare yalnızca okunur.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::Frame;

use crate::engine::Progress;
use crate::tui::action::{Action, ErrorSpec, ModalKind, Nav, ScanPurpose, Target};
use crate::tui::app::{first_line, App, BgMsg};
use crate::tui::hit::{ButtonId, HitMap};
use crate::tui::modals::theme_of;
use crate::tui::screen::{ButtonSpec, Safety, Screen, ScreenId, StepLine};
use crate::tui::text::pad;
use crate::tui::widgets::panel::{self, Panel};
use crate::tui::widgets::{empty, gauge};

pub struct Scan {
    purpose: ScanPurpose,
    /// Geri alma taramasının işlem numarası (tekrar denemek için).
    run_id: Option<String>,
    /// Taramanın başlatıldığı hesap (`ScanState::profile`).
    profile: Option<String>,
}

/// P0 — tarama ekranı.
pub fn new(purpose: ScanPurpose) -> Box<dyn Screen> {
    Box::new(Scan {
        purpose,
        run_id: None,
        profile: None,
    })
}

impl Scan {
    fn rollback(&self, app: &App) -> bool {
        self.purpose == ScanPurpose::Rollback
            || app.scan.as_ref().is_some_and(|s| s.rollback_of.is_some())
    }

    fn error_modal(&self, err: &str) -> Nav {
        let title = if self.purpose == ScanPurpose::Rollback {
            "Geri alma önizlemesi hazırlanamadı"
        } else {
            "Önizleme hazırlanamadı"
        };
        Nav::Modal(ModalKind::Error(ErrorSpec {
            title: title.into(),
            message: crate::tui::text::mask_secrets(first_line(err)),
            what_now: "Ne yapabilirsiniz: [ Tekrar dene ]'ye basın ya da [ Kapat ] ile geri dönün."
                .into(),
            nothing_changed: true,
            detail: (err.lines().count() > 1 || err.chars().count() > 60).then(|| err.to_string()),
            retry: true,
            close_then: Some(Box::new(Nav::Pop)),
        }))
    }

    /// Aynı taramayı yeniden başlatır.
    fn retry(&mut self, app: &mut App) -> Nav {
        let ok = match (&self.purpose, &self.run_id) {
            (ScanPurpose::Rollback, Some(run)) => {
                // Hesap: taramanın başlatıldığı hesap (G3'te seçilen); bilinmiyorsa işlemin
                // yapıldığı hesap (ayar dosyasında varsa), o da yoksa seçili hesap.
                let root = app.config.log_root();
                let prof = self
                    .profile
                    .clone()
                    .filter(|p| app.config.accounts.contains_key(p))
                    .or_else(|| {
                        crate::journal::load_run_summary(&root, run)
                            .ok()
                            .map(|s| s.profile)
                            .filter(|p| app.config.accounts.contains_key(p))
                    })
                    .or_else(|| app.profile.clone());
                match prof {
                    Some(p) => app.start_rollback(run, &p),
                    None => {
                        app.set_error("Geri alma için bir hesap seçin (Hesaplar).");
                        false
                    }
                }
            }
            (ScanPurpose::Rollback, None) => {
                app.set_error(
                    "Geri alınacak işlem bilinmiyor; Geçmiş ekranından yeniden başlatın.",
                );
                false
            }
            (ScanPurpose::Plan, _) => app.start_plan(),
        };
        if ok {
            Nav::Stay
        } else {
            // Başlatılamadı (mesaj satırında neden yazıyor): geldiği ekrana dön.
            Nav::Pop
        }
    }

    fn stop(&mut self, app: &mut App) -> Nav {
        if app.scan.is_some() {
            app.cancel_task();
            app.set_info("Önizleme durduruldu. Hiçbir şey değişmedi.");
        }
        Nav::Pop
    }
}

impl Screen for Scan {
    fn id(&self) -> ScreenId {
        ScreenId::Scan
    }

    fn step(&self, app: &App) -> StepLine {
        let rb = self.rollback(app);
        // Kısa güvenlik cümlesi: adım göstergesi 80 sütuna sığar; "yalnızca okunur" bilgisi
        // açıklama satırında (OKUNUYOR).
        StepLine::flow(2, Safety::NoChangeShort).rollback(rb)
    }

    fn info(&self, app: &App) -> [String; 2] {
        if app.scan.is_none() {
            return [
                "Şu anda hazırlanan bir önizleme yok.".into(),
                "→ Şimdi: [ Geri ] ile dönün. Hiçbir şey değişmedi.".into(),
            ];
        }
        let first = if self.rollback(app) {
            "Geri alınacak kayıtların ŞU ANKİ hali Cloudflare'den okunuyor."
        } else {
            "Alan adlarınız ve kayıtları Cloudflare'den OKUNUYOR. Birkaç saniye sürebilir."
        };
        [
            first.into(),
            "→ Şimdi: bekleyin. [ Durdur ] güvenlidir: hiçbir şey değişmez, geri dönersiniz."
                .into(),
        ]
    }

    fn buttons(&self, app: &App) -> Vec<ButtonSpec> {
        if app.scan.is_none() {
            return vec![ButtonSpec::new("back", "Geri").primary()];
        }
        vec![ButtonSpec::new("stop", "Durdur").primary()]
    }

    fn key_hint(&self, app: &App) -> Option<String> {
        app.scan.as_ref().map(|_| {
            " Esc ya da Durdur: taramayı bırakır (hiçbir şey değişmez) · F1 yardım".to_string()
        })
    }

    fn on_show(&mut self, app: &mut App) -> Nav {
        if let Some(s) = &app.scan {
            if let Some(r) = &s.rollback_of {
                self.run_id = Some(r.clone());
            }
            if !s.profile.is_empty() {
                self.profile = Some(s.profile.clone());
            }
        }
        // Yardım açıkken bitmiş olabilir.
        if app.scan.is_none() && app.plan.is_some() {
            return Nav::Replace(Target::Preview);
        }
        // Yardım açıkken hatayla bitti: hata kutusu (neden + [ Tekrar dene ]) şimdi açılır.
        if app.scan.is_none() {
            if let Some(e) = app.scan_error.take() {
                return self.error_modal(&e);
            }
        }
        Nav::Stay
    }

    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap) {
        let theme = theme_of(app);
        let g = theme.g;
        let Some(s) = &app.scan else {
            let inner = panel::render(f, area, &theme, hits, 0, &Panel::new("Önizleme"));
            empty::render(
                f,
                inner,
                &theme,
                hits,
                0,
                "Şu anda hazırlanan bir önizleme yok (durdurulmuş ya da bitmiş olabilir). [ Geri ] ile dönebilirsiniz. Hiçbir şey değişmedi.",
                &[],
            );
            return;
        };
        let rb = self.rollback(app);
        // Kural sayısı (geri almada yok): sağ üstte "4 kural".
        let n_rules = if rb {
            0
        } else {
            app.job.as_ref().map(|j| j.job.rules.len()).unwrap_or(0)
        };
        let multi = n_rules > 1;
        let tall = f.area().height >= 30;
        let gauge_h: u16 = if tall { 3 } else { 1 };
        let [top, recent_r] =
            Layout::vertical([Constraint::Length(gauge_h + 4), Constraint::Fill(1)]).areas(area);
        let mut p = Panel::new("Okunuyor");
        let right = format!("{n_rules} kural · kapsamların birleşimi");
        if multi {
            p = p.right(Line::styled(right.clone(), theme.dim()));
        }
        let inner = panel::render(f, top, &theme, hits, 0, &p);
        let mut y = inner.y;
        match s.total {
            Some(total) => gauge::block(
                f,
                Rect::new(inner.x, y, inner.width, gauge_h),
                &theme,
                s.done,
                total,
                if rb {
                    "kayıt okundu"
                } else {
                    "alan adı okundu"
                },
            ),
            None => {
                f.buffer_mut().set_line(
                    inner.x,
                    y,
                    &Line::raw(if rb {
                        format!("{} geri alınacak kayıtlar hazırlanıyor", g.ellipsis)
                    } else {
                        format!("{} alan adları listeleniyor", g.ellipsis)
                    }),
                    inner.width,
                );
            }
        }
        y += gauge_h;
        let count = if rb {
            match s.total {
                Some(t) => format!("Şu anki hali okunan kayıt: {} / {t}", s.done),
                None => format!("Şu anki hali okunan kayıt: {}", s.done),
            }
        } else if multi {
            format!("Şimdiye kadar en az bir kuralın uyduğu: {}", s.matched)
        } else {
            format!("Şimdiye kadar koşulu sağlayan: {}", s.matched)
        };
        f.buffer_mut()
            .set_line(inner.x, y, &Line::raw(count), inner.width);
        y += 1;
        if let Some(m) = &s.last_message {
            f.buffer_mut().set_line(
                inner.x,
                y,
                &Line::styled(format!("{} {m}", g.info), theme.warn()),
                inner.width,
            );
        }
        // --- Son okunanlar (en yenisi altta)
        let rin = panel::render(
            f,
            recent_r,
            &theme,
            hits,
            0,
            &Panel::new("Son okunanlar").right(Line::styled(
                format!("{} okundu", s.recent.len().max(s.done)),
                theme.dim(),
            )),
        );
        if s.recent.is_empty() {
            f.buffer_mut().set_line(
                rin.x,
                rin.y,
                &Line::styled(
                    if rb {
                        "(henüz kayıt okunmadı)"
                    } else {
                        "(henüz alan adı okunmadı)"
                    },
                    theme.dim(),
                ),
                rin.width,
            );
            return;
        }
        let (yes, no) = if rb {
            ("geri alınacak", "dokunulmayacak")
        } else if multi {
            ("en az bir kural uydu", "hiçbir kural uymadı")
        } else {
            ("koşul sağlandı", "koşul sağlanmadı")
        };
        let room = rin.height as usize;
        let skip = s.recent.len().saturating_sub(room);
        for (i, (zone, matched)) in s.recent.iter().skip(skip).enumerate() {
            let (gl, txt, st) = if *matched {
                (g.ok, yes, theme.base())
            } else {
                (g.mid, no, theme.dim())
            };
            f.buffer_mut().set_line(
                rin.x,
                rin.y + i as u16,
                &Line::from(vec![
                    Span::raw(format!("{gl} ")),
                    Span::styled(format!("{}{txt}", pad(zone, if rb { 40 } else { 18 })), st),
                ]),
                rin.width,
            );
        }
    }

    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav {
        match act {
            Action::Press(ButtonId("stop")) | Action::Back => self.stop(app),
            Action::Press(ButtonId("back")) => Nav::Pop,
            Action::ModalAnswer {
                modal: "error",
                button: ButtonId("retry"),
            } => self.retry(app),
            Action::Tick => {
                if app.scan.is_none() && app.plan.is_some() {
                    Nav::Replace(Target::Preview)
                } else {
                    Nav::Stay
                }
            }
            Action::FocusEnter { .. } => Nav::Ignored,
            _ => Nav::Ignored,
        }
    }

    fn on_bg(&mut self, msg: &BgMsg, app: &mut App) -> Nav {
        match msg {
            BgMsg::PlanBuilt { result, .. } => match result {
                Ok(_) if app.plan.is_some() => Nav::Replace(Target::Preview),
                Ok(_) => Nav::Stay,
                Err(e) => {
                    app.scan_error = None; // gösterildi
                    self.error_modal(e)
                }
            },
            BgMsg::RollbackBuilt { result, run_id, .. } => {
                self.run_id = Some(run_id.clone());
                match result {
                    Ok(_) if app.plan.is_some() => Nav::Replace(Target::Preview),
                    Ok(_) => Nav::Stay,
                    Err(e) => {
                        app.scan_error = None;
                        self.error_modal(e)
                    }
                }
            }
            BgMsg::Progress {
                p: Progress::Message(m),
                ..
            } => {
                app.set_info(m.clone());
                Nav::Stay
            }
            _ => Nav::Stay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::ScanState;
    use crate::tui::plan_view::tests::sample_plan;
    use crate::tui::testkit::*;
    use crossterm::event::KeyCode;

    fn scanning() -> crate::tui::shell::Tui {
        let mut t = test_tui();
        t.app.scan = Some(ScanState {
            title: "dmarc-standart @ ornek".into(),
            ..Default::default()
        });
        push(&mut t, Target::Scan(ScanPurpose::Plan));
        t
    }

    #[test]
    fn scan_renders_progress_and_recent() {
        let mut t = scanning();
        assert_invariants(&mut t);
        let b0 = render(&mut t, 80, 24);
        let s = text(&b0);
        assert!(s.contains("… alan adları listeleniyor"), "{s}");
        assert!(row(&b0, 1).contains("Hiçbir şey değişmez"), "{s}");
        assert!(s.contains("OKUNUYOR"), "{s}");
        assert!(
            s.contains("╭ Okunuyor") && s.contains("╭ Son okunanlar"),
            "{s}"
        );
        let g = t.app.gen();
        bg(
            &mut t,
            BgMsg::Progress {
                gen: g,
                p: Progress::ZoneScanned {
                    zone: "alpha.com.tr".into(),
                    done: 1,
                    total: 66,
                    matched: true,
                },
            },
        );
        bg(
            &mut t,
            BgMsg::Progress {
                gen: g,
                p: Progress::ZoneScanned {
                    zone: "akdeniz.org".into(),
                    done: 2,
                    total: 66,
                    matched: false,
                },
            },
        );
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(s.contains("2 / 66 alan adı okundu"), "{s}");
        assert!(row(&b, 1).contains("● Önizle"), "adım göstergesi: {s}");
        assert!(s.contains("Şimdiye kadar koşulu sağlayan: 1"), "{s}");
        assert!(s.contains("✓ alpha.com.tr      koşul sağlandı"), "{s}");
        assert!(s.contains("· akdeniz.org       koşul sağlanmadı"), "{s}");
        assert!(row(&b, 22).contains("[ Durdur ]"), "{s}");
        // 120x40: blok gösterge 3 satır, panik yok
        let s = text(&render(&mut t, 120, 40));
        assert!(s.contains("2 / 66 alan adı okundu"), "{s}");
        // Message olayi mesaj satirina
        bg(
            &mut t,
            BgMsg::Progress {
                gen: g,
                p: Progress::Message("yavaş yanıt".into()),
            },
        );
        assert!(text(&render(&mut t, 80, 24)).contains("• yavaş yanıt"));
    }

    #[test]
    fn multi_rule_scan_shows_rule_count() {
        let mut t = test_tui();
        t.app.job = Some(crate::tui::app::LoadedJob {
            job: crate::tui::plan_view::tests::rules_job(),
            path: None,
            dirty: false,
        });
        t.app.scan = Some(ScanState {
            title: "ip-ve-spf @ ornek".into(),
            total: Some(4),
            done: 2,
            matched: 1,
            recent: vec![("alpha.com.tr".into(), true), ("delta.org".into(), false)].into(),
            ..Default::default()
        });
        push(&mut t, Target::Scan(ScanPurpose::Plan));
        assert_invariants(&mut t);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("4 kural · kapsamların birleşimi"), "{s}");
        assert!(
            s.contains("Şimdiye kadar en az bir kuralın uyduğu: 1"),
            "{s}"
        );
        assert!(
            s.contains("✓ alpha.com.tr      en az bir kural uydu"),
            "{s}"
        );
        assert!(s.contains("delta.org         hiçbir kural uymadı"), "{s}");
        assert!(s.contains("2 / 4 alan adı okundu"), "{s}");
        let _ = render(&mut t, 120, 40);
    }

    #[test]
    fn scan_cancel_returns_and_invalidates() {
        let mut t = scanning();
        let g = t.app.gen();
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        assert!(t.app.scan.is_none());
        assert!(t.app.gen() > g);
        assert!(t
            .app
            .status
            .as_ref()
            .unwrap()
            .text
            .contains("Hiçbir şey değişmedi"));
        // gec gelen sonuc yok sayilir: onizleme acilmaz
        bg(
            &mut t,
            BgMsg::PlanBuilt {
                gen: g,
                result: Ok(sample_plan()),
            },
        );
        assert!(t.app.plan.is_none());
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        // Durdur dugmesi fareyle
        let mut t = scanning();
        assert!(crate::tui::screens::preview::tests::click_last(
            &mut t,
            "[ Durdur ]"
        ));
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
    }

    #[test]
    fn error_while_help_open_shows_box_after_help() {
        let mut t = scanning();
        key(&mut t, crossterm::event::KeyCode::F(1));
        assert_eq!(t.top_id(), Some(ScreenId::Help));
        let g = t.app.gen();
        bg(
            &mut t,
            BgMsg::PlanBuilt {
                gen: g,
                result: Err("HTTP 403: Authentication error".into()),
            },
        );
        key(&mut t, crossterm::event::KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Scan));
        assert_eq!(t.modal_id(), Some("error"), "hata kutusu kaybolmamali");
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("HTTP 403") && s.contains("Tekrar dene"), "{s}");
    }

    #[test]
    fn scan_done_opens_preview_and_error_shows_box() {
        let mut t = scanning();
        let g = t.app.gen();
        bg(
            &mut t,
            BgMsg::PlanBuilt {
                gen: g,
                result: Ok(sample_plan()),
            },
        );
        assert_eq!(t.top_id(), Some(ScreenId::Preview));
        assert_eq!(t.stack.len(), 2, "P0 yerini P1'e birakir");
        // hata: W-HATA, Kapat = geri
        let mut t = scanning();
        let g = t.app.gen();
        bg(
            &mut t,
            BgMsg::PlanBuilt {
                gen: g,
                result: Err("HTTP 403: yetkisiz\nayrinti".into()),
            },
        );
        assert_eq!(t.modal_id(), Some("error"));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Önizleme hazırlanamadı") && s.contains("HTTP 403"),
            "{s}"
        );
        assert!(s.contains("Hiçbir şey değişmedi"), "{s}");
        assert!(crate::tui::screens::preview::tests::click_last(
            &mut t,
            "[ Kapat ]"
        ));
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        // Tekrar dene: token yok → baslatilamaz, geri doner
        let mut t = scanning();
        let g = t.app.gen();
        bg(
            &mut t,
            BgMsg::PlanBuilt {
                gen: g,
                result: Err("zaman asimi".into()),
            },
        );
        assert!(crate::tui::screens::preview::tests::click_last(
            &mut t,
            "[ Tekrar dene ]"
        ));
        assert!(t.modal.is_none());
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
    }

    #[test]
    fn rollback_scan_texts_and_empty_state() {
        let mut t = test_tui();
        t.app.scan = Some(ScanState {
            title: "r işleminin geri alınması".into(),
            rollback_of: Some("r".into()),
            last_message: Some("Bu işlem yarım kalmış: …".into()),
            ..Default::default()
        });
        push(&mut t, Target::Scan(ScanPurpose::Rollback));
        assert_invariants(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            row(&b, 1).contains("GERİ ALMA") && row(&b, 1).contains("Hiçbir şey değişmez"),
            "{s}"
        );
        assert!(s.contains("ŞU ANKİ hali"), "{s}");
        assert!(s.contains("yarım kalmış"), "{s}");
        // tarama yok: bos durum + Geri
        let mut t = test_tui();
        push(&mut t, Target::Scan(ScanPurpose::Plan));
        assert_invariants(&mut t);
        assert!(text(&render(&mut t, 80, 24)).contains("hazırlanan bir önizleme yok"));
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
    }
}
