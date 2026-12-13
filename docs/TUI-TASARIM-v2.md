# cfdns TUI v2 — Serbest kural düzenleyici ve görsel sistem (spesifikasyon)

> Bu belge cfdns TUI'nin v2 tasarımıdır: serbest kural düzenleyici ve görsel sistem. v1 belgesi
> (`docs/TUI-TASARIM.md`) burada değiştirilmeyen her konuda (metinler, güvenlik davranışları, tuş sözleşmesi,
> sözlük) **geçerli kalır**. Motor imzaları koddan okunmuştur (`src/job.rs`, `src/engine.rs`); tasarım ile kod
> arasındaki farklarda kod esas alınır (bkz. §5.4).
> İki tasarım önerisi karşılaştırılır: Öneri 1 "cümle" (kart + parça + parça pencereleri) ve Öneri 2 "panel"
> (kural şeridi + yapısal tablo + canlı deneme + değer önerileri). Amaç: iş oluştururken sabit seçimler
> dayatmamak, çapraz kurallar yazılabilmesi ve ratatui'nin tam kullanılması.

**Mockup gösterimi** (v1 §3.0'a ek):

| Gösterim | Anlamı |
|---|---|
| `«metin»` | Ters renkli (REVERSED) bölge: odaktaki parça, seçili sekme, rozet. Guillemet'ler gerçekte yoktur. |
| `[> X <]` / `‹X›` | Odaktaki düğme / devre dışı düğme (v1 ile aynı). |
| `╭─╮│╰╯` | Odakta olmayan panel (`BorderType::Rounded`). |
| `┏━┓┃┗┛` | Odaktaki panel (`BorderType::Thick`) + başlıkta `▶`. |
| `╔═╗║╚╝` | DNS'i değiştiren ya da durduran pencere (`BorderType::Double`, `danger`). |
| `▲ █ │ ▼` | `Scrollbar` (sağ kenarda). |
| `[parça]` | Düzenlenebilir parça (chip): accent + altı çizili. `[? …]` boş zorunlu parça (danger). |
| ` cfdns ` | Üst çubuğun başındaki kelime ters renkli rozettir. |

Mockup'ların hepsi bir betikle üretildi; genişlik ve yükseklikleri denetlendi (`text 80x24` etiketli bloklar
tam 80 sütun x 24 satırdır).

---

## 1. Karar ve puanlar

### 1.1 Puan tablosu (1–10; "uygulama karmaşıklığı"nda yüksek puan = daha kolay)

| Ölçüt | Ağırlık | Öneri 1 (cümle) | Öneri 2 (panel) | **Sentez** |
|---|---|---|---|---|
| Esneklik / ifade gücü | %25 | 9 | 9 | **10** |
| Acemi anlaşılırlığı | %20 | 9 | 7 | **9** |
| Kural kurma hızı | %15 | 8 | 8 | **9** |
| Görsel kalite | %15 | 8 | 9 | **9** |
| 80x24 uygulanabilirlik | %15 | 6 | 7 | **8** |
| Uygulama karmaşıklığı | %10 | 5 | 4 | **5** |
| **Ağırlıklı toplam** | | **7,85** | **7,65** | **8,70** |

**Gerekçe:**

- **Öneri 1** en okunur dili getiriyor: kural bir cümle, her `[parça]` tıklanabilir. Ancak bütün kuralları alt alta
  kart olarak dizmek 80x24'te en fazla iki kural gösteriyor. Kaydırma artıyor, satır kırılan parçaların fare isabeti
  zorlaşıyor.
- **Öneri 2** tek kurala odaklanan paneli, kural şeridini, canlı denemeyi ve hesaptaki değerlerden öneriyi getiriyor.
  Hız ve güven açısından en büyük katkı bunlar. Ancak 6–7 sütunlu tablolar 80 sütunda dar; "Karşılaştırma",
  "Kaç kayıt" gibi sütun başlıkları acemiye cümleden daha uzak.
- **Sentez** her öneriden güçlü olanı alır. Üç kazanç sağlar:
  1. Esneklik: hiçbir alan kilitli değil; motorun her yeteneği bir parçadan açılır.
  2. Hız: canlı deneme ve değer önerileri.
  3. 80x24'te düzen: tek kural paneli ve kural şeridi.

  Karmaşıklık, Öneri 2'nin ayrı tablo düzenleyicisi yerine **aynı parça modelinin iki görünümü** kullanılarak düşük
  tutulur.

### 1.2 Sentez: neyi nereden aldık

| Karar | Kaynak |
|---|---|
| **Sihirbaz (S1–S5) kalkar.** Yerine tek ekran gelir: **E1 İş düzenleyici**. | İkisi |
| Ekranda **bir kural** görünür (odaktaki kural paneli). Kurallar arasında üstteki **kural şeridi** (`Tabs`) ile geçilir. 120 sütun ve üstünde soldaki **Kurallar tablosu** kullanılır. | Öneri 2 |
| Kuralın gövdesi **cümle satırlarıdır**: `EĞER [kapsam]`, `K1 [@] adlı [A] kayıtlarından …`, `İSE E1 [AYARLA] …`. Her köşeli parça bir **parça penceresi** açar. | Öneri 1 |
| Aynı parçaların **Tablo görünümü** de vardır (sütunlu, uzman için). Hücreler aynı parça kimliklerini ve aynı pencereleri kullanır, ikinci bir düzenleme modeli yoktur. | Öneri 2'nin tablosu, Öneri 1'in parçalarıyla |
| Parça penceresi şunları içerir: serbest metin alanı, **hesaptaki değerlerden öneriler** (önce kapsamda, sonra tüm hesapta, sayılarıyla), canlı `Anlamı:` cümlesi ve örnek. | Öneri 1 + Öneri 2 |
| **Yürüyüş:** satır ya da başlangıç noktası eklenince boş parçaların pencereleri sırayla açılır. Her `Enter` önerilen değeri kabul eder. | Öneri 2'nin yürüyüşü, Öneri 1'in "sonraki boş parça"sı |
| **Başlangıç noktaları** (9 madde): yalnızca bir kural eklerler, hiçbir şeyi kilitlemezler. Yeni işte ilk seçenek "Boş kural"dır. | İkisi |
| **Canlı deneme:** kayıtlar izinle bir kez okunur, motorun saf `plan_zone` fonksiyonu yerelde çalışır. Panelin "Canlı" sekmesinde ve altta tek satırlık özette görünür. | Öneri 2 |
| **Anlık doğrulama** iki katmanlıdır. TUI'nin `draft::check()` fonksiyonu parça düzeyinde hata, uyarı ve **öneri düğmesi** üretir. Motorun `Job::issues()` fonksiyonu (`IssueLoc`) kesin kararı verir. | Öneri 1 + Motor v2 |
| **Görsel sistem:** odaktaki panel `Thick` + `▶`, odakta olmayan `Rounded`, DNS'i değiştiren pencere `Double` + `danger`. Belirteç tabanlı palet (koyu, açık, nötr), `Table`, `Tabs`, `Scrollbar`, `Gauge`/`LineGauge`, `Clear` ile pencere. | Öneri 2 (kenar dili) + Öneri 1 (belirteçler) |
| Üst çubuk ` cfdns ` rozeti, görsel adım göstergesi (`✓ Hazırla ─ ● Önizle ─ ○ Onay ─ ○ Sonuç`), uyarı şeridi yalnızca uyarı varken. | Öneri 1 + Öneri 2 |
| Önizlemede **Kural sütunu ve süzgeci**, "Alan adları" sekmesinde kural sütunları, yeni **Kurallar** sekmesi, O1'de kural kırılımı, G2'de kurala göre gruplama. | İkisi |
| Ctrl+Z / Ctrl+Y ile taslakta geri/ileri. "Geri al" sözcüğü yalnızca DNS geri alma (rollback) için kullanılır. | Öneri 1 |

**Korunanlar** (v1'de iyi çalışan; değişmez): `ℹ` açıklama satırı, `→ Şimdi:`, adım göstergesi, güvenlik cümlesi,
görünür düğmeler, fare, "gizli kısayol yok" kuralı, "evet" yazarak onay, Türkçe sözlük, renk tek bilgi taşıyıcı değil.

---

## 2. Görsel sistem

### 2.1 İlkeler

1. **Her anlamlı bölge başlıklı bir `Block`tur.**
   - Sol başlık bölgenin ne olduğunu söyler.
   - Sağ başlıkta sayaç, durum ya da gömülü sekmeler durur.
   - Alt başlıkta o bölgenin düğmeleri ve konumu (`1-5 / 7`) durur.
   - 80x24'te iç içe en fazla iki kenarlık olur.
2. **Odak tektir ve renksiz de görünür.**
   - Odaktaki panelin kenarı `Thick` çizilir ve başlığında `▶` bulunur.
   - Odaktaki öğe (parça, satır ya da düğme) REVERSED olur. Ekranda ters renkli **tek** öğe bulunur (v1 kuralı).
3. **Arka plan terminale aittir** (`Color::Reset`).
   - İstisnalar: REVERSED rozet ve seçim. Zengin kipte ayrıca zebra satır.
4. **Renk tek bilgi taşıyıcısı değildir.** Her durum bir simge ve bir sözcükle birlikte yazılır (v1 §5.5).
   - `○ kapalı`, `[? …]`, `‹devre dışı›` bunun örnekleridir.
5. **Önce 80x24.** Geniş ekran ek panel açar; satır yüksekliği büyümez.
6. **Yalnızca ratatui 0.29 yerleşikleri ve mevcut HitMap kullanılır.** Yeni bağımlılık eklenmez.

### 2.2 Palet ve belirteçler

Ekranlar doğrudan `Color` kullanmaz; yalnızca `theme.tok(Tok::X)` çağırır. Sarı, `Gray` ve `DarkGray` kullanılmaz
(v1 kuralı).

| `Tok` | Kullanım | Koyu | Açık | Nötr (tema bilinmiyor) | `NO_COLOR` |
|---|---|---|---|---|---|
| `Text` | gövde | Reset | Reset | Reset | Reset |
| `Muted` | açıklama, örnek, odakta olmayan kenar, kapalı kural | DIM | DIM | DIM | DIM |
| `Accent` | odaktaki kenar, parça, birincil düğme | LightCyan + BOLD | Blue + BOLD | BOLD | BOLD |
| `Ok` | `✓`, `+ eklenecek` | LightGreen | Green | Green | — |
| `Change` | `~ güncellenecek` | LightCyan | Blue | Cyan | — |
| `Danger` | `✗`, `- SİLİNECEK`, SİL eylemi, `[? …]`, Double kenar | LightRed + BOLD | Red + BOLD | Red + BOLD | BOLD |
| `Attention` | `⚠`, `!` çakışma, `? belirsiz` | LightMagenta + BOLD | Magenta + BOLD | Magenta + BOLD | BOLD |
| `Focus` | odaktaki parça, satır, düğme, sekme | REVERSED + BOLD | aynı | aynı | REVERSED + BOLD |
| `FocusIdle` | seçili satır, ama odak düğme çubuğunda (v1 `focus_dim`) | BOLD + UNDERLINED | aynı | aynı | aynı |
| `Header` | tablo başlık satırı | BOLD + UNDERLINED | aynı | aynı | aynı |
| `Zebra` | tek satırlar (yalnızca zengin kipte) | bg `Indexed(235)` | bg `Indexed(254)` | yok | yok |
| `BadgeInfo` | ` cfdns ` rozeti, uyarı şeridi | REVERSED + BOLD | aynı | aynı | aynı |
| `BadgeDanger` | ` DEĞİŞİKLİK MODU ` | REVERSED + Red + BOLD | aynı | REVERSED + Red + BOLD | REVERSED + BOLD |
| `Chip` | `[parça]` | Accent + UNDERLINED | aynı | UNDERLINED | UNDERLINED |
| `ChipEmpty` | `[? …]` | Danger + UNDERLINED | aynı | aynı | BOLD + UNDERLINED |
| `Disabled` | `‹düğme›` | DIM | DIM | DIM | DIM |

**Tema algılama** (`Theme::detect()`), sırayla:

1. `CFDNS_THEME=koyu|acik|notr` (`dark|light|neutral` de kabul edilir).
2. `COLORFGBG` (`15;0` koyu, `0;15` açık).
3. Hiçbiri yoksa **nötr** palet.

Diğer anahtarlar:

| Durum | Etki |
|---|---|
| `NO_COLOR` | Renk kapanır. |
| `CFDNS_ASCII=1` ya da UTF-8 dışı yerel ayar | ASCII kipi açılır (§2.7). |
| **Zengin kip**: tema biliniyor **ve** (`COLORTERM` truecolor/24bit **ya da** `TERM` içinde `256color`) **ve** `CFDNS_ZEBRA≠0` | Zebra çizilir. Zengin kip dışında zebra hiç çizilmez; hiçbir bilgi zebraya bağlı değildir. |

OSC 11 ile arka plan sorgusu **yapılmaz**, çünkü tmux'ta girdiye karakter sızdırır.

### 2.3 Kenarlık, başlık, odak

| Öğe | ratatui | Görünüm |
|---|---|---|
| Odakta olmayan panel | `Block::bordered().border_type(BorderType::Rounded).border_style(tok(Muted))` | `╭ Başlık ──╮` |
| Odaktaki panel | `.border_type(BorderType::Thick).border_style(tok(Accent))`, başlığın önüne `▶ ` | `┏▶ Başlık ━━┓` |
| Bilgi penceresi (parça penceresi, W-SOR…) | `Clear` + `Rounded` + kenar `Text`+BOLD | `╭ Kural 2 · K1 · Değer ──╮` |
| DNS'i değiştiren ya da durduran pencere (O1, W-DURDUR, W-UYGCIKIS) | `Clear` + `BorderType::Double` + `tok(Danger)` + başlıkta `⚠` | `╔ ⚠ Değişiklikleri uygula ══╗` |
| Sol başlık | `.title(Line::from(" Ad ").bold())` | |
| Sağ başlık | `.title(Line::from(..).right_aligned())`: sayaç, durum ya da gömülü `Tabs` (§2.4) | `━ «Cümle»│ Tablo │ Canlı │ TOML ━` |
| Alt başlık | `.title_bottom(..)`: satır içi düğmeler solda, konum ya da durum sağda | `┗[+ Koşul]━[+ Eylem]━…━ ✗ 1 sorun ┛` |
| Bölüm ayırıcı (panel içinde) | `widgets::rule` (`── Ad ───`, `Muted`) | |

### 2.4 Bileşen kataloğu (`src/tui/widgets/`)

Hepsi v1'in imza desenini izler: `render(f, area, theme, hits, layer, …)`. Tıklanabilir parçalarını HitMap'e
kendileri kaydeder; yerleşimin tek kaynağı çizimdir.

| Bileşen | Dosya | ratatui | Görevi |
|---|---|---|---|
| **Panel** | `panel.rs` (yeni) | `Block`, `BorderType`, `title`/`title_bottom`, `Line::right_aligned` | Kenarlık, başlık, gömülü sekmeler, alt kenar düğmeleri (`HitTarget::Inline`), iç alanı döndürür |
| **Tablo** | `table.rs` (yeni) | `Table`, `Row`, `Cell`, `TableState`, `HighlightSpacing::Always`, `row_highlight_style`, `highlight_symbol("▶ ")` | Başlık satırı, zebra, onay kutusu sütunu (`HitTarget::Check`), satır isabeti (`HitTarget::Row`), boş durum metni, isteğe bağlı Scrollbar. `ListCursor` ile çalışır. `check_list` bunun içine taşınır. |
| **Sekmeler** | `tabs.rs` (genişler) | `Tabs::new(..).select(i).divider("│").padding(" ", " ").highlight_style(tok(Focus))` | İki kip: bağımsız satır (kural şeridi, P1) ve **kenara gömülü** (panelin üst kenarında, ek satır harcamaz). Taşmada `◂ ▸` tıklanabilir okları çıkar. Seçili sekme `«»` yerine ters renktir; ASCII/NO_COLOR'da ayrıca `[ ]` içine alınır. |
| **Kaydırma çubuğu** | `scrollbar.rs` (yeni) | `Scrollbar::new(ScrollbarOrientation::VerticalRight).begin_symbol(Some("▲")).end_symbol(Some("▼")).track_symbol(Some("│")).thumb_symbol("█")`, `ScrollbarState` | Yalnızca içerik taşınca çizilir; `area.inner(Margin{vertical:1,horizontal:0})`. `▲/▼` 1 satır, ray 1 sayfa kaydırır (`HitTarget::ScrollStep`), sürükleme yoktur. Konum ayrıca alt başlıkta metin olarak yazar. |
| **İlerleme** | `gauge.rs` (yeni; `progress.rs` metin yedeği olarak kalır) | `LineGauge::default().line_set(symbols::line::THICK).filled_style(tok(Accent)).unfilled_style(tok(Muted))`, `Gauge::default().use_unicode(true).ratio(r).label(..)` | P0, U1, U2, G1/G2 başarı oranı, kurulum adımı, kayıt okuma. Oran her zaman ayrıca sayıyla yazar (`34 / 66`). |
| **Pencere** | `popup.rs` (yeni; `modal_frame` korunur) | `Clear`, `Layout::vertical([Length(h)]).flex(Flex::Center)` + yatay eşi | `Place::Center` ya da `Place::Below(rect)` (parçanın altına; sığmazsa üstüne). `dim` (katman 2'de arka plan soluklaşır), `BorderKind`, alt kenarda düğmeler. İç alanı döndürür. |
| **Cümle** | `sentence.rs` (yeni) | `Paragraph` yok; `Span`'lar elle yerleştirilir | `layout(&[Piece], width) -> Laid` saf fonksiyondur: parçaları bölmez, sözcük sınırında kırar, sığmayan parçayı `…` ile kısaltır, girinti tutar. `render` çizer ve her parça dikdörtgenini `HitTarget::Chip{group,index}` olarak kaydeder. |
| **Parça** | `sentence.rs` içinde | `Span` | `ChipState::{Normal, Focus, Empty, Error, Muted}` → `Chip`, `Focus`, `ChipEmpty`, `Danger` + ` ✗`, `Muted` |
| **Liste** | `list.rs` (yeni) | `List::new(items).highlight_symbol("▶ ").highlight_spacing(HighlightSpacing::Always)`, `ListItem::new(Text)` | Tek ya da iki satırlı öğeler (menü, başlangıç noktaları, yardım konuları), `HitTarget::Row` |
| **Anahtar-değer** | `kv.rs` (yeni) | `Line` | `Hesap : ornek` hizalı satırlar (O1, G1, H1 ayrıntıları) |
| **Rozet** | `badge.rs` (yeni) | `Span` | ` cfdns `, ` DEĞİŞİKLİK MODU `, `↺ GERİ ALMA`, `✓ geçerli`, `✗ 2 sorun`, `○ kapalı` |
| Düğme çubuğu, satır içi düğme | `button_bar.rs` (stil güncellenir) | `Span` | §2.6 |
| Metin alanı, tek seçim, açılır liste, Gelişmiş başlığı, ÖNCE/SONRA, boş durum, ayırıcı, mesaj | `field`, `radio`, `select`, `collapsible`, `before_after`, `empty`, `rule`, `message` (stil güncellenir) | | Davranışları v1 ile aynı kalır |

**Duyarlı yerleşim:** `widgets::size_class(area) -> SizeClass` döndürür.

| Sınıf | Koşul |
|---|---|
| `Narrow` | 80–99 sütun ya da 30 satırdan az |
| `Medium` | 100–119 sütun ve en az 30 satır |
| `Wide` | en az 120 sütun ve en az 34 satır |

80x24'ün altında X0 ekranı çıkar (v1). Bütün `Rect` hesapları `saturating_sub` kullanır.

### 2.5 Ekran çerçevesi (her ekranda)

| Satır | Bölge | v2 kuralı |
|---|---|---|
| 1 | **Üst çubuk** | ` cfdns ` rozeti (`BadgeInfo`) ve ardından `Toplu DNS Aracı │ Hesap: <ad> <durum> │ İş: <ad>[ *]`. Durum `Ok`/`Danger` renginde ve simgeli. Hesap bölümüne tık H1'i açar. En az 100 sütunda sağda soluk `F1 Yardım` yazar. |
| 2 | **Adım/konum + güvenlik cümlesi** | Akış ekranlarında: `Adım n/4  ✓ Hazırla ─ ● Önizle ─ ○ Onay ─ ○ Sonuç  · <güvenlik>`. Satır sığmazsa (DEĞİŞİKLİK MODU, GERİ ALMA) `Adım 3/4: Onay · …` kısa biçimi kullanılır. Diğer ekranlarda kırıntı yazar (`Ana menü › Geçmiş`); kırıntı parçalarına tıklanabilir. Güvenlik cümlesi zorunludur. |
| 3–4 | **Açıklama** | `ℹ …` ve `→ Şimdi: …`; gizlenemez. En az 30 satırda 4 satıra kadar büyür (v1). |
| 5 | **Uyarı şeridi** | Yalnızca uyarı varken çizilir (`BadgeInfo`, tek satır; iki ya da daha çok uyarıda `⚠ 2 uyarı — [Göster]` → W-UYARILAR). **Uyarı yoksa satır içeriğe verilir.** v1'deki `────` ayracının işini artık panel kenarları görür. |
| … | **İçerik** | Paneller |
| n-2 | **Mesaj satırı** | Solda mesaj (`• ✓ ⚠ ✗`, v1 süreleri). Sağda soluk bağlam: `Screen::context()` (ör. `Kural 2/3 · E1`). |
| n-1 | **Düğme çubuğu** | §2.6 |
| n | **Tuş ipucu** | Tuş adları BOLD, açıklamalar `Muted` |

### 2.6 Düğmeler

```rust
pub fn button_span(b: &ButtonSpec, st: BtnState, t: &Theme) -> Span<'static> {
    let label = match b.key { Some(k) => format!("{} ({k})", b.label), None => b.label.clone() };
    match st {
        BtnState::Disabled => Span::styled(format!("{}{label}{}", t.g.dis_l, t.g.dis_r), t.tok(Tok::Disabled)),
        BtnState::Pressed  => Span::styled(format!("[ {label} ]"), t.tok(Tok::Focus).remove_modifier(Modifier::BOLD)),
        BtnState::Focused  => Span::styled(format!("[ {label} ]"), t.tok(Tok::Focus)),
        _ if b.danger      => Span::styled(format!("[ {label} ]"), t.tok(Tok::Danger)),
        _ if b.primary     => Span::styled(format!("[ {label} ]"), t.tok(Tok::Accent)),
        _                  => Span::raw(format!("[ {label} ]")),
    }
}
```

- **Kenar düğmeleri** (`[+ Koşul]`, `[Kopyala]`) aynı fonksiyonla çizilir. Paneller bunları `Screen::inline_buttons()`
  ile bildirir.
- **Harf kısayolları** yalnızca `buttons() ∪ inline_buttons()` içinde görünür ve etkin bir düğme taşıyorsa çalışır.
  "Gizli kısayol yok" testi bu birleşime göre genişler.
- Sil düğmelerinin kısayolu yoktur.

### 2.7 Simgeler ve ASCII kipi

| Anlam | Unicode | ASCII |
|---|---|---|
| Kural açık / kapalı | `●` / `○` | `*` / `o` |
| Adım bitti / şimdi / sırada | `✓` / `●` / `○` | `OK` / `*` / `o` |
| Seçili satır imleci | `▶` | `>` |
| Sekme taşması | `◂ ▸` | `< >` |
| Kaydırma | `▲ █ │ ▼` | `^ # \| v` |
| Satır menüsü | `[…]` | `[...]` |
| Taşı | `↑ ↓` | `^ v` |
| Rounded / Thick / Double kenar | `╭╮╰╯─│` / `┏┓┗┛━┃` / `╔╗╚╝═║` | `+-\|` / `#=#` / `+=\|` |
| İlerleme | `━` / `─`, `█` / `░` | `#` / `-` |

- ASCII kipinde kenarlıklar `Theme::border_set(kind)` ile özel `border::Set` olarak çizilir.
- `asciify_buffer` tablosu yeni simgelerin hepsini kapsar.
- Emoji, daire içi rakam ve çift genişlikli karakter kullanılmaz. `⚠` VS16 olmadan yazılır.

### 2.8 Pencere boyutları

| Tür | 80x24 | 120x40 | Yer | Katman |
|---|---|---|---|---|
| Satır menüsü (`[…]`) | 40 x ≤8 | aynı | parçanın altı | 1 (arka plan soluklaşmaz; dışarı tık kapatır) |
| Sabit seçimli parça (nicelik, bağlaç, eylem türü, yoksa, birden çoksa) | 56–72 x ≤10 | aynı | parçanın altı | 1 |
| Metin + öneri listesi (ad, tip, değer, yeni değer, seçim) | 62–78 x ≤17 | 90 x ≤22 | ortada | 2 (arka plan soluklaşır) |
| Form (kapsam, Tüm ayarlar, Kaydet, W-ONBELLEK, başlangıç noktası) | 72–78 x ≤20 | 96 x ≤28 | ortada | 2 |
| Değiştiren pencere (O1, W-DURDUR, W-UYGCIKIS) | 78 x ≤18, Double | 90 x ≤22 | ortada | 2 |

Pencere sığmazsa küçülür ve içi kayar. Katman 2'de pencere dışına tık yok sayılır (v1).

---

## 3. Kural düzenleyici (E1)

### 3.1 Kavram modeli ve ekrandaki adlar

```text
İŞ (jobs/<ad>.toml)           ad, açıklama, hesap, Account ID, varsayılan kapsam
└─ KURALLAR (sıralı)          her biri: ad, ● açık / ○ kapalı, kendi kapsamı (isteğe bağlı)
   └─ Kural n
      ├─ EĞER [kapsam]                         rule.zones (None = işin kapsamı)
      ├─ K1..Km  koşul satırları, [VE]/[VEYA]  rule.join, conditions[]
      └─ İSE E1..Ek eylem satırları            actions[] (boş = yalnızca rapor)
```

Sözlüğe eklenen terimler (v1 §5.6'ya):

| Terim | Anlam |
|---|---|
| kural | — |
| koşul (K) | — |
| eylem (E) | — |
| parça | chip |
| kapsam | — |
| AYARLA / DEĞİŞTİR / SİL | upsert / replace / delete |
| "her kayıt için" | for_each |
| başlangıç noktası | şablon |
| canlı deneme | yerel dry-run |
| taslakta geri / ileri | Ctrl+Z / Ctrl+Y |
| yalnızca rapor | eylemsiz kural |

### 3.2 Akış

```text
Ana menü ─1─▶ E1 (yeni iş: başlangıç noktası listesi; ilk seçenek "Boş kural")
Kayıtlı işlerim ─E─▶ E1 (dosyadan; eski biçim → Kural 1, ℹ ile söylenir)
Önizleme ─E─▶ E1 (aynı taslak; odak, P1'de seçili kalemin kuralında ve eyleminde)
Alan adlarım ─[DMARC işi başlat]─▶ E1 (DMARC başlangıç noktası, K1 değeri dolu)
DNS kaydı ara ─[Bundan kural yap]/[Bunlarla iş başlat]─▶ E1 (K1 = tip, ad, değer)

E1 ─P─▶ P0 ─▶ P1 ─A─▶ O1 ─evet─▶ U1 ─▶ U2          (v1 ile aynı)
E1 ─S─▶ Kaydet penceresi ─▶ E1 (* kalkar)
E1 ─Esc─▶ (kaydedilmemişse W-KAYIT) ─▶ geldiği ekran
```

- Adım satırı: E1 = `Adım 1/4 ● Hazırla`.
- S1–S5, W-KOSULSUZ ve "Soru n/5" kalkar. Koşulsuz kural engellenmez; kartta uyarı olarak görünür (§3.8).

### 3.3 Yerleşim

| Sınıf | E1 düzeni |
|---|---|
| `Narrow` (80x24) | Üstte **kural şeridi** (1 satır, `Tabs`): `İş │ ● 1 ad ✓ │ ● 2 ad ✗1 │ ○ 3 ad │ + Kural`. Altında **kural paneli**: sekmeleri `Cümle │ Tablo │ Canlı │ TOML` kenara gömülü, alt kenarda kural düğmeleri. En altta **tek satır canlı özet**. `İş` sekmesi panelde iş ayarlarını ve kuralların özet tablosunu gösterir. |
| `Medium` | Solda 30 sütun genişliğinde **Kurallar** tablosu ve İş özeti; sağda kural paneli. Canlı deneme panelin sekmesinde kalır. |
| `Wide` (120x40) | Üç sütun: Kurallar ve İş (30) · kural paneli (esnek) · "Seçili parça" ve "Kural n dosyada" (30). Altta tam genişlikte **Canlı deneme** paneli (en az 7 satır, kalan yüksekliğin %25'i). |

80x24 satır bütçesi (uyarı şeridi yokken):

| Satırlar | Bölge |
|---|---|
| 1–4 | çerçeve |
| 5 | kural şeridi |
| 6–20 | kural paneli: 15 satır, 13'ü iç alan |
| 21 | canlı özet |
| 22–24 | mesaj, düğmeler, tuş ipucu |

Uyarı şeridi varsa panel 1 satır kısalır. Taşan panelde Scrollbar çıkar ve odak her zaman görünür tutulur.

### 3.4 Cümle grameri

Satır kalıpları. Sabit sözcükler düz, parçalar köşeli parantez içinde yazılır. Saf fonksiyon:
`text/rule_text.rs::sentence(&RuleDraft, &Ctx) -> Vec<Piece>`, tablo testlidir.

| Satır | Kalıp | Parça → alan |
|---|---|---|
| Kapsam | `EĞER [kapsam]` | `rule.zones`. None ise `[her alan adında]` ve soluk `(iş kapsamı: … · n)` yazar. |
| Koşul | `K{n} [VE/VEYA]? [ad] adlı [tip] kayıtlarından [nicelik] [değer] ise` | `name`, `record_type`, `quantifier`, `content{mode,value,case_sensitive}`. Bağlaç 2. koşuldan başlayarak görünür ve `rule.join` alanıdır. |
| Olumsuz koşul | `… [hiçbiri] [değer] uymuyorsa` + soluk `(= @ adında hiç MX kaydı YOKSA)` | `quantifier = none` |
| Koşul yok | `EĞER [kapsam]   (koşul yok: kapsamdaki her alan adı)` + satır içi `[+ Koşul ekle]` | `conditions = []` |
| Eylem: AYARLA | `İSE E{n} [tekrar]? [AYARLA] [ad] adlı [tip] kaydı → [yeni değer]`; altta şerit: `hangisi [seçim] · yoksa [ekle] · birden çoksa [çakışma say]` | upsert alanları |
| Eylem: DEĞİŞTİR | `E{n} [tekrar]? [DEĞİŞTİR] [ad] adlı [tip] kayıtlarından [seçim] olanları → [yeni değer]` | replace; `name` None ise `[her ad]` |
| Eylem: SİL | `E{n} [tekrar]? [SİL] [ad] adlı [tip] kayıtlarından [seçim] olanları`; satır `Danger` | delete |
| Ek ayarlar | Eylemin altında, yalnızca varsayılan dışında olanlar: `TTL [300] · proxy [açık] · öncelik [10] · not [..] · seçimde harf duyarlı` | `ttl`, `proxied`, `priority`, `comment`, `select.case_sensitive` |
| Tekrar | `[K1'in bulduğu HER kayıt için]`, eylem satırının başında (uzunsa kendi satırında); altında soluk örnek satırı `örn. K1 www.alpha.com.tr'yi bulursa → TXT www.alpha.com.tr` | `for_each = Some(n)`; None ise parça görünmez |
| Eylem yok | `İSE   (eylem yok: yalnızca rapor) [+ Eylem ekle]` | `actions = []` |
| Anlamı | Panelin altında `Rule::describe_tr()` tabanlı Türkçe cümle (`Muted`) | — |

Her satırın sonunda `[…]` satır menüsü durur. Menüde şunlar var: Tüm ayarlar…, Yukarı taşı, Aşağı taşı, Kopyala, Sil.

**Parça metinleri:**

| Alan | Değer | Metin |
|---|---|---|
| kapsam | None / `include=[ornek.com.tr]` / 3 ad / `include=[*.com.tr], exclude=[test-*]` / `active_only=false` | `her alan adında` / `ornek.com.tr alan adında` / `3 alan adında: a.com, b.com, …` / `*.com.tr alan adlarında (test-* hariç)` / `… (bekleyenler dahil)` |
| ad | `@`, `*`, `www`, `*.mail`, `mx.ornek.net.`, `[*]` | Aynen yazılır. Anlamı pencerede ve örnekte açıklanır. |
| ad (DEĞİŞTİR, SİL) | None | `her ad` |
| değer / seçim | any / exact / prefix / contains / regex | `değeri ne olursa` / `tam olarak 1.2.3.4` / `"v=spf1" ile başlayan` / `"google" içeren` / `regex /^10\./`; harf duyarlıysa sonuna ` (harf duyarlı)` eklenir |
| nicelik | any / all / none | `en az biri` / `hepsi` / `hiçbiri` |
| yoksa | create / skip | `ekle` / `dokunma` |
| birden çoksa | conflict / collapse / update_all | `çakışma say` / `ilkini güncelle, diğerlerini SİL` (Danger) / `hepsini güncelle` |
| TTL | None / 1 / n | `değişmez` (yeni kayıtta `otomatik`) / `otomatik` / `n sn` |
| boş zorunlu | — | `? seçin`, `? eski IP`, `? yeni değer`; ipucu metnini başlangıç noktası verir |

**Dil kuralı:** Kullanıcının yazdığı değerlere Türkçe ek eklenmez. `ornek.com'da` yerine `ornek.com alan adında`
yazılır.

### 3.5 E1 mockup'ları

**Yeni iş (80x24, uyarı şeridi var).** Başlangıç noktaları bir pencere değil, panelin içeriğidir. Hiçbir şey zorla
açılmaz.

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: (yeni) *
 Adım 1/4  ● Hazırla ─ ○ Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
 ℹ İş = sıralı kurallar. Kural = EĞER (kapsam, koşullar) İSE (eylemler).
 → Şimdi: boş bir kuralla başlayın ya da bir başlangıç noktası seçin.
 ⚠ TEST SUNUCUSU: istekler http://127.0.0.1:18923/client/v4 adresine gidiyor
 «İş» │ + Kural (N)                                          Kurallar: 0 · ✗ boş
┏▶ Başlangıç noktası seçin ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 9 seçenek ┓
┃ ▶ Boş kural                    Her parçayı kendiniz seçersiniz               ┃
┃   A kaydı IP'sini değiştir     Her alan adında A: eski IP → yeni IP          ┃
┃   Çapraz: X ise Y'yi ayarla    Bir kayda bak, başka bir kaydı değiştir       ┃
┃   Bulunan her kayıt için …     K1'in bulduğu her kayda ayrı değişiklik       ┃
┃   DMARC'ı standartlaştır       MX sunucusuna göre _dmarc TXT                 ┃
┃   SPF'i güncelle               @ adlı "v=spf1 …" TXT kaydı                   ┃
┃   MX sunucusunu değiştir       Eski e-posta sunucusu → yeni                  ┃
┃   Kayıt sil                    Seçtiğiniz kayıtları siler                    ┃
┃   Yalnız bul (rapor)           Eylemsiz kural: kimde var, listeler           ┃
┃                                                                              ┃
┃ ℹ Seçtiğiniz yalnızca BİR kural ekler; her parçası sonradan değişir,         ┃
┃   hiçbir alan kilitli değildir. Kural eklemek DNS'e dokunmaz.                ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
 Canlı · henüz kural yok
 • Boş kural: kapsam, koşul ve eylemleri siz eklersiniz.
 [> Ekle <]  ‹Önizle (P)›  ‹Kaydet (S)›  [ Geri ]
 ↑↓ hareket · Enter ekle · Tab sonraki · Esc geri · F1 yardım
```

**Kural 2, Cümle görünümü, anlık hata ve öneri düğmesi (80x24, uyarı şeridi yok).**

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 1/4  ● Hazırla ─ ○ Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
 ℹ Kurallar sırayla değerlendirilir; hepsi alan adının İLK haline bakar.
 → Şimdi: Kural 2'de "hangisi" eksik: «? seçin»'de Enter ya da öneriyi alın.
 İş │ ● 1 A taşıma ✓ │«● 2 A'ya göre SPF ✗1»│ ○ 3 MX yoksa ○ │ + Kural (N)
┏▶ ● 2 · A'ya göre SPF ━━━━━━━━━━━━━━━━━━━━━━━━━«Cümle»│ Tablo │ Canlı │ TOML ━┓
┃ EĞER [ornek.com.tr alan adında]                                              ┃
┃ K1   [@] adlı [A] kayıtlarından [en az biri] [tam olarak 203.0.113.10]       ┃
┃      ise                                                              […]    ┃
┃ İSE  E1 [AYARLA] [@] adlı [TXT] kaydı                                 […]    ┃
┃         → [v=spf1 ip4:203.0.113.10 include:_spf.google.com -all]             ┃
┃         hangisi «? seçin» · yoksa [ekle] · birden çoksa [çakışma say]        ┃
┃         ✗ TXT'de "hangisi" seçilmeli; yoksa aynı addaki doğrulama            ┃
┃           TXT'leri de değişir.  [ Öneri: "v=spf1" ile başlayan ]             ┃
┃                                                                              ┃
┃ Anlamı: ornek.com.tr alan adında @ adlı A kayıtlarından en az biri tam       ┃
┃ olarak 203.0.113.10 ise @ adlı TXT kaydı yeni değere getirilir.              ┃
┃                                                                              ┃
┃                                                                              ┃
┗[+ Koşul]━[+ Eylem]━[Kopyala]━[Sil]━[↑]━[↓]━[● Açık]━━━━━━━━━━━━━━━ ✗ 1 sorun ┛
 Canlı · ornek.com.tr: ✓ EVET · ~ 1 güncellenecek · önbellek 2 dk önce
 • «? seçin»: AYARLA'nın dokunacağı mevcut TXT kaydı.        Kural 2/3 · E1
 ‹Önizle (P)›  ‹Kaydet (S)›  [ + Kural (N) ]  [ Başlangıç… (B) ]  [ Geri ]
 Tab/←→ parça · ↑↓ satır · Enter düzenle · PgUp/PgDn kural · F1 yardım
```

**for_each, taşma ve Scrollbar.** Odak tekrar parçasında. Konum alt kenarda ayrıca metin olarak yazar.

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 1/4  ● Hazırla ─ ○ Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
 ℹ 4 kural, 1'i kapalı. Kapalı kural önizlemede ve uygulamada atlanır.
 → Şimdi: tekerlek ya da ↑↓ ile kaydırın; odak her zaman görünür kalır.
 İş │ ● 1 A taşıma ✓ │ ● 2 A'ya göre SPF ✓ │«● 3 Eski IP işaretle ✓»│ ○ 4 ◂ ▸
┏▶ ● 3 · Eski IP işaretle ━━━━━━━━━━━━━━━━━━━━━━«Cümle»│ Tablo │ Canlı │ TOML ━┓
┃ EĞER [her alan adında]   (iş kapsamı: tüm etkin alan adları · 66)            ▲
┃ K1   [*] adlı [A] kayıtlarından [en az biri] [tam olarak 203.0.113.10]       █
┃      ise                                                              […]    █
┃ İSE  E1 «K1'in bulduğu HER kayıt için»                                […]    █
┃         [AYARLA] [{match.sub}] adlı [TXT] kaydı                              █
┃         → [tasinacak-ip={match.content} zone={zone}]                         █
┃         hangisi ["tasinacak-ip=" ile başlayan] · yoksa [ekle]                █
┃         örn. K1 www.alpha.com.tr'yi bulursa → TXT www.alpha.com.tr           █
┃              = "tasinacak-ip=203.0.113.10 zone=alpha.com.tr"                 █
┃                                                                              █
┃ Anlamı: her alan adında, değeri tam olarak 203.0.113.10 olan HER A           │
┃ kaydı için aynı addaki "tasinacak-ip=" ile başlayan TXT ayarlanır.           │
┃ Uyarı yok. Önizlemede her kalemin notunda "her kayıt: www" yazar.            ▼
┗[+ Koşul]━[+ Eylem]━[Kopyala]━[Sil]━[↑]━[↓]━[● Açık]━━━━━━━━━━━━━━━━━ 1-13/15 ┛
 Canlı · 3 alan adında 4 eşleşme: + 4 eklenecek · önbellek 2 dk önce
 • Tekrar: eylem, K1'in bulduğu her A kaydı için ayrı uygulanır.  Kural 3/4
 [ Önizle (P) ]  [ Kaydet (S) ]  [ + Kural (N) ]  [ Başlangıç… (B) ]  [ Geri ]
 Tab/←→ parça · ↑↓ satır · Enter düzenle · PgUp/PgDn kural · F1 yardım
```

**İş sekmesi:** iş ayarları ve kuralların özet tablosu. Öneri 1'in "bütün kartlar"ının yerini tutar.

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 1/4  ● Hazırla ─ ○ Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
 ℹ İş ayarları ve kuralların özeti. Kurallar yukarıdan aşağı değerlendirilir.
 → Şimdi: bir kurala gidin (Enter) ya da işin varsayılan kapsamını seçin.
 «İş» │ ● 1 A taşıma ✓ │ ● 2 A'ya göre SPF ✓ │ ● 3 Eski IP ✓ │ ○ 4 ◂ ▸
┏▶ İş ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 4 kural · 1 kapalı ━┓
┃ Ad      [ip-ve-spf]            Hesap [ornek]        Account ID [—]           ┃
┃ Kapsam  [tüm etkin alan adları · 66]  (kendi kapsamı olmayan kurallar)       ┃
┃ Açıklama [A taşıma + ornek.com.tr SPF + işaretleme]                          ┃
┃ Dosya   jobs/ip-ve-spf.toml · kaydedilmedi *                                 ┃
┃ ── Kurallar ───────────────────────────────────────────────────────────────  ┃
┃    #  Açık  Kural              Ne yapar?                         Durum       ┃
┃ ▶  1  ●     A taşıma           A 203.0.113.10 → 198.51.100.20    ✓           ┃
┃    2  ●     A'ya göre SPF      ornek.com.tr: A @ ise SPF ayarla  ✓           ┃
┃    3  ●     Eski IP işaretle   her eşleşen ada TXT               ✓           ┃
┃    4  ○     MX yoksa           @ MX yoksa listele (rapor)        ○ kapalı    ┃
┃ Enter: kurala git · Space: aç/kapa · Alt+↑↓: sırayı değiştir                 ┃
┃                                                                              ┃
┃                                                                              ┃
┗[Farklı kaydet…]━[Örnek dosya yaz…]━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ ✓ geçerli ┛
 Canlı · 66 alan adı okundu · 5'inde en az bir kural uydu · önbellek 2 dk
 • Kapsam: kendi kapsamı olmayan kurallar bu alan adlarına bakar.
 [ Önizle (P) ]  [ Kaydet (S) ]  [ + Kural (N) ]  [ Başlangıç… (B) ]  [ Geri ]
 ↑↓ kural · Enter git · Space aç/kapa · Alt+↑↓ taşı · Tab sonraki · F1
```

**Tablo görünümü:** aynı parçalar sütunlar halinde. Hücre ile parça aynı kimliği ve aynı pencereyi kullanır.

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 1/4  ● Hazırla ─ ○ Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
 ℹ Tablo görünümü: aynı kural, sütunlar halinde. Değişiklikler ortaktır.
 → Şimdi: ↑↓ satır, ←→ hücre, Enter düzenle.
 İş │ ● 1 A taşıma ✓ │«● 2 A'ya göre SPF ✓ »│ ○ 3 MX yoksa ○ │ + Kural (N)
┏▶ ● 2 · A'ya göre SPF ━━━━━━━━━━━━━━━━━━━━━━━━━ Cümle │«Tablo»│ Canlı │ TOML ━┓
┃ Kapsam [ornek.com.tr]                  Bağlaç [VE]   Açık [●]                ┃
┃ ── Koşullar ──────────────────────────────────────────────────────────────   ┃
┃    #   Tip   Ad   Kaç kayıt   Karşılaştırma  Değer               Durum       ┃
┃ ▶  K1  A     @    en az biri  tam olarak    «203.0.113.10»      ✓            ┃
┃ ── Eylemler ───────────────────────────────────────────────────────────────  ┃
┃    #   İşlem   Tip  Ad  Hangisi            Yeni değer             Durum      ┃
┃    E1  AYARLA  TXT  @   ile başlar v=spf1  v=spf1 ip4:203.0.11…   ✓          ┃
┃                                                                              ┃
┃ Hücre = cümledeki parçanın aynısı: Enter aynı pencereyi açar.                ┃
┃ Ayrıntı (TTL, proxy, yoksa, birden çoksa…): satırda [D] ya da […].           ┃
┃                                                                              ┃
┃                                                                              ┃
┃                                                                              ┃
┗[+ Koşul]━[+ Eylem]━[Kopyala]━[Sil]━[↑]━[↓]━[● Açık]━━━━━━━━━━━━━━━ ✓ geçerli ┛
 Canlı · ornek.com.tr: ✓ EVET · ~ 1 güncellenecek · önbellek 2 dk önce
 • K1 › Değer: kaydın içeriği bununla karşılaştırılır.       Kural 2/3 · K1
 [ Önizle (P) ]  [ Kaydet (S) ]  [ + Kural (N) ]  [ Başlangıç… (B) ]  [ Geri ]
 ↑↓ satır · ←→ hücre · Enter düzenle · D ayrıntı · PgUp/PgDn kural · F1
```

**Canlı sekmesi:** okunmuş kayıtlarla yerel deneme.

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 1/4  ● Hazırla ─ ○ Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
 ℹ Canlı deneme: okunmuş kayıtlarla kural YERELDE denenir. DNS değişmez.
 → Şimdi: sonucu inceleyin; Cümle sekmesinde değiştirdikçe burası yenilenir.
 İş │ ● 1 A taşıma ✓ │ ● 2 A'ya göre SPF ✓ │«● 3 Eski IP işaretle ✓»│ ○ 4 ◂ ▸
┏▶ ● 3 · Eski IP işaretle ━━━━━━━━━━━━━━━━━━━━━━ Cümle │ Tablo │«Canlı»│ TOML ━┓
┃ Alan adları: (•) kapsamın tümü (66)  ( ) seçtiklerim [+ Seç…]                ┃
┃ Görünüm: «Bu kural»│ Tüm kurallar          Kayıtlar 2 dk önce [ Yenile (Y) ] ┃
┃    Alan adı        Sonuç            Kayıt         Not                        ┃
┃ ▶  alpha.com.tr    + eklenecek      TXT @         her kayıt: @               ┃
┃    alpha.com.tr    + eklenecek      TXT www       her kayıt: www             ┃
┃    beta.com        + eklenecek      TXT www       her kayıt: www             ┃
┃    ornek.com.tr    + eklenecek      TXT @         her kayıt: @               ┃
┃    delta.org       · HAYIR          —             K1: A * = … yok            ┃
┃ ── alpha.com.tr · neden? ─────────────────────────────────────────────────   ┃
┃ Kural 3 'Eski IP işaretle': EVET — A * any exact "203.0.113.10": EVET        ┃
┃ Kesin sonuç [ Önizle ]'de: kayıtlar yeniden okunur. DNS'e dokunulmaz.        ┃
┃                                                                              ┃
┃                                                                              ┃
┗[Alan adı seç… (+)]━[Tüm kurallar]━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 1-5 / 5 ┛
 Canlı · 66 alan adı: ✓ 3 eşleşti · + 4 eklenecek · ! 0 çakışma
 • Bu sekmede hiçbir şey değişmez; sonuçlar okunmuş kayıtlara göredir.
 [ Önizle (P) ]  [ Kaydet (S) ]  [ + Kural (N) ]  [ Başlangıç… (B) ]  [ Geri ]
 ↑↓ satır · Enter neden? · ←→ görünüm · Y yenile · PgUp/PgDn kural · F1
```

**TOML sekmesi:** salt okunur, Scrollbar'lı. Taslak geçersizse geçersiz alanlar `# ✗ …` yorum satırıyla gösterilir.

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 1/4  ● Hazırla ─ ○ Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
 ℹ Bu kuralın dosyaya yazılacak hali (salt okunur). Düzenleme Cümle'den.
 → Şimdi: kaydırarak inceleyin. Metin seçmek için Shift + fare.
 İş │ ● 1 A taşıma ✓ │«● 2 A'ya göre SPF ✓ »│ ○ 3 MX yoksa ○ │ + Kural (N)
┏▶ ● 2 · A'ya göre SPF ━━━━━━━━━━━━━━━━━━━━━━━━━ Cümle │ Tablo │ Canlı │«TOML»━┓
┃ [[rules]]                                                                    ▲
┃ name = "A'ya göre SPF"                                                       █
┃ zones = { include = ["ornek.com.tr"] }                                       █
┃                                                                              █
┃ [[rules.conditions]]                                                         █
┃ type = "A"                                                                   █
┃ name = "@"                                                                   █
┃ content = { mode = "exact", value = "203.0.113.10" }                         █
┃                                                                              █
┃ [[rules.actions]]                                                            │
┃ kind = "upsert"                                                              │
┃ type = "TXT"                                                                 │
┃ name = "@"                                                                   ▼
┗[Tüm işin TOML'u]━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 1-13 / 18 ┛
 Canlı · ornek.com.tr: ✓ EVET · ~ 1 güncellenecek · önbellek 2 dk önce
 • Kaydedince dosya hep [[rules]] biçiminde yazılır.
 [ Önizle (P) ]  [ Kaydet (S) ]  [ + Kural (N) ]  [ Başlangıç… (B) ]  [ Geri ]
 ↑↓ PgUp/PgDn kaydır · ←→ sekme · Esc geri · F1 yardım
```

**Geniş düzen (120x40).**

```text 120x40
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 1/4  ● Hazırla ─ ○ Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
 ℹ İş = sıralı kurallar. Kural = EĞER (kapsam, koşullar) İSE (eylemler). Hiçbir alan kilitli değildir.
 → Şimdi: Kural 2'de "hangisi" eksik: [? seçin]'e tıklayın ya da öneriyi kabul edin.
 ⚠ TEST SUNUCUSU: istekler http://127.0.0.1:18923/client/v4 adresine gidiyor
╭ Kurallar 4 ────────────────╮┏▶ ● 2 · A'ya göre SPF ━━━━━━━━━━━━━«Cümle»│ Tablo │ TOML ━┓╭ Seçili parça ──────────────╮
│   #  Kural            Durum│┃ EĞER [ornek.com.tr alan adında]                          ┃│ K1 › Değer                 │
│   1 ● A taşıma        ✓    │┃ K1   [@] adlı [A] kayıtlarından [en az biri]             ┃│ tam olarak 203.0.113.10    │
│ ▶ 2 ● A'ya göre SPF   ✗1   │┃      «tam olarak 203.0.113.10» ise                    […]┃│ Anlamı: @ adlı A kayıt-    │
│   3 ● Eski IP işaret… ✓    │┃ İSE  E1 [AYARLA] [@] adlı [TXT] kaydı                 […]┃│ larından en az biri bu     │
│   4 ○ MX yoksa        ○    │┃         → [v=spf1 ip4:203.0.113.10 include:_spf.goo…]    ┃│ değerse koşul sağlanır.    │
│                            │┃         hangisi [? seçin] · yoksa [ekle]                 ┃│ Görülen (kapsamda):        │
│ Sıra önemli: iki kural     │┃         birden çoksa [çakışma say]                       ┃│  203.0.113.10   1 alan adı │
│ aynı kaydı hedeflerse      │┃         ✗ TXT'de "hangisi" seçilmeli; yoksa aynı         ┃│ Tüm hesapta:               │
│ ikincisi çakışma olur.     │┃           addaki doğrulama TXT'leri de değişir.          ┃│  203.0.113.10   3 alan adı │
│ Kurallar birbirinin        │┃           [ Öneri: "v=spf1" ile başlayan ]               ┃│  198.51.100.20  1 alan adı │
│ sonucunu görmez; hepsi     │┃                                                          ┃│ Enter: değiştir            │
│ İLK duruma bakar.          │┃ Anlamı: ornek.com.tr alan adında @ adlı A                ┃╰────────────────────────────╯
╰[+ Kural]─[Başlangıç…]──────╯┃ kayıtlarından en az biri tam olarak 203.0.113.10         ┃╭ Kural 2 dosyada ───────────╮
╭ İş ────────────────────────╮┃ ise @ adlı TXT kaydı yeni değere getirilir.              ┃│ [[rules]]                  │
│ Ad     [ip-ve-spf]         │┃                                                          ┃│ name = "A'ya göre SPF"     │
│ Hesap  [ornek]             │┃                                                          ┃│ zones = { include = [      │
│ Kapsam [tüm etkin · 66]    │┃                                                          ┃│   "ornek.com.tr"] }        │
│ Acc.ID [—]                 │┃                                                          ┃│ [[rules.conditions]]       │
│ Dosya  jobs/ip-ve-spf.toml │┃                                                          ┃│ type = "A"                 │
│        kaydedilmedi *      │┃                                                          ┃│ name = "@"                 │
│ Anahtar: [parça] düzenlenir│┃                                                          ┃│ content = { mode = "exact",│
│ [? …] doldurulmalı ✗ sorun │┃                                                          ┃│   value = "203.0.113.10" } │
│ ○ kapalı kural             │┃                                                          ┃│ (tamamı TOML sekmesinde)   │
╰[İş ayarları…]──────────────╯┗[+ Koşul]━[+ Eylem]━[Kopyala]━[Sil]━[↑]━[↓]━━━━━━━━━━ ✗ 1 ┛╰────────────────────────────╯
╭ Canlı deneme · Kural 2 · okunmuş kayıtlarla, hiçbir şey değişmez ───────────────── kayıtlar 2 dk önce [ Yenile (Y) ] ╮
│ Alan adları: (•) kapsamın tümü  ( ) seçtiklerim [+ Seç…]          Görünüm: «Bu kural»│ Tüm kurallar                  │
│    Alan adı        Eşleşti   Sonuç              Kayıt     Önce → Sonra                                               │
│ ▶  ornek.com.tr    ✓ EVET    ~ güncellenecek    TXT @     v=spf1 ip4:192.0.2.1 -all → v=spf1 ip4:203.0.113.10 incl…  │
│    alpha.com.tr    · kapsam dışı (kural yalnız ornek.com.tr'de çalışır)                                              │
│ ✓ 1 eşleşti · ~ 1 güncellenecek · ! 0 çakışma · Kesin sonuç [ Önizle ]'de (kayıtlar yeniden okunur).                 │
╰──────────────────────────────────────────────────────────────────────────────────────────────────────────────────────╯
 • K1 › Değer: kaydın içeriği bununla karşılaştırılır.                                         Kural 2/4 · K1 · ✗ 1
 ‹Önizle (P)›  ‹Kaydet (S)›  [ Farklı kaydet… ]  [ + Kural (N) ]  [ Başlangıç… (B) ]  [ Geri ]
 Tab/←→ parça · ↑↓ satır · Enter düzenle · Space aç/kapa · Alt+↑↓ taşı · Ctrl+Z taslakta geri · F5 canlı · F1 yardım
```

### 3.6 Parça pencereleri

**Ortak davranış:** Pencereler `widgets::popup` ile çizilir ve E1'in **kendi** durumudur (`EditorState.popup`).
Shell'in `ModalKind`'ı kullanılmaz, çünkü pencerenin sonucu taslağı doğrudan değiştirir. Çizim HitMap'te katman 2'yi
kullanır.

| Konu | Davranış |
|---|---|
| Başlık | Her zaman yeri söyler: `Kural 2 · K1 · Değer`. |
| Yazma | Tuşlar metin alanına gider (`focus_in_text() = true`). ↑↓ öneri listesinde gezer ve seçileni alana yazar. Listede olmayan her değer yazılabilir; liste yalnızca öneridir. |
| Tamam | `Enter`. **Hatalı değerde de basılabilir**: taslak geçersiz durumu tutar ve parça `✗` gösterir. Hiçbir alan kilitlenmez. |
| Vazgeç | `Esc`; taslak değişmez ve yürüyüş biter. |
| Tab sırası | metin alanı → liste → onay kutuları → Tamam → Vazgeç |
| Mesaj satırı | Her pencerede `• Tamam yalnızca taslağı değiştirir; DNS'e dokunmaz.` yazar. |
| Öneriler | `RecordCache` varsa (§3.9) iki bölüm: `bu kapsamda` ve `tüm hesapta`, sayılarıyla (`203.0.113.10 · 3 alan adı · 4 kayıt`). En çok görülen üstte. Önbellek yoksa tek satır: `Öneriler için kayıtlar okunmadı. [ Kayıtları oku… ]` (W-ONBELLEK). Ad ve tip pencerelerinde sabit girişler her zaman vardır. |
| Canlı satırlar | Pencerenin altında yazarken güncellenen `Anlamı:` ve `Örnek:` satırları. Örnek, kapsamdaki ilk alan adıyla `render_placeholders` üzerinden **motorla aynı** sonucu gösterir. |

Değer penceresi, ekranın üzerinde:

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 1/4  ● Hazırla ─ ○ Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
 ℹ Kurallar sırayla değerlendirilir; hepsi alan adının İLK haline bakar.
 → Şimdi: Kural 2'de "hangisi" eksik: «? seçin»'de Enter ya da öneriyi alın.
 İş │ ● 1╭ Kural 2 · K1 · Değer ──────────────────────────────────────╮(N)
┏▶ ● 2 · │ Nasıl karşılaştırılsın?                                    ││ TOML ━┓
┃ EĞER [o│ ▶ tam olarak        birebir aynı (önerilen)                │        ┃
┃ K1   [@│   … ile başlayan    örn. v=spf1                            │]       ┃
┃      is│   … içeren          değerin herhangi bir yerinde           │ […]    ┃
┃ İSE  E1│   düzenli ifade     regex, ileri düzey                     │ […]    ┃
┃        │   fark etmez        değeri ne olursa olsun                 │        ┃
┃        │ Değer [ 203.0.113.10▏_______________________ ]  ✓ IPv4     │        ┃
┃        │ [ ] Büyük/küçük harf ayrımı yap                            │        ┃
┃        │ ── Öneriler: bu kapsamda (ornek.com.tr) ───────────        │        ┃
┃        │   203.0.113.10                 1 alan adı · @              │        ┃
┃ Anlamı:│ ── Tüm hesapta ─────────────────────────────────────       │m       ┃
┃ olarak │   203.0.113.10       3 alan adı · 4 kayıt                  │        ┃
┃        │   198.51.100.20      1 alan adı · 1 kayıt                  │        ┃
┃        │ Anlamı: @ adlı A kayıtlarından en az biri tam olarak       │        ┃
┗[+ Koşul│         "203.0.113.10" ise.                                │1 sorun ┛
 Canlı · ╰───────────────────────────────────── [ Tamam ]  [ Vazgeç ] ╯
 • Tamam yalnızca taslağı değiştirir; DNS'e dokunmaz.
 ‹Önizle (P)›  ‹Kaydet (S)›  ‹+ Kural (N)›  ‹Başlangıç… (B)›  ‹Geri›
 Yazı alanındasınız · ↑↓ öneri · Tab sonraki · Enter tamam · Esc vazgeç
```

Diğer pencereler (kutu olarak):

```text
╭ Kural 2 · K1 · Kayıt adı ──────────────────────────────────────╮
│ Yazın ya da listeden seçin:                                    │
│ [ www▏__________________________________ ]  ✓ tek ad           │
│ ▶ @          alan adının kendisi                               │
│   *          alan adındaki HER ad (@ dahil)                    │
│   www        www.<alan adı>              hesapta 58 alan adı   │
│   _dmarc     _dmarc.<alan adı>           hesapta 60 alan adı   │
│   *.mail     "mail" ile biten alt adlar (desen)                │
│   srv-*      "srv-" ile başlayan adlar (desen)                 │
│   ad.com.    sonda nokta: tam ad, alan adı eklenmez            │
│   [*]        adı tam olarak "*" olan kayıt (joker kayıt)       │
│ Örnek: alpha.com.tr için → www.alpha.com.tr                    │
╰───────────────────────────────────────── [ Tamam ]  [ Vazgeç ] ╯
```

```text
╭ Kural 2 · K1 · Kayıt tipi ─────────────────────────────╮
│ [ A▏______ ]  listede olmayan tipi de yazabilirsiniz   │
│ ▶ A       IPv4 adresi          hesapta 64 alan adı     │
│   AAAA    IPv6 adresi          hesapta 3               │
│   CNAME   takma ad             hesapta 41              │
│   MX      e-posta sunucusu     hesapta 66              │
│   TXT     metin (SPF, DMARC, doğrulama)                │
│   NS  SRV  CAA  PTR  HTTPS  SVCB  URI                  │
╰───────────────────────────────── [ Tamam ]  [ Vazgeç ] ╯
```

```text
╭ Kural 2 · K1 · Kaç kayıt uymalı? ──────────────────────────────╮
│ @ adlı A kayıtlarından …                                       │
│ ▶ en az biri   uyuyorsa                     (varsayılan)       │
│   hepsi        uyuyorsa (en az bir kayıt olmalı)               │
│   hiçbiri      uymuyorsa ya da hiç kayıt yoksa (olumsuz)       │
╰───────────────────────────────────────── Enter seç · Esc kapat ╯
```

```text
╭ Kural 2 · Koşullar nasıl birleşsin? ───────────────────────────╮
│ ▶ VE     koşulların HEPSİ sağlanmalı                           │
│   VEYA   koşullardan EN AZ BİRİ yeterli                        │
│ Bir kuralda tek bağlaç olur: değiştirince bu kuraldaki tüm     │
│ bağlaçlar birlikte değişir. Karışık mantık için kuralı         │
│ kopyalayın: iki ayrı kural = "ya bu ya şu".                    │
╰───────────────────────────────────────── Enter seç · Esc kapat ╯
```

```text
╭ Kural 2 · Hangi alan adlarında? ─────────────────────────────────────╮
│ ( ) İşin varsayılan kapsamı: tüm etkin alan adları (66)              │
│ (•) Yalnız şunlar:                                                   │
│     Ara [ ornek▏__________ ]                     2 / 66 gösteriliyor │
│     ▶ [x] ornek.com.tr          ✓ etkin   MX mail.example.net        │
│       [ ] ornek.net             ✓ etkin   MX mx.google.com           │
│     ya da desen [ __________ ]  hariç [ __________ ]  örn. *.com.tr  │
│     [x] Yalnız etkin (active) alan adları                            │
│ Sonuç: bu kural 1 alan adına bakacak: ornek.com.tr                   │
╰─────────────────────────────────────────────── [ Tamam ]  [ Vazgeç ] ╯
```

- **Kapsam penceresi:**
  - Yazmak, radyo düğmesini kendiliğinden "Yalnız şunlar"a çeker ve listeyi süzer.
  - Ara alanında `Enter`:
    - süzülmüş listede tek ad kaldıysa onu işaretler ve Tamam yapar;
    - liste yüklenmemişse ya da eşleşme yoksa yazılanı `include` desenine ekler. Liste yüklüyse ve eşleşme yoksa
      `⚠ listede yok (yazım?)` uyarısı çıkar (engellemez).
  - Desen, hariç ve "yalnız etkin" alanlarıyla `ZoneSelector`'ün tamamı kapsanır.
  - İş satırındaki `Kapsam [..]` aynı pencereyi "işin varsayılan kapsamı" kipinde açar.
  - Liste `app.zone_cache`'ten gelir; yoksa `QueryKind::Zones` ile yüklenir (`… alan adları yükleniyor`).

```text
╭ Kural 2 · E1 · Eylem türü ───────────────────────────────────────────╮
│ Ne yapılsın?                                                         │
│ ▶ AYARLA     kaydı bu değere getir; yoksa ekle (upsert)              │
│   DEĞİŞTİR   seçilen kayıtların değerini değiştir (replace)          │
│   SİL        seçilen kayıtları sil (delete)                          │
│ Tür değişince tip, ad, değer ve seçim KORUNUR; yeni türde            │
│ kullanılmayanlar "Tüm ayarlar"da soluk durur, silinmez.              │
╰─────────────────────────────────────────────── Enter seç · Esc kapat ╯
```

```text
╭ Kural 2 · E1 · Yeni değer ─────────────────────────────────────────────────╮
│ [ v=spf1 ip4:203.0.113.10 include:_spf.{zone}▏ -all______________ ]        │
│ → ornek.com.tr için: v=spf1 ip4:203.0.113.10 include:_spf.ornek.com.tr -all│
│ Yer tutucu ekle (imlecin olduğu yere; { yazınca da açılır):                │
│ ▶ {zone}           alan adı                      ✓ kullanılabilir          │
│   {old}            kaydın mevcut değeri          yalnız DEĞİŞTİR'de        │
│   {1} … {9}        regex yakalama grupları       DEĞİŞTİR + regex seçim    │
│   {match.sub}      bulunan kaydın kısa adı       yalnız "her kayıt için"   │
│   {match.name}     bulunan kaydın tam adı        yalnız "her kayıt için"   │
│   {match.content}  bulunan kaydın değeri         yalnız "her kayıt için"   │
│   {match.type}     bulunan kaydın tipi           yalnız "her kayıt için"   │
│ Öneri: hesaptaki @ TXT değerleri (v=spf1 … 12 alan adı)   [ Göster ]       │
╰───────────────────────────────────────────────────── [ Tamam ]  [ Vazgeç ] ╯
```

- **Yer tutucular:**
  - Kullanılamayanlar gizlenmez; soluk kalır ve nedenini yazar.
  - Yine de eklenebilirler; o zaman parça `✗` gösterir ve öneri düğmesi çıkar: `[ K1 için "her kayıt"ı aç ]`.
  - `{match.*}` seçilince, `for_each` boşsa ve kuralda tek koşul varsa pencere bunu önceden yazar
    (`seçince: Tekrar = K1`). Tamam'dan sonra `for_each = 1` yapılır ve mesaj satırında söylenir. Söylemeden hiçbir şey
    değiştirilmez.

```text
╭ Kural 3 · E1 · Kaç kez uygulansın? ──────────────────────────────────╮
│ (•) Alan adı başına bir kez                                          │
│ ( ) Bir koşulun bulduğu HER kayıt için ayrı ayrı:                    │
│     ▶ K1  * adlı A kayıtlarından en az biri tam olarak 203.0.113.10  │
│       K2  (yok)                                                      │
│ Açıkken ad ve değerde kullanılabilir: {match.sub} {match.name}       │
│ {match.content} {match.type}. Örn. ad [{match.sub}] → www, mail, @   │
╰─────────────────────────────────────────────── [ Tamam ]  [ Vazgeç ] ╯
```

```text
╭ Kural 2 · E1 · Tüm ayarlar ────────────────────────────────────────────────╮
│   Ayar                 Değer                      Açıklama                 │
│ ▶ Hangi kayıt (seçim)  ["v=spf1" ile başlayan]   dokunulacak mevcut kayıt  │
│   Seçimde harf ayrımı  [hayır]                                             │
│   Kayıt yoksa          [ekle]                     ekle / dokunma           │
│   Birden çoksa         [çakışma say, dokunma]     ilkini güncelle +        │
│                                                   diğerlerini SİL / hepsi  │
│   Tekrar               [alan adı başına bir kez]  ya da K1'in her kaydı    │
│   TTL                  [değişmez]                 yeni kayıtta otomatik    │
│   Öncelik              —                          yalnız MX/SRV/URI        │
│   Not (yorum)          [—]                        Cloudflare yorumu        │
│ ── Bu eylemde gizli ─────────────────────────────────────────────────      │
│   Proxy                yalnız A/AAAA/CNAME (bu eylem TXT)   [ Göster ]     │
╰───────────────────────────────────────────────────── [ Tamam ]  [ Vazgeç ] ╯
```

- **"Tüm ayarlar"** bir `Table`'dır ve bir eylemin bütün alanlarını içerir.
  - Bir satırda `Enter`, o ayarın küçük penceresini açar.
  - **"Bu eylemde gizli"** bölümü, seçili tür ya da tipte anlamı olmayan alanları nedenleriyle listeler.
  - `[ Göster ]` ile yine de ayarlanabilirler; o zaman kart `✗` gösterir ve değer sessizce atılmaz.
  - Koşul satırı için aynı pencere şunları gösterir: tip, ad, karşılaştırma, değer, harf duyarlılığı, nicelik, ve
    desene uyan örnek adlar (`alpha.com.tr'de uyan adlar: @, www`).
  - Bu pencere v1'in `cond_form.rs` / `action_form.rs` formlarının yerini alır (§6.4).

```text
╭ Kural 2 · E1 ────────────────────────╮
│ ▶ Tüm ayarlar…           D           │
│   Yukarı taşı            Alt+↑       │
│   Aşağı taşı             Alt+↓       │
│   Kopyala                            │
│   Sil                                │
╰─────────────────────────── Esc kapat ╯
```

```text
╭ Kural ekle · başlangıç noktası ────────────────────────────────╮
│ ▶ Boş kural                    Her parçayı kendiniz seçersiniz │
│   A kaydı IP'sini değiştir     Her alan adında A: eski → yeni  │
│   Çapraz: X ise Y'yi ayarla    Bir kayda bak, başkasını ayarla │
│   Bulunan her kayıt için …     K1'in bulduğu her kayda ayrı    │
│   DMARC'ı standartlaştır       MX'e göre _dmarc TXT            │
│   SPF'i güncelle               @ adlı "v=spf1 …" TXT           │
│   MX sunucusunu değiştir       Eski e-posta sunucusu → yeni    │
│   Kayıt sil                    Seçtiğiniz kayıtları siler      │
│   Yalnız bul (rapor)           Eylemsiz kural: kimde var?      │
│   Seçili kuralı çoğalt         Kural 2'nin kopyası             │
│ ℹ Yeni kural, seçili kuralın altına eklenir.                   │
╰─────────────────────────────────────── Enter ekle · Esc vazgeç ╯
```

```text
╭ İşi kaydet ──────────────────────────────────────────────────────────╮
│ İş adı    [ ip-ve-spf▏_______________ ]  ✓ geçmişte bu adla görünür  │
│ Açıklama  [ A taşıma + ornek.com.tr SPF __________________________ ] │
│ Dosya     jobs/ip-ve-spf.toml                         [ Değiştir… ]  │
│ ℹ Kaydetmek DNS kayıtlarına dokunmaz. Dosya [[rules]] biçiminde      │
│   yazılır; eski biçimli dosyayı eski cfdns sürümleri okuyamaz.       │
╰────────────────────────────────────────────── [ Kaydet ]  [ Vazgeç ] ╯
```

```text
╭ Kayıtları okuyalım mı? ──────────────────────────────────────╮
│ Öneriler ve canlı deneme için DNS kayıtlarını bir kez        │
│ okumam gerekiyor.                                            │
│  • 66 alan adı · 66 istek · tahmini 10 sn                    │
│  • Yalnızca OKUR; hiçbir kayıt değişmez.                     │
│  • Bellekte tutulur, diske yazılmaz; [ Yenile ] tazeler.     │
│ [> Hepsini oku <]  [ Yalnız kapsamdakiler ]  [ Şimdi değil ] │
╰──────────────────────────────────────────────────────────────╯
```

### 3.7 Başlangıç noktaları ve yürüyüş

**Yürüyüş:**

| Konu | Kural |
|---|---|
| Başlama | Bir başlangıç noktası eklenince ya da `[+ Koşul]`/`[+ Eylem]` basılınca başlar. |
| İlerleme | Her Tamam'dan sonra listedeki **sonraki parçanın penceresi kendiliğinden açılır**. Pencere önerilen değeri seçili getirir; `Enter` kabul eder. |
| Esc | Yürüyüşü bitirir. Girilenler kalır, eksikler `[? …]` olarak görünür. |
| Yürüyüş dışında | Tamam odağı sonraki boş parçaya taşır, ama pencereyi açmaz. Boş parça yoksa odak `[+ Koşul ekle]` / `[+ Eylem ekle]`'ye, o da yoksa aynı parçada kalır. `→ Şimdi:` satırı varılan yeri söyler. |
| Yeni koşul satırı | Tip (son kullanılan; ilk kez `A`) → Ad (`@`) → Değer (mod `tam olarak`). Nicelik sorulmaz (`en az biri`). |
| Yeni eylem satırı | Tür (`AYARLA`) → Tip → Ad (AYARLA'da `@`, DEĞİŞTİR/SİL'de `her ad`) → (DEĞİŞTİR/SİL: Seçim) → (AYARLA/DEĞİŞTİR: Yeni değer) → (AYARLA ve tip TXT: Hangisi, **değerden önerilir**). |
| Hangisi önerisi | TXT değerinin ilk `=` işaretine kadarki kısmı (`=` dahil) `ile başlayan` olarak önerilir: `v=spf1`, `v=DMARC1`, `tasinacak-ip=`. `v=spf1` ve `v=DMARC1` boşluk ya da `;`'e kadar alınır. Diğer tiplerde öneri `tam olarak <mevcut değer>` (önbellekten) ya da boştur. |
| Seçim önerisi (DEĞİŞTİR/SİL) | Kuralda aynı tipte bir koşul varsa ilk öneri onun değeridir (`tam olarak 203.0.113.10 (K1'deki değer)`). |

**Başlangıç noktaları** (`templates.rs`, `fn rule(StartPoint, &Prefill) -> (RuleDraft, Vec<ChipRef> /*yürüyüş*/)`).
v1 §4.3 varsayılanları korunur:

| # | Ad | Eklenen kural (ad · parçalar) | Yürüyüş |
|---|---|---|---|
| 1 | Boş kural | `""` · kapsam None, koşul yok, eylem yok | yok; odak kapsam parçasında |
| 2 | A kaydı IP'sini değiştir | `A taşıma` · K1 `A * en az biri tam olarak ?` · E1 `DEĞİŞTİR A * seçim tam olarak ? → ?` | K1 değer → E1 seçim (öneri K1 değeri) → E1 yeni değer |
| 3 | Çapraz: X ise Y'yi ayarla | `Çapraz kural` · K1 `A @ en az biri tam olarak ?` · E1 `AYARLA TXT @ → ?, hangisi ?` | kapsam → K1 değer → E1 yeni değer → E1 hangisi |
| 4 | Bulunan her kayıt için … | `Her eşleşme` · K1 `A * en az biri tam olarak ?` · E1 `[K1'in bulduğu HER kayıt için] AYARLA TXT {match.sub} → ?, hangisi ?` | K1 değer → E1 yeni değer → E1 hangisi |
| 5 | DMARC'ı standartlaştır | `DMARC` · K1 `MX @ tam olarak ?` (D1'den gelirse dolu) · E1 `AYARLA TXT _dmarc → "v=DMARC1; p=none; sp=none; adkim=r; aspf=r"`, hangisi `"v=DMARC1" ile başlayan` | K1 değer (doluysa atlanır) → E1 yeni değer (politika önerileri listede) |
| 6 | SPF'i güncelle | `SPF` · koşul yok · E1 `AYARLA TXT @ → ?`, hangisi `"v=spf1" ile başlayan` | E1 yeni değer |
| 7 | MX sunucusunu değiştir | `MX taşıma` · E1 `DEĞİŞTİR MX her ad seçim tam olarak ? → ?` | E1 seçim → E1 yeni değer |
| 8 | Kayıt sil | `Silme` · E1 `SİL ? her ad seçim tam olarak ?` | E1 tip → E1 ad → E1 seçim |
| 9 | Yalnız bul (rapor) | `Rapor` · K1 `? @ en az biri tam olarak ?` · eylem yok | K1 tip → K1 ad → K1 değer |

- D2'nin `[ Bundan kural yap ]` düğmesi 9'u kullanır, ama K1 dolu gelir.
- D2'nin `[ Bunlarla iş başlat ]` düğmesi 1'i kullanır ve K1'i `Prefill.condition` ile doldurur (v1 davranışı).
- Kural ekleme penceresinde ek olarak `Seçili kuralı çoğalt` vardır.

### 3.8 Doğrulama

**İki katman:**

1. **`draft::check(&JobDraft, &CheckCtx) -> Vec<DraftIssue>`** saf bir fonksiyondur; her Tamam'da ve metin
   alanlarında 150 ms gecikmeyle çalışır.

   ```rust
   pub struct DraftIssue { pub rule: Option<usize>, pub row: RowRef, pub chip: Option<ChipId>,
                           pub level: Level /* Hata | Uyari */, pub msg: String, pub fix: Option<Fix> }
   pub enum RowRef { Job, Scope, Cond(usize), Act(usize), Rule }
   ```

2. **Motor:** `JobDraft::to_job()` başarılıysa `Job::issues()` çalışır.
   - `IssueLoc::{Rule, RuleZones, Condition, Action}` satıra bağlanır. `Name`, `Account`, `AccountId` ve `Zones` İş
     satırına bağlanır.
   - Aynı satırda TUI'nin bir hatası yoksa motor iletisi satırın altında düz metin olarak görünür. Böylece motorda
     olup TUI'de unutulan bir kural sessiz kalmaz.

**Hatanın göründüğü yerler:**

- Parçada `✗` ve `Danger` stili.
- Satırın altında `✗ <ileti>` ve varsa `[ Öneri: … ]` düğmesi.
- Kart alt kenarında `✗ n sorun`.
- Kural şeridinde `✗n`.
- Mesaj satırı bağlamında `✗ 1`.

Panel taşıyorsa hata satırları yalnızca odaktaki satır için açık kalır; diğerleri sayaçla yetinir.

**Önizle ve Kaydet** hata varken devre dışıdır (`‹Önizle (P)›`).

- Basılırsa mesaj satırında `⚠ 1 sorun var: Kural 2, E1 "hangisi". [ Göster ]` yazar; Göster ilk hatalı parçaya götürür.
- Hatalı taslak kaybolmasın diye `Farklı kaydet…` hatalı işi yine yazabilir. Bunu yalnızca açık onayla
  (W-SOR: `Bu iş geçersiz; önizlenemez. Yine de kaydedilsin mi?`) ve `*.taslak.toml` adıyla yapar. Bu dosya I1'de
  `taslak` rozetiyle görünür. Yapısal olarak çevrilemeyen alanlar (ör. sayı olmayan TTL) yazılmaz; pencere bunları
  listeler.

**Uyarılar** (`⚠`) hiçbir şeyi engellemez.

**İletiler** (birebir; motorla aynı anlam):

| Durum | Yer | İleti | Öneri düğmesi |
|---|---|---|---|
| Zorunlu parça boş | parça | `✗ K1 değeri boş: yazın ya da "değeri ne olursa" seçin.` | — |
| Regex derlenmiyor | değer / seçim | `✗ Düzenli ifade hatalı: <neden>.` | — |
| AYARLA adında desen (`*`, `?`, glob) | ad | `✗ AYARLA'da ad tek bir kayıt olmalı; desen olamaz. Desen için DEĞİŞTİR/SİL ya da "her kayıt için" + {match.sub} kullanın. Adı tam olarak "*" olan kayıt için [*] yazın.` | `[ "her kayıt için" + {match.sub} yap ]` |
| DEĞİŞTİR/SİL'de seçim "değeri ne olursa" | seçim | `✗ Hangi kayıtlar? "değeri ne olursa" aynı addaki TÜM kayıtları değiştirir/siler.` | — |
| TXT/SPF AYARLA'da seçim yok | hangisi | `✗ TXT'de "hangisi" seçilmeli; yoksa aynı addaki doğrulama TXT'leri de değişir.` | `[ Öneri: "<önek>" ile başlayan ]` |
| collapse + seçim yok | birden çoksa | `✗ "diğerlerini SİL" + "değeri ne olursa" aynı adlı tüm kayıtları siler; seçimi daraltın.` | — |
| Proxy A/AAAA/CNAME dışında | proxy | `✗ Proxy yalnız A, AAAA ve CNAME kayıtlarında olur.` | `[ Proxy'yi kaldır ]` |
| TTL aralık dışı | TTL | `✗ TTL 1 (otomatik) ya da 30–86400 arası olmalı.` | — |
| `{match.*}` var, for_each yok | ad / değer | `✗ {match.sub} yalnızca "her kayıt için" açıkken çalışır.` | `[ K1 için aç ]` |
| for_each geçersiz (koşul silindi) | tekrar | `✗ "K3'ün her kaydı" seçili ama bu kuralda 2 koşul var.` | `[ Bir kez yap ]` `[ K2 yap ]` |
| `{old}` DEĞİŞTİR dışında | değer | `✗ {old} yalnızca DEĞİŞTİR'de anlamlı (kaydın eski değeri).` | — |
| `{n}` ama seçim regex değil ya da grup yetersiz | değer | `✗ {2} için seçim düzenli ifade olmalı ve en az 2 grup içermeli.` | — |
| Kapsam boş ya da geçersiz glob | kapsam | `✗ Kural hiçbir alan adına bakmıyor.` / `✗ Geçersiz desen: '[' kapanmamış.` | — |
| Kapsamdaki ad listede yok | kapsam (⚠) | `⚠ "ornek.cm" alan adlarınız arasında yok (yazım?). Desen olarak kalır.` | — |
| Koşulsuz ve seçimi daraltılmamış eylem | kart (⚠) | `⚠ Kural koşulsuz: kapsamdaki 66 alan adının hepsinde çalışır.` (v1 W-KOSULSUZ'un yerine) | — |
| İki eylem aynı kayda dokunabilir (statik: kapsam ∩, tip ve ad çakışıyor) | kart (⚠) | `⚠ Kural 1 E1 ile Kural 3 E1 aynı A kayıtlarına dokunabilir; ikincisi önizlemede çakışma olur.` | `[ Kural 3'e git ]` |
| Sonraki kural öncekinin değiştirdiği kayda bakıyor | kart (⚠) | `⚠ Kural 2, Kural 1'in değiştirdiği A kayıtlarına bakıyor; her kural İLK duruma göre değerlendirilir.` | `[ Neden? ]` (yardım) |
| Boş kural | kart (⚠) | `⚠ Kural boş: kapsamdaki her alan adı "uydu" sayılır. Koşul ya da eylem ekleyin.` | — |
| Kapalı kural | kart (bilgi) | `○ kapalı: önizlemede ve uygulamada atlanır` | — |

### 3.9 Canlı deneme ve değer önerileri

| Konu | Kural |
|---|---|
| Önbellek | `App.record_cache: Option<RecordCache>` (Core tanımlar, §6.3). Anahtar `profile + account_id`. İçerik: `Vec<(Zone, Result<Vec<DnsRecord>, String>)>`, `at: Instant`, `complete: bool`. |
| Doldurma | `QueryKind::AllRecords { zones }`: `query::for_each_zone` + `list_dns_records(&RecordQuery::default())`. CLI ile aynı eşzamanlılık, iptal edilebilir, `gen` sayaçlı. **Yazan istek yoktur.** |
| İzin | İlk öneri ya da canlı deneme isteğinde W-ONBELLEK sorulur. Önbellek kendiliğinden doldurulmaz. "Yalnız kapsamdakiler", birleşik kapsamdaki alan adlarını okur. 1000'den fazla alan adında varsayılan seçim budur. |
| Okuma sırasında | Canlı özet satırında `Kayıtlar okunuyor ━━━━──── 34/66 [ Durdur ]` (`LineGauge`). Kısmi önbellek de kullanılır; okunmamış alan adlarının yanında `· henüz okunmadı` yazar. |
| Deneme | Her geçerli düzenlemeden 150 ms sonra, seçili alan adları için `engine::plan_zone(&job, &zone, &records)` çağrılır. Ağa çıkılmaz. 50'den fazla alan adında `spawn_blocking` kullanılır; eskiyen sonuçlar `gen` ile atılır. "Bu kural" görünümü `rule_index == n` kalemlerini süzer; "Tüm kurallar" kurallar arası çakışmayı gösterir. |
| Kapalı kural | Denenirken panelde `○ Kapalı kural: deneme için geçici olarak açıldı; önizlemede çalışmaz.` yazar. |
| Eylemsiz kural | Sonuç sütunu `rapor: EVET / HAYIR` olur. |
| Dürüstlük | Her yerde `önbellek n dk önce` yazar. 15 dakikadan eskiyse `⚠ önbellek 22 dk eski · [ Yenile ]`. "Kesin sonuç [ Önizle ]'de" cümlesi hep görünür. P0 kayıtları her zaman yeniden okur. |
| Gizlilik | Önbellek yalnızca bellekte tutulur ve oturumla biter. Diske, günlüğe ya da `Debug` çıktısına yazılmaz. Token görünmez. |
| Öneri özeti | `suggest::Summary` önbellekten bir kez türetilir. İçerik: `type → content → {zone sayısı, kayıt sayısı, örnek adlar}`, `type → sub → zone sayısı`, `type → zone sayısı`. Önbellek değişince yeniden hesaplanır. |

### 3.10 Klavye ve fare

**Odak sırası** (Tab / Shift+Tab):

1. Kural şeridi.
2. Panel sekmeleri.
3. Parçalar, okuma sırasıyla (`[…]` dahil).
4. Panel alt kenarı düğmeleri.
5. Düğme çubuğu.

| Tuş | E1'de anlamı |
|---|---|
| Tab / Shift+Tab | sonraki / önceki odaklanabilir öğe |
| ← / → | aynı satırda önceki / sonraki parça (satır sonunda bir sonraki satıra geçer); kural şeridinde kural; sekmede sekme |
| ↑ / ↓ | üst / alt satırda sütunca en yakın parça; Tablo görünümünde satır |
| Home / End | ilk / son parça |
| PgUp / PgDn | önceki / sonraki kural (şerit ve panel birlikte) |
| Enter | parçada pencere açar, düğmede basar, şeritte kurala girer |
| Space | `[● Açık]`'ta ya da şeritte kuralı aç/kapa; pencerede onay kutusu |
| Alt+↑ / Alt+↓ | odak şeritteyse kuralı, satırdaysa koşulu ya da eylemi taşır. K/E numaraları ve `for_each` referansları kendiliğinden güncellenir; mesaj: `• K2 artık K1; E1'in "her kayıt" ayarı da güncellendi.` |
| Ctrl+Z / Ctrl+Y | taslakta geri / ileri (en az 100 adım; silinen kural da geri gelir) |
| D | odaktaki satırın "Tüm ayarlar" penceresi (kenar menüsünde yazar) |
| F5 | Cümle ⇄ Canlı sekmesi (`Wide`'da odağı canlı panele taşır) |
| `{` | metin alanında yer tutucu listesini açar |
| P / S / N / B | Önizle / Kaydet / + Kural / Başlangıç… (düğmelerde yazar; pencere açıkken çalışmaz) |
| Esc | pencerede Vazgeç; E1'de geri (kaydedilmemişse W-KAYIT) |
| F1 / ? | yardım: odaktaki parçanın konusu |

Alt+↑↓, Ctrl+Z ve F5 bağlama göre tuş ipucu satırında yazar. Görünür karşılıkları da vardır: `[↑][↓]` kenar
düğmeleri, silmeden sonra mesaj satırında çıkan `[ Geri getir ]` ve `Canlı` sekmesi.

**Fare:**

| Hedef | Davranış |
|---|---|
| Parça | Basma semantiği (Down işaretler, aynı hedefte Up açar); pencereyi açar. |
| Şerit sekmesi / sol tablo satırı | O kurala gider. Odaktaki satıra ikinci tık odağı panele taşır. |
| Kenar düğmeleri | `[+ Koşul] [+ Eylem] [Kopyala] [Sil] [↑] [↓] [● Açık] […]`: tıkla basılır. |
| Sekmeler | Tık sekmeyi seçer. |
| Öneri listesi | Tık seçer; aynı öğeye ikinci tık Tamam yapar. |
| Katman 1 penceresi | Dışarı tık, değeri değiştirmeden kapatır. |
| Katman 2 penceresi | Dışarı tık yok sayılır. |
| Tekerlek | İmlecin altındaki paneli 3 satır kaydırır. |
| Scrollbar | `▲/▼` 1 satır, ray 1 sayfa kaydırır. |
| Metin kopyalama | Shift + fare (TOML sekmesinde ve yardımda yazar). |

### 3.11 Eski biçim, kaydetme, geri alma

| Konu | Davranış |
|---|---|
| Eski biçimli dosya açma | Eski biçimli dosya (en üstte `[[conditions]]/[[actions]]`) motor tarafından `rules[0]`'a taşınır. Mesaj: `ℹ Bu iş eski biçimde; Kural 1 olarak açıldı. Kaydedince [[rules]] biçiminde yazılır, önizleme aynı kalır.` |
| Kaydetme biçimi | `Job::to_toml()` her zaman `[[rules]]` yazar. |
| Var olan dosya | Üzerine yazılmaz; W-DOSYA kuralı (v1) geçerlidir. |
| Kaydedilmemiş iş | `JobDraft::fingerprint()` ile izlenir: `*`, W-KAYIT, `has_unsaved`. |
| Taslakta geri alma | `Vec<JobDraft>` anlık görüntülerinden oluşan bir yığın. Önizlemeye geçiş yığını temizlemez. |

### 3.12 Örnek senaryolar: adım adım (kabul senaryoları)

Ortak varsayımlar:

- Sahte API **F-KURAL** verisiyle çalışır (§7.2).
- Hesap seçilidir.
- Ana menüdedir.
- Kayıt önbelleği okunmamıştır (öneriler kapalı, senaryolar öneriye dayanmaz).
- "yaz" ile gösterilen değer yazımları tuş sayısına katılmadı.
- Her senaryonun sonunda üretilen `Job`, `build_plan` ile beklenen planı verir.
- `S` + `Enter` ile kaydedilen TOML, belirtilen `jobs/ornek-*.toml` dosyasıyla **anlamca** eşittir: aynı kurallar,
  koşullar ve eylemler. Ad, açıklama ve yorumlar hariç tutulur.

#### A1. "Herhangi bir alan adında A kaydı X ise Y yap" (başlangıç noktası 2)

X = `203.0.113.10`, Y = `198.51.100.20`.

| # | Klavye | Fare | Ekranda |
|---|---|---|---|
| 1 | `1` | `1 Yeni iş: kural yaz` tık | E1 boş; başlangıç listesi odakta, "Boş kural" seçili |
| 2 | `↓` `Enter` | `A kaydı IP'sini değiştir` çift tık | Kural 1 eklenir: `EĞER [her alan adında]` / `K1 [*] adlı [A] kayıtlarından [en az biri] [tam olarak ? eski IP] ise` / `İSE E1 [DEĞİŞTİR] [her ad] adlı [A] kayıtlarından [tam olarak ? eski IP] olanları → [? yeni IP]`. Yürüyüş K1 değer penceresini açar. |
| 3 | yaz `203.0.113.10` `Enter` | yaz, `[ Tamam ]` | E1 seçim penceresi açılır; metin alanı `203.0.113.10` ile dolu gelir (K1'deki değer) |
| 4 | `Enter` | `[ Tamam ]` | Yeni değer penceresi açılır |
| 5 | yaz `198.51.100.20` `Enter` | yaz, `[ Tamam ]` | Yürüyüş biter; kart `✓ geçerli`; `→ Şimdi: [ Önizle ] ile neyin değişeceğini görün.` |
| 6 | `P` | `[ Önizle (P) ]` | P0 → P1 |

- **Toplam:** 7 tuş + 2 değer.
- **Beklenen plan (F-KURAL):** 4 × `~ Güncellenecek`: alpha.com.tr `A @`, alpha.com.tr `A www`, beta.com `A www`,
  ornek.com.tr `A @`. eta.com (bekliyor) taranmaz.
- **Alan adları sekmesi:** K1 için alpha.com.tr, beta.com ve ornek.com.tr `EVET`; delta.org `HAYIR`.
- **Eşit olduğu dosya:** `jobs/ornek-a-kaydi-degistir.toml`.
- **Koşulun rolü:** Koşul gerekli değildir; DEĞİŞTİR yalnızca seçimi tutan kayıtlara dokunur. K1, raporda "hangi alan
  adında var" görünsün diye eklenir. İstenirse `[…] › Sil` ile kaldırılır ve plan değişmez.

#### A2. "X alan adında A kaydı X ise TXT kaydını Y değeriyle güncelle" (çapraz kural; başlangıç noktası 3)

Alan adı `ornek.com.tr`, A @ = `203.0.113.10`, SPF = `v=spf1 ip4:203.0.113.10 include:_spf.google.com -all`.

| # | Klavye | Ekranda |
|---|---|---|
| 1 | `1` | E1 boş |
| 2 | `↓` `↓` `Enter` | Kural eklenir: `EĞER [her alan adında]` / `K1 [@] adlı [A] kayıtlarından [en az biri] [tam olarak ? IP] ise` / `İSE E1 [AYARLA] [@] adlı [TXT] kaydı → [? yeni değer]` / `hangisi [? seçin] · yoksa [ekle] · birden çoksa [çakışma say]`. Yürüyüş kapsam penceresini açar. |
| 3 | yaz `ornek.com.tr` `Enter` | "Yalnız şunlar" seçilir; tek eşleşme işaretlenir; Tamam. Kart: `EĞER [ornek.com.tr alan adında]`. K1 değer penceresi açılır. |
| 4 | yaz `203.0.113.10` `Enter` | Yeni değer penceresi açılır |
| 5 | yaz SPF `Enter` | Hangisi penceresi `"v=spf1" ile başlayan` önerisiyle açılır |
| 6 | `Enter` | Kart `✓ geçerli` |
| 7 | `P` | Önizleme |

- **Toplam:** 9 tuş + 3 değer. TXT `@` dışındaki bir addaysa (ör. `_dogrulama`) yürüyüş bittikten sonra ad parçasında
  `Enter`, yaz, `Enter` gerekir (+2 tuş).
- **Beklenen plan:**
  - 1 × `~ Güncellenecek`: ornek.com.tr `TXT @`, `v=spf1 ip4:192.0.2.1 -all` → yeni SPF.
  - `google-site-verification=abc` TXT kaydına **dokunulmaz**.
  - Diğer alan adları `— kapsam dışı`.
- **Eşit olduğu dosya:** `jobs/ornek-capraz-kural.toml`, yalnızca 1. kural. Dosyada kapsam işte, burada kuralda
  durur; tek kurallı işte plan aynıdır.

**Şablonsuz yol (A4, "hiçbir şey dayatılmaz" kanıtı):**

| # | Klavye | Ekranda |
|---|---|---|
| 1 | `1` `Enter` | Boş kural eklenir. Odak `[her alan adında]` parçasında; yürüyüş yok. |
| 2 | `Enter`, yaz `ornek.com.tr`, `Enter` | Kapsam ayarlanır. Odak satır içi `[+ Koşul ekle]`'ye geçer. |
| 3 | `Enter` | Yürüyüş başlar ve Tip penceresi açılır |
| 4 | yaz `A`, `Enter` | Ad penceresi açılır |
| 5 | `Enter` | Ad `@` olur; Değer penceresi açılır |
| 6 | yaz IP, `Enter` | K1 tamamlanır. Odak `[+ Eylem ekle]`'ye geçer. |
| 7 | `Enter` | Yürüyüş başlar ve Tür penceresi açılır |
| 8 | `Enter` | Tür AYARLA olur; Tip penceresi açılır |
| 9 | yaz `TXT`, `Enter` | Ad penceresi açılır |
| 10 | `Enter` | Ad `@` olur; Yeni değer penceresi açılır |
| 11 | yaz SPF, `Enter` | Hangisi penceresi öneriyle açılır |
| 12 | `Enter` | Kart `✓ geçerli` |
| 13 | `P` | Önizleme |

- **Toplam:** 15 tuş + 5 değer.
- **Beklenen plan:** A2 ile aynı.

#### A3. for_each: "A kaydı X olan HER ad için aynı addaki TXT'yi Y yap" (başlangıç noktası 4)

| # | Klavye | Ekranda |
|---|---|---|
| 1 | `1` | E1 boş |
| 2 | `↓` `↓` `↓` `Enter` | Kural eklenir: `K1 [*] adlı [A] kayıtlarından [en az biri] [tam olarak ? değer] ise` / `İSE E1 [K1'in bulduğu HER kayıt için] [AYARLA] [{match.sub}] adlı [TXT] kaydı → [? yeni değer]` / `hangisi [? seçin] · yoksa [ekle]`. K1 değer penceresi açılır. |
| 3 | yaz `203.0.113.10` `Enter` | Yeni değer penceresi açılır. Canlı örnek satırı: `→ alpha.com.tr için: …` |
| 4 | yaz `tasinacak-ip={match.content} zone={zone}` `Enter` | Hangisi penceresi `"tasinacak-ip=" ile başlayan` önerisiyle açılır |
| 5 | `Enter` | `✓ geçerli`. Kartta örnek satırı: `örn. K1 www.alpha.com.tr'yi bulursa → TXT www.alpha.com.tr` |
| 6 | `P` | Önizleme; her kalemin notunda `her kayıt: <ad>` yazar |

- **Toplam:** 9 tuş + 2 değer.
- **Beklenen plan:** 4 × `+ Eklenecek`:
  - alpha.com.tr `TXT @` = `tasinacak-ip=203.0.113.10 zone=alpha.com.tr`
  - alpha.com.tr `TXT www`
  - beta.com `TXT www`
  - ornek.com.tr `TXT @`

  alpha.com.tr'deki SPF TXT'ye dokunulmaz.
- **Eşit olduğu dosya:** `jobs/ornek-her-eslesme.toml`.
- **Elle kurma:** Var olan bir AYARLA eyleminin adına `{match.sub}` yazılırsa anlık
  `✗ {match.sub} yalnızca "her kayıt için" açıkken çalışır. [ K1 için aç ]` çıkar. Öneri düğmesinde `Enter`
  (1 tuş) `for_each = 1` yapar.

#### A5. Fareyle A1

Adımlar: `1 Yeni iş` tık → `A kaydı IP'sini değiştir` çift tık → değer yaz → `[ Tamam ]` → `[ Tamam ]` → yeni değer
yaz → `[ Tamam ]` → `[ Önizle ]`.

- **Toplam:** 7 tık + 2 değer.
- Testte tıklar `testkit::click_label` ile yapılır.

#### Diğer v2 yeteneklerine ulaşım (kısa)

- **Olumsuz koşul** ("SPF kaydı olmayan alan adlarına SPF ekle"): K1'in nicelik parçasında `hiçbiri` seçilir. Kart
  `… [hiçbiri] ["v=spf1" ile başlayan] uymuyorsa (= @ adında hiç böyle TXT kaydı YOKSA)` olur.
- **VEYA:** 2. koşuldaki `[VE]` parçası → `VEYA`.
- **Rapor kuralı:** başlangıç noktası 9 ya da eylemleri silmek. Sonuç Canlı sekmesinde ve P1'in Alan adları
  sekmesinde görünür.
- **`{old}` / `{1}`:** DEĞİŞTİR + seçim `regex ^(v=spf1 .*) ~all$` + yeni değer `{1} -all`. Pencerede canlı örnek
  gösterilir.
- **Kural kapsamı ile iş kapsamı:** `EĞER [..]` parçası kuralın kapsamıdır. İş sekmesindeki `Kapsam [..]` varsayılan
  kapsamdır.
- **Mutlak ad:** `mail.ortak.net.` (sonda nokta). Parçanın yanında soluk `(tam ad)` yazar.

---

## 4. Diğer ekranlar (yeni görünüm, 80x24)

**Taşınma kuralları:**

- Metinler v1 belgesinden aynen alınır. Yalnızca "sihirbaz/şablon" geçen yerler "kural/başlangıç noktası" olarak
  güncellenir.
- Her liste `widgets::table` olur.
- Her bölge `widgets::panel` olur; odaktaki panel `Thick`.
- Sekmeler satır olarak (P1, G1) ya da kenara gömülü çizilir.
- Davranış, düğmeler ve kısayollar **v1 ile aynıdır**; aşağıda yalnızca farklar yazılıdır.

### 4.1 Pencere çok küçük (X0), değişmez

```text 80x11
 Pencere çok küçük.

 cfdns'in düzgün görünmesi için pencereyi en az 80 sütun x 24 satır yapın.
 Şu anki boyut: 64 x 18

 Pencerenin köşesinden sürükleyerek büyütebilir ya da yazı boyutunu
 küçültebilirsiniz (Ctrl ve - tuşları).

 Devam eden bir işlem varsa arka planda sürüyor; hiçbir şey kaybolmaz.
 Çıkmak için: Ctrl+C

```

### 4.2 Ana menü (M)

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: -
 Ana menü · Bu ekranda hiçbir şey değişmez
 ℹ Cloudflare DNS kayıtlarını birçok alan adında aynı anda, güvenle değiştirir.
 → Şimdi: yapmak istediğinizi seçin (↑↓ ve Enter, 1-6 tuşu ya da fareyle).
 ⚠ TEST SUNUCUSU: istekler http://127.0.0.1:18923/client/v4 adresine gidiyor
┏▶ Ne yapmak istersiniz? ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
┃ ▶ 1  Yeni iş: kural yaz       EĞER … İSE … kuralları; şablon isteğe bağlı    ┃
┃   2  Kayıtlı işlerim          Açın, önizleyin ya da düzenleyin               ┃
┃   3  Alan adlarım             Durumlar ve e-posta (MX) sunucuları            ┃
┃   4  DNS kaydı ara            Tüm alan adlarında bulur; değiştirmez          ┃
┃   5  Geçmiş ve geri alma      Yapılanları görün; gerekirse geri alın         ┃
┃   6  Cloudflare hesapları     Ekle, test et, çalışılacak hesabı seç          ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ ? Yardım · Q Çıkış ┛
╭ Nasıl çalışır ───────────────────────────────────────────────────────────────╮
│ 1 Kural yaz ──▶ 2 Önizle (değişmez) ──▶ 3 "evet" ile onayla ──▶ 4 Sonuç      │
│ Her uygulama günlüğe yazılır; Geçmiş'ten önizleyerek geri alınabilir.        │
╰──────────────────────────────────────────────────────────────────────────────╯
╭ Son işlem ───────────────────────────────────────────────────────────────────╮
│ ✓ dmarc-standart · bugün 17:38 · 3 başarılı, 0 hata   [ Geçmişte göster ]    │
╰──────────────────────────────────────────────────────────────────────────────╯

 • Önce ÖNİZLERSİNİZ (hiçbir şey değişmez); onaylarsanız uygulanır.
 [> Aç <]  [ Yardım (F1) ]  [ Çıkış (Q) ]
 ↑↓ hareket · Enter seç · 1-6 doğrudan aç · Esc/Q çıkış · F1 yardım
```

- 1. öğenin adı "Yeni iş: kural yaz" oldu. İki satırlı v1 öğeleri tek satıra indi (`Table` + açıklama sütunu);
  "Nasıl çalışır" ve "Son işlem" ayrı paneller.
- `Wide` sınıfında sağda "Hesap özeti" paneli açılır: alan adı sayısı, son 3 işlem, önbellek durumu.

### 4.3 Kurulum (K1–K4)

Başlıkta adım `LineGauge`'ı. Token alanı maskeli kalır (sabit 8 yıldız).

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: (henüz yok) │ İş: -
 Hoş geldiniz › Kurulum 1/3: Tanışma · Bu ekranda hiçbir şey değişmez
 ℹ Henüz bir Cloudflare hesabı tanımlı değil. Önce hesabınızı tanıtacağız.
 → Şimdi: [ Başlayalım ] düğmesine basın (Enter). Yaklaşık 3 dakika sürer.
┏ Kurulum 1/3 · Tanışma ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ ━━━━━─────────── 1/3 ┓
┃ cfdns, Cloudflare'de yönettiğiniz çok sayıda alan adının (domain) DNS        ┃
┃ kayıtlarını tek seferde ve güvenli biçimde değiştirmenizi sağlar.            ┃
┃ Örnek: "A kaydı 203.0.113.10 olan her alan adında 198.51.100.20 yap".        ┃
┃                                                                              ┃
┃ Nasıl çalışır?                                                               ┃
┃  1. Hesap     Cloudflare hesabınızı bir kez tanıtırsınız.                    ┃
┃  2. Kural     EĞER … İSE … kurallarını serbestçe yazarsınız.                 ┃
┃  3. Önizleme  Ne değişeceği gösterilir. HİÇBİR ŞEY değişmez.                 ┃
┃  4. Uygula    Onaylarsanız ('evet' yazarak) değişiklik yapılır.              ┃
┃  5. Sonuç     Her değişiklik kaydedilir; GERİ ALINABİLİR.                    ┃
┃                                                                              ┃
┃ Fare kullanabilirsiniz: düğmelere, parçalara, satırlara tıklayın.            ┃
┃                                                                              ┃
┃                                                                              ┃
┃                                                                              ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
 • Kurulumda hiçbir DNS kaydı değişmez.
 [> Başlayalım <]  [ Zaten token'ım var: hesap ekle ]  [ Çıkış (Q) ]
 ↑↓ hareket · Enter seç · Tab sonraki · Esc geri · F1 yardım
```

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: (henüz yok) │ İş: -
 Hoş geldiniz › Kurulum 2/3: Token oluşturun · Bu ekranda hiçbir şey değişmez
 ℹ Token, programın sizin adınıza Cloudflare'e bağlanmasını sağlayan anahtardır.
 → Şimdi: tarayıcıda adımları izleyin, token'ı kopyalayın, [ İleri ].
┏ Kurulum 2/3 · Token ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ ━━━━━━━━━━────── 2/3 ┓
┃ 1. https://dash.cloudflare.com → oturum açın.                                ▲
┃ 2. Sağ üst kişi simgesi → "My Profile" (Profilim) → "API Tokens".            █
┃ 3. "Create Token" → "Edit zone DNS" yanında "Use template".                  █
┃ 4. "Permissions" (İzinler) şu iki satırı içermeli:                           █
┃      Zone · DNS  · Edit    → DNS kayıtlarını değiştirebilmek için            █
┃      Zone · Zone · Read    → alan adlarını listeleyebilmek için              █
┃    İkinci satır yoksa "+ Add more" ile ekleyin.                              █
┃ 5. "Zone Resources": Include · All zones (tüm alan adları).                  █
┃ 6. "Continue to summary" → "Create Token".                                   █
┃ 7. Görünen uzun metni KOPYALAYIN; Cloudflare bir daha göstermez.             █
┃    Token bir şifre gibidir; kimseyle paylaşmayın.                            │
┃ İsteğe bağlı: Account · Account Settings · Read (Erişilen hesaplar).         │
┃ Hesaba ait token'da sonraki adımda Gelişmiş › Account ID doldurun.           ▼
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛


 • Adresi kopyalamak için Shift + fare ile seçin.
 [> İleri: token'ı girin <]  [ Geri ]
 ↑↓ hareket · Enter seç · Tab sonraki · Esc geri · F1 yardım
```

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: (henüz yok) │ İş: -
 Hoş geldiniz › Kurulum 3/3: Hesabı tanıtın · Yalnızca ayar dosyası yazılır
 ℹ Hesaba kısa bir ad verin ve token'ın nereden okunacağını seçin.
 → Şimdi: alanları doldurun (Tab: sonraki alan), sonra [ Kaydet ve test et ].
┏▶ Kurulum 3/3 · Hesap ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ ━━━━━━━━━━━━━━━━ 3/3 ┓
┃ Hesap adı (kendi verdiğiniz kısa ad)                                         ┃
┃ [ ornek___________________ ]  ✓                                              ┃
┃   Sadece harf, rakam, - ve _ kullanın. Örn: ornek, musteri-x                 ┃
┃ Token nereden okunsun?                                                       ┃
┃ (•) Ortam değişkeninden (önerilen: token dosyaya yazılmaz)                   ┃
┃ ( ) Token'ı buraya yapıştıracağım (ayar dosyasına yazılır, izin 600)         ┃
┃ Ortam değişkeninin adı                                                       ┃
┃ [ CF_API_TOKEN_ORNEK______ ]  ⚠ bu terminalde tanımlı değil                  ┃
┃   Terminalde: export CF_API_TOKEN_ORNEK='<token>' yazıp                      ┃
┃   cfdns'i yeniden başlatın (kalıcı olsun diye ~/.zshrc'ye ekleyin).          ┃
┃ ▸ Gelişmiş seçenekler (Account ID, açıklama) — boş                           ┃
┃                                                                              ┃
┃                                                                              ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛


 ⚠ Değişken tanımlı değil: kaydedebilirsiniz ama bağlantı testi başarısız olur.
 [> Kaydet ve test et <]  [ Geri ]
 Yazı alanındasınız · Tab sonraki alan · Esc geri · Ctrl+U alanı temizle
```

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: -
 Hoş geldiniz › Kurulum 3/3: Bağlantı testi · Hiçbir şey değişmedi
 ℹ cfdns, token'ın çalıştığını Cloudflare'e sordu. Sonuç aşağıda.
 → Şimdi: her şey yolundaysa [ Yeni iş: kural yaz ] ile başlayın.
╭ Bağlantı testi ─────────────────────────────────────────────────────── ✓ 3/3 ╮
│ ✓ Token geçerli ve etkin (active).                                           │
│ ✓ Hesap kaydedildi: ornek (~/.config/cfdns/config.toml)                      │
│ ✓ Bu hesap seçili hesap olarak ayarlandı.                                    │
╰──────────────────────────────────────────────────────────────────────────────╯
╭ Sırada ne var? ──────────────────────────────────────────────────────────────╮
│ • "Alan adlarım" ile alan adlarınızı ve e-posta sunucularını görün.          │
│ • "Yeni iş: kural yaz" ile ilk kuralınızı yazın; isterseniz bir              │
│   başlangıç noktası (DMARC, SPF, A kaydı…) seçin.                            │
╰──────────────────────────────────────────────────────────────────────────────╯







 • Kurulum tamam.
 [> Yeni iş: kural yaz <]  [ Ana menü ]  [ Başka hesap ekle (N) ]
 ↑↓ hareket · Enter seç · Tab sonraki · Esc geri · F1 yardım
```

### 4.4 Hesaplar (H1, H2)

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: -
 Ana menü › Cloudflare hesapları · Bu ekranda hiçbir şey değişmez
 ℹ Bu programa tanıttığınız hesaplar. Token'lar hiçbir zaman gösterilmez.
 → Şimdi: çalışmak istediğiniz hesabı seçip [ Bu hesabı kullan ]'a basın.
┏▶ Hesaplar 3 ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
┃    Kullanılan  Hesap        Durum              Token nereden okunuyor?       ┃
┃ ▶  ●           ornek        ✓ bağlı (active)   Ortam değişkeni CF_TEST_TOKEN ┃
┃                musteri-x    ✗ token yok        Ortam değişkeni CF_TOKEN_MX   ┃
┃                eski-hesap   ⚠ etkin değil      Ayar dosyasında (gizli)       ┃
┃                                                                              ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ ● = şu an kullanılan ┛
╭ Seçili: ornek ───────────────────────────────────────────────────────────────╮
│ Açıklama    : Örnek Ltd. ana hesap                                           │
│ Account ID  : acc-ornek                                                      │
│ Son test    : ✓ etkin (active) · bugün 17:35                                 │
│ Ayar dosyası: ~/.config/cfdns/config.toml                                    │
│ [ Erişilen hesaplar… ]  (bu token'ın gördüğü Cloudflare hesapları)           │
╰──────────────────────────────────────────────────────────────────────────────╯




[> Bu hesabı kullan (U) <] [ Test et (T) ] [ Yeni (N) ] [ Düzenle (E) ] [ Geri ]
 ↑↓ hareket · Enter kullan · Tab sonraki · Esc geri · F1 yardım
```

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: -
 Ana menü › Hesaplar › Erişilen hesaplar · Bu ekranda hiçbir şey değişmez
 ℹ ornek token'ının görebildiği Cloudflare hesapları (account).
 → Şimdi: işlemleri tek hesapla sınırlamak isterseniz birini seçip kaydedin.
┏▶ Erişilen hesaplar 2 ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
┃    Cloudflare hesap adı      Account ID                                      ┃
┃ ▶  Ornek Sirket A.S.         3f1c0e9a7b2d4c6e8f0a1b2c3d4e5f60  ● kayıtlı     ┃
┃    Ornek Hesap Test          9a8b7c6d5e4f30211234567890abcdef                ┃
┃                                                                              ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
╭ Ne işe yarar? ───────────────────────────────────────────────────────────────╮
│ Bu token 2 hesaba erişiyor. Önizleme varsayılan olarak ikisindeki tüm        │
│ alan adlarını tarar. Tek hesaba kısıtlamak için [ Bu kimliği kaydet ]        │
│ (ornek hesap ayarının Account ID alanına yazılır).                           │
│ İş bazında kısıtlama: İş düzenleyici › İş sekmesi › Account ID.              │
╰──────────────────────────────────────────────────────────────────────────────╯






 [> Bu kimliği kaydet (S) <]  [ Kısıtlamayı kaldır ]  [ Yenile (Y) ]  [ Geri ]
 ↑↓ hareket · Enter seç · Tab sonraki · Esc geri · F1 yardım
```

### 4.5 Alan adlarım (D1) ve DNS kaydı ara (D2)

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: -
 Ana menü › Alan adlarım · Bu ekranda hiçbir şey değişmez
 ℹ Hesaptaki alan adları (domain) ve e-postaların gittiği sunucular (MX).
 → Şimdi: aramayla daraltın; bir satırdan iş başlatabilirsiniz.
 Ara: [ example_____ ]  [x] E-posta sunucusunu (MX) göster   66'dan 5'i
┏▶ Alan adları ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 1-5 / 5 ┓
┃    Alan adı          Durum       E-posta sunucusu (MX)                       ┃
┃ ▶  alpha.com.tr      ✓ etkin     10 mail.example.net                         ┃
┃    beta.com          ✓ etkin     10 mail.example.net                         ┃
┃    gamma.net         ✓ etkin     10 mail.example.net                         ┃
┃    zeta.com          ✓ etkin     5 MAIL.EXAMPLE.NET.                         ┃
┃    eta.com           ○ bekliyor  10 mail.example.net                         ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
╭ alpha.com.tr ────────────────────────────────────────────────────────────────╮
│ Durum: etkin (active) · Hesap: Ornek Hesap · Kimlik: z01                     │
│ MX: 10 mail.example.net                                                      │
│ MX dağılımı: mail.example.net 5 · mx.example.net 60 · google 1               │
│ "○ bekliyor" alan adları işlere varsayılan olarak dahil edilmez.             │
│ [ Gelişmiş: Account ID ▸ ]                                                   │
╰──────────────────────────────────────────────────────────────────────────────╯

 • Arama hem alan adında hem MX değerinde arar.
 [> DMARC işi başlat (N) <] [ Kayıtlarını ara (/) ] [ Yenile (Y) ] [ Geri ]
 ↑↓ hareket · Enter kayıtlarını ara · Tab sonraki · Esc geri · F1 yardım
```

- MX okunurken tablo başlığında `LineGauge 34/66 [ Durdur ]` görünür.
- `[ DMARC işi başlat ]` → `Target::Editor(EditorStart::New { start: StartPoint::Dmarc, prefill })`.

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: -
 Ana menü › DNS kaydı ara · Bu ekranda hiçbir şey değişmez
 ℹ Tüm alan adlarınızda belirli DNS kayıtlarını bulur. Örn: A + 203.0.113.10.
 → Şimdi: tip ve filtreleri doldurup [ Ara ]; bir sonuçtan kural yapabilirsiniz.
╭ Arama ───────────────────────────────────────────────────────────────────────╮
│ Tip [ A ▾]  Ad [ *_______ ]  Alan adları [ *________ ]  (bekleyenler dahil)  │
│ İçerik şunu içersin [ 203.0.113.10_ ]  [ Gelişmiş: Account ID ▸ ]  [ Ara ]   │
╰──────────────────────────────────────────────────────────────────────────────╯
┏▶ 4 kayıt, 3 alan adında ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 66 tarandı ┓
┃    Alan adı        Ad                  İçerik                                ┃
┃ ▶  alpha.com.tr    alpha.com.tr        203.0.113.10   [ Bundan kural yap ]   ┃
┃    alpha.com.tr    www.alpha.com.tr    203.0.113.10                          ┃
┃    beta.com        www.beta.com        203.0.113.10                          ┃
┃    ornek.com.tr    ornek.com.tr        203.0.113.10                          ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
╭ Tam içerik ──────────────────────────────────────────────────────────────────╮
│ 203.0.113.10 · TTL: otomatik · Proxy: kapalı · Yorum: —                      │
╰──────────────────────────────────────────────────────────────────────────────╯



 • [ Bundan kural yap ]: bu kayıt K1 olur; editör açılır.
 [> Ara <]  [ JSON kaydet… (J) ]  [ Bunlarla iş başlat (N) ]  [ Geri ]
 Tab alanlar/liste · Enter ara · ↑↓ sonuç · Esc geri · F1 yardım
```

- Seçili sonuç satırında satır içi `[ Bundan kural yap ]` düğmesi bulunur (`HitTarget::Inline`; Tab sırasında).
  Seçili kayıttan K1 dolu (tip, ad, tam değer) bir rapor kuralı açar (başlangıç noktası 9).
- `[ Bunlarla iş başlat ]` v1 gibidir (Boş kural + `Prefill.condition`).

### 4.6 Kayıtlı işlerim (I1) ve hesap uyuşmazlığı (W-UYUSMAZ)

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf
 Ana menü › Kayıtlı işlerim · Bu ekranda hiçbir şey değişmez
 ℹ İş, "EĞER … İSE …" kurallarından oluşan bir tariftir (jobs/ klasörü).
 → Şimdi: bir iş seçip [ Önizle ]'ye basın; önizleme hiçbir şeyi değiştirmez.
┏▶ Kayıtlı işlerim 3 ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
┃    İş adı          Kural   Hesap        Dosya                                ┃
┃ ▶  ip-ve-spf       4 (1○)  ornek        jobs/ip-ve-spf.toml                  ┃
┃    dmarc-standart  1       ornek        jobs/dmarc-standart.toml eski biçim  ┃
┃    capraz-kural    2       ornek        jobs/ornek-capraz-kural.toml         ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
╭ Bu iş ne yapar? ─────────────────────────────────────────────────────────────╮
│ 1 ● A taşıma: her alan adında A 203.0.113.10 → 198.51.100.20.                │
│ 2 ● A'ya göre SPF: ornek.com.tr'de A @ = 203.0.113.10 ise SPF ayarla.        │
│ 3 ● Eski IP işaretle: A 203.0.113.10 olan her ada TXT.                       │
│ 4 ○ MX yoksa (kapalı): @ adında MX yoksa listele (rapor).                    │
│ Hesap: ornek ✓ · Kapsam: tüm etkin alan adları                               │
╰──────────────────────────────────────────────────────────────────────────────╯




 • Önizle: neyin değişeceğini gösterir, hiçbir şeyi değiştirmez.
 [> Önizle (P) <]  [ Düzenle (E) ]  [ Yeni (N) ]  [ Yenile (Y) ]  [ Geri ]
 ↑↓ hareket · Enter önizle · Tab sonraki · Esc geri · F1 yardım
```

- Kural sayısı sütunu `4 (1○)` biçimindedir. Eski biçimli dosyada `eski biçim` etiketi çıkar.
- "Bu iş ne yapar?" paneli her kural için `Rule::describe_tr()` cümlesini gösterir.
- `[ Düzenle ]` → `EditorStart::EditLoaded`; `[ Yeni ]` → `EditorStart::New{Blank}`.

```text
╭ Hesap uyuşmazlığı ─────────────────────────────────────────────────╮
│ Bu iş 'musteri-x' hesabı için yazılmış; seçili hesap 'ornek'.      │
│ Ne yapılsın?                                                       │
│ ▶ İşin hesabına geç (musteri-x)                                    │
│   İşi seçili hesaba (ornek) uyarla: iş dosyası değişir             │
│   Hiçbir şey yapma (önizleme seçili hesapla yapılır, şerit uyarır) │
╰───────────────────────────────────────────── [ Tamam ]  [ Vazgeç ] ╯
```

### 4.7 Önizleme hazırlanıyor (P0)

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 2/4  ✓ Hazırla ─ ● Önizle ─ ○ Onay ─ ○ Sonuç  · Yalnızca okunur
 ℹ Alan adlarınız ve kayıtları Cloudflare'den OKUNUYOR. Birkaç saniye sürebilir.
 → Şimdi: bekleyin. [ Durdur ] güvenlidir: hiçbir şey değişmez, geri dönersiniz.
╭ Okunuyor ─────────────────────────────── 4 kural · kapsamların birleşimi: 66 ╮
│ ████████████████████████████░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░            │
│                     34 / 66 alan adı okundu                                  │
│ ████████████████████████████░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░            │
╰──────────────────────────────────────────────────────────────────────────────╯
╭ Son okunanlar ───────────────────────────────────────────────────────────────╮
│ ✓ alpha.com.tr    7 kayıt   Kural 1 EVET · Kural 2 — · Kural 3 EVET          │
│ ✓ beta.com        5 kayıt   Kural 1 EVET · Kural 3 EVET                      │
│ ✓ delta.org       2 kayıt   hiçbir kural uymadı                              │
│ … filler-31.com   okunuyor                                                   │
╰──────────────────────────────────────────────────────────────────────────────╯






 • Durdurursanız önizleme oluşturulmaz; düzenleyiciye dönersiniz.
 [> Durdur <]
 Esc ya da Durdur: taramayı bırakır (hiçbir şey değişmez) · F1 yardım
```

### 4.8 Önizleme (P1): sekmeler

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 2/4  ✓ Hazırla ─ ● Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
 ℹ 4 alan adında 5 değişiklik: + 1 eklenecek, ~ 4 güncellenecek. 1 çakışma.
 → Şimdi: listeyi kontrol edin; uygun olanları işaretli bırakıp [ Uygula… ].
 ⚠ TEST SUNUCUSU: istekler http://127.0.0.1:18923/client/v4 adresine gidiyor
 «Değişecekler 5»│ Çakışma/Hata 1 │ Tümü 9 │ Alan adları 66 │ Kurallar 3
┏▶ Değişecekler ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ [ Ara… (/) ] ┓
┃ Seçili 5/5 [ Görünenleri seç (+) ] [ Hiçbiri (-) ] Kural [hepsi ▾] ⚠ 1       ┃
┃   Seç İşlem            Alan adı      Kayıt      Kural  Not                   ┃
┃ ▶ [x] ~ Güncellenecek  alpha.com.tr  A @        1      203.0.113.10 → …      ┃
┃   [x] ~ Güncellenecek  alpha.com.tr  A www      1      203.0.113.10 → …      ┃
┃   [x] ~ Güncellenecek  ornek.com.tr  TXT @      2      ⚠ etiket kaybı        ┃
┃   [x] + Eklenecek      beta.com      TXT www    3      her kayıt: www        ┃
┃   [x] ~ Güncellenecek  beta.com      A www      1      203.0.113.10 → …      ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 1-5 / 5 ┛
╭ alpha.com.tr · A @ · ~ güncellenecek ────────────────────────────────────────╮
│ ÖNCE : 203.0.113.10                      TTL: otomatik (korunur)             │
│ SONRA: 198.51.100.20                     Proxy: kapalı (korunur)             │
│ Neden: Kural 1 'A taşıma' · E1 DEĞİŞTİR · seçim: tam olarak 203.0.113.10     │
╰──────────────────────────────────────────────────────────────────────────────╯

 • Space ya da kutuya tık: seç/kaldır · Enter ya da ikinci tık: tam ayrıntı
 [> Uygula… (A) <] [ Ayrıntı (D) ] [ JSON… (J) ] [ İşi düzenle (E) ] [ Geri ]
 ↑↓ hareket · ←→ sekme · Space işaretle · Enter ayrıntı · / ara · Esc geri
```

- Yeni **Kural** sütunu (`rule_index + 1`; eski planlarda `None` olduğunda `1`).
- Araç satırında **`Kural [hepsi ▾]` süzgeci** bulunur (açılır liste: `hepsi`, `1 A taşıma`, …).
- Ayrıntı panelinde `Neden: Kural n 'ad' · E{m} <TÜR> · seçim: …` yazar. Kaynaklar `PlanItem.rule_index`,
  `action_index`, `Job::action_at` ve `Rule::label`.
- for_each kalemlerinin notunda `her kayıt: <ad>` yazar (motor notundan).

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 2/4  ✓ Hazırla ─ ● Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
 ℹ 4 alan adında 5 değişiklik: + 1 eklenecek, ~ 4 güncellenecek. 1 çakışma.
 → Şimdi: bu sekmedekiler UYGULANMAZ; nedenini okuyup gerekirse işi düzenleyin.
  Değişecekler 5 │«Çakışma/Hata 1»│ Tümü 9 │ Alan adları 66 │ Kurallar 3
┏▶ Çakışma/Hata ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
┃   İşlem        Alan adı      Kayıt        Kural  Neden                       ┃
┃ ▶ ! Çakışma    psi.com.tr    TXT _dmarc   2      2 DMARC kaydı var           ┃
┃                                                                              ┃
┃                                                                              ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 1-1 / 1 ┛
╭ psi.com.tr · Neden dokunulmuyor? ────────────────────────────────────────────╮
│ Bu alan adında "v=DMARC1" ile başlayan 2 ayrı _dmarc kaydı var.              │
│ Hangisinin güncelleneceği belirsiz olduğu için DOKUNULMAYACAK.               │
│ Kaynak: Kural 2 'DMARC' · E1 AYARLA · birden çoksa: çakışma say.             │
│ Ne yapabilirsiniz: fazlalığı Cloudflare'den silin ya da işte                 │
│ Kural 2 › E1 › Tüm ayarlar › Birden çoksa → "ilkini güncelle".               │
│ İki kural aynı kaydı hedeflerse ikincisi de burada görünür.                  │
╰──────────────────────────────────────────────────────────────────────────────╯


 • [ İşi düzenle ] sizi Kural 2 › E1'e götürür.
 [> İşi düzenle (E) <]  [ Önizlemeyi yenile (Y) ]  [ Ayrıntı (D) ]  [ Geri ]
 ↑↓ hareket · ←→ sekme · Enter ayrıntı · / ara · Esc geri · F1 yardım
```

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 2/4  ✓ Hazırla ─ ● Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
 ℹ 66 alan adına bakıldı: 4'ünde en az bir kural uydu, 62'sinde hiçbiri.
 → "—" = kural bu alan adını kapsamıyor · "○" = kural kapalı.
  Değişecekler 5 │ Çakışma/Hata 1 │ Tümü 9 │«Alan adları 66»│ Kurallar 3
┏▶ Alan adları ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
┃ [x] Yalnızca en az bir kuralın uyduğu alan adları (4)                        ┃
┃   Alan adı        K1      K2      K3      K4    Sonuç                        ┃
┃ ▶ alpha.com.tr    EVET    —       EVET    ○     ~ 2, + 2                     ┃
┃   beta.com        EVET    —       EVET    ○     ~ 1, + 1                     ┃
┃   ornek.com.tr    EVET    EVET    EVET    ○     ~ 2, + 1                     ┃
┃   psi.com.tr      HAYIR   EVET    HAYIR   ○     ! çakışma                    ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 1-4 / 4 ┛
╭ alpha.com.tr · neden? ───────────────────────────────────────────────────────╮
│ Kural 1 'A taşıma': EVET — koşul yok (her alan adı)                          │
│ Kural 2 'A'ya göre SPF': kapsam dışı (atlandı)                               │
│ Kural 3 'Eski IP işaretle': EVET — A * any exact "203.0.113.10": EVET        │
│ Kural 4 'MX yoksa': KAPALI (atlandı)                                         │
╰──────────────────────────────────────────────────────────────────────────────╯


 • Enter: alan adının tüm kural ayrıntısı
 [> Geri <]  [ Uygula… (A) ]  [ İşi düzenle (E) ]
 ↑↓ hareket · ←→ sekme · Space işaretle · / ara · Esc geri · F1 yardım
```

- Her kural için bir sütun bulunur: `EVET`, `HAYIR`, `—` (kapsam dışı) ya da `○` (kapalı). 4'ten fazla kural varsa ilk
  3 sütun ve `… +n` gösterilir.
- Kaynak `rules_view::rule_outcomes` (§6.3). Ayrıntı paneli `ZoneReport.details` satırlarını birebir gösterir.

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 2/4  ✓ Hazırla ─ ● Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
 ℹ 4 alan adında 5 değişiklik: + 1 eklenecek, ~ 4 güncellenecek. 1 çakışma.
 → Şimdi: bir kurala Enter: Değişecekler o kurala süzülür.
  Değişecekler 5 │ Çakışma/Hata 1 │ Tümü 9 │ Alan adları 66 │«Kurallar 3»
┏▶ Kurallar ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
┃   #  Kural               Uydu  + Ekle  ~ Günc.  - Sil  ! Çak.  Durum         ┃
┃ ▶ 1  A taşıma            3     0       3        0      0       ✓             ┃
┃   2  A'ya göre SPF       2     0       1        0      1       ⚠             ┃
┃   3  Eski IP işaretle    3     1       0        0      0       ✓             ┃
┃   4  MX yoksa            —     —       —        —      —       ○ kapalı      ┃
┃                                                                              ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 1-4 / 4 ┛
╭ Kural 1 'A taşıma' ──────────────────────────────────────────────────────────╮
│ EĞER her alan adında İSE → A * kayıtlarından tam olarak 203.0.113.10         │
│ olanları 198.51.100.20 yap.                                                  │
│ Uyduğu alan adları: alpha.com.tr, beta.com, ornek.com.tr                     │
╰──────────────────────────────────────────────────────────────────────────────╯



 • Kural süzgeci Değişecekler ve Tümü sekmelerinde de durur.
 [> Bu kuralın değişiklikleri <]  [ İşi düzenle (E) ]  [ Geri ]
 ↑↓ hareket · ←→ sekme · Enter süz · Esc geri · F1 yardım
```

- **Kurallar sekmesi** (yeni): kural başına uyan alan adı sayısı ve `+ ~ - !` sayıları. `Enter` Değişecekler sekmesini
  o kurala süzer.

### 4.9 Değişiklik ayrıntısı (P2)

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 2/4: Önizle › Ayrıntı · Bu ekranda hiçbir şey değişmez
 ℹ Seçili değişikliğin öncesi ve sonrası, tüm alanlarıyla.
 → Şimdi: kontrol edin; ◀ ▶ ile önceki/sonraki satıra geçin, Esc ile dönün.
┏▶ ornek.com.tr · TXT @ · ~ GÜNCELLENECEK ━━━━━━━━━━━━━━━━ [x] uygulanacak 3/5 ┓
┃ Neden: Kural 2 'A'ya göre SPF' · E1 AYARLA · seçim: "v=spf1" ile başlayan    ┃
┃   Alan       ÖNCE (şu an Cloudflare'de)     SONRA (uygulanırsa)              ┃
┃   İçerik     v=spf1 ip4:192.0.2.1 -all      v=spf1 ip4:203.0.113.10          ┃
┃                                             include:_spf.google.com -all     ┃
┃   TTL        3600                           3600 (korunur)                   ┃
┃   Proxy      —                              —                                ┃
┃   Not        eski                           (kaybolur)                       ┃
┃   Kayıt ID   rec0041                        (aynı kayıt güncellenir)         ┃
┃ ⚠ Eski kayıttaki not (yorum) yeni kayıtta YOK.                               ┃
┃ Geri alma: uyguladıktan sonra Geçmiş › bu işlem › [ Geri al ].               ┃
┃                                                                              ┃
┃                                                                              ┃
┃                                                                              ┃
┃                                                                              ┃
┃                                                                              ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛

 [> Geri <] [ ◀ Önceki ] [ Sonraki ▶ ] [ İşareti değiştir ] [ Teknik (JSON) ]
 ←→ önceki/sonraki · Space işaretle · PgUp/PgDn kaydır · Esc geri · F1 yardım
```

### 4.10 Onay (O1): Double kenarlık, kural kırılımı

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 «DEĞİŞİKLİK MODU» Adım 3/4: Onay · Bu adım Cloudflare'de kayıtları DEĞİŞTİRİR
 ℹ 5 değişiklik (4 alan adında) uygulanacak. Ayrıntılar aşağıdaki kutuda.
 → Şimdi: kutuya evet yazıp Enter'a basın. Vazgeçmek için Esc.
 «Değişecekler 5»│ Çakışma/Hata 1 │ Tümü 9 │ Alan adları 66 │ Kurallar 3
 ╔ ⚠ Değişiklikleri uygula ═══════════════════════════════════════════════════╗
 ║ ⚠ BU ADIM Cloudflare'deki DNS kayıtlarını GERÇEKTEN DEĞİŞTİRİR.            ║
 ║ Hesap : ornek (Account ID: acc-ornek)   İş: ip-ve-spf                     ║
 ║   İşlem             Sayı   K1 A taşıma  K2 A'ya göre SPF  K3 Eski IP       ║
 ║   + Eklenecek          1        0             0              1             ║
 ║   ~ Güncellenecek      4        3             1              0             ║
 ║   - SİLİNECEK          0        0             0              0             ║
 ║ Dokunulmayacak: 1 çakışma · K4 kapalı · ⚠ 1 güncellemede not kaybı         ║
 ║ ⚠ TEST SUNUCUSU: http://127.0.0.1:18923/client/v4                          ║
 ║ Geri dönüş: Geçmiş › bu işlem › [ Geri al ]. Uygulamadan hemen önce        ║
 ║ her kayıt yeniden okunur; arada değişmiş kayda dokunulmaz.                 ║
 ║                                                                            ║
 ║ Onaylamak için  evet  yazın:  [ ev▏______ ]                                ║
 ║               ‹ Uygula ›          [> Vazgeç <]                             ║
 ╚════════════════════════════════════════════════════════════════ Esc vazgeç ╝

 • "evet" yazıp Enter'a basın ya da [ Uygula ]'ya tıklayın.
 ‹Uygula… (A)›  ‹Ayrıntı (D)›  ‹JSON… (J)›  ‹İşi düzenle (E)›  ‹Geri›
 Yazı alanındasınız · Tab düğmeler · Enter uygula · Esc vazgeç
```

3'ten fazla kural varsa kırılım sütunlar yerine `Kurallar: 1 'A taşıma' 3 · 2 '…' 1 · …` satırıyla gösterilir.

### 4.11 Uygulanıyor (U1) ve güvenli durdurma (W-DURDUR)

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 «DEĞİŞİKLİK MODU» Adım 3/4: Onay · Cloudflare'de kayıtlar DEĞİŞİYOR
 ℹ Değişiklikler ŞU ANDA uygulanıyor. Lütfen pencereyi kapatmayın.
 → Durdurmak isterseniz [ Güvenli durdur ]: başlamış istekler tamamlanır.
 ⚠ TEST SUNUCUSU: istekler http://127.0.0.1:18923/client/v4 adresine gidiyor
╭ İlerleme ────────────────────────────────────────────────────────────────────╮
│ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━──────────────────── 3 / 5      │
│ ✓ 3 başarılı   ✗ 0 başarısız   … 2 bekliyor                                  │
╰──────────────────────────────────────────────────────────────────────────────╯
┏▶ Yapılanlar ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
┃   Durum  Alan adı       Kayıt      Kural  Sonuç                              ┃
┃   ✓      alpha.com.tr   ~ A @      1      güncellendi                        ┃
┃   ✓      alpha.com.tr   ~ A www    1      güncellendi                        ┃
┃   ✓      ornek.com.tr   ~ TXT @    2      güncellendi                        ┃
┃ ▶ …      beta.com       + TXT www  3      gönderiliyor                       ┃
┃                                                                              ┃
┃                                                                              ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ İşlem no: 20261211T180705Z-ip-ve-spf ┛



 • Her değişiklik günlüğe yazılıyor; sonradan geri alınabilir.
 [> Güvenli durdur <]
 Uygulama sürerken Esc/Geri çalışmaz · Ctrl+C: durdurma sorusu · F1 yardım
```

En az 30 satırda ilerleme `Gauge` (3 satır) ile gösterilir.

```text
╔ ⚠ Uygulama durdurulsun mu? ══════════════════════════════════════╗
║ Yeni değişiklik başlatılmaz. Şu anda süren 1 istek bitirilip     ║
║ kaydedilir. Yapılmış olanlar YERİNDE KALIR; isterseniz sonra     ║
║ Geçmiş › Geri al ile döndürebilirsiniz.                          ║
║                                                                  ║
║ [> Devam etsin <]   [ Durdur ]   [ Durdur ve programdan çık ]    ║
╚══════════════════════════════════════════════════════════════════╝
```

### 4.12 Sonuç (U2)

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf
 Adım 4/4  ✓ Hazırla ─ ✓ Önizle ─ ✓ Onay ─ ● Sonuç  · İşlem bitti
 ℹ ✓ Bitti: 5 değişikliğin 5'i başarıyla uygulandı, 0 hata.
 → 1 alan adına (psi.com.tr) çakışma nedeniyle dokunulmadı — elle bakılmalı.
╭ Özet ────────────────────────────────────────────────────────────────────────╮
│ Sonuç ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━  5/5 başarılı       │
│ ✓ 5 başarılı · ✗ 0 hata · ! 1 dokunulmadı · Kural 1: 3 · 2: 1 · 3: 1         │
╰──────────────────────────────────────────────────────────────────────────────╯
┏▶ Sonuçlar ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
┃   Durum  Alan adı       Kayıt       Kural  Sonuç                             ┃
┃ ▶ ✓      alpha.com.tr   ~ A @       1      güncellendi                       ┃
┃   ✓      alpha.com.tr   ~ A www     1      güncellendi                       ┃
┃   ✓      ornek.com.tr   ~ TXT @     2      güncellendi                       ┃
┃   ✓      beta.com       + TXT www   3      eklendi                           ┃
┃   ✓      beta.com       ~ A www     1      güncellendi                       ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ İşlem no: 20261211T180705Z-ip-ve-spf ┛
╭ Geri dönüş ──────────────────────────────────────────────────────────────────╮
│ Fikrinizi mi değiştirdiniz? [ Bu işlemi geri al… (R) ] önce önizler.         │
╰──────────────────────────────────────────────────────────────────────────────╯


 • Satırda Enter: ÖNCE / SONRA tam değer.
 [> Ana menü <] [ Bu işlemi geri al… (R) ] [ Geçmişte göster ] [ Tekrar önizle ]
 ↑↓ hareket · Enter seç · Tab sonraki · Esc ana menü · F1 yardım
```

### 4.13 Geçmiş (G1), işlem ayrıntısı (G2), geri alma (G3, R1)

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: -
 Ana menü › Geçmiş ve geri alma · Bu ekranda hiçbir şey değişmez
 ℹ Bu programla yapılan her işlem (en yeni üstte). Geri alma önce önizler.
 → Şimdi: bir işlem seçin; [ Ayrıntı ] ne değiştiğini, [ Geri al… ] tersini.
 «İşlemler 4»│ Tüm değişiklik günlüğü
┏▶ İşlemler ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
┃   Durum  Tarih         İş                Hesap        Sonuç                  ┃
┃ ▶ ✓      bugün 21:07   ip-ve-spf         ornek        ✓5 ✗0                  ┃
┃   ↺      bugün 18:40   dmarc-standart    ornek        geri alındı            ┃
┃   ⚠      dün 16:02     spf-guncelle      ornek        ✓5 ✗1 yarım            ┃
┃   ✓      09.12 11:15   mx-tasima         musteri-x    ✓12 ✗0                 ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 1-4 / 4 ┛
╭ ip-ve-spf · bugün 21:07 ─────────────────────────────────────────────────────╮
│ Sonuç ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━  5/5 başarılı          │
│ Kurallar : 1 'A taşıma' 3 · 2 'A'ya göre SPF' 1 · 3 'Eski IP…' 1             │
│ İşlem no : 20261211T180705Z-ip-ve-spf · Henüz geri alınmadı.                 │
│ Başladı  : 11.12.2026 21:07:05 · Bitti: 21:07:06 · Hesap: ornek              │
╰──────────────────────────────────────────────────────────────────────────────╯



 • Geri alma önce bir önizleme gösterir; onaylamadan hiçbir şey değişmez.
 [> Ayrıntı (D) <]  [ Geri al… (R) ]  [ Yenile (Y) ]  [ Geri ]
 ↑↓ hareket · Enter ayrıntı · ←→ sekme · Tab sonraki · Esc geri · F1 yardım
```

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: -
 Ana menü › Geçmiş › Tüm değişiklik günlüğü · Bu ekranda hiçbir şey değişmez
 ℹ Tüm işlemlerdeki değişiklikler, kalem başına tek satır (en yeni altta).
 → Şimdi: ↑↓ ile kaydırın; [ 50 daha ] eski kayıtları yükler.
  İşlemler 4 │«Tüm değişiklik günlüğü»
┏▶ Günlük ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
┃   Zaman         İş               Alan adı       Değişiklik     Sonuç         ▲
┃   bugün 21:07   ip-ve-spf        alpha.com.tr   ~ A @          ✓             │
┃   bugün 21:07   ip-ve-spf        alpha.com.tr   ~ A www        ✓             │
┃   bugün 21:07   ip-ve-spf        ornek.com.tr   ~ TXT @        ✓             █
┃ ▶ bugün 21:07   ip-ve-spf        beta.com       + TXT www      ✓             █
┃                                                                              ▼
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ son 50 ┛
╭ beta.com · TXT www.beta.com ─────────────────────────────────────────────────╮
│ SONRA: tasinacak-ip=203.0.113.10 zone=beta.com                               │
│ Kural 3 'Eski IP işaretle' · her kayıt: www                                  │
╰──────────────────────────────────────────────────────────────────────────────╯





 [> İşleme git (D) <]  [ 50 daha ]  [ Yenile (Y) ]  [ Geri ]
 ↑↓ hareket · Enter işleme git · ←→ sekme · Esc geri · F1 yardım
```

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: -
 Geçmiş › ip-ve-spf (bugün 21:07) · Bu ekranda hiçbir şey değişmez
 ℹ Bu işlemde yapılan her değişiklik ve sonucu, kurala göre gruplu.
 → Şimdi: inceleyin; hepsini geri almak için [ Geri al… ].
┏▶ Kalemler 5 ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ [ ] Ham günlük ┓
┃   Durum  Saat      Alan adı       Değişiklik   Kural                         ▲
┃   ── Kural 1 'A taşıma' (3) ──────────────────────────────                   │
┃ ▶ ✓      21:07:05  alpha.com.tr   ~ A @        1                             █
┃   ✓      21:07:05  alpha.com.tr   ~ A www      1                             █
┃   ✓      21:07:06  beta.com       ~ A www      1                             █
┃   ── Kural 2 'A'ya göre SPF' (1) ─────────────────────────                   █
┃   ✓      21:07:06  ornek.com.tr   ~ TXT @      2                             ▼
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 1-7 / 9 ┛
╭ alpha.com.tr · A @ ──────────────────────────────────────────────────────────╮
│ ÖNCE : 203.0.113.10                                                          │
│ SONRA: 198.51.100.20 (Cloudflare'in döndürdüğü)                              │
│ Kural 1 'A taşıma' · E1 DEĞİŞTİR                                             │
╰──────────────────────────────────────────────────────────────────────────────╯



 • Kural bilgisi işlemin plan.json'ından okunur (eski işlemlerde "Kural 1").
 [> Geri al… (R) <]  [ Teknik (JSON) ]  [ Geri ]
 ↑↓ hareket · Space işaretle · Enter tam ayrıntı · Esc geri · F1 yardım
```

- Kalemlerin kurala göre gruplanması `journal::load_run_plan` ile yapılır: `PlanItem.rule_index`, run klasöründeki
  `job.toml` ve `Rule::label`.
- Eski işlemlerde `rule_index` yoksa bütün kalemler "Kural 1" altında toplanır. `plan.json` hiç yoksa gruplama
  yapılmaz ve `Kural` sütunu `—` olur.

```text
╭ ↺ Geri al — spf-guncelle (dün 16:02) ────────────────────────────────────╮
│ Bu işlemde yapılan başarılı değişikliklerin TERSİ hazırlanır:            │
│   eklenenler silinir, silinenler geri eklenir, güncellenenler eski       │
│   değerine döner. Önce ÖNİZLEME gösterilir; hiçbir şey değişmez.         │
│                                                                          │
│ ⚠ Bu işlem YARIM kalmış (program kesilmiş ya da durdurulmuş).            │
│   Sonucu kaydedilmemiş kalemler "? belirsiz" diye işaretlenir ve         │
│   varsayılan olarak SEÇİLİ GELMEZ.                                       │
│                                                                          │
│ Kullanılacak hesap: [ musteri-x ▾]  (işlemin yapıldığı hesap)            │
│ Sonradan elle değiştirilmiş kayıtlara dokunulmaz (çakışma).              │
│                                                                          │
│      [> Geri alma önizlemesini hazırla <]     [ Vazgeç ]                 │
╰──────────────────────────────────────────────────────────────────────────╯
```

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf
 «↺ GERİ ALMA» Adım 2/4: Önizle · Hiçbir şey değişmez
 ℹ 4 alan adında eski hâle dönülecek: 1 eklenen kayıt SİLİNECEK, 4 kayıt eski
   değerine dönecek.
 ↺ GERİ ALMA: ip-ve-spf (bugün 21:07) işleminin tersi
 «Değişecekler 5»│ Çakışma/Hata 1 │ Tümü 9 │ Alan adları 66 │ Kurallar —
┏▶ Geri alma: Değişecekler ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
┃ Seçili 5/5   [ Görünenleri seç (+) ]  [ Hiçbiri (-) ]                        ┃
┃   Seç İşlem            Alan adı      Kayıt      Not                          ┃
┃ ▶ [x] ~ Güncellenecek  alpha.com.tr  A @        eski değere döner            ┃
┃   [x] ~ Güncellenecek  alpha.com.tr  A www      eski değere döner            ┃
┃   [x] - SİLİNECEK      beta.com      TXT www    eklenmişti                   ┃
┃   [ ] ? belirsiz       ornek.com.tr  TXT @      sonucu kaydedilmemiş         ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 1-4 / 5 ┛
╭ alpha.com.tr · A @ · eski değere dönecek ────────────────────────────────────╮
│ ŞU AN      : 198.51.100.20                                                   │
│ GERİ ALINCA: 203.0.113.10                                                    │
╰──────────────────────────────────────────────────────────────────────────────╯



 • Kaynak işlem: ip-ve-spf (bugün 21:07)
 [> Geri almayı uygula… (A) <]  [ Ayrıntı (D) ]  [ JSON… (J) ]  [ Vazgeç ]
 ↑↓ hareket · Space işaretle · Enter ayrıntı · ←→ sekme · Esc geri
```

R1, P1'in geri alma kipidir. Kural sütunu ve sekmesi bu kipte gizlenir.

### 4.14 Yardım (Y1)

```text 80x24
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Yardım · Bu ekranda hiçbir şey değişmez
 ℹ Soldan konu seçin; sağda okuyun. Esc ile kaldığınız yere dönersiniz.
 → "Bu ekran", yardımı açtığınız ekranı anlatır.
┏▶ Konular ━━━━━━━━━━━━┓╭ Bu ekran: İş düzenleyici ────────────────────────────╮
┃ ▶ Bu ekran           ┃│ Kural düzenleyici                                    ▲
┃   Kurallar           ┃│                                                      █
┃   Parçalar           ┃│ Bir iş, sırayla değerlendirilen kurallardan          █
┃   Desenler           ┃│ oluşur. Her kural bir cümledir:                      █
┃   Yer tutucular      ┃│   EĞER [kapsam] K1 [ad] adlı [tip] … ise             █
┃   Sözlük             ┃│   İSE  E1 [AYARLA] [ad] adlı [tip] → [değer]         █
┃   Tuşlar ve fare     ┃│ Köşeli parantez içindeki her parça değişir:          █
┃   Güvenlik           ┃│ Enter ya da tık, o parçanın penceresini açar.        │
┃   Sık sorulanlar     ┃│                                                      │
┃   Ayarlar            ┃│ Kurallar birbirinin sonucunu görmez; hepsi           │
┃                      ┃│ alan adının İLK haline bakar. İki eylem aynı         │
┃                      ┃│ kaydı hedeflerse ikincisi "çakışma" olur.            │
┃                      ┃│                                                      │
┃                      ┃│ Kaydetmek ve önizlemek DNS'e dokunmaz.               │
┃                      ┃│                                                      ▼
┗━━━━━━━━━━━━━━━━━━━━━━┛╰─────────────────────────────────────────── 1-14 / 31 ╯

 [> Kapat <]
 ↑↓ konu · Tab metne geç · PgUp/PgDn kaydır · Esc kapat
```

Yeni konular:

| Konu | İçerik |
|---|---|
| Kurallar | Sıra, "İLK duruma göre" değerlendirme, çakışma, kapalı kural |
| Parçalar | Her parçanın anlamı |
| Desenler | `@`, `*`, `www`, glob, `ad.`, `[*]` |
| Yer tutucular | `{zone}`, `{old}`, `{1..9}`, `{match.*}` |

80x24'te konu listesi solda kalır.

### 4.15 Ortak pencereler

```text
╭ Kural silinsin mi? ────────────────────────────────────────╮
│ Kural 2 'A'ya göre SPF' silinsin mi?                       │
│ 1 koşul, 1 eylem kaybolur. Ctrl+Z ile taslakta geri gelir. │
│                                                            │
│ [> Vazgeç <]   [ Sil ]                                     │
╰────────────────────────────────────────────────────────────╯
```

```text
╭ Kaydedilmemiş iş ──────────────────────────────────────────╮
│ 'ip-ve-spf' işinde kaydedilmemiş değişiklikler var.        │
│                                                            │
│ [> Kaydet ve çık <]  [ Kaydetmeden çık ]  [ Vazgeç ]       │
╰────────────────────────────────────────────────────────────╯
```

```text
╭ Çıkış ─────────────────────────────────────────╮
│ cfdns kapatılsın mı?                           │
│                                                │
│ [> Vazgeç <]   [ Çık ]                         │
╰────────────────────────────────────────────────╯
```

```text
╔ ⚠ Uygulama sürerken çıkış ═════════════════════════════════════╗
║ Uygulama sürüyor. Çıkarsanız yeni değişiklik başlatılmaz, süren║
║ istekler bitirilir ve günlüğe yazılır.                         ║
║                                                                ║
║ [> Devam etsin <]   [ Güvenli durdur ve çık ]                  ║
╚════════════════════════════════════════════════════════════════╝
```

```text
╭ Farklı kaydet ───────────────────────────────────────────────────────╮
│ Klasör  ~/projeler/cfdns/jobs/                          [ Yukarı ]   │
│ ▶ ip-ve-spf.toml          4 kural                                    │
│   dmarc-standart.toml     1 kural · eski biçim                       │
│ Dosya adı [ ip-ve-spf.toml▏_____________ ]  ⚠ var: üzerine yazılmaz  │
╰────────────────────────────────────────────── [ Kaydet ]  [ Vazgeç ] ╯
```

```text
╭ ✗ Hata ────────────────────────────────────────────────────────╮
│ ✗ Önizleme hazırlanamadı.                                      │
│ Cloudflare'e ulaşılamadı (bağlantı zaman aşımı).               │
│ Hiçbir şey değişmedi. İnternet bağlantınızı kontrol edin.      │
│                                                                │
│ [> Kapat <]   [ Tekrar dene ]                                  │
╰────────────────────────────────────────────────────────────────╯
```

```text
╭ ⚠ 2 uyarı ─────────────────────────────────────────────────────────────╮
│ ⚠ TEST SUNUCUSU: istekler http://127.0.0.1:18923/client/v4'e gidiyor   │
│ ⚠ Bu iş 'musteri-x' hesabı için yazılmış; seçili hesap 'ornek'         │
│                                                                        │
│ [> Kapat <]                                                            │
╰────────────────────────────────────────────────────────────────────────╯
```

---

## 5. Kapsam izlenebilirliği

### 5.1 Motor v2 özelliği → editör öğesi

| Motor v2 | E1'de | Not |
|---|---|---|
| `Job.name`, `description` | İş sekmesi `Ad`, `Açıklama`; Kaydet penceresi | |
| `Job.account`, `account_id` | İş sekmesi `Hesap [..]` (W-SECICI listesi), `Account ID [..]` (H2 seçici) | Uyuşmazlık şeritte ve W-UYUSMAZ'da (v1) |
| `Job.zones` (varsayılan kapsam) | İş sekmesi `Kapsam [..]` → kapsam penceresi "iş" kipi | |
| `rules[]` sırası | Kural şeridi, sol tablo, `[↑][↓]`, Alt+↑↓ | "Sıra önemli" notu hep görünür (Wide) / yardımda |
| `Rule.name` | Panel başlığına tık ya da Enter → ad penceresi | Boşsa ekranda `Adsız kural`, dosyada `""` |
| `Rule.enabled` | `[● Açık]`, Space, İş tablosunda `Açık` sütunu | `○` + "kapalı" sözcüğü |
| `Rule.zones` (None / Some) | `EĞER [..]` parçası | radyo: işin varsayılanı = None |
| `Rule.join` (`match`) | 2. koşuldaki `[VE]/[VEYA]` | tek bağlaç; pencerede açıklanır |
| `Condition.record_type` | `[A]` parçası | listede olmayan tip de yazılabilir; `KNOWN_RECORD_TYPES` dışında `⚠` |
| `Condition.name` (desen) | `[@]` parçası | `NamePattern`; örnek satırı canlıdır |
| `Condition.content` (`MatchExpr`, `case_sensitive`) | değer parçası + `[ ] Büyük/küçük harf` | |
| `Condition.quantifier` any/all/none | `[en az biri]` parçası | none → `uymuyorsa` + açıklama |
| Koşul ekle / sil / taşı | `[+ Koşul]`, `[…]`, Alt+↑↓ | for_each referansları güncellenir |
| `Action` upsert/replace/delete | `[AYARLA]` parçası | tür değişince alanlar korunur |
| `Action.record_type`, `name` | `[TXT]`, `[@]` / `[her ad]` | AYARLA'da somut ad denetimi |
| `content` + `{zone}`, `{old}`, `{1..9}`, `{match.*}` | yeni değer penceresi, yer tutucu listesi, `{` | kullanılamayanlar nedenleriyle |
| `select` | `hangisi [..]` (AYARLA) / `[..] olanları` (DEĞİŞTİR/SİL) | güvenlik retleri §3.8 |
| `on_missing`, `on_duplicates` | şerit `yoksa [..]`, `birden çoksa [..]` | collapse Danger |
| `ttl`, `proxied`, `priority`, `comment` | Tüm ayarlar; varsayılan dışındaysa satırda da | anlamsızsa "Bu eylemde gizli" |
| `for_each` | `[K1'in bulduğu HER kayıt için]`, Tüm ayarlar › Tekrar, öneri düğmesi | örnek satırı |
| Eylemsiz kural | `(eylem yok: yalnızca rapor)`, başlangıç noktası 9 | |
| Eski biçim (`conditions`/`actions`) | şeffaf yükleme; I1'de `eski biçim` etiketi | kaydedince `[[rules]]` |
| `PlanItem.rule_index`, `action_index`, `select` | P1 Kural sütunu, süzgeç, Neden satırı; P1 → E1 odak | `select`'i motor kullanır (TUI'de görünmez) |
| `ZoneReport.details`, `matched` | Canlı "neden?", P1 Alan adları sekmesi | `rules_view::rule_outcomes` |
| `Job::issues()` / `IssueLoc` | §3.8 ikinci katman | |
| `Condition::evaluate_detail().hits` | Tekrar örnek satırı, canlı deneme | |
| `render_placeholders`, `MatchExpr::rendered` | pencerelerdeki canlı örnek | motorla aynı sonuç |

### 5.2 v1 §6.1 yetenekleri → v2'de yeri (52'nin hepsi korunur)

| # | Yetenek (v1) | v2 yeri | Modül ailesi (§6.1) |
|---|---|---|---|
| 1–3 | Hesap ekleme (env, token, Account ID, açıklama) | K3 (panel içinde, aynı alanlar) | Keşif |
| 4 | Hesap güncelleme | H1 → K3 düzenle | Keşif |
| 5 | Hesap doğrulama | K4, H1, W-SECICI | Keşif |
| 6 | Hesap listesi | H1 `Table` | Keşif |
| 7 | Token'ın eriştiği hesaplar | H2 `Table` | Keşif |
| 8–10 | Alan adı listesi, MX, account_id | D1 `Table` + Scrollbar + LineGauge | Keşif |
| 11–12 | Kayıt arama, JSON | D2; yeni `[ Bundan kural yap ]` | Keşif |
| 13 | Hazır iş yükleme | I1, W-DOSYA, `--job` | Düzenleyici (I1), Core (W-DOSYA) |
| 14 | Örnek iş dosyası | I1 `[ Örnek dosya yaz… ]`, E1 İş sekmesi kenar düğmesi (`job new` ile aynı yeni biçim) | Düzenleyici |
| 15 | Yeni iş oluşturma | **E1** (başlangıç noktaları; sihirbaz yok) | Düzenleyici |
| 16 | İş düzenleme | I1 `[ Düzenle ]`, P1 `[ İşi düzenle ]` → E1 (odak kuralda) | Düzenleyici, Önizleme |
| 17 | `name`, `description` | E1 İş sekmesi, Kaydet penceresi | Düzenleyici |
| 18 | `account` | E1 İş sekmesi `Hesap [..]`, W-UYUSMAZ | Düzenleyici |
| 19 | `account_id` | E1 İş sekmesi `Account ID [..]` (+ H2 seçici) | Düzenleyici |
| 20 | `zones.include/exclude/active_only` | İş kapsamı ve kural kapsamı penceresi | Düzenleyici |
| 21–25 | Koşullar (çoklu, tip, ad, mod, harf, nicelik) | koşul satırı parçaları | Düzenleyici |
| 26–32 | Eylemler (çoklu, sıra, tür, tip, ad, içerik, select, on_missing/dup, ttl/proxied/priority/comment) | eylem satırı parçaları, Tüm ayarlar | Düzenleyici |
| 33 | Kaydetme | `[ Kaydet (S) ]`, Ctrl+S, `[ Farklı kaydet… ]`, W-DOSYA, W-KAYIT | Düzenleyici, Core |
| 34 | Önizleme | E1/I1 `[ Önizle ]` → P0 → P1 | Önizleme |
| 35 | Filtreler (sekmeler) | P1 sekmeleri + yeni Kurallar sekmesi + Kural süzgeci | Önizleme |
| 36 | Arama | P1 `/` | Önizleme |
| 37 | Tek tek / tümü / hiçbiri | P1 `Table` onay sütunu, `+`/`-` | Önizleme |
| 38 | Ayrıntı | P1 paneli, P2 | Önizleme |
| 39 | Kayıp etiket uyarısı | P1, P2, O1 | Önizleme |
| 40 | Plan JSON | P1/R1 `[ JSON… ]` | Önizleme |
| 41 | Uygulama ("evet") | O1 (Double) | Önizleme |
| 42 | Güvenli durdurma | U1, W-DURDUR, W-UYGCIKIS | Önizleme, Core |
| 43 | Sonuç özeti | U2 | Önizleme |
| 44–46 | Geçmiş, ayrıntı, günlük | G1 (iki sekme), G2 (kurala göre gruplu) | Keşif |
| 47–49 | Geri alma, hesap seçimi, yarım işlem | G3, R1 (P1 geri alma kipi), O1, U1, U2 | Keşif (G3), Önizleme (R1/O1/U1/U2) |
| 50 | Yardım | Y1 (konu listesi + Scrollbar) | Keşif |
| 51 | `--job`, `--profile`, `--config` | aynı (`TuiOptions`) | Core |
| 52 | `apply --yes` | bilinçli olarak yok | — |

### 5.3 v1 §6.2 güvenlik davranışları: hepsi aynen korunur

| Davranış | v2'de | Modül ailesi (§6.1) |
|---|---|---|
| Kaydedilmemiş değişiklik (`has_unsaved`) | E1 `unsaved()` → W-KAYIT; üst çubukta `*` | Düzenleyici + Core |
| Apply sırasında çıkış onayı, X0'da Ctrl+C | W-UYGCIKIS (Double) | Core |
| SIGTERM/SIGHUP, panic hook, `restore_terminal` | aynen | Core |
| `CFDNS_API_BASE` uyarısı | uyarı şeridi + O1 satırı + Y1 Ayarlar | Core, Önizleme, Keşif |
| Hesap/iş uyuşmazlığı, `plan_stale` | şerit, I1, E1 İş sekmesi, W-UYUSMAZ, P1/O1 | Core, Düzenleyici, Önizleme |
| Geç gelen olayları yok sayma (`gen`) | aynen; yeni `QueryKind::AllRecords` ve canlı deneme de `gen` kullanır | Core, Düzenleyici |
| Etkin olmayan token | üst çubuk, şerit, H1, K4, O1 | Core, Keşif, Önizleme |
| "evet" onayı, uygulamada geri gidememe | O1, U1 `blocks_back` | Önizleme |
| Tarama iptali | P0, D1, D2, **kayıt önbelleği okuma** | Önizleme, Keşif, Düzenleyici |
| Üzerine yazmama | W-DOSYA | Core |
| Token gizliliği | K3, H1, `mask_secrets`; **önbellek diske yazılmaz** | Keşif, Core, Düzenleyici |
| Düz metin ayar uyarısı, status süreleri | aynen | Core |

### 5.4 Kod ile raporun farkları (kod esas alındı)

- `Job::issues()` parça düzeyinde alan bilgisi taşımaz (`IssueLoc::Condition{rule,cond}` gibi). Parça düzeyi TUI'nin
  `draft::check()` katmanındadır; motor iletisi satıra bağlanır.
- Motorda uyarı düzeyi yoktur. Bütün `⚠` uyarıları TUI tarafında üretilir.
- `ZoneReport`'ta kural başına yapısal sonuç yoktur; `details` dizgedir.
  - `rules_view::rule_outcomes`, kapalı ve kapsam dışı durumları `Rule`/`ZoneSelector`'den **hesaplar**.
  - Yalnızca EVET/HAYIR, bilinen `Rule::label(i)` önekiyle `details`'ten okunur.
  - Tek ve adsız kurallı işte sonuç `matched`'dir.
- Bu farklar **motor değişikliği gerektirmez**. İstenirse ileride `ZoneReport.rules: Vec<RuleOutcome>`
  (`#[serde(default)]`) eklenebilir; o durumda yardımcı önce onu kullanır.
- Journal `ChangeEntry`'de `rule_index` yoktur. Kural bilgisi `load_run_plan` ve `job.toml`'dan gelir (§4.13).

---

## 6. Mimari

### 6.1 Modül aileleri

```text
Core (görsel çekirdek)     tema, bileşenler, kabuk çerçevesi, pencereler, uygulama durumu, tuş haritası
Düzenleyici                E1 kural düzenleyici, I1, W-UYUSMAZ, taslak (draft.rs), başlangıç noktaları
Keşif (hesap, geçmiş)      M, K1–K4, H1/H2, D1/D2, G1–G3, Y1, README `## TUI` bölümü
Önizleme (ve uygulama)     P0–P2, O1, U1/U2, R1
```

Core'a yapılan değişiklikler yalnızca **ekleme** biçimindedir; geriye uyumsuz değişiklik yapılmaz.
`screens/editor/mod.rs` geçiş sırasında bir uyum katmanıydı (`EditorStart`'ı eski sihirbaza çevirip açıyordu).

### 6.2 Dosya yapısı (`src/tui`)

```text
CORE (görsel çekirdek)
src/tui/theme.rs                 Tok, Palette, BorderKind, Theme::detect/tok/border_type/border_set/zebra; asciify genişler
src/tui/widgets/mod.rs           + size_class, mod bildirimleri
src/tui/widgets/{panel,table,scrollbar,gauge,popup,sentence,list,kv,badge}.rs     YENİ
src/tui/widgets/{button_bar,check_list,tabs,field,radio,select,collapsible,progress,
                 before_after,empty,rule,message,modal_frame}.rs                  stil güncellemesi
src/tui/shell.rs                 çerçeve: rozet, adım göstergesi, isteğe bağlı şerit, bağlam, inline_buttons kısayolları
src/tui/screen.rs                ScreenId::Editor (Wizard/WizStep kalkar), StepLine::flow, Screen::context/inline_buttons
src/tui/hit.rs                   HitTarget::Chip{group,index} (basma), ScrollStep{id,lines}
src/tui/action.rs                Target::Editor(EditorStart), EditorStart, EditorFocus, StartPoint (TemplateId yerine),
                                 Action::Move{up}, Undo, Redo, FKey(u8); keymap: Alt+↑↓, Ctrl+Z/Y, F2–F12
src/tui/input.rs                 (gerekirse imleç yardımcıları)
src/tui/app.rs                   RecordCache, App.record_cache, QueryKind::AllRecords, QueryResult::AllRecords
src/tui/mod.rs, src/tui/testkit.rs, src/tui/text/mod.rs (+ `pub mod rule_text;` bildirimi)
src/tui/rules_view.rs            YENİ: RuleOutcome, rule_outcomes, item_rule, short_label, per_rule_counts, rule_from_note
src/tui/screens/mod.rs           Target::Editor yönlendirmesi, `pub mod editor;`
src/tui/modals/**                Dialog/pencere görünümü (popup.rs ile), W-SOR/W-KAYIT/W-CIKIS/W-UYGCIKIS/W-DOSYA/W-HATA/W-LISTE
(tek seferlik geçiş) Target::Wizard → Target::Editor çağrı yerleri: menu, jobs, preview, zones, records,
                                 history, accounts, onboarding; wizard/ ScreenId uyarlaması

DÜZENLEYİCİ
src/tui/screens/editor/**        YENİ: mod.rs (Editor ekranı), state.rs (odak, yürüyüş, undo), sentence_view.rs,
                                 table_view.rs, live_view.rs, toml_view.rs, job_tab.rs, live.rs (plan_zone, gen),
                                 suggest.rs (öneri özeti), popups/{value,name,rtype,quant,join,scope,kind,content,
                                 repeat,settings,menu,start,save,consent}.rs, forms.rs (eski cond_form/action_form),
                                 tests.rs
src/tui/screens/wizard/**        SİLİNDİ (cond_form/action_form → editor/forms.rs, git mv)
src/tui/draft.rs                 JobDraft{rules: Vec<RuleDraft>}, RuleDraft, CondDraft, ActDraft, ZoneDraft,
                                 from_job/to_job/fingerprint, check() (DraftIssue), Undo
src/tui/templates.rs             StartPoint → (RuleDraft, yürüyüş); v1 varsayılanları
src/tui/screens/jobs.rs          I1
src/tui/screens/mismatch.rs      W-UYUSMAZ
src/tui/text/job_text.rs         describe/validation metinleri (motor iletisi eşlemesi)
src/tui/text/rule_text.rs        YENİ: sentence(), parça metinleri, yer tutucu açıklamaları

KEŞİF (hesap, geçmiş)
src/tui/screens/{menu,onboarding,account_form,accounts,zones,records,history,run_detail,rollback,help}.rs
src/tui/screens/accounts/kit.rs
src/tui/text/{accounts_text,journal_text,help_texts}.rs
README.md (## TUI bölümü)

ÖNİZLEME (ve uygulama)
src/tui/plan_view.rs
src/tui/screens/{scan,preview,detail,confirm,applying,result}.rs
src/tui/text/plan_text.rs

MOTOR (src/job.rs, src/engine.rs, …): v2 sabit; TUI işi motor değişikliği gerektirmez.
```

### 6.3 Core API

Görsel çekirdek: tema, bileşen kataloğu, kabuk çerçevesi, pencere görünümü, fare isabet altyapısı. Aşağıdaki
imzalar **koddan alınmıştır** ve derlenir. Görsel olmayan ekler (`ScreenId::Editor`, `Target::Editor`/
`EditorStart`/`StartPoint`, `Action::{Move, Undo, Redo, FKey}` + keymap, kayıt önbelleği, `rules_view.rs`)
aşağıda ayrıca listelenmiştir.

**Spesifikasyondan farklar (kod esas):**

| Spesifikasyonda | Kodda | Neden |
|---|---|---|
| `BorderKind { Idle, Focus, Danger }` | `+ Info` | Bilgi penceresi (§2.3: Rounded + kalın kenar) ayrı tür |
| `InlineBtn { id, label, key, enabled, danger }` | `pub type InlineBtn = ButtonSpec;` | Aynı liste `Screen::inline_buttons()` için de kullanılır; `disabled_reason` hazır |
| `BorderTabs` `panel.rs`'te | `tabs.rs`'te (`panel` yeniden dışa vermez; `widgets::tabs::BorderTabs`) | Sekme satırı ve kenar sekmesi aynı yapıyı kullanır; `focused` alanı eklendi |
| `TableSpec.rows: Vec<Vec<Span>>`, `scroll: Option<ScrollId>` | `rows: Vec<Vec<Line>>`, `scrollbar: ScrollbarAt` | Çok parçalı renkli hücre; kaydırma çubuğu kimliği her zaman `ScrollId(list.0)` |
| `Laid.lines: Vec<Vec<(u16, usize)>>` | `Vec<Vec<Placed{x, piece, text}>>` + `fixes` | Kırılan sözcük ve `…` kısaltılmış parça metni çizim ile aynı kaynaktan |
| Panel iç alanı | Solda/sağda 1 boşluk dolgu (`flush(true)` ile kapanır) | Mockup'lardaki `┃ EĞER` görünümü |
| — | `HitTarget::Outside` | Katman 1 penceresinde "dışarı tık kapatır" |

```rust
// ── theme.rs ───────────────────────────────────────────────────────────────────────────
pub enum Palette { Dark, Light, Neutral }                       // Default: Neutral
pub enum BorderKind { Idle, Focus, Danger, Info }               // Default: Idle
pub enum Tok { Text, Muted, Accent, Ok, Change, Danger, Attention, Focus, FocusIdle, Header,
               Zebra, BadgeInfo, BadgeDanger, Chip, ChipEmpty, Disabled }
pub struct Theme { pub color: bool, pub ascii: bool, pub g: &'static Glyphs, pub focus_dim: bool,
                   pub palette: Palette, pub rich: bool }
impl Theme {
    pub fn new(ascii: bool, color: bool) -> Theme;              // palet/zengin kip ortamdan (testte Neutral)
    pub fn detect() -> Theme;                                   // CFDNS_THEME, COLORFGBG, NO_COLOR, CFDNS_ASCII
    pub fn with_palette(self, p: Palette, rich: bool) -> Theme;
    pub fn tok(&self, t: Tok) -> Style;
    pub fn zebra(&self, row: usize) -> Style;                   // tek satır + zengin kip; aksi Style::default()
    pub fn border_type(&self, k: BorderKind) -> BorderType;     // ASCII'de Plain
    pub fn border_set(&self, k: BorderKind) -> Option<symbols::border::Set>;  // yalnız ASCII'de Some
    pub fn border_style(&self, k: BorderKind) -> Style;
    pub fn block(&self, k: BorderKind) -> Block<'static>;       // tür + küme + stil uygulanmış Block
    // v1 (korunur, tok()'a yönlenir): base bold dim focus selected strip ok update danger
    //   conflict warn uncertain kind(ItemKind) border()
}
pub fn detect_look(get: impl Fn(&str) -> Option<String>) -> (Palette, bool);   // saf, testli
pub const UNICODE_SYMBOLS: &str;                                // asciify kapsamı (testler kullanır)
// Glyphs'e eklenenler: on off step_done step_now step_next tab_left tab_right sb_up sb_down
//   sb_track sb_thumb row_menu move_up move_down gauge_full gauge_empty

// ── hit.rs ─────────────────────────────────────────────────────────────────────────────
pub enum HitTarget { …,
    Chip { group: FieldId, index: usize },   // bas-bırak → ekrana Action::Click{target: Chip{..}, repeat:false}
    ScrollStep { id: ScrollId, lines: i16 }, // Down → Action::Scroll{target: Some(id), lines}
    Outside,                                 // katman 1 penceresi dışı → Action::Click{target: Outside, ..}
}
impl ListId { pub const fn scroll_id(self) -> ScrollId; }     // ScrollId(list.0); ListId: Default

// ── screen.rs ──────────────────────────────────────────────────────────────────────────
pub const FLOW_STEPS: [&str; 4] = ["Hazırla", "Önizle", "Onay", "Sonuç"];
pub struct StepLine { pub location, pub safety, pub rollback, pub crumbs, pub flow: Option<u8> }
impl StepLine {
    pub fn flow(step: u8, safety: Safety) -> StepLine;  // gösterge; sığmazsa "Adım n/4: Ad" kısa biçimi
    pub fn sub(self, s: &str) -> StepLine;              // "Adım 2/4: Önizle › Ayrıntı" (her zaman kısa)
}
pub trait Screen { …
    fn inline_buttons(&self, _app: &App) -> Vec<ButtonSpec> { vec![] } // kenar düğmeleri: kısayol + devre dışı nedeni
    fn context(&self, _app: &App) -> Option<String> { None }          // mesaj satırının sağı (soluk)
}

// ── widgets/mod.rs ─────────────────────────────────────────────────────────────────────
pub enum SizeClass { Narrow, Medium, Wide }
pub fn size_class(area: Rect) -> SizeClass;            // f.area() ile çağırın (içerik alanı değil)

// ── widgets/button_bar.rs ──────────────────────────────────────────────────────────────
pub enum BtnState { Normal, Focused, Pressed, Disabled }
pub fn button_style(b: &ButtonSpec, st: BtnState, t: &Theme) -> Style;
pub fn button_span(b: &ButtonSpec, st: BtnState, t: &Theme) -> Span<'static>;  // "[ Etiket (K) ]" / "‹…›"
pub fn edge_text(b: &ButtonSpec, g: &Glyphs) -> String;                        // kenar: "[+ Koşul (K)]"
// v1: button_text, layout, render (düğme çubuğu), render_inline — değişmedi

// ── widgets/panel.rs ───────────────────────────────────────────────────────────────────
pub type InlineBtn = ButtonSpec;
pub struct Panel<'a> { pub title: &'a str, pub kind: BorderKind, pub right: Option<Line<'a>>,
    pub tabs: Option<BorderTabs>, pub bottom: &'a [InlineBtn], pub bottom_focus: Option<ButtonId>,
    pub bottom_right: Option<Line<'a>>, pub flush: bool }
impl<'a> Panel<'a> {
    pub fn new(title: &'a str) -> Self;  // + kind(k) focused(bool) right(l) tabs(t) bottom(&[..])
                                         //   bottom_focus(Option<ButtonId>) bottom_right(l) flush(bool)
}
pub fn render(f: &mut Frame, area: Rect, t: &Theme, hits: &mut HitMap, layer: u8, p: &Panel) -> Rect; // iç alan
pub fn bottom_right(f: &mut Frame, area: Rect, l: Line);       // konum metnini tablo çizildikten SONRA yazmak için
pub fn title_text(t: &Theme, kind: BorderKind, title: &str) -> String;   // "▶ Ad " / " ⚠ Ad " / " Ad "

// ── widgets/tabs.rs ────────────────────────────────────────────────────────────────────
pub struct BorderTabs { pub group: ListId, pub titles: Vec<String>, pub selected: usize, pub focused: bool }
impl BorderTabs { pub fn new(group: ListId, titles: Vec<String>, selected: usize) -> Self; // focused=true
                  pub fn focused(self, on: bool) -> Self; }
pub fn render_row(f: &mut Frame, area: Rect, t: &Theme, hits: &mut HitMap, layer: u8,
                  tabs: &BorderTabs) -> u16;                                   // ratatui Tabs, "│" ayraç
pub fn render_in_border(f: &mut Frame, block_area: Rect, t: &Theme, hits: &mut HitMap, layer: u8,
                        tabs: &BorderTabs, right_align: bool) -> u16;          // panelin üst kenarı
pub fn fit(widths: &[u16], selected: usize, max_w: u16) -> (usize, usize, bool);   // taşma: ◂ ▸
// v1: render (… "[Ad]" …), step — değişmedi

// ── widgets/table.rs ───────────────────────────────────────────────────────────────────
pub use check_list::{ListCursor, ListEvent};
pub struct Column { pub title: &'static str, pub width: Constraint }  // Column::new(t, w) const
pub enum ScrollbarAt { Off, Inside /*varsayılan*/, Border(Rect /*panelin dış alanı*/) }
pub struct TableSpec<'a> { pub list: ListId, pub columns: &'a [Column], pub rows: Vec<Vec<Line<'a>>>,
    pub row_style: Vec<Style>, pub check: Option<Vec<Option<bool>>>, pub focused: bool,
    pub scrollbar: ScrollbarAt, pub empty: Option<&'a str> }                  // Default derive
pub const CHECK_W: u16 = 3; pub const CHECK_TITLE: &str = "Seç";
pub fn render(f: &mut Frame, area: Rect, t: &Theme, hits: &mut HitMap, layer: u8,
              spec: &TableSpec, cur: &mut ListCursor);   // cur.view_h = area.height - 1 (başlık)

// ── widgets/scrollbar.rs ───────────────────────────────────────────────────────────────
pub fn render(f, area /*panel dış alanı*/, t, hits, layer, id: ScrollId, total: usize, top: usize, view: usize);
pub fn render_in(f, area /*kenarsız: sağ sütun*/, t, hits, layer, id, total, top, view);
pub fn position_text(total: usize, top: usize, view: usize) -> String;     // "1-13 / 15"

// ── widgets/gauge.rs ───────────────────────────────────────────────────────────────────
pub fn line(f: &mut Frame, area: Rect, t: &Theme, done: usize, total: usize, label: &str);  // "34 / 66 x ━━──"
pub fn block(f: &mut Frame, area: Rect, t: &Theme, done: usize, total: usize, label: &str); // Gauge, etiket ortada
pub fn ratio(done: usize, total: usize) -> f64; pub fn label_text(done, total, label) -> String;

// ── widgets/popup.rs ───────────────────────────────────────────────────────────────────
pub enum Place { Center, Below(Rect) }
pub struct PopupSpec<'a> { pub title: &'a str, pub w: u16, pub h: u16, pub kind: BorderKind, pub place: Place,
    pub dim: bool, pub bottom: &'a [InlineBtn], pub bottom_right: Option<Line<'a>> }   // Default derive
pub fn rect(area: Rect, w: u16, h: u16, place: Place) -> Rect;             // saf: altta sığmazsa üstte
pub fn render(f: &mut Frame, area: Rect, t: &Theme, hits: &mut HitMap, layer: u8, p: &PopupSpec) -> Rect;
//   dim=true  (katman 2): arka plan soluk, dışarı tık yok sayılır
//   dim=false (katman 1): tüm ekran HitTarget::Outside; ekran Click{Outside} alınca pencereyi kapatır

// ── widgets/sentence.rs ────────────────────────────────────────────────────────────────
pub enum ChipState { Normal, Focus, Empty, Error, Muted }
pub enum Piece { Word(String), Chip { index: usize, text: String, state: ChipState }, Break, Indent(u16),
                 Note(String), ErrorLine(String), FixBtn { id: ButtonId, label: String } }
pub struct Placed { pub x: u16, pub piece: usize, pub text: String }
pub struct Laid { pub lines: Vec<Vec<Placed>>, pub chips: Vec<(usize, Rect)>,
                  pub fixes: Vec<(ButtonId, Rect)>, pub height: u16 }        // Rect'ler göreli
impl Laid { pub fn chip_rect(&self, index: usize) -> Option<Rect>; }        // Place::Below için
pub fn layout(pieces: &[Piece], width: u16) -> Laid;                         // saf
pub fn render(f: &mut Frame, area: Rect, t: &Theme, hits: &mut HitMap, layer: u8,
              group: FieldId, pieces: &[Piece], laid: &Laid, scroll: u16);
pub fn chip_text(text: &str, state: ChipState, err_glyph: &str) -> String;  // "[x]" "[? x]" "[x] ✗"

// ── widgets/list.rs, kv.rs, badge.rs ───────────────────────────────────────────────────
pub struct Entry<'a> { pub title: Line<'a>, pub desc: Option<Line<'a>> }    // Entry::new(t).desc(d)
pub fn list(f: &mut Frame, area: Rect, t: &Theme, hits: &mut HitMap, layer: u8, id: ListId,
            items: &[Entry], cur: &mut ListCursor, focused: bool);         // cur.view_h = görünen öğe sayısı
pub fn kv_lines(t: &Theme, rows: &[(&str, String)]) -> Vec<Line<'static>>; // "Hesap    : x"
pub fn badge(t: &Theme, text: &str, kind: Tok) -> Span<'static>;           // Badge*/Focus: " metin "
pub fn validity(t: &Theme, problems: usize) -> Span<'static>;              // "✓ geçerli" / "✗ n sorun"
pub fn on_off(t: &Theme, on: bool) -> Span<'static>;                       // "● açık" / "○ kapalı"

// ── widgets/modal_frame.rs, modals/mod.rs ──────────────────────────────────────────────
pub fn frame_kind(f, area, theme, title, w, h, kind: BorderKind) -> Rect;  // v1 frame() = Info
impl Dialog { pub kind: BorderKind /*Info*/; pub fn kind(self, k: BorderKind) -> Self; }
//   W-UYGCIKIS Danger yapıldı. W-DURDUR (applying.rs) ve O1 (confirm.rs) G2'nin işi.

// ── shell.rs (çerçeve) ─────────────────────────────────────────────────────────────────
pub fn flow_spans(t: &Theme, step: u8) -> Vec<Span<'static>>;
pub fn hint_line(t: &Theme, hint: &str) -> Line<'static>;   // tuş adları BOLD, açıklama Muted
pub fn is_key_token(s: &str) -> bool;

// ── testkit.rs ─────────────────────────────────────────────────────────────────────────
pub struct CatalogScreen { … }   // bütün v2 bileşenlerini kullanan referans ekran (örnek kod)
pub mod catalog_ids;             // SENT, TABLE, RULES, VIEWS, MENU, COND, COPY, DEL, FIX
// assert_invariants: + en fazla bir '┏' (odak paneli), + inline_buttons kısayolları,
//                    + ASCII'de UNICODE_SYMBOLS'ün hiçbiri
```

**Çerçeve (shell) davranışı:**

- Satır 1: ` cfdns ` rozeti + ` Toplu DNS Aracı │ Hesap: <ad> <durum> │ İş: <ad>[ *]`. Durum `✓` Ok, `✗` Danger,
  `⚠` Attention, diğerleri soluk. Yer darsa önce "Toplu DNS Aracı" düşer, sonra iş adı kısalır (`*` hep görünür).
  En az 100 sütunda sağda soluk `F1 Yardım`.
- Satır 2: `StepLine::flow` sığarsa gösterge (`Adım 2/4  ✓ Hazırla ─ ● Önizle ─ ○ Onay ─ ○ Sonuç  · …`); güvenlik
  cümlesi gerekirse kısalır; yine sığmazsa kısa biçim. `DEĞİŞİKLİK MODU` `BadgeDanger`. Kırıntı varsa gösterge
  çizilmez.
- Satır 5 (uyarı şeridi) yalnızca uyarı varken; yoksa içerik 4. satırdan başlar. 80x24: içerik 17 / 16 satır.
- Mesaj satırının sağında `Screen::context()` (mesajla çakışırsa yazılmaz).
- Harf kısayolu: `buttons() ∪ inline_buttons()`; kenar düğmesinin kısayolu odağı içeriğe alır.
- Fare: `Chip` bas-bırak → `Click{Chip}`; `ScrollStep` → `Scroll{Some(id), lines}`; devre dışı `Inline`'a tık →
  `disabled_reason` mesaj satırına; `Outside` → ekrana `Click{Outside}`.

**Görsel olmayan ekler (imzalar aşağıdaki gibi):** `ScreenId::Editor`, `Target::Editor(EditorStart)`,
`EditorFocus`, `StartPoint` (`action.rs`; `templates` yeniden dışa verir), `Action::{Move, Undo, Redo, FKey}` +
keymap, `App.record_cache` (E1'den çıkınca aynı hesap için korunur), `App.editor_focus` (yığındaki E1'e P1 odağı),
`App.modal_open` + `Theme.panel_idle` (pencere açıkken alttaki panel `Idle`), `rules_view.rs`. Fark: önbellek
`QueryKind::Records` (boş tip = bütün kayıtlar) ile doldurulur; ayrı `QueryKind::AllRecords` eklenmedi.

**Önceki "bekleyen" listesi (kayıt için):**

```rust
// screen.rs   pub enum ScreenId { …, Editor, … }                     // Wizard(WizStep) kalkar
// action.rs   pub enum Target { …, Editor(EditorStart), … }
//             pub enum EditorStart { New { start: StartPoint, prefill: Prefill }, EditLoaded { focus: Option<EditorFocus> }, CopyLoaded }
//             pub struct EditorFocus { pub rule: usize, pub action: Option<usize> }
//             pub enum StartPoint { Blank, ARecord, Cross, ForEach, Dmarc, Spf, Mx, Delete, Report }
//             pub enum Action { …, Move { up: bool }, Undo, Redo, FKey(u8) }
// app.rs      pub struct RecordCache { … }  App.record_cache  QueryKind::AllRecords  QueryResult::AllRecords
// rules_view.rs  RuleOutcome, rule_outcomes, item_rule, short_label, per_rule_counts, rule_from_note
```

**Kurallar:**

- Panel ve tablo çizen her ekran, odak durumunu `BorderKind::Focus` ile bildirir.
- Ekranda tek panel `Focus` olabilir; katman 1/2 penceresi açıkken odak penceredir, alttaki panel `Idle` çizilir.
  `assert_invariants` bunu `┏` sayısıyla denetler.
- E1 pencereleri ekranın kendi durumudur; `focus_in_text()` pencere metin alanındayken `true` döner.
- Renk yerine her zaman `theme.tok(Tok::X)`; `Color` doğrudan kullanılmaz.
- Konum metni (`1-5 / 7`) tablo çizildikten sonra `panel::bottom_right` ile yazılır (`cur.view_h` ilk çizimde 0).

### 6.4 Uygulama notları

**Ortak:**

1. `widgets` API'si dışında çizim yardımcısı yazılmaz; eksik bileşen önce `widgets`'a eklenir.
2. Bütün metinler UTF-8 Türkçedir; sözlük v1 §5.6 + §3.1.
3. Her ekran için `testkit::render(…, 80, 24)` snapshot testi yazın. Yalnızca 80 sütuna sığmayı değil, satır
   bütçesini de denetleyin.
4. Gerçek Cloudflare'e asla istek atılmaz: testlerde wiremock, elle denemede `CFDNS_API_BASE` ile yerel bir
   sahte API sunucusu kullanılır (token `smoke-token-123`).
5. "Gizli kısayol yok" testi her ekranda çalışır (`buttons() ∪ inline_buttons()`).

**Düzenleyici:**

1. Önce `draft.rs`:
   - `RuleDraft` metin alanlarında geçersiz değer tutabilir.
   - `to_job() -> Result<Job, Vec<DraftIssue>>`.
   - `from_job` (eski biçim dahil) yazılır.
   - Gidiş-dönüş testi: `jobs/*.toml` → taslak → `Job` → TOML → aynı plan.
2. Sonra `text/rule_text.rs::sentence`: tablo testli; §3.4'teki her satır için.
3. Editör iskeleti:
   - Kural şeridi, panel ve Cümle görünümü.
   - Parça odağı ve fare.
   - Pencereler: ad, tip, değer, nicelik, kapsam, tür, yeni değer.
   - Yürüyüş ve başlangıç noktaları.
   - A1–A4 kabul testleri **bu aşamada** yeşil olmalı (öneriler olmadan).
4. Tam erişim: bağlaç, Tüm ayarlar, tekrar, yer tutucular, satır menüsü, taşıma, Ctrl+Z, öneri düğmeleri, İş sekmesi,
   TOML sekmesi.
5. Canlı deneme ve öneriler: `RecordCache` okuma, W-ONBELLEK, `suggest.rs`, `live.rs`.
   - Eşdeğerlik testi: aynı kayıtlarla canlı deneme = `build_plan`.
6. Tablo görünümü ve `Medium`/`Wide` düzenleri.
7. `screens/wizard/` silinir. `cond_form.rs`/`action_form.rs` mantığı `editor/forms.rs`'e taşınır ve "Tüm ayarlar"
   penceresinde kullanılır.
8. P1'den gelen `EditorFocus` ilgili kural ve eyleme odaklanır.

**Keşif (hesap, geçmiş):**

1. Bütün ekranlar §4'teki panel ve tablo görünümüne taşınır; davranış değişmez.
2. Menü 1. öğe metni; K1/K4'te "sihirbaz" yerine "kural" dili.
3. D1 `[ DMARC işi başlat ]` → `EditorStart::New{start: Dmarc, prefill}`. D2'ye `[ Bundan kural yap ]` eklenir
   (`Report` + `Prefill.condition`).
4. G1 ayrıntısına "Kurallar" satırı, G2'ye kurala göre gruplama (`rules_view` + `journal::load_run_plan`).
5. `help_texts`:
   - `page(ScreenId::Editor)`.
   - Yeni konular: Kurallar, Parçalar, Desenler, Yer tutucular.
   - Sözlük eklemeleri.
   - Tuşlar: Alt+↑↓, Ctrl+Z/Y, F5, `{`.
6. README `## TUI` bölümü E1'e göre güncellenir.

**Önizleme (ve uygulama):**

1. P1:
   - Kural sütunu, `Kural [hepsi ▾]` süzgeci (`PlanView`'a `rule_filter: Option<usize>`).
   - Kurallar sekmesi.
   - Alan adları sekmesinde kural sütunları (`rules_view::rule_outcomes`).
   - `Neden:` satırı (`Job::action_at`, `Rule::label`).
2. `[ İşi düzenle (E) ]` → `EditorStart::EditLoaded{focus: Some(EditorFocus{rule, action})}`.
3. O1 kural kırılımı (`per_rule_counts`), Double kenar; U1/U2 Kural sütunu; P0 Gauge.
4. R1 (geri alma kipi): Kural sütunu ve sekmesi gizlenir; davranış v1 ile aynı.
5. Eski `plan.json` (`rule_index` yok) → `Kural 1` gösterilir; testte bir v1 plan dosyası kullanılır.

---

## 7. Test planı ve kabul

### 7.1 Kapılar (her değişiklikte)

- `cargo build --all-targets`, `cargo test`
- `cargo clippy --all-targets -- -D warnings`
- `cargo fmt --check`
- Gerçek Cloudflare'e istek yok: testlerde wiremock, elle denemede `CFDNS_API_BASE` ile yerel sahte sunucu.

### 7.2 Test verisi F-KURAL

F-KURAL verisi wiremock yardımcılarında (`tests/support` ya da `testkit`) ve elle denemede kullanılan yerel
sahte sunucuda aynıdır:

| Alan adı | Durum | Kayıtlar |
|---|---|---|
| alpha.com.tr | active | A @ 203.0.113.10 · A www 203.0.113.10 · MX @ 10 mail.example.net · TXT @ `v=spf1 ip4:203.0.113.10 -all` |
| beta.com | active | A @ 198.51.100.20 · A www 203.0.113.10 |
| ornek.com.tr | active | A @ 203.0.113.10 · TXT @ `v=spf1 ip4:192.0.2.1 -all` (comment `eski`) · TXT @ `google-site-verification=abc` |
| delta.org | active | A @ 192.0.2.50 |
| eta.com | pending | A @ 203.0.113.10 |

### 7.3 Core (görsel çekirdek) testleri

| Test | Denetlediği |
|---|---|
| `theme_palettes` | Koyu, açık ve nötr renkleri; `NO_COLOR`'da hiçbir hücrede renk olmaması; zengin kip dışında zebra olmaması |
| `ascii_buffer_has_no_unicode_symbols` (genişler) | Yeni kenar ve simge kümesi |
| `panel_border_buttons_clickable` | Kenar düğmeleri `Inline` isabeti, gömülü sekme isabeti |
| `table_header_highlight_check` | Başlık satırı, `▶`, onay kutusu `Check` isabeti, HighlightSpacing'in sütunları kaydırmaması |
| `sentence_layout` | 80/100/120 genişlikte parça bölünmemesi, `…` kısaltma, dikdörtgenlerin çizimle aynı olması |
| `scrollbar_hits`, `popup_place` | Kaydırma isabetleri; Below sığmazsa üstte; Center; dim |
| `frame_budget` | 1–4. satırlar; uyarı yokken içerik 17 satır, varken 16; son 3 satır |
| `step_indicator_fallback` | Sığmayan durumda kısa biçim |
| `no_hidden_shortcuts` (genişler) | `buttons() ∪ inline_buttons()` |
| `rules_view_outcomes` | Etiketli ve etiketsiz iş, kapalı, kapsam dışı, eski plan |
| Bütün eski ekran testleri | Yeni çerçeveyle geçer (beklenen metin güncellemeleri hariç) |

### 7.4 Düzenleyici testleri

| Test | Denetlediği |
|---|---|
| `draft_roundtrip_examples` | `jobs/*.toml` (4 dosya) → taslak → Job → aynı plan (F-KURAL) |
| `legacy_open_save_same_plan` | dmarc-standart aç → kaydet → `[[rules]]` + aynı plan |
| `check_table` | §3.8 tablosundaki her satır için ileti ve öneri düğmesi; motor iletisinin bağlanmayan satırda görünmesi |
| `sentence_table` | §3.4 her satır ve parça metni |
| `walk_sequences` | §3.7 her başlangıç noktası ve satır ekleme yürüyüşü |
| **`accept_a1`…`accept_a5`** | §3.12 tuş/tık dizileri birebir → beklenen plan + TOML anlamca eşitliği; tuş sayısı sabit |
| `for_each_renumber` | Koşul taşıma/silmede referansın güncellenmesi ve `✗` + öneri |
| `undo_redo` | 100 adım; silinen kural geri gelir |
| `live_equals_build_plan` | Aynı kayıtlarla canlı deneme ile `build_plan` aynı kalemleri verir |
| `cache_read_only` | Wiremock yalnızca GET bekler; önbellek diske yazılmaz |
| `editor_snapshots` | 80x24, 100x30, 120x40: boş iş, hata, for_each, İş, Tablo, Canlı, TOML |
| `chip_mouse` | Parçaya tık pencere açar; dışarı tık katman kuralı |
| Kaldırılan sihirbaz testleri | `wizard/tests.rs` kaldırılır; kapsadıkları senaryolar yukarıdaki testlere taşınır (S2 kapsam, S3 koşul formu, S4 Gelişmiş, S5 kaydet) |

### 7.5 Keşif (hesap, geçmiş) testleri

- Her ekranın 80x24 snapshot'ı (M, K1–K4, H1, H2, D1, D2, G1, G1 günlük, G2, G3, Y1).
- `d2_rule_from_record` → `Target::Editor` + doğru `Prefill`.
- `run_detail_groups_by_rule` (v2 plan + eski plan).
- `help_pages_cover_all_screens` (`ScreenId::Editor` dahil).
- Mevcut "Türkçe UTF-8 metin" testleri.

### 7.6 Önizleme (ve uygulama) testleri

| Test | Denetlediği |
|---|---|
| `p1_rule_column_and_filter` | Süzgecin Değişecekler ve Tümü sekmelerinde birlikte çalışması |
| `p1_domains_rule_columns` | EVET, HAYIR, —, ○; 4'ten fazla kural `… +n` |
| `p1_rules_tab_counts` | Kurallar sekmesindeki sayılar |
| `edit_from_preview_focus` | P1'den düzenleyiciye odakla dönüş |
| `o1_rule_breakdown`, `o1_double_border` | O1 kural kırılımı ve kenarlık |
| `legacy_plan_rule_one` | Eski plan dosyasında `Kural 1` gösterimi |
| `r1_hides_rule_ui` | Geri alma kipinde kural öğelerinin gizlenmesi |
| Snapshot'lar | P0, P1 (4 sekme), P2, O1, U1, U2, R1 |

### 7.7 Bütünleşik kabul

1. **tmux 80x24 + yerel sahte API sunucusu** (F-KURAL verisi, `CFDNS_API_BASE`):
   - A1, A2 ve A3 tuş dizileriyle önizlemeye kadar.
   - A1 için "evet" → U2 → G1 → Geri al → R1 → uygula; içerik eski haline döner.
   - Sahte sunucunun portu önceden boş olmalıdır.
2. **120x40** ile aynı senaryolar.
3. **ASCII ve NO_COLOR:** `CFDNS_ASCII=1 NO_COLOR=1` ile M, E1 ve O1'in okunur olması; odak `▶`/`>` ve REVERSED ile
   görünür.
4. **Açık ve koyu tema:** `CFDNS_THEME=acik|koyu|notr` ile ekran görüntüleri.
5. **Gizli kısayol, sızıntı ve sınır durumları:**
   - Gizli kısayol yok.
   - Token hiçbir ekranda ve günlükte görünmez.
   - Önbellek dosyası oluşmaz (`strace`'siz: run ve config klasörlerinde yeni dosya yok).
   - X0 ekranı.
   - Uygulama sırasında Ctrl+C.

**Kabul ölçütü (kullanıcı için):**

- "Herhangi bir alan adında A kaydı X ise Y" (A1) ve "X alan adında A kaydı X ise TXT'yi Y yap" (A2) **sabit seçim
  dayatmadan** TUI'den kurulur, önizlenir ve uygulanır.
- Aynı iş şablonsuz da kurulabilir (A4).
- Her parça değiştirilebilir.
- Motorun her yeteneği §5.1'deki bir öğeden erişilebilir.
- v1'in 52 yeteneği ve güvenlik davranışları korunur (§5.2, §5.3).

---

## 8. Açık kararlar ve riskler

| # | Konu | Öneri |
|---|---|---|
| K-1 | **Alan adları arası koşul.** "beta.com'da A X ise alpha.com.tr'de TXT Y" Motor v2'de yoktur; koşul her zaman kuralın çalıştığı alan adının kendi kayıtlarına bakar. "x alan adında A kaydı x ise…" gibi bir istek bu anlama da gelebilir. | Açık karar. Ekranda `ℹ Koşullar, kuralın çalıştığı alan adının kendi kayıtlarına bakar.` notu yardımda ve kapsam penceresinde yer alır. v3'te `condition.zone = "<alan adı>"` eklenirse koşul satırına `[bu alan adında]` parçası gelir; yer hazırdır. |
| K-2 | **Kural başına tek bağlaç** (VE ya da VEYA) | Pencerede açıklanır; karışık mantık için kuralı kopyalamak önerilir. |
| K-3 | **"İLK duruma göre" değerlendirme sezgiye ters** | `ℹ` satırı, statik `⚠`, Canlı "Tüm kurallar" görünümü ve yardım. |
| R-1 | **80x24 yoğunluğu** | Tek kural paneli, kenara gömülü sekmeler, odak dışı hata satırlarının gizlenmesi, PgUp/PgDn ile kural geçişi. |
| R-2 | **Parça satır kırma ve fare isabeti** | Tek kaynak `sentence::layout`; 3 genişlikte snapshot ve isabet testleri. |
| R-3 | **Canlı denemenin eski veriye dayanması ve API yükü** | İzin penceresi, `önbellek n dk` etiketi, 15 dakika sonra `⚠`, "yalnız kapsamdakiler" seçeneği, iptal, yalnızca bellek; P0 her zaman yeniden okur. |
| R-4 | **Tema algılaması güvenilmez** | Nötr palet varsayılan; `CFDNS_THEME`; odak renge bağlı değil. |
| R-5 | **Belirsiz genişlikli simgeler** | Yalnızca denenmiş tek hücreli simgeler; ASCII kipi. |
| R-6 | **Test kırılımı** (sihirbaz testleri, v1 snapshot'ları) | Önce mevcut ekranlar yeni çerçeveye taşınır; düzenleyicinin kabul testleri sihirbaz senaryolarını devralır. |
| R-7 | **Eski biçimli dosyanın yeni biçimde kaydedilmesi** (eski cfdns okuyamaz) | Kaydet penceresinde not ve `Farklı kaydet…`. |
| R-8 | **Serbestlik ve güvenlik dengesi** | Motorun güvenlik retleri anlık `✗`; SİL ve collapse kırmızı; önizleme ve "evet" zorunlu; sürüm öncesi test ve güvenlik gözden geçirmesi. |
