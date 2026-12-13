# Arayüz (TUI) kullanımı

[README'ye dön](../README.md)

Arayüz, terminal programını hiç kullanmamış birinin de kullanabileceği şekilde tasarlanmıştır.
Hiçbir şey dayatılmaz: iş, **serbestçe yazılan kurallardan** oluşur. Hazır şablonlar yalnızca
isteğe bağlı başlangıç noktalarıdır.

- [Arayüzü açmak](#arayüzü-açmak)
- [Hiç terminal kullanmadıysanız](#hiç-terminal-kullanmadıysanız)
- [Ekranın düzeni](#ekranın-düzeni)
- [Kendi kuralınızı kurun](#kendi-kuralınızı-kurun)
- [Kural kavramı](#kural-kavramı)
- [Ekranlar](#ekranlar)
- [Tuşlar ve fare](#tuşlar-ve-fare)
- [Görünüm](#görünüm)
- [Güvenlik](#güvenlik)

## Arayüzü açmak

```bash
cfdns                  # ya da: cfdns tui
cfdns tui --no-mouse   # fareyi kapat

# Bir işi ve hesabı seçili olarak aç
cfdns tui --job jobs/dmarc-standart.toml --profile ornek
```

`--no-mouse` ile terminalin kendi metin seçimi çalışır (`CFDNS_NO_MOUSE=1` ile aynı).

---

## Hiç terminal kullanmadıysanız

Bu bölüm programı açmaktan ilk değişikliği geri almaya kadar her adımı anlatır. Ekran alıntıları
80x24 terminalden alınmıştır.

### 0. Programı açın

1. Terminal uygulamasını açın:
   - Linux: "Terminal"
   - macOS: Uygulamalar › İzlenceler › Terminal
   - Windows: "Terminal" (Windows Terminal)
2. Programın bulunduğu klasöre gidin ve `./cfdns` (Windows'ta `.\cfdns.exe`) yazıp **Enter**'a
   basın. Programı her yerden çalışacak şekilde kurduysanız (bkz. [KURULUM.md](KURULUM.md))
   yalnız `cfdns` yazmanız yeter.
3. Çıkmak için ana menüde **Q**, her ekranda **Ctrl+C** kullanabilirsiniz. Program önce sorar.

### 1. Kurulum (yalnızca ilk açılışta)

Henüz hesap yoksa program 3 adımlık kurulumla hesabınızı tanıtır. Panel başlığındaki gösterge
hangi adımda olduğunuzu söyler (`1 / 3 ━━━───`).

```text
 cfdns  Toplu DNS Aracı │ Hesap: (henüz yok) │ İş: -
 Hoş geldiniz › Kurulum 1/3: Tanışma · Bu ekranda hiçbir şey değişmez
 ℹ Henüz bir Cloudflare hesabı tanımlı değil. Önce hesabınızı tanıtacağız.
 → Şimdi: [ Başlayalım ] düğmesine basın (Enter). Yaklaşık 3 dakika sürer.
╭ Kurulum 1/3 · Tanışma ───────────────────────────────── 1 / 3 ━━━━──────── ╮
│ cfdns, Cloudflare'de yönettiğiniz çok sayıda alan adının (domain) DNS        │
│ kayıtlarını tek seferde ve güvenli biçimde değiştirmenizi sağlar.            │
│ Örnek: "A kaydı 203.0.113.10 olan her alan adında 198.51.100.20 yap".        │
│                                                                              │
│ Nasıl çalışır?                                                               │
│  1. Hesap     Cloudflare hesabınızı bir kez tanıtırsınız.                    │
│  2. Kural     EĞER … İSE … kurallarını serbestçe yazarsınız.                 │
│  3. Önizleme  Ne değişeceği gösterilir. Bu adımda HİÇBİR ŞEY değişmez.       │
│  4. Uygula    Onaylarsanız ('evet' yazarak) değişiklik yapılır.              │
│  5. Sonuç     Her değişiklik kaydedilir; gerekirse GERİ ALINABİLİR.          │
╰──────────────────────────────────────────────────────────────────────────────╯
```

**Token oluşturun (2/3).** Ekrandaki adımları tarayıcıda izleyin:

1. dash.cloudflare.com › sağ üstte kişi simgesi › **My Profile** › **API Tokens** › **Create Token**.
2. **"Edit zone DNS"** satırında **Use template**.
3. İzinler: **Zone · DNS · Edit** hazır gelir; **+ Add more** ile **Zone · Zone · Read** ekleyin.
4. **Zone Resources:** Include · **All zones from an account** · hesabınız.
5. **Continue to summary** › **Create Token**. Çıkan uzun metni kopyalayın; Cloudflare onu bir
   daha göstermez.

Küçük pencerede bu metin kaydırılır.

**Hesabı tanıtın (3/3).** Hesaba kısa bir ad verin (ör. `ornek`). Token iki yoldan verilir:

| Yol | Ne olur |
|-----|---------|
| **Token'ı buraya yapıştıracağım** (en kolayı) | Ekranda yalnızca `********` görünür. Token ayar dosyasına yalnız sizin okuyabileceğiniz izinle yazılır. |
| **Ortam değişkeninden** | Token dosyaya yazılmaz. `Q` ile çıkın, token'ı değişkene verin, `cfdns`'i yeniden açın (komutlar aşağıda). |

```bash
export CF_API_TOKEN_ORNEK='<token>'
cfdns
```

```powershell
$env:CF_API_TOKEN_ORNEK='<token>'
.\cfdns.exe
```

> `export` ve `$env:` yalnız o terminal penceresi açıkken geçerlidir; pencereyi kapatınca cfdns
> "token eksik" der. Kalıcı yapmak için Linux'ta `export` satırını `~/.bashrc`, macOS'ta
> `~/.zshrc` dosyasının sonuna ekleyin; Windows'ta `setx CF_API_TOKEN_ORNEK "<token>"` yazıp yeni
> bir terminal açın.

Seçeneklerin üzerindeyken **←→** ya da **↑↓** seçer. Yazmaya başlarsanız yazdığınız, seçili yöntemin
kutusuna gider.

`[ Kaydet ve test et ]` (ya da **Ctrl+S**) hesabı kaydeder ve token'ı Cloudflare'e sorar. Sonuç
"Bağlantı testi" panelinde (`✓ bağlı`), sonraki adımlar "Sırada ne var?" panelinde yazar.
`[ Yeni iş: kural yaz ]` ile başlarsınız.

### 2. Ana menü

**↑↓** + **Enter**, **1-6** tuşları ya da fareyle tek tık.

```text
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: -
 Ana menü · Bu ekranda hiçbir şey değişmez
 ℹ Cloudflare DNS kayıtlarını birçok alan adında aynı anda, güvenle değiştirir.
 → Şimdi: yapmak istediğinizi seçin (↑↓ ve Enter, 1-6 tuşu ya da fareyle).
┏▶ Ne yapmak istersiniz? ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
┃ ▶ 1  Yeni iş: kural yaz    EĞER … İSE … kuralları; şablon isteğe bağlı       ┃
┃   2  Kayıtlı işlerim       Açın, önizleyin ya da düzenleyin                  ┃
┃   3  Alan adlarım          Durumlar ve e-posta (MX) sunucuları               ┃
┃   4  DNS kaydı ara         Tüm alan adlarında bulur; değiştirmez             ┃
┃   5  Geçmiş ve geri alma   Yapılanları görün; gerekirse geri alın            ┃
┃   6  Cloudflare hesapları  Ekle, test et, çalışılacak hesabı seç             ┃
┗[? Yardım ve sözlük]━[Q Çıkış]━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
╭ Nasıl çalışır ───────────────────────────────────────────────────────────────╮
│ 1 Kural yaz ──▶ 2 Önizle (değişmez) ──▶ 3 "evet" ile onayla ──▶ 4 Sonuç      │
│ Her uygulama günlüğe yazılır; Geçmiş'ten önizleyerek geri alınabilir.        │
╰──────────────────────────────────────────────────────────────────────────────╯
╭ Son işlem ───────────────────────────────────────────────────────────────────╮
│ ✓ Son işlem: dmarc-standart · bugün 17:38 · 3 başarılı, 0 hata  [ Geçmişte … │
╰──────────────────────────────────────────────────────────────────────────────╯
 • Önce ÖNİZLERSİNİZ (hiçbir şey değişmez); onaylarsanız uygulanır.
 [ Aç ]  [ Yardım (F1) ]  [ Çıkış (Q) ]
 ↑↓ hareket · Enter seç · 1-6 doğrudan aç · Esc/Q çıkış · F1 yardım
```

### 3. İşi yazın (Adım 1/4, iş düzenleyici)

Ekranda **K1** = kuralın 1. koşulu (EĞER kısmı), **E1** = 1. eylemi (İSE kısmı) demektir.

`1 Yeni iş: kural yaz` iş düzenleyiciyi açar. Panelde başlangıç noktaları listelenir; ilki
**Boş kural**dır. Seçtiğiniz yalnızca BİR kural ekler ve her parçası sonradan değişir.

| Başlangıç noktası | Eklenen kural |
|---|---|
| Boş kural | Kapsamı, koşulları ve eylemleri siz eklersiniz (`[+ Koşul]`, `[+ Eylem]`) |
| A kaydı IP'sini değiştir | Her alan adında A: eski IP → yeni IP |
| Çapraz: X ise Y'yi ayarla | Bir kayda bak (K1), başka bir kaydı ayarla (E1) |
| Bulunan her kayıt için … | K1'in bulduğu her kayda ayrı değişiklik (`{match.sub}`) |
| DMARC'ı standartlaştır | `_dmarc`'ta hangisi [değeri ne olursa], birden çoksa [ilkini güncelle, diğerlerini SİL]. `jobs/dmarc-standart.toml` ile aynı. |
| SPF'i güncelle / MX sunucusunu değiştir / Kayıt sil | Sık yapılan bu işler için hazır doldurulmuş tek kural |
| Yalnız bul (rapor) | Eylemsiz kural: kimde var, listeler |

**Yürüyüş.** Bir başlangıç noktası seçince boş parçaların pencereleri sırayla açılır:

- Her **Enter** yazdığınızı ya da önerilen değeri kabul eder. **Esc** yürüyüşü bitirir.
- Pencerede önceden dolu değer ters renkle (seçili) görünür. İlk yazdığınız karakter onun yerine
  geçer. **←/→** ile seçim kalkar ve yazdığınız sona eklenir.
- Öneri listesinde ilk **↓** mevcut değerden sonrakine geçer.
- Alt satırdaki ipucu Enter'ın o anda ne yaptığını yazar (kapsam listesinde
  `Space işaretle · Enter tamam`).

Tuş tuş örnekler: [Kendi kuralınızı kurun](#kendi-kuralınızı-kurun).

"ornek.com.tr'de A @ = X ise TXT'yi Y yap" (çapraz kural) için **Çapraz** başlangıç noktası sırayla
kapsamı, K1 değerini, yeni TXT değerini ve "hangisi" seçimini sorar.

```text
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: ip-ve-spf *
 Adım 1/4  ● Hazırla ─ ○ Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
 ℹ Kurallar sırayla değerlendirilir; hepsi alan adının İLK haline bakar.
 → Şimdi: [ Önizle ] ile neyin değişeceğini görün.
 İş │ ● 1 A taşıma ✓ │ ● 2 A'ya göre SPF ✓ │ ○ 3 MX yoksa ○ │ + Kural (N)
┏▶ ● 2 · A'ya göre SPF ━━━━━━━━━━━━━━━━━━━━━━━━━ Cümle │ Tablo │ Canlı │ TOML ━┓
┃ EĞER [ornek.com.tr alan adında]                                              ┃
┃ K1   [@] adlı [A] kayıtlarından [en az biri] [tam olarak 203.0.113.10] ise   ┃
┃ İSE  E1 [AYARLA] [@] adlı [TXT] kaydı → ["v=spf1 ip4:203.0.113.10 … -all"]   ┃
┃      hangisi [? seçin] · yoksa [ekle] · birden çoksa [çakışma say]           ┃
┃      ⚠ "Fark etmez": bu addaki TÜM TXT'ler (SPF, doğrulama kayıtları …) yeni ┃
┃      değere getirilir; yalnız birini kastettiyseniz "hangisi"ni daraltın.    ┃
┃      [ Öneri: "v=spf1" ile başlayan ]                                        ┃
┗[+ Koşul (K)]━[+ Eylem (E)]━[Kopyala]━[Sil]━━━━━━━━━━━━━━━━━━━━━━ ✓ geçerli ┛
```

**Panel sekmeleri:**

| Sekme | Ne gösterir |
|-------|-------------|
| **Cümle** | Kural cümle olarak (yukarıdaki) |
| **Tablo** | Aynı parçalar, sütunlu |
| **Canlı** | Kayıtlar izninizle bir kez okunur, kural yerelde denenir. Diske yazılmaz. |
| **TOML** | Kuralın dosyada nasıl görüneceği |

- Canlı denemede `[Alan adı seç…]` ile yalnız birkaç alan adında (virgüllü, `*` desenli) deneyebilirsiniz.
- Okunan kayıtlar oturum boyunca (aynı hesapla) yeniden kullanılır.
- Geniş pencerede (120x40 ve üstü) Canlı deneme ayrı bir alt paneldir.

**Hata ve uyarılar:**

- Hatalı ya da eksik parça `✗` ile işaretlenir. Varsa `[ Öneri: … ]` düğmesi tek tuşla düzeltir.
- Hata varken `‹Önizle (P)›` devre dışıdır.
- `⚠` uyarıları engellemez. Örnek: `@`'da bilerek seçilmiş TXT "fark etmez" (parçada
  `[⚠ değeri ne olursa]`).
- `@`'da TXT "hangisi" hiç seçilmemişse bu `✗` hatadır.

**Kaydetme:**

- `[ Kaydet (S) ]` (ya da **Ctrl+S**) işi `jobs/` klasörüne `[[rules]]` biçiminde yazar. DNS'e dokunmaz.
- İşe ad verilmemişse önce ad sorulur.
- Eski biçimli dosyalar (`[[conditions]]`/`[[actions]]`) **Kural 1** olarak açılır; önizleme aynı kalır.
- Sorunlu (✗) bir taslak işin kendi dosyasının üzerine asla yazılmaz. Çıkarken "Kaydet" seçilirse
  `*.taslak.toml` önerilir.

**Kayıt okuma:**

- Okuma sürerken `[Durdur (D)]` (Tab ile de ulaşılır) okumayı keser. Düzenleyiciden çıkmak da
  okumayı durdurur.
- Hesap ya da Account ID değişince okunmuş kayıtlar bırakılır; başka hesabın sonucu gösterilmez.

**Düzenleme kısayolları:** **Ctrl+Z / Ctrl+Y** taslakta geri / ileri; **Alt+↑/↓** kuralı ya da
satırı taşır; **F5** Cümle ⇄ Canlı.

**Başka ekranlardan iş başlatmak:**

- **Alan adlarım** › `[ DMARC işi başlat ]`: K1 seçili satırın MX'iyle dolu gelir.
- **DNS kaydı ara** › `[Bundan kural yap (K)]`: seçili kayıt K1 olur (tip, ad, tam değer).
  `[ Bunlarla iş başlat ]` da vardır.
- **Kayıtlı işlerim** › `[ Düzenle ]`.

### 4. Önizleme (Adım 2/4, hiçbir şey değişmez)

Program alan adlarını Cloudflare'den yalnızca okur ve ne olacağını tek cümleyle özetler.

- Her satır hangi kuraldan geldiğini gösterir (**Kural** sütunu).
- **Kurallar** sekmesi kural başına sayıları gösterir.
- **Alan adları** sekmesi her alan adında her kuralın neden uyduğunu ya da uymadığını listeler.
- Seçili satırın **ÖNCE / SONRA** değerleri altta görünür. Eski kayıtta olup yenisinde olmayan
  parçalar (ör. DMARC `rua=`) uyarılır.
- Satırlar `[x]` kutularıyla (Space ya da tık) tek tek seçilir.
- `[ JSON… ]` önizlemeyi dosyaya kaydeder.
- `[ İşi düzenle (E) ]` seçili kalemin kuralına döner.
- `[ Uygula… (A) ]` onay adımına geçer.

### 5. Onay (Adım 3/4, DEĞİŞİKLİK MODU)

Çift çizgili (`╔═╗`) pencere ne değişeceğini, kural kırılımını ve riskleri bir kez daha yazar.
`evet` yazıp **Enter**'a basmadan hiçbir şey değişmez. **Esc** vazgeçer.

### 6. Uygulama ve sonuç (Adım 4/4)

- Uygulama sürerken `[ Güvenli durdur ]` yeni istek başlatmaz; sürmekte olanı bitirip kaydeder.
- Sonuç ekranında hangi satırın ne olduğu yazar.
- Durdurduysanız kalanlar için `[ Tekrar önizle ]` yeter. Uygulananlar "zaten doğru" görünür.

### 7. Geçmiş ve geri alma

`5 Geçmiş ve geri alma` her işlemi tabloda listeler:

| Simge | Anlamı |
|-------|--------|
| `✓` | Bitti |
| `✗` | Hatalı kalem var |
| `■` | Durduruldu |
| `⚠` | Yarım kaldı |
| `↺` | Geri alma işlemi |

- Ayrıntı panelinde başarı göstergesi ve **Kurallar** satırı (kural başına başarılı değişiklik) görünür.
- `[ Ayrıntı ]` işlemin kalemlerini **kurala göre gruplu** gösterir.
- Kural bilgisi işlemin `plan.json` ve `job.toml` dosyalarından okunur. Eski işlemlerde hepsi
  "Kural 1" altında görünür.

```text
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: -
 Geçmiş › ip-ve-spf (bugün 17:38) · Bu ekranda hiçbir şey değişmez
 ℹ Bu işlemde yapılan her değişiklik ve sonucu, kurala göre gruplu.
 → Şimdi: inceleyin; hepsini geri almak için [ Geri al… ].
┏▶ Kalemler 3 ━━━━━ [ ] Ham günlüğü göster ("başlatıldı" kayıtları ayrı satır) ┓
┃   Sonuç  Saat      Alan adı        İşlem          Kayıt                Kural ┃
┃   ── Kural 1 'A taşıma' (2) ──────────────────────────────────────────────── ┃
┃ ▶ ✓      17:38:18  alpha.com.tr    ~ Güncelleme   A @                  1     ┃
┃   ✓      17:38:18  beta.com        ~ Güncelleme   A www                1     ┃
┃   ── Kural 2 'A'ya göre SPF' (1) ─────────────────────────────────────────── ┃
┃   ✓      17:38:18  ornek.com.tr    ~ Güncelleme   TXT @                2     ┃
┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ 1-5 / 5 ┛
╭ alpha.com.tr · A alpha.com.tr ───────────────────────────────────────────────╮
│ ÖNCE   : 203.0.113.10                                                        │
│ İSTENEN: 198.51.100.20                                                       │
│ SONRA  : 198.51.100.20  (Cloudflare yanıtı)                                  │
│ Mesaj  : uygulandı                                                           │
│ Kural  : Kural 1 'A taşıma' · E1 DEĞİŞTİR                                    │
╰──────────────────────────────────────────────────────────────────────────────╯
 • Enter ya da satıra ikinci tık: tam ayrıntı. Bu ekranda hiçbir şey değişmez.
 [ Geri al… (R) ]  [ Teknik (JSON) ]  [ Geri ]
```

`[ Geri al… ]` önce bir **geri alma önizlemesi** hazırlar (`↺ GERİ ALMA` kipi). Burada da `evet`
yazmadan hiçbir şey değişmez.

---

## Ekranın düzeni

Her ekran aynı düzeni izler:

| Satır / öğe | Ne gösterir |
|-------------|-------------|
| **1. satır** | ` cfdns ` rozeti, seçili hesap ve durumu (`✓ bağlı`), yüklü iş (`*` = kaydedilmemiş). Hesap adına tıklamak hesaplar ekranını açar. |
| **2. satır** | Nerede olduğunuz ve bu ekranda bir şeyin değişip değişmeyeceği. |
| **3. satır** | Ekranın ne işe yaradığı. |
| **4. satır** | `→ Şimdi: …` ile şimdi ne yapmanız gerektiği. |
| **Paneller** | İçerik başlıklı panellerdedir. |
| **Düğmeler** | Bütün eylemler en altta düğme olarak görünür. |
| **Mesaj satırı** | İpucu ve mesajlar (`✓ başarılı`, `⚠ uyarı`, `✗ hata`). |
| **Uyarı şeridi** | Yalnızca uyarı varken çizilir (ör. `⚠ TEST SUNUCUSU: …`). |

**2. satır.** Akış ekranlarında adım göstergesi çizilir:

```text
Adım 2/4  ✓ Hazırla ─ ● Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir şey değişmez
```

Değiştiren adımda ters renkli ` DEĞİŞİKLİK MODU ` yazar. Diğer ekranlarda tıklanabilir kırıntı
vardır (`Ana menü › Geçmiş`).

**Paneller.**

- Odaktaki panelin kenarı kalın ve başlığında `▶` vardır (`┏▶ Alan adları ━━┓`). Diğerleri yuvarlak
  köşelidir.
- Listeler başlık satırlı tablolardır. Taşan listede sağ kenarda kaydırma çubuğu (`▲ █ │ ▼`), alt
  kenarda konum (`1-5 / 7`) görünür.
- İlerleme çubukları sayıyı da yazar (`34 / 66 MX ━━━━────`).

**Düğmeler.**

- Örnek: `[ Önizle (P) ]  [ Kaydet (S) ]  [ Geri ]`.
- Bazı panellerin alt kenarında da düğme vardır (`[Bundan kural yap (K)]`).
- Gizli kısayol yoktur. Parantezdeki harf o düğmenin kısayoludur.
- Soluk ve `‹ ›` içinde görünen düğme o an kullanılamaz. Tıklarsanız nedeni yazılır.

**Mesaj satırı.** Sağında soluk bağlam bilgisi olabilir (`Kural 2/3 · E1`).

**Pencere boyutu.**

- En az **80 sütun x 24 satır** gerekir.
- Daha küçükse program çökmez; "Pencere çok küçük" yazar. Pencere büyüyünce kaldığı yerden devam
  eder. Uygulama sürüyorsa arka planda sürer.
- Geniş pencerede (120x40 ve üstü) ek paneller açılır: ana menüde "Hesap özeti", iş düzenleyicide
  kurallar tablosu, seçili parça ve canlı deneme.

---

## Kendi kuralınızı kurun

Şablon şart değildir. Aşağıdaki örnekler sık istenen kuralları tuş tuş kurar. Ekran alıntıları
80x24 terminalden alınmıştır; `«…»` ters renkli, yani odaktaki öğe demektir.

### Örnek 1: her alan adında A kaydı 1.2.3.4 ise 5.6.7.8 yap

1. `1` (Yeni iş) › `↓` `Enter` (**A kaydı IP'sini değiştir**).
2. Pencereler sırayla açılır. K1 değeri: `1.2.3.4` yazıp `Enter`.
3. E1 "seçim" K1'deki değerle dolu gelir: `Enter`.
4. Yeni değer: `5.6.7.8` yazıp `Enter`.

```text
┏▶ ● 1 · A taşıma ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━[Cümle]│ Tablo │ Canlı │ TOML ━┓
┃ EĞER [her alan adında] (iş kapsamı: tüm etkin alan adları)                   ┃
┃ K1 [her ad] adlı [A] kayıtlarından [en az biri] [tam olarak 1.2.3.4] ise     ┃
┃ İSE E1 [DEĞİŞTİR] [her ad] adlı [A] kayıtlarından [tam olarak 1.2.3.4]       ┃
┃         olanları → [5.6.7.8] […]                                             ┃
┃ Anlamı: işin kapsamındaki her alan adında, herhangi bir addaki A             ┃
┃ kayıtlarından en az biri tam olarak 1.2.3.4 ise: herhangi bir addaki A       ┃
┃ kayıtlarından tam olarak 1.2.3.4 olanlar yeni değere getirilir.              ┃
┗[+ Koşul]━[+ Eylem]━[Kopyala]━[Sil]━‹↑›━‹↓›━[● Açık]━━━━━━━━━━━━━━━ ✓ geçerli ┛
```

`F5` › **Canlı** sekmesi: `Y` ile kayıtlar bir kez okunur (yalnızca okur) ve kural yerelde denenir.
"neden?" satırı kuralın her alan adındaki sonucunu Türkçe yazar:

```text
┃   Alan adı         Sonuç             Kayıt          Not                      ┃
┃ ▶ alpha.com.tr     ~ Güncellenecek   A www          Kural 1 'A taşıma' · E1  ┃
┃   beta.com         ~ Güncellenecek   A @            Kural 1 'A taşıma' · E1  ┃
┃ ── alpha.com.tr · neden? ────────────────────                                ┃
┃ K1: herhangi bir addaki A kayıtlarından en az biri tam olarak 1.2.3.4 → EVET ┃
┃ (bulunan: @=10.0.0.1, www=1.2.3.4)                                           ┃
```

Kayıtlar okunduktan sonra değer pencereleri hesaptaki değerleri önerir
(`1.2.3.4   3 alan adı · 4 kayıt · @, api, …`).

`P` (Önizle) ilk kez **iş adını** sorar. Bu ad geçmişte ve işlem numarasında görünür; öneri seçili
gelir, yazdığınız onun yerine geçer. Sonra önizleme, `A` + `evet` ile onay ve sonuç gelir.

### Örnek 2: beta.com'da A @ = 1.2.3.4 ise TXT'yi "v=spf1 ip4:1.2.3.4 -all" yap (çapraz kural)

1. `1` › `↓` `↓` `Enter` (**Çapraz: X ise Y'yi ayarla**).
2. İlk pencere kapsamdır. `beta` yazın (liste süzülür), `Tab` ile listeye geçin, **Space** ile
   işaretleyin, **Enter** = Tamam.

```text
│ ╭ Kural 1 · Hangi alan adlarında? ─────────────────────────────────────────╮ │
│ │ ( ) İşin varsayılan kapsamı: tüm etkin alan adları                       │ │
│ │ (•) Yalnız şunlar:                                                       │ │
│ │ Ara [ beta_______________________________________ ] 1 / 67 gösteriliyor  │ │
│ │ ▶ [x] beta.com                                              ✓ etkin      │ │
│ │ Sonuç: bu kural 1 alan adına bakacak: beta.com                           │ │
 ↑↓ satır · Space işaretle · Enter tamam · Tab sonraki · Esc vazgeç
```

3. K1 değeri: `1.2.3.4`.
4. Yeni TXT değeri: `v=spf1 ip4:1.2.3.4 -all`.
5. "hangisi": değerden önerilen `"v=spf1" ile başlayan` gelir, `Enter`.

```text
┃ EĞER [beta.com alan adında]                                                  ┃
┃ K1 [@] adlı [A] kayıtlarından [en az biri] [tam olarak 1.2.3.4] ise […]      ┃
┃ İSE E1 [AYARLA] [@] adlı [TXT] kaydı → [v=spf1 ip4:1.2.3.4 -all] […]         ┃
┃         hangisi ["v=spf1" ile başlayan] · yoksa [ekle] · birden çoksa        ┃
┃         [çakışma say]                                                        ┃
```

- Koşul A'ya, eylem TXT'ye bakar. A farklıysa kural o alan adında uymaz.
- "Yalnız şunlar" seçip hiçbir alan adı işaretlemezseniz pencere kapanmaz ve `✗ Henüz seçim yok`
  der. Sessizce "her alan adı" olmaz.

### Örnek 3: bulunan her kayıt için (`for_each`)

1. `N` (+ Kural) başlangıç listesini açar; "Boş kural" seçili gelir.
2. `↓` `↓` `↓` `Enter` (**Bulunan her kayıt için …**).
3. K1 değeri: `1.2.3.4`.
4. Yeni değer: `eski-ip={match.content}`.
5. "hangisi": değerden önerilen `"eski-ip=" ile başlayan` gelir, `Enter`.

```text
┃ K1 [her ad] adlı [A] kayıtlarından [en az biri] [tam olarak 1.2.3.4] ise     ┃
┃ İSE E1 [K1'in bulduğu HER kayıt için] [AYARLA] [{match.sub}] adlı [TXT]      ┃
┃         kaydı → [eski-ip={match.content}] […]                                ┃
┃         örn. K1 www.alpha.com.tr'yi bulursa → TXT www.alpha.com.tr =         ┃
┃         "eski-ip=1.2.3.4"                                                    ┃
```

### Örnek 4: VEYA ve olumsuz koşullu rapor kuralı

Aynı işe bir rapor kuralı da eklenebilir:

1. `N` `Enter` (boş kural).
2. `[+ Koşul ekle]` ile `MX @ "google" içeren`.
3. Panel kenarındaki `[+ Koşul]` ile `TXT _dmarc "v=DMARC1" ile başlayan`.
4. `[VE]` parçasında `VEYA` seçin.
5. K2'nin nicelik parçasında `hiçbiri` seçin.

Önizlemenin **Alan adları** sekmesi her kuralın her alan adındaki sonucunu koşul koşul anlatır:

```text
│ Kural 3 'Google VEYA DMARC yok': EVET        │
│   K1: @ adlı MX kayıtlarından en az biri     │
│   "google" içeren → HAYIR                    │
│       bulunan: mail.example.net              │
│   VEYA K2: _dmarc adlı TXT kayıtlarından     │
│   hiçbiri "v=DMARC1" ile başlayan değil →    │
│   EVET                                       │
│       bulunan: (kayıt yok)                   │
```

### İpuçları

- Yeni koşul/eylemin ilk penceresinde **Esc** eklemeyi geri alır; yarım satır kalmaz.
- Seçili kural boşken **Başlangıç… (B)** yeni kural eklemek yerine o kuralı doldurur.
- "Yalnız bul (rapor)" ile başlayan kurala eylem eklenince "Rapor" adı kaldırılır.

---

## Kural kavramı

```text
İŞ (jobs/<ad>.toml)           ad, açıklama, hesap, Account ID, varsayılan kapsam
└─ KURALLAR (sıralı)          her biri: ad, ● açık / ○ kapalı,
   │                          kendi kapsamı (isteğe bağlı)
   └─ Kural n
      ├─ EĞER [kapsam]                         boşsa işin kapsamı
      ├─ K1..Km  koşul satırları, [VE]/[VEYA]
      └─ İSE E1..Ek eylem satırları            yoksa: yalnızca rapor
```

| Kavram | Açıklama |
|--------|----------|
| **Koşul (K)** | `K1 [@] adlı [A] kayıtlarından [en az biri] [tam olarak 203.0.113.10] ise`. Nicelik `hiçbiri` olumsuz koşuldur ("böyle bir kayıt YOKSA"). |
| **Eylem (E)** | `[AYARLA]` (kaydı bu değere getir, yoksa ekle), `[DEĞİŞTİR]` ya da `[SİL]`. |
| **Her eşleşen kayıt için** | `[K1'in bulduğu HER kayıt için]` (`for_each`) eylemi koşulun bulduğu her kayda ayrı uygular. `{match.sub}` gibi yer tutucularla kullanılır. |
| **Parça** | Köşeli parantez içindeki her öğe. Enter ya da tıkla penceresi açılır; serbest yazılır ya da öneriden seçilir. Hiçbir alan kilitli değildir. `[? …]` doldurulması gereken parçadır. |

Kurallar sırayla ama hepsi alan adının **İLK** haline göre değerlendirilir. İki eylem aynı kaydı
hedeflerse ikincisi önizlemede **çakışma** olur.

Desenler, yer tutucular ve örnekler: [IS-DOSYASI.md](IS-DOSYASI.md). Arayüzde de
**F1 › Kurallar / Parçalar / Desenler / Yer tutucular** konularında anlatılır.

---

## Ekranlar

| Ekran | Ne işe yarar? | Değiştirir mi? |
|---|---|---|
| Kurulum 1-3 / Bağlantı testi | İlk açılışta hesap kurulumu (adım göstergeli paneller) | Yalnız ayar dosyası |
| Ana menü | 1-6 seçenek, "Nasıl çalışır", son işlem; geniş pencerede hesap özeti | Hayır |
| 1 İş düzenleyici | Serbest kural yazımı ([ayrıntı](#düzenleyicide-neler-var)); Cümle/Tablo/Canlı/TOML | Hayır (Kaydet yalnız dosya yazar) |
| 2 Kayıtlı işlerim | `jobs/` içindeki işler, kural sayısı, "Bu iş ne yapar?", başka dosya aç, örnek dosya yaz | Hayır |
| 3 Alan adlarım | Alan adları tablosu, durumları, e-posta (MX) sunucuları ve dağılımı; satırdan DMARC işi | Hayır |
| 4 DNS kaydı ara | Tüm alan adlarında tip/ad/alan adı deseni/içerik ile arama, JSON'a kaydetme, kayıttan kural | Hayır |
| Önizleme | Ne değişeceği, kural sütunu/süzgeci, ÖNCE/SONRA, kayıp etiket uyarısı, seçim, arama, JSON | Hayır |
| Onay | `evet` ile onay, kural kırılımı | **Evet** |
| Uygulanıyor / Sonuç | İlerleme, güvenli durdurma, satır ayrıntısı, geri alma yolu | **Evet** |
| 5 Geçmiş / İşlem ayrıntısı | İşlemler, tüm değişiklik günlüğü, kurala göre gruplu kalemler, ÖNCE/İSTENEN/SONRA, teknik JSON, geri alma | Hayır (geri alma onaylıdır) |
| 6 Cloudflare hesapları | Hesap tablosu, ekle/düzenle, bağlantı testi, token'ın gördüğü Cloudflare hesapları | Yalnız ayar dosyası |
| Yardım (F1) | Konular: Bu ekran, Kurallar, Parçalar, Desenler, Yer tutucular, Sözlük, Tuşlar ve fare, Güvenlik, Sık sorulanlar, Ayarlar | Hayır |

### Düzenleyicide neler var

- **Kurallar:** sıra, aç/kapa, kapsam.
- **Koşullar:** birden fazla koşul, VE/VEYA, tip, ad deseni, tam/başlar/içerir/regex, harf
  duyarlılığı, en az biri/hepsi/hiçbiri.
- **Eylemler:** AYARLA/DEĞİŞTİR/SİL, her eşleşen kayıt için, yer tutucular, TTL, proxy, öncelik,
  not, yoksa/çoksa davranışı.

---

## Tuşlar ve fare

| Tuş | Anlamı |
|---|---|
| `↑` `↓` | Listede ya da alanlar arasında hareket |
| `Enter` | Seç, onayla, düğmeye bas; iş düzenleyicide parçanın penceresini aç |
| `Esc` | Geri (pencerede: güvenli seçenek). Ana menüde çıkış sorar |
| `Tab` / `Shift+Tab` | Sonraki / önceki alan, panel ya da düğme |
| `Space` | Kutuyu işaretle / kaldır; iş düzenleyicide kuralı aç/kapa |
| `←` `→` | Sekme ya da seçenek değiştir; iş düzenleyicide parçalar arası (yazı alanında imleci taşır) |
| `PgUp` / `PgDn` | Sayfa kaydır; iş düzenleyicide önceki / sonraki kural |
| Harf | Düğmede parantez içinde yazıyorsa o düğme (yazı alanındayken harfler yazıya gider) |
| `Alt+↑` / `Alt+↓` | İş düzenleyicide kuralı ya da koşulu/eylemi taşı (Tablo görünümünde seçili satırı) |
| `N` / `B` | İş düzenleyicide yeni kural (başlangıç listesi, "Boş kural" seçili) / başlangıç noktası |
| `D` | İş düzenleyicide kayıt okumasını durdur |
| `Ctrl+Z` / `Ctrl+Y` | İş düzenleyicide taslakta geri / ileri ("geri al" yalnızca DNS geri alma içindir) |
| `F5` | İş düzenleyicide Cümle ⇄ Canlı |
| `F2` | Değer/"hangisi" penceresinde `*` uyarısı çıktığında önerilen seçime çevir |
| `{` | Yazı alanında yer tutucu listesi |
| `Ctrl+S` | Kaydet |
| `Ctrl+U` | Yazı alanını temizle |
| `F1` / `?` | Yardım |
| `Ctrl+C` | Çıkış (önce sorar; uygulama sürüyorsa güvenli durdurmayı önerir) |

**Fare:**

- Düğmelere (panel kenarındakiler dahil), parçalara, tablo satırlarına, onay kutularına,
  sekmelere ve üstteki "Ana menü › …" yoluna tıklanabilir.
- Tekerlek imlecin altındaki paneli kaydırır. Kaydırma çubuğunda `▲/▼` bir satır, ray bir sayfa kaydırır.
- Satıra ikinci tık = aç.
- Pencere dışına tık yalnızca küçük seçim pencerelerini kapatır.
- Soluk (o işlemde kullanılmayan) bir alana tıklarsanız nedeni yazılır.
- Metin kopyalamak için **Shift** basılıyken fareyle seçin ya da `--no-mouse` /
  `CFDNS_NO_MOUSE=1` kullanın.

---

## Görünüm

| Ayar | Etkisi |
|------|--------|
| `CFDNS_THEME=koyu\|acik\|notr` | Renk paleti. Yoksa `COLORFGBG`'den seçilir; o da yoksa her iki zeminde okunan nötr palet. |
| `CFDNS_ZEBRA=0` | Zebra satırları kapatır. Zebra yalnızca 256 renkli terminalde ve bilinen temada çizilir. |
| `CFDNS_ASCII=1` | Simgeler yerine ASCII karşılıkları. UTF-8 olmayan yerel ayarda ya da `TERM=linux`/`vt100`/`vt220` metin konsolunda kendiliğinden açılır. |
| `CFDNS_ASCII=0` | ASCII kipini her durumda kapatır. |
| `NO_COLOR` | Ayarlıysa renk kullanılmaz. |

Renk hiçbir zaman tek bilgi taşıyıcı değildir. Her durumda simge ve metin de vardır
(`✓ ✗ ⚠ + ~ - ! ? ■ ● ○`). Odak ayrıca kalın kenar ve `▶` ile görünür.

---

## Güvenlik

Önizleme, arama, canlı deneme ve listeler hiçbir şeyi değiştirmez. Değiştiren tek adım `evet`
yazılan onaydır. Tüm önlemler: [GUVENLIK.md](GUVENLIK.md).
