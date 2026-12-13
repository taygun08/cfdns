//! Shell: ekran yigini + pencere + ortak cerceve cizimi + olay dagitimi + global tuslar.
//!
//! Kurallar (spesifikasyon §7.4 "Shell kurallari"):
//! - `Nav::Ignored`: varsayilan uygulanir (Back→Pop, Activate→birincil dugme, FocusNext→dugme cubugu).
//! - `Pop/Home/Quit` oncesi yigindaki ekranlarin `unsaved()`'i sorulur → W-KAYIT.
//! - `blocks_back` doluysa Back/Pop/Home uygulanmaz, metin mesaj satirina.
//! - Hesap gerektiren `Target` `app.profile` yoksa `AccountPicker{then}` ile sarilir (tek hesap
//!   varsa otomatik secilir).
//! - Global tuslar (F1, `?`, Ctrl+C, Ctrl+S, harf kisayollari) ekrana gitmeden burada cozulur;
//!   harf kisayolu yalniz o harfi tasiyan GORUNUR ve ETKIN bir dugme varsa calisir.

use std::path::PathBuf;

use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;

use super::action::{
    keymap, Action, EditorStart, FilePurpose, ListSpec, ModalKind, ModalResult, Nav, Target,
};
use super::app::{slug, App, BgMsg, VerifyState};
use super::hit::{ButtonId, HitMap, HitTarget, ScrollId};
use super::modals::file::spec as file_spec;
use super::screen::{ButtonSpec, Modal, Safety, Screen, ScreenId, FLOW_STEPS};
use super::screens::{make_modal, make_screen};
use super::text::truncate;
use super::theme::{asciify_buffer, detect_no_color, Theme, Tok};
use super::widgets::{badge, button_bar, message, width_of};

/// En kucuk kullanilabilir pencere.
pub const MIN_W: u16 = 80;
pub const MIN_H: u16 = 24;

/// Uyari seridi "Göster" dugmesi.
pub const STRIP_SHOW: ButtonId = ButtonId("strip.show");

/// Odak bolgesi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// Ekranin icerigi (ekran kendi alan odagini yonetir).
    Content,
    /// Dugme cubugu (indeks).
    Bar(usize),
    /// Katlanmis uyari seridindeki `[ Göster ]`.
    Strip,
}

pub struct Tui {
    pub app: App,
    pub stack: Vec<Box<dyn Screen>>,
    pub modal: Option<Box<dyn Modal>>,
    pub hits: HitMap,
    pub focus: Focus,
    no_color: bool,
    /// Fare: basili (Down) bas-birak hedefi.
    pressed: Option<HitTarget>,
    /// Fare: son Down tiklamasi (arada baska olay yoksa ikinci tik = repeat).
    last_click: Option<HitTarget>,
    /// Son cizimdeki pencere boyutu.
    size: (u16, u16),
    /// W-KAYIT acikken asil gezinme ("Kaydet" yolu icin).
    unsaved_then: Option<Nav>,
    /// Son cizimde serit katlanmis miydi (≥2 uyari)?
    strip_collapsed: bool,
    /// Son kullanici olayi basladiginda `app.status_seq` (ekran degisince, bu olaydan ONCE
    /// yazilmis bilgi mesajlari silinir: eski ekranin mesaji yeni ekranda kalmaz).
    seq_at_event: u64,
}

impl Tui {
    /// Baslangic yigini: hic hesap yoksa K1; aksi halde M (+ `--job` verildiyse I1).
    pub fn new(app: App, startup_job: Option<PathBuf>) -> Self {
        let mut t = Tui {
            app,
            stack: vec![],
            modal: None,
            hits: HitMap::default(),
            focus: Focus::Content,
            no_color: detect_no_color(),
            pressed: None,
            last_click: None,
            size: (MIN_W, MIN_H),
            unsaved_then: None,
            strip_collapsed: false,
            seq_at_event: 0,
        };
        if t.app.config.accounts.is_empty() {
            t.push_raw(make_screen(Target::Welcome));
        } else {
            t.push_raw(make_screen(Target::Menu));
            if let Some(p) = startup_job {
                t.push_raw(make_screen(Target::Jobs { select: Some(p) }));
            }
        }
        t
    }

    pub fn theme(&self) -> Theme {
        Theme::new(self.app.ascii, !self.no_color)
    }

    pub fn top_id(&self) -> Option<ScreenId> {
        self.stack.last().map(|s| s.id())
    }

    pub fn modal_id(&self) -> Option<&'static str> {
        self.modal.as_ref().map(|m| m.id())
    }

    pub fn is_small(&self) -> bool {
        self.size.0 < MIN_W || self.size.1 < MIN_H
    }

    fn buttons(&self) -> Vec<ButtonSpec> {
        self.stack
            .last()
            .map(|s| s.buttons(&self.app))
            .unwrap_or_default()
    }

    fn in_text(&self) -> bool {
        match &self.modal {
            Some(m) => m.focus_in_text(),
            None => {
                self.focus == Focus::Content && self.stack.last().is_some_and(|s| s.focus_in_text())
            }
        }
    }

    /// Kaydedilmemis is adi (yigindaki ekranlar, sonra kirli `app.job`).
    pub fn unsaved_name(&self) -> Option<String> {
        self.stack
            .iter()
            .rev()
            .find_map(|s| s.unsaved(&self.app))
            .or_else(|| {
                self.app
                    .job
                    .as_ref()
                    .filter(|j| j.dirty)
                    .map(|j| j.job.name.clone())
            })
    }

    // ------------------------------------------------------------------ cizim

    pub fn draw(&mut self, f: &mut Frame) {
        let area = f.area();
        self.size = (area.width, area.height);
        self.hits.clear();
        if self.is_small() {
            draw_small_with(f, area, self.app.apply_running(), self.app.quit_after_apply);
            return;
        }
        self.app.content_focused = self.modal.is_some() || self.focus == Focus::Content;
        self.app.modal_open = self.modal.is_some();
        let theme = self.theme();
        let h = area.height;
        let row = |y: u16| Rect::new(area.x, area.y + y, area.width, 1);
        self.draw_top(f, row(0), &theme);
        self.draw_step(f, row(1), &theme);
        self.draw_info(f, Rect::new(area.x, area.y + 2, area.width, 2), &theme);
        // Uyari seridi yalniz uyari varken cizilir; yoksa satir icerige verilir.
        let strip = self.draw_strip(f, row(4), &theme);
        let top = 4 + u16::from(strip);
        // Uzun mesaj (hata/uyari) kesilmesin: iki satira sarilir, icerik bir satir kisalir.
        let idle = self.stack.last().and_then(|s| s.idle_message(&self.app));
        let msg_rows = message::lines(
            &theme,
            self.app.status.as_ref(),
            idle.as_deref(),
            area.width,
            2,
        )
        .len()
        .clamp(1, 2) as u16;
        let content = Rect::new(
            area.x,
            area.y + top,
            area.width,
            h.saturating_sub(top + 2 + msg_rows),
        );
        {
            let Tui {
                app, stack, hits, ..
            } = self;
            if let Some(s) = stack.last_mut() {
                s.render(f, content, app, hits);
            }
        }
        // mesaj satiri (+ sagda soluk baglam)
        let msg_area = Rect::new(area.x, area.y + h - 2 - msg_rows, area.width, msg_rows);
        message::render(
            f,
            msg_area,
            &theme,
            self.app.status.as_ref(),
            idle.as_deref(),
        );
        if let Some(ctx) = self.stack.last().and_then(|s| s.context(&self.app)) {
            draw_context(f, msg_area, &theme, &ctx);
        }
        // dugme cubugu
        let buttons = self.buttons();
        if let Focus::Bar(i) = self.focus {
            if i >= buttons.len() {
                self.focus = if buttons.is_empty() {
                    Focus::Content
                } else {
                    Focus::Bar(buttons.len() - 1)
                };
            }
        }
        let bar_focus = match self.focus {
            Focus::Bar(i) if self.modal.is_none() => Some(i),
            _ => None,
        };
        let pressed = match self.pressed {
            Some(HitTarget::Button(b)) => Some(b),
            _ => None,
        };
        button_bar::render(
            f,
            row(h - 2),
            &theme,
            &mut self.hits,
            0,
            &buttons,
            bar_focus,
            pressed,
        );
        // tus ipucu
        let hint = if self.in_text() {
            " Yazı alanındasınız · Tab sonraki alan · Esc geri · Ctrl+U alanı temizle".to_string()
        } else {
            self.stack
                .last()
                .and_then(|s| s.key_hint(&self.app))
                .unwrap_or_else(|| {
                    " ↑↓ hareket · Enter seç · Space işaretle · Tab sonraki · Esc geri · F1 yardım"
                        .into()
                })
        };
        f.buffer_mut().set_line(
            area.x,
            area.y + h - 1,
            &hint_line(&theme, &hint),
            area.width,
        );
        // pencere
        {
            let Tui {
                app, modal, hits, ..
            } = self;
            if let Some(m) = modal {
                m.render(f, area, app, hits);
            }
        }
        if self.app.ascii {
            asciify_buffer(f.buffer_mut());
        }
    }

    fn account_text(&self) -> String {
        let app = &self.app;
        let g = self.theme().g;
        let Some(p) = &app.profile else {
            return if app.config.accounts.is_empty() {
                "Hesap: (henüz yok)".into()
            } else {
                "Hesap: (seçilmedi)".into()
            };
        };
        let st = match app.verify.get(p) {
            Some(VerifyState::Pending) => format!("{} deneniyor", g.ellipsis),
            Some(VerifyState::Ok(s)) if crate::cf::is_active_status(s) => {
                format!("{} bağlı", g.ok)
            }
            Some(VerifyState::Ok(_)) => format!("{} etkin değil", g.warn),
            Some(VerifyState::Failed(_)) => {
                let missing = app
                    .config
                    .accounts
                    .get(p)
                    .map(|pr| pr.auth_source(p).starts_with("eksik"))
                    .unwrap_or(false);
                if missing {
                    format!("{} token yok", g.err)
                } else {
                    format!("{} bağlanamadı", g.err)
                }
            }
            None => format!("{} test edilmedi", g.mid),
        };
        format!("Hesap: {p} {st}")
    }

    fn draw_top(&mut self, f: &mut Frame, r: Rect, theme: &Theme) {
        let acc = self.account_text();
        let (name, star) = match self.unsaved_name() {
            Some(n) => (n, " *"),
            None => match &self.app.job {
                Some(j) => (j.job.name.clone(), ""),
                None => ("-".to_string(), ""),
            },
        };
        let g = theme.g;
        // ` cfdns ` rozeti + ` Toplu DNS Aracı │ Hesap: … │ İş: …`
        let badge = badge::badge(theme, "cfdns", Tok::BadgeInfo);
        let sep = format!(" {} ", g.vline);
        let help = "F1 Yardım";
        let show_help = r.width >= 100;
        let fixed = |base: &str| {
            width_of(&badge.content)
                + width_of(base)
                + 2 * width_of(&sep)
                + width_of(&acc)
                + if show_help { width_of(help) + 2 } else { 0 }
        };
        // Yer darsa once " Toplu DNS Aracı" duser (rozet kalir), sonra is adi kisalir.
        let job_full = 4 + width_of(&name) + width_of(star);
        let base = if fixed(" Toplu DNS Aracı") + job_full <= r.width {
            " Toplu DNS Aracı"
        } else {
            ""
        };
        let room = r.width.saturating_sub(fixed(base)) as usize;
        // `*` her zaman gorunur; is adi gerekirse kisaltilir.
        let name_max = room.saturating_sub(4 + star.len()).clamp(3, 40);
        let job = format!("İş: {}{star}", truncate(&name, name_max));
        let head_w = width_of(&badge.content) + width_of(base) + width_of(&sep);
        let aw = width_of(&acc);
        let (acc_head, acc_state) = match acc.split_once(' ') {
            Some((a, rest)) if acc.starts_with("Hesap:") => match rest.split_once(' ') {
                Some((name, st)) => (format!("{a} {name} "), st.to_string()),
                None => (acc.clone(), String::new()),
            },
            _ => (acc.clone(), String::new()),
        };
        let st_style = if acc_state.starts_with(g.ok) {
            theme.ok()
        } else if acc_state.starts_with(g.err) {
            theme.danger()
        } else if acc_state.starts_with(g.warn) {
            theme.warn()
        } else {
            theme.dim()
        };
        let line = Line::from(vec![
            badge,
            Span::styled(base, theme.bold()),
            Span::styled(sep.clone(), theme.dim()),
            Span::raw(acc_head),
            Span::styled(acc_state, st_style),
            Span::styled(sep, theme.dim()),
            Span::raw(job),
        ]);
        f.buffer_mut().set_line(r.x, r.y, &line, r.width);
        if show_help {
            let hw = width_of(help);
            f.buffer_mut().set_span(
                r.x + r.width - hw - 1,
                r.y,
                &Span::styled(help, theme.dim()),
                hw,
            );
        }
        let ar = Rect::new(r.x + head_w, r.y, aw.min(r.width.saturating_sub(head_w)), 1);
        self.hits
            .push(ar, 0, HitTarget::TopAccount, !self.app.apply_running());
    }

    fn draw_step(&mut self, f: &mut Frame, r: Rect, theme: &Theme) {
        let Some(s) = self.stack.last() else { return };
        let step = s.step(&self.app);
        let g = theme.g;
        let mut spans: Vec<Span> = vec![Span::raw(" ")];
        let mut x = r.x + 1;
        if step.safety == Safety::Changes {
            let b = badge::badge(theme, "DEĞİŞİKLİK MODU", Tok::BadgeDanger);
            x += width_of(&b.content) + 1;
            spans.push(b);
            spans.push(Span::raw(" "));
        }
        if step.rollback {
            let t = format!("{} GERİ ALMA {} ", g.rollback, g.mid);
            x += width_of(&t);
            spans.push(Span::styled(t, theme.bold()));
        }
        for (i, (c, _)) in step.crumbs.iter().enumerate() {
            let w = width_of(c);
            self.hits
                .add(Rect::new(x, r.y, w, 1), 0, HitTarget::Crumb(i));
            spans.push(Span::styled(c.clone(), theme.base()));
            let sep = format!(" {} ", g.sep);
            x += w + width_of(&sep);
            spans.push(Span::styled(sep, theme.dim()));
        }
        let used = x.saturating_sub(r.x);
        // Akis ekrani: gorsel adim gostergesi sigarsa onu yaz (guvenlik cumlesi kisalabilir).
        let flow = step
            .flow
            .filter(|_| step.crumbs.is_empty())
            .map(|n| flow_spans(theme, n));
        let fits = |w: u16, saf: &str| used + w + 3 + width_of(saf) <= r.width;
        let short_safety = |full: &Safety| match full {
            Safety::NoChange => Some(Safety::NoChangeShort.text()),
            Safety::Changes => Some("Kayıtları DEĞİŞTİRİR".to_string()),
            _ => None,
        };
        let mut safety = step.safety.text();
        let mut loc_spans: Option<Vec<Span>> = None;
        if let Some(fs) = flow {
            // +1: gostergeden sonra iki bosluk
            let fw: u16 = fs.iter().map(|s| width_of(&s.content)).sum::<u16>() + 1;
            if fits(fw, &safety) {
                loc_spans = Some(fs);
            } else if let Some(short) = short_safety(&step.safety).filter(|s| fits(fw, s)) {
                safety = short;
                loc_spans = Some(fs);
            }
        }
        let is_flow = loc_spans.is_some();
        let loc_spans = match loc_spans {
            Some(v) => v,
            None => {
                // Guvenlik cumlesi HER ZAMAN gorunur: sigmazsa once kisa bicim, sonra konum
                // kisaltilir.
                if !fits(width_of(&step.location), &safety) {
                    if let Some(short) = short_safety(&step.safety) {
                        safety = short;
                    }
                }
                let mut location = step.location.clone();
                if !fits(width_of(&location), &safety) {
                    let room = r.width.saturating_sub(used + 3 + width_of(&safety)) as usize;
                    location = truncate(&location, room.max(1));
                }
                vec![Span::styled(location, theme.bold())]
            }
        };
        let gap = if is_flow { "  " } else { " " };
        spans.extend(loc_spans);
        spans.push(Span::styled(format!("{gap}{} ", g.mid), theme.dim()));
        spans.push(Span::styled(
            safety,
            if step.safety == Safety::Changes {
                theme.danger()
            } else {
                theme.base()
            },
        ));
        f.buffer_mut()
            .set_line(r.x, r.y, &Line::from(spans), r.width);
    }

    fn draw_info(&self, f: &mut Frame, r: Rect, theme: &Theme) {
        let Some(s) = self.stack.last() else { return };
        let [a, b] = s.info(&self.app);
        f.buffer_mut().set_line(
            r.x,
            r.y,
            &Line::from(vec![
                Span::raw(" "),
                Span::styled(theme.g.info, theme.tok(Tok::Accent)),
                Span::raw(format!(" {a}")),
            ]),
            r.width,
        );
        if r.height > 1 {
            f.buffer_mut()
                .set_line(r.x, r.y + 1, &Line::raw(format!(" {b}")), r.width);
        }
    }

    /// Serit uyarilari: Core globalleri + ekranin `warnings()`'i. Her biri simgeyle baslar.
    pub fn warnings(&self) -> Vec<String> {
        let g = self.theme().g;
        let mut v = vec![];
        if let Some(b) = crate::cf::api_base_override() {
            v.push(format!("TEST SUNUCUSU: istekler {b} adresine gidiyor"));
        }
        if self.app.token_inactive().is_some() {
            v.push("Token etkin değil: önizleme ve uygulama başarısız olur".into());
        }
        if let Some((a, b)) = self.app.job_mismatch() {
            v.push(format!(
                "Bu iş '{a}' hesabı için yazılmış; seçili hesap '{b}'"
            ));
        }
        if let Some(s) = self.stack.last() {
            // Guvenlik uyarilari (TEST SUNUCUSU, token, hesap) varken yalniz bilgi amacli
            // "↺ GERİ ALMA" satiri sayilmaz (adim satirinda zaten yazar): asil uyari katlanmaz.
            let global = !v.is_empty();
            v.extend(
                s.warnings(&self.app)
                    .into_iter()
                    .filter(|w| !(global && (w.starts_with('↺') || w.starts_with(g.rollback)))),
            );
        }
        v.into_iter()
            .map(|w| {
                if w.starts_with(g.warn)
                    || w.starts_with(g.rollback)
                    || w.starts_with('⚠')
                    || w.starts_with('↺')
                {
                    w
                } else {
                    format!("{} {w}", g.warn)
                }
            })
            .collect()
    }

    /// Uyari seridi; donus: cizildi mi (uyari yoksa satir icerige verilir).
    fn draw_strip(&mut self, f: &mut Frame, r: Rect, theme: &Theme) -> bool {
        let w = self.warnings();
        self.strip_collapsed = w.len() >= 2;
        match w.len() {
            0 => {}
            1 => {
                let t = format!(" {}", w[0]);
                let pad = (r.width as usize).saturating_sub(t.chars().count());
                f.buffer_mut().set_span(
                    r.x,
                    r.y,
                    &Span::styled(format!("{t}{}", " ".repeat(pad)), theme.strip()),
                    r.width,
                );
            }
            n => {
                // Ilk (en onemli: TEST SUNUCUSU, token, hesap uyusmazligi) uyari her zaman
                // gorunur; kalanlar `[ Göster ]` ile pencerede.
                let tail = format!(" · +{} uyarı daha ", n - 1);
                let btn_w = width_of("[ Göster ]") + 1;
                let room = r.width.saturating_sub(width_of(&tail) + btn_w + 1) as usize;
                let t = format!(" {}", truncate(&w[0], room.saturating_sub(1)));
                let t = format!("{t}{tail}");
                let tw = width_of(&t);
                f.buffer_mut().set_span(
                    r.x,
                    r.y,
                    &Span::styled(
                        format!("{t}{}", " ".repeat(r.width as usize)),
                        theme.strip(),
                    ),
                    r.width,
                );
                button_bar::render_inline(
                    f,
                    r.x + tw,
                    r.y,
                    r.width.saturating_sub(tw),
                    theme,
                    &mut self.hits,
                    0,
                    STRIP_SHOW,
                    "Göster",
                    self.focus == Focus::Strip,
                    true,
                );
            }
        }
        if !self.strip_collapsed && self.focus == Focus::Strip {
            self.focus = Focus::Content;
        }
        !w.is_empty()
    }

    // ------------------------------------------------------------------ olaylar

    /// Terminal olayi. Donus: yeniden cizim gerekli mi?
    pub fn on_event(&mut self, ev: Event) -> bool {
        match ev {
            Event::Key(k) => {
                self.on_key(k);
                true
            }
            Event::Mouse(m) => self.on_mouse(m),
            Event::Paste(s) => {
                self.on_paste(&s);
                true
            }
            Event::Resize(w, h) => {
                self.size = (w, h);
                true
            }
            _ => false,
        }
    }

    pub fn on_key(&mut self, k: KeyEvent) {
        if k.kind != KeyEventKind::Press {
            return;
        }
        self.last_click = None;
        self.seq_at_event = self.app.status_seq;
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && matches!(k.code, KeyCode::Char('c') | KeyCode::Char('C')) {
            self.ctrl_c();
            return;
        }
        if self.is_small() {
            return; // X0: yalniz Ctrl+C
        }
        self.app.clear_sticky_status();
        if self.modal.is_some() {
            let in_text = self.in_text();
            let act = match keymap(&k, in_text) {
                Some(a) => a,
                None => Action::Input(k),
            };
            self.modal_action(act);
            return;
        }
        let in_text = self.in_text();
        if k.code == KeyCode::F(1) || (!in_text && k.code == KeyCode::Char('?')) {
            self.open_help();
            return;
        }
        if ctrl && matches!(k.code, KeyCode::Char('s') | KeyCode::Char('S')) {
            self.shortcut('S');
            return;
        }
        if let Some(act) = keymap(&k, in_text) {
            self.dispatch(act);
            return;
        }
        if let KeyCode::Char(c) = k.code {
            let alt = k.modifiers.contains(KeyModifiers::ALT);
            if ctrl {
                return;
            }
            // Formda metin alani olmayan bir oge (secenek, kutu) odaktayken yazilan harfler
            // kisayol SAYILMAZ: ekran onlari ilgili metin alanina yonlendirir (ornek: K3'te
            // "Ortam değişkeninden" secenegindeyken yazilan ad, ortam degiskeni alanina gider;
            // 'S' sessizce [ Kaydet ]'e basmaz).
            let captured = !in_text
                && !alt
                && self.focus == Focus::Content
                && self.stack.last().is_some_and(|s| s.captures_typing());
            if captured {
                self.send_to_screen(Action::Input(k));
                return;
            }
            if (!in_text || alt) && self.shortcut(c) {
                return;
            }
            // Dugmesi olmayan karakter: ekrana ham tus (ornek: menude 1-6). Odak dugme
            // cubugundayken ekranin (gorunmeyen) metin alanina yazilmaz.
            let hidden_text = self.focus != Focus::Content
                && self.stack.last().is_some_and(|s| s.focus_in_text());
            if !in_text && !alt && !hidden_text {
                self.send_to_screen(Action::Input(k));
            }
        }
    }

    /// Ekranin kenar/satir ici dugmeleri (`Screen::inline_buttons`).
    fn inline_buttons(&self) -> Vec<ButtonSpec> {
        self.stack
            .last()
            .map(|s| s.inline_buttons(&self.app))
            .unwrap_or_default()
    }

    /// Harf kisayolu: gorunur dugmelerden (`buttons() ∪ inline_buttons()`) `key`'i eslesen.
    /// Donus: bir dugme eslesti mi?
    fn shortcut(&mut self, c: char) -> bool {
        let c = c.to_ascii_uppercase();
        let mut all = self.buttons();
        all.extend(self.inline_buttons());
        let Some(b) = all.iter().find(|b| b.key == Some(c)) else {
            return false;
        };
        if b.enabled {
            if !self.buttons().iter().any(|x| x.id == b.id) {
                // Kenar dugmesi icerige aittir: eylem ekrana icerik odagiyla gider.
                self.focus = Focus::Content;
            }
            self.send_to_screen(Action::Press(b.id));
        } else {
            self.app.set_warn(b.disabled_reason.clone());
        }
        true
    }

    fn open_help(&mut self) {
        match self.top_id() {
            Some(ScreenId::Help) => self.apply_nav(Nav::Pop, true),
            Some(id) => self.push_target(Target::Help { for_screen: id }),
            None => {}
        }
    }

    /// Ctrl+C: uygulama suruyorsa W-UYGCIKIS (ikinci Ctrl+C zorla), aksi halde cikis akisi.
    pub fn ctrl_c(&mut self) {
        if self.app.quit_after_apply || self.modal_id() == Some("apply_quit") {
            self.app.force_quit();
            return;
        }
        if self.is_small() && self.app.apply_running() {
            // X0'da pencere cizilemez: ilk Ctrl+C dogrudan GUVENLI durdurma + cikis baslatir
            // (ekrandaki metin degisir); zorla cikis ancak ikinci Ctrl+C ile.
            self.modal = None;
            self.app.cancel_apply_and_quit();
            return;
        }
        self.modal = None;
        self.request_quit();
    }

    /// Cikis akisi: W-UYGCIKIS / W-KAYIT / W-CIKIS.
    pub fn request_quit(&mut self) {
        if self.app.quit_after_apply {
            self.app.force_quit();
        } else if self.app.apply_running() {
            self.open_modal(ModalKind::ApplyQuit);
        } else if let Some(job) = self.unsaved_name() {
            self.open_modal(ModalKind::Unsaved {
                job,
                then: Box::new(Nav::Quit),
            });
        } else {
            self.open_modal(ModalKind::Quit);
        }
    }

    /// Ekran/pencere eylemi (odak bolgesine gore).
    pub fn dispatch(&mut self, act: Action) {
        if self.modal.is_some() {
            self.modal_action(act);
            return;
        }
        match self.focus {
            Focus::Content => self.send_to_screen(act),
            Focus::Bar(i) => self.bar_action(i, act),
            Focus::Strip => match act {
                Action::Activate | Action::Toggle => self.show_warnings(),
                Action::FocusNext => self.enter_content(false),
                Action::FocusPrev => {
                    let n = self.buttons().len();
                    self.focus = if n > 0 {
                        Focus::Bar(n - 1)
                    } else {
                        Focus::Content
                    };
                }
                other => {
                    self.focus = Focus::Content;
                    self.send_to_screen(other)
                }
            },
        }
    }

    fn bar_action(&mut self, i: usize, act: Action) {
        let n = self.buttons().len();
        match act {
            Action::Left => {
                self.focus = Focus::Bar(if i == 0 { n.saturating_sub(1) } else { i - 1 })
            }
            Action::Right => self.focus = Focus::Bar(if i + 1 >= n { 0 } else { i + 1 }),
            Action::Activate | Action::Toggle => {
                if let Some(b) = self.buttons().get(i) {
                    let id = b.id;
                    self.press_button(id);
                }
            }
            Action::FocusNext => {
                if i + 1 < n {
                    self.focus = Focus::Bar(i + 1);
                } else if self.strip_collapsed {
                    self.focus = Focus::Strip;
                } else {
                    self.enter_content(false);
                }
            }
            Action::FocusPrev => {
                if i > 0 {
                    self.focus = Focus::Bar(i - 1);
                } else {
                    self.enter_content(true);
                }
            }
            Action::Up
            | Action::Down
            | Action::PageUp
            | Action::PageDown
            | Action::Home
            | Action::End => {
                self.focus = Focus::Content;
                self.send_to_screen(act);
            }
            other => self.send_to_screen(other),
        }
    }

    /// Odagi icerige verir; ekran odaklanacak icerik yoksa (`Ignored`) cubukta kalir.
    fn enter_content(&mut self, from_end: bool) {
        let nav = self.with_top(|s, app| s.on_action(&Action::FocusEnter { from_end }, app));
        match nav {
            Some(Nav::Ignored) | None => {
                let n = self.buttons().len();
                self.focus = if n == 0 {
                    Focus::Content
                } else if from_end {
                    Focus::Bar(n - 1)
                } else {
                    Focus::Bar(self.primary_index().unwrap_or(0))
                };
            }
            Some(nav) => {
                self.focus = Focus::Content;
                self.apply_nav(nav, true);
            }
        }
    }

    fn primary_index(&self) -> Option<usize> {
        self.buttons().iter().position(|b| b.primary)
    }

    fn with_top<R>(&mut self, f: impl FnOnce(&mut Box<dyn Screen>, &mut App) -> R) -> Option<R> {
        let Tui { app, stack, .. } = self;
        stack.last_mut().map(|s| f(s, app))
    }

    /// Eylemi ustteki ekrana verir; `Ignored` ise varsayilan davranis.
    pub fn send_to_screen(&mut self, act: Action) {
        let Some(nav) = self.with_top(|s, app| s.on_action(&act, app)) else {
            return;
        };
        match nav {
            Nav::Ignored => self.default_action(act),
            nav => self.apply_nav(nav, true),
        }
    }

    fn default_action(&mut self, act: Action) {
        match act {
            Action::Back => self.apply_nav(Nav::Pop, true),
            Action::Activate => {
                let b = self.buttons();
                if let Some(p) = b.iter().find(|b| b.primary).or(b.first()) {
                    let id = p.id;
                    self.press_button(id);
                }
            }
            Action::FocusNext => {
                if !self.buttons().is_empty() {
                    self.focus = Focus::Bar(0);
                }
            }
            Action::FocusPrev => {
                let n = self.buttons().len();
                if self.strip_collapsed {
                    // Shift+Tab sirasi Tab'in tersi: icerik → serit [ Göster ] → dugmeler.
                    self.focus = Focus::Strip;
                } else if n > 0 {
                    self.focus = Focus::Bar(n - 1);
                }
            }
            _ => {}
        }
    }

    /// Dugmeye bas: devre disiysa mesaj satirina neden yazilir.
    pub fn press_button(&mut self, id: ButtonId) {
        let buttons = self.buttons();
        match buttons.iter().find(|b| b.id == id) {
            Some(b) if !b.enabled => self.app.set_warn(b.disabled_reason.clone()),
            Some(_) => self.send_to_screen(Action::Press(id)),
            None => {}
        }
    }

    fn show_warnings(&mut self) {
        let items = self.warnings();
        self.open_modal(ModalKind::List(ListSpec {
            title: format!("{} uyarı", items.len()),
            items,
        }));
    }

    // ------------------------------------------------------------------ pencere

    pub fn open_modal(&mut self, k: ModalKind) {
        if let ModalKind::Unsaved { then, .. } = &k {
            self.unsaved_then = Some((**then).clone());
        }
        self.modal = Some(make_modal(k));
    }

    fn modal_action(&mut self, act: Action) {
        let Tui { app, modal, .. } = self;
        let Some(m) = modal else { return };
        let id = m.id();
        let r = m.on_action(&act, app);
        match r {
            ModalResult::Stay => {}
            ModalResult::Close => self.modal = None,
            ModalResult::Answer(b) => {
                self.modal = None;
                if id == "unsaved" && b == ButtonId("save") {
                    self.unsaved_save();
                } else {
                    self.send_to_screen(Action::ModalAnswer {
                        modal: id,
                        button: b,
                    });
                }
            }
            ModalResult::CloseThen(nav) => {
                self.modal = None;
                self.apply_nav(nav, false);
            }
        }
    }

    /// W-KAYIT "Kaydet": taslaklari `app.job`'a yaz, kaydet (yol yoksa W-DOSYA), sonra gezin.
    fn unsaved_save(&mut self) {
        let then = self.unsaved_then.take().unwrap_or(Nav::Stay);
        {
            let Tui { app, stack, .. } = self;
            for s in stack.iter_mut() {
                s.commit_draft(app);
            }
        }
        let draft_errs: usize = self.stack.iter().map(|s| s.draft_errors(&self.app)).sum();
        let (path, name, invalid) = match &self.app.job {
            None => {
                self.apply_nav(then, false);
                return;
            }
            Some(j) => (
                j.path.clone(),
                j.job.name.clone(),
                j.job.issues().len() + draft_errs,
            ),
        };
        // Geçersiz taslak işin KENDİ dosyasının üzerine asla yazılmaz (dosya açılamaz hale
        // gelirdi): *.taslak.toml adıyla ayrı kaydedilir ya da Vazgeç ile düzenlemeye dönülür.
        if invalid > 0 {
            self.app.set_warn(format!(
                "İş geçersiz ({invalid} sorun): kendi dosyasının üzerine yazılmaz. Taslak olarak ayrı kaydedin ya da Vazgeç ile düzeltmeye dönün."
            ));
            self.open_modal(ModalKind::File(file_spec(
                FilePurpose::SaveJob,
                format!("jobs/{}.taslak.toml", slug(&name)),
                Some(then),
            )));
            return;
        }
        match path {
            Some(p) => match self.app.save_job(&p) {
                Ok(()) => self.apply_nav(then, false),
                Err(e) => self.app.set_error(e),
            },
            None => self.open_modal(ModalKind::File(file_spec(
                FilePurpose::SaveJob,
                format!("jobs/{}.toml", slug(&name)),
                Some(then),
            ))),
        }
    }

    // ------------------------------------------------------------------ gezinme

    fn push_raw(&mut self, s: Box<dyn Screen>) {
        self.stack.push(s);
        self.after_top_change();
    }

    /// Yeni tepe ekran: `on_show` + odak baslangici.
    fn after_top_change(&mut self) {
        self.focus = Focus::Content;
        self.pressed = None;
        self.last_click = None;
        // Onceki ekranin bilgi/basari mesaji yeni ekranda kalmasin (bu olayda yazilan mesaj
        // — ornek "Kaydedildi" ardindan gecis — korunur; uyari/hata zaten bir sonraki tusla gider).
        if self.app.status_seq == self.seq_at_event
            && self.app.status.as_ref().is_some_and(|s| !s.sticky())
        {
            self.app.status = None;
        }
        let nav = self.with_top(|s, app| s.on_show(app));
        self.enter_content(false);
        if let Some(nav) = nav {
            if !matches!(nav, Nav::Stay | Nav::Ignored) {
                self.apply_nav(nav, true);
            }
        }
    }

    /// Hedefi acar (hesap gerektirip hesap yoksa once hesap secici).
    pub fn push_target(&mut self, t: Target) {
        let t = self.wrap_account(t);
        self.push_raw(make_screen(t));
    }

    fn wrap_account(&mut self, t: Target) -> Target {
        if !t.needs_account() || self.app.profile.is_some() {
            return t;
        }
        if self.app.config.accounts.len() == 1 {
            if let Some(n) = self.app.config.accounts.keys().next().cloned() {
                self.app.select_profile(&n);
                return t;
            }
        }
        Target::AccountPicker { then: Box::new(t) }
    }

    /// Gezinmeyi uygular. `checked`: kaydedilmemis is / geri engeli kontrolleri yapilsin mi.
    pub fn apply_nav(&mut self, nav: Nav, checked: bool) {
        match nav {
            Nav::Stay | Nav::Ignored => {}
            Nav::Replace(Target::Editor(EditorStart::EditLoaded { focus }))
                if self.editor_below_top() =>
            {
                // Yiginda zaten bir duzenleyici var (onizleme E1'den acildi): ikinci E1
                // acilmaz; ona donulur. E1 `on_show`'da `app.job`'daki degisikligi ve
                // `app.editor_focus`'u (P1'in sectigi kural/eylem) alir.
                self.app.editor_focus = focus;
                self.apply_nav(Nav::PopTo(ScreenId::Editor), checked);
            }
            Nav::Push(t) => self.push_target(t),
            Nav::Replace(t) => {
                let t = self.wrap_account(t);
                if self.stack.len() > 1 {
                    self.stack.pop();
                } else {
                    self.stack.clear();
                }
                self.push_raw(make_screen(t));
            }
            Nav::Pop => {
                if checked && self.blocked() {
                    return;
                }
                if checked {
                    if let Some(job) = self.stack.last().and_then(|s| s.unsaved(&self.app)) {
                        self.open_modal(ModalKind::Unsaved {
                            job,
                            then: Box::new(Nav::Pop),
                        });
                        return;
                    }
                }
                if self.stack.len() > 1 {
                    self.stack.pop();
                    self.after_top_change();
                } else if self.top_id() != Some(ScreenId::Menu)
                    && !self.app.config.accounts.is_empty()
                {
                    // Kokteki menu disi ekran (ornek: kurulum sonrasi hesaplar): Geri/Esc
                    // ana menuye doner; cikis yalniz ana menude sorulur.
                    self.stack.clear();
                    self.push_raw(make_screen(Target::Menu));
                } else if checked {
                    self.request_quit();
                } else {
                    self.app.should_quit = true;
                }
            }
            Nav::GoTo(t) => {
                let id = t.screen_id();
                if self.top_id().is_some_and(|top| top.same_screen(id)) {
                    // Zaten bu ekrandayiz (ornek: Geçmiş › günlük sekmesinde "Geçmiş"
                    // kirintisi): ekran hedefin basindan acilir.
                    self.apply_nav(Nav::Replace(t), checked);
                } else if self.stack.iter().any(|s| s.id().same_screen(id)) {
                    self.apply_nav(Nav::PopTo(id), checked);
                } else if self.stack.len() == 1
                    && self.top_id() != Some(ScreenId::Menu)
                    && !self.app.config.accounts.is_empty()
                {
                    self.stack.clear();
                    self.stack.push(make_screen(Target::Menu));
                    self.push_target(t);
                } else {
                    self.apply_nav(Nav::Replace(t), checked);
                }
            }
            Nav::PopTo(id) => {
                if checked && self.blocked() {
                    return;
                }
                let pos = self.stack.iter().rposition(|s| s.id().same_screen(id));
                let Some(pos) = pos else { return };
                if checked {
                    let lost = self.stack[pos + 1..]
                        .iter()
                        .rev()
                        .find_map(|s| s.unsaved(&self.app));
                    if let Some(job) = lost {
                        self.open_modal(ModalKind::Unsaved {
                            job,
                            then: Box::new(Nav::PopTo(id)),
                        });
                        return;
                    }
                }
                if pos + 1 < self.stack.len() {
                    self.stack.truncate(pos + 1);
                    self.after_top_change();
                }
            }
            Nav::Home => {
                if checked && self.blocked() {
                    return;
                }
                if checked {
                    if let Some(job) = self.home_lost() {
                        self.open_modal(ModalKind::Unsaved {
                            job,
                            then: Box::new(Nav::Home),
                        });
                        return;
                    }
                }
                self.go_home();
            }
            Nav::HomeThen(t) => {
                if checked && self.blocked() {
                    return;
                }
                if checked {
                    if let Some(job) = self.home_lost() {
                        // Cevaptan sonra hedef yine acilir (Kaydet ya da Kaydetmeden devam et).
                        self.open_modal(ModalKind::Unsaved {
                            job,
                            then: Box::new(Nav::HomeThen(t)),
                        });
                        return;
                    }
                }
                self.go_home();
                if self.modal.is_none() && self.top_id() == Some(ScreenId::Menu) {
                    self.push_target(*t);
                }
            }
            Nav::Modal(k) => self.open_modal(k),
            Nav::Quit => {
                if checked {
                    self.request_quit();
                } else {
                    self.app.should_quit = true;
                }
            }
        }
    }

    /// Ana menuye inince kaybolacak kaydedilmemis is (yigin + kirli `app.job`).
    fn home_lost(&self) -> Option<String> {
        self.stack
            .get(1..)
            .unwrap_or_default()
            .iter()
            .rev()
            .find_map(|s| s.unsaved(&self.app))
            .or_else(|| {
                self.app
                    .job
                    .as_ref()
                    .filter(|j| j.dirty)
                    .map(|j| j.job.name.clone())
            })
    }

    fn go_home(&mut self) {
        self.stack.truncate(1);
        if self.top_id() != Some(ScreenId::Menu) {
            self.stack.clear();
            self.stack.push(make_screen(Target::Menu));
        }
        self.after_top_change();
    }

    /// Tepe ekranin altinda bir duzenleyici (E1) var mi?
    fn editor_below_top(&self) -> bool {
        let n = self.stack.len();
        n >= 2
            && self.stack[..n - 1]
                .iter()
                .any(|s| s.id() == ScreenId::Editor)
    }

    /// `blocks_back` doluysa mesaj satirina yazar, true.
    fn blocked(&mut self) -> bool {
        let msg = self.stack.last().and_then(|s| s.blocks_back(&self.app));
        match msg {
            Some(m) => {
                self.app.set_warn(m);
                true
            }
            None => false,
        }
    }

    // ------------------------------------------------------------------ fare

    /// Fare olayi. Donus: yeniden cizim gerekli mi? (Hareket/surukleme/sag-orta tik: hayir.)
    pub fn on_mouse(&mut self, m: MouseEvent) -> bool {
        if self.is_small() || !self.app.mouse_enabled {
            return false;
        }
        let (x, y) = (m.column, m.row);
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                self.seq_at_event = self.app.status_seq;
                self.app.clear_sticky_status();
                let Some(hit) = self.hits.hit_test(x, y).copied() else {
                    self.last_click = None;
                    self.pressed = None;
                    return true;
                };
                if !hit.enabled {
                    self.last_click = None;
                    match hit.target {
                        HitTarget::Button(b) | HitTarget::Inline(b) if self.modal.is_none() => {
                            let mut all = self.buttons();
                            all.extend(self.inline_buttons());
                            if let Some(s) = all.iter().find(|s| s.id == b) {
                                if !s.disabled_reason.is_empty() {
                                    self.app.set_warn(s.disabled_reason.clone());
                                }
                            }
                        }
                        HitTarget::Field(_) if self.modal.is_none() => {
                            // Soluk (kullanilmayan) alana tik: sessizce baska alana yazilmasin.
                            // Odak metin alanindan cikar; yazilan tuslar hicbir alana gitmez.
                            self.app.set_warn(
                                "Bu alan seçili işlemde kullanılmaz (soluk gösterilir). Yazmak için etkin bir alana tıklayın.",
                            );
                            if self.in_text() {
                                let n = self.buttons().len();
                                self.focus = if n > 0 {
                                    Focus::Bar(self.primary_index().unwrap_or(0))
                                } else {
                                    Focus::Content
                                };
                            }
                        }
                        _ => {}
                    }
                    return true;
                }
                if hit.target.is_press() {
                    self.pressed = Some(hit.target);
                    return true;
                }
                if let HitTarget::ScrollStep { id, lines } = hit.target {
                    // Kaydirma cubugu oku/rayi: tekerlek gibi, hedefli.
                    self.last_click = None;
                    self.dispatch(Action::Scroll {
                        target: Some(id),
                        lines,
                    });
                    return true;
                }
                let repeat = self.last_click == Some(hit.target);
                self.last_click = Some(hit.target);
                self.app.click_col = Some(x.saturating_sub(hit.rect.x));
                let act = Action::Click {
                    target: hit.target,
                    repeat,
                };
                if self.modal.is_some() {
                    self.modal_action(act);
                } else {
                    self.focus = Focus::Content;
                    self.send_to_screen(act);
                }
                true
            }
            MouseEventKind::Up(MouseButton::Left) => {
                let Some(p) = self.pressed.take() else {
                    return false;
                };
                let here = self.hits.hit_test(x, y).map(|h| h.target);
                if here == Some(p) {
                    self.activate_press(p);
                }
                true
            }
            MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
                self.last_click = None;
                let lines = if m.kind == MouseEventKind::ScrollDown {
                    3
                } else {
                    -3
                };
                let target = self.scroll_target(x, y);
                self.dispatch(Action::Scroll { target, lines });
                true
            }
            _ => false,
        }
    }

    fn scroll_target(&self, x: u16, y: u16) -> Option<ScrollId> {
        let top = self.hits.top_layer();
        self.hits
            .iter()
            .filter(|h| h.layer == top)
            .filter(|h| {
                x >= h.rect.x
                    && x < h.rect.x + h.rect.width
                    && y >= h.rect.y
                    && y < h.rect.y + h.rect.height
            })
            .filter_map(|h| match h.target {
                HitTarget::Scroll(s) if h.enabled => Some(s),
                HitTarget::ScrollStep { id, .. } => Some(id),
                HitTarget::Row { list, .. } => Some(ScrollId(list.0)),
                _ => None,
            })
            .next_back()
    }

    fn activate_press(&mut self, t: HitTarget) {
        if self.modal.is_some() {
            match t {
                HitTarget::Button(b) | HitTarget::Inline(b) => self.modal_action(Action::Press(b)),
                HitTarget::Chip { .. } => self.modal_action(Action::Click {
                    target: t,
                    repeat: false,
                }),
                _ => {}
            }
            return;
        }
        match t {
            HitTarget::Chip { .. } => {
                self.focus = Focus::Content;
                self.send_to_screen(Action::Click {
                    target: t,
                    repeat: false,
                });
            }
            HitTarget::Button(b) => self.press_button(b),
            HitTarget::Inline(b) if b == STRIP_SHOW => self.show_warnings(),
            HitTarget::Inline(b) => {
                self.focus = Focus::Content;
                self.send_to_screen(Action::Press(b));
            }
            HitTarget::Crumb(n) => {
                let crumb = self
                    .stack
                    .last()
                    .and_then(|s| s.step(&self.app).crumbs.get(n).cloned());
                if let Some((_, t)) = crumb {
                    match t {
                        Target::Menu => self.apply_nav(Nav::Home, true),
                        // Yiginda varsa ona don; yoksa (ornek: G2'ye menuden gelindi) yerine ac;
                        // tepe ekranin kendisiyse ekran bastan acilir (olu kirinti olmaz).
                        t => self.apply_nav(Nav::GoTo(t), true),
                    }
                }
            }
            HitTarget::TopAccount => {
                if self.app.apply_running() {
                    self.app.set_warn("İşlem sürerken hesap değiştirilemez.");
                } else if !matches!(
                    self.top_id(),
                    Some(ScreenId::Accounts | ScreenId::AccountPicker)
                ) {
                    self.push_target(Target::Accounts);
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ diger

    /// Bracketed paste: metin alani odaktaysa alana; satir sonu asla "gonder" sayilmaz.
    pub fn on_paste(&mut self, s: &str) {
        if self.is_small() {
            return;
        }
        if self.modal.is_some() {
            if self.in_text() {
                self.modal_action(Action::Paste(s.to_string()));
            }
        } else if self.in_text() {
            self.send_to_screen(Action::Paste(s.to_string()));
        }
    }

    /// Arka plan mesaji: once `app.on_bg` (durum + gen filtresi), guncelse tepe ekrana.
    pub fn on_bg(&mut self, msg: BgMsg) {
        if !self.app.on_bg(&msg) {
            return;
        }
        if matches!(msg, BgMsg::Applied { .. })
            && matches!(self.modal_id(), Some("stop_apply" | "apply_quit"))
        {
            // Kullanici karar vermeden uygulama bitti: "durdurulsun mu?" sorusu anlamsiz.
            self.modal = None;
            if !self.app.should_quit {
                self.app.set_info(
                    "Uygulama siz karar vermeden bitti; durdurmaya gerek kalmadı. Sonuç aşağıda.",
                );
            }
        }
        if let Some(nav) = self.with_top(|s, app| s.on_bg(&msg, app)) {
            self.apply_nav(nav, true);
        }
    }

    pub fn on_tick(&mut self) {
        self.app.on_tick();
        if let Some(nav) = self.with_top(|s, app| s.on_action(&Action::Tick, app)) {
            if !matches!(nav, Nav::Ignored) {
                self.apply_nav(nav, true);
            }
        }
    }

    pub fn on_terminate_signal(&mut self) {
        self.app.on_terminate_signal();
    }
}

/// Adim gostergesi: `Adım 2/4  ✓ Hazırla ─ ● Önizle ─ ○ Onay ─ ○ Sonuç`.
/// Bitti `Ok`, simdi `Accent`+BOLD, sirada `Muted` (simge ayrica bilgi tasir).
pub fn flow_spans(t: &Theme, step: u8) -> Vec<Span<'static>> {
    let g = t.g;
    let mut v = vec![Span::styled(format!("Adım {step}/4  "), t.bold())];
    for (i, name) in FLOW_STEPS.iter().enumerate() {
        let n = i as u8 + 1;
        if i > 0 {
            v.push(Span::styled(format!(" {} ", g.hline), t.dim()));
        }
        let (glyph, st) = match n.cmp(&step) {
            std::cmp::Ordering::Less => (g.step_done, t.ok()),
            std::cmp::Ordering::Equal => (g.step_now, t.tok(Tok::Accent)),
            std::cmp::Ordering::Greater => (g.step_next, t.dim()),
        };
        v.push(Span::styled(format!("{glyph} {name}"), st));
    }
    v
}

/// Tus ipucu satiri: segmentler ` · ` ile ayrilir; tus adlari BOLD, aciklamalar `Muted`.
pub fn hint_line(t: &Theme, hint: &str) -> Line<'static> {
    let mut spans: Vec<Span> = vec![];
    let lead = hint.len() - hint.trim_start().len();
    if lead > 0 {
        spans.push(Span::raw(" ".repeat(lead)));
    }
    for (i, seg) in hint.trim_start().split(" · ").enumerate() {
        if i > 0 {
            spans.push(Span::styled(" · ", t.dim()));
        }
        match seg.split_once(' ') {
            Some((k, rest)) if is_key_token(k) => {
                spans.push(Span::styled(k.to_string(), t.bold()));
                spans.push(Span::styled(format!(" {rest}"), t.dim()));
            }
            _ if is_key_token(seg) => spans.push(Span::styled(seg.to_string(), t.bold())),
            _ => spans.push(Span::styled(seg.to_string(), t.dim())),
        }
    }
    Line::from(spans)
}

/// Tus adi mi? (`Enter`, `Esc/Q`, `Ctrl+U`, `↑↓`, `F1`, `1-6`, `PgUp/PgDn`, `/`, `Tab/←→` …)
pub fn is_key_token(s: &str) -> bool {
    const NAMES: [&str; 16] = [
        "Enter",
        "Space",
        "Tab",
        "Esc",
        "Ctrl",
        "Shift",
        "Alt",
        "Home",
        "End",
        "PgUp",
        "PgDn",
        "Del",
        "Backspace",
        "Boşluk",
        "Sil",
        "Fare",
    ];
    !s.is_empty()
        && s.split(['/', '+']).all(|p| {
            p.is_empty()
                || NAMES.contains(&p)
                || p.chars().count() == 1
                || (p.starts_with('F') && p[1..].chars().all(|c| c.is_ascii_digit()))
                || p.chars().all(|c| !c.is_alphabetic())
        })
}

/// Mesaj satirinin sagina soluk baglam (yer yoksa yazilmaz; mesajin ustune yazmaz).
fn draw_context(f: &mut Frame, area: Rect, t: &Theme, ctx: &str) {
    if area.height == 0 {
        return;
    }
    let y = area.y + area.height - 1;
    let w = width_of(ctx);
    if w + 2 > area.width {
        return;
    }
    let x = area.x + area.width - w - 1;
    let buf = f.buffer_mut();
    let free = (x.saturating_sub(1)..area.x + area.width).all(|cx| buf[(cx, y)].symbol() == " ");
    if free {
        buf.set_span(x, y, &Span::styled(ctx.to_string(), t.dim()), w);
    }
}

/// X0 — Pencere cok kucuk; metin uygulama durumuna gore metin (`applying`: uygulama suruyor, `stopping`: guvenli
/// durdurma istendi).
pub fn draw_small_with(f: &mut Frame, area: Rect, applying: bool, stopping: bool) {
    if area.width < 30 || area.height < 6 {
        let t = if stopping {
            "Durduruluyor… Pencereyi büyütün (en az 80x24)"
        } else {
            "Pencereyi büyütün (en az 80x24)"
        };
        f.render_widget(Paragraph::new(t).wrap(Wrap { trim: true }), area);
        return;
    }
    let tail = if stopping {
        " ■ Durduruluyor: süren istekler bitince program kapanacak.\n Yarıda kalan değişiklik olmaz; yapılanlar Geçmiş'ten geri alınabilir.\n Zorla çıkış için tekrar Ctrl+C (önerilmez)."
            .to_string()
    } else if applying {
        " Uygulama arka planda sürüyor; hiçbir şey kaybolmaz.\n Durdurup çıkmak için: Ctrl+C (güvenli durdurur: süren istekler biter, sonra kapanır)."
            .to_string()
    } else {
        " Devam eden bir işlem yok.\n Çıkmak için: Ctrl+C".to_string()
    };
    let text = format!(
        " Pencere çok küçük.\n\n cfdns'in düzgün görünmesi için pencereyi en az {MIN_W} sütun x {MIN_H} satır yapın.\n Şu anki boyut: {} x {}\n\n Pencerenin köşesinden sürükleyerek büyütebilir ya da yazı boyutunu küçültebilirsiniz (Ctrl ve - tuşları).\n\n{tail}",
        area.width, area.height
    );
    f.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::LoadedJob;
    use crate::tui::testkit::*;
    use crossterm::event::{KeyCode, MouseButton, MouseEventKind};

    fn probe(t: &mut Tui) -> std::sync::Arc<std::sync::Mutex<Vec<Action>>> {
        let (p, log) = ProbeScreen::new();
        t.stack.push(Box::new(p));
        t.focus = Focus::Content;
        log
    }

    fn last(log: &std::sync::Arc<std::sync::Mutex<Vec<Action>>>) -> Option<Action> {
        log.lock().unwrap().last().cloned()
    }

    #[test]
    fn small_window_message_no_panic() {
        let mut t = test_tui();
        let b = render(&mut t, 79, 23);
        let s = text(&b);
        assert!(s.contains("Pencere çok küçük"), "{s}");
        assert!(s.contains("79 x 23"), "{s}");
        assert!(t.hits.is_empty(), "X0'da fare hedefi olmamali");
        let b = render(&mut t, 40, 10);
        assert!(text(&b).contains("Pencere çok küçük"));
        let b = render(&mut t, 20, 4);
        assert!(text(&b).contains("Pencereyi büyütün"), "{}", text(&b));
        // X0'da yalniz Ctrl+C islenir
        ch(&mut t, '3');
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        assert!(!mouse(
            &mut t,
            MouseEventKind::Down(MouseButton::Left),
            1,
            1
        ));
        ctrl(&mut t, 'c');
        assert_eq!(t.modal_id(), Some("quit"));
        // Buyuyunce ayni ekran aynen cizilir
        let b = render(&mut t, 80, 24);
        assert!(text(&b).contains("Ana menü"));
    }

    #[test]
    fn menu_renders_and_opens_items() {
        let mut t = test_tui();
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(row(&b, 0).contains("Hesap: ornek"), "{s}");
        assert!(
            row(&b, 1).contains("Ana menü · Bu ekranda hiçbir şey değişmez"),
            "{s}"
        );
        assert!(row(&b, 2).contains("ℹ Cloudflare DNS"), "{s}");
        assert!(s.contains("▶ 1  Yeni iş: kural yaz"), "{s}");
        assert!(s.contains("6  Cloudflare hesapları"), "{s}");
        assert!(
            row(&b, 22).contains("[ Aç ]  [ Yardım (F1) ]  [ Çıkış (Q) ]"),
            "{s}"
        );
        assert!(row(&b, 21).contains("ÖNİZLERSİNİZ"), "{s}");
        for (c, id) in [
            ('2', ScreenId::Jobs),
            ('3', ScreenId::Zones),
            ('4', ScreenId::Records),
            ('5', ScreenId::History),
            ('6', ScreenId::Accounts),
        ] {
            ch(&mut t, c);
            assert_eq!(t.top_id(), Some(id));
            key(&mut t, KeyCode::Esc);
            assert_eq!(t.top_id(), Some(ScreenId::Menu));
        }
        key(&mut t, KeyCode::Home);
        key(&mut t, KeyCode::Down);
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.top_id(), Some(ScreenId::Jobs));
        key(&mut t, KeyCode::Esc);
        assert!(click_label(&mut t, "Alan adlarım"));
        assert_eq!(t.top_id(), Some(ScreenId::Zones));
        key(&mut t, KeyCode::Esc);
        // Q / Esc → W-CIKIS; Vazgec varsayilan
        ch(&mut t, 'q');
        assert_eq!(t.modal_id(), Some("quit"));
        key(&mut t, KeyCode::Enter);
        assert!(t.modal.is_none() && !t.app.should_quit);
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.modal_id(), Some("quit"));
        assert!(click_label(&mut t, "[ Çık ]"));
        assert!(t.app.should_quit);
    }

    #[test]
    fn menu_without_profile_warns_and_wraps_with_picker() {
        let mut app = test_app();
        app.config
            .accounts
            .insert("musteri-x".into(), Default::default());
        let mut t = Tui::new(app, None);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Hesap: (seçilmedi)"), "{s}");
        assert!(s.contains("Önce bir hesap seçin (6)"), "{s}");
        // Yalnız hesap isteyen seçeneklerde (1, 3, 4); Kayıtlı işlerim ve Geçmiş hesap istemez.
        assert_eq!(s.matches("Önce bir hesap seçin").count(), 3, "{s}");
        ch(&mut t, '3');
        assert_eq!(t.top_id(), Some(ScreenId::AccountPicker));
        key(&mut t, KeyCode::Esc);
        ch(&mut t, '2'); // I1 hesap istemez
        assert_eq!(t.top_id(), Some(ScreenId::Jobs));
    }

    #[tokio::test]
    async fn single_account_is_auto_selected_for_account_targets() {
        let mut t = Tui::new(test_app(), None);
        assert!(t.app.profile.is_none());
        ch(&mut t, '3');
        assert_eq!(t.top_id(), Some(ScreenId::Zones));
        assert_eq!(t.app.profile.as_deref(), Some("ornek"));
    }

    #[test]
    fn no_accounts_opens_welcome() {
        let mut app = test_app();
        app.config.accounts.clear();
        let mut t = Tui::new(app, None);
        assert_eq!(t.top_id(), Some(ScreenId::Welcome));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Hesap: (henüz yok)"), "{s}");
        let t2 = Tui::new(test_app(), Some("jobs/x.toml".into()));
        assert_eq!(
            t2.stack.iter().map(|s| s.id()).collect::<Vec<_>>(),
            vec![ScreenId::Menu, ScreenId::Jobs]
        );
    }

    #[test]
    fn invariants_hold_for_all_screens_and_none_is_placeholder() {
        let mut t = test_tui();
        assert_invariants(&mut t);
        let targets = vec![
            Target::Help {
                for_screen: ScreenId::Menu,
            },
            Target::Welcome,
            Target::TokenGuide,
            Target::AccountForm {
                edit: None,
                onboarding: true,
            },
            Target::VerifyResult {
                profile: "ornek".into(),
                onboarding: false,
            },
            Target::Accounts,
            Target::AccountPicker {
                then: Box::new(Target::Zones),
            },
            Target::CfAccounts {
                pick_for_job: false,
            },
            Target::Zones,
            Target::Records {
                prefill: Default::default(),
            },
            Target::Jobs { select: None },
            Target::Editor(EditorStart::EditLoaded { focus: None }),
            Target::Editor(EditorStart::New {
                start: crate::tui::action::StartPoint::Dmarc,
                prefill: Default::default(),
            }),
            Target::Scan(crate::tui::action::ScanPurpose::Rollback),
            Target::Preview,
            Target::Detail { item: 0 },
            Target::ConfirmApply,
            Target::Applying,
            Target::Result,
            Target::History {
                select_run: None,
                log_tab: true,
            },
            Target::History {
                select_run: None,
                log_tab: false,
            },
            Target::RunDetail {
                run_id: "r1".into(),
            },
        ];
        // Eski yer tutucu ekranin metni (artik hicbir ekranda olmamali).
        let placeholder = ["Bu ekran", "hazırlanıyor"].join(" ");
        for tg in targets {
            let id = tg.screen_id();
            push(&mut t, tg);
            assert!(t.top_id().unwrap().same_screen(id), "{id:?}");
            assert_invariants(&mut t);
            let s = text(&render(&mut t, 80, 24));
            assert!(
                !s.contains(&placeholder),
                "{id:?} yer tutucu kalmamali\n{s}"
            );
            // Gercek ekranlarda Esc ekrana ozgudur (K1: cikis sorusu, dolu form: W-SOR ...);
            // degismezlerden sonra ana menuye don.
            t.modal = None;
            t.apply_nav(Nav::Home, false);
            assert_eq!(t.top_id(), Some(ScreenId::Menu), "{id:?}");
        }
        // Changes guvenligi: O1 adim satirinda DEGISIKLIK MODU
        push(&mut t, Target::ConfirmApply);
        let b = render(&mut t, 80, 24);
        assert!(row(&b, 1).contains("DEĞİŞİKLİK MODU"), "{}", row(&b, 1));
        assert!(row(&b, 1).contains("DEĞİŞTİRİR"));
    }

    #[test]
    fn group_modals_are_real_and_close() {
        let mut t = test_tui();
        for (k, title) in [
            (ModalKind::StopApply, "Uygulama durdurulsun mu?"),
            (ModalKind::RollbackStart { run_id: "r".into() }, "r"),
            (
                ModalKind::Mismatch {
                    job_account: "a".into(),
                    selected: "b".into(),
                    then: Box::new(Nav::Stay),
                },
                "Hesap uyuşmazlığı",
            ),
        ] {
            t.apply_nav(Nav::Modal(k), true);
            let s = text(&render(&mut t, 80, 24));
            assert!(
                !s.contains(&["Bu pencere", "hazırlanıyor"].join(" ")),
                "{s}"
            );
            assert!(s.contains(title), "{title}\n{s}");
            key(&mut t, KeyCode::Esc);
            assert!(t.modal.is_none(), "Esc pencereyi kapatmali\n{s}");
            assert_eq!(t.top_id(), Some(ScreenId::Menu));
        }
    }

    #[test]
    fn home_then_opens_target_over_menu_and_edit_reuses_editor() {
        let mut t = test_tui();
        push(&mut t, Target::Accounts);
        t.apply_nav(Nav::HomeThen(Box::new(Target::Zones)), true);
        assert_eq!(
            t.stack.iter().map(|s| s.id()).collect::<Vec<_>>(),
            vec![ScreenId::Menu, ScreenId::Zones]
        );
        // Onizleme E1'den acildiysa "İşi düzenle" ikinci E1 acmaz; odak E1'e iletilir.
        let mut t = test_tui();
        t.app.job = Some(LoadedJob {
            job: crate::tui::templates::job(
                crate::tui::action::StartPoint::Dmarc,
                "ornek",
                &Default::default(),
            ),
            path: None,
            dirty: false,
        });
        push(
            &mut t,
            Target::Editor(EditorStart::EditLoaded { focus: None }),
        );
        push(&mut t, Target::Preview);
        t.apply_nav(
            Nav::Replace(Target::Editor(EditorStart::EditLoaded {
                focus: Some(crate::tui::action::EditorFocus {
                    rule: 0,
                    action: Some(0),
                }),
            })),
            true,
        );
        let editors = t
            .stack
            .iter()
            .filter(|s| s.id() == ScreenId::Editor)
            .count();
        assert_eq!(editors, 1);
        assert_eq!(t.top_id(), Some(ScreenId::Editor));
        assert!(t.app.editor_focus.is_none(), "E1 odağı aldı");
    }

    #[test]
    fn unsaved_discard_drops_dirty_job_and_star() {
        let mut t = test_tui();
        t.app.job = Some(LoadedJob {
            job: crate::tui::templates::job(
                crate::tui::action::StartPoint::Dmarc,
                "ornek",
                &Default::default(),
            ),
            path: None,
            dirty: true,
        });
        push(&mut t, Target::Accounts);
        t.apply_nav(Nav::Home, true);
        assert_eq!(t.modal_id(), Some("unsaved"));
        assert!(click_label(&mut t, "[ Kaydetmeden devam et ]"));
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        assert!(t.app.job.is_none());
        assert!(t.unsaved_name().is_none());
        let s = text(&render(&mut t, 80, 24));
        assert!(!row(&render(&mut t, 80, 24), 0).contains('*'), "{s}");
    }

    #[test]
    fn crumb_to_screen_not_in_stack_replaces() {
        let mut t = test_tui();
        push(
            &mut t,
            Target::RunDetail {
                run_id: "r1".into(),
            },
        );
        let b = render(&mut t, 80, 24);
        let crumbs = t.stack.last().unwrap().step(&t.app).crumbs;
        if let Some(i) = crumbs
            .iter()
            .position(|(_, tg)| tg.screen_id() == ScreenId::History)
        {
            assert!(find(&b, &crumbs[i].0).is_some());
            t.activate_press(HitTarget::Crumb(i));
            assert_eq!(t.top_id(), Some(ScreenId::History));
            assert_eq!(t.stack.len(), 2);
        }
    }

    #[test]
    fn changes_safety_shortens_but_stays_visible() {
        let mut t = test_tui();
        push(&mut t, Target::Applying);
        let b = render(&mut t, 80, 24);
        assert!(row(&b, 1).contains("DEĞİŞTİRİR"), "{}", row(&b, 1));
    }

    #[test]
    fn modal_layer_blocks_underlying_and_outside_clicks() {
        let mut t = test_tui();
        ch(&mut t, 'q');
        let b = render(&mut t, 80, 24);
        let (x, y) = find(&b, "[ Aç ]").expect("alttaki dugme gorunur (soluk)");
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), x + 2, y);
        mouse(&mut t, MouseEventKind::Up(MouseButton::Left), x + 2, y);
        assert_eq!(t.modal_id(), Some("quit"), "pencere disi tik yok sayilmali");
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), 0, 0);
        assert_eq!(t.modal_id(), Some("quit"));
        assert!(click_label(&mut t, "[ Vazgeç ]"));
        assert!(t.modal.is_none() && !t.app.should_quit);
    }

    #[test]
    fn press_release_semantics() {
        let mut t = test_tui();
        let b = render(&mut t, 80, 24);
        let (x, y) = find(&b, "Kayıtlı işlerim").unwrap();
        // Bas, baska yerde birak: iptal
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), x, y);
        mouse(&mut t, MouseEventKind::Up(MouseButton::Left), 70, 0);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        // Bas, ayni hedefte birak: ac
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), x, y);
        mouse(&mut t, MouseEventKind::Up(MouseButton::Left), x, y);
        assert_eq!(t.top_id(), Some(ScreenId::Jobs));
        // Hareket/surukleme yeniden cizim istemez
        assert!(!mouse(&mut t, MouseEventKind::Moved, 3, 3));
        assert!(!mouse(
            &mut t,
            MouseEventKind::Down(MouseButton::Right),
            3,
            3
        ));
        // Kirinti: "Ana menü" → Home
        assert!(click_label(&mut t, "Ana menü"));
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        // Ust cubuk hesap → H1
        assert!(click_label(&mut t, "Hesap: ornek"));
        assert_eq!(t.top_id(), Some(ScreenId::Accounts));
    }

    #[test]
    fn repeat_click_wheel_and_paste() {
        let mut t = test_tui();
        let log = probe(&mut t);
        let b = render(&mut t, 80, 24);
        let (_, y) = find(&b, "satır 1").unwrap();
        let x = 2;
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), x, y);
        mouse(&mut t, MouseEventKind::Up(MouseButton::Left), x, y);
        assert!(matches!(
            last(&log),
            Some(Action::Click {
                repeat: false,
                target: HitTarget::Row { index: 1, .. }
            })
        ));
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), x, y);
        assert!(matches!(
            last(&log),
            Some(Action::Click { repeat: true, .. })
        ));
        // Arada tus: tekrar sayilmaz
        key(&mut t, KeyCode::Down);
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), x, y);
        assert!(matches!(
            last(&log),
            Some(Action::Click { repeat: false, .. })
        ));
        // Alan tiklamasi: sutun app.click_col'da
        let (_, fy) = find(&b, "[ alan ]").unwrap();
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), 5, fy);
        assert!(matches!(
            last(&log),
            Some(Action::Click {
                target: HitTarget::Field(_),
                ..
            })
        ));
        assert_eq!(t.app.click_col, Some(5));
        // Tekerlek: satirin listesi
        mouse(&mut t, MouseEventKind::ScrollDown, 2, y - 1);
        match last(&log) {
            Some(Action::Scroll { target, lines }) => {
                assert_eq!(target, Some(ScrollId("probe.list")));
                assert_eq!(lines, 3);
            }
            other => panic!("{other:?}"),
        }
        // Yapistirma: yalniz metin alani odaktayken; satir sonu gonder sayilmaz
        t.on_paste("abc\n");
        assert!(!matches!(last(&log), Some(Action::Paste(_))));
        // ProbeScreen'i metin kipine al
        t.stack.pop();
        let (mut p, log) = ProbeScreen::new();
        p.in_text = true;
        t.stack.push(Box::new(p));
        t.focus = Focus::Content;
        t.on_paste("abc\ndef\n");
        assert!(matches!(last(&log), Some(Action::Paste(s)) if s == "abc\ndef\n"));
        assert!(!log
            .lock()
            .unwrap()
            .iter()
            .any(|a| matches!(a, Action::Activate)));
        // Metin alanindayken harfler metne gider (kisayol kapali), '?' de
        ch(&mut t, 'd');
        assert!(matches!(last(&log), Some(Action::Input(_))));
        ch(&mut t, '?');
        assert!(t.top_id() != Some(ScreenId::Help));
    }

    #[test]
    fn shortcuts_focus_and_disabled_buttons() {
        let mut t = test_tui();
        let log = probe(&mut t);
        let _ = render(&mut t, 80, 24);
        // Devre disi dugmenin kisayolu: neden mesaj satirina
        ch(&mut t, 'd');
        assert_eq!(t.app.status.as_ref().unwrap().text, "Önce seçin");
        assert!(!matches!(last(&log), Some(Action::Press(_))));
        // Dugmesi olmayan harf: ekrana ham tus (gizli kisayol yok)
        ch(&mut t, 'x');
        assert!(matches!(last(&log), Some(Action::Input(_))));
        // Enter (icerik Ignored) → birincil dugme
        key(&mut t, KeyCode::Enter);
        assert!(matches!(last(&log), Some(Action::Press(ButtonId("ok")))));
        // Tab (icerik Ignored) → dugme cubugu; ←→ gezinir; Enter basar
        key(&mut t, KeyCode::Tab);
        assert_eq!(t.focus, Focus::Bar(0));
        key(&mut t, KeyCode::Right);
        key(&mut t, KeyCode::Right);
        assert_eq!(t.focus, Focus::Bar(2));
        let b = render(&mut t, 80, 24);
        let (gx, _) = find(&b, "[ Geri ]").unwrap();
        assert!(b[(gx, 22)]
            .modifier
            .contains(ratatui::style::Modifier::REVERSED));
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.top_id(), Some(ScreenId::Menu), "Geri → Pop");
        // F1 / ? yardim acar, ikinci F1 kapatir
        ch(&mut t, '?');
        assert_eq!(t.top_id(), Some(ScreenId::Help));
        key(&mut t, KeyCode::F(1));
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
    }

    #[test]
    fn blocks_back_and_unsaved_pop() {
        let mut t = test_tui();
        let (mut p, _log) = ProbeScreen::new();
        p.blocks = Some("Uygulama sürüyor — durdurmak için [ Güvenli durdur ].".into());
        t.stack.push(Box::new(p));
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.stack.len(), 2);
        assert!(t
            .app
            .status
            .as_ref()
            .unwrap()
            .text
            .contains("Uygulama sürüyor"));
        t.apply_nav(Nav::Home, true);
        assert_eq!(t.stack.len(), 2, "Home da engellenmeli");
        t.stack.pop();
        let (mut p, _log) = ProbeScreen::new();
        p.unsaved = Some("taslak".into());
        t.stack.push(Box::new(p));
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.modal_id(), Some("unsaved"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Kaydetmeden devam et"), "{s}");
        key(&mut t, KeyCode::Esc); // Duzenlemeye don
        assert!(t.modal.is_none());
        assert_eq!(t.stack.len(), 2);
        key(&mut t, KeyCode::Esc);
        assert!(click_label(&mut t, "Kaydetmeden devam et"));
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
    }

    #[test]
    fn ctrl_c_asks_when_apply_running() {
        let mut t = test_tui();
        t.app.set_apply_running_for_test(true);
        ctrl(&mut t, 'c');
        assert!(!t.app.should_quit);
        assert_eq!(t.modal_id(), Some("apply_quit"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Güvenli durdur ve çık"), "{s}");
        // Varsayilan: Uygulamaya don
        key(&mut t, KeyCode::Enter);
        assert!(t.modal.is_none() && !t.app.should_quit);
        ctrl(&mut t, 'c');
        assert!(click_label(&mut t, "Güvenli durdur ve çık"));
        assert!(t.app.quit_after_apply && !t.app.should_quit);
        // Iptal istendikten sonra ikinci Ctrl+C zorla cikar
        ctrl(&mut t, 'c');
        assert!(t.app.should_quit);

        // Pencere acikken tekrar Ctrl+C zorla cikar
        let mut t2 = test_tui();
        t2.app.set_apply_running_for_test(true);
        ctrl(&mut t2, 'c');
        ctrl(&mut t2, 'c');
        assert!(t2.app.should_quit);

        // Uygulama yokken Ctrl+C: W-CIKIS
        let mut t3 = test_tui();
        ctrl(&mut t3, 'c');
        assert_eq!(t3.modal_id(), Some("quit"));
        assert!(!t3.app.should_quit);
        // SIGTERM: uygulama yoksa cikis
        t3.on_terminate_signal();
        assert!(t3.app.should_quit);
    }

    #[test]
    fn unsaved_job_asks_before_quit_and_saves() {
        let dir = tempfile::tempdir().unwrap();
        let mut t = test_tui();
        let job = crate::tui::app::rollback_job("dmarc-standart", "r", "ornek", None);
        t.app.job = Some(LoadedJob {
            job,
            path: Some(dir.path().join("jobs").join("dmarc.toml")),
            dirty: true,
        });
        let b = render(&mut t, 80, 24);
        let top = row(&b, 0);
        assert!(
            top.contains("İş: dmarc") && top.trim_end().ends_with(" *"),
            "{top}"
        );
        ctrl(&mut t, 'c');
        assert_eq!(t.modal_id(), Some("unsaved"));
        let s = text(&render(&mut t, 80, 24));
        assert!(
            s.contains("Kaydet ve çık") && s.contains("Kaydetmeden çık"),
            "{s}"
        );
        key(&mut t, KeyCode::Esc);
        assert!(t.modal.is_none() && !t.app.should_quit);
        ctrl(&mut t, 'c');
        assert!(click_label(&mut t, "Kaydet ve çık"));
        assert!(t.app.should_quit);
        assert!(dir.path().join("jobs").join("dmarc.toml").exists());

        // Yolsuz kirli is: Kaydet → W-DOSYA
        let mut t2 = test_tui();
        t2.app.job = Some(LoadedJob {
            job: crate::tui::app::rollback_job("yeni", "r", "ornek", None),
            path: None,
            dirty: true,
        });
        ctrl(&mut t2, 'c');
        assert!(click_label(&mut t2, "Kaydet ve çık"));
        assert_eq!(t2.modal_id(), Some("file"));
        let s = text(&render(&mut t2, 80, 24));
        assert!(
            s.contains("İş tanımını kaydet") && s.contains("jobs/yeni.toml"),
            "{s}"
        );
        key(&mut t2, KeyCode::Esc);
        assert!(t2.modal.is_none() && !t2.app.should_quit);
        // Kaydetmeden cik
        ctrl(&mut t2, 'c');
        assert!(click_label(&mut t2, "Kaydetmeden çık"));
        assert!(t2.app.should_quit);
    }

    #[test]
    fn quit_dialog_arrows_keep_safe_button_and_explain() {
        let mut t = test_tui();
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.modal_id(), Some("quit"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Kaydedilmemiş bir şey yok"), "{s}");
        // Menü alışkanlığı: ↓ + Enter programı KAPATMAZ (odak Vazgeç'te kalır).
        key(&mut t, KeyCode::Down);
        key(&mut t, KeyCode::Enter);
        assert!(!t.app.should_quit);
        assert!(t.modal.is_none());
    }

    #[test]
    fn home_then_opens_target_after_unsaved_answer() {
        let mut t = test_tui();
        t.app.job = Some(LoadedJob {
            job: crate::tui::templates::job(
                crate::tui::action::StartPoint::Dmarc,
                "ornek",
                &Default::default(),
            ),
            path: None,
            dirty: true,
        });
        push(&mut t, Target::Accounts);
        t.apply_nav(Nav::HomeThen(Box::new(Target::Zones)), true);
        assert_eq!(t.modal_id(), Some("unsaved"));
        assert!(click_label(&mut t, "[ Kaydetmeden devam et ]"));
        assert_eq!(
            t.stack.iter().map(|s| s.id()).collect::<Vec<_>>(),
            vec![ScreenId::Menu, ScreenId::Zones]
        );
    }

    #[test]
    fn crumb_of_current_screen_is_not_dead() {
        let mut t = test_tui();
        push(
            &mut t,
            Target::History {
                select_run: None,
                log_tab: true,
            },
        );
        let b = render(&mut t, 80, 24);
        assert!(
            row(&b, 1).contains("Tüm değişiklik günlüğü"),
            "{}",
            row(&b, 1)
        );
        let crumbs = t.stack.last().unwrap().step(&t.app).crumbs;
        let i = crumbs
            .iter()
            .position(|(c, _)| c == "Geçmiş")
            .expect("Geçmiş kırıntısı");
        t.activate_press(HitTarget::Crumb(i));
        let b = render(&mut t, 80, 24);
        assert!(
            !row(&b, 1).contains("Tüm değişiklik günlüğü"),
            "{}",
            row(&b, 1)
        );
        assert_eq!(t.stack.len(), 2);
    }

    #[test]
    fn disabled_field_click_warns_and_stops_typing_into_other_field() {
        let mut t = test_tui();
        // ProbeScreen: metin alani odakta
        let (mut p, log2) = ProbeScreen::new();
        p.in_text = true;
        t.stack.push(Box::new(p));
        render(&mut t, 80, 24);
        t.hits.push(
            Rect::new(40, 10, 10, 1),
            0,
            HitTarget::Field(crate::tui::hit::FieldId("pasif")),
            false,
        );
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), 42, 10);
        assert!(
            t.app
                .status
                .as_ref()
                .is_some_and(|s| s.text.contains("kullanılmaz")),
            "{:?}",
            t.app.status
        );
        assert!(!t.in_text(), "odak metin alanından çıkmalı");
        log2.lock().unwrap().clear();
        ch(&mut t, '2');
        ch(&mut t, '0');
        assert!(
            !log2
                .lock()
                .unwrap()
                .iter()
                .any(|a| matches!(a, Action::Input(_))),
            "yazılanlar görünmeyen metin alanına gitmemeli"
        );
    }

    #[test]
    fn old_info_message_is_cleared_on_screen_change() {
        let mut t = test_tui();
        push(&mut t, Target::Accounts);
        t.app
            .set_info("Etiket kaybı olan ilk satıra gidildi; ayrıntı aşağıdaki panelde.");
        // Sonraki kullanıcı eylemi ekranı değiştirir: eski bilgi mesajı taşınmaz.
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        assert!(t.app.status.is_none(), "{:?}", t.app.status);
        // Aynı olayda yazılan mesaj (ör. "Kaydedildi" ardından geçiş) korunur.
        push(&mut t, Target::Accounts);
        t.seq_at_event = t.app.status_seq;
        t.app.set_success("Kaydedildi: x");
        t.apply_nav(Nav::Pop, true);
        assert!(t.app.status.is_some());
    }

    #[test]
    fn long_status_message_wraps_instead_of_cut() {
        let mut t = test_tui();
        let msg = "ornek: 'ornek' profili için Cloudflare kimlik bilgisi bulunamadı. Çözüm: CF_API_TOKEN_ORNEK ortam değişkenini tanımlayın.";
        t.app.set_error(msg);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("hesabı için"), "{s}");
        assert!(s.contains("tanımlayın."), "mesajın sonu görünmeli\n{s}");
        assert_invariants(&mut t);
    }

    #[test]
    fn warning_strip_single_and_collapsed() {
        let mut t = test_tui();
        t.app.job = Some(LoadedJob {
            job: crate::tui::app::rollback_job("x", "r", "musteri-x", None),
            path: None,
            dirty: false,
        });
        let base = t.warnings().len(); // CFDNS_API_BASE ortamda ayarli olabilir
        let b = render(&mut t, 80, 24);
        if base == 1 {
            assert!(
                row(&b, 4)
                    .contains("⚠ Bu iş 'musteri-x' hesabı için yazılmış; seçili hesap 'ornek'"),
                "{}",
                row(&b, 4)
            );
        }
        t.app.verify.insert(
            "ornek".into(),
            crate::tui::app::VerifyState::Ok("disabled".into()),
        );
        let b = render(&mut t, 80, 24);
        assert!(row(&b, 0).contains("⚠ etkin değil"), "{}", row(&b, 0));
        assert!(
            row(&b, 4).contains("uyarı daha [ Göster ]"),
            "{}",
            row(&b, 4)
        );
        // Katlanmis seritte ilk (en onemli) uyari yine okunur.
        assert!(row(&b, 4).starts_with(" ⚠ "), "{}", row(&b, 4));
        // Shift+Tab sirasi da seride ugrar (icerik → serit).
        t.focus = Focus::Content;
        t.default_action(Action::FocusPrev);
        assert_eq!(t.focus, Focus::Strip);
        // Tab dongusu seride ugrar; Enter listeyi acar
        t.focus = Focus::Bar(2);
        key(&mut t, KeyCode::Tab);
        assert_eq!(t.focus, Focus::Strip);
        key(&mut t, KeyCode::Enter);
        assert_eq!(t.modal_id(), Some("list"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Token etkin değil"), "{s}");
        key(&mut t, KeyCode::Esc);
        assert!(click_label(&mut t, "[ Göster ]"));
        assert_eq!(t.modal_id(), Some("list"));
    }

    #[test]
    fn bg_messages_reach_top_screen_only_when_fresh() {
        let mut t = test_tui();
        let log = probe(&mut t);
        let g = t.app.gen();
        bg(
            &mut t,
            BgMsg::Progress {
                gen: g + 5,
                p: crate::engine::Progress::ZonesListed { total: 3 },
            },
        );
        assert!(
            log.lock().unwrap().is_empty(),
            "eski/yabanci nesil ekrana gitmemeli"
        );
        bg(
            &mut t,
            BgMsg::Verified {
                profile: "ornek".into(),
                result: Ok("active".into()),
                via_account: false,
            },
        );
        assert!(matches!(
            last(&log),
            Some(Action::ModalAnswer { modal: "bg", .. })
        ));
        let b = render(&mut t, 80, 24);
        assert!(
            row(&b, 0).contains("Hesap: ornek ✓ bağlı"),
            "{}",
            row(&b, 0)
        );
    }

    #[test]
    fn ascii_mode_has_no_unicode_glyphs() {
        let mut t = test_tui();
        t.app.ascii = true;
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("> 1  Yeni iş: kural yaz"), "{s}");
        assert!(!s.contains('▶') && !s.contains('─') && !s.contains('ℹ'));
        assert!(s.contains("Ana menü"), "Türkçe harfler korunur");
    }

    #[test]
    fn help_opens_for_current_screen_and_core_modals_render() {
        let mut t = test_tui();
        key(&mut t, KeyCode::F(1));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("▶ Bu ekran") && s.contains("Sözlük"), "{s}");
        assert!(s.contains("Bu ekran: Ana menü"), "{s}");
        assert!(click_label(&mut t, "Ayarlar"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Ayar dosyası"), "{s}");
        key(&mut t, KeyCode::Esc);
        assert_eq!(t.top_id(), Some(ScreenId::Menu));
        // W-HATA: teknik ayrinti maskeli
        t.open_modal(ModalKind::Error(crate::tui::action::ErrorSpec {
            title: "Bir sorun oluştu".into(),
            message: "Cloudflare'e ulaşılamadı.".into(),
            what_now: "Ne yapabilirsiniz: bağlantınızı kontrol edin.".into(),
            nothing_changed: true,
            detail: Some("Authorization: Bearer abcdefghijklmnopqrstuvwxyz0123456789".into()),
            retry: true,
            close_then: None,
        }));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Hiçbir şey"), "{s}");
        assert!(click_label(&mut t, "[ Teknik ayrıntı ]"));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Bearer ***") && !s.contains("abcdefghij"), "{s}");
        key(&mut t, KeyCode::Esc);
        assert!(t.modal.is_none());
        // W-SOR: cevap ekrana ModalAnswer olarak gider
        let log = probe(&mut t);
        t.open_modal(ModalKind::Ask(crate::tui::action::AskSpec {
            id: "sil",
            title: "Koşul silinsin mi?".into(),
            lines: vec!["Bu koşul listeden çıkarılır.".into()],
            safe: (ButtonId("vazgec"), "Vazgeç".into()),
            danger: (ButtonId("sil"), "Sil".into()),
        }));
        key(&mut t, KeyCode::Esc);
        assert!(matches!(
            last(&log),
            Some(Action::ModalAnswer {
                modal: "sil",
                button: ButtonId("vazgec")
            })
        ));
        t.open_modal(ModalKind::Ask(crate::tui::action::AskSpec {
            id: "sil",
            title: "Koşul silinsin mi?".into(),
            lines: vec![],
            safe: (ButtonId("vazgec"), "Vazgeç".into()),
            danger: (ButtonId("sil"), "Sil".into()),
        }));
        assert!(click_label(&mut t, "[ Sil ]"));
        assert!(matches!(
            last(&log),
            Some(Action::ModalAnswer {
                modal: "sil",
                button: ButtonId("sil")
            })
        ));
    }

    #[test]
    fn file_modal_never_overwrites_foreign_file() {
        let dir = tempfile::tempdir().unwrap();
        let existing = dir.path().join("var.json");
        std::fs::write(&existing, "{}").unwrap();
        let mut t = test_tui();
        t.app.plan = Some(crate::tui::plan_view::PlanView::new(
            crate::tui::plan_view::tests::sample_plan(),
            None,
        ));
        t.open_modal(ModalKind::File(file_spec(
            FilePurpose::ExportPlan,
            existing.display().to_string(),
            None,
        )));
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("Bu dosya zaten var"), "{s}");
        key(&mut t, KeyCode::Enter);
        assert_eq!(
            t.modal_id(),
            Some("file"),
            "var olan dosya: pencere acik kalir"
        );
        assert_eq!(std::fs::read_to_string(&existing).unwrap(), "{}");
        // Yeni ad yaz → kaydedilir
        ctrl(&mut t, 'u');
        let p = dir.path().join("plan.json");
        t.on_paste(&p.display().to_string());
        key(&mut t, KeyCode::Enter);
        assert!(t.modal.is_none());
        assert!(p.exists());
        // Ornek is: var olan dosyada "üzerine yazılsın mı?" adimi
        let ex = dir.path().join("ornek.toml");
        std::fs::write(&ex, "eski").unwrap();
        t.open_modal(ModalKind::File(file_spec(
            FilePurpose::ExampleJob,
            ex.display().to_string(),
            None,
        )));
        key(&mut t, KeyCode::Enter);
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("üzerine yazılsın mı?"), "{s}");
        assert!(click_label(&mut t, "[ Üzerine yaz ]"));
        assert!(std::fs::read_to_string(&ex)
            .unwrap()
            .contains("[[rules.actions]]"));
    }
}

/// v2 cerceve ve bilesen katalogu testleri (80x24 + 120x40).
#[cfg(test)]
mod frame_tests {
    use super::*;
    use crate::tui::testkit::catalog_ids::*;
    use crate::tui::testkit::*;
    use crossterm::event::{KeyCode, MouseButton, MouseEventKind};
    use std::sync::{Arc, Mutex};

    type Log = Arc<Mutex<Vec<Action>>>;

    fn catalog(t: &mut Tui) -> (Log, Arc<Mutex<Rect>>) {
        let (c, log, area) = CatalogScreen::new();
        t.stack.push(Box::new(c));
        t.focus = Focus::Content;
        (log, area)
    }

    fn with_catalog(f: impl FnOnce(&mut CatalogScreen)) -> (Tui, Log, Arc<Mutex<Rect>>) {
        let mut t = test_tui();
        let (mut c, log, area) = CatalogScreen::new();
        f(&mut c);
        t.stack.push(Box::new(c));
        t.focus = Focus::Content;
        (t, log, area)
    }

    fn last(log: &Log) -> Option<Action> {
        log.lock().unwrap().last().cloned()
    }

    fn no_strip(t: &Tui) -> bool {
        t.warnings().is_empty()
    }

    #[test]
    fn frame_budget() {
        let mut t = test_tui();
        let (_log, area) = catalog(&mut t);
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(
            row(&b, 0).starts_with(" cfdns  Toplu DNS Aracı │ Hesap: ornek"),
            "{s}"
        );
        assert!(b[(1, 0)]
            .modifier
            .contains(ratatui::style::Modifier::REVERSED));
        assert!(
            row(&b, 1).starts_with(
                " Adım 2/4  ✓ Hazırla ─ ● Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez"
            ),
            "{s}"
        );
        assert!(row(&b, 2).starts_with(" ℹ Bileşen kataloğu"), "{s}");
        assert!(row(&b, 3).starts_with(" → Şimdi:"), "{s}");
        assert!(row(&b, 22).starts_with(" [ Önizle (P) ]  [ Geri ]"), "{s}");
        assert!(row(&b, 23).starts_with(" ↑↓ hareket · Enter seç"), "{s}");
        // Tus adi BOLD, aciklama soluk
        assert!(b[(5, 23)].modifier.contains(ratatui::style::Modifier::DIM));
        if no_strip(&t) {
            // Uyari yokken icerik 17 satir (satir 4..20), mesaj 21
            assert_eq!(*area.lock().unwrap(), Rect::new(0, 4, 80, 17));
            assert!(row(&b, 4).contains("● 1 A taşıma"), "{s}");
        }
        // Baglam mesaj satirinin saginda
        assert!(row(&b, 21).trim_end().ends_with("Kural 2/3 · E1"), "{s}");
        assert!(row(&b, 21).contains("Önce ÖNİZLERSİNİZ") || !row(&b, 21).contains('•'));
        // Uyari varken: serit satir 4, icerik 16 satir
        t.app.verify.insert(
            "ornek".into(),
            crate::tui::app::VerifyState::Ok("disabled".into()),
        );
        let b = render(&mut t, 80, 24);
        assert!(row(&b, 4).starts_with(" ⚠ "), "{}", text(&b));
        let a = *area.lock().unwrap();
        assert_eq!((a.y, a.height), (5, 16));
        assert_invariants(&mut t);
    }

    #[test]
    fn step_indicator_fallback() {
        // DEĞİŞİKLİK MODU: gosterge sigmaz → kisa bicim, guvenlik cumlesi gorunur
        let (mut t, _, _) = with_catalog(|c| c.safety = crate::tui::screen::Safety::Changes);
        let b = render(&mut t, 80, 24);
        let r = row(&b, 1);
        assert!(
            r.starts_with("  DEĞİŞİKLİK MODU  Adım 2/4: Önizle · "),
            "{r}"
        );
        assert!(r.contains("DEĞİŞTİRİR"), "{r}");
        assert!(!r.contains("○ Onay"), "{r}");
        // Genis ekranda gosterge sigar
        let b = render(&mut t, 120, 40);
        assert!(
            row(&b, 1).contains("✓ Hazırla ─ ● Önizle"),
            "{}",
            row(&b, 1)
        );
        // Alt konum: her zaman kisa bicim
        let (mut t, _, _) = with_catalog(|c| c.sub = Some("Ayrıntı"));
        let b = render(&mut t, 80, 24);
        assert!(
            row(&b, 1).contains("Adım 2/4: Önizle › Ayrıntı · Bu ekranda hiçbir şey değişmez"),
            "{}",
            row(&b, 1)
        );
        // Geri alma
        let (mut t, _, _) = with_catalog(|c| c.rollback = true);
        let b = render(&mut t, 80, 24);
        assert!(row(&b, 1).contains("↺ GERİ ALMA"), "{}", row(&b, 1));
        assert!(row(&b, 1).contains("değişmez"), "{}", row(&b, 1));
        // ASCII gosterge
        let mut t = test_tui();
        catalog(&mut t);
        t.app.ascii = true;
        let b = render(&mut t, 80, 24);
        assert!(
            row(&b, 1).contains("Adım 2/4  OK Hazırla - * Önizle - o Onay - o Sonuç"),
            "{}",
            row(&b, 1)
        );
    }

    #[test]
    fn inline_button_shortcuts_and_disabled_reason() {
        let mut t = test_tui();
        let (log, _) = catalog(&mut t);
        render(&mut t, 80, 24);
        ch(&mut t, 'k');
        assert!(matches!(last(&log), Some(Action::Press(b)) if b == COND));
        // Devre disi kenar dugmesi: kisayol nedeni yazar, ekrana gitmez
        ch(&mut t, 'c');
        assert_eq!(
            t.app.status.as_ref().unwrap().text,
            "Kopyalanacak kural yok"
        );
        assert!(!matches!(last(&log), Some(Action::Press(b)) if b == COPY));
        // Fareyle kenar dugmesi: Inline → Press
        assert!(click_label(&mut t, "[+ Koşul (K)]"));
        assert!(matches!(last(&log), Some(Action::Press(b)) if b == COND));
        assert!(click_label(&mut t, "‹Kopyala (C)›"));
        assert_eq!(
            t.app.status.as_ref().unwrap().text,
            "Kopyalanacak kural yok"
        );
        assert!(click_label(&mut t, "[Sil]"));
        assert!(matches!(last(&log), Some(Action::Press(b)) if b == DEL));
        assert_invariants(&mut t);
    }

    #[test]
    fn chip_popup_outside_and_scroll_steps() {
        let mut t = test_tui();
        let (log, _) = catalog(&mut t);
        // Parcaya tik (bas-birak) → Click{Chip}
        assert!(click_label(&mut t, "[en az biri]"));
        assert!(matches!(
            last(&log),
            Some(Action::Click {
                target: HitTarget::Chip { group, index: 3 },
                ..
            }) if group == SENT
        ));
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(s.contains("Nicelik"), "{s}");
        assert_eq!(s.matches('┏').count(), 1, "odak pencerede\n{s}");
        assert_eq!(t.hits.top_layer(), 1);
        let (cx, cy) = find(&b, "[en az biri]").unwrap();
        let (_, py) = find(&b, "Nicelik").unwrap();
        assert_eq!(py, cy + 1, "pencere parcanin altinda\n{s}");
        assert!(
            find(&b, "┏▶ Nicelik").is_some_and(|(x, _)| x == cx) || cx > 40,
            "{s}"
        );
        // Disari tik → Outside → ekran kapatir
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), 79, 23);
        assert!(matches!(
            last(&log),
            Some(Action::Click {
                target: HitTarget::Outside,
                ..
            })
        ));
        let b = render(&mut t, 80, 24);
        assert!(!text(&b).contains("Nicelik"));
        assert_eq!(t.hits.top_layer(), 0);
        // Kaydirma cubugu ▼ → Scroll{Some(id), +1}
        let (x, y) = find(&b, "▼").expect("tablo tasiyor, cubuk var");
        mouse(&mut t, MouseEventKind::Down(MouseButton::Left), x, y);
        assert!(matches!(
            last(&log),
            Some(Action::Scroll { target: Some(id), lines: 1 }) if id == TABLE.scroll_id()
        ));
        // Tekerlek ray uzerinde de ayni liste
        mouse(&mut t, MouseEventKind::ScrollDown, x, y - 1);
        assert!(matches!(
            last(&log),
            Some(Action::Scroll { target: Some(id), .. }) if id == TABLE.scroll_id()
        ));
        // Oneri dugmesi (cumle ici) Inline
        assert!(click_label(&mut t, "[ Öneri"));
        assert!(matches!(last(&log), Some(Action::Press(b)) if b == FIX));
    }

    #[test]
    fn catalog_80x24_and_120x40() {
        for (w, h) in [(80u16, 24u16), (120, 40)] {
            let mut t = test_tui();
            catalog(&mut t);
            let b = render(&mut t, w, h);
            let s = text(&b);
            // Tek odak paneli, gomulu sekmeler, kenar dugmeleri, tablo basligi, ilerleme
            assert_eq!(s.matches('┏').count(), 1, "{s}");
            assert!(s.contains("┏▶ ● 2 · A'ya göre SPF ━"), "{s}");
            assert!(s.contains(" Cümle │ Tablo │ Canlı │ TOML ━┓"), "{s}");
            assert!(s.contains("┗[+ Koşul (K)]━‹Kopyala (C)›━[Sil]━"), "{s}");
            assert!(s.contains("✗ 1 sorun ┛"), "{s}");
            assert!(s.contains("╭ Değişecekler ─"), "{s}");
            assert!(s.contains("Seç Alan adı"), "{s}");
            assert!(s.contains("34 / 66 alan adı okundu ━"), "{s}");
            assert!(s.contains("[? seçin]"), "{s}");
            // Konum metni alt kenarda
            assert!(s.contains(" / 12 ╯"), "{s}");
            if w >= 120 {
                assert!(s.contains("╭ Başlangıç noktası"), "{s}");
                assert!(s.contains("Hesap    : ornek"), "{s}");
                assert!(
                    row(&b, 0).trim_end().ends_with("F1 Yardım"),
                    "{}",
                    row(&b, 0)
                );
            } else {
                assert!(!s.contains("Başlangıç noktası"), "{s}");
                assert!(!row(&b, 0).contains("F1 Yardım"));
            }
            // Hicbir satir tasmaz / genislik kadar
            for y in 0..h {
                assert_eq!(row(&b, y).chars().count(), w as usize);
            }
            assert_invariants(&mut t);
        }
        // ASCII + NO_COLOR: okunur, odak > ve REVERSED ile gorunur
        let mut t = test_tui();
        catalog(&mut t);
        t.app.ascii = true;
        let b = render(&mut t, 80, 24);
        let s = text(&b);
        assert!(s.contains("#> * 2 - A'ya göre SPF ="), "{s}");
        assert!(s.contains("+ Değişecekler -"), "{s}");
        assert!(s.is_char_boundary(0));
        for c in crate::tui::theme::UNICODE_SYMBOLS.chars() {
            assert!(!s.contains(c), "ASCII'de '{c}'\n{s}");
        }
    }

    #[test]
    fn modal_kinds_info_and_danger() {
        let mut t = test_tui();
        ch(&mut t, 'q');
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("╭ cfdns kapatılsın mı? ─"), "{s}");
        key(&mut t, KeyCode::Esc);
        t.app.set_apply_running_for_test(true);
        ctrl(&mut t, 'c');
        let s = text(&render(&mut t, 80, 24));
        assert!(s.contains("╔ ⚠ Çıkmak istiyor musunuz? ═"), "{s}");
        assert!(s.contains('║'), "{s}");
    }
}
