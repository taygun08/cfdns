# cfdns TUI — Tasarım Spesifikasyonu (v1, kesin)

> Bu belge cfdns TUI'nin ilk sürümünün (v1) tasarım spesifikasyonudur. Üç alternatif UX yaklaşımı
> (sihirbaz / menü+panel / hata önleme) §1'de karşılaştırılır; seçilen tasarım `src/tui/*`, `src/engine.rs`,
> `src/job.rs`, `src/journal.rs`, `src/config.rs`, `src/cf.rs`, `src/main.rs` ve `jobs/dmarc-standart.toml`
> esas alınarak yazılmıştır.

Motor dosyalarına (`engine`, `job`, `journal`, `cf`, `config`, `model`) **dokunulmaz**. Tek kütüphane
değişikliği: `main.rs` içindeki okuma yardımcılarının (`for_each_zone`, zones/MX derleme, records arama,
`JOB_TEMPLATE`) yeni `src/query.rs` modülüne taşınması (CLI çıktısı birebir aynı kalır; bkz. §7.2).

---

## 1. Puanlama ve karar

### 1.1 Puan tablosu (1–10; "uygulama karmaşıklığı"nda yüksek puan = daha kolay uygulanır)

| Kriter | Öneri 1 (sihirbaz) | Öneri 2 (menü+panel) | Öneri 3 (hata önleme) |
|---|:-:|:-:|:-:|
| Acemi kullanıcı anlaşılırlığı | 9 | 8 | 9 |
| Kapsam eksiksizliği (madde 5) | 10 | 9 | 9 |
| Güvenlik hissi | 9 | 8 | 10 |
| 80x24 uygulanabilirliği | 8 | 6 | 7 |
| Uygulama karmaşıklığı | 6 | 6 | 5 |
| **Toplam (50)** | **42** | **37** | **40** |

### 1.2 Karar gerekçesi

**Kazanan: Öneri 1 (sihirbaz).** Ekran envanteri, kapsam izlenebilirliği (61 madde, `log -n`, `accounts`,
`rollback --profile`, `apply --yes` bilinçli yokluğu dahil), adım göstergesi ve tek tip ekran iskeleti en
eksiksiz olan. 80x24'te tam genişlik içerik kullanır (Öneri 2'nin 47/33 iki sütunlu düzeni önizlemede listeyi
36 sütuna sıkıştırıyor ve sağ panel metinlerini 30 karaktere bölüyor).

**Öneri 3'ten alınanlar (güvenlik ve hata önleme):** kalıcı uyarı şeridi (TEST API, hesap uyuşmazlığı, etkin
olmayan token); onay/uygulama ekranlarında ters renkli **DEĞİŞİKLİK MODU** etiketi; her listede zorunlu boş
durum metni; S2/S3'te önbellekteki alan adlarıyla canlı "kaç alan adı tutuyor" sayacı; boş önizlemede "en
yakın gerçek MX" önerisi; koşulsuz iş uyarısı; geri almada **belirsiz kalemlerin varsayılan olarak seçili
gelmemesi**; fare düğmelerinde "bas–aynı hedefte bırak" semantiği ve zaman ölçümsüz çift tık (odaklı satıra
ikinci tık = aç); modal katmanında dışarı tıklamanın yok sayılması; bracketed paste'te satır sonunun asla
"gönder" sayılmaması; önizleme yaşı satırı; geçmiş ayrıntısında niyet+sonucun tek satır olması; "Görünenleri
seç (n)" etiketi; hata kutusunun her zaman "bir şey değişti mi?" sorusunu yanıtlaması.

**Öneri 2'den alınanlar:** "Gelişmiş seçenekler (n) — k değişti" başlığı (gizli ayar kalamaz); her ekran
için `buttons()` listesi ve **"gizli kısayol yok" değişmez testi** (kısayol ⊆ görünür düğmeler);
`ButtonSpec.disabled_reason`; formda odaktaki alanın açıklamasının hep görünmesi; S1'de seçili şablonun ne
yapacağını anlatan önizleme metni; D1'de MX dağılımı; geri almada "ÖNCE" yerine "ŞU AN" etiketi.

**Reddedilenler:** Öneri 2'nin iki sütunlu iskeleti (80x24'te dar), `[ Diğer ▾ ]` taşma menüsü (gizli eylem
yaratır; bunun yerine düğme metinleri 80 sütuna sığacak şekilde sabitlendi), Öneri 1'in 400 ms çift tık
zamanlayıcısı, Öneri 3'ün her ekranda üst çubukta `[Yardım][Çıkış]` düğmeleri (yer kaplıyor; F1 ve tuş
satırı yeterli), Öneri 3'ün "aynı adda hesap varsa üzerine yaz" onay kutusu (yerine: ekleme modu tekrar adı
reddeder, mevcut hesap **Düzenle** ile değiştirilir).

---

## 2. Ekran envanteri ve akış

### 2.1 Ana akış adımları (her ekranda adım satırında görünür)

**Adım 1/4 İşi hazırla → Adım 2/4 Önizleme → Adım 3/4 Onay ve uygulama → Adım 4/4 Sonuç.**
Sihirbazın alt sayacı: `Adım 1/4: İşi hazırla › Soru 3/5: Koşul`. Geri alma akışı aynı adımları
`↺ GERİ ALMA` öneki ile kullanır.

### 2.2 Envanter

| Kod | Ekran | Değiştirir mi? | Bölüm | Nereden gelinir |
|---|---|---|---|---|
| X0 | Pencere çok küçük | Hayır | §3.1 | Her an (<80x24) |
| M | Ana menü | Hayır | §3.1 | Açılış, "Ana menü" düğmeleri |
| K1 | Karşılama (Kurulum 1/3) | Hayır | §3.A | Açılış (hiç hesap yoksa) |
| K2 | Token nasıl oluşturulur (Kurulum 2/3) | Hayır | §3.A | K1 |
| K3 | Hesap ekle / düzenle formu (Kurulum 3/3) | Yalnız ayar dosyası | §3.A | K2, K1, H1 |
| K4 | Bağlantı testi sonucu | Hayır | §3.A | K3 |
| H1 | Cloudflare hesapları | Hayır (seçim) | §3.A | M-6, üst çubukta hesap adına tık, hesap gerekli ekrana hesapsız giriş |
| H2 | Token'ın eriştiği Cloudflare hesapları (`accounts`) | Ayar dosyası (isteğe bağlı) | §3.A | H1 |
| D1 | Alan adlarım (`zones --mx`) | Hayır | §3.A | M-3 |
| D2 | DNS kaydı ara (`records`) | Hayır | §3.A | M-4, D1 |
| I1 | Kayıtlı işlerim | Hayır | §3.B | M-2, `--job` |
| S | İş sihirbazı (S1–S5 + S3e koşul formu + S4e değişiklik formu) | Yalnız iş dosyası | §3.B | M-1, I1, D1, D2 |
| P0 | Önizleme hazırlanıyor (tarama) | Hayır | §3.C | S5, I1, G3 |
| P1 | Önizleme (sekmeler; geri alma kipi = R1) | Hayır | §3.C | P0 |
| P2 | Değişiklik ayrıntısı | Hayır | §3.C | P1 |
| O1 | Uygulama onayı ("evet") | Kapı | §3.C | P1 |
| U1 | Uygulanıyor | **EVET** | §3.C | O1 |
| U2 | Sonuç | Hayır | §3.C | U1 |
| G1 | Geçmiş ve geri alma (sekmeler: İşlemler / Tüm değişiklik günlüğü) | Hayır | §3.D | M-5, U2 |
| G2 | İşlem ayrıntısı | Hayır | §3.D | G1, U2 |
| G3 | Geri alma başlatma penceresi | Hayır | §3.D | G1, G2, U2 |
| Y1 | Yardım ve sözlük | Hayır | §3.1 (altyapı) + §3.D (metinler) | Her ekrandan F1 / `?` |

**Ortak pencereler (Core):** `W-KAYIT` kaydedilmemiş değişiklik, `W-CIKIS` çıkış onayı, `W-UYGCIKIS` uygulama
sürerken çıkış, `W-DOSYA` dosyaya kaydet (iş TOML / önizleme JSON / arama JSON / örnek iş), `W-HATA` hata
kutusu, `W-SOR` genel evet/hayır sorusu (sil, üzerine yaz). Ekrana özgü pencereler (harf = §3 bölümü): `W-UYUSMAZ` hesap uyuşmazlığı
(B), `W-DURDUR` güvenli durdurma sorusu (C), `W-KOSULSUZ` koşulsuz iş uyarısı (B), `W-ALANLISTE` uyan alan
adları listesi (B), `W-SECICI` hesap seçici (A; H1'in seçici kipi).

### 2.3 Akış diyagramı

```
 AÇILIŞ ─(hiç hesap yok)─► K1 ─[Başlayalım]─► K2 ─[İleri]─► K3 ─[Kaydet ve test et]─► K4 ─► M
        │                   └─[Zaten token'ım var]──────────► K3
        ├─(--job DOSYA)───► I1 (iş yüklü ve seçili; --profile verilmişse o hesap seçili)
        └─(normal)────────► M

 M ─1─► S1 Şablon ─► S2 Alan adları ─► S3 Koşul ─► S4 Değişiklik ─► S5 Özet
                                          │ S3e            │ S4e         │[Önizle]
 M ─2─► I1 ─[Önizle]──────────────────────────────────────────────────────┤
        I1 ─[Düzenle]─► S5 (bölümün [Düzenle]'si ─► S2|S3|S4 ─[Özete dön]─► S5)
 M ─3─► D1 ─[Bu MX ile DMARC işi başlat]─► S1 (DMARC şablonu, MX dolu)
        D1 ─[Kayıtlarını ara]─► D2
 M ─4─► D2 ─[Bunlarla iş başlat]─► S1 (Boş şablon, koşul dolu)
 M ─5─► G1 ─[Ayrıntı]─► G2
        G1|G2|U2 ─[Geri al…]─► G3 ─[Önizlemeyi hazırla]─► P0 ─► P1 (R1 kipi)
 M ─6─► H1 ─[Erişilen hesaplar]─► H2 ;  H1 ─[Yeni hesap]─► K3 ─► K4 ─► H1

 P0 ─(bitti)─► P1 ;  P0 ─[Durdur]─► geldiği ekran (hiçbir şey değişmez)
 P1 ─[Ayrıntı]─► P2 ;  P1 ─[JSON kaydet…]─► W-DOSYA ;  P1 ─[İşi düzenle]─► S5
 P1 ─[Uygula…]─► O1 ─("evet" + [Uygula])─► U1 ─(bitti | durduruldu)─► U2
                 O1 ─[Vazgeç]─► P1          U1 ─[Güvenli durdur]─► W-DURDUR
 U2 ─[Ana menü]─► M ;  U2 ─[Geçmişte göster]─► G2 ;  U2 ─[Bu işlemi geri al…]─► G3
 U2 ─[Tekrar önizle]─► P0 (doğrulama amaçlı; beklenen: "hepsi zaten istenen durumda")

 Her ekran: Esc / [Geri] = yığında bir önceki ekran (U1'de Esc = W-DURDUR, U2'de Esc = M)
            F1 / ? = Y1 (açıldığı ekranın "Bu ekran" sekmesi seçili)
            Ctrl+C = çıkış akışı (uygulama sürüyorsa W-UYGCIKIS; kaydedilmemiş iş varsa W-KAYIT;
                     aksi halde W-CIKIS). Q yalnız M ve K1'de çıkış akışını başlatır.
```

**Gezinme modeli:** ekranlar bir **yığın** (`Vec<Box<dyn Screen>>`) üzerinde tutulur. `Esc`/`[Geri]` üstteki
ekranı çıkarır. Sihirbaz tek bir ekran nesnesidir (adımlar iç durumdur); sihirbaz içinde Esc **veri
silmez**, bir önceki soruya döner; S1'de Esc sihirbazdan çıkar ve taslak kaydedilmemişse `W-KAYIT` açılır.
"Ana menü" düğmeleri yığını M'ye kadar boşaltır (kaydedilmemiş taslak varsa önce `W-KAYIT`).

**Hesap gerektiren ekranlar** (S, I1→Önizle, D1, D2, G3, H2): seçili hesap yoksa önce `W-SECICI` açılır
(tek hesap varsa otomatik seçilir ve doğrulanır), seçimden sonra hedef ekrana devam edilir.

---

## 3. Ekranlar

### 3.0 Ortak çerçeve (her ekranda aynı; 80x24 bütçesi)

| Satır | Bölge | Kural |
|---|---|---|
| 1 | **Üst çubuk** | ` cfdns · Toplu DNS Aracı    Hesap: <ad> <durum>    İş: <ad>[ *]`. Durum: `✓ bağlı` / `… deneniyor` / `⚠ etkin değil` / `✗ bağlanamadı` / `✗ token yok`; hesap yoksa `Hesap: (henüz yok)`, seçilmemişse `Hesap: (seçilmedi)`. `*` = kaydedilmemiş iş. İş adı 20 karakterden uzunsa `…` ile kısaltılır. **Hesap bölümüne tık → H1.** |
| 2 | **Adım/konum satırı** | `<konum> · <güvenlik cümlesi>`. Güvenlik cümlesi ZORUNLU: değiştirmeyen ekranlarda `Bu ekranda hiçbir şey değişmez` (dar kalırsa `Hiçbir şey değişmez`); O1/U1'de satır başında ters renkli ` DEĞİŞİKLİK MODU ` etiketi + `Bu adım Cloudflare'de kayıtları DEĞİŞTİRİR`. Konum: akış ekranlarında `Adım n/4: Ad`, diğerlerinde kırıntı `Ana menü › Geçmiş › …`. Kırıntı parçalarına tık = o ekrana dön. |
| 3–4 | **Açıklama paneli** | `ℹ ` + 1. satır "bu ekran ne işe yarar"; 2. satır `→ Şimdi: …` (ne yapmalısınız). Önizlemede bu iki satır **özet cümlesidir** (§3.C). Gizlenemez. Pencere ≥30 satırsa 4 satıra kadar genişler. |
| 5 | **Uyarı şeridi / ayraç** | Uyarı yoksa 80 karakter `─`. Varsa ters renk + kalın tek satır: `⚠ TEST SUNUCUSU: …`, `⚠ Bu iş 'musteri-x' hesabı için yazılmış; seçili hesap 'ornek'`, `⚠ Token etkin değil: önizleme ve uygulama başarısız olur`, geri almada `↺ GERİ ALMA: …`. 2+ uyarı varsa `⚠ 2 uyarı — [Göster]` (tıklayınca ya da Tab ile odaklanıp Enter'a basınca tüm uyarıları listeleyen pencere açılır). Kapatılamaz; sebep ortadan kalkınca kaybolur. |
| 6–21 | **İçerik** | 16 satır × 80 sütun. Kenarlıksız; bölümler `── Başlık ───` yatay çizgi ile ayrılır. Taşan içerik dikey kaydırılır (tekerlek, PgUp/PgDn; odak her zaman görünür tutulur). |
| 22 | **Mesaj satırı** | `• bilgi` (8 sn sonra boşa döner), `✓ başarı` (8 sn), `⚠ uyarı` (kalıcı, yeni eylemle silinir), `✗ hata` (kalıcı; yeni eylem ya da Esc ile silinir). Boştayken ekranın "boşta ipucu" metni görünür (ekran tanımında verilir). |
| 23 | **Düğme çubuğu** | Ekranın tüm eylemleri. Birincil düğme solda ve varsayılan odakta. Aralık 2 boşluk, sığmazsa 1 boşluk; her ekranın düğme metinleri 1 boşlukla 80 sütuna **sığacak şekilde sabitlenmiştir**. |
| 24 | **Tuş ipucu** | Varsayılan: ` ↑↓ hareket · Enter seç · Space işaretle · Tab sonraki · Esc geri · F1 yardım`. Ekran tanımı farklı metin verebilir (örn. U1). Metin alanı odaktayken sonuna ` · (yazı alanı: kısayollar kapalı)` eklenmez; bunun yerine satır ` Yazı alanındasınız · Tab sonraki alan · Esc geri · Ctrl+U alanı temizle` olur. |

**Mockup gösterimi:** `[> X <]` odaktaki düğme (gerçekte ters renk + kalın). `▶` liste imleci. `[x]`/`[ ]` onay
kutusu, `(•)`/`( )` tek seçim, `[ değer___ ]` metin alanı, `[ X ▾]` açılır liste, `‹X›` devre dışı düğme
(gerçekte soluk). Mockup'lar 80x24'tür; `@@` yer tutucusu yoktur, metinler **birebir** kullanılır (örnek
veriler: alan adları, sayılar, tarihler hariç).

**Düğme kısayolları (tüm ekranlarda aynı anlam; düğme etiketinde parantez içinde yazar):**

| Harf | Anlam | Harf | Anlam |
|---|---|---|---|
| `A` | Uygula… / Geri almayı uygula… | `J` | JSON kaydet… |
| `P` | Önizle | `N` | Yeni / Ekle (hesap, iş, koşul, değişiklik) |
| `S` | Kaydet (Ctrl+S de) | `R` | Geri al… |
| `E` | Düzenle | `T` | Bağlantıyı test et |
| `D` | Ayrıntı | `U` | Bu hesabı kullan |
| `Y` | Yenile | `/` | Ara |
| `+` / `-` | Görünenleri seç / Hiçbirini seçme | `Q` | Çıkış (yalnız M, K1) |

Harf kısayolu yalnızca o ekranda o harfi taşıyan **görünür ve etkin** bir düğme varsa çalışır. Metin alanı
odaktayken harf kısayolları kapalıdır, `Alt+harf` her zaman çalışır. Türkçe harf kısayol yapılmaz. Rakamlar
yalnız M'de (1–6). Sil/Kaldır gibi yıkıcı düğmelerin kısayolu **yoktur**.

---

### 3.1 Core ekranları

#### X0 — Pencere çok küçük

```text
 Pencere çok küçük.

 cfdns'in düzgün görünmesi için pencereyi en az 80 sütun x 24 satır yapın.
 Şu anki boyut: 64 x 18

 Pencerenin köşesinden sürükleyerek büyütebilir ya da yazı boyutunu
 küçültebilirsiniz (Ctrl ve - tuşları).

 Devam eden bir işlem varsa arka planda sürüyor; hiçbir şey kaybolmaz.
 Çıkmak için: Ctrl+C
```

- `area.width < 80 || area.height < 24` ise yalnızca bu metin `Paragraph` + `Wrap` ile çizilir. `width < 30 ||
  height < 6` ise tek satır: `Pencereyi büyütün (en az 80x24)`. Tüm `Rect` hesapları `saturating_sub`.
- Bu durumda HitMap boştur (fare olayları yok sayılır); klavyede yalnız Ctrl+C işlenir (normal çıkış akışı).
  Arka plan görevleri sürer; pencere büyüyünce aynı ekran aynen çizilir.

#### M — Ana menü

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: -
 Ana menü · Bu ekranda hiçbir şey değişmez
 ℹ Cloudflare DNS kayıtlarını birçok alan adında aynı anda, güvenle değiştirir.
 → Şimdi: yapmak istediğinizi seçin (↑↓ ve Enter, 1-6 tuşu ya da fareyle).
 ⚠ TEST SUNUCUSU: istekler http://127.0.0.1:18923 adresine gidiyor
 ▶ 1  Yeni toplu değişiklik hazırla   (önerilen başlangıç)
      Hazır şablonla adım adım: DMARC, SPF, MX, A kaydı, kayıt silme.
   2  Kayıtlı işlerim
      Daha önce kaydettiğiniz bir işi açın, önizleyin ya da düzenleyin.
   3  Alan adlarım
      Alan adlarınız (domain), durumları ve e-posta (MX) sunucuları.
   4  DNS kaydı ara
      Tüm alan adlarınızda bir kaydı bulun. Hiçbir şey değişmez.
   5  Geçmiş ve geri alma
      Yapılan değişiklikleri görün; gerekirse geri alın.
   6  Cloudflare hesapları
      Hesap ekleyin, bağlantıyı test edin, çalışılacak hesabı seçin.

   ?  Yardım ve sözlük                                        Q  Çıkış
 ✓ Son işlem: dmarc-standart · bugün 17:38 · 3 başarılı  [ Geçmişte göster ]

 • Önce ÖNİZLERSİNİZ (hiçbir şey değişmez); onaylarsanız uygulanır.
 [> Aç <]  [ Yardım (F1) ]  [ Çıkış (Q) ]
 ↑↓ hareket · Enter seç · 1-6 doğrudan aç · Esc/Q çıkış · F1 yardım
```

- **Öğeler:** iki satırlık her blok tek hedeftir. Tek tık = **açar** (menü öğeleri düğme sayılır). ↑↓ imleç,
  Enter/`[ Aç ]` açar, 1–6 doğrudan açar, `?` → Y1, Q/Esc → çıkış akışı.
- **"Son işlem" satırı:** `list_runs` ilk kaydı. Kayıt yoksa satır boş kalır. Son işlem yarım kalmışsa:
  ` ⚠ Yarım kalmış işlem: dmarc-standart · bugün 17:30   [ İncele ]` → G1 (o işlem seçili). `[ Geçmişte göster ]`
  → G2.
- **Hesap durumu:** seçili hesap yoksa 1–5 öğelerinin açıklama satırı yerine `⚠ Önce bir hesap seçin (6)`
  yazar; öğe yine açılır, önce W-SECICI gelir. Token etkin değilse şerit: `⚠ Token etkin değil: önizleme ve
  uygulama başarısız olur. Hesaplar (6) › Bağlantıyı test et`.
- **Boşta mesaj:** `• Önce ÖNİZLERSİNİZ (hiçbir şey değişmez); onaylarsanız uygulanır.`

---

### 3.A Hesaplar ve keşif

#### K1 — Karşılama (Kurulum 1/3)

```text
 cfdns · Toplu DNS Aracı    Hesap: (henüz yok)    İş: -
 Hoş geldiniz › Kurulum 1/3: Tanışma · Bu ekranda hiçbir şey değişmez
 ℹ Henüz bir Cloudflare hesabı tanımlı değil. Önce hesabınızı tanıtacağız.
 → Şimdi: [ Başlayalım ] düğmesine basın (Enter). Yaklaşık 3 dakika sürer.
────────────────────────────────────────────────────────────────────────────────
  cfdns, Cloudflare'de yönettiğiniz çok sayıda alan adının (domain) DNS
  kayıtlarını tek seferde ve güvenli biçimde değiştirmenizi sağlar.
  Örnek: 60 alan adının hepsinde DMARC kaydını aynı değere getirmek.

  Nasıl çalışır?
   1. Hesap     Cloudflare hesabınızı bir kez tanıtırsınız.
   2. İş        Ne değişsin, hangi alan adlarında? Sihirbaz sorar.
   3. Önizleme  Ne değişeceği gösterilir. Bu adımda HİÇBİR ŞEY değişmez.
   4. Uygula    Onaylarsanız ('evet' yazarak) değişiklik yapılır.
   5. Sonuç     Her değişiklik kaydedilir; gerekirse GERİ ALINABİLİR.

  Fare kullanabilirsiniz: düğmelere ve listelere tıklayın, tekerlekle
  kaydırın. Klavye: ↑↓ hareket, Enter seç, Esc geri, F1 yardım.



 
 [> Başlayalım <]  [ Zaten token'ım var: hesap ekle ]  [ Çıkış (Q) ]
 ↑↓ hareket · Enter seç · Space işaretle · Tab sonraki · Esc geri · F1 yardım
```

- Açılış kuralı: `config.accounts` boşsa M yerine K1 açılır (yığın: [K1]). Esc/Q → W-CIKIS.
- `[ Başlayalım ]` → K2. `[ Zaten token'ım var: hesap ekle ]` → K3 (Kurulum 3/3).
- Config dosyası okunamadıysa (bozuk TOML) K1 yerine W-HATA: `✗ Ayar dosyası okunamadı: <yol>` + `<hata ilk
  satırı>` + `Hiçbir şey değişmedi. Dosyayı düzeltip cfdns'i yeniden başlatın.` `[ Kapat ]` (çıkış).
  (Bu durum bugün `run_tui` öncesinde hata olarak döner; davranış aynı kalır, yalnız metin Türkçe.)

#### K2 — Token nasıl oluşturulur (Kurulum 2/3)

```text
 cfdns · Toplu DNS Aracı    Hesap: (henüz yok)    İş: -
 Hoş geldiniz › Kurulum 2/3: Token oluşturun · Bu ekranda hiçbir şey değişmez
 ℹ Token, programın sizin adınıza Cloudflare'e bağlanmasını sağlayan anahtardır.
 → Şimdi: tarayıcıda aşağıdaki adımları izleyin, token'ı kopyalayın, [ İleri ].
────────────────────────────────────────────────────────────────────────────────
  1. https://dash.cloudflare.com adresine girin ve oturum açın.
  2. Sağ üstteki kişi simgesi → "My Profile" (Profilim) → "API Tokens".
  3. "Create Token" (Token oluştur) düğmesine basın.
  4. "Edit zone DNS" şablonunun yanındaki "Use template" düğmesine basın.
  5. "Permissions" (İzinler) bölümü şu iki satırı içermeli:
       Zone · DNS  · Edit    → DNS kayıtlarını değiştirebilmek için
       Zone · Zone · Read    → alan adlarını listeleyebilmek için
     İkinci satır yoksa "+ Add more" ile ekleyin.
  6. "Zone Resources": Include · All zones (tüm alan adları).
  7. "Continue to summary" → "Create Token".
  8. Görünen uzun metni KOPYALAYIN. Cloudflare onu bir daha göstermez.
     Token bir şifre gibidir; kimseyle paylaşmayın.
  İsteğe bağlı: "Erişilen hesaplar" listesi için Account · Account Settings ·
  Read izni de ekleyin (zorunlu değil).
  Hesaba ait token (Account API Tokens) kullanıyorsanız sonraki adımda
  "Gelişmiş seçenekler › Account ID" alanını doldurun.

 [> İleri: token'ı girin <]  [ Geri ]
 ↑↓ hareket · Enter seç · Space işaretle · Tab sonraki · Esc geri · F1 yardım
```

- İçerik 16 satıra tam sığar. `[ İleri: token'ı girin ]` → K3. Esc/`[ Geri ]` → K1.

#### K3 — Hesap ekle / düzenle (Kurulum 3/3; H1 › Yeni hesap / Düzenle)

```text
 cfdns · Toplu DNS Aracı    Hesap: (henüz yok)    İş: -
 Hoş geldiniz › Kurulum 3/3: Hesabı tanıtın · Yalnızca ayar dosyası yazılır
 ℹ Hesaba kısa bir ad verin ve token'ın nereden okunacağını seçin.
 → Şimdi: alanları doldurun (Tab: sonraki alan), sonra [ Kaydet ve test et ].
────────────────────────────────────────────────────────────────────────────────
  Hesap adı (kendi verdiğiniz kısa ad)
  [ ornek___________________ ]  ✓
    Sadece harf, rakam, - ve _ kullanın. Örn: ornek, musteri-x

  Token nereden okunsun?
  (•) Ortam değişkeninden (önerilen: token dosyaya yazılmaz)
  ( ) Token'ı buraya yapıştıracağım (ayar dosyasına yazılır, izin 600)

  Ortam değişkeninin adı
  [ CF_API_TOKEN_ORNEK______ ]  ⚠ bu terminalde tanımlı değil
    Terminalde: export CF_API_TOKEN_ORNEK='<token>' yazıp cfdns'i
    yeniden başlatın. Kalıcı olsun diye aynı satırı ~/.zshrc'ye ekleyin.

  ▸ Gelişmiş seçenekler (Account ID, açıklama) — boş


 ⚠ Değişken tanımlı değil: kaydedebilirsiniz ama bağlantı testi başarısız olur.
 [> Kaydet ve test et <]  [ Geri ]
 Yazı alanındasınız · Tab sonraki alan · Esc geri · Ctrl+U alanı temizle
```

**"Token'ı buraya yapıştıracağım" seçilince** "Ortam değişkeninin adı" bloğunun yerine:

```popup
  Token
  [ ******** ]  ✓ yapıştırıldı (40 karakter)                    [ Temizle ]
    Ctrl+Shift+V ya da sağ tık → Yapıştır. Token ekranda asla gösterilmez.
```

**Gelişmiş açıkken** (`▾`), kaydırılabilir form devamı:

```popup
  ▾ Gelişmiş seçenekler
    Account ID (isteğe bağlı)  [ ______________________________ ]
      Token birden fazla Cloudflare hesabını görüyorsa tek hesaba kısıtlar.
      Hesaba ait token'da gereklidir. Bilmiyorsanız boş bırakın.
    Açıklama (isteğe bağlı)    [ ______________________________ ]
      Örn: Örnek Ltd. ana hesap
```

- **Alanlar ve kurallar** (mevcut `ProfileForm::to_profile` kurallarının alan bazlı karşılığı; metinler birebir):
  - Ad boş: `✗ Hesap adı boş olamaz.` · Geçersiz karakter: `✗ Sadece harf, rakam, - ve _ kullanın.` ·
    Ekleme kipinde ad varsa: `✗ Bu ad zaten var. Değiştirmek için Hesaplar ekranında [ Düzenle ] kullanın.`
  - Ortam değişkeni adı: ad yazıldıkça `fallback_token_env(ad)` (= `CF_API_TOKEN_<AD>`) önerilir; kullanıcı alanı
    elle değiştirince öneri durur. Canlı: `✓ bu terminalde tanımlı (değeri gizli)` / `⚠ bu terminalde tanımlı
    değil` (engellemez). Geçersiz karakter: `✗ Sadece büyük harf, rakam ve _ kullanın.`
  - Token alanı: maskeli, **her zaman sabit 8 yıldız** + `(N karakter)`; bracketed paste tek parça alınır,
    baş/son boşluk ve satır sonları kırpılır, yapıştırılan `\n` formu **göndermez**. Boşsa `✗ Token boş olamaz.`
  - Tek seçim (•) iki yöntemin aynı anda doldurulmasını imkânsız kılar.
- **Düzenle kipi** (H1 › `[ Düzenle (E) ]`, CLI `profiles add --force` karşılığı): ad alanı kilitli
  (`Ad düzenlemede değiştirilemez`); token alanı boş gelir, altında `Değiştirmek istemiyorsanız boş bırakın.`;
  env adı/Account ID/açıklama dolu gelir. Mesaj satırı (kalıcı ⚠): `⚠ Kaydedince ayar dosyası yeniden yazılır;
  dosyadaki elle yazılmış yorumlar korunmaz.` Başlık: `Ana menü › Hesaplar › Hesabı düzenle: ornek`.
- **Ekleme kipi H1'den:** başlık `Ana menü › Hesaplar › Yeni hesap · Yalnızca ayar dosyası yazılır`.
- `[ Kaydet ve test et ]`: hatalı alan varken devre dışı, `disabled_reason`: `Önce 1 alanı düzeltin`; tıklanınca
  ilk hatalı alana odaklanır. Başarılı kayıtta `Config::save` (doğrudan token varsa dosya izni 600, mevcut
  davranış), hesap **seçili** yapılır, `start_verify` başlar ve K4 açılır (Kurulum değilse K4 "Hesaplar"
  kırıntısıyla).
- Esc/`[ Geri ]`: doldurulmuş alan varsa W-SOR: başlık `Girdiğiniz bilgiler kaydedilmedi`, metin `Formdan
  çıkılsın mı? Girdikleriniz kaybolur.`, düğmeler `[> Forma dön <]  [ Kaydetmeden çık ]`.
- Bellekte: kayıt sonrası token alanı `clear()` edilir. Token hiçbir mesaja, loga, `Debug` çıktısına girmez.

#### K4 — Bağlantı testi sonucu

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: -
 Hoş geldiniz › Kurulum 3/3: Bağlantı testi · Hiçbir şey değişmedi
 ℹ cfdns, token'ın çalıştığını Cloudflare'e sordu. Sonuç aşağıda.
 → Şimdi: her şey yolundaysa [ Yeni değişiklik hazırla ] ile başlayın.
────────────────────────────────────────────────────────────────────────────────
  ✓ Token geçerli ve etkin (active).
  ✓ Hesap kaydedildi: ornek (ayar dosyası: ~/.config/cfdns/config.toml)
  ✓ Bu hesap seçili hesap olarak ayarlandı.

  Sırada ne var?
   • "Alan adlarım" ile alan adlarınızı ve e-posta sunucularını görün.
   • "Yeni toplu değişiklik hazırla" ile hazır bir şablondan başlayın.










 [> Yeni değişiklik hazırla <]  [ Ana menü ]  [ Başka hesap ekle (N) ]
 ↑↓ hareket · Enter seç · Space işaretle · Tab sonraki · Esc geri · F1 yardım
```

- Doğrulama sürerken ilk satır `… Cloudflare'e soruluyor…` ve düğmeler etkin (kullanıcı beklemek zorunda değil).
- Hesap `account_id` taşıyorsa doğrulama `verify_with_account(Some(id))` ile yapılır ve ek satır:
  `ℹ Bu token bir hesaba ait (account-owned); Account ID ile doğrulandı.`
- **Hata satırları** (birebir; ilk satırın yerine; hesap her durumda kayıtlıdır):
  - 401/403: `✗ Cloudflare token'ı reddetti. Yanlış kopyalanmış ya da iptal edilmiş olabilir.` + düğme
    `[ Hesabı düzenle (E) ]` (K3 düzenle kipi).
  - Etkin değil: `⚠ Token tanınıyor ama etkin değil ('<durum>'). Önizleme ve uygulama başarısız olur.`
    (`is_active_status` uyarısı; şeride de taşınır).
  - Env tanımsız: `✗ CF_API_TOKEN_ORNEK tanımlı değil. Terminalde export … yazıp cfdns'i yeniden başlatın.`
  - Hesaba ait token, Account ID yok (verify 401 + hesap token'ı ipucu): `✗ Bu token bir hesaba ait
    görünüyor; [ Hesabı düzenle ] › Gelişmiş › Account ID girin (Cloudflare panelinde sağ altta).`
  - Ağ: `✗ Cloudflare'e ulaşılamadı. İnternet bağlantınızı kontrol edip [ Tekrar dene (T) ].`
- Düğmeler: `[ Yeni değişiklik hazırla ]` → yığını M'ye indirip S1 açar; `[ Ana menü ]` → M; `[ Başka hesap
  ekle ]` → K3 (ekleme). Kurulum dışında (H1'den gelindiyse) `[ Hesaplara dön ]` birincil düğmedir.

#### H1 — Cloudflare hesapları (ve W-SECICI seçici kipi)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: -
 Ana menü › Cloudflare hesapları · Bu ekranda hiçbir şey değişmez
 ℹ Bu programa tanıttığınız hesaplar. Token'lar hiçbir zaman gösterilmez.
 → Şimdi: çalışmak istediğiniz hesabı seçip [ Bu hesabı kullan ]'a basın.
────────────────────────────────────────────────────────────────────────────────
     Hesap          Durum                 Token nereden okunuyor?
 ▶ ● ornek          ✓ bağlı (active)      Ortam değişkeni CF_TEST_TOKEN
     musteri-x      ✗ token yok           Ortam değişkeni CF_TOKEN_MX (tanımsız)
     eski-hesap     ⚠ etkin değil         Ayar dosyasında (gizli)

 ● = şu an kullanılan hesap
── Seçili: ornek ──────────────────────────────────────────────────────────
  Açıklama   : Örnek Ltd. ana hesap
  Account ID : acc-ornek
  Son test   : ✓ etkin (active) · bugün 17:35
  Ayar dosyası: ~/.config/cfdns/config.toml
  [ Erişilen hesaplar… ]  (bu token'ın gördüğü Cloudflare hesapları)





[> Bu hesabı kullan (U) <] [ Test et (T) ] [ Yeni (N) ] [ Düzenle (E) ] [ Geri ]
 ↑↓ hareket · Enter kullan · Tab sonraki · Esc geri · F1 yardım
```

- **Ek düğme** (ikinci sırada değil; seçili hesap panelinin altında satır içi düğme): `[ Erişilen hesaplar… ]`
  → H2. (Düğme çubuğuna sığmadığı için içerik alanında durur; HitMap'e ve Tab sırasına dahildir; kısayolu yok.)
- **Token kaynağı metni** (`AccountProfile::auth_source` çıktısından birebir çeviri): `config` → `Ayar
  dosyasında (gizli)`; `env:X` → `Ortam değişkeni X`; `config (global key)` / `env:X (global key)` →
  `E-posta + Global API Key (eski yöntem)`; `eksik (X tanımsız)` → `Ortam değişkeni X (tanımsız)`.
- **Durum metinleri:** `… deneniyor`, `✓ bağlı (active)`, `⚠ etkin değil`, `✗ token yok`, `✗ reddedildi`,
  `✗ bağlanamadı`, test edilmemiş: `· test edilmedi`.
- `[ Bu hesabı kullan ]` (Enter da): hesabı seçer ve doğrular (mevcut `select_profile` + `start_verify`).
  Yüklü işin hesabı farklıysa W-UYUSMAZ açılır (B'nin penceresi; Core `Nav::Modal` ile). Uygulama sürerken
  devre dışı: `‹Bu hesabı kullan› İşlem sürerken hesap değiştirilemez`.
- **Seçili satırın paneli** hata ayrıntısını da gösterir: `Durum : ✗ CF_TOKEN_MX tanımlı değil. Terminalde
  export CF_TOKEN_MX='<token>' yazıp cfdns'i yeniden başlatın.`
- **Seçici kipi (W-SECICI):** hesap gerektiren bir ekrana hesapsız girilince H1 tam ekran açılır; adım satırı
  `Hesap seçin · Bu ekranda hiçbir şey değişmez`, açıklama `→ Şimdi: devam etmek için bir hesap seçin.`,
  birincil düğme `[> Seç ve devam et <]`; seçim sonrası H1 kapanır ve hedef ekran açılır. `[ Yeni (N) ]` K3'ü
  açar, kayıttan sonra seçiciye döner.
- **Boş durum:** liste yerine `Henüz hesap yok. [ Yeni (N) ] ile ekleyin.` (normalde K1 bunu önler).
- **Fare:** satıra tık odaklar, odaklı satıra ikinci tık = Kullan. Hesap adı başlıktaki üst çubukta da tıklanabilir.

#### H2 — Token'ın eriştiği Cloudflare hesapları (`accounts`)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: -
 Ana menü › Hesaplar › Erişilen hesaplar · Bu ekranda hiçbir şey değişmez
 ℹ ornek token'ının görebildiği Cloudflare hesapları (account).
 → Şimdi: işlemleri tek hesapla sınırlamak isterseniz birini seçip kaydedin.
────────────────────────────────────────────────────────────────────────────────
     Cloudflare hesap adı           Account ID
 ▶   Ornek Sirket A.S.              3f1c0e9a7b2d4c6e8f0a1b2c3d4e5f60  ● kayıtlı
     Ornek Hesap Test               9a8b7c6d5e4f30211234567890abcdef

  Bu token 2 hesaba erişiyor. Önizleme varsayılan olarak ikisindeki tüm alan
  adlarını tarar. Tek hesaba kısıtlamak için [ Bu kimliği kaydet ]'e basın
  (ornek hesap ayarının Account ID alanına yazılır).
  İş bazında kısıtlama: Sihirbaz › Özet › Gelişmiş › Account ID.









 [> Bu kimliği kaydet (S) <]  [ Kısıtlamayı kaldır ]  [ Yenile (Y) ]  [ Geri ]
 ↑↓ hareket · Enter seç · Space işaretle · Tab sonraki · Esc geri · F1 yardım
```

- Veri: `list_accounts()` arka planda (`QueryKind::Accounts`); yüklenirken `… Cloudflare'den okunuyor`.
- `[ Bu kimliği kaydet ]`: W-SOR `Ayar dosyası güncellensin mi?` / `ornek hesabının Account ID değeri
  '3f1c…5f60' olarak kaydedilecek. Dosyadaki elle yazılmış yorumlar korunmaz.` `[> Vazgeç <] [ Kaydet ]`.
  `[ Kısıtlamayı kaldır ]` aynı pencereyle `account_id = None` yazar; account_id yoksa devre dışı.
- **Boş durum:** `Bu token hiçbir hesabı listeleyemiyor. Token'a "Account Settings · Read" izni verilmemiş
  olabilir; bu, alan adı işlemleri için gerekli DEĞİLDİR.` · Hata: `✗ Liste alınamadı: <ilk satır>`.

#### D1 — Alan adlarım (`zones`, `zones --mx`, `--account-id`)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: -
 Ana menü › Alan adlarım · Bu ekranda hiçbir şey değişmez
 ℹ Hesaptaki alan adları (domain) ve e-postaların gittiği sunucular (MX).
 → Şimdi: aramayla daraltın; bir satırdan iş başlatabilirsiniz.
────────────────────────────────────────────────────────────────────────────────
 Ara: [ example_____ ]  [x] E-posta sunucusunu (MX) göster   66 alan adından 5'i
   Alan adı             Durum       E-posta sunucusu (MX)
 ▶ alpha.com.tr         ✓ etkin     10 mail.example.net
   beta.com             ✓ etkin     10 mail.example.net
   gamma.com.tr         ✓ etkin     10 mail.example.net
   zeta.com             ✓ etkin     10 mail.example.net, 20 yedek.example…
   kappa.org            ○ bekliyor  10 mail.example.net
── alpha.com.tr ────────────────────────────────────────────────────────────────
  Durum: etkin (active) · Cloudflare hesabı: Ornek Hesap · Kimlik: 9be41c…
  MX: 10 mail.example.net
  "○ bekliyor" alan adları (kurulumu bitmemiş) işlere varsayılan olarak dahil
  edilmez. MX dağılımı: mail.example.net 5 · mx.google.com 2 · (yok) 1
 [ Gelişmiş: Account ID ▸ ]



 • Arama hem alan adında hem MX değerinde arar.
 [> DMARC işi başlat (N) <] [ Kayıtlarını ara (/) ] [ Yenile (Y) ] [ Geri ]
 ↑↓ hareket · Enter kayıtlarını ara · Tab sonraki · Esc geri · F1 yardım
```

- **MX kutusu:** varsayılan açık (≤200 alan adı); >200 alan adında kapalı başlar ve yanında `(N istek yapılır)`
  yazar. Açılınca her alan adı için MX okunur: satır `MX kayıtları okunuyor… 34/66  [ Durdur ]` (iptal =
  `cancel_task`, `gen` artar). Kapalıyken yalnız `list_zones` (CLI `zones`).
- **Gelişmiş:** `[ Gelişmiş: Account ID ▸ ]` açılınca `Account ID [ acc-ornek___ ]  (boş = tümü; varsayılan:
  hesap ayarındaki)` alanı ve `[ Uygula ]` satır içi düğmesi (CLI `--account-id`).
- **`[ DMARC işi başlat ]`:** seçili satırın **ilk (en düşük öncelikli) MX değeri** ile S1'i DMARC şablonu
  seçili ve koşul değeri dolu açar. MX yoksa devre dışı: `‹DMARC işi başlat› Bu alan adında MX yok`.
- **`[ Kayıtlarını ara ]`** / Enter: D2'yi "Alan adları" alanı bu alan adıyla dolu açar.
- Arama `ZoneSelector` değil düz alt dize eşleşmesidir (büyük/küçük harf duyarsız). Sıralama: ada göre.
- **Boş durumlar:** hesapta alan adı yok: `Bu hesapta alan adı yok ya da token alan adlarını görme iznine
  (Zone · Read) sahip değil. [ Hesaplar ]`; arama boş: `'ornk' ile eşleşen alan adı yok. [ Aramayı temizle ]`.
  MX okunamayan satırda MX sütunu `✗ okunamadı` ve panelde hata ilk satırı; alt satır `MX okunamayan: 2`.
- Alan adı listesi `app.zone_cache`'e yazılır (S2/S3 sayaçları kullanır).

#### D2 — DNS kaydı ara (`records`: tip, isim, glob, içerik, `--account-id`, `--json`)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: -
 Ana menü › DNS kaydı ara · Bu ekranda hiçbir şey değişmez
 ℹ Tüm alan adlarınızda belirli DNS kayıtlarını bulur. Örn: TXT + _dmarc.
 → Şimdi: kayıt tipini seçin, isterseniz filtreleri doldurun, [ Ara ]'ya basın.
────────────────────────────────────────────────────────────────────────────────
 Kayıt tipi [ TXT ▾]   İsim [ _dmarc____ ]  (@ = alan adının kendisi)
 Alan adları [ *__________ ]  (* = hepsi; *.com.tr; virgülle birden çok)
 İçerik şunu içersin [ p=reject____ ]  (büyük/küçük harf fark etmez)
 [ Gelişmiş: Account ID ▸ ]                                       [ Ara ]
── 2 kayıt bulundu, 2 alan adında (66 alan adı tarandı) ────────────────────────
   Alan adı        İsim                  İçerik
 ▶ beta.com        _dmarc.beta.com       v=DMARC1; p=reject
   omega.com.tr    _dmarc.omega.com.tr   v=DMARC1; p=reject; rua=mailto:dmar…
── Tam içerik ──────────────────────────────────────────────────────────────────
  v=DMARC1; p=reject
  TTL: otomatik · Proxy: — · Yorum: —






 [> Ara <]  [ JSON kaydet… (J) ]  [ Bunlarla iş başlat (N) ]  [ Geri ]
 Tab alanlar/liste · Enter ara · ↑↓ sonuç · Esc geri · F1 yardım
```

- Alanlar CLI ile birebir: tip (`KNOWN_RECORD_TYPES` açılır listesi, yazarak süzülür; zorunlu), isim
  (`resolve_name` ile), alan adları (virgüllü glob; `active_only=false` — CLI ile aynı, **bekleyenler dahil**;
  alt satırda `(bekleyen alan adları dahil)` yazar), içerik (alt dize, harf duyarsız), Gelişmiş Account ID.
- Arama sırasında tarama çubuğu: `── Taranıyor 34/66 ── [ Durdur ]` (iptal edilebilir, `gen`).
- Glob anlık doğrulanır: `✗ Geçersiz desen: '[' kapanmamış`. Geçersizken `[ Ara ]` devre dışı.
- `[ JSON kaydet… ]` W-DOSYA'yı `records-<tip>-<YYYYMMDD-HHMM>.json` önerisiyle açar; biçim CLI `--json`
  ile birebir (`query::records_json`). Sonuç yoksa devre dışı.
- `[ Bunlarla iş başlat ]`: S1'i **Boş** şablonla açar ve ilk koşulu `tip / isim / içerir <içerik>` ile doldurur
  (içerik boşsa mod `any`).
- **Boş/hata:** `Hiç kayıt bulunamadı. İpucu: isim alanına alan adının tamamını değil yalnız başını yazın
  (_dmarc, @, www).` + `[ Filtreleri temizle ]`. Okunamayan alan adları liste sonunda `✗ <alan adı>
  okunamadı: <ilk satır>` satırlarıyla; başlıkta `· 2 hata`.

---

### 3.B İşler ve sihirbaz

#### I1 — Kayıtlı işlerim

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart
 Ana menü › Kayıtlı işlerim · Bu ekranda hiçbir şey değişmez
 ℹ İş tanımı "hangi alan adlarında, hangi koşulda, ne değişecek" tarifidir.
 → Şimdi: bir iş seçip [ Önizle ]'ye basın; önizleme hiçbir şeyi değiştirmez.
────────────────────────────────────────────────────────────────────────────────
   İş adı             Hesap        Dosya
 ▶ dmarc-standart     ornek        jobs/dmarc-standart.toml
   spf-guncelle   ●   ornek        (kaydedilmedi)
   mx-tasima          musteri-x    ~/.config/cfdns/jobs/mx-tasima.toml
── Bu iş ne yapar? ─────────────────────────────────────────────────────────────
  E-posta sunucusu (MX) tam olarak mail.example.net olan, etkin tüm alan
  adlarında _dmarc TXT kaydını "v=DMARC1; p=none; sp=none; adkim=r; aspf=r"
  yapar. DMARC kaydı yoksa ekler. Birden fazla DMARC kaydı varsa dokunmaz,
  çakışma olarak gösterir.
  Açıklama: MX=mail.example.net olan domainlerde _dmarc TXT -> p=none relaxed
  ● = kaydedilmemiş değişiklik var
 [ Başka dosya aç… ]  [ Örnek dosya yaz… ]  [ Kopyasını düzenle ]





 [> Önizle (P) <]  [ Düzenle (E) ]  [ Yeni (N) ]  [ Yenile (Y) ]  [ Geri ]
 ↑↓ hareket · Enter önizle · Tab sonraki · Esc geri · F1 yardım
```

- **Liste:** `job_dirs` (`./jobs`, `<config_dir>/cfdns/jobs`, `<config yolu dizini>/jobs`) + `scan_job_files`;
  bellekteki kaydedilmemiş iş (`app.job` dosyasız ya da kirli) en üstte `●` ile. Seçim değişince dosya
  `Job::load` ile okunur (senkron; küçük dosya), özet `job_sentence_tr(&Job)` (§4.5) ile yazılır.
- **Okunamayan dosya:** satırda `✗ okunamadı`; panel: `✗ Bu dosya okunamadı:` + hata ilk 4 satırı +
  `Dosyayı bir metin düzenleyicide düzeltip [ Yenile ]'ye basın.` `[ Önizle ]` ve `[ Düzenle ]` devre dışı
  (`Dosya okunamadı`). Dosya asla silinmez. Geçerli TOML ama `validate()` hatalıysa panel `✗ İş tanımında 2
  sorun var:` + Türkçeleştirilmiş sorunlar (§4.6); `[ Düzenle ]` etkin (S5'te düzeltilir), `[ Önizle ]` devre dışı.
- **Hesap uyuşmazlığı:** işin `account` alanı seçili hesaptan farklıysa şerit (satır 5): `⚠ Bu iş 'musteri-x'
  hesabı için yazılmış; seçili hesap 'ornek'`. `[ Önizle ]` basılınca W-UYUSMAZ açılır.
- **Düğmeler:** `[ Önizle ]` → işi `app.job`'a yükler (kirli iş varsa önce W-KAYIT, başlık "başka işi aç"),
  `effective_job` ile `start_plan` + P0. `[ Düzenle ]` → sihirbaz S5 (düzenleme kipi). `[ Yeni ]` → S1.
  `[ Yenile ]` → listeyi yeniden tarar. Satır içi: `[ Başka dosya aç… ]` → W-DOSYA (aç kipi: `Dosya yolu`,
  var olmayan dosya `✗ Dosya bulunamadı`), `[ Örnek dosya yaz… ]` → W-DOSYA (`jobs/ornek.toml` önerisi; örnek
  dosya kipinde var olan dosya için W-SOR `Dosya var; üzerine yazılsın mı?` = CLI `job new --out --force`), `[ Kopyasını düzenle ]`
  → S5'te `<ad>-kopya`, dosyasız (ilk Kaydet'te W-DOSYA).
- **Boş durum:** `Henüz kayıtlı bir işiniz yok. [ Yeni (N) ] ile bir şablondan başlayın. cfdns, ./jobs
  klasöründeki .toml dosyalarını burada gösterir.`
- `--job DOSYA` başlangıcı: I1 açılır, o dosya listede seçili ve yüklü (`--profile` verilmemişse işin
  `account`'u seçilir — mevcut `startup_job_selects_job_account…` davranışı).

#### S — İş sihirbazı (tek ekran nesnesi, 5 soru + 2 alt form)

Ortak: adım satırı `Adım 1/4: İşi hazırla › Soru k/5: <ad> · Hiçbir şey değişmez`. Düğmeler `[ ‹ Geri ]
[> İleri › <] [ Vazgeç ]` (S1'de `‹ Geri` yok). Esc = `‹ Geri` (veri silinmez); S1'de Esc = Vazgeç.
`[ Vazgeç ]` taslak kirliyse W-KAYIT (başlık `Kaydedilmemiş iş`, düğmeler `[ Kaydet ve çık ] [ Kaydetmeden
çık ] [> Düzenlemeye dön <]`), değilse sihirbazdan çıkar. **Düzenleme kipinde** (I1/P1'den) sihirbaz S5'te
açılır; S2–S4'te `[ İleri › ]` yerine `[> Özete dön <]` görünür. Kirlilik: `JobDraft::fingerprint` (mevcut
`JobForm::fingerprint` mantığı) ilk yüklemeden farklıysa üst çubukta `*`.

##### S1 — Soru 1/5: Ne yapılsın?

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: (yeni) *
 Adım 1/4: İşi hazırla › Soru 1/5: Ne yapılsın? · Hiçbir şey değişmez
 ℹ Size en yakın hazır şablonu seçin; değerleri sonraki sorularda görürsünüz.
 → Şimdi: bir seçenek seçip [ İleri ]'ye basın.
────────────────────────────────────────────────────────────────────────────────
 ▶ (•) DMARC kaydını standartlaştır
       _dmarc TXT kaydını tek tip yapar. Örn. MX'i mail.example.net olanlar.
   ( ) SPF kaydını güncelle
       Alan adının kendi (@) "v=spf1 …" TXT kaydını yeni değere getirir.
   ( ) MX sunucusunu değiştir
       Eski e-posta sunucusunu gösteren MX kayıtlarını yenisine çevirir.
   ( ) A kaydı IP adresini değiştir
       Eski IP'yi gösteren A kayıtlarını yeni IP'ye çevirir (sunucu taşıma).
   ( ) Belirli bir kaydı sil
       Seçtiğiniz kayıtları siler. Önce önizlersiniz; geri alınabilir.
   ( ) Boş (her şeyi ben seçeceğim)
       Koşulları ve değişiklikleri kendiniz eklersiniz.

 Şablon yalnızca başlangıç değerlerini doldurur; her şeyi değiştirebilirsiniz.



 [> İleri › <]  [ Vazgeç ]
 ↑↓ hareket · Enter ileri · Space işaretle · Esc vazgeç · F1 yardım
```

- Tık/Space seçer, Enter/İleri ilerler. Taslak elle değiştirilmişken başka şablon seçilip İleri'ye basılırsa
  W-SOR: `Şablon değişsin mi?` / `Şu ana kadar girdiğiniz değerler yeni şablonun değerleriyle
  değiştirilecek.` `[> Vazgeç <] [ Şablonu uygula ]`.

##### S2 — Soru 2/5: Alan adları

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
 Adım 1/4: İşi hazırla › Soru 2/5: Alan adları · Hiçbir şey değişmez
 ℹ Hangi alan adlarına bakılsın? Genelde "hepsi" doğrudur; koşul sonra eler.
 → Şimdi: gerekirse desen yazın, sonra [ İleri ]'ye basın.
────────────────────────────────────────────────────────────────────────────────
  Cloudflare hesabı: ornek                                     [ Değiştir ]

  Dahil edilecekler  [ *________________________________ ]  ✓ 66 / 66
    * = hepsi · *.com.tr = .com.tr ile bitenler · virgülle birden çok
  Hariç tutulacaklar [ test-*___________________________ ]  ✓ 1 çıkarıldı
    İsteğe bağlı. Örn: test-*.com, eski.com
  [x] Sadece etkin (active) alan adları                       ✓ 1 atlanır
      Cloudflare'de kurulumu bitmemiş (bekleyen) alan adlarına dokunmaz.

  Sonuç: 64 alan adı koşul kontrolüne girecek.   [ Listeyi göster ]






 • Sayılar alan adı listesinden hesaplanır (Cloudflare yalnızca okunur).
 [ ‹ Geri ]  [> İleri › <]  [ Vazgeç ]
 Yazı alanındasınız · Tab sonraki alan · Esc geri · Ctrl+U alanı temizle
```

- Eşleme: dahil → `zones.include` (`split_csv`; boş = `["*"]`), hariç → `zones.exclude`, kutu → `active_only`.
- **Sayaçlar:** `app.zone_cache` (seçili hesap + etkin account_id) varsa `ZoneSelector::matches` ile anlık;
  yoksa S2 açılışında `QueryKind::Zones` arka planda başlar (`… alan adları okunuyor`). Hata: `⚠ Alan adı
  listesi alınamadı; sayılar önizlemede görünecek.` (engellemez).
- Glob geçersiz: alanın sağında `✗ Geçersiz desen: <ayrıntı>`; İleri devre dışı (`Önce 1 alanı düzeltin`).
  Sonuç 0: İleri etkin, altında `⚠ Bu ayarlarla hiçbir alan adı seçilmiyor.`
- `[ Değiştir ]` → W-SECICI (hesap değişirse `draft.account` güncellenir; sayaçlar yeniden hesaplanır).
- `[ Listeyi göster ]` → W-ALANLISTE: kaydırılabilir pencere `Bu ayarlara uyan 64 alan adı` + liste + `[> Kapat <]`.

##### S3 — Soru 3/5: Koşul (liste)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
 Adım 1/4: İşi hazırla › Soru 3/5: Koşul · Hiçbir şey değişmez
 ℹ Yalnızca koşulu sağlayan alan adları değişir. Çok koşulda HEPSİ gerekir.
 → Şimdi: koşulu kontrol edin (Enter = düzenle), sonra [ İleri ]'ye basın.
────────────────────────────────────────────────────────────────────────────────
  ( ) Koşul yok: önceki adımdaki tüm alan adlarına uygulansın
  (•) Yalnızca şu koşulları sağlayan alan adlarına uygulansın:

 ▶ 1. Alan adının kendi (@) MX kayıtlarından en az biri tam olarak
      "mail.example.net" olmalı.
      (MX = e-posta sunucusu kaydı)

  [ + Koşul ekle (N) ]  [ Düzenle (E) ]  [ Sil ]

  Tahmin: 5 alan adı bu koşulu sağlıyor (Alan adlarım ekranındaki MX
  listesine göre). Kesin sonuç önizlemede.
  İpucu: hangi MX'lerin olduğunu Ana menü › 3 Alan adlarım'da görebilirsiniz.





 [ ‹ Geri ]  [> İleri › <]  [ Vazgeç ]
 ↑↓ hareket · Enter düzenle · Tab sonraki · Esc geri · F1 yardım
```

- Her koşul `describe_condition_tr` (§4.5) cümlesiyle; odaklı koşulda Enter/ikinci tık/`[ Düzenle ]` → S3e.
  `[ Sil ]` → W-SOR `Koşul silinsin mi?` `[> Vazgeç <] [ Sil ]`.
- **Tahmin satırı:** yalnız `app.mx_cache` (D1'in MX okuması) seçili hesap için varsa VE tüm koşullar `type=MX,
  name=@` ise `Condition::evaluate` ile hesaplanır; aksi halde `Kaç alan adının koşulu sağladığını önizlemede
  göreceksiniz.`
- **Koşul yok seçiliyken** İleri → W-KOSULSUZ: `Koşul yok` / `Önceki adımda seçilen 64 alan adının HEPSİ
  değişebilir. Emin misiniz?` `[> Koşul ekle <] [ Koşulsuz devam ]`. A kaydı IP ve Sil şablonlarında (seçim
  değeri `exact` olduğu için) bu pencere gösterilmez.
- Koşul listesi boşken "Yalnızca…" seçilirse İleri devre dışı: `En az bir koşul ekleyin ya da "Koşul yok"u seçin`.

##### S3e — Koşul formu (S3 içinde alt durum)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
 Adım 1/4: İşi hazırla › Soru 3/5 › Koşul 1 · Hiçbir şey değişmez
 ℹ Bir alan adı YALNIZCA bu koşulu sağlarsa işleme alınır.
 → Şimdi: doldurun, alttaki "Anlamı" cümlesini kontrol edip [ Tamam ].
────────────────────────────────────────────────────────────────────────────────
  Kayıt tipi  [ MX    ▾]  E-posta sunucusu kaydı (A, AAAA, CNAME, TXT…)
  Kayıt adı   [ @________ ]  @ = alan adının kendisi; www → www.<alan adı>

  Değer nasıl karşılaştırılsın?
   ( ) Fark etmez   (•) Tam olarak   ( ) … ile başlar   ( ) … içerir
   ( ) Düzenli ifade (regex — ileri düzey)
  Değer       [ mail.example.net_____________________________ ]
  [ ] Büyük/küçük harf ayrımı yap

  Kaç kayıt uymalı?
   (•) En az biri   ( ) Hepsi (en az bir kayıt olmalı)   ( ) Hiçbiri

  Anlamı: Alan adının kendi (@) MX kayıtlarından en az biri tam olarak
          "mail.example.net" olmalı.



 [> Tamam <]  [ Vazgeç ]
 Yazı alanındasınız · Tab sonraki alan · Esc geri · Ctrl+U alanı temizle
```

- Alanlar: `type` (açılır, `KNOWN_RECORD_TYPES` + `Diğer…` serbest metin, `is_known_record_type` değilse
  `⚠ Bilinmeyen tip`), `name`, `content.mode` (any/exact/prefix/contains/regex), `content.value`,
  `content.case_sensitive`, `quantifier` (any/all/none).
- "Fark etmez" seçilince Değer ve harf kutusu soluk + `(bu seçimde kullanılmaz)`; Anlamı: `Alan adında en az
  bir MX kaydı (@) olmalı.` / Hiçbiri ile `… hiç olmamalı.`
- Regex 150 ms gecikmeyle derlenir: `✗ Düzenli ifade hatalı: <regex hata ilk satırı>`. Boş değer (any dışı):
  `✗ Değer boş olamaz.` Hatalıyken `[ Tamam ]` devre dışı. Esc = Vazgeç (form değişmişse W-SOR `Koşuldaki
  değişiklikler kaybolsun mu?` `[> Forma dön <] [ Vazgeç ]`).

##### S4 — Soru 4/5: Ne değişsin? (liste)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
 Adım 1/4: İşi hazırla › Soru 4/5: Ne değişsin? · Hiçbir şey değişmez
 ℹ Koşulu sağlayan HER alan adında yapılacak değişiklikler (yukarıdan aşağıya).
 → Şimdi: değişikliği kontrol edin (Enter = düzenle), sonra [ İleri ]'ye basın.
────────────────────────────────────────────────────────────────────────────────
 ▶ 1. _dmarc TXT kaydını şu değere getir (yoksa ekle):
      v=DMARC1; p=none; sp=none; adkim=r; aspf=r
      • Yalnızca "v=DMARC1" ile başlayan kayda dokunulur; aynı addaki başka
        TXT kayıtlarına (örn. doğrulama kodları) dokunulmaz.
      • Birden fazla DMARC kaydı varsa: çakışma sayılır, dokunulmaz.

  [ + Değişiklik ekle (N) ]  [ Düzenle (E) ]  [ Sil ]  [ ↑ Yukarı ]  [ ↓ Aşağı ]

  Değişiklikler sırayla uygulanır.








 [ ‹ Geri ]  [> İleri › <]  [ Vazgeç ]
 ↑↓ hareket · Enter düzenle · Tab sonraki · Esc geri · F1 yardım
```

- Liste boşken İleri devre dışı: `En az bir değişiklik ekleyin`. Silme türündeki maddeler kırmızı `- SİL:` önekiyle.

##### S4e — Değişiklik formu (Gelişmiş açık hali; form dikey kayar)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
 Adım 1/4: İşi hazırla › Soru 4/5 › Değişiklik 1 · Hiçbir şey değişmez
 ℹ "Kaydı bu değere getir": kayıt varsa değerini yeniler, yoksa ekler.
 → Şimdi: kontrol edip [ Tamam ]'a basın. Gelişmiş'e emin değilseniz dokunmayın.
────────────────────────────────────────────────────────────────────────────────
 Ne yapılsın? (•) Kaydı bu değere getir (yoksa ekle)  ( ) Değeri değiştir
              ( ) Kayıtları sil
 Kayıt tipi [ TXT ▾]   Kayıt adı [ _dmarc____ ]  → _dmarc.<alan adı>
 Yeni değer [ v=DMARC1; p=none; sp=none; adkim=r; aspf=r______________ ]  ✓
   {zone} yazarsanız alan adıyla değişir. Örn: rua=mailto:dmarc@{zone}
   Hazır DMARC: [ p=none ]  [ p=quarantine ]  [ p=reject ]
 Hangi mevcut kayıtlar? [ … ile başlar ▾] [ v=DMARC1____ ]
   Aynı addaki başka TXT kayıtlarına (doğrulama kodları vb.) dokunmaz.
 ▾ Gelişmiş seçenekler (7) — 0 değişti
   Kayıt yoksa      (•) Ekle   ( ) Dokunma (atla)
   Birden fazlaysa  (•) Çakışma say, dokunma (önerilen)
                    ( ) İlkini güncelle, diğerlerini SİL
                    ( ) Hepsini güncelle
   TTL [ otomatik ]  Proxy [ değiştirme ▾]  Öncelik [ ____ ] (yalnız MX/SRV)
   Not (Cloudflare yorumu) [ ________________ ]  [ ] Seçimde harf ayrımı yap

 • Form uzunsa tekerlek ya da PgUp/PgDn ile kayar.
 [> Tamam <]  [ Vazgeç ]
 Yazı alanındasınız · Tab sonraki alan · Esc geri · Ctrl+U alanı temizle
```

**Türe göre alanlar** (`Action`'ın tüm alanları; uygulanamayan alan gizlenmez, soluk + `(bu işlemde
kullanılmaz)`; mevcut `JobForm::applicable` mantığı):

| Ekrandaki ad | Job alanı | Kaydı bu değere getir (upsert) | Değeri değiştir (replace) | Kayıtları sil (delete) |
|---|---|---|---|---|
| Kayıt tipi | `type` | ✓ | ✓ | ✓ |
| Kayıt adı | `name` | ✓ zorunlu | `[x] Tüm adlarda` (None) ya da ad | aynı |
| Yeni değer | `content` (`{zone}` destekli) | ✓ zorunlu | ✓ zorunlu | — |
| Hangi mevcut kayıtlar? (mod + değer) | `select.mode/value` | ✓ (TXT/SPF'te "Fark etmez" yasak) | ✓ zorunlu, "Fark etmez" yasak | ✓ zorunlu, "Fark etmez" yasak |
| Seçimde harf ayrımı | `select.case_sensitive` | Gelişmiş | Gelişmiş | Gelişmiş |
| Kayıt yoksa | `on_missing` create/skip | Gelişmiş | — | — |
| Birden fazlaysa | `on_duplicates` conflict/collapse/update_all | Gelişmiş | — | — |
| TTL | `ttl` (boş = otomatik/korunur; 1 ya da 30–86400) | Gelişmiş | Gelişmiş | — |
| Proxy | `proxied` değiştirme/açık/kapalı (yalnız A/AAAA/CNAME) | Gelişmiş | — | — |
| Öncelik | `priority` | Gelişmiş | — | — |
| Not | `comment` | Gelişmiş | — | — |

- **Anlık kurallar** (`job.validate()` ile aynı, Türkçe; alanın sağında `✗`, mesaj satırında da):
  - TXT/SPF upsert'te "Fark etmez": `✗ Aynı adlı doğrulama TXT'lerini de ezer; örn. "… ile başlar: v=spf1".`
  - Replace/Delete'te "Fark etmez": `✗ Tüm kayıtları değiştirmemek için hangi kayıtların seçileceğini belirtin.`
  - collapse + "Fark etmez": `✗ Bu kombinasyon aynı adlı tüm kayıtları siler; seçimi daraltın.`
  - TTL: `✗ TTL 1 (otomatik) ya da 30–86400 arası olmalı.` · Boş değer: `✗ Yeni değer boş olamaz.`
  - Proxy A/AAAA/CNAME dışı: açılır liste devre dışı, `(yalnız A, AAAA, CNAME kayıtlarında)`.
- "İlkini güncelle, diğerlerini SİL" seçilince altında kırmızı `⚠ Bu seçenek fazladan kayıtları SİLER.`
  Sil türünde form başlığı `⚠ Bu değişiklik kayıt SİLER` ve "Ne yapılsın?" satırı kırmızı.
- `{zone}` canlı örnek: `→ alpha.com.tr için: rua=mailto:dmarc@alpha.com.tr` (önbellekteki ilk alan adı;
  yoksa `ornek.com`).
- **Hazır DMARC düğmeleri** yalnızca tip TXT ve ad `_dmarc` iken görünür; değerdeki `p=` etiketini değiştirir
  (`sp=` de aynı değere çekilir), diğer etiketlere dokunmaz.
- **Gelişmiş başlığı** her zaman görünür: `▸ Gelişmiş seçenekler (7) — 2 değişti`; varsayılan dışı değer varsa
  açık gelir.

##### S5 — Soru 5/5: Özet ve kaydet (düzenleme merkezi)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
 Adım 1/4: İşi hazırla › Soru 5/5: Özet · Kaydetmek DNS kayıtlarını değiştirmez
 ℹ İşin özeti aşağıda. Yanlış bir şey varsa bölümün [ Düzenle ]'sine basın.
 → Şimdi: özeti okuyun, [ Önizle ] ile neyin değişeceğini görün.
────────────────────────────────────────────────────────────────────────────────
  İşin adı  [ dmarc-standart_______ ]  (geçmişte bu adla görünür)
  Açıklama  [ MX=mail.example.net olanlarda DMARC p=none______________ ]
── Bu iş ne yapacak? ───────────────────────────────────────────────────────────
  Hesap      : ornek                                            [ Değiştir ]
  Alan adları: tümü (*), yalnızca etkin olanlar                 [ Düzenle ]
  Koşul      : @ MX kayıtlarından en az biri tam olarak          [ Düzenle ]
               "mail.example.net"
  Değişiklik : _dmarc TXT → "v=DMARC1; p=none; sp=none;          [ Düzenle ]
               adkim=r; aspf=r" (yoksa ekle; birden fazlaysa dokunma)
  ▸ Gelişmiş : Account ID boş (hesabınki kullanılır: acc-ornek) [ Düzenle ]
  Dosya      : (henüz kaydedilmedi)
  ✓ İş tanımı geçerli.





 [> Önizle (P) <] [ Kaydet (S) ] [ Farklı kaydet… ] [ ‹ Geri ] [ Vazgeç ]
 ↑↓ hareket · Enter önizle · Tab sonraki · Esc geri · F1 yardım
```

- S5 açılışında `draft.to_job()` + `Job::validate()`. Hata varsa `✓ İş tanımı geçerli.` yerine `✗ İş
  tanımında 2 sorun var:` ve sorunlar (Türkçeleştirilmiş, §4.6) ilgili bölümün altında; bölümün `[ Düzenle ]`'si
  ilgili soruya ve alana götürür. Hatalıyken `[ Önizle ]` devre dışı (`Önce sorunları düzeltin`).
- **Gelişmiş › Account ID** satır içi alana dönüşür: `Account ID [ ______ ] [ Listeden seç… ]` (H2'yi seçici
  kipinde açar; seçilen değer forma döner). İşte account_id profilinkinden farklıysa: `⚠ İşteki hesap
  kısıtı (acc-X) hesabınızınkinden (acc-ornek) farklı; işteki geçerli olur.` (`effective_job` önceliği).
- **Hesap uyuşmazlığı:** düzenleme kipinde dosyadaki `account` korunur (mevcut davranış); seçili hesaptan
  farklıysa Hesap satırı `⚠ musteri-x (dosyada) — seçili: ornek` olur ve şerit gösterilir.
- `[ Kaydet ]`: yol biliniyorsa doğrudan yazar (`✓ Kaydedildi: jobs/dmarc-standart.toml`), değilse W-DOSYA
  (`jobs/<slug(ad)>.toml` önerisi). `[ Farklı kaydet… ]` her zaman W-DOSYA. Var olan başka bir dosyanın üzerine
  yazılmaz (W-DOSYA kuralı); işin kendi dosyası sormadan güncellenir. Klasör yoksa oluşturulur. Kaydetme `validate()` hatalıyken de
  mümkündür (taslak saklama) ama mesaj `⚠ Kaydedildi; iş tanımında 2 sorun var, önizlenemez.`
- `[ Önizle ]`: taslak `app.job`'a yazılır (kaydedilmemişse `dirty=true`), hesap uyuşmazlığı varsa önce
  W-UYUSMAZ, token etkin değilse W-SOR `Token etkin değil` / `Önizleme büyük olasılıkla başarısız olur.`
  `[> Hesaplara git <] [ Yine de dene ]`; sonra `start_plan` + P0.

##### W-UYUSMAZ — Hesap uyuşmazlığı (B)

```popup
 ┌ Hesap uyuşmazlığı ─────────────────────────────────────────────┐
 │ Bu iş "musteri-x" hesabı için yazılmış; şu an seçili hesap     │
 │ "ornek". Önizleme ve uygulama SEÇİLİ hesapla yapılır.          │
 │                                                                │
 │ [> musteri-x hesabına geç <]   [ ornek ile devam et ]          │
 └────────────────────────────────────────────────────────────────┘
```

- Varsayılan: işin hesabına geç (W-SECICI olmadan doğrudan seçer + doğrular). "Devam et" seçilirse P1 ve O1'de
  kalıcı şerit kalır (`effective_job` davranışı değişmez). İşin hesabı config'de yoksa ilk düğme devre dışı:
  `‹musteri-x hesabına geç› Bu adda hesap tanımlı değil`.

---

### 3.C Önizleme ve uygulama

#### P0 — Önizleme hazırlanıyor (tarama)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
 Adım 2/4: Önizleme hazırlanıyor · Hiçbir şey değişmez, yalnızca okunur
 ℹ Alan adlarınız ve kayıtları Cloudflare'den OKUNUYOR. Birkaç saniye sürebilir.
 → Şimdi: bekleyin. [ Durdur ] güvenlidir: hiçbir şey değişmez, geri dönersiniz.
────────────────────────────────────────────────────────────────────────────────

  ██████████████████████░░░░░░░░░░░░░░░░░░░░░░░░   38 / 66 alan adı okundu

  Şimdiye kadar koşulu sağlayan: 3

── Son okunanlar ───────────────────────────────────────────────────────────────
  ✓ alpha.com.tr      koşul sağlandı
  · akdeniz.org       koşul sağlanmadı
  ✓ beta.com          koşul sağlandı
  · bilgi.net         koşul sağlanmadı
  ✓ delta.net         koşul sağlandı






 [> Durdur <]
 Esc ya da Durdur: taramayı bırakır (hiçbir şey değişmez) · F1 yardım
```

- Veri: `Progress::ZonesListed/ZoneScanned/Message` (mevcut `ScanState`, son 500). `ZonesListed` gelmeden önce
  çubuk yerine `… alan adları listeleniyor`. `Message` olayı mesaj satırına `• <metin>`.
- Durdur/Esc: `cancel_task` + `gen` artırımı (mevcut); mesaj `• Önizleme durduruldu. Hiçbir şey değişmedi.`;
  geldiği ekrana döner (`Nav::Pop`).
- Hata (`PlanBuilt Err`): W-HATA `✗ Önizleme hazırlanamadı` + `<ilk satır>` + `Hiçbir şey değişmedi.`
  `[> Tekrar dene <] [ Kapat ]` (Kapat = Pop).
- Geri alma taraması da bu ekranı kullanır: adım satırı `↺ GERİ ALMA · Adım 2/4: Önizleme hazırlanıyor ·
  Hiçbir şey değişmez`, açıklama `ℹ Geri alınacak kayıtların ŞU ANKİ hali Cloudflare'den okunuyor.`

#### P1 — Önizleme ("Değişecekler" sekmesi, varsayılan)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
 Adım 2/4: Önizleme · Bu ekranda hiçbir şey değişmez
 ℹ 3 alan adında değişiklik yapılacak: 1 kayıt eklenecek, 2 kayıt güncellenecek.
   1 alan adında çakışma var, ona dokunulmayacak. 1'i zaten iyi.
 ⚠ TEST SUNUCUSU: istekler http://127.0.0.1:18923 adresine gidiyor
 [Değişecekler 3]  Çakışma/Hata 1   Tümü 5   Alan adları 66            [ Ara… ]
 Seçili 3/3   [ Görünenleri seç (+) ]  [ Hiçbirini seçme (-) ]      ⚠ 1 uyarı
   Seç  İşlem            Alan adı          Kayıt          Not
   [x]  + Eklenecek      alpha.com.tr      TXT _dmarc
   [x]  ~ Güncellenecek  beta.com          TXT _dmarc     p: reject → none
 ▶ [x]  ~ Güncellenecek  zeta.com          TXT _dmarc     ⚠ etiket kaybı

── zeta.com · TXT _dmarc.zeta.com · ~ güncellenecek ────────────────────────────
 ÖNCE : v=DMARC1; p=quarantine; rua=mailto:d@zeta.com
 SONRA: v=DMARC1; p=none; sp=none; adkim=r; aspf=r
 ⚠ Dikkat: eski kayıttaki rua=mailto:d@zeta.com yeni kayıtta yok
   (DMARC raporları artık bu adrese gitmeyecek).
 Değişen: p=quarantine → p=none · Eklenen: sp=none, adkim=r, aspf=r
 TTL: 3600 (korunur) · Proxy: — · Öncelik: — · Not: —


 • Space ya da kutuya tık: seç/kaldır · Enter ya da ikinci tık: tam ayrıntı
 [> Uygula… (A) <] [ Ayrıntı (D) ] [ JSON… (J) ] [ İşi düzenle (E) ] [ Geri ]
 ↑↓ hareket · Space işaretle · Enter ayrıntı · Tab sonraki · / ara · Esc geri
```

**Yerleşim (içerik 16 satır, 80x24):** satır 6 sekmeler + `[ Ara… ]`; 7 seçim çubuğu; 8 sütun başlığı; 9–12
liste (4 satır, kaydırılır); 13 başlıklı ayraç; 14–21 ÖNCE/SONRA paneli (8 satır; taşarsa son satır
`… devamı: Enter`). Pencere ≥30 satırsa ek satırların yarısı listeye, yarısı panele gider.

- **Sütunlar:** Seç 5 · İşlem 17 · Alan adı 18 (`…` ile kısaltılır) · Kayıt 15 · Not kalan. `[x]` yalnız
  Create/Update/Delete'te; diğerlerinde `  —`.
- **İşlem etiketleri (simge + metin):** `+ Eklenecek`, `~ Güncellenecek`, `- SİLİNECEK`, `= Zaten doğru`,
  `· Atlandı`, `! Çakışma`, `✗ Hata`. Silme satırları kalın kırmızı.
- **Not sütunu:** etiket kaybı varsa `⚠ etiket kaybı`; DMARC'ta yalnız politika değişiyorsa `p: reject → none`;
  geri alma kipinde belirsiz kalemde `? belirsiz`; yoksa boş.
- **Sekmeler** (`PlanFilter`): `Değişecekler n` (Create/Update/Delete), `Çakışma/Hata n` (Conflict+Error),
  `Tümü n` (CLI `plan --all`), `Alan adları n` (ZoneReport). ←→ (liste odaklı değilken) / tık / Tab sırası.
  Hiç değişiklik yoksa P1 **"Tümü"** sekmesinde açılır (mevcut `empty_change_plan_opens_all`).
- **Ara:** `/` ya da `[ Ara… ]` satır 6'nın sağında satır içi alan açar `Ara: [ zeta____ ]`; alan adına göre
  süzer; seçimleri değiştirmez; mesaj `• Arama: 'zeta' — 1/3 gösteriliyor (seçili 3, gizlenenler dahil)`.
  Esc önce aramayı temizler.
- **Seçim:** `[ Görünenleri seç (n) ]` / `[ Hiçbirini seçme ]` yalnızca **görünen** değişiklik satırlarını
  etkiler (mevcut `select_all_changes`/`select_none`; görünür indekslere sınırlanır). Değişiklik olmayan satırda
  Space: `⚠ Bu satır uygulanamaz: yalnızca eklenecek, güncellenecek ve silinecek satırlar seçilebilir.`
- **`⚠ 1 uyarı`**: tık / Tab+Enter → ilk etiket kayıplı satıra gider.
- **Özet cümlesi:** `plan_summary_tr(&Plan)` (§4.7); seçim tümden farklıysa 1. satır sonuna ` (seçili: 2)`.
  2 satıra sığmayan kısım `…` ile kesilir; tamamı "Alan adları" sekmesi başlığında ve Y1'de.
- **`[ Uygula… ]`:** seçili değişiklik yoksa devre dışı, neden `Uygulamak için en az bir satır seçin`.
  Geri alma kipinde etiket `[ Geri almayı uygula… (A) ]`.
- **`[ JSON… ]`** → W-DOSYA, öneri `plan-<iş>-<YYYYMMDD-HHMM>.json`, açıklama `Önizlemenin tamamı (tüm alan
  adları ve satırlar) teknik biçimde (JSON) kaydedilir. Hiçbir şey değişmez.` (mevcut `export_plan`; CLI
  `plan --json/--out`).
- **`[ İşi düzenle ]`** → sihirbaz S5 (düzenleme kipi); P1 yığından çıkarılır (önizleme atılır, sorulmaz).
  Geri alma kipinde bu düğme yoktur.
- **`[ Geri ]`/Esc** → önceki ekran; önizleme atılır, **sorulmaz** (zararsız, yeniden üretilebilir).
- **Fare:** satıra tık odaklar ve paneli günceller; kutuya tık işareti değiştirir; odaklı satıra ikinci tık
  P2; sekmeye tık filtreler; tekerlek imlecin altındaki listeyi ya da paneli 3 satır kaydırır.

##### P1 — "Çakışma/Hata" sekmesi

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
 Adım 2/4: Önizleme · Bu ekranda hiçbir şey değişmez
 ℹ 3 alan adında değişiklik yapılacak: 1 kayıt eklenecek, 2 kayıt güncellenecek.
   1 alan adında çakışma var, ona dokunulmayacak. 1'i zaten iyi.
────────────────────────────────────────────────────────────────────────────────
  Değişecekler 3  [Çakışma/Hata 1]  Tümü 5   Alan adları 66            [ Ara… ]
 Bu sekmedekiler UYGULANMAZ; yalnızca bilginiz için.
   Seç  İşlem            Alan adı          Kayıt          Not
 ▶  —   ! Çakışma        gamma.com.tr      TXT _dmarc     2 DMARC kaydı var



── gamma.com.tr · Neden dokunulmuyor? ──────────────────────────────────────────
 Bu alan adında "v=DMARC1" ile başlayan 2 ayrı _dmarc kaydı var. Hangisinin
 güncelleneceği belirsiz olduğu için DOKUNULMAYACAK.
   Kayıt 1: v=DMARC1; p=reject
   Kayıt 2: v=DMARC1; p=none; rua=mailto:x@gamma.com.tr
 Ne yapabilirsiniz: Cloudflare panelinden fazlalığı silip önizlemeyi yenileyin
 ya da işte "Birden fazlaysa → İlkini güncelle, diğerlerini sil" seçin.



 [> İşi düzenle (E) <]  [ Önizlemeyi yenile (Y) ]  [ Ayrıntı (D) ]  [ Geri ]
 ↑↓ hareket · Enter ayrıntı · Tab sekme/düğme · / ara · Esc geri · F1 yardım
```

- Açıklama `conflict_explanation_tr(&PlanItem, &Job)` ile `ItemKind` + `action_index` + `on_duplicates`'tan
  üretilir; kayıt listesi motor notundaki `[a | b]` parçasından ayrıştırılır, ayrıştırılamazsa yalnız motor notu
  `Teknik not: <note>` olarak gösterilir. Hata satırı: `✗ Hata` + panel `Bu alan adı okunamadı: <hata ilk
  satırı>. Ona dokunulmayacak. [ Önizlemeyi yenile ] ile tekrar deneyin.`
- Drift (geri alma kipinde): `! Çakışma` + `İşlemden sonra elle değiştirilmiş; üzerine yazılmaz, elle bakılmalı.`
- `[ Önizlemeyi yenile ]` aynı işle P0'ı yeniden başlatır (geri alma kipinde rollback taramasını).

##### P1 — "Alan adları" sekmesi (neden seçildi / seçilmedi)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
 Adım 2/4: Önizleme · Bu ekranda hiçbir şey değişmez
 ℹ 66 alan adına bakıldı: 5'i koşulu sağladı, 61'i sağlamadı (dokunulmaz).
   Her alan adının neden seçildiğini ya da seçilmediğini burada görürsünüz.
────────────────────────────────────────────────────────────────────────────────
  Değişecekler 3   Çakışma/Hata 1   Tümü 5  [Alan adları 66]           [ Ara… ]
 [x] Yalnızca koşulu sağlayanlar (5)
      Alan adı           Koşul           Sonuç
   ✓  alpha.com.tr       sağlandı        + 1 eklenecek
   ✓  beta.com           sağlandı        ~ 1 güncellenecek
   ✓  delta.net          sağlandı        = zaten doğru
 ▶ ✓  gamma.com.tr       sağlandı        ! çakışma — dokunulmayacak
── gamma.com.tr · Koşul ayrıntısı ──────────────────────────────────────────────
 Durum: etkin (active)
 Koşul 1 (@ MX en az biri tam olarak mail.example.net): EVET
   bulunan MX: mail.example.net






 [> Geri <]  [ Uygula… (A) ]  [ İşi düzenle (E) ]
 ↑↓ hareket · Space işaretle · Tab sekme/düğme · / ara · Esc geri · F1 yardım
```

- Veri: `ZoneReport.matched/details/error`. Kutu kaldırılınca sağlamayanlar `·  sağlanmadı  —` ile listelenir;
  okunamayanlar `✗  okunamadı  ✗ hata`. Panel: `details` satırları; motor biçimi
  `"<tip> <ad> <quantifier> <mode> <değer>: EVET|HAYIR [<bulunanlar>]"` Türkçeleştirilerek
  (`Koşul n (<describe_condition_kısa>): EVET|HAYIR` + `bulunan <TİP>: <liste>`), ayrıştırılamazsa ham metin.

##### P1 — boş durumlar (içerik alanı bu metinlerle değişir)

- **Koşulu sağlayan yok:**
  ```popup
   ℹ 66 alan adı tarandı ama hiçbiri koşulu sağlamadı. Yapılacak değişiklik yok.
   → Şimdi: aşağıdaki olası nedenlere bakın.
  ─────────────────────────────────────────────────────────────────────────────
    Koşul: @ MX kayıtlarından en az biri tam olarak "maıl.example.net"

    Olası nedenler:
     • Değer yanlış yazılmış olabilir (Türkçe karakter? sonda nokta?).
       En yakın gerçek MX: mail.example.net    (5 alan adında)
     • Alan adları "bekleyen" durumda olabilir; şu an yalnız etkinler taranıyor.
     • Doğru Cloudflare hesabında olmayabilirsiniz (şu an: ornek).

    [ Koşulu "mail.example.net" olarak düzelt ]  [ Alan adları sekmesi ]
  ```
  "En yakın gerçek MX": yalnız ilk koşul `type=MX` iken; `details`'teki `[…]` listelerinden toplanan değerler
  arasında `fold_tr` (ı→i, ş→s, ğ→g, ü→u, ö→o, ç→c, küçük harf, sondaki nokta atılır) sonrası eşit olan, yoksa
  Levenshtein ≤2 olan en sık değer. Bulunamazsa satır gösterilmez. `[ Koşulu … olarak düzelt ]` taslakta
  koşul değerini değiştirir, sihirbazı açmadan P0'ı yeniden başlatır (iş kirli olur, `*`). Düğme çubuğu:
  `[> İşi düzenle (E) <]  [ Alan adlarım ]  [ Geri ]`.
- **Eşleşme var, değişiklik yok:** `ℹ Hiçbir alan adında değişiklik gerekmiyor: koşulu sağlayan 5 alan adının
  hepsi zaten istenen durumda.` / `→ Şimdi: yapılacak bir şey yok. [ Ana menü ] ile dönebilirsiniz.` (sekme
  "Tümü"; `[ Uygula… ]` görünür ama devre dışı).
- **Yalnız çakışma/hata:** `ℹ Değiştirilebilecek kayıt yok; 1 alan adında çakışma var, elle bakılmalı.` +
  sekme "Çakışma/Hata" seçili açılır.

#### P2 — Değişiklik ayrıntısı (tam ÖNCE / SONRA)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
 Adım 2/4: Önizleme › Ayrıntı · Bu ekranda hiçbir şey değişmez
 ℹ Seçili değişikliğin öncesi ve sonrası, tüm alanlarıyla.
 → Şimdi: kontrol edin; ◀ ▶ ile önceki/sonraki satıra geçin, Esc ile dönün.
────────────────────────────────────────────────────────────────────────────────
 zeta.com · TXT _dmarc.zeta.com · ~ GÜNCELLENECEK         [x] uygulanacak  3/3
 Neden: Koşul 1 sağlandı · Değişiklik 1 (seçim: "v=DMARC1" ile başlayan)
 Alan        ÖNCE (şu an Cloudflare'de)        SONRA (uygulanırsa)
 İçerik      v=DMARC1; p=quarantine;           v=DMARC1; p=none; sp=none;
             rua=mailto:d@zeta.com             adkim=r; aspf=r
 TTL         3600                              3600 (korunur)
 Proxy       —                                 —
 Öncelik     —                                 —
 Not         —                                 —
 Kayıt ID    9f3e…c21a                         (aynı kayıt güncellenir)
 ⚠ Eski kayıttaki rua=mailto:d@zeta.com yeni kayıtta YOK.
 Değişen: p=quarantine → p=none · Eklenen: sp=none, adkim=r, aspf=r
 Geri alma: uyguladıktan sonra Geçmiş › bu işlem › [ Geri al ] ile döner.




 [> Geri <] [ ◀ Önceki ] [ Sonraki ▶ ] [ İşareti değiştir ] [ Teknik (JSON) ]
 ←→ önceki/sonraki · Space işaretle · PgUp/PgDn kaydır · Esc geri · F1 yardım
```

- İki sütun (her biri 33 karakter) sarılır, kesilmez; içerik taşarsa alan kaydırılır.
- Create: ÖNCE sütunu `(yok, yeni eklenecek)`. Delete: SONRA `(kayıt silinecek)` + kırmızı
  `- Bu kayıt tamamen kaldırılacak. Geri alma ile yeniden oluşturulabilir.` NoChange: `Değişiklik yok: kayıt
  zaten bu değerde.` Conflict/Error: "Neden" satırı açıklamadır.
- `[ Teknik (JSON) ]` → mevcut `detail_text` çıktısını kaydırılabilir pencerede gösterir (`[> Kapat <]`).
- Geri alma kipinde başlıklar `ŞU AN` / `GERİ ALINCA` olur.

#### O1 — Uygulama onayı (P1 üzerinde modal)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
  DEĞİŞİKLİK MODU  Adım 3/4: Onay · Bu adım Cloudflare'de kayıtları DEĞİŞTİRİR
 ℹ 3 alan adında değişiklik yapılacak: 1 kayıt eklenecek, 2 kayıt güncellenecek.
 ┌ Değişiklikleri uygula ───────────────────────────────────────────────────┐
 │ ⚠ BU ADIM Cloudflare'deki DNS kayıtlarını GERÇEKTEN DEĞİŞTİRİR.          │
 │                                                                          │
 │ Hesap       : ornek (Account ID: acc-ornek)                              │
 │ İş          : dmarc-standart                                             │
 │ Değişiklik  : 3 alan adında   + 1 eklenecek   ~ 2 güncellenecek          │
 │ Dokunulmayacak: 1 çakışma, 1 zaten doğru                                 │
 │ ⚠ 1 güncellemede eski etiketler kaybolacak (zeta.com: rua=)              │
 │ ⚠ TEST SUNUCUSU: http://127.0.0.1:18923/client/v4                        │
 │                                                                          │
 │ Bir şey ters giderse: Geçmiş › bu işlem › [ Geri al ]. Her değişiklik    │
 │ kaydedilir. Uygulamadan hemen önce her kayıt yeniden okunur; bu arada    │
 │ değişmiş olan kayda dokunulmaz.                                          │
 │                                                                          │
 │ Onaylamak için  evet  yazın:  [ evet▏    ]  ✓                            │
 │                                                                          │
 │                      [ Uygula ]          [> Vazgeç <]                    │
 └──────────────────────────────────────────────────────────────────────────┘
 • "evet" yazıp Enter'a basın ya da [ Uygula ]'ya tıklayın.
 [ Uygula… (A) ] [ Ayrıntı (D) ] [ JSON… (J) ] [ İşi düzenle (E) ] [ Geri ]
 evet yazın ve Enter · Tab düğmeler · Esc vazgeç
```

- **Odak:** açılışta "evet" alanında; Tab ile `[ Uygula ]`/`[ Vazgeç ]`. Varsayılan güvenli seçenek Vazgeç
  (Esc = Vazgeç). Pencere dışına tık yok sayılır.
- **`[ Uygula ]`** girdi `confirm_ok` (trim + küçük harf = `evet`) olana kadar devre dışı; tıklanırsa ya da
  Enter'a basılırsa alanın altında `Devam etmek için tam olarak evet yazın` (sallanma/ses yok). `e`, `yes`
  reddedilir; `EVET`, ` evet ` kabul.
- **Koşullu satırlar** (yalnız durum varsa): silme varsa kırmızı kalın `- 2 kayıt SİLİNECEK` ve başlık
  `Değişiklikleri uygula — SİLME içerir`; TEST SUNUCUSU (`api_base_override`); etiket kaybı sayısı; hesap
  uyuşmazlığı `⚠ Bu iş musteri-x için yazılmış; ornek'e uygulanacak.`; token etkin değil
  `✗ Token etkin değil — uygulama büyük olasılıkla başarısız olur.` (engellemez); önizleme 15 dakikadan eskiyse
  `ℹ Önizleme 23 dk önce hazırlandı. Kapatıp [ Önizlemeyi yenile ] önerilir.`; geri alma kipinde başlık
  `↺ GERİ ALMA — 20261211T143818Z-dmarc-standart işleminin tersi` ve `? 1 belirsiz kalem seçili` satırı.
- Satır taşarsa pencere 22 satıra kadar büyür; yine sığmazsa uyarılar tek satırda `⚠ 3 uyarı` + açıklamalar
  kaydırılabilir.
- Onay → mevcut `start_apply` (seçili kalemler; `Journal::start(.., rollback_of)`), U1.

#### U1 — Uygulanıyor

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
  DEĞİŞİKLİK MODU  Adım 3/4: Uygulanıyor · Cloudflare'de kayıtlar DEĞİŞİYOR
 ℹ Değişiklikler ŞU ANDA uygulanıyor. Lütfen pencereyi kapatmayın.
 → Durdurmak isterseniz [ Güvenli durdur ]: başlamış istekler tamamlanır.
────────────────────────────────────────────────────────────────────────────────

  ██████████████████████████████░░░░░░░░░░░░░░░   2 / 3
  ✓ 2 başarılı   ✗ 0 başarısız

── Yapılanlar ──────────────────────────────────────────────────────────────────
  ✓ alpha.com.tr      + TXT _dmarc  eklendi
  ✓ beta.com          ~ TXT _dmarc  güncellendi
  … zeta.com          ~ TXT _dmarc  gönderiliyor


  İşlem no (run ID): 20261211T143818Z-dmarc-standart
  Her işlem günlüğe yazılıyor; yapılanlar sonradan geri alınabilir.





 [> Güvenli durdur <]
 Uygulama sürerken Esc/Geri çalışmaz · Ctrl+C: durdurma sorusu · F1 yardım
```

- Veri: `BgMsg::ApplyStarted` (run ID, run_dir), `Progress::ApplyStarted/ItemApplied`, `BgMsg::Applied`.
  `gen` ile eski olaylar ve `Applied` sonrası gelen `ItemApplied` yok sayılır (mevcut).
- Yapılanlar listesi en yeni altta, otomatik kayar; başarısız satır `✗ beta.com ~ TXT _dmarc  başarısız:
  <ilk satır>`.
- Esc/`[ Geri ]`: etkisiz, mesaj `⚠ Uygulama sürüyor — durdurmak için [ Güvenli durdur ].` F1 çalışır.
  Hesap değiştirme, menü, üst çubuk tıklaması devre dışı.
- `[ Güvenli durdur ]` → W-DURDUR. Ctrl+C → W-UYGCIKIS. İkinci Ctrl+C → zorla çıkış (`force_quit`,
  `APPLY_CANCELLED`). SIGTERM/SIGHUP → pencere açmadan `cancel_apply_and_quit` (mevcut `on_terminate_signal`).
- Bitince otomatik U2 (`Nav::Replace`). `quit_after_apply` ise U2 gösterilmeden çıkılır (mevcut).

##### W-DURDUR — Güvenli durdurma sorusu

```popup
 ┌ Uygulama durdurulsun mu? ──────────────────────────────────────┐
 │ Yeni değişiklik başlatılmaz. Şu anda süren 1 istek bitirilip   │
 │ kaydedilir. Yapılmış olanlar YERİNDE KALIR; isterseniz sonra   │
 │ Geçmiş › Geri al ile döndürebilirsiniz.                        │
 │                                                                │
 │ [> Devam etsin <]   [ Durdur ]   [ Durdur ve programdan çık ]  │
 └────────────────────────────────────────────────────────────────┘
```

- `[ Durdur ]` (yeni): `apply_cancel.store(true)`, `quit_after_apply=false`; U1 mesajı `• Durduruluyor: süren
  istek bitince sonuç gösterilecek.`; `Applied` gelince U2. `[ Durdur ve programdan çık ]` = mevcut
  `cancel_apply_and_quit`.

#### U2 — Sonuç

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
 Adım 4/4: Sonuç · İşlem bitti
 ℹ ✓ Bitti: 3 değişikliğin 3'ü başarıyla uygulandı, 0 hata.
 → 1 alan adına (gamma.com.tr) çakışma nedeniyle dokunulmadı — elle bakılmalı.
────────────────────────────────────────────────────────────────────────────────
  ✓ 3 başarılı    ✗ 0 başarısız    — 0 uygulanmadı    ! 1 dokunulmadı

  ✓ alpha.com.tr     + TXT _dmarc   eklendi
  ✓ beta.com         ~ TXT _dmarc   güncellendi (p=reject → p=none)
  ✓ zeta.com         ~ TXT _dmarc   güncellendi (p=quarantine → p=none)
  ! gamma.com.tr       TXT _dmarc   çakışma — dokunulmadı (2 DMARC kaydı)

  İşlem no : 20261211T143818Z-dmarc-standart
  Kayıtlar : ~/.local/share/cfdns/logs/runs/20261211T143818Z-dmarc-standart
  Fikrinizi mi değiştirdiniz? [ Bu işlemi geri al… ] önce bir geri alma
  önizlemesi gösterir; onaylamadan hiçbir şey değişmez.
  (Metni kopyalamak için Shift tuşuna basılı tutarak fareyle seçin.)





 [> Ana menü <] [ Bu işlemi geri al… (R) ] [ Geçmişte göster ] [ Tekrar önizle ]
 ↑↓ hareket · Enter seç · Tab sonraki · Esc ana menü · F1 yardım
```

- Özet cümleleri (birebir):
  - Tam başarı: `✓ Bitti: N değişikliğin N'i başarıyla uygulandı, 0 hata.` (`ek` için §4.7 `ek_i`).
  - Kısmi: `⚠ 2 değişiklik uygulandı, 1 başarısız. Başarısız olana dokunulmadı; başarılıları geri alabilirsiniz.`
  - Durduruldu (sonuç mesajı `CANCELLED_MSG`): adım satırı `Adım 4/4: Sonuç — DURDURULDU`, cümle `■ Durduruldu:
    2 uygulandı, 1 başlatılmadı (uygulanmadı). Yapılanları geri alabilirsiniz.`; `— uygulanmadı` sayacı dolar.
  - Uygulama başlatılamadı (`Applied Err` / `error`): `✗ Uygulama başlatılamadı: <ilk satır>. Hiçbir şey
    değişmedi.` (journal açılmadıysa) — run ID yoksa `[ Bu işlemi geri al… ]` ve `[ Geçmişte göster ]` gizlenir.
- **Başarısız satır nedenleri sade dille** (`result_reason_tr(message)`): mesaj `drift:` ile başlıyorsa
  `kayıt önizlemeden sonra değişmiş; dokunulmadı — önizlemeyi yenileyip tekrar deneyin`; `[belirsiz]`
  (`UNCERTAIN_MARK`) içeriyorsa `Cloudflare yanıtı alınamadı, sonuç doğrulanamadı — Geçmiş'ten kontrol edin`;
  `CANCELLED_MSG` ise `durduruldu — uygulanmadı`; diğerleri `başarısız: <ilk satır>`. Satıra Enter → tam mesaj
  penceresi.
- `[ Tekrar önizle ]` aynı işle P0 (doğrulama: beklenen "hepsi zaten istenen durumda"). Geri alma sonucu
  U2'sinde bu düğme yoktur.
- `[ Bu işlemi geri al… ]` → G3 (D). `[ Geçmişte göster ]` → G2 (D). Esc/`[ Ana menü ]` → M (kirli taslak
  varsa W-KAYIT).

---

### 3.D Geçmiş, geri alma, yardım

#### G1 — Geçmiş ve geri alma ("İşlemler" sekmesi)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: -
 Ana menü › Geçmiş ve geri alma · Bu ekranda hiçbir şey değişmez
 ℹ Bu programla yapılan her işlem (en yeni üstte). Geri alma önce önizler.
 → Şimdi: bir işlem seçin; [ Ayrıntı ] ne değiştiğini, [ Geri al… ] tersini.
────────────────────────────────────────────────────────────────────────────────
 [İşlemler 4]   Tüm değişiklik günlüğü
   Durum  Tarih          İş                Hesap        Sonuç
 ▶ ✓      bugün 17:38    dmarc-standart    ornek        ✓3 ✗0
   ↺      bugün 17:36    (geri alma)       ornek        ✓3 ✗0
   ✓      bugün 17:30    dmarc-standart    ornek        ✓3 ✗0
   ⚠      10.12 09:12    spf-guncelle      musteri-x    ✓5 ✗1  yarım kaldı
── dmarc-standart · bugün 17:38 ────────────────────────────────────────────────
  3 değişiklik uygulandı, 0 başarısız. Henüz geri alınmadı.
  İşlem no : 20261211T143818Z-dmarc-standart
  Başladı  : 11.12.2026 17:38:18 · Bitti: 11.12.2026 17:38:19
  Klasör   : ~/.local/share/cfdns/logs/runs/20261211T143818Z-dmarc-standart






 [> Ayrıntı (D) <]  [ Geri al… (R) ]  [ Yenile (Y) ]  [ Geri ]
 ↑↓ hareket · Enter ayrıntı · ←→ sekme · Tab sonraki · Esc geri · F1 yardım
```

- Veri: `journal::list_runs(config.log_root())` (senkron; ekran açılışında ve `[ Yenile ]`'de). Saatler yerel
  saat; bugün/dün için `bugün HH:MM` / `dün HH:MM`, diğerleri `GG.AA HH:MM`.
- **Durum sütunu:** `✓` bitti ve 0 hata · `✗` bitti, hatalı kalem var · `⚠` yarım kaldı (`finished_at == None`;
  satır sonunda `yarım kaldı`) · `↺` geri alma işlemi (`rollback_of` dolu; İş sütunu `(geri alma)`; panelde
  `<kaynak tarih> <kaynak iş> işleminin geri alınması`).
- Bir işlem başka bir işlemle geri alınmışsa (başka bir run'ın `rollback_of` = bu run) panelde `Bu işlem
  bugün 17:36'da geri alındı.`; `[ Geri al… ]` etkin kalır, G3'te `⚠ Bu işlem zaten geri alındı; tekrar geri
  almak çakışma üretebilir.` satırı çıkar.
- **Boş durum:** `Henüz hiçbir değişiklik uygulanmadı. Değişiklikler uygulandıkça burada görünür ve buradan
  geri alınabilir.` + satır içi `[ Yeni toplu değişiklik hazırla ]`.
- **Hata:** `✗ Geçmiş okunamadı: <ilk satır>` + `Klasör: <log_root>`.

##### G1 — "Tüm değişiklik günlüğü" sekmesi (CLI `log -n`)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: -
 Ana menü › Geçmiş › Tüm değişiklik günlüğü · Bu ekranda hiçbir şey değişmez
 ℹ Tüm işlemlerdeki değişiklikler, kalem başına tek satır (en yeni altta).
 → Şimdi: tekerlek ya da ↑↓ ile kaydırın; [ 50 daha ] eski kayıtları yükler.
────────────────────────────────────────────────────────────────────────────────
  İşlemler 4   [Tüm değişiklik günlüğü]                     Son 50 kayıt
   Zaman          İş               Alan adı        İşlem          Sonuç
   bugün 17:36    (geri alma)      alpha.com.tr    - TXT _dmarc   ✓
   bugün 17:36    (geri alma)      beta.com        ~ TXT _dmarc   ✓
   bugün 17:38    dmarc-standart   alpha.com.tr    + TXT _dmarc   ✓
   bugün 17:38    dmarc-standart   beta.com        ~ TXT _dmarc   ✓
 ▶ bugün 17:38    dmarc-standart   zeta.com        ~ TXT _dmarc   ✓
── zeta.com · TXT _dmarc ───────────────────────────────────────────────────────
  ÖNCE : v=DMARC1; p=quarantine; rua=mailto:d@zeta.com
  SONRA: v=DMARC1; p=none; sp=none; adkim=r; aspf=r
  Dosya: ~/.local/share/cfdns/logs/changes.log






 [> İşleme git (D) <]  [ 50 daha ]  [ Yenile (Y) ]  [ Geri ]
 ↑↓ hareket · Enter işleme git · ←→ sekme · Esc geri · F1 yardım
```

- Veri: `journal::tail_changes(root, n)`, n=50, `[ 50 daha ]` n'i 50 artırır. Niyet (Intent) ve sonuç
  (Done/Failed) satırları **birleştirilir** (aynı run+zone+kind+record sırasıyla eşleşir; `rollback_candidates`
  ile aynı anahtar mantığı TUI'de yeniden yazılır, motor değişmez); sonucu olmayan niyet `? sonucu bilinmiyor`.
  `[ İşleme git ]` → G2.

#### G2 — İşlem ayrıntısı (CLI `log --run`)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: -
 Geçmiş › dmarc-standart (bugün 17:38) · Bu ekranda hiçbir şey değişmez
 ℹ Bu işlemde yapılan her değişiklik ve sonucu. Seçili satırın değerleri altta.
 → Şimdi: inceleyin; hepsini geri almak için [ Geri al… ].
────────────────────────────────────────────────────────────────────────────────
   Sonuç  Saat      Alan adı        İşlem          Kayıt
   ✓      17:38:18  alpha.com.tr    + Ekleme       TXT _dmarc
   ✓      17:38:18  beta.com        ~ Güncelleme   TXT _dmarc
 ▶ ✓      17:38:18  zeta.com        ~ Güncelleme   TXT _dmarc
 [ ] Ham günlüğü göster ("başlatıldı" kayıtları ayrı satır)
── zeta.com · TXT _dmarc.zeta.com ──────────────────────────────────────────────
  ÖNCE   : v=DMARC1; p=quarantine; rua=mailto:d@zeta.com
  İSTENEN: v=DMARC1; p=none; sp=none; adkim=r; aspf=r
  SONRA  : v=DMARC1; p=none; sp=none; adkim=r; aspf=r  (Cloudflare yanıtı)
  Mesaj  : uygulandı







 [> Geri al… (R) <]  [ Teknik (JSON) ]  [ Geri ]
 ↑↓ hareket · Space işaretle · Enter tam ayrıntı · Esc geri · F1 yardım
```

- Veri: `load_run_changes_lenient` (atlanan satır varsa şerit `⚠ Günlükte 2 satır okunamadı, atlandı`).
  Niyet+sonuç tek satır (Sonuç: `✓` tamamlandı, `✗` başarısız, `?` sonucu bilinmiyor — işlem yarıda kesildi).
  Kutu işaretlenince ham kayıtlar (mevcut ekran) `… başlatıldı` satırlarıyla görünür.
- Enter → P2 düzeninde tam ayrıntı (ÖNCE/İSTENEN/SONRA + mesaj); `[ Teknik (JSON) ]` ham `ChangeEntry` JSON.
- Run yoksa/okunamazsa: `✗ Bu işlemin günlüğü okunamadı: <ilk satır>`.

#### G3 — Geri alma başlatma penceresi (G1/G2/U2 üzerinde)

```popup
 ┌ Geri al — spf-guncelle (10.12 09:12) ──────────────────────────────────┐
 │ Bu işlemde yapılan başarılı değişikliklerin TERSİ hazırlanır:          │
 │   eklenenler silinir, silinenler geri eklenir,                         │
 │   güncellenenler eski değerine döner.                                  │
 │ Önce ÖNİZLEME gösterilir; bu adımda hiçbir şey değişmez.               │
 │                                                                        │
 │ ⚠ Bu işlem YARIM kalmış (program kesilmiş ya da durdurulmuş).          │
 │   Sonucu kaydedilmemiş kalemler Cloudflare'deki ŞU ANKİ durumla        │
 │   karşılaştırılır, önizlemede "? belirsiz" diye işaretlenir ve         │
 │   varsayılan olarak SEÇİLİ GELMEZ. Bunları dikkatle inceleyin.         │
 │                                                                        │
 │ Kullanılacak hesap: [ musteri-x ▾]  (işlemin yapıldığı hesap)          │
 │ Sonradan elle değiştirilmiş kayıtlara dokunulmaz (çakışma).            │
 │ Geri alma da yeni bir işlem olarak geçmişe kaydedilir.                 │
 │                                                                        │
 │       [> Geri alma önizlemesini hazırla <]     [ Vazgeç ]              │
 └────────────────────────────────────────────────────────────────────────┘
```

- Yarım uyarı bloğu yalnız `finished_at == None` iken. Zaten geri alınmışsa ek satır (G1'deki metin).
- **Hesap** açılır listesi (CLI `rollback --profile`): varsayılan run'ın `profile`'ı; farklı seçilirse
  `⚠ İşlem 'musteri-x' ile yapılmıştı; farklı hesapla geri alma yalnızca aynı alan adlarına erişimi varsa
  çalışır.` Run'ın hesabı config'de yoksa liste seçili hesapla açılır ve bu uyarı gösterilir.
- `[ Geri alma önizlemesini hazırla ]` → Core `app.start_rollback(run, profile)` + `Nav::Push(Target::Scan
  { purpose: Rollback })` (C'nin P0'ı; bitince P1 geri alma kipi = R1).
- Seçilen hesap kullanılamıyorsa (token yok) pencere yerine W-HATA: `✗ Geri alma için 'musteri-x' hesabı
  kullanılamıyor: <ilk satır>. Hiçbir şey değişmedi.` `[> Hesaplara git <] [ Kapat ]`.

#### R1 — Geri alma önizlemesi (C'nin P1 ekranı, geri alma kipi)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart
 ↺ GERİ ALMA · Adım 2/4: Önizleme · Bu ekranda hiçbir şey değişmez
 ℹ 3 alan adında eski hâle dönülecek: 1 eklenen kayıt SİLİNECEK, 2 kayıt eski
   değerine döndürülecek. Sonradan değişmiş kayıt yok.
 ↺ GERİ ALMA: dmarc-standart (bugün 17:38) işleminin tersi
 [Değişecekler 3]  Çakışma/Hata 0   Tümü 3   Alan adları 3             [ Ara… ]
 Seçili 3/3   [ Görünenleri seç (+) ]  [ Hiçbirini seçme (-) ]
   Seç  İşlem            Alan adı          Kayıt          Not
   [x]  - SİLİNECEK      alpha.com.tr      TXT _dmarc     bu işlemde eklenmişti
   [x]  ~ Güncellenecek  beta.com          TXT _dmarc     eski değere döner
 ▶ [x]  ~ Güncellenecek  zeta.com          TXT _dmarc     eski değere döner

── zeta.com · TXT _dmarc.zeta.com · eski değere dönecek ────────────────────────
 ŞU AN      : v=DMARC1; p=none; sp=none; adkim=r; aspf=r
 GERİ ALINCA: v=DMARC1; p=quarantine; rua=mailto:d@zeta.com
 ✓ Etiket kaybı yok (geri alma eski etiketleri geri getiriyor).






 [> Geri almayı uygula… (A) <]  [ Ayrıntı (D) ]  [ JSON… (J) ]  [ Vazgeç ]
 ↑↓ hareket · Space işaretle · Enter ayrıntı · Tab sekme/düğme · Esc geri
```

- Kalıcı `↺ GERİ ALMA` şeridi (satır 5, ters renk). Belirsiz kalemler (motor notu `belirsiz kalem` içerir)
  Not sütununda `? belirsiz`, panelde `Bu işlemin sonucu kaydedilmemişti; şu anki duruma göre hesaplandı.` ve
  P1 oluşturulurken **seçimi kaldırılır** (`PlanView::new` rollback kipinde). Seçilirse O1'de `? 1 belirsiz
  kalem seçili` satırı.
- `[ İşi düzenle ]` ve `[ Tekrar önizle ]` yoktur (iş `rollback_job` ile üretilir). Akış: O1 (`GERİ ALMA`
  başlığıyla) → U1 → U2.

#### Y1 — Yardım ve sözlük (her ekrandan F1 / `?`)

```text
 cfdns · Toplu DNS Aracı    Hesap: ornek ✓ bağlı    İş: dmarc-standart *
 Yardım · Bu ekranda hiçbir şey değişmez
 ℹ Sekmelere tıklayın ya da ←→ ile geçin. Esc ile kaldığınız yere dönersiniz.
 → "Bu ekran" sekmesi, yardımı açtığınız ekranı anlatır.
────────────────────────────────────────────────────────────────────────────────
 [Bu ekran]  Sözlük   Tuşlar ve fare   Güvenlik   Sık sorulanlar   Ayarlar
── Önizleme ekranı ─────────────────────────────────────────────────────────────
  Bu ekran, işiniz uygulanırsa NE DEĞİŞECEĞİNİ gösterir. Burada hiçbir şey
  değişmez; Cloudflare yalnızca okunur.
  • Sekmeler: Değişecekler / Çakışma-Hata / Tümü / Alan adları.
  • [x] kutusu: o satır uygulanacak mı? Kaldırırsanız ona dokunulmaz.
  • ⚠ etiket kaybı: eski kayıtta olup yenisinde olmayan parçalar.
  • + eklenecek  ~ güncellenecek  - silinecek  = zaten doğru  · atlandı
    ! çakışma: program karar veremedi, dokunmayacak; elle bakın.  ✗ hata
  • [ Uygula… ]: onay penceresi açılır, 'evet' yazmanız istenir.
  Kısayollar: A Uygula… · D Ayrıntı · J JSON · E İşi düzenle · / Ara
  ↓ devamı (tekerlek ya da ↓)





 [> Kapat <]
 ←→ sekme · ↑↓ PgUp/PgDn kaydır · Esc kapat
```

- Y1 tam ekran bir ekrandır (yığına itilir; arka plan görevleri sürer; U1'den açılırsa U1 üzerine itilir ve
  uygulama bitse de Y1 kapatılınca U2 görünür). Altyapı Core'da (`screens/help.rs`: sekmeler, kaydırma,
  bağlam), metinler D'de (`text/help_texts.rs`).
- **Sekmeler ve içerik (D yazar; başlıklar birebir):**
  - `Bu ekran`: her `ScreenId` için bir sayfa: ekranın amacı, düğmelerin listesi (etiket + ne yapar), boş/hata
    durumlarında ne yapılır, kısayollar. Sihirbazda soru başına ayrı sayfa (S1…S5, S3e, S4e).
  - `Sözlük`: §5.6 tablosu (ekrandaki karşılık + teknik terim + 1 cümle açıklama) + `MX`, `TXT`, `DMARC`,
    `SPF`, `TTL`, `Proxy (turuncu bulut)`, `@`, `{zone}`, `glob (* deseni)`, `regex`.
  - `Tuşlar ve fare`: §5.3 tablosu, fare kuralları, `Metin kopyalamak için Shift tuşuna basılı tutarak
    fareyle seçin.`, `--no-mouse` / `CFDNS_NO_MOUSE=1`.
  - `Güvenlik`: "Ne zaman bir şey değişir?" (yalnız O1 → U1), "evet" onayı, güvenli durdurma, geri alma,
    belirsiz kalemler, drift, token gizliliği, TEST SUNUCUSU uyarısı.
  - `Sık sorulanlar`: "Hiçbir alan adı eşleşmedi", "Çakışma ne demek?", "Yanlış uyguladım, ne yapayım?",
    "Token etkin değil diyor", "Bekleyen alan adı nedir?", "rua= kayboluyor uyarısı", "Komut satırı (CLI)
    karşılıkları" (her ekranın CLI eşdeğeri listesi).
  - `Ayarlar` (salt okunur): config yolu (`--config` / `CFDNS_CONFIG` / varsayılan), günlük klasörü
    (`log_root`), `changes.log` yolu, iş klasörleri (`job_dirs`), eşzamanlı istek (`concurrency`),
    `CFDNS_API_BASE` durumu, sürüm (`CARGO_PKG_VERSION`), fare açık/kapalı, ASCII kipi.

---

### 3.E Ortak pencereler (Core)

Tüm pencereler: ortalanmış, kenarlıklı, arka plan soluk (DIM) çizilir ve girdi almaz; odak pencerede kalır
(Tab döngüsü); varsayılan odak **güvenli** düğmede; Esc = güvenli düğme; pencere dışına tık yok sayılır.

**W-KAYIT — Kaydedilmemiş değişiklik**

```popup
 ┌ Kaydedilmemiş iş ──────────────────────────────────────────────┐
 │ "dmarc-standart" iş tanımında kaydedilmemiş değişiklikler var. │
 │ Şimdi çıkarsanız bu değişiklikler kaybolur. (Daha önce         │
 │ UYGULADIYSANIZ uygulanan hâli geçmişte zaten saklıdır.)        │
 │                                                                │
 │ [ Kaydet ve çık ]  [ Kaydetmeden çık ]  [> Düzenlemeye dön <]  │
 └────────────────────────────────────────────────────────────────┘
```

Bağlama göre "çık" sözcüğü `devam et` (Ana menüye dönüş) ya da `başka işi aç` (I1) olur. Ne zaman: sihirbazda
Vazgeç/S1'de Esc, kirli işle Ana menüye dönüş, I1'de başka iş yükleme, Ctrl+C/Q çıkışı (mevcut `has_unsaved`).
`[ Kaydet… ]` yol bilinmiyorsa W-DOSYA açar, kayıt başarılıysa asıl eylem sürer.

**W-CIKIS — Çıkış onayı** (kaydedilmemiş iş yok, uygulama yok; Q/Ctrl+C/Esc@M):

```popup
 ┌ cfdns kapatılsın mı? ──────────────────┐
 │       [ Çık ]        [> Vazgeç <]      │
 └────────────────────────────────────────┘
```

**W-UYGCIKIS — Uygulama sürerken çıkış** (U1'de Ctrl+C):

```popup
 ┌ Çıkmak istiyor musunuz? ───────────────────────────────────────┐
 │ Cloudflare'e değişiklikler uygulanıyor (2/3 tamamlandı).       │
 │ Çıkarsanız yeni istek başlatılmaz; başlamış olan bitip         │
 │ kaydedilir, sonra program kapanır. Yapılanları Geçmiş'ten      │
 │ geri alabilirsiniz. (Tekrar Ctrl+C: zorla çıkış — önerilmez.)  │
 │                                                                │
 │ [ Güvenli durdur ve çık ]                  [> Uygulamaya dön <]│
 └────────────────────────────────────────────────────────────────┘
```

**W-DOSYA — Dosyaya kaydet / dosya aç** (iş TOML, önizleme JSON, arama JSON, örnek iş, iş aç):

```popup
 ┌ İş tanımını kaydet ────────────────────────────────────────────┐
 │ Dosya yolu:                                                    │
 │ [ jobs/dmarc-standart.toml___________________________ ]        │
 │ ✓ jobs/ klasörüne yazılacak (yeni dosya)                       │
 │ jobs/ klasöründekiler "Kayıtlı işlerim" listesinde görünür.    │
 │                                                                │
 │            [> Kaydet <]              [ Vazgeç ]                │
 └────────────────────────────────────────────────────────────────┘
```

Anlık kontrol satırı: `✓ … (yeni dosya)` · `⚠ jobs/ klasörü oluşturulacak` · `✗ Bu dosya zaten var;
başka bir ad girin.` (Kaydet devre dışı — **mevcut kural korunur: var olan dosyanın üzerine yazılmaz**; tek
istisna işin kendi dosyasıdır, orada satır `✓ İşin kendi dosyası güncellenecek`; ikinci istisna "Örnek iş
dosyası yaz" kipidir: CLI `job new --force` karşılığı olarak satır `⚠ Bu dosya var` olur ve Kaydet W-SOR
`Dosya var; üzerine yazılsın mı?` açar) · `✗ Bu klasöre yazma izni yok` · aç kipinde `✗ Dosya bulunamadı`. Başlıklar: `İş tanımını
kaydet`, `Önizlemeyi dosyaya kaydet (JSON)`, `Arama sonuçlarını kaydet (JSON)`, `Örnek iş dosyası yaz`,
`İş dosyası aç`. `~` genişletilir; göreli yol çalışma dizinine göredir (Ayarlar sekmesinde yazar).

**W-HATA — Hata kutusu** (her zaman "bir şey değişti mi?" sorusunu yanıtlar):

```popup
 ┌ ✗ Bir sorun oluştu ────────────────────────────────────────────┐
 │ Cloudflare'e ulaşılamadı (zaman aşımı).                        │
 │ Ne yapabilirsiniz: internet bağlantınızı kontrol edip          │
 │ [ Tekrar dene ]'ye basın. Hiçbir şey değişmedi.                │
 │ ▸ Teknik ayrıntı                                               │
 │                                                                │
 │ [> Tekrar dene <]                                  [ Kapat ]   │
 └────────────────────────────────────────────────────────────────┘
```

"Teknik ayrıntı" hatanın tamamını gösterir; gösterimden önce `mask_secrets()` uygulanır (`Bearer \S+`,
`X-Auth-Key: \S+` ve 32+ karakterlik `[A-Za-z0-9_-]` dizileri `***` olur).

**W-SOR — Genel soru** (sil, üzerine yaz, şablon değiştir, kısıtla): başlık + 1–3 satır + `[> güvenli <]
[ tehlikeli ]`; tehlikeli düğme kırmızı.

---

## 4. İş sihirbazı ve şablonlar

### 4.1 Soru akışı ve Job alanları

| Soru | Ekran | Job alanları | Her zaman görünen | "Gelişmiş seçenekler" altında |
|---|---|---|---|---|
| 1/5 Ne yapılsın? | S1 | (şablon) | 6 şablon | — |
| 2/5 Alan adları | S2 | `account` (Değiştir), `zones.include`, `zones.exclude`, `zones.active_only` | hepsi | — |
| 3/5 Koşul | S3, S3e | `conditions[]`: `type`, `name`, `content.mode`, `content.value`, `content.case_sensitive`, `quantifier` | hepsi (regex son seçenek, "ileri düzey") | — |
| 4/5 Ne değişsin? | S4, S4e | `actions[]`: tür, `type`, `name`, `content`, `select.mode/value` | tür, tip, ad, yeni değer, seçim | `select.case_sensitive`, `on_missing`, `on_duplicates`, `ttl`, `proxied`, `priority`, `comment` |
| 5/5 Özet | S5 | `name`, `description`, `account_id` | ad, açıklama, bölüm özetleri | `account_id` |

Gelişmiş bölüm başlığı her zaman görünür ve `(n) — k değişti` sayar; varsayılan dışı değer varsa açık gelir.
Tüm alanlara klavye (Tab) ve fare ile erişilir; gizli ayar yoktur.

### 4.2 Şablon hızlı alanları

Her şablon S3/S4 listesinin **üstünde** en fazla iki "hızlı alan" gösterir (etiket + alan + altında açıklama ve
örnek). Hızlı alan ilgili koşul/değişiklik maddesine **bağlıdır**; kullanıcı o maddeyi S3e/S4e'de elle
düzenlerse bağ kopar, hızlı alan gizlenir ve maddenin altında `ℹ Bu madde elle düzenlendi.` yazar.

| Şablon | S3 hızlı alanı | S4 hızlı alanı |
|---|---|---|
| DMARC | `Hangi e-posta (MX) sunucusunu kullanan alan adlarında?` `[ mail.example.net ]` → `conditions[0].content.value` | `Yeni DMARC değeri` `[ v=DMARC1; p=none; sp=none; adkim=r; aspf=r ]` + `[ p=none ] [ p=quarantine ] [ p=reject ]` → `actions[0].content` |
| SPF | — | `Yeni SPF değeri` `[ ____ ]` (gri örnek `v=spf1 include:_spf.ornek.com ~all`) → `actions[0].content`. Boş: `✗ Yeni SPF değerini yazın.`; `v=spf1` ile başlamıyorsa `✗ SPF değeri "v=spf1" ile başlamalı.`; `all` mekanizması yoksa `⚠ Sonunda ~all ya da -all yok.` |
| MX | `Eski e-posta sunucusu` `[ ____ ]` (gri `eski-mx.ornek.com`) → `conditions[0].content.value` VE `actions[0].select.value` | `Yeni e-posta sunucusu` `[ ____ ]` (gri `yeni-mx.ornek.com`) → `actions[0].content`. Eşitse `✗ Eski ve yeni sunucu aynı.`; boşluk içerir ya da nokta yoksa `⚠ Sunucu adı alışılmadık görünüyor.` |
| A kaydı IP | — | `Eski IP` `[ ____ ]` (gri `203.0.113.10`) → `select.value`; `Yeni IP` `[ ____ ]` (gri `198.51.100.20`) → `content`; `[x] Bu IP'yi gösteren tüm adlarda (www, mail…)` (işaretsizken `Sadece şu ad [ @ ]` → `name`). `std::net::IpAddr` ile doğrulanır: `✗ Geçerli bir IP adresi değil.`; eski IP `:` içeriyorsa tip otomatik `AAAA` olur, mesaj `ℹ IPv6 adresi: kayıt tipi AAAA yapıldı.`; eski ve yeni farklı ailedeyse `✗ Eski ve yeni IP aynı türde (IPv4/IPv6) olmalı.` |
| Kayıt sil | — | `Kayıt tipi [ TXT ▾]` → `type`; `Kayıt adı [ ____ ]` (zorunlu, örn. `_dmarc`, `www`) → `name`; `Hangi değerdekiler? [ tam olarak ▾] [ ____ ]` (zorunlu; "Fark etmez" listede soluk, `(silmede kullanılamaz)`) → `select` |
| Boş | — | — |

### 4.3 Şablonların varsayılan değerleri (tam)

Tüm şablonlarda: `account` = seçili hesap, `account_id = None`, `zones = { include = ["*"], exclude = [],
active_only = true }`, koşullarda `case_sensitive = false`, aksiyonlarda belirtilmeyen `ttl/proxied/priority/
comment = None`, `select.case_sensitive = false`.

| Şablon | `name` / `description` | `conditions` | `actions` |
|---|---|---|---|
| **DMARC kaydını standartlaştır** | `dmarc-standart` / `MX=mail.example.net olan alan adlarında DMARC → p=none` | `[{ type="MX", name="@", quantifier="any", content={mode="exact", value="mail.example.net"} }]` | `[{ kind="upsert", type="TXT", name="_dmarc", content="v=DMARC1; p=none; sp=none; adkim=r; aspf=r", select={mode="prefix", value="v=DMARC1"}, on_missing="create", on_duplicates="conflict" }]` — `zones/conditions/actions` `jobs/dmarc-standart.toml` ile **birebir** aynı (test). |
| **SPF kaydını güncelle** | `spf-guncelle` / `SPF kaydını yeni değere getir` | `[{ type="TXT", name="@", quantifier="any", content={mode="prefix", value="v=spf1"} }]` (yalnız zaten SPF'i olanlar) | `[{ kind="upsert", type="TXT", name="@", content="", select={mode="prefix", value="v=spf1"}, on_missing="skip", on_duplicates="conflict" }]` |
| **MX sunucusunu değiştir** | `mx-tasima` / `MX <eski> → <yeni>` (değerler girildikçe güncellenir) | `[{ type="MX", name="@", quantifier="any", content={mode="exact", value="<eski>"} }]` | `[{ kind="replace", type="MX", name="@", select={mode="exact", value="<eski>"}, content="<yeni>" }]` (öncelik, TTL, yorum korunur) |
| **A kaydı IP adresini değiştir** | `ip-degistir` / `A <eski IP> → <yeni IP>` | `[]` (seçim `exact` olduğundan W-KOSULSUZ gösterilmez; S3'te "Koşul yok" seçili) | `[{ kind="replace", type="A", name=None, select={mode="exact", value="<eski IP>"}, content="<yeni IP>" }]` |
| **Belirli bir kaydı sil** | `kayit-sil` / `<tip> <ad> kayıtlarını sil` | `[]` (W-KOSULSUZ gösterilmez) | `[{ kind="delete", type="TXT", name="<ad>", select={mode="exact", value="<değer>"} }]` |
| **Boş (her şeyi ben seçeceğim)** | `yeni-is` / boş | `[]` ("Koşul yok" seçili; W-KOSULSUZ gösterilir) | `[]` (S4'te `[ + Değişiklik ekle ]` odakta; boşken İleri devre dışı) |

**Ön dolumlar:** D1 `[ DMARC işi başlat ]` → DMARC şablonu, koşul değeri = seçili alan adının ilk MX'i.
D2 `[ Bunlarla iş başlat ]` → Boş şablon, `conditions=[{type=<tip>, name=<isim|@>, quantifier=any,
content={mode=contains|any, value=<içerik>}}]`, S3'te "Yalnızca…" seçili.

### 4.4 Taslak modeli

`JobDraft` (B, `src/tui/draft.rs`) mevcut `JobForm`'un metin/seçim alanlarını ve liste düzenleme mantığını
(`split_csv`, `check_match`, `condition_from_editor`, `action_from_editor`, `to_job`, `from_job`, `fingerprint`,
`applicable`) taşır; tek fark: alan odak sırası artık ekran (S2/S3e/S4e) tarafından yönetilir.
`to_job(account) -> Result<Job, Vec<FieldError>>` her hatayı `FieldError { field: FieldId, msg_tr: String }`
olarak döndürür; son kontrol `Job::validate()`.

### 4.5 Türkçe cümleler (`text/job_text.rs`, saf fonksiyonlar, tablo testli)

- **Alan adları** (`zones_sentence_tr`): `*` → `tüm alan adları`; liste → `x, y ve z`; exclude → `…, a hariç`;
  `active_only` → ` (yalnızca etkin olanlar)`.
- **Koşul** (`describe_condition_tr`): `<ad-ifadesi> <TİP> kayıtlarından <nicelik> <mod> "<değer>" olmalı.`
  - ad-ifadesi: `@` → `Alan adının kendi (@)`; diğer → `<ad>.<alan adı> adındaki`.
  - nicelik: any → `en az biri`, all → `hepsi`, none → `hiçbiri`.
  - mod: exact → `tam olarak`, prefix → `"<değer>" ile başlayan` (cümle: `… en az biri "v=" ile başlamalı.`),
    contains → `"<değer>" içeren`, regex → `/<değer>/ düzenli ifadesine uyan`; harf duyarlı ise ` (büyük/küçük
    harf duyarlı)`.
  - any modu: quantifier any/all → `<ad-ifadesi> en az bir <TİP> kaydı olmalı.`; none → `… hiç <TİP> kaydı
    olmamalı.`
- **Değişiklik** (`describe_action_tr`):
  - upsert: `<ad> <TİP> kaydını şu değere getir (yoksa <ekle|ekleme>): <değer>` + madde imleri: seçim
    (`Yalnızca "<v>" ile başlayan kayda dokunulur.`), çoğulluk (`Birden fazlaysa: çakışma sayılır, dokunulmaz.`
    / `ilki güncellenir, diğerleri SİLİNİR.` / `hepsi güncellenir.`), Gelişmiş değerler (`TTL 300`, `Proxy
    açık`, `Öncelik 10`, `Not: "…"`).
  - replace: `<ad|tüm adlardaki> <TİP> kayıtlarında <seçim> değerini "<yeni>" yap.`
  - delete: `- SİL: <ad|tüm adlardaki> <TİP> kayıtlarından <seçim> olanları sil.`
- **İş** (`job_sentence_tr`): `<alan adları cümlesi> içinde, <koşul cümleleri "ve" ile> olan alan adlarında
  <değişiklik cümleleri>.` (I1 paneli, S5).

### 4.6 `validate()` iletilerinin Türkçeleştirilmesi (`validation_tr`)

Motor iletisi ASCII ve teknik; TUI eşleme tablosu (regex → metin). Eşleşmeyen ileti `Teknik not: <ileti>`.

| Motor iletisi (desen) | Ekranda |
|---|---|
| `` `name` bos olamaz `` | `İşin adı boş olamaz.` → S5 ad alanı |
| `` `account` (profil adi) bos olamaz `` | `Cloudflare hesabı seçilmemiş.` → S2 hesap |
| `` `account_id` verilmisse bos olamaz `` | `Account ID boş bırakılacaksa alanı temizleyin.` → S5 Gelişmiş |
| `zones.(include\|exclude): bos glob` | `Desen listesinde boş öğe var (fazla virgül?).` → S2 |
| `zones.X: gecersiz glob `g`: e` | `Geçersiz desen "g".` → S2 |
| `conditions[n].content: `m` modunda `value` bos olamaz` | `Koşul n: değer boş olamaz.` → S3e |
| `...: regex derlenemedi` | `Koşul/Değişiklik n: düzenli ifade hatalı.` |
| `actions[n] (upsert): TXT/SPF upsert'te select acikca belirtilmeli…` | `Değişiklik n: TXT/SPF'te "Hangi mevcut kayıtlar?" belirtilmeli (örn. … ile başlar: v=spf1).` |
| `…on_duplicates=collapse ile select=any kullanilamaz…` | `Değişiklik n: "İlkini güncelle, diğerlerini sil" ile "Fark etmez" birlikte kullanılamaz.` |
| `…tum kayitlari silmek/degistirmek icin select acikca belirtilmeli…` | `Değişiklik n: hangi kayıtların değişeceğini/silineceğini belirtin.` |
| `…` `content` `bos olamaz` | `Değişiklik n: yeni değer boş olamaz.` |
| `…` `proxied` `sadece A/AAAA/CNAME…` | `Değişiklik n: Proxy yalnızca A, AAAA, CNAME kayıtlarında kullanılır.` |
| `…kayit tipi (`type`) bos olamaz` / `bilinmeyen kayit tipi` | `… : kayıt tipi boş` / `… : bilinmeyen kayıt tipi "X".` |
| `…gecersiz ttl t…` | `… : TTL 1 (otomatik) ya da 30–86400 arası olmalı.` |

### 4.7 Önizleme metinleri (`text/plan_text.rs`, C; saf, tablo testli)

- **`ek_i(n)`** (Türkçe belirtme/iyelik eki, Core `text/mod.rs`): sayının son okunuşuna göre `'i/'ı/'u/'ü/'si/
  'sı/'su/'sü` (1'i, 2'si, 3'ü, 4'ü, 5'i, 6'sı, 7'si, 8'i, 9'u, 10'u, 20'si, 30'u, 40'ı, 50'si, 60'ı, 70'i,
  80'i, 90'ı, 100'ü, 1000'i; 0'ı). Türkçede sayıdan sonra çoğul eki gelmez.
- **`plan_summary_tr(&Plan) -> (String, String)`** — `Zc` = seçili değişiklik kalemi olan farklı alan adı,
  `a/g/s` = Create/Update/Delete kalemi, `k` = Conflict olan farklı alan adı, `h` = Error olan alan adı,
  `d` = yalnız NoChange olan alan adı, `t` = Skip kalemi. Sıfır parçalar yazılmaz.
  - Satır 1: `Zc alan adında değişiklik yapılacak: a kayıt eklenecek, g kayıt güncellenecek, s kayıt SİLİNECEK.`
  - Satır 2 (birleştirilir): `k alan adında çakışma var, ona/onlara dokunulmayacak.`
    `h alan adı okunamadı (hata), dokunulmayacak.` `d'i zaten iyi.` (`ek_i`) `t kayıt ayara göre atlandı.`
  - Değişiklik yok: `Hiçbir alan adında değişiklik gerekmiyor: koşulu sağlayan M alan adının hepsi zaten
    istenen durumda.`
  - Eşleşme yok: `N alan adı tarandı ama hiçbiri koşulu sağlamadı. Yapılacak değişiklik yok.`
  - Geri alma: `Zc alan adında eski hâle dönülecek: a silinen kayıt geri eklenecek, g kayıt eski değerine
    döndürülecek, s eklenen kayıt SİLİNECEK.` + `Sonradan değişmiş kayıt yok.` / `k kayıt sonradan
    değişmiş; onlara dokunulmayacak.` (Geri almada Create = silinmiş kaydı geri ekleme, Delete = eklenmişi silme.)
  - Ölçek cümlesi (`Alan adları` sekmesi satır 3): `N alan adına bakıldı: M'i koşulu sağladı, K'i sağlamadı (dokunulmaz).`
- **`lost_parts(rtype, before, after) -> LostParts { removed, changed, added, parse_ok }`** — yalnız Update
  (geri almada da) için; karşılaştırma `normalize_content` + `join_txt_strings` sonrası.
  - DMARC (TXT, `v=DMARC1` ile başlar; harf duyarsız): `;` ile böl, `anahtar=değer` (anahtar küçük harf).
    removed = eskide olup yenide anahtarı olmayanlar; changed = değeri değişenler; added = yenide eklenenler.
    `rua`/`ruf` kaybında ek açıklama `(DMARC raporları artık bu adrese gitmeyecek).`; `p`/`sp` gevşiyorsa
    (reject > quarantine > none) `ℹ Politika gevşiyor: p=quarantine → p=none`.
  - SPF (TXT, `v=spf1`): boşlukla böl; removed = yenide olmayan mekanizmalar (`include:`, `ip4:`, `ip6:`,
    `a`, `mx`, `ptr`, `exists:`, `redirect=`); `all` niteleyici değişimi changed. Ek açıklama `(bu
    sunuculardan giden e-postalar reddedilebilir).`
  - Ayrıştırılamazsa `parse_ok=false`: panelde `ℹ Otomatik karşılaştırma yapılamadı; iki değeri kendiniz
    kontrol edin.` Analiz **asla** "sorun yok" demez (removed boşken hiçbir şey yazılmaz; geri almada
    yalnız removed boşsa `✓ Etiket kaybı yok`).
  - Uyarı yalnız tavsiyedir; uygulamayı engellemez. Görüldüğü yerler: P1 Not sütunu + panel, P1 `⚠ n uyarı`,
    P2, O1 sayacı.

---

## 5. Ortak bileşenler, tuşlar, fare, renk

### 5.1 Bileşenler (`src/tui/widgets/`, Core)

Her bileşen `fn render(&self, f: &mut Frame, area: Rect, theme: &Theme, hits: &mut HitMap, layer: u8)` imzası
taşır ve tıklanabilir her parçasını HitMap'e kaydeder (yerleşimin tek kaynağı çizimdir).

| Bileşen | Görünüm | Davranış |
|---|---|---|
| `ButtonBar` | `[ Etiket (K) ]`; odakta ters renk+kalın; devre dışı soluk `‹Etiket›`; tehlikeli (Sil, Uygula) kırmızı; birincil solda | ←→ düğmeler arası, Enter/Space basar. Devre dışıya basma/tık: mesaj satırına `⚠ <disabled_reason>`. |
| `InlineButton` | İçerik içinde `[ Etiket ]` | ButtonBar ile aynı; Tab sırasına içerikte dahil. |
| `InfoPanel` | 2 satır, `ℹ` + `→ Şimdi:` | Ekranın `info()` metnini çizer; gizlenemez. |
| `StepLine` | `<konum> · <güvenlik>`; `DEĞİŞİKLİK MODU` ters renk; `↺ GERİ ALMA` öneki | Kırıntı parçaları `HitTarget::Crumb(n)`. |
| `WarningStrip` | Satır 5; ters renk + kalın | Core: `api_base_override()`, etkin olmayan token, hesap uyuşmazlığı (`app.job` vs seçili); ekranın `warnings()` eklenir. |
| `CheckList` | `▶` imleç, `[x]`/`[ ]`/`—` kutu, sütunlar | ↑↓ PgUp/PgDn Home/End; Space kutu; Enter = ekranın birincil satır eylemi; satır `Row`, kutu ayrı `Check` hedefi; görünür satırlar kaydırma ofsetiyle kaydedilir. |
| `Tabs` | `[Ad n]` seçili ters+kalın, diğerleri düz | ←→ (sekme odaklı ya da liste odaklı değilken), tık. |
| `TextField` | `[ değer___ ]` + sağda durum (`✓`/`⚠`/`✗`) + altta açıklama/örnek satırı | `TextInput` (Core `input.rs`): ←→ Home/End, Backspace/Delete, Ctrl+U temizle, bracketed paste (satır sonları kırpılır, çok satır tek satıra birleşir: `ℹ 2 satır birleştirildi`), tık imleci `x - rect.x + scroll` sütununa koyar. Maskeli tür sabit 8 `*` + `(N karakter)`. |
| `Radio` / `Checkbox` | `(•)`/`( )`, `[x]`/`[ ]` | Space/tık; grupta ↑↓ ya da ←→. |
| `Select` | `[ Değer ▾]` | Enter/Space/tık açar (katman 1 açılır liste), harf yazınca süzer, Enter seçer, Esc kapatır. |
| `Collapsible` | `▸/▾ Gelişmiş seçenekler (n) — k değişti` | Enter/Space/tık. |
| `ProgressBar` | `███░░░  n / N` + metin | Renk gerekmez. |
| `BeforeAfter` | `ÖNCE :`/`SONRA:` hizalı, sarmalı; uyarı satırları | Tekerlekle kayar; taşarsa `… devamı: Enter`. |
| `EmptyState` | 1–3 cümle + 0–2 satır içi düğme | Her liste boşken ZORUNLU; boş çerçeve bırakılmaz. |
| `Rule` | `── Başlık ───…` 80'e tamamlanır | — |
| `MessageLine` | satır 22 | §3.0 kuralları; `Status { text, level, at }` (mevcut `Status` genişler: Info/Success/Warn/Error). |
| `Modal` | ortalanmış kutu, arka plan DIM | Katman 2; odak hapsi; Esc güvenli düğme; dışarı tık yok sayılır. |

### 5.2 Odak modeli

Odak bölgeleri: **içerik** (ekranın alanları/listeleri, ekran yönetir) → **düğme çubuğu** (shell yönetir).
Tab içerikte sonraki alana gider; son alandan sonra düğme çubuğuna geçer; son düğmeden sonra içeriğin ilk
alanına döner. Shift+Tab tersi. Ekran açıldığında odak: formlarda ilk boş/hatalı alan, listelerde liste, aksi
halde birincil düğme.

### 5.3 Tuş sözleşmesi (her ekranda aynı)

| Tuş | Anlam |
|---|---|
| ↑ ↓ | Hareket (liste, seçenek grubu, form alanları) |
| ← → | Sekme / seçenek / düğme çubuğunda gezinme; metin alanında imleç |
| Enter | Odaktakini etkinleştir: düğmeye bas, satırı aç, formda sonraki alan; içerik eylemi yoksa birincil düğme |
| Esc | Geri / Vazgeç (pencerede güvenli düğme). U1'de etkisiz (nedeni yazılır). Aramada önce aramayı temizler. |
| Tab / Shift+Tab | Sonraki / önceki alan veya düğme |
| Space | İşaretle (onay kutusu, tek seçim, liste satırı) |
| PgUp/PgDn, Home/End | Sayfa / baş / son |
| `/` | Arama alanına git (aramalı ekranlarda) |
| F1, `?` | Yardım (`?` metin alanı dışında) |
| Ctrl+C | Çıkış akışı (onaylı); ikinci Ctrl+C uygulama sürerken zorla çıkar |
| Ctrl+S | Kaydet (Kaydet düğmesi olan ekranlarda) |
| Harf / Alt+harf | Düğmede yazan kısayol (§3.0 tablosu) |
| 1–6, Q | Yalnız M (Q K1'de de) |

Eski davranış değişiklikleri: `q` artık "geri" değildir; `a/n` (tümü/hiçbiri) → `+`/`-`; `e` (JSON) → `J`;
`R` (rollback) → `R` (aynı); `A` (uygula) → `A` (aynı).

### 5.4 Fare

- `EnableMouseCapture` + `EnableBracketedPaste` raw mod ile açılır; `DisableMouseCapture` +
  `DisableBracketedPaste` **dört yolda** gönderilir: normal çıkış, `restore_terminal()`, panic hook, SIGTERM/
  SIGHUP (hepsi zaten `restore_terminal()`'den geçer; tek yere eklenir). `--no-mouse` (tui alt komutu bayrağı)
  ya da `CFDNS_NO_MOUSE=1` fareyi kapatır.
- **HitMap** (`hit.rs`): `Vec<Hit { rect, layer, target, enabled }>`, her `draw` başında temizlenir. Katmanlar:
  0 ekran, 1 açılır liste, 2 pencere. Tıklama yalnız **en üst dolu katmanda**, sondan başa aranır. Pencere
  açıkken alt katman ölüdür; pencere dışı tık yok sayılır.
- **Hedefler** (`HitTarget`): `Button(ButtonId)`, `Row{list, index}`, `Check{list, index}`, `Tab{group, index}`,
  `Field(FieldId)`, `Option{group, index}`, `Toggle(FieldId)`, `Crumb(usize)`, `TopAccount`, `Scroll(ScrollId)`.
  `ButtonId/FieldId/ListId/ScrollId` = `&'static str` sarmalayıcıları (ekranlar Core'u düzenlemeden kendi
  kimliklerini tanımlar).
- **Basma semantiği:** `Button`, `Crumb`, `TopAccount`, M öğeleri: `Down(Left)` görsel "basılı" işaretler,
  `Up(Left)` **aynı hedef** üstündeyse eylem; başka yerde bırakılırsa iptal. `Row/Check/Tab/Field/Option/Toggle`:
  `Down(Left)` anında. Odaklı satıra ikinci `Down` (arada başka tuş/fare olayı yoksa) = `Activate` (zaman ölçümü
  yok). Sağ tık, orta tık, sürükleme, `Moved` yok sayılır (yeniden çizim tetiklemez).
- **Tekerlek:** imlecin altındaki `Scroll`/liste bölgesini, yoksa odaktaki listeyi 3 satır kaydırır; seçimi
  değiştirmez; odak görünür alan dışına düşerse en yakın görünür satıra çekilir.
- **Değiştiren eylemler:** fare yalnızca O1 penceresini **açar**; onay yine "evet" yazmayı gerektirir.
- **Metin kopyalama:** fare yakalaması terminal seçimini engeller; Y1 ve U2'de `Metin kopyalamak için Shift
  tuşuna basılı tutarak fareyle seçin.` yazar.

### 5.5 Renk ve simgeler

- Ön/arka plan terminal varsayılanı (`Color::Reset`); arka plan rengi asla sabitlenmez. Odak `REVERSED`
  (+ `BOLD` düğmelerde). İkincil metin `DIM`; temel bilgi asla yalnız `DIM` değildir. `DarkGray/Gray`
  kullanılmaz. Yalnız 16 temel renk.
- **Renk hiçbir zaman tek bilgi taşıyıcı değildir** (her durum simge + metin):

| Durum | Simge | Metin örneği | Stil |
|---|---|---|---|
| Eklenecek / başarılı | `+` / `✓` | `+ Eklenecek`, `✓ bağlı` | Green |
| Güncellenecek | `~` | `~ Güncellenecek` | Cyan |
| Silinecek / hata | `-` / `✗` | `- SİLİNECEK`, `✗ Hata` | Red + BOLD |
| Çakışma (elle bakılmalı) | `!` | `! Çakışma` | Magenta + BOLD |
| Uyarı | `⚠` | `⚠ etiket kaybı` | Magenta + BOLD |
| Zaten doğru / atlandı | `=` / `·` | `= Zaten doğru`, `· Atlandı` | DIM |
| Belirsiz | `?` | `? belirsiz` | Magenta |
| Geri alma | `↺` | `↺ GERİ ALMA` | REVERSED |
| Bilgi | `ℹ` / `•` | — | varsayılan |
| Kalıcı uyarı şeridi / DEĞİŞİKLİK MODU | — | — | REVERSED + BOLD |

- Sarı kullanılmaz (açık temada okunmaz). `NO_COLOR` ayarlıysa yalnız BOLD/REVERSED/DIM.
- **ASCII yedeği** (`CFDNS_ASCII=1` ya da `LANG/LC_ALL/LC_CTYPE` içinde `UTF-8` yoksa): `✓→OK ✗→X ⚠→! ▶→> ▸→>
  ▾→v ●→* ↺→<- █→# ░→. ·→. ℹ→i …→... ›→> ─→- │→| ┌┐└┘→+`. Türkçe harfler değişmez. Simgeler tek yerden
  (`theme::Glyphs`) gelir; ⚠ VS16'sız; emoji yok.

### 5.6 Sözlük (ekranda kullanılan karşılıklar — tüm metinler buna uyar)

| Teknik | Ekranda |
|---|---|
| profile | Cloudflare hesabı / hesap ("hesap adı = kendi verdiğiniz kısa ad") |
| account / account_id | Cloudflare hesabı (account) / Account ID (yalnız Gelişmiş, H2) |
| token, token_env | API anahtarı (token), ortam değişkeni |
| zone | alan adı (domain) |
| record | DNS kaydı |
| `@` | alan adının kendisi |
| job | iş tanımı / iş |
| condition, quantifier any/all/none | koşul; en az biri / hepsi / hiçbiri |
| match any/exact/prefix/contains/regex | fark etmez / tam olarak / … ile başlar / … içerir / düzenli ifade (regex) |
| upsert / replace / delete | kaydı bu değere getir (yoksa ekle) / değeri değiştir / kayıtları sil |
| select | hangi mevcut kayıtlar? |
| on_missing create/skip | kayıt yoksa: ekle / dokunma (atla) |
| on_duplicates conflict/collapse/update_all | birden fazlaysa: çakışma say, dokunma / ilkini güncelle, diğerlerini SİL / hepsini güncelle |
| proxied | Proxy (turuncu bulut): değiştirme / açık / kapalı |
| plan / dry-run | önizleme (hiçbir şey değişmez) |
| apply | uygula |
| Create/Update/Delete/NoChange/Skip/Conflict/Error | eklenecek / güncellenecek / SİLİNECEK / zaten doğru / atlandı / çakışma — elle bakılmalı / hata |
| run, run_id | işlem, işlem no (run ID) |
| journal, intent/done/failed | günlük; başlatıldı / tamamlandı / başarısız |
| rollback | geri al |
| drift | önizlemeden/işlemden sonra elle değiştirilmiş (çakışma) |
| uncertain | belirsiz (sonucu kaydedilememiş) |
| pending | bekliyor (kurulumu bitmemiş) |

---

## 6. Kapsam izlenebilirliği

### 6.1 Yetenekler (CLI ve TUI) → ekran / düğme

"Son durum": final doğrulama (2026-12-11; 80x24 tmux + sahte API ile uçtan uca, birim testleri).
Parantez içindekiler kullanılabilirlik testlerinden sonra yapılan düzeltmelerdir.

| # | Yetenek | Ekran | Düğme / eylem | Bugünkü karşılık | Son durum |
|---|---|---|---|---|---|
| 1 | Hesap ekleme: token ortam değişkeni adı | K3 | `(•) Ortam değişkeninden` + "Ortam değişkeninin adı" | TUI `a` formu; `profiles add --token-env` | ✓ (seçenek grubu tek Tab durağı; seçenekteyken yazılanlar alana gider, kısayol tetiklemez; yönerge değişken tanımlıysa "Hazır", değilse adım adım) |
| 2 | Hesap ekleme: token (maskeli) | K3 | `( ) Token'ı buraya yapıştıracağım` → `[ ******** ]` | TUI maskeli alan; `--token-stdin` | ✓ |
| 3 | Hesap ekleme: Account ID, açıklama | K3 Gelişmiş | alanlar | `--account-id`, `--description` | ✓ |
| 4 | Hesap güncelleme (üzerine yaz) | H1 → K3 düzenle | `[ Düzenle (E) ]` | `profiles add --force` | ✓ |
| 5 | Hesap doğrulama (account-owned dahil) | K4, H1, W-SECICI (otomatik) | `[ Test et (T) ]`, `[ Bu hesabı kullan ]` | TUI `v`/Enter; `profiles verify` (`verify_with_account`) | ✓ ("Account ID ile doğrulandı" yalnız hesap token'ı uç noktası başarılıysa) |
| 6 | Hesap listesi (profiller) | H1 | — | TUI Profiller; `profiles list` | ✓ |
| 7 | Token'ın eriştiği hesaplar | H2 | `[ Erişilen hesaplar… ]`, `[ Bu kimliği kaydet ]` | `accounts` | ✓ (hata satırı sarılır, Türkçe, nedene göre ne yapılacağı) |
| 8 | Alan adı listesi | D1 | MX kutusu kapalı | `zones` | ✓ |
| 9 | Alan adı + MX | D1 | `[x] E-posta sunucusunu (MX) göster` | `zones --mx` | ✓ (MX dağılımı ayrı satırda, sığmayan "… +N diğer") |
| 10 | Alan adı listesinde account_id | D1 | `[ Gelişmiş: Account ID ▸ ]` | `zones --account-id` | ✓ |
| 11 | Kayıt arama: tip, isim, glob, içerik | D2 | form + `[ Ara ]` | `records -t --name --zones --content-contains` | ✓ |
| 12 | Kayıt arama account_id, JSON | D2 | Gelişmiş, `[ JSON kaydet… (J) ]` | `records --account-id --json` | ✓ |
| 13 | Hazır iş yükleme | I1, `--job` | listeden seçim, `[ Başka dosya aç… ]` | TUI Job ekranı | ✓ (W-DOSYA: klasör girilince içindeki .toml'lar ↓/tık ile seçilir) |
| 14 | Örnek (yorumlu) iş dosyası | I1 | `[ Örnek dosya yaz… ]` | `job new --out [--force]` | ✓ |
| 15 | Yeni iş oluşturma | M-1 → S1…S5; I1 `[ Yeni ]`; D1/D2 kısa yolları | sihirbaz, 6 şablon | TUI `n` | ✓ |
| 16 | İş düzenleme | I1 `[ Düzenle ]`, P1 `[ İşi düzenle ]` → S5 | bölüm `[ Düzenle ]` | TUI `e` | ✓ |
| 17 | `name`, `description` | S5 | alanlar | form | ✓ (DMARC açıklaması MX/politika değişince, elle değiştirilmediyse yenilenir) |
| 18 | `account` | S2 / S5 `[ Değiştir ]`, W-UYUSMAZ | seçici | form / profil | ✓ |
| 19 | `account_id` | S5 Gelişmiş (+ H2 seçici) | alan, `[ Listeden seç… ]` | form | ✓ (yer tutucu hesaba göre: "boş = hesabınki" / "boş = tüm hesaplar" + açıklama) |
| 20 | `zones.include/exclude/active_only` | S2 | alanlar + kutu | form | ✓ |
| 21 | Birden fazla koşul | S3 | `[ + Koşul ekle (N) ]`, `[ Düzenle ]`, `[ Sil ]` | form listesi | ✓ (boş listede "→ Şimdi: [ + Koşul ekle ]") |
| 22 | Koşul `type`, `name` | S3e | açılır liste + alan | form | ✓ |
| 23 | Koşul mode any/exact/prefix/contains/regex + value | S3e | tek seçim + alan | form | ✓ (regex hatasının Türkçe nedeni "Anlamı" satırında) |
| 24 | Koşul `case_sensitive` | S3e | onay kutusu | form | ✓ |
| 25 | Koşul quantifier any/all/none | S3e | "Kaç kayıt uymalı?" | form | ✓ |
| 26 | Birden fazla aksiyon + sıra | S4 | `[ + Değişiklik ekle ]`, `[ ↑ Yukarı ]`, `[ ↓ Aşağı ]`, `[ Sil ]` | form listesi | ✓ (boş listede "→ Şimdi: [ + Değişiklik ekle ]", ipucu "Enter değişiklik ekle") |
| 27 | Aksiyon upsert/replace/delete | S4e | "Ne yapılsın?" | form | ✓ |
| 28 | Aksiyon `type`, `name` (replace/delete'te opsiyonel) | S4e | alan + `[x] Tüm adlarda` | form | ✓ |
| 29 | Aksiyon `content` (`{zone}`) | S4e, S4 hızlı alanı | "Yeni değer" + hazır DMARC düğmeleri | form | ✓ |
| 30 | Aksiyon `select` (mode/value/case) | S4e | "Hangi mevcut kayıtlar?" + Gelişmiş harf kutusu | form | ✓ |
| 31 | `on_missing`, `on_duplicates` | S4e Gelişmiş | tek seçimler | form | ✓ ("kayıt yoksa yeni eklenir" / "kayıt yoksa dokunulmaz" açıkça) |
| 32 | `ttl`, `proxied`, `priority`, `comment` | S4e Gelişmiş | alanlar | form | ✓ (TTL boş = "değişmez"; yeni kayıtta otomatik) |
| 33 | Kaydetme | S5, W-DOSYA, W-KAYIT | `[ Kaydet (S) ]`, `[ Farklı kaydet… ]`, Ctrl+S | TUI `s` | ✓ (W-DOSYA gerçek klasörü gösterir; jobs/ dışıysa "listede görünmez") |
| 34 | Önizleme (plan) | S5/I1 `[ Önizle (P) ]` → P0 → P1 | — | TUI `p`; `plan` | ✓ |
| 35 | Filtre: değişiklikler / çakışma+hata / hepsi / alan adları | P1 sekmeleri | tık, ←→ | Tab filtre; `plan --all` | ✓ (liste kırpılınca "↓ N satır daha"; panel kısa ise liste büyür) |
| 36 | Arama | P1 `[ Ara… ]`/`/` | satır içi alan | `/` | ✓ |
| 37 | Tek tek seçim / tümü / hiçbiri | P1, P2 | Space, kutuya tık, `[ Görünenleri seç (+) ]`, `[ Hiçbirini seçme (-) ]` | Space/a/n; `apply --only` | ✓ |
| 38 | Ayrıntı (önce/sonra) | P1 paneli (her zaman), P2 | Enter, ikinci tık, `[ Ayrıntı (D) ]`, `[ Teknik (JSON) ]` | Enter detay | ✓ (U2 satır ayrıntısı ÖNCE/SONRA tam değer, Türkçe neden) |
| 39 | Kayıp etiket uyarısı | P1, P2, O1 | `⚠ etiket kaybı`, `⚠ n uyarı` | (yeni) | ✓ (geri almada uyarı değil bilgi: "Geri alınca şu an olan … kalkacak"; G2'de de) |
| 40 | Planı JSON dışa aktarma | P1/R1 → W-DOSYA | `[ JSON… (J) ]` | TUI `e`; `plan --json/--out` | ✓ |
| 41 | Uygulama ("evet") | O1 | "evet" + `[ Uygula ]` | TUI `A` + ConfirmApply; `apply` | ✓ |
| 42 | İptal edilebilir uygulama, güvenli iptal | U1 → W-DURDUR | `[ Güvenli durdur ]` → `[ Durdur ]` / `[ Durdur ve programdan çık ]` | `cancel_apply_and_quit` + yeni "çıkmadan durdur" | ✓ (W-DURDUR varsayılan odak [ Durdur ], Esc = Devam etsin; bitince pencere kendiliğinden kapanır; X0'da ilk Ctrl+C güvenli durdurur) |
| 43 | Sonuç özeti | U2 | özet, liste, işlem no, klasör | Apply ekranı BİTTİ | ✓ (durdurulduysa "→ Şimdi: kalanlar için [ Tekrar önizle ]") |
| 44 | Geçmiş (runs) | G1 İşlemler | M-5 | TUI `r`; `runs` | ✓ (durdurulan işlem "■ durduruldu", başlatılmayanlar "başarısız" sayılmaz) |
| 45 | Geçmiş ayrıntısı (değişiklikler) | G2 | `[ Ayrıntı (D) ]`, ham günlük kutusu | Runs → Enter; `log --run` | ✓ ("Bu iş:" cümlesi + etiket kaybı satırı; Teknik (JSON) girintili) |
| 46 | Tüm değişiklik günlüğü | G1 sekmesi | `[ 50 daha ]` | `log -n` | ✓ |
| 47 | Geri alma (rollback) | G1/G2/U2 → G3 → P0 → R1 → O1 → U1 → U2 | `[ Geri al… (R) ]` | TUI `R`; `rollback` | ✓ (R1 özeti seçilmeyen '? belirsiz' kalemleri söyler; iç adlar "geri alma: <iş>") |
| 48 | Geri almada hesap seçimi | G3 | "Kullanılacak hesap" | `rollback --profile` | ✓ |
| 49 | Yarım run uyarısı | M son işlem, G1 `⚠ yarım kaldı`, G3 blok, R1 `? belirsiz` | — | `finished_at.is_none()` uyarısı | ✓ |
| 50 | Yardım | Y1, F1/`?`, M `[ Yardım ]` | sekmeler | `?`/F1 | ✓ |
| 51 | Başlangıç seçenekleri `--job`, `--profile`, `--config` | I1 (iş seçili), hesap seçili; Y1 Ayarlar | — | `TuiOptions` | ✓ |
| 52 | `apply --yes` | **Bilinçli olarak yok**: TUI her zaman "evet" ister. CLI'de kalır. | — | — | — (bilinçli) |

### 6.2 Korunan güvenlik davranışları → nerede

| Davranış (bugün) | Yeni tasarımda | Modül (harf = §3 bölümü) |
|---|---|---|
| Kaydedilmemiş değişiklik uyarısı (`has_unsaved`) | W-KAYIT: sihirbaz Vazgeç/S1 Esc, Ana menüye dönüş, I1'de başka iş, Ctrl+C/Q; üst çubukta `*`, I1'de `●` | Core (+B `unsaved()`) |
| Apply sırasında çıkış onayı (`request_quit`) | W-UYGCIKIS; ikinci Ctrl+C `force_quit` + `APPLY_CANCELLED`. X0'da (pencere çizilemez) ilk Ctrl+C doğrudan güvenli durdurma + çıkış, ekranda "Durduruluyor…". `APPLY_CANCELLED` yalnız çıkış nedeniyle kesilen uygulamada (uygulama içi [ Durdur ] sonraki kapanışı 130 yapmaz) | Core |
| SIGTERM/SIGHUP terminal geri yükleme (`TermSignals`, `on_terminate_signal`) | Aynen; `restore_terminal()` ayrıca fare/paste kapatır | Core |
| Panic hook (`TerminalGuard`, `IN_UI`) | Aynen; fare/paste kapatma `restore_terminal()` içinde | Core |
| `CFDNS_API_BASE` uyarısı (`api_base_override`) | Kalıcı şerit (her ekran; ≥2 uyarıda da ilk uyarı metni görünür, "↺ GERİ ALMA" bilgisi sayılmaz, Shift+Tab ile de ulaşılır), O1 satırı, Y1 Ayarlar | Core (+C O1) |
| Hesap / job account uyuşmazlığı (`effective_job`) | Şerit, I1 paneli, S5 Hesap satırı, W-UYUSMAZ, O1 satırı. Önizlemeden sonra hesap değişirse (`plan_stale`) P1 şeridi + [ Uygula ] kapalı, O1 kırmızı satır + [ Uygula ] kapalı, `start_apply` reddeder; O1 hesap/Account ID önizlemenin hesabından | Core şerit, B, C |
| Geç progress olaylarını yok sayma (`gen`, `Applied` sonrası `ItemApplied`) | Aynen `App::on_bg`; yeni sorgular (H2/D1/D2/S2) da `gen` kullanır | Core |
| Aktif olmayan token uyarısı (`is_active_status`) | Üst çubuk `⚠ etkin değil`, şerit, H1, K4, O1, S5 öncesi W-SOR | Core, A, C |
| "evet" onayı (`confirm_ok`) | O1 | C |
| Uygulama sırasında geri gidememe | U1 `blocks_back` | C |
| Tarama iptali (`cancel_task`) | P0 `[ Durdur ]`, D1 MX, D2 tarama | C, A |
| Var olan dosyanın üzerine yazmama (`save_job`, `export_plan`) | W-DOSYA kuralı | Core |
| Token gizliliği (`Debug` maskeleri, `to_profile` hata metinleri) | K3 sabit 8 yıldız, H1 "(gizli)", `mask_secrets()` W-HATA, form kayıttan sonra temizlenir | Core, A |
| Ayar dosyası düz metin uyarısı (`insecure_plaintext_warning`) | Açılışta mesaj satırı (kalıcı ⚠), metin Türkçe | Core |
| Status süresi (`STATUS_TTL`) | Bilgi/başarı 8 sn; uyarı/hata kalıcı. Ekran değişince önceki ekranın bilgi mesajı silinir; uzun mesaj iki satıra sarılır (kesilmez) | Core |

---

## 7. Mimari

> Bu bölüm kodda gerçekten var olan dosya adlarını ve imzaları anlatır. İlk taslağa göre arayüze yapılan
> **ekler** (geriye uyumlu) §7.4'te `[EK]` ile işaretlidir. "Core": çerçeve, olay dağıtımı, uygulama
> durumu ve ortak bileşenler; A–D: §3'teki ekran bölümleri.

### 7.1 Bağımlılıklar

**Yeni bağımlılık eklenmez** (ratatui/crossterm/tokio/futures/regex/globset/serde_json yeterli;
Levenshtein `text/mod.rs`'te el yazımı).

### 7.2 Kütüphane taşıması: `src/query.rs`

`main.rs`'ten taşındı; CLI çıktısı birebir aynı (CLI bu fonksiyonları çağırır, durum satırını kendisi yazar):

```rust
pub const JOB_TEMPLATE: &str;   // cfdns job new / TUI "Örnek dosya yaz"
pub async fn for_each_zone<T, F, Fut>(zones: &[Zone], concurrency: usize, f: F,
    on_progress: impl FnMut(usize, usize)) -> Vec<T>
    where F: Fn(Zone) -> Fut, Fut: Future<Output = T>;
pub async fn list_zones_sorted(client: &CfClient, account_id: Option<&str>) -> CfResult<Vec<Zone>>;
pub struct ZoneMx { pub zone: Zone, pub mx: Result<Vec<DnsRecord>, String> }   // mx sıralı
pub async fn zones_mx(client: &CfClient, zones: &[Zone], concurrency: usize,
    on_progress: impl FnMut(usize, usize)) -> Vec<ZoneMx>;
pub fn mx_display(recs: &[DnsRecord]) -> String;          // "10 a.b, 20 c.d" / "-"
pub fn account_label(z: &Zone) -> String;
#[derive(Default, Clone, PartialEq, Eq)]
pub struct RecordSearch { pub record_type: String, pub name: Option<String>,
    pub zones: Option<String>, pub content_contains: Option<String>, pub account_id: Option<String> }
pub struct RecordSearchResult { pub found: Vec<(String, DnsRecord)>, pub errors: Vec<String>,
    pub zones_scanned: usize }   // + fn zones_with_records(&self) -> usize
pub async fn search_records(client: &CfClient, q: &RecordSearch, concurrency: usize,
    on_progress: impl FnMut(usize, usize)) -> CfResult<RecordSearchResult>;
pub async fn search_zones(client, q) -> CfResult<Vec<Zone>>;                 // [EK] CLI adımı
pub async fn search_records_in(client, q, zones, concurrency, on_progress) -> RecordSearchResult; // [EK]
pub fn records_json(r: &RecordSearchResult) -> serde_json::Value;   // CLI --json ile aynı
pub fn record_content_display(r: &DnsRecord) -> String;
```

`lib.rs`'e `pub mod query;` eklendi. Motor dosyalarına dokunulmadı. `main.rs`: `tui --no-mouse` bayrağı
(`tui::set_no_mouse(true)`); `TuiOptions` ve `tui::run` imzası DEĞİŞMEDİ.

### 7.3 Modül yapısı (sütun: Core ya da §3 bölümü)

```
src/query.rs                         Core   okuma sorguları + JOB_TEMPLATE (§7.2)
src/main.rs                          Core   query.rs'i kullanır; tui --no-mouse
src/lib.rs                           Core   pub mod query
src/tui/mod.rs                       Core   run(), TuiOptions, apply_was_cancelled, set_no_mouse,
                                            mouse_wanted, terminal/sinyal/panic hook, fare+paste aç/kapa
src/tui/shell.rs                     Core   Tui { app, stack, modal, hits, focus }, çerçeve çizimi,
                                            olay dağıtımı, global tuşlar, fare, X0 (draw_small)
src/tui/app.rs                       Core   App, BgMsg, QueryKind/QueryResult, ScanState, ApplyState,
                                            Status/StatusLevel, VerifyState, LoadedJob, ZoneCache,
                                            MxCache, effective_job, auth_source, job_dirs,
                                            scan_job_files, rollback_job, slug
src/tui/action.rs                    Core   Action, Nav, ModalResult, Target, WizardStart, TemplateId,
                                            Prefill, RecordsPrefill, ScanPurpose, ModalKind, AskSpec,
                                            FileSpec, FilePurpose, ErrorSpec, ListSpec, keymap()
src/tui/screen.rs                    Core   Screen, Modal, ScreenId, WizStep, Safety, StepLine, ButtonSpec
src/tui/hit.rs                       Core   HitMap, Hit, HitTarget, ButtonId/FieldId/ListId/ScrollId
src/tui/theme.rs                     Core   Theme, Glyphs (UNICODE/ASCII), detect_ascii,
                                            detect_no_color, asciify_buffer
src/tui/input.rs                     Core   TextInput (+paste, click_at, MASK sabit 8 yıldız),
                                            FormEvent, is_ctrl, sanitize_paste
src/tui/widgets/{mod,button_bar,check_list,tabs,field,radio,select,collapsible,
                 progress,before_after,empty,rule,message,modal_frame}.rs      Core
src/tui/text/mod.rs                  Core   first_line, truncate, pad, ek_i, with_ek_i, fmt_time_tr(_at),
                                            fmt_datetime_tr, fold_tr, levenshtein, mask_secrets,
                                            kind_label_tr, kind_glyph, short_name, item_record,
                                            wrapped_line_count, wrap_text
src/tui/screens/mod.rs               Core   make_screen(Target) / make_modal(ModalKind)
src/tui/screens/menu.rs              Core   M
src/tui/screens/help.rs              Core   Y1 altyapısı + HelpTab, HelpPage, settings_text
src/tui/modals/mod.rs                Core   Dialog, DialogButton, theme_of, LAYER
src/tui/modals/{ask,unsaved,quit,apply_quit,file,error,list}.rs                 Core
src/tui/testkit.rs                   Core   (cfg(test)) test yardımcıları + ProbeScreen (§8)

src/tui/screens/onboarding.rs        A      K1, K2, K4
src/tui/screens/account_form.rs      A      K3 + ProfileForm (forms.rs'ten taşındı)
src/tui/screens/accounts.rs          A      H1, H2, W-SECICI
src/tui/screens/zones.rs             A      D1
src/tui/screens/records.rs           A      D2
src/tui/text/accounts_text.rs        A      auth_source_tr, verify_state_tr, cf_error_tr

src/tui/screens/jobs.rs              B      I1
src/tui/screens/wizard/{mod,s1_template,s2_zones,s3_conditions,s4_actions,
                        s5_summary,cond_form,action_form}.rs                  B
src/tui/screens/mismatch.rs          B      W-UYUSMAZ
src/tui/draft.rs                     B      JobDraft (forms.rs JobForm'dan; git mv)
src/tui/templates.rs                 B      6 şablon (ALL, title) + hızlı alan bağları
src/tui/text/job_text.rs             B      §4.5, §4.6

src/tui/plan_view.rs                 C      PlanView (+ rollback belirsiz seçim kaldırma, görünür-seçim)
src/tui/screens/scan.rs              C      P0
src/tui/screens/preview.rs           C      P1 / R1
src/tui/screens/detail.rs            C      P2
src/tui/screens/confirm.rs           C      O1
src/tui/screens/applying.rs          C      U1 + W-DURDUR (stop_modal)
src/tui/screens/result.rs            C      U2
src/tui/text/plan_text.rs            C      §4.7, conflict_explanation_tr, result_reason_tr,
                                            zone_detail_tr, nearest_mx (+ zone_detail_raw taşındı)

src/tui/screens/history.rs           D      G1 (iki sekme)
src/tui/screens/run_detail.rs        D      G2
src/tui/screens/rollback.rs          D      G3
src/tui/text/journal_text.rs         D      merge_intent_outcome, phase_tr, entry_record (taşındı)
src/tui/text/help_texts.rs           D      page(ScreenId) -> HelpPage, tab(HelpTab) -> &'static str
README.md (## TUI bölümü)            D      kullanıcı belgesi
```

Yeni alt modüller ilgili ekranın kendi klasörü/dosyası içinde açılır (örn. `screens/wizard/`;
`screens/accounts.rs` içinde `mod`).

### 7.4 Core arayüzü (gerçek imzalar)

```rust
// ---------------------------------------------------------------- screen.rs
pub enum ScreenId { Small, Menu, Welcome, TokenGuide, AccountForm, VerifyResult, Accounts,
    AccountPicker, CfAccounts, Zones, Records, Jobs, Wizard(WizStep), Scan, Preview, Detail,
    ConfirmApply, Applying, Result, History, RunDetail, Help }
impl ScreenId { pub const ALL: [ScreenId; 28]; pub fn same_screen(self, o: ScreenId) -> bool }  // [EK]
pub enum WizStep { Template, Zones, Conditions, CondForm, Actions, ActionForm, Summary }

pub enum Safety { NoChange, NoChangeShort, Custom(String), Changes }   // + fn text()
pub struct StepLine { pub location: String, pub safety: Safety, pub rollback: bool,
                      pub crumbs: Vec<(String, Target)> }
impl StepLine { new(loc, safety), from_menu(loc, safety) /* "Ana menü ›" kırıntısı */,
                with_crumb(text, target), rollback(bool) }                         // [EK] kurucular
pub struct ButtonSpec { pub id: ButtonId, pub label: String, pub key: Option<char>,
    pub enabled: bool, pub disabled_reason: String, pub primary: bool, pub danger: bool }
impl ButtonSpec { new(id: &'static str, label), key(c), primary(), danger(),
                  enabled_if(ok, reason), text() /* "Önizle (P)" */ }               // [EK] kurucular

pub trait Screen {
    fn id(&self) -> ScreenId;
    fn step(&self, app: &App) -> StepLine;                       // satır 2
    fn info(&self, app: &App) -> [String; 2];                    // satır 3–4 (shell 1. satıra "ℹ " ekler;
                                                                 //  2. satır tam metin: "→ Şimdi: …")
    fn warnings(&self, _app: &App) -> Vec<String> { vec![] }     // şerit (simgesiz ise shell "⚠ " ekler)
    fn buttons(&self, app: &App) -> Vec<ButtonSpec>;             // satır 23
    fn idle_message(&self, _app: &App) -> Option<String> { None }// satır 22 (shell "• " ekler)
    fn key_hint(&self, _app: &App) -> Option<String> { None }    // satır 24
    fn focus_in_text(&self) -> bool { false }
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap); // satır 6–21
    fn on_action(&mut self, act: &Action, app: &mut App) -> Nav;
    fn on_show(&mut self, _app: &mut App) -> Nav { Nav::Stay }   // [EK] tepeye her gelişte
    fn on_bg(&mut self, _msg: &BgMsg, _app: &mut App) -> Nav { Nav::Stay }
    fn unsaved(&self, _app: &App) -> Option<String> { None }
    fn commit_draft(&mut self, _app: &mut App) {}                // [EK] W-KAYIT "Kaydet" öncesi
    fn blocks_back(&self, _app: &App) -> Option<String> { None }
}
pub trait Modal {
    fn id(&self) -> &'static str;                                // [EK] ModalAnswer.modal
    fn render(&mut self, f: &mut Frame, area: Rect, app: &App, hits: &mut HitMap); // katman 2
    fn on_action(&mut self, act: &Action, app: &mut App) -> ModalResult;
    fn focus_in_text(&self) -> bool { false }
}

// ---------------------------------------------------------------- action.rs
pub enum Action { Up, Down, Left, Right, PageUp, PageDown, Home, End,
    Activate, Back, Toggle, FocusNext, FocusPrev, FocusEnter { from_end: bool },
    Input(KeyEvent), Paste(String), Press(ButtonId), Click { target: HitTarget, repeat: bool },
    Scroll { target: Option<ScrollId>, lines: i16 },
    ModalAnswer { modal: &'static str, button: ButtonId }, Tick }
pub enum Nav { Stay, Ignored, Push(Target), Replace(Target), Pop, PopTo(ScreenId), Home,
               Modal(ModalKind), Quit }
pub enum ModalResult { Stay, Close, Answer(ButtonId), CloseThen(Nav) /* kontrolsüz */ }
pub enum Target { Menu, Welcome, TokenGuide,
    AccountForm { edit: Option<String>, onboarding: bool },
    VerifyResult { profile: String, onboarding: bool },
    Accounts, AccountPicker { then: Box<Target> }, CfAccounts { pick_for_job: bool },
    Zones, Records { prefill: RecordsPrefill }, Jobs { select: Option<PathBuf> },
    Wizard(WizardStart), Scan(ScanPurpose), Preview, Detail { item: usize }, ConfirmApply,
    Applying, Result, History { select_run: Option<String>, log_tab: bool },
    RunDetail { run_id: String }, Help { for_screen: ScreenId } }
impl Target { pub fn screen_id(&self) -> ScreenId; pub fn needs_account(&self) -> bool } // [EK]
pub enum WizardStart { New { template: TemplateId, prefill: Prefill }, EditLoaded, CopyLoaded }
pub enum TemplateId { Dmarc, Spf, Mx, ARecord, Delete, Blank }
pub struct Prefill { pub dmarc_mx: Option<String>, pub condition: Option<Condition> }  // Default
pub struct RecordsPrefill { pub zones: Option<String> }                             // Default
pub enum ScanPurpose { Plan, Rollback }
pub enum ModalKind { Ask(AskSpec), Unsaved { job: String, then: Box<Nav> }, Quit, ApplyQuit,
    File(FileSpec), Error(ErrorSpec), List(ListSpec),
    Mismatch { job_account: String, selected: String, then: Box<Nav> },   // B kurar
    StopApply,                                                              // C kurar
    RollbackStart { run_id: String } }                                      // D kurar
pub struct AskSpec { pub id: &'static str, pub title: String, pub lines: Vec<String>,
    pub safe: (ButtonId, String), pub danger: (ButtonId, String) }
pub enum FilePurpose { SaveJob, ExportPlan, ExportJson(serde_json::Value), ExampleJob, OpenJob }
pub struct FileSpec { pub purpose: FilePurpose, pub suggested: String, pub then: Option<Box<Nav>> }
pub struct ErrorSpec { pub title: String, pub message: String, pub what_now: String,
    pub nothing_changed: bool, pub detail: Option<String>, pub retry: bool,
    pub close_then: Option<Box<Nav>> }
pub struct ListSpec { pub title: String, pub items: Vec<String> }
pub fn keymap(k: &KeyEvent, in_text: bool) -> Option<Action>;   // sabit tuş sözleşmesi (§5.3)

// ---------------------------------------------------------------- hit.rs
pub struct ButtonId(pub &'static str); pub struct FieldId(pub &'static str);
pub struct ListId(pub &'static str);   pub struct ScrollId(pub &'static str);
pub enum HitTarget { Button(ButtonId), Inline(ButtonId) /* [EK] satır içi düğme / menü öğesi */,
    Row { list: ListId, index: usize }, Check { list: ListId, index: usize },
    Tab { group: ListId, index: usize }, Field(FieldId), Option { group: FieldId, index: usize },
    Toggle(FieldId), Crumb(usize), TopAccount, Scroll(ScrollId) }
impl HitMap { clear, add(rect, layer, t), add_disabled, push(rect, layer, t, enabled),
              hit_test(x, y) -> Option<&Hit> /* yalnız en üst dolu katman */, find(&t),
              buttons(layer), top_layer(), iter(), len(), is_empty() }
```

**Pencere sonuçları:** `Answer(b)` → pencere kapanır, tepe ekrana `Action::ModalAnswer{modal: Modal::id(), button: b}`
gider (Core pencereleri: `Ask` → `AskSpec::id`; `File` başarı → `"file"`/`"ok"`; `Error` → `"error"`/`"retry"`).
`CloseThen(nav)` gezinmeyi **kontrolsüz** uygular (pencere zaten sordu).

**Shell kuralları (gerçekleşen):**
- `Nav::Ignored`: `Back` → `Pop`; `Activate` → birincil düğmeye `Press` (yoksa ilk düğme);
  `FocusNext` → düğme çubuğu (0); `FocusPrev` → çubuğun sonu. `FocusEnter` için `Ignored` = "odaklanacak
  içerik yok" → odak birincil düğmede kalır (içeriksiz ekranlar böyle davranır).
- Odak: `Focus::{Content, Bar(i), Strip}`. Çubukta ←→ gezinir, ↑↓/PgUp/PgDn/Home/End odağı içeriğe verip
  eylemi ekrana iletir; Tab son düğmeden sonra (katlanmış uyarı şeridi varsa önce `[ Göster ]`'e) içeriğe döner.
- Harf kısayolları: metin alanı dışında `ButtonSpec::key` ile; devre dışı düğmede `⚠ <disabled_reason>`.
  Düğmesi olmayan karakter ekrana `Action::Input(k)` olarak gider (menüde 1–6); ekranlar harfleri gizli
  kısayol olarak KULLANMAZ (`testkit::assert_invariants` her a–z + - / için denetler).
- `Pop/PopTo/Home` öncesi `blocks_back` (→ `⚠` mesaj) ve `unsaved()` (→ W-KAYIT). `Home` kirli `app.job`'u
  da sorar. Yığın tabanında `Pop` = çıkış akışı. `Quit` = çıkış akışı (W-UYGCIKIS / W-KAYIT / W-CIKIS).
- W-KAYIT "Kaydet": yığındaki tüm ekranlarda `commit_draft(app)` → `app.save_job(yol)`; yol yoksa W-DOSYA
  (`jobs/<slug>.toml`, `then` ile); başarıda asıl gezinme sürer.
- Hesap gerektiren `Target` (`needs_account()`: Wizard, Scan(Plan), Zones, Records, CfAccounts): `app.profile`
  yoksa tek hesap varsa otomatik seçilir (`select_profile`), aksi halde `AccountPicker { then }`.
- `on_bg`: önce `app.on_bg(&msg)` (durum + gen filtresi; `false` = eski nesil → ekrana GİTMEZ), sonra tepe
  ekranın `on_bg`'si. Her 100 ms tepe ekrana `Action::Tick`.
- Ctrl+C: uygulama sürüyorsa W-UYGCIKIS; o pencere açıkken ya da `quit_after_apply` iken ikinci Ctrl+C →
  `app.force_quit()` (`APPLY_CANCELLED`). SIGTERM/SIGHUP → `app.on_terminate_signal()`.
- Fare: `Button/Inline/Crumb/TopAccount` bas–aynı hedefte bırak; diğerleri Down'da `Action::Click`.
  Aynı hedefe arka arkaya ikinci Down (arada tuş/tekerlek yoksa) `repeat: true`. Tıklanan hedefin
  dikdörtgenine göre sütun `app.click_col`'a yazılır (`TextInput::click_at(col, genişlik)`). Tekerlek
  imlecin altındaki `Scroll`/liste (`ScrollId(list.0)`) için ±3. Sağ/orta tık, sürükleme, hareket yok sayılır.
- ASCII kipinde (`app.ascii`) çizim sonunda `theme::asciify_buffer` kaçan simgeleri çevirir.
- Pencere < 80x24: X0 (`shell::draw_small`), HitMap boş, yalnız Ctrl+C.

**`App` (gerçek):**

```rust
pub struct App {
    pub config: Config, pub config_path: PathBuf,
    pub profile: Option<String>, pub verify: HashMap<String, VerifyState>,
    pub job: Option<LoadedJob>, pub job_error: Option<String>,
    pub scan: Option<ScanState>, pub plan: Option<PlanView>, pub apply: Option<ApplyState>,
    pub plan_built_at: Option<Instant>, pub zone_cache: Option<ZoneCache>, pub mx_cache: Option<MxCache>,
    pub status: Option<Status>, pub should_quit: bool, pub quit_after_apply: bool, pub ticks: u64,
    pub mouse_enabled: bool, pub ascii: bool,
    pub click_col: Option<u16>,                     // [EK]
    pub query_progress: Option<(usize, usize)>,     // [EK]
    /* özel: tx, gen, task, apply_running, apply_cancel, query_gen, query_task, query_ctx,
       startup_job, startup_profile */
}
impl App {
    pub fn new(opts: TuiOptions) -> (App, UnboundedReceiver<BgMsg>);
    pub fn init(&mut self) -> Option<PathBuf>;      // --job yükler, hesap seçer; tek hesap → otomatik
    pub fn select_profile(&mut self, name: &str);   // seçer + doğrular
    pub fn start_verify(&mut self, name: &str);
    pub fn start_plan(&mut self) -> bool;           // app.job + effective_job; false = mesaj yazıldı
    pub fn start_rollback(&mut self, run_id: &str, profile: &str) -> bool;
    pub fn start_apply(&mut self) -> bool;
    pub fn stop_apply(&mut self);                   // çıkmadan güvenli durdur
    pub fn cancel_apply_and_quit(&mut self);
    pub fn force_quit(&mut self);                   // [EK pub]
    pub fn on_terminate_signal(&mut self);
    pub fn cancel_task(&mut self);                  // tarama iptali (gen++, scan=None); uygulamada etkisiz
    pub fn start_query(&mut self, q: QueryKind) -> u64;   // 0 = başlamadı
    pub fn cancel_query(&mut self);                 // [EK]
    pub fn query_running(&self) -> bool; pub fn gen(&self) -> u64; pub fn query_gen(&self) -> u64; // [EK]
    pub fn save_config_profile(&mut self, name: &str, p: AccountProfile) -> Result<(), String>;
    pub fn save_job(&mut self, path: &Path) -> Result<(), String>;  // başka var olan dosyaya yazmaz
    pub fn write_json_new(&mut self, path: &Path, v: &serde_json::Value) -> Result<(), String>;
    pub fn plan_json(&self) -> Option<serde_json::Value>;           // [EK] CLI plan --json biçimi
    pub fn write_example_job(&mut self, path: &Path, force: bool) -> Result<(), String>;
    pub fn load_job(&mut self, path: &Path) -> Result<(), String>;  // [EK dönüş]
    pub fn current_effective_job(&self) -> Option<Job>;
    pub fn job_mismatch(&self) -> Option<(String, String)>;         // (işin hesabı, seçili)
    pub fn profile_names(&self) -> Vec<String>;
    pub fn profile_account_id(&self) -> Option<String>;             // [EK]
    pub fn profile_verify(&self) -> Option<&VerifyState>;           // [EK]
    pub fn token_inactive(&self) -> Option<String>;                 // [EK] etkin olmayan durum
    pub fn apply_running(&self) -> bool;
    pub fn set_info / set_success / set_warn / set_error(&mut self, s: impl Into<String>);
    pub fn clear_sticky_status(&mut self);          // shell her kullanıcı eyleminde çağırır
    pub fn on_bg(&mut self, msg: &BgMsg) -> bool;   // [EK imza] true = güncel
    pub fn on_tick(&mut self);
}
pub enum BgMsg { Verified{profile, result}, Progress{gen, p}, PlanBuilt{gen, result},
    RollbackBuilt{gen, run_id, result}, ApplyStarted{gen, run_id, run_dir}, Applied{gen, result},
    QueryProgress { gen: u64, done: usize, total: usize },
    Query { gen: u64, result: Result<QueryResult, String> } }
pub enum QueryKind { Accounts, Zones { account_id: Option<String> },
                     ZonesMx { account_id: Option<String> }, Records(RecordSearch) }
pub enum QueryResult { Accounts(Vec<Account>), Zones(Vec<Zone>), ZonesMx(Vec<ZoneMx>),
                       Records(RecordSearchResult) }
pub struct Status { pub text: String, pub level: StatusLevel, pub at: Instant }  // STATUS_TTL = 8 sn
pub enum StatusLevel { Info, Success, Warn, Error }   // Warn/Error kalıcı (yeni eylemle silinir)
pub struct ScanState { title, rollback_of: Option<String>, total, done, matched, recent, last_message }
pub struct ApplyState { plan, rollback_of, total, done, ok, failed, results, run_id, run_dir,
    finished, error, last_message, stop_requested /* [EK] */ }   // + new(), cancelled()
pub struct ZoneCache { pub profile, pub account_id, pub zones: Vec<Zone>, pub at }
pub struct MxCache   { pub profile, pub account_id, pub zones: Vec<ZoneMx>, pub at }
```

Sorgular kendi nesil sayacını (`query_gen`) kullanır; sorgu başlatmak süren önizleme taramasını
geçersiz KILMAZ. `Zones`/`ZonesMx` sonucu Core tarafından `zone_cache`/`mx_cache`'e yazılır.

**Ortak bileşenler (gerçek imzalar, `src/tui/widgets/`):**

```rust
button_bar::button_text(&ButtonSpec, &Glyphs) -> String;  layout(&[String], width) -> Vec<(x, w)>;
button_bar::render(f, area, theme, hits, layer, &[ButtonSpec], focus: Option<usize>, pressed: Option<ButtonId>);
button_bar::render_inline(f, x, y, max_w, theme, hits, layer, id, label, focused, enabled) -> u16; // HitTarget::Inline
check_list::{ListRow{text, check: Option<bool>, style}, ListCursor{cursor, offset, view_h}, ListEvent};
check_list::render(f, area, theme, hits, layer, list: ListId, &[ListRow], &mut ListCursor, focused);
ListCursor::handle(&Action, ListId, len) -> ListEvent { None, Moved, Toggle(i), Activate(i), Scrolled };
tabs::render(f, area, theme, hits, layer, group: ListId, &[String], selected) -> u16;  tabs::step(sel, n, fwd);
field::render_input(f, area, theme, hits, layer, id: FieldId, &TextInput, w, focused, enabled) -> u16;
field::render_status(f, x, y, max_w, theme, &FieldStatus);  FieldStatus::{ok, warn, err};  field::masked_note(&TextInput);
radio::render_radio(f, area, theme, hits, layer, group: FieldId, &[&str], selected, focused: Option<usize>, enabled) -> u16;
radio::render_checkbox(f, area, theme, hits, layer, id: FieldId, label, checked, focused, enabled) -> u16;
select::SelectState{options, selected, open, filter, cursor}; ::handle(&Action, FieldId) -> SelectEvent;
select::render(f, area, theme, hits, id: FieldId, &SelectState, w, focused, enabled) -> u16;  // açık liste katman 1
collapsible::render(f, area, theme, hits, layer, id: FieldId, title, total, changed, open, focused) -> u16;
progress::bar_text(done, total, bar_w, suffix, &Glyphs) -> String;  progress::render(f, area, theme, done, total, suffix);
before_after::BeforeAfter{labels, before, after, warnings, notes};  before_after::render(f, area, theme, &BeforeAfter, scroll) -> bool;
empty::render(f, area, theme, hits, layer, text, &[(ButtonId, &str)]) -> u16;
rule::rule_text(Option<&str>, width, &Glyphs) -> String;  rule::render(f, area, theme, Option<&str>);
message::render(f, area, theme, Option<&Status>, idle: Option<&str>);
modal_frame::{centered(area, w, h), dim_background(f, area), frame(f, area, theme, title, w, h) -> Rect};
widgets::{row(area, y), sub(area, x, w), width_of(&str)};
modals::{Dialog::new(title, lines, Vec<DialogButton>, safe), Dialog::handle(&Action) -> Option<ButtonId>,
         Dialog::render(f, area, theme, hits), Dialog::render_with(.., extra) -> (inner, extra_rect),
         DialogButton::new(id, label).danger(), theme_of(&App), LAYER = 2};
theme::Theme{color, ascii, g: &Glyphs} : base, bold, dim, focus, selected, strip, ok, update, danger,
         conflict, warn, uncertain, kind(ItemKind), border();
```

### 7.5 Ekran bölümleri: kurucular, geçişler ve uygulama notları

| Bölüm | Kurucular (`screens/mod.rs` çağırır; hepsi `Box<dyn Screen>` / `Box<dyn Modal>`) | Çıkış geçişleri |
|---|---|---|
| **A** | `onboarding::welcome()`, `onboarding::token_guide()`, `account_form::new(edit: Option<String>, onboarding: bool)`, `onboarding::verify_result(profile: String, onboarding: bool)`, `accounts::list()`, `accounts::picker(then: Target)`, `accounts::cf_accounts(pick_for_job: bool)`, `zones::new()`, `records::new(RecordsPrefill)` | `Wizard(New{Dmarc, prefill.dmarc_mx})`, `Wizard(New{Blank, prefill.condition})`, `Records{..}`, `Menu`/`Home`, `Modal(Mismatch)` (B'nin), `Replace(*then)` (seçici) |
| **B** | `jobs::new(select: Option<PathBuf>)`, `wizard::new(WizardStart)`, `mismatch::modal(job_account: String, selected: String, then: Nav)` | `Scan(Plan)` (C), `Accounts`/`AccountPicker` (A), `CfAccounts{pick_for_job:true}` (A), `Home` |
| **C** | `scan::new(ScanPurpose)`, `preview::new()`, `detail::new(item: usize)`, `confirm::new()`, `applying::new()`, `result::new()`, `applying::stop_modal()` | `Wizard(EditLoaded)` (B), `History{..}`/`RunDetail` (D), `Modal(RollbackStart)` (D), `Zones` (A), `Home` |
| **D** | `history::new(select_run: Option<String>, log_tab: bool)`, `run_detail::new(run_id: String)`, `rollback::modal(run_id: String)`, `help_texts::page(ScreenId) -> HelpPage`, `help_texts::tab(HelpTab) -> &'static str` | `Scan(Rollback)` (C), `Wizard(New{Blank,..})`, `Accounts` (A) |

Kurucular `App` almaz: tembel ilk yükleme / yenileme için `Screen::on_show(&mut App)` kullanın.
Bölümler arası veri yalnız `App` (Core) üzerinden akar.

#### Ortak notlar

1. Her ekran testinde `testkit::assert_invariants(&mut tui)` çağrılır (güvenlik cümlesi, düğme etiketleri,
   HitMap, gizli kısayol yok, ASCII). Kalıp: `let mut t = testkit::test_tui(); testkit::push(&mut t,
   Target::…); …; testkit::assert_invariants(&mut t);`. Fare: `testkit::click_label(&mut t, "[ Önizle")`.
2. Liste: `widgets::check_list` + `ListCursor::handle`; boş listede `widgets::empty::render` ZORUNLU.
3. Metin alanı odaktayken `focus_in_text()` true döner; harfler `Action::Input(k)` olarak gelir
   (`TextInput::handle_key`), yapıştırma `Action::Paste(s)` (`TextInput::paste`), tık `Action::Click{
   target: HitTarget::Field(id), ..}` + `app.click_col`.
4. Mesajlar: `app.set_info/set_success/set_warn/set_error` (simgeyi shell ekler). Token/anahtar asla
   mesaja yazılmaz; hata ayrıntısı gösterilecekse W-HATA (`ModalKind::Error`, `mask_secrets` otomatik).

#### A — Hesaplar ve keşif

- **Devralınan kod:** `screens/account_form.rs` içindeki `ProfileForm` (eski `forms.rs`; `PROFILE_LABELS`,
  `handle_key`, `to_profile` — token değeri hata metnine girmez) ve testi `profile_form_validation`.
  `text/accounts_text.rs`: `auth_source_tr` (çalışır, testli), `verify_state_tr`, `cf_error_tr` (taslak).
- K1 shell tarafından hesap yokken yığının tabanına konur; K1'de `Q` için `ButtonSpec::new("quit","Çıkış").key('Q')` + `Nav::Quit`.
- K3 kayıt: `app.save_config_profile(ad, AccountProfile{..})` → `app.select_profile(ad)` →
  `Nav::Replace(Target::VerifyResult{profile, onboarding})`; token alanı `TextInput::masked()`.
- K4/H1 doğrulama: `app.start_verify(ad)`; sonuç `app.verify[ad]`; `on_bg(BgMsg::Verified{..})`.
- W-SECICI: `picker(then)` seçimden sonra `Nav::Replace(*then)` döndürür (shell tek hesapta seçiciyi atlar).
- H2/D1/D2 verisi: `app.start_query(QueryKind::…)`, ilerleme `app.query_progress`, iptal `app.cancel_query()`,
  sonuç `on_bg(BgMsg::Query{result: Ok(QueryResult::…), ..})`. D1 sonucu `zone_cache`/`mx_cache`'e Core yazar.
- D2 JSON: `ModalKind::File(FileSpec{purpose: FilePurpose::ExportJson(query::records_json(&r)), suggested:
  format!("records-{tip}-{zaman}.json"), then: None})`.

#### B — İşler ve sihirbaz

- **Devralınan kod:** `draft.rs` = eski `JobForm` → `JobDraft` (mantık değişmeden: `split_csv` brace-aware,
  `check_match`, `valid_type`, `condition_from_editor`, `action_from_editor`, `to_job`, `from_job`,
  `fingerprint`, `is_dirty`, `applicable`, `original_account`; eski tuş mantığı `handle_key`/`move_focus`/
  `JOB_FIELDS`/`list_key` S2/S3e/S4e'ye taşınınca silinecek) ve 6 testi (`split_csv_keeps_brace_alternation`,
  `upsert_txt_requires_select`, `form_to_job_dmarc`, `form_rejects_pending_editor_and_bad_input`,
  `form_roundtrip_from_job_and_list_edit`, `focus_skips_inapplicable`). `templates.rs`: `ALL`, `title()`
  (S1 metinleri). `text/job_text.rs`: `zones_sentence_tr`, `join_ve` (testli), `validation_tr` (yalnız geri dönüş).
- Sihirbaz tek ekran: `Screen::id()` o anki `ScreenId::Wizard(WizStep::…)`'u döndürür (yardım sayfası buna göre).
- Kirlilik: `unsaved()` → iş adı (üst çubukta `*`, W-KAYIT). `commit_draft(app)` taslağı `app.job`'a
  (`LoadedJob{dirty: true, path}`) yazar; Core kaydeder.
- Önizle: `app.job` yaz → `app.job_mismatch()` varsa `ModalKind::Mismatch{then: Box::new(Nav::Push(Target::Scan(ScanPurpose::Plan)))}`
  (pencere `then`'den önce `app.start_plan()` çağırmalı) → aksi halde `app.start_plan()` + `Nav::Push(Target::Scan(ScanPurpose::Plan))`.
- I1 `[ Başka dosya aç… ]`: `FilePurpose::OpenJob` (Core `app.load_job` çağırır, sonra ekrana
  `ModalAnswer{modal:"file", button: ButtonId("ok")}`); `[ Örnek dosya yaz… ]`: `FilePurpose::ExampleJob`.
- Eski `startup_job_selects_job_account_and_edit_keeps_account` testinin Core kısmı
  `app::tests::startup_job_selects_job_account`'ta; "düzenlemede dosyadaki hesap korunur" kısmı
  `JobDraft::from_job(..).original_account()` ile sınanır.

#### C — Önizleme ve uygulama

- **Devralınan kod:** `plan_view.rs` (değişmeden; `PlanView`, `PlanFilter`, `toggle_item`, `confirm_ok`,
  `kind_label` (eski ASCII), `record_label`, `change_text`, `detail_text`, `truncate` artık
  `text::truncate`'in yeniden ihracı) ve 5 testi; `tests::sample_plan()` tüm ekran testlerince kullanılabilir.
  `text/plan_text.rs`: `zone_detail_raw` (eski `ui.rs` `zone_detail`). Core: `text::item_record`,
  `text::short_name`, `text::kind_label_tr`, `text::kind_glyph`, `text::ek_i`, `theme.kind(ItemKind)`.
- Yapılacak `plan_view.rs` değişiklikleri: geri alma kipinde `belirsiz kalem` notlu kalemler `new()`'de
  seçilmemiş gelmeli; "Görünenleri seç (+)/Hiçbirini seçme (-)" yalnız görünen satırları etkilemeli.
- Tarama `app.start_plan()`/`app.start_rollback(..)` ile ÇAĞIRAN ekranda (B/D) başlar; P0 yalnız izler
  (`app.scan`), `on_bg(PlanBuilt|RollbackBuilt)` ile `Nav::Replace(Target::Preview)`; Durdur =
  `app.cancel_task()` + `Nav::Pop`.
- O1 onay → `app.start_apply()` + `Nav::Replace(Target::Applying)`; U1 `blocks_back` doldurur, bitince
  `Nav::Replace(Target::Result)` (Y1 açıkken bitmişse `on_show`'da). W-DURDUR: `app.stop_apply()` /
  `app.cancel_apply_and_quit()`. JSON: `FilePurpose::ExportPlan` (Core `app.plan_json()` yazar).

#### D — Geçmiş, geri alma, yardım

- **Devralınan kod:** `text/journal_text.rs`: `entry_record` (eski `ui.rs`), `phase_tr`.
  `text/help_texts.rs`: her `ScreenId` için kısa `page()` metni ve 4 sekme metni (`tab()`), testli
  (`every_screen_has_help`); §3.D Y1'e göre genişletilecek. Y1 altyapısı (sekmeler, kaydırma,
  "Ayarlar" sekmesi `screens::help::settings_text`) Core'dadır.
- G1/G2: `journal::list_runs`, `journal::tail_changes`, `journal::load_run_changes_lenient`,
  `journal::load_run_summary`; zaman `text::fmt_time_tr` / `fmt_datetime_tr`. Yenileme için `on_show`.
- G3 `[ Geri alma önizlemesini hazırla ]`: `app.start_rollback(run_id, hesap)` true ise
  `ModalResult::CloseThen(Nav::Push(Target::Scan(ScanPurpose::Rollback)))`; false ise W-HATA
  (`ModalKind::Error` — pencereden pencereye geçiş için `CloseThen(Nav::Modal(..))`).

---

## 8. Test planı

Tüm render testleri `ratatui::backend::TestBackend` ile **80x24**'te; ek olarak **120x40** (taşma/büyüme) ve
**79x23** (X0). Core `testkit.rs` yardımcıları: `test_app()`, `push(&mut Tui, Target)`, `render(&mut Tui, w,
h) -> Buffer`, `text(&Buffer) -> String`, `row(&Buffer, n) -> String`, `key(&mut Tui, KeyCode)`,
`click_label(&mut Tui, "[ Uygula")` (buffer'da metni bulur, `Down`+`Up` gönderir), `bg(&mut Tui, BgMsg)`,
`assert_invariants(&mut Tui)`.

**Her ekran için zorunlu değişmezler (`assert_invariants`, her ekran testi çağırır):**
1. 80x24'te panik yok; satır 2'de güvenlik cümlesi (`değişmez` ya da `DEĞİŞTİRİR`) var.
2. `buttons()`'daki her etiket satır 23'te tam görünür (kesik değil).
3. Her etkin düğmenin HitMap'te `Button` hedefi var; HitMap'teki her `Button` bir `ButtonSpec`'e karşılık gelir.
4. **Gizli kısayol yok:** ekranın kabul ettiği her harf kısayolu, `key` alanı o harf olan görünür bir düğmeye
   karşılık gelir (her `a..z` + `+ - /` tuşu gönderilir; düğmesi olmayan tuş durum değiştirmemeli).
5. `CFDNS_ASCII=1` render'ında `✓✗⚠▶▸▾●↺█░ℹ…›─│` karakterleri yok.
6. Liste boşken `EmptyState` metni görünür.

### 8.1 Core
- Mevcut, Core'a taşınan: `late_item_progress_after_applied_is_ignored`, `stale_progress_ignored_and_status_expires`
  (TTL 8 sn'ye uyarlanır), `ctrl_c_asks_when_apply_running` (W-UYGCIKIS), `unsaved_job_asks_before_quit`
  (W-KAYIT; sihirbaz stub'ı `unsaved()` ile), `effective_job_overrides_account`, `job_files_found`,
  `spawn_watched_reports_errors_panics_and_skips_abort`, `help_modal_scrolls` (Y1), `wrapped_line_count_counts_indent`,
  `input.rs` testleri (`edit_utf8`, `masked_display` → 8 yıldız kuralına güncellenir, `visible_scrolls`).
- Yeni: X0 (79x23, 40x10, 20x4 panik yok, tek satır metin); M render + 1–6 + Q + tık; HitMap katmanları (modal
  açıkken alttaki düğmeye tık etkisiz; dışarı tık yok sayılır); bas-bırak semantiği (farklı hedefte bırakma =
  iptal); `repeat` tıklama = Activate; tekerlek; bracketed paste satır sonu göndermiyor; `restore_terminal`
  fare/paste kapatma dizilerini yazıyor (yakalanan çıktı); şerit önceliği ve katlanması; `ek_i` tablo testi;
  `mask_secrets`; `fold_tr`/`levenshtein`; `query.rs` için CLI regresyonu (mevcut `tests/e2e.rs` ve
  `tests/regressions.rs` değişmeden geçer; `records_json` biçim testi); hesap gerektiren Target'ın
  `AccountPicker` ile sarılması.

### 8.2 Hesaplar ve keşif (§3.A)
- Taşınan: `profile_form_validation` (Türkçe metinlerle).
- Yeni render: K1, K2, K3 (env kipi, token kipi, Gelişmiş açık, düzenle kipi), K4 (başarı + 5 hata türü), H1
  (seçici kipi dahil), H2 (dolu/boş), D1 (MX açık/kapalı, arama boş, MX okunurken), D2 (sonuç, boş, hata).
- Durum geçişleri: hesap yokken açılışta K1; K3 kaydet → config dosyası yazıldı (tempdir), hesap seçili, verify
  başladı; düzenle kipinde boş token eski token'ı korur; token alanına yapıştırma → değer saklandı, render'da
  yalnız 8 yıldız ve uzunluk, `format!("{:?}")` token içermiyor; H2 `Bu kimliği kaydet` → `account_id` yazıldı;
  D1 `DMARC işi başlat` → `Target::Wizard(New{Dmarc, dmarc_mx=Some("mail.example.net")})`; D2 JSON =
  `query::records_json`; `gen` ile eski sorgu sonucu yok sayılır.
- `wiremock` ile CF sahte sunucusu (mevcut `tests/cf_api.rs` deseni) — accounts/zones/MX/records.

### 8.3 İşler ve sihirbaz (§3.B)
- Taşınan (draft.rs): `split_csv_keeps_brace_alternation`, `upsert_txt_requires_select`, `form_to_job_dmarc`,
  `form_rejects_pending_editor_and_bad_input`, `form_roundtrip_from_job_and_list_edit`, `focus_skips_inapplicable`;
  app'ten `startup_job_selects_job_account_and_edit_keeps_account`.
- Yeni: **DMARC şablonu → `jobs/dmarc-standart.toml` ile aynı `zones/conditions/actions`** (TOML'dan yüklenen Job
  ile alan alan karşılaştırma); 6 şablonun hepsi (değerler doldurulunca) `validate()` geçer; boş SPF/MX/A
  değerleriyle İleri devre dışı; hızlı alan bağı (MX eski değer hem koşula hem select'e yazılır; elle
  düzenleme bağı koparır); `describe_condition_tr`/`describe_action_tr`/`job_sentence_tr`/`validation_tr`
  tablo testleri (her mode × quantifier, her Action türü, §4.6'nın her satırı); W-KOSULSUZ yalnız Boş/SPF-dışı
  koşulsuzda; S5 düzenleme kipi `[ Özete dön ]`; kirli taslakta Vazgeç → W-KAYIT; I1 bozuk dosya, validate
  hatalı dosya, hesap uyuşmazlığı → W-UYUSMAZ; render: S1–S5, S3e, S4e (3 tür × Gelişmiş açık/kapalı), I1.

### 8.4 Önizleme ve uygulama (§3.C)
- Taşınan: `confirm_modal_requires_evet`, `apply_requires_selection`, `plan_keys_toggle_and_filter` (Action
  düzeyine: `+`/`-`/Space/sekme), `apply_screen_blocks_back_while_running`, `scan_cancel_returns_and_invalidates`;
  ui.rs'ten `plan_screen_renders_80x24`, `rollback_plan_and_small_terminal_do_not_panic`,
  `apply_and_form_screens_render` (apply kısmı); plan_view.rs testlerinin tümü (`toggle_only_changes`,
  `filters_and_search`, `empty_change_plan_opens_all`, `confirm_requires_evet`, `texts`).
- Yeni: `plan_summary_tr` tablo testi (normal, hata, değişiklik yok, eşleşme yok, geri alma, çok aksiyonlu aynı
  alan adı — alan adı ve kayıt sayısı ayrı); `lost_parts` (DMARC rua/ruf kaybı, değişen p, eklenen; SPF include
  kaybı, `~all→-all`; ayrıştırılamaz; eşit değer); `nearest_mx` (`maıl.example.net` → `mail.example.net`);
  `result_reason_tr` (drift, belirsiz, iptal); "Görünenleri seç" yalnız görünenleri seçer; geri alma kipinde
  belirsiz kalem seçili gelmez; O1 koşullu satırlar (silme, TEST SUNUCUSU, uyuşmazlık, eski önizleme);
  `stop_apply` → yeni kalem başlamaz, U2 "Durduruldu" (mevcut `apply_plan_cancellable` + wiremock); U1'de Esc
  etkisiz; render: P0, P1 (4 sekme + boş durumlar), P2 (Create/Update/Delete), O1, U1, U2 (tam/kısmi/durduruldu).

### 8.5 Geçmiş, geri alma, yardım (§3.D)
- Taşınan: ui.rs `other_screens_render` (runs kısmı).
- Yeni: G1 (yarım, geri alma, zaten geri alınmış, boş, okuma hatası), günlük sekmesi `merge_intent_outcome`
  (niyet+sonuç birleşir; sonuçsuz niyet `?`), `50 daha`; G2 lenient atlanan satır şeridi; G3 yarım uyarısı
  yalnız `finished_at=None`; farklı hesap uyarısı; `[ Önizlemeyi hazırla ]` → `app.start_rollback` +
  `Scan(Rollback)`; Y1: her `ScreenId` için `help_texts::page` boş değil (tüm enum varyantları üzerinde döngü),
  sözlük §5.6 ile tutarlı (her satırın "ekranda" sütunu metinde geçer).
- README `## TUI` bölümü: ana menü, adımlar, fare/klavye, güvenlik, `--no-mouse`, `CFDNS_ASCII`.

### 8.6 Kabul senaryosu (uçtan uca, wiremock + TestBackend)

Örnek iş: `ornek` hesabında MX'i `mail.example.net` olan alan adlarının `_dmarc` kaydını `v=DMARC1; p=none;
sp=none; adkim=r; aspf=r` yapmak.

1. Açılış (hesap var) → M. `1` → S1 (DMARC seçili) → Enter → S2 Enter → S3 (hızlı alan `mail.example.net`
   dolu) Enter → S4 Enter → S5 → `P` (Önizle).
2. P0 → P1: özet cümlesi doğru; zeta.com satırında `⚠ etiket kaybı`; panelde `rua=` uyarısı.
3. zeta.com'a Space (kaldır) → `A` → O1: `evet` + Enter → U1 → U2 `✓ Bitti: 2 değişikliğin 2'si başarıyla
   uygulandı`.
4. U2 `[ Bu işlemi geri al… ]` → G3 → `[ Geri alma önizlemesini hazırla ]` → R1 → `A` → `evet` → U2 (geri alma).
5. Aynı senaryo yalnız fareyle (`click_label`) tekrarlanır.
6. Hesapsız açılış: K1 → K2 → K3 (env adı) → K4 → `[ Yeni değişiklik hazırla ]` → S1.

Toplam tuş sayısı adım 1–3 için ≤ 12; her ekranda adım satırı ve "Şimdi" cümlesi doğrulanır.
