//! Tek satirlik metin girisi (form alanlari, pencereler) + eski form olay tipi.
//!
//! Maskeli alanlar (token) ekranda **her zaman sabit 8 yildiz** gosterir (uzunluk sizmasin
//! diye; uzunluk ayrica `(N karakter)` olarak yazilir). Debug ciktisinda deger gizlidir.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Maskeli alanin ekrandaki sabit gosterimi.
pub const MASK: &str = "********";

/// Form tus isleme sonucu (eski form kodu `draft.rs` / `account_form.rs` kullanir).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormEvent {
    None,
    Submit,
    Cancel,
    Info(String),
    Error(String),
}

pub fn is_ctrl(k: &KeyEvent, c: char) -> bool {
    k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char(c)
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct TextInput {
    value: String,
    /// Karakter (byte degil) cinsinden imlec konumu.
    cursor: usize,
    /// Token gibi gizli alanlar sabit `********` ile gosterilir.
    pub masked: bool,
    /// Onceden dolu deger "secili": ilk yazilan karakter (ya da silme) onu degistirir;
    /// imlec tuslari secimi kaldirir. Ekranda ters renkle gosterilir.
    pub fresh: bool,
}

/// Maskeli alanlarin degeri Debug ciktisinda da gizlenir (token sizmasin).
impl std::fmt::Debug for TextInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let v = if self.masked {
            "***".to_string()
        } else {
            self.value.clone()
        };
        f.debug_struct("TextInput")
            .field("value", &v)
            .field("masked", &self.masked)
            .finish()
    }
}

/// Yapistirilan metni tek satira indirir: satir sonlari bosluga cevrilir (ardisik bosluklar
/// tek bosluga), bas/son bosluk kirpilir. Donus: (metin, birlestirilen satir sayisi).
pub fn sanitize_paste(s: &str) -> (String, usize) {
    let lines: Vec<&str> = s
        .split(['\n', '\r'])
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let n = lines.len();
    (lines.join(" ").replace('\t', " "), n)
}

impl TextInput {
    pub fn new(v: &str) -> Self {
        TextInput {
            value: v.to_string(),
            cursor: v.chars().count(),
            masked: false,
            fresh: false,
        }
    }

    /// Onceden dolu (oneri) deger: secili baslar, ilk yazilan karakter yerine gecer.
    pub fn prefilled(v: &str) -> Self {
        TextInput {
            fresh: !v.is_empty(),
            ..TextInput::new(v)
        }
    }

    pub fn masked() -> Self {
        TextInput {
            masked: true,
            ..Default::default()
        }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn trimmed(&self) -> String {
        self.value.trim().to_string()
    }

    pub fn is_blank(&self) -> bool {
        self.value.trim().is_empty()
    }

    /// Karakter sayisi (maskeli alanda "(N karakter)" icin).
    pub fn char_len(&self) -> usize {
        self.value.chars().count()
    }

    pub fn set(&mut self, v: &str) {
        self.value = v.to_string();
        self.cursor = v.chars().count();
        self.fresh = false;
    }

    pub fn clear(&mut self) {
        self.set("");
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Ekranda gosterilecek metin (maskeli alanda bos degilse sabit 8 yildiz).
    pub fn display(&self) -> String {
        if self.masked {
            if self.value.is_empty() {
                String::new()
            } else {
                MASK.to_string()
            }
        } else {
            self.value.clone()
        }
    }

    fn byte_idx(&self, ci: usize) -> usize {
        self.value
            .char_indices()
            .nth(ci)
            .map(|(b, _)| b)
            .unwrap_or(self.value.len())
    }

    /// Imlece metin ekler.
    pub fn insert_str(&mut self, s: &str) {
        let b = self.byte_idx(self.cursor);
        self.value.insert_str(b, s);
        self.cursor += s.chars().count();
    }

    /// Bracketed paste: satir sonlari asla "gonder" sayilmaz; cok satir tek satira birlesir.
    /// Maskeli alanda (token) bas/son bosluklar da kirpilir. Donus: birlestirilen satir sayisi
    /// (>1 ise arayuz `ℹ N satır birleştirildi` yazar).
    pub fn paste(&mut self, s: &str) -> usize {
        if std::mem::take(&mut self.fresh) {
            self.clear();
        }
        let (clean, n) = sanitize_paste(s);
        if self.masked {
            let t = clean.replace(' ', "");
            self.insert_str(&t);
        } else {
            self.insert_str(&clean);
        }
        n
    }

    /// Fare tiklamasi: gorunur alandaki `col` sutununa imleci koyar (`width` = alan genisligi).
    pub fn click_at(&mut self, col: usize, width: usize) {
        self.fresh = false;
        if self.masked {
            self.cursor = self.char_len();
            return;
        }
        let start = self.scroll_start(width);
        self.cursor = (start + col).min(self.char_len());
    }

    fn scroll_start(&self, width: usize) -> usize {
        if width == 0 || self.cursor < width {
            0
        } else {
            self.cursor + 1 - width
        }
    }

    /// Tusu isler; metni degistiren/imleci oynatan bir tus ise true.
    pub fn handle_key(&mut self, k: KeyEvent) -> bool {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        if self.fresh {
            match k.code {
                KeyCode::Char(_) if ctrl || alt => {}
                KeyCode::Char(_) | KeyCode::Backspace | KeyCode::Delete => {
                    self.clear();
                    if k.code != KeyCode::Backspace && k.code != KeyCode::Delete {
                        return self.handle_key(k);
                    }
                    return true;
                }
                KeyCode::Left | KeyCode::Right | KeyCode::Home | KeyCode::End => {
                    self.fresh = false;
                }
                _ => {}
            }
        }
        match k.code {
            KeyCode::Char('u') if ctrl => {
                self.clear();
                true
            }
            KeyCode::Char(_) if ctrl || k.modifiers.contains(KeyModifiers::ALT) => false,
            KeyCode::Char(c) => {
                let b = self.byte_idx(self.cursor);
                self.value.insert(b, c);
                self.cursor += 1;
                true
            }
            KeyCode::Backspace => {
                if self.cursor > 0 {
                    let b = self.byte_idx(self.cursor - 1);
                    self.value.remove(b);
                    self.cursor -= 1;
                }
                true
            }
            KeyCode::Delete => {
                if self.cursor < self.value.chars().count() {
                    let b = self.byte_idx(self.cursor);
                    self.value.remove(b);
                }
                true
            }
            KeyCode::Left => {
                self.cursor = self.cursor.saturating_sub(1);
                true
            }
            KeyCode::Right => {
                self.cursor = (self.cursor + 1).min(self.value.chars().count());
                true
            }
            KeyCode::Home => {
                self.cursor = 0;
                true
            }
            KeyCode::End => {
                self.cursor = self.value.chars().count();
                true
            }
            _ => false,
        }
    }

    /// `width` genisligindeki alana sigacak gorunur parca ve imlecin bu parca icindeki konumu.
    pub fn visible(&self, width: usize) -> (String, usize) {
        if width == 0 {
            return (String::new(), 0);
        }
        if self.masked {
            let d: String = self.display().chars().take(width).collect();
            let c = d.chars().count().min(width.saturating_sub(1));
            return (d, c);
        }
        let shown: Vec<char> = self.display().chars().collect();
        let start = self.scroll_start(width);
        let end = (start + width).min(shown.len());
        let s: String = shown[start.min(end)..end].iter().collect();
        (s, self.cursor - start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEventKind;

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new_with_kind(c, KeyModifiers::NONE, KeyEventKind::Press)
    }

    /// Önceden dolu (önerilen) değer seçili başlar: ilk karakter yerine yazar; imleç tuşu
    /// seçimi kaldırır, sonra yazılan sona eklenir.
    #[test]
    fn prefilled_value_replaced_by_first_char() {
        let mut t = TextInput::prefilled("jobs/yeni-is.toml");
        assert!(t.fresh);
        for c in "jobs/a.toml".chars() {
            t.handle_key(key(KeyCode::Char(c)));
        }
        assert_eq!(t.value(), "jobs/a.toml");
        let mut t = TextInput::prefilled("CF_API_TOKEN_X");
        t.handle_key(key(KeyCode::End));
        t.handle_key(key(KeyCode::Char('Y')));
        assert_eq!(t.value(), "CF_API_TOKEN_XY");
        let mut t = TextInput::prefilled("abc");
        t.handle_key(key(KeyCode::Backspace));
        assert_eq!(t.value(), "");
    }

    #[test]
    fn edit_utf8() {
        let mut t = TextInput::default();
        for c in "şğü".chars() {
            t.handle_key(key(KeyCode::Char(c)));
        }
        t.handle_key(key(KeyCode::Left));
        t.handle_key(key(KeyCode::Backspace));
        assert_eq!(t.value(), "şü");
        t.handle_key(key(KeyCode::Home));
        t.handle_key(key(KeyCode::Delete));
        assert_eq!(t.value(), "ü");
    }

    #[test]
    fn masked_display() {
        let mut t = TextInput::masked();
        assert_eq!(t.display(), "");
        t.set("gizli");
        assert_eq!(t.display(), MASK);
        t.set("cok-uzun-bir-gizli-token-degeri-1234567890");
        assert_eq!(t.display(), MASK, "uzunluk sizmamali: hep 8 yildiz");
        assert!(!t.display().contains("gizli"));
        assert!(!format!("{t:?}").contains("gizli"));
        let (v, _) = t.visible(30);
        assert_eq!(v, MASK);
    }

    #[test]
    fn visible_scrolls() {
        let t = TextInput::new("abcdefghij");
        let (s, c) = t.visible(4);
        assert_eq!(s, "hij");
        assert_eq!(c, 3);
    }

    #[test]
    fn paste_joins_lines_and_never_submits() {
        let mut t = TextInput::new("a");
        let n = t.paste("b\nc\r\n");
        assert_eq!(n, 2);
        assert_eq!(t.value(), "ab c");
        let mut m = TextInput::masked();
        m.paste("  tok en\n");
        assert_eq!(m.value(), "token");
        let mut c = TextInput::new("abcdefghij");
        c.click_at(1, 4);
        assert_eq!(c.cursor(), 8);
        let mut d = TextInput::new("abc");
        d.click_at(1, 10);
        assert_eq!(d.cursor(), 1);
    }
}
