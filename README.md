# cfdns

Cloudflare'deki çok sayıda alan adında DNS kayıtlarını tek seferde bulur,
neyin değişeceğini önce gösterir ve onaylarsanız güvenle değiştirir.

**[İndir (son sürüm)](https://github.com/taygun08/cfdns/releases/latest)** ·
[Kullanım rehberi](docs/KULLANIM.md) ·
[İş dosyası](docs/IS-DOSYASI.md) ·
[Komutlar](docs/CLI.md)

- **Toplu değişiklik:** "MX'i şu olan her alan adında DMARC'ı şu yap" gibi işleri tek seferde
  yapar.
- **Kurallar:** `EĞER … İSE …` biçiminde yazılır. Bir kayda bakıp başka bir kaydı değiştirebilir.
- **Önce önizleme:** Siz `evet` yazmadan hiçbir şey değişmez.
- **Kayıt ve geri alma:** Her değişiklik günlüğe yazılır, gerekirse geri alınır.
- **İki kullanım:** Menülü arayüz (TUI) ve betiklere uygun komut satırı (CLI). Birden fazla
  Cloudflare hesabıyla çalışır.

```text
 cfdns  Toplu DNS Aracı │ Hesap: ornek ✓ bağlı │ İş: -
 Ana menü · Bu ekranda hiçbir şey değişmez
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
╰──────────────────────────────────────────────────────────────────────────────╯
```

---

## İndir ve kur

Kurulum programı yoktur. Rust, OpenSSL ya da Visual C++ paketi gerekmez.

**Ne yapacaksınız:** sisteminize uygun dosyayı indirip açacak ve programı çalıştıracaksınız.

| Sisteminiz | İndirilecek dosya |
|------------|-------------------|
| Windows 10/11 (çoğu bilgisayar) | `cfdns-<sürüm>-x86_64-pc-windows-msvc.zip` |
| Windows on ARM | `cfdns-<sürüm>-aarch64-pc-windows-msvc.zip` |
| macOS, Apple Silicon (M1, M2, M3, M4…) | `cfdns-<sürüm>-aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `cfdns-<sürüm>-x86_64-apple-darwin.tar.gz` |
| Linux, 64 bit PC/sunucu (x86_64) | `cfdns-<sürüm>-x86_64-unknown-linux-musl.tar.gz` |
| Linux, ARM 64 bit (aarch64) | `cfdns-<sürüm>-aarch64-unknown-linux-musl.tar.gz` |

1. Dosyayı [Releases sayfasından](https://github.com/taygun08/cfdns/releases/latest) indirin.
2. Arşivi açıp programı çalıştırın (sisteminize göre aşağıda).
3. Program sürümünü yazarsa kurulum tamamdır. Sıradaki adım aşağıdaki **İlk kullanım** bölümüdür.

**Linux ve macOS.** Terminali açın ve şunları sırayla yazın:

```bash
cd ~/Downloads                         # dosyayı indirdiğiniz klasör
tar -xzf cfdns-*.tar.gz                # arşivi açar
cd cfdns-*/                            # açılan klasöre girer
xattr -d com.apple.quarantine cfdns    # yalnız macOS; Linux'ta yazmayın
./cfdns --version
```

**Windows.**

1. Zip dosyasına sağ tık › **Tümünü ayıkla** › **Ayıkla**.
2. Açılan klasörün içinde aynı adlı ikinci bir klasör (`cfdns-<sürüm>-…`) vardır. Ona da girin:
   `cfdns.exe`'yi gördüğünüz klasör doğru klasördür.
3. O klasörde boş bir yere sağ tık:
   - Windows 11: **Terminalde aç**
   - Windows 10: **Shift** basılıyken sağ tık › **PowerShell penceresini burada aç**
4. Şunu yazıp **Enter**'a basın:

```powershell
.\cfdns.exe --version
```

> Program imzasızdır. macOS'taki `xattr` satırı bu yüzden gerekir. Windows SmartScreen uyarı
> verirse **Ek bilgi › Yine de çalıştır** deyin.

İşlemcinizi bilmiyor musunuz? Programı her yerden çalıştırmak ya da indirilen dosyayı doğrulamak
mı istiyorsunuz? Hepsi [docs/KURULUM.md](docs/KURULUM.md) içinde.

---

## İlk kullanım

> **`cfdns` yazan her yerde:** Programı PATH'e eklemediyseniz (yani her klasörden çalışacak
> şekilde kurmadıysanız) programın bulunduğu klasörde `./cfdns` yazın, Windows'ta `.\cfdns.exe`.
> Her yerden çalıştırmak için: [docs/KURULUM.md](docs/KURULUM.md).

### 1. Cloudflare API token'ı oluşturun

**Ne yapacaksınız:** Cloudflare panelinde, cfdns'in alan adlarınızı okuyup DNS kayıtlarını
değiştirebileceği bir anahtar (token) oluşturacaksınız. Program da kurulum ekranında aynı adımları
gösterir.

1. [dash.cloudflare.com](https://dash.cloudflare.com) › sağ üstte kişi simgesi ›
   **My Profile › API Tokens › Create Token**.
2. **Edit zone DNS** satırında **Use template** deyin.
3. **Permissions** bölümünde `Zone · DNS · Edit` satırı hazır gelir. **+ Add more** ile ikinci
   satırı ekleyin:

   | Permissions | Seviye | Ne için |
   |-------------|--------|---------|
   | `Zone` › `DNS` | **Edit** | Kayıtları okumak ve değiştirmek (hazır gelir) |
   | `Zone` › `Zone` | **Read** | Alan adlarını listelemek |
   | `Account` › `Account Settings` | **Read** | İsteğe bağlı: `cfdns accounts` ve arayüzdeki "Erişilen hesaplar" listesi |

4. **Zone Resources:** `Include` › `All zones from an account` › hesabınız.
5. **Continue to summary** › **Create Token**.
6. Çıkan uzun metni kopyalayın. Cloudflare onu bir daha göstermez. Bu bir şifre gibidir; kimseyle
   paylaşmayın.

### 2. Arayüzü açın ve hesabınızı tanıtın

```bash
./cfdns tui                            # Windows: .\cfdns.exe tui
```

İlk açılışta program 3 adımlık bir kurulum açar. Hesaba kısa bir ad verin (ör. `ornek`) ve token'ı
yapıştırın (**Token'ı buraya yapıştıracağım** seçeneği). Bağlantı testi `✓ bağlı` derse hazırsınız.

- Ana menüde **↑↓** ve **Enter**, **1-6** tuşları ya da fare kullanılır.
- Her düğmenin kısayolu parantez içinde yazar: `[ Önizle (P) ]`.
- **F1** yardımı açar. **Esc** bir önceki ekrana döner.
- Ana menüde **Q**, her ekranda **Ctrl+C** programdan çıkar; program önce sorar.
- Pencere en az 80 sütun x 24 satır olmalıdır.

Terminali hiç kullanmadıysanız adım adım anlatım:
[docs/KULLANIM.md › Hiç terminal kullanmadıysanız](docs/KULLANIM.md#hiç-terminal-kullanmadıysanız).

### Komut satırından hesap eklemek (isteğe bağlı)

Token'ı ayar dosyasına yazmak istemiyorsanız onu bir ortam değişkenine koyun ve profili o değişkene
bağlayın. Ayar dosyasına yalnız değişkenin **adı** yazılır.

```bash
export CF_API_TOKEN_ORNEK='token-buraya'
cfdns profiles add ornek --token-env CF_API_TOKEN_ORNEK
cfdns profiles verify ornek
```

```powershell
$env:CF_API_TOKEN_ORNEK='token-buraya'
.\cfdns.exe profiles add ornek --token-env CF_API_TOKEN_ORNEK
.\cfdns.exe profiles verify ornek
```

> `export` ve `$env:` yalnız o terminal penceresi açıkken geçerlidir. Pencereyi kapatınca cfdns
> "token eksik" der. Kalıcı yapmak için:
>
> - Linux: `export` satırını `~/.bashrc` dosyasının sonuna ekleyin.
> - macOS: `export` satırını `~/.zshrc` dosyasının sonuna ekleyin.
> - Windows: `setx CF_API_TOKEN_ORNEK "token-buraya"` yazın ve yeni bir terminal açın.
>
> Bununla uğraşmak istemiyorsanız arayüzdeki **Token'ı buraya yapıştıracağım** yolunu seçin.

Birden fazla hesap ve diğer yollar: [docs/CLI.md › Profiller](docs/CLI.md#profiller).

---

## Örnek: belirli bir MX'i kullanan alan adlarında DMARC'ı standartlaştırın

**Hedef:** Apex MX kaydı `mail.example.net` olan her alan adında `_dmarc` TXT kaydını
`v=DMARC1; p=none; sp=none; adkim=r; aspf=r` yapmak.

- DMARC kaydı yoksa eklenir.
- `_dmarc`'ta ne yazarsa yazsın yeni değere getirilir.
- Birden fazla TXT varsa teke indirilir; fazlası silinir.

### Arayüzle

1. Ana menüde **1** (Yeni iş: kural yaz).
2. Başlangıç listesinde **DMARC'ı standartlaştır**'ı seçin: `↓` dört kez, `Enter`.
3. E-posta sunucusunu yazın: `mail.example.net`, `Enter`.
4. DMARC değeri hazır gelir. `Enter` ile kabul edin.
5. **P** (Önizle). Program iş adını sorar, sonra ne değişeceğini gösterir. Bu adımda hiçbir şey
   değişmez.
6. **A** (Uygula…), `evet` yazın, `Enter`.

Kısa yol: **3 Alan adlarım** ekranında bir alan adı seçip `[ DMARC işi başlat (N) ]` deyin.
MX değeri o satırdan dolu gelir.

### Aynı iş, dosyayla

```toml
name = "dmarc-standart"
account = "ornek"                # profil adı

[[rules]]
[[rules.conditions]]
type = "MX"
name = "@"
content = { mode = "exact", value = "mail.example.net" }

[[rules.actions]]
kind = "upsert"                  # kaydı bu değere getir, yoksa ekle
type = "TXT"
name = "_dmarc"
content = "v=DMARC1; p=none; sp=none; adkim=r; aspf=r"
select = { mode = "any" }        # hangisi: fark etmez
on_missing = "create"            # yoksa: ekle
on_duplicates = "collapse"       # birden çoksa: teke indir (fazlası SİLİNİR)
```

Aynı iş [`jobs/dmarc-standart.toml`](jobs/dmarc-standart.toml) dosyasında hazır durur. O dosya eski
(tek kurallı) biçimde yazılmıştır; iki biçim de geçerlidir ve aynı sonucu verir.

```bash
cfdns plan  --job jobs/dmarc-standart.toml   # önizleme; hiçbir şey değişmez
cfdns apply --job jobs/dmarc-standart.toml   # özet gösterir, "evet" ister
cfdns runs                                   # yapılan işlemler ve run_id'leri
cfdns rollback <run_id>                      # gerekirse geri al
```

> Teke indirme, `_dmarc`'taki DMARC olmayan TXT'leri de siler (orada ikinci bir TXT DMARC'ı
> bozar). Silme istemiyorsanız `on_duplicates = "conflict"` yazın; o alan adı atlanıp raporlanır.

Bu işin CLI ile adım adım hali: [docs/CLI.md › Örnek akış](docs/CLI.md#örnek-akış-dmarc).

---

## Diğer örnekler

Her örnek [docs/IS-DOSYASI.md](docs/IS-DOSYASI.md) içinde ayrıntılı anlatılır. Arayüzde aynı
işler **1 Yeni iş** › başlangıç listesinden kurulur.

### Her alan adında A kaydını değiştir

Herhangi bir addaki A `203.0.113.10` ise `198.51.100.20` yapılır. Başka değerdeki A kayıtlarına
dokunulmaz. Arayüzde: **A kaydı IP'sini değiştir**.

```toml
name = "a-kaydi-degistir"
account = "ornek"

[[rules]]
name = "A taşıma"

[[rules.actions]]
kind = "replace"
type = "A"
name = "*"                       # her ad (apex dahil)
select = { mode = "exact", value = "203.0.113.10" }
content = "198.51.100.20"
```

### Çapraz kural: A'ya bak, TXT'yi ayarla

Yalnız `ornek.com.tr`'de ve A @ `203.0.113.10` ise SPF kaydı güncellenir ya da eklenir.
Arayüzde: **Çapraz: X ise Y'yi ayarla**.

```toml
name = "capraz-kural"
account = "ornek"

[zones]
include = ["ornek.com.tr"]

[[rules]]
name = "A'ya göre SPF"

[[rules.conditions]]
type = "A"
name = "@"
content = { mode = "exact", value = "203.0.113.10" }

[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "@"
content = "v=spf1 ip4:203.0.113.10 -all"
select = { mode = "prefix", value = "v=spf1" }   # yalnız SPF'e dokun
```

### Bulunan her kayıt için

A `203.0.113.10` olan her ad (`@`, `www`, `api` …) için aynı adda ayrı bir TXT yazılır.
Arayüzde: **Bulunan her kayıt için …**.

```toml
name = "her-eslesme"
account = "ornek"

[[rules]]
[[rules.conditions]]
type = "A"
name = "*"
content = { mode = "exact", value = "203.0.113.10" }

[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "{match.sub}"             # eşleşen kaydın adı
content = "tasinacak-ip={match.content}"
select = { mode = "prefix", value = "tasinacak-ip=" }
for_each = 1                     # 1. koşulun bulduğu her kayıt için
```

Hazır dosyalar: [`jobs/`](jobs/) klasörü. Yorumlu boş bir iş dosyası için:
`cfdns job new --out benim-isim.toml`.

---

## Güvenlik

- **Önce önizleme.** Önizleme, arama ve listeler hiçbir şeyi değiştirmez.
- **Sormadan değişmez.** Değişiklik yalnız `evet` yazınca yapılır. CLI'da `--yes` bunu bilerek atlar.
- **Son kontrol.** Her kayıt uygulanmadan hemen önce yeniden okunur. Arada değişmişse dokunulmaz.
- **Her şey günlükte.** Her değişikliğin önceki ve sonraki hali kaydedilir.
- **Geri alma.** Arayüzde **5 Geçmiş** › `[ Geri al… ]`, komut satırında `cfdns rollback <run_id>`.
  Geri alma da önce önizlenir ve onay ister.
- **Token gizli.** Token ekranda, günlükte ya da hata mesajında hiç görünmez.

Ayrıntılar: [docs/GUVENLIK.md](docs/GUVENLIK.md).

---

## Daha fazlası

| Belge | İçinde ne var |
|-------|---------------|
| [docs/KURULUM.md](docs/KURULUM.md) | Her sistem için kurulum, PATH'e ekleme, SHA256 doğrulama |
| [docs/KULLANIM.md](docs/KULLANIM.md) | Arayüz: ekranlar, tuşlar, adım adım rehberler, "Hiç terminal kullanmadıysanız" |
| [docs/IS-DOSYASI.md](docs/IS-DOSYASI.md) | İş dosyası referansı: kurallar, koşullar, eylemler, desenler, yer tutucular |
| [docs/CLI.md](docs/CLI.md) | Komutlar, çıkış kodları, ortam değişkenleri, ayar ve günlük yolları |
| [docs/GUVENLIK.md](docs/GUVENLIK.md) | Güvenlik önlemleri, günlük biçimi, geri almanın ayrıntıları |

---

## Kaynaktan derleme

Rust 1.88 ya da daha yenisi gerekir ([rustup.rs](https://rustup.rs)).

```bash
git clone https://github.com/taygun08/cfdns.git
cd cfdns
cargo install --locked --path .
cfdns --help
```

- Program `~/.cargo/bin/cfdns` olarak kurulur (Windows'ta `%USERPROFILE%\.cargo\bin\cfdns.exe`).
- OpenSSL gerekmez; TLS için rustls kullanılır.
- Testler: `cargo test --locked`. Arayüz tasarım belgeleri: `docs/TUI-TASARIM.md`,
  `docs/TUI-TASARIM-v2.md`.

## Lisans

MIT. Ayrıntılar [LICENSE](LICENSE) dosyasında.
