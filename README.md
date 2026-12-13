# cfdns — Cloudflare toplu DNS kaydı aracı

`cfdns`, bir ya da birden fazla Cloudflare hesabındaki **tüm zone'larda** DNS kayıtlarını
denetlemek ve **koşullu, toplu** olarak değiştirmek için yazılmış bir Rust aracıdır (TUI + CLI).

- Birden fazla hesap (profil), token ya da Global API Key ile
- Koşullu zone seçimi (ör. "apex MX kaydı `mail.example.net` olanlar")
- `upsert` / `replace` / `delete` aksiyonları, her kayıt tipi
- Önce **dry-run plan**, sonra seçmeli uygulama (onaylı)
- Her değişiklik için **append-only log** (JSONL + okunur log), run bazında klasör
- Bir run'ı **geri alma** (rollback)

---

## İndirme ve kurulum

Hazır derlenmiş sürümler **[Releases sayfasında](https://github.com/taygun08/cfdns/releases/latest)**.
Kurulum programı yoktur: arşivi açın, içindeki `cfdns` (Windows'ta `cfdns.exe`) programını çalıştırın.
Ek bir şey (Rust, OpenSSL, Visual C++ paketi…) kurmanız gerekmez.

### Hangi dosyayı indirmeliyim?

| Sisteminiz | İndirilecek dosya |
|------------|-------------------|
| Windows 10/11 (çoğu bilgisayar) | `cfdns-<sürüm>-x86_64-pc-windows-msvc.zip` |
| Windows on ARM (ör. Snapdragon dizüstüler) | `cfdns-<sürüm>-aarch64-pc-windows-msvc.zip` |
| macOS — Apple Silicon (M1/M2/M3/M4…) | `cfdns-<sürüm>-aarch64-apple-darwin.tar.gz` |
| macOS — Intel işlemcili Mac | `cfdns-<sürüm>-x86_64-apple-darwin.tar.gz` |
| Linux — 64 bit PC/sunucu (x86_64 / amd64) | `cfdns-<sürüm>-x86_64-unknown-linux-musl.tar.gz` |
| Linux — ARM 64 bit (aarch64 / arm64; ör. Raspberry Pi 4/5 64 bit, ARM sunucular) | `cfdns-<sürüm>-aarch64-unknown-linux-musl.tar.gz` |

İşlemciyi bilmiyorsanız: macOS'ta sol üstteki Apple menüsü › **Bu Mac Hakkında** ("Yonga: Apple M…" ise Apple
Silicon, "İşlemci: Intel…" ise Intel); Linux'ta `uname -m` (`x86_64` ya da `aarch64`); Windows'ta
**Ayarlar › Sistem › Hakkında › Sistem türü** ("x64 tabanlı işlemci" ya da "ARM tabanlı işlemci").
Linux sürümleri statik derlenmiştir; her dağıtımda (Ubuntu, Debian, Fedora, Alpine, Arch…) çalışır.

Her arşivde: program, bu README, `LICENSE`, `config.example.toml` (örnek ayar dosyası) ve `jobs/`
(örnek iş dosyaları).

### Windows

1. `…-x86_64-pc-windows-msvc.zip` dosyasını indirin, sağ tık › **Tümünü ayıkla**.
2. Açılan klasörde boş bir yere **Shift + sağ tık › Terminalde aç** (ya da Windows Terminal'i açıp
   `cd` ile klasöre gidin).
3. `.\cfdns.exe tui` yazıp Enter'a basın. (Komut satırı kullanımı: `.\cfdns.exe --help`.)

- **SmartScreen** "Windows bilgisayarınızı korudu" derse: program imzasız olduğu için çıkar;
  **Ek bilgi › Yine de çalıştır**. Emin olmak için aşağıdaki SHA256 doğrulamasını yapın.
- En iyi görünüm için **Windows Terminal** önerilir (Windows 11'de varsayılan). Eski konsolda
  simgeler bozuk görünürse `$env:CFDNS_ASCII='1'` ile ASCII kipine geçin.
- Her yerden `cfdns` yazarak çalıştırmak için `cfdns.exe`'yi bir klasöre (ör.
  `%LOCALAPPDATA%\Programs\cfdns`) koyup o klasörü **Ortam Değişkenleri › Path**'e ekleyin.

### macOS

```bash
cd ~/Downloads
tar -xzf cfdns-*-aarch64-apple-darwin.tar.gz      # Intel Mac: x86_64-apple-darwin
cd cfdns-*-aarch64-apple-darwin
xattr -d com.apple.quarantine cfdns              # Gatekeeper engelini kaldırır ("No such xattr" derse sorun yok)
./cfdns tui
```

- Program imzasız olduğundan `xattr` satırı olmadan macOS "geliştirici doğrulanamadı" diyebilir.
  Alternatif: Finder'da `cfdns`'e sağ tık › **Aç** › **Aç**; ya da **Sistem Ayarları › Gizlilik ve
  Güvenlik › Yine de Aç**.
- `chmod` gerekmez; çalıştırma izni arşivde gelir.
- Her yerden `cfdns` yazmak için: `sudo mv cfdns /usr/local/bin/` (ya da `~/.local/bin` gibi PATH'teki
  bir klasöre taşıyın).

### Linux

```bash
tar -xzf cfdns-*-x86_64-unknown-linux-musl.tar.gz   # ARM: aarch64-unknown-linux-musl
cd cfdns-*-x86_64-unknown-linux-musl
./cfdns tui
```

- `chmod` gerekmez. Her yerden çalıştırmak için `install -Dm755 cfdns ~/.local/bin/cfdns`
  (`~/.local/bin` PATH'te olmalı) ya da `sudo install -m755 cfdns /usr/local/bin/`.

### İndirilen dosyayı doğrulama (SHA256)

Release'teki `SHA256SUMS.txt` her arşivin özetini içerir:

```bash
# Linux
sha256sum -c --ignore-missing SHA256SUMS.txt
# macOS
shasum -a 256 -c --ignore-missing SHA256SUMS.txt
```

```powershell
# Windows (PowerShell): çıkan değeri SHA256SUMS.txt'deki satırla karşılaştırın
Get-FileHash .\cfdns-*-x86_64-pc-windows-msvc.zip -Algorithm SHA256
```

### İlk adımlar

`cfdns tui` (ya da yalnızca `cfdns`) etkileşimli arayüzü açar; hesap yoksa 3 adımlık kurulum sizi
Cloudflare token'ı oluşturmaya ve hesabınızı tanıtmaya yönlendirir (bkz.
[Hiç terminal kullanmadıysanız](#hiç-terminal-kullanmadıysanız-adım-adım)). `cfdns --version` sürümü,
`cfdns --help` tüm komutları gösterir.

### Kaynaktan derleme (alternatif)

```bash
# Rust 1.88+ araç zinciri gerekir (https://rustup.rs)
git clone https://github.com/taygun08/cfdns.git
cd cfdns
cargo install --locked --path .
cfdns --help
```

İkili `~/.cargo/bin/cfdns` (Windows'ta `%USERPROFILE%\.cargo\bin\cfdns.exe`) olarak kurulur.
OpenSSL gerekmez (TLS için rustls kullanılır).

## Cloudflare API token oluşturma

1. Cloudflare paneli → sağ üst profil → **My Profile → API Tokens → Create Token**
2. **Create Custom Token** seçin.
3. **Permissions**:
   - `Zone` → `Zone` → **Read**
   - `Zone` → `DNS` → **Edit**
   - (opsiyonel, `cfdns accounts` için) `Account` → `Account Settings` → **Read**
4. **Zone Resources**: `Include` → `All zones from an account` → ilgili hesap (ör. *ornek*).
   Böylece token sadece o hesabın zone'larına erişir.
5. Token'ı kopyalayın; bir daha gösterilmez.

> Token hiçbir zaman log'a, hata mesajına ya da ekrana yazılmaz.
> Global API Key de desteklenir ama önerilmez.

## Yapılandırma ve profiller

Config dosyasının varsayılan yeri sisteme göre değişir (`CFDNS_CONFIG` ortam değişkeni ya da
`--config` ile değiştirilebilir; `cfdns profiles list` kullanılan yolu yazar):

| Sistem | Config dosyası | Log kökü (varsayılan) |
|--------|----------------|------------------------|
| Linux | `~/.config/cfdns/config.toml` (`$XDG_CONFIG_HOME` ayarlıysa onun altında) | `~/.local/share/cfdns` (`$XDG_DATA_HOME`) |
| macOS | `~/Library/Application Support/cfdns/config.toml` | `~/Library/Application Support/cfdns` |
| Windows | `%APPDATA%\cfdns\config.toml` (ör. `C:\Users\<ad>\AppData\Roaming\cfdns`) | `%APPDATA%\cfdns` |

Bu belgede kısaca Linux yolları (`~/.config/cfdns`, `~/.local/share/cfdns`) kullanılır; macOS ve
Windows'ta yukarıdaki karşılıklarını okuyun. Örnek: [`config.example.toml`](config.example.toml).

Önerilen yol, token'ı bir ortam değişkeninde tutmak:

```bash
# Profil ekle (config'e sadece değişken ADI yazılır)
cfdns profiles add ornek --token-env CF_API_TOKEN_ORNEK

# Token'ı shell'e ver (ör. ~/.zshrc ya da bir secret manager)
export CF_API_TOKEN_ORNEK='...'
# Windows PowerShell: $env:CF_API_TOKEN_ORNEK='...'   (kalıcı: setx CF_API_TOKEN_ORNEK "..." + yeni terminal)

# Doğrula
cfdns profiles verify ornek
cfdns profiles list          # token değil, sadece kaynağı gösterir: env:CF_... / config / eksik
```

Alternatif: token'ı config'e yazmak (Linux/macOS'ta dosya izni otomatik `600` yapılır; Windows'ta
dosya kullanıcı klasörünüzde durur, ayrıca izin ayarlanmaz):

```bash
cfdns profiles add musteri-x --token-stdin < token.txt
cfdns profiles add musteri-x --token-stdin      # terminalden: yazılan token ekranda görünmez
```

`profiles verify`, hesap sahipli (account-owned) token'lar için profilde `account_id` varsa
`/accounts/<id>/tokens/verify` ucunu da dener; token durumu `active` değilse çıkış kodu `2` olur.

Diğer seçenekler: `--account-id ID` (token birden fazla hesaba erişiyorsa tek hesaba kısıtlar),
`--description "..."`, var olan profili güncellemek için `--force`.

**Kimlik bilgisi öncelik sırası** (profil başına):

1. `api_token` (config'te düz metin)
2. `api_token_env` (adı verilen ortam değişkeni)
3. `email` + `api_key` / `api_key_env` (Global API Key)
4. `CF_API_TOKEN_<PROFIL_ADI_BUYUK>` (son çare; ör. `CF_API_TOKEN_ORNEK`)

Boş ortam değişkenleri yok sayılır. Config dosyası başkalarınca okunabilir durumdaysa ve
düz metin token içeriyorsa `cfdns` uyarı verir (Linux/macOS; Windows'ta bu denetim yapılmaz).

Config alanları:

| Alan | Açıklama |
|------|----------|
| `log_dir` | Log kökü (varsayılan: Linux `~/.local/share/cfdns`, macOS/Windows config ile aynı klasör) |
| `concurrency` | Aynı anda API isteği sayısı, 1–16 (varsayılan 4) |
| `[accounts.<ad>]` | Profil: `api_token`, `api_token_env`, `email`, `api_key`, `api_key_env`, `account_id`, `description` |

> Not: `profiles add` config'i yeniden yazar; elle eklenmiş yorumlar korunmaz.

## Denetim komutları

```bash
cfdns accounts -p ornek                            # token'ın gördüğü hesaplar
cfdns zones -p ornek                               # zone listesi
cfdns zones -p ornek --mx                     # + her zone'un apex MX kayıtları
cfdns records -p ornek -t TXT --name _dmarc   # tüm zone'larda _dmarc TXT kayıtları
cfdns records -p ornek -t MX --zones '*.com.tr' --content-contains example
cfdns records -p ornek -t TXT --name _dmarc --json > dmarc.json
```

## Örnek: belirli bir e-posta sağlayıcısını kullanan domainlerde DMARC standardizasyonu (adım adım)

Hedef: `ornek` hesabındaki tüm domainlerden **apex MX kaydı `mail.example.net` olanlarda** (yani bu e-posta sağlayıcısını kullananlarda)
`_dmarc` TXT kaydını `v=DMARC1; p=none; sp=none; adkim=r; aspf=r` yapmak; DMARC yoksa oluşturmak.
`_dmarc` adı yalnız DMARC içindir; bu yüzden iş "hangisi = **fark etmez**" (`select = { mode = "any" }`)
ve "birden çoksa = **teke indir**" (`on_duplicates = "collapse"`) kullanır: oradaki TXT **ne olursa
olsun** (eski politika, bozuk/eski bir not) yeni değere getirilir, fazlası silinir.

Job dosyası hazır: [`jobs/dmarc-standart.toml`](jobs/dmarc-standart.toml) (yenisini üretmek için `cfdns job new --out benim-isim.toml`).

**1. Ön kontrol** — hangi domainler etkilenecek?

```bash
cfdns zones -p ornek --mx | grep -i mail.example.net
```

**2. Plan (dry-run)** — hiçbir şey değişmez:

```bash
cfdns plan --job jobs/dmarc-standart.toml
cfdns plan --job jobs/dmarc-standart.toml --all            # değişmeyenler dahil hepsi
cfdns plan --job jobs/dmarc-standart.toml --out plan.json  # planı dosyaya da yaz
```

Çıktıda koşulu sağlayan zone'lar, her zone için `CREATE` / `UPDATE` / `DELETE` kalemleri
(`"eski" -> "yeni"`) ve bir özet satırı görünür. `_dmarc`'ta birden fazla TXT olan zone'larda kayıt
**teke indirilir**: zaten istenen değerdeki kayıt (yoksa ilk `v=DMARC1` kaydı, o da yoksa ilki)
güncellenip kalır, **diğerleri silinir** — `_dmarc`'taki DMARC olmayan TXT'ler de (örn.
`baska-dogrulama=1`; `_dmarc`'ta ikinci bir TXT DMARC'ı bozar). Silmeleri istemiyorsanız önizlemede
o kalemleri işaretten çıkarın ya da job'da `on_duplicates = "conflict"` yapın (birden fazlaysa dokunmaz,
`CONFLICT` raporlar). Yalnız DMARC kayıtlarına dokunmak için dar seçim:
`select = { mode = "prefix", value = "v=DMARC1" }`.

**3. Uygula** — plan tekrar üretilir, özet gösterilir ve `evet` yazmanız istenir:

```bash
cfdns apply --job jobs/dmarc-standart.toml
cfdns apply --job jobs/dmarc-standart.toml --only ornek.com,ornek2.com.tr   # önce birkaç zone'da dene
cfdns apply --job jobs/dmarc-standart.toml --yes                           # onaysız (script/CI)
```

Her kayıt uygulanmadan hemen önce Cloudflare'den yeniden okunur; plan sonrası değişmişse (içerik,
ttl, proxied, priority ya da yorum — drift) uygulanmaz ve hata olarak loglanır. Aynı isimdeki
kalemler (örn. CNAME sil + A oluştur) plan sırasıyla seri, farklı isimler paralel uygulanır.
Yanıtı alınamayan isteklerde (zaman aşımı/5xx) sonuç Cloudflare'den tekrar okunarak doğrulanır;
doğrulanamazsa kalem `[belirsiz]` işaretiyle `failed` yazılır. Sonunda `run_id`, run dizini ve log yolu yazdırılır.

`--only` içindeki bir zone planda yoksa (yazım hatası) hiçbir şey uygulanmaz ve hata verilir.
Uygulama sırasında **Ctrl+C**: yeni kalem başlatılmaz, uçuştaki istekler tamamlanıp loglanır (ikinci
Ctrl+C zorla çıkar).

Çıkış kodları (`plan`, `apply`, `rollback`):

| Kod | Anlam |
|-----|-------|
| `0` | başarılı |
| `1` | genel hata (config, ağ, geçersiz job, `--only` eşleşmedi...) |
| `2` | en az bir kalem başarısız |
| `3` | planda işlenemeyen kalem var (conflict / zone okunamadı); bunlara dokunulmadı |
| `130` | kullanıcı iptali (Ctrl+C); başlatılmamış kalemler uygulanmadı |

**4. Log** — ne değişti?

```bash
cfdns runs                              # tüm run'lar (yeni → eski)
cfdns log --run 20261211T100000Z-dmarc-standart
cfdns log -n 100                        # tüm run'lardan son 100 kayıt
less ~/.local/share/cfdns/changes.log
```

Örnek log satırı:

```
2026-12-11T10:00:00Z [20261211T100000Z-dmarc-standart] ornek ornek.com UPDATE done TXT _dmarc.ornek.com "v=DMARC1; p=reject" -> "v=DMARC1; p=none; sp=none; adkim=r; aspf=r" (id=abc123)
```

**5. Geri alma** (gerekirse):

```bash
cfdns rollback 20261211T100000Z-dmarc-standart
```

Run'daki başarılı değişikliklerin tersi planlanır (create → delete, update → eski içerik ve yorum,
delete → yeniden oluştur). Kayıt run'dan sonra başka biri tarafından değiştirilmişse ya da silinen
DMARC/SPF/CNAME'in yerine başka bir kayıt gelmişse o kalem `CONFLICT` olur ve dokunulmaz.
Sonucu loglanmamış kalemler (yarıda kesilen apply'da sadece `intent`'i olanlar, `[belirsiz]` failed'lar)
de canlı durumla değerlendirilir ve planda "belirsiz kalem" notuyla gösterilir.
Rollback da ayrı bir run olarak loglanır (`runs` çıktısında `GERİ_ALINAN` sütunu).

## İş dosyası referansı

Bir iş (job) sırayla değerlendirilen **kurallardan** oluşur. Her kural tek bir cümledir:

> **EĞER** &lt;koşullar (VE / VEYA)&gt; **İSE** → &lt;eylemler&gt;

Koşul bir kayıt tipine (ör. A), eylem başka bir kayıt tipine (ör. TXT) bakabilir — yani
"x alan adında A @ = 1.2.3.4 ise TXT'yi şu yap" gibi **çapraz kurallar** yazılabilir.
Hazır örnekler: `jobs/ornek-a-kaydi-degistir.toml`, `jobs/ornek-capraz-kural.toml`,
`jobs/ornek-her-eslesme.toml`, `jobs/dmarc-standart.toml` (eski tek kurallık biçim, hâlâ geçerli).

**Değerlendirme kuralları**

- Her alan adının kayıtları **bir kez** okunur. Kurallar sırayla ama **hepsi aynı ilk duruma göre**
  değerlendirilir: bir kuralın planladığı değişiklik, sonraki kuralın koşulunu etkilemez
  (ör. kural 1'in oluşturacağı TXT, kural 2 için "yok" sayılır).
- Kapsam: kural kendi `zones`'unu verirse o, yoksa işin `[zones]`'u geçerlidir; kapsam dışındaki
  alan adında kural atlanır. `enabled = false` olan kural atlanır.
- İki eylem (aynı ya da farklı kuraldan) **aynı kaydı** hedeflerse ikincisi `conflict` olur ve
  uygulanmaz. Kayıt henüz yoksa da aynı kural geçerlidir: iki eylem aynı yere (aynı tip ve ad,
  birinin `select`'i ötekinin oluşturacağı içeriğe uyuyorsa) kayıt **oluşturacaksa** ikincisi
  `conflict` olur (ör. "SPF ekle" + "SPF yoksa varsayılan").
- Eylemsiz kural geçerlidir: yalnızca rapor üretir ("hangi alan adlarında A 1.2.3.4 var?").
- Planda (CLI tablosu `KURAL` sütunu `kural.eylem`, kalem notları `Kural 2 'ad' — …`) her kalemin
  hangi kuraldan geldiği görünür.

### Tam referans

```toml
name = "ornek-is"               # zorunlu — log'larda ve run_id'de görünür
description = "..."             # opsiyonel
account = "ornek"               # zorunlu — config profil adı (--profile ezer)
account_id = "0123456789abcdef" # opsiyonel — tek hesaba kısıtla (profil account_id'sini ezer)

[zones]                         # TÜM kurallar için varsayılan kapsam
include = ["*"]                 # glob listesi: "*", "*.com.tr", "ornek.com" (varsayılan ["*"])
exclude = ["test-*.com"]        # hariç tutulacaklar
active_only = true              # sadece 'active' zone'lar (varsayılan true)

[[rules]]                       # 0..n kural, sırayla
name = "DMARC standardı"        # opsiyonel — plan notlarında görünür
enabled = true                  # varsayılan true
match = "all"                   # all: koşulların HEPSİ (VE) | any: EN AZ BİRİ (VEYA); varsayılan all
zones = { include = ["*.com.tr"], exclude = [] }   # opsiyonel — yoksa [zones]

[[rules.conditions]]            # 0..n koşul (koşulsuz kural her alan adında sağlanır)
type = "MX"                     # kayıt tipi
name = "@"                      # isim deseni (aşağıya bakın); varsayılan "@"
quantifier = "any"              # any: en az biri | all: hepsi (en az 1 kayıt) | none: hiçbiri ("böyle kayıt YOK")
content = { mode = "exact", value = "mail.example.net", case_sensitive = false }

[[rules.actions]]
kind = "upsert"                 # (type,name) altındaki kaydı content'e getir; yoksa oluştur
type = "TXT"
name = "_dmarc"                 # SOMUT isim (desen olamaz); yer tutucu kullanılabilir
content = "v=DMARC1; p=none; rua=mailto:dmarc@{zone}"
select = { mode = "any" }       # hangi mevcut kayıtlar "sahiplenilir" (yazılmazsa any = "fark etmez"; TXT'de yalnız _dmarc gibi tek amaçlı adlarda)
on_missing = "create"           # create | skip
on_duplicates = "collapse"      # conflict (varsayılan) | collapse (teke indir: biri kalır, diğerleri SİLİNİR) | update_all
ttl = 3600                      # opsiyonel; yoksa güncellemede mevcut korunur, oluşturmada auto (1)
comment = "cfdns"               # opsiyonel
# proxied = false               # opsiyonel; sadece A/AAAA/CNAME
# priority = 10                 # opsiyonel; MX/SRV
# for_each = 1                  # opsiyonel; aşağıya bakın

[[rules.actions]]
kind = "replace"                # select ile eşleşen kayıtların içeriğini değiştir
type = "MX"
name = "@"                      # opsiyonel desen; yoksa tüm zone
select = { mode = "exact", value = "eski-mx.ornek.com" }
content = "yeni-mx.ornek.com"   # ayrıca {old} ve (regex select'te) {1}..{9}
ttl = 300                       # opsiyonel

[[rules.actions]]
kind = "delete"                 # select ile eşleşen kayıtları sil
type = "TXT"
name = "@"                      # opsiyonel desen; yoksa tüm zone
select = { mode = "contains", value = "eski-dogrulama=" }
```

**Eski biçim**: en üstte `[[conditions]]` / `[[actions]]` olan dosyalar (ör. `jobs/dmarc-standart.toml`)
yüklenirken tek kurala (`rules[0]`) çevrilir ve aynı planı üretir. İkisi birlikte kullanılamaz.
TUI/CLI bir işi kaydederken her zaman `[[rules]]` biçimini yazar.

### Kayıt isim desenleri (`name`)

| Desen | Anlamı | Örnek eşleşen |
|-------|--------|---------------|
| `@` | alan adının kendisi (apex) | `ornek.com` |
| `*` | alan adındaki **her** isim (apex dahil) | `ornek.com`, `www.ornek.com`, `a.b.ornek.com` |
| `www` | göreli tam isim | `www.ornek.com` |
| `*.mail`, `srv-*`, `srv-?` | glob (zone'a göreli isme uygulanır; apex = `@`) | `a.mail.ornek.com`, `srv-1.ornek.com` |
| `www.ornek.com.` | sonda nokta = mutlak isim | `www.ornek.com` |
| `*.ornek.com` | zone adıyla biten glob mutlak sayılır | `x.ornek.com` |
| `[*]` | literal joker kayıt (`*.ornek.com`) | `*.ornek.com` |
| `mail.{zone}.` | yer tutucu: koşul adında da işlenir | `mail.ornek.com` |

Koşullarda ve replace/delete'te `name` desen olabilir; **upsert'te somut olmalıdır** (joker kaydı
oluşturmak için `name = "[*]"`). `{www,api}` gibi seçenek sözdizimi desteklenmez (doğrulama hatası);
her ad için ayrı koşul/eylem yazın. Upsert'te mutlak ad alan adının dışını gösteriyorsa
(`www.baska.com.`) kalem `conflict` olur.

**Eski biçimdeki adlar**: eski (`[[conditions]]`/`[[actions]]`) dosyalarda isimler desen değildi;
`name = "*"` yalnız joker kaydı (`*.ornek.com`), `"*.mail"` literal adı gösterirdi. Bu dosyalar
yüklenirken desen karakterleri literal yapılır (`"*"` → `"[*]"`), plan değişmez.

### Yer tutucular

| Yer tutucu | Değer | Nerede |
|------------|-------|--------|
| `{zone}` | alan adı (`ornek.com`) | her yerde (eylem name/content/select, koşul değeri) |
| `{match.name}` | eşleşen kaydın tam adı (`www.ornek.com`) | sadece `for_each` olan eylemlerde |
| `{match.sub}` | eşleşen kaydın zone'a göreli adı (`www`; apex için `@`) | sadece `for_each` |
| `{match.content}` | eşleşen kaydın (normalize) içeriği | sadece `for_each` |
| `{match.type}` | eşleşen kaydın tipi (`A`) | sadece `for_each` |
| `{old}` | değiştirilen kaydın mevcut (normalize) içeriği | sadece replace `content` |
| `{1}`..`{9}` | select regex'inin yakalama grupları | sadece replace `content`, `select.mode = "regex"` |

Doğrulama: `{match.*}` `for_each` olmadan, `{old}`/`{1}` replace `content` dışında ya da regex'te
olmayan bir grup numarasıyla kullanılırsa iş geçersizdir (hata: `Kural 2, Eylem 1: …`). Bilinmeyen
yer tutucu (`{Zone}`, `{match.Sub}`) hatadır; regex değerlerindeki niceleyiciler (`\d{2}`, `{1,3}`)
yer tutucu sayılmaz.

`for_each` ayrıntıları:

- `{match.sub}` apex'te `@`'dır; bileşik adda apex'e indirgenir: `_meta.{match.sub}` → apex için
  `_meta`, `www` için `_meta.www`.
- DEĞİŞTİR/SİL'de `name` verilmezse eylem **eşleşen kaydın adıyla** sınırlıdır (zone geneline
  yayılmaz).
- `match = "any"` (VEYA) kuralında `for_each`'in gösterdiği koşul **sağlanmamışsa** eylem
  uygulanmaz (koşulun kısmi eşleşmeleri kullanılmaz; plan notu: `kosul k saglanmadi`).
- TXT'de `{old}`/`{match.content}`/`{1}` ile gelen değer tırnakla başlasa bile tek metin olarak
  tırnaklanır (değer kesilmez).

### Örnek 1 — herhangi bir alan adında A x ise y yap

Tüm alan adlarında, herhangi bir isimdeki A `203.0.113.10` → `198.51.100.20`. Zaten `198.51.100.20`
olan kayıtlar "değişiklik yok"; başka değerdeki A kayıtlarına dokunulmaz.

```toml
name = "a-kaydi-degistir"
account = "ornek"

[[rules]]
name = "A taşıma"

[[rules.actions]]
kind = "replace"
type = "A"
name = "*"
select = { mode = "exact", value = "203.0.113.10" }
content = "198.51.100.20"
```

### Örnek 2 — x alan adında A @ = x ise TXT'yi y yap (çapraz kural)

Yalnız `ornek.com.tr`'de ve yalnız A @ `203.0.113.10` ise apex SPF (TXT) güncellenir/oluşturulur.
Diğer alan adları etkilenmez; A farklıysa kural eşleşmez.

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
select = { mode = "prefix", value = "v=spf1" }
```

### Örnek 3 — her eşleşme için (`for_each`)

`for_each = k`: eylem, aynı kuraldaki k. koşulun **eşleştirdiği her kayıt için** ayrı uygulanır.
A `203.0.113.10` olan `@`, `www` ve `api` varsa üç ayrı TXT upsert'i planlanır. Aynı sonuca çıkan
örnekler (ör. aynı isimde iki eşleşen A) tek kaleme indirilir.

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
name = "{match.sub}"
content = "tasinacak-ip={match.content}"
select = { mode = "prefix", value = "tasinacak-ip=" }
for_each = 1
```

### Örnek 4 — VEYA, olumsuz koşul, birden fazla kural

```toml
name = "posta-duzeni"
account = "ornek"

# Google VEYA Microsoft MX kullanan alan adlarında SPF'te ~all -> -all
[[rules]]
name = "SPF sıkılaştır"
match = "any"

[[rules.conditions]]
type = "MX"
content = { mode = "contains", value = "google.com" }

[[rules.conditions]]
type = "MX"
content = { mode = "contains", value = "outlook.com" }

[[rules.actions]]
kind = "replace"
type = "TXT"
name = "@"
select = { mode = "regex", value = "^(v=spf1 .*) ~all$" }
content = "{1} -all"

# DMARC kaydı OLMAYAN alan adlarına ekle (olumsuz koşul)
[[rules]]
name = "DMARC yoksa ekle"

[[rules.conditions]]
type = "TXT"
name = "_dmarc"
quantifier = "none"
content = { mode = "prefix", value = "v=DMARC1" }

[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "v=DMARC1; p=none; rua=mailto:dmarc@{zone}"
select = { mode = "prefix", value = "v=DMARC1" }

# Eylemsiz kural: yalnız rapor (hangi alan adlarında eski IP var?)
[[rules]]
name = "eski IP raporu"

[[rules.conditions]]
type = "A"
name = "*"
content = { mode = "exact", value = "203.0.113.10" }
```

**Eşleşme (`content` / `select`)**: `mode` = `any` (her şey) | `exact` | `prefix` | `contains` | `regex`;
`value`; `case_sensitive` (varsayılan `false`). Karşılaştırmalar normalize edilmiş içerikle yapılır:
TXT'de dış tırnaklar ve `"a" "b"` parçaları birleştirilir (tırnaklı/tırnaksız aynı sayılır),
MX/CNAME/NS'de küçük harf ve sondaki nokta yok sayılır. TXT içerikleri Cloudflare'e tırnaklı yazılır.

Upsert davranışı: `select`'e uyan kayıt yoksa `on_missing`; bir tane varsa içerik aynıysa değişiklik yok,
farklıysa güncelleme (ttl/proxied/comment korunur); birden fazlaysa `on_duplicates`.
`collapse`'ta kalan kayıt: zaten istenen değerdeki, yoksa yeni değerle aynı `v=ETIKET`'i taşıyan
(örn. ilk `v=DMARC1`), o da yoksa ilki; diğerleri silinir.
Aynı isimde `select`'e uymayan diğer kayıtlara (ör. başka TXT'ler) dokunulmaz.

**TXT'de "hangisi = fark etmez" (`select = any`) ve tek amaçlı adlar.** `_dmarc`, `_mta-sts`,
`_smtp._tls` ve `<seçici>._domainkey` (alt alan adlı biçimleri dahil: `_dmarc.posta`,
`_dmarc.ornek.com.`, `_dmarc.{match.sub}`) yalnız tek bir işin TXT'sini taşır. Bu adlarda
"fark etmez" + "teke indir" (`select = any` + `on_duplicates = "collapse"`) **önerilen yoldur**:
oradaki TXT ne olursa olsun güncellenir, fazlası silinir; bu adlarda `select` yazılmazsa da
"fark etmez" sayılır. Diğer adlarda (`@`, `www` …) TXT/SPF upsert'te `select` **yazılmazsa hatadır**
(sessizce doğrulama TXT'lerini ezerdi); bilerek `select = { mode = "any" }` yazmak geçerlidir ama
aynı addaki **tüm** TXT'leri (SPF, doğrulama kayıtları …) yeni değere getirir; TUI bunu ⚠
uyarısıyla söyler ve `"v=spf1" ile başlayan` gibi dar seçim önerir (TUI'de "hangisi" hiç
seçilmemişse dosyadaki yazılmamış `select` gibi hatadır). Bu adlarda
`on_duplicates = "collapse"` + `select = any` **hatadır** (SPF/doğrulama TXT'leri silinirdi);
başka tiplerde de (A, MX …) collapse + any hatadır. Replace/delete'te `select = any` kabul edilmez.

> **"Hangisi"ne (`select`) ve koşul değerine `*` yazmayın.** Ad alanlarında `*` "her ad" demektir,
> ama `exact`/`prefix`/`contains` karşılaştırmasında `*` **literal** aranır: `exact "*"` içeriği tam
> olarak `*` olan kaydı seçer, mevcut `v=DMARC1; p=quarantine` kaydı seçime uymaz ve upsert yanına
> **ikinci** bir DMARC kaydı eklemeye çalışır (iki DMARC kaydı DMARC'ı geçersiz kılar). Bu yüzden
> tek başına `*`, `.*`, `%`, `?` bu kiplerde hatadır. DMARC için doğrusu "hangisi" =
> **fark etmez** (`select = { mode = "any" }`, `_dmarc` yalnız DMARC içindir; "teke indir" ile);
> yalnız DMARC kayıtlarına dokunmak isterseniz `v=DMARC1` ile başlayan. `@`'daki SPF için
> `v=spf1` ile başlayan (orada "fark etmez" doğrulama TXT'lerini de değiştirir). TUI'de "fark
> etmez" parçada "değeri ne olursa" diye görünür; regex'te `.*` zaten "herhangi" demektir. Ek emniyet: yeni TXT/SPF içeriği
> `v=ETIKET` ile başlıyor ve adda aynı etiketli ama seçime uymayan bir kayıt varsa motor ekleme
> yerine **çakışma** üretir; önizleme de eklenecek kalemde "Bu adda N TXT kaydı var ama
> "hangisi" seçimine uymadı" der. TUI'de değer/"hangisi" penceresine yalnızca `*` yazınca
> pencerede uyarı çıkar; **F2** uygun seçime çevirir: `_dmarc` gibi tek amaçlı adlarda ve TXT
> dışındaki AYARLA'da "fark etmez", diğer TXT adlarında `"v=spf1" ile başlayan` gibi önek.

## TUI (etkileşimli arayüz)

```bash
cfdns                # ya da: cfdns tui
cfdns tui --job jobs/dmarc-standart.toml --profile ornek
cfdns tui --no-mouse # fareyi kapat (terminalin kendi metin seçimi çalışır)
```

Arayüz, terminal programı hiç kullanmamış birinin de kullanabileceği şekilde tasarlanmıştır. İş
oluştururken hiçbir şey dayatılmaz: iş, **serbestçe yazılan kurallardan** oluşur; hazır şablonlar
yalnızca isteğe bağlı birer başlangıç noktasıdır.

- Her ekranın **1. satırı** ` cfdns ` rozeti, seçili hesap ve durumu (`✓ bağlı`), yüklü iş (`*` =
  kaydedilmemiş) ile başlar. Hesap adına tıklamak hesaplar ekranını açar.
- **2. satır** nerede olduğunuzu ve o ekranda bir şeyin değişip değişmeyeceğini söyler. Akış
  ekranlarında adım göstergesi çizilir (`Adım 2/4  ✓ Hazırla ─ ● Önizle ─ ○ Onay ─ ○ Sonuç  · Hiçbir
  şey değişmez`); değiştiren adımda ters renkli ` DEĞİŞİKLİK MODU ` yazar. Diğer ekranlarda tıklanabilir
  kırıntı vardır (`Ana menü › Geçmiş`).
- **3. satır** ekranın ne işe yaradığını, **4. satır** (`→ Şimdi: …`) şimdi ne yapmanız gerektiğini yazar.
- İçerik **başlıklı panellerdedir**. Odaktaki panelin kenarı kalın ve başlığında `▶` vardır
  (`┏▶ Alan adları ━━┓`); diğerleri yuvarlak köşelidir. Listeler başlık satırlı **tablolardır**; taşan
  listede sağ kenarda kaydırma çubuğu (`▲ █ │ ▼`) ve alt kenarda konum (`1-5 / 7`) görünür. İlerleme
  çubukları sayıyı da yazar (`34 / 66 MX ━━━━────`).
- Bütün eylemler en altta **düğme** olarak görünür: `[ Önizle (P) ]  [ Kaydet (S) ]  [ Geri ]`. Bazı
  panellerin alt kenarında da düğme vardır (`[Bundan kural yap (K)]`). Gizli kısayol yoktur; parantezdeki
  harf o düğmenin kısayoludur. Soluk ve `‹ ›` içinde görünen düğme o an kullanılamaz; tıklarsanız
  nedeni yazılır.
- Mesaj satırında ipucu ve mesajlar (`✓ başarılı`, `⚠ uyarı`, `✗ hata`) çıkar; sağında soluk bağlam
  bilgisi (`Kural 2/3 · E1`) olabilir.
- Uyarı şeridi (örn. `⚠ TEST SUNUCUSU: …`) yalnızca uyarı varken çizilir.

Pencere en az **80 sütun x 24 satır** olmalıdır; daha küçükse program çökmez, "Pencere çok küçük"
yazar ve pencere büyüyünce kaldığı yerden devam eder (uygulama sürüyorsa arka planda sürer). Geniş
pencerede (120x40 ve üstü) ek paneller açılır: ana menüde "Hesap özeti", iş düzenleyicide kurallar
tablosu, seçili parça ve canlı deneme.

### Kendi kuralınızı kurun (adım adım)

Şablon şart değildir; aşağıdaki üç örnek, sık istenen türden kuralları tuş tuş kurar. Ekran
alıntıları 80x24 terminalden alınmıştır (`«…»` = ters renkli, yani odaktaki öğe).

**Örnek 1 — herhangi bir alan adında A kaydı 1.2.3.4 ise 5.6.7.8 yap.**
`1` (Yeni iş) › `↓` `Enter` (*A kaydı IP'sini değiştir*). Pencereler sırayla açılır:
K1 değeri `1.2.3.4` yazıp `Enter`; E1 "seçim" K1'deki değerle dolu gelir, `Enter`; yeni değer
`5.6.7.8` yazıp `Enter`:

```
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

`F5` › **Canlı** sekmesi: `Y` ile kayıtlar bir kez okunur (yalnızca okur) ve kural yerelde denenir;
"neden?" satırı kuralın her alan adındaki sonucunu Türkçe yazar:

```
┃   Alan adı         Sonuç             Kayıt          Not                      ┃
┃ ▶ alpha.com.tr     ~ Güncellenecek   A www          Kural 1 'A taşıma' · E1  ┃
┃   beta.com         ~ Güncellenecek   A @            Kural 1 'A taşıma' · E1  ┃
┃ ── alpha.com.tr · neden? ────────────────────                                ┃
┃ K1: herhangi bir addaki A kayıtlarından en az biri tam olarak 1.2.3.4 → EVET ┃
┃ (bulunan: @=10.0.0.1, www=1.2.3.4)                                           ┃
┃ ✓ 3 eşleşti · ~ 4 güncellenecek · Kesin sonuç [ Önizle ]'de (kayıtlar        ┃
```

Kayıtlar okunduktan sonra değer pencereleri hesaptaki değerleri önerir
(`1.2.3.4   3 alan adı · 4 kayıt · @, api, …`). `P` (Önizle) ilk kez **iş adını** sorar (geçmişte ve
işlem numarasında bu ad görünür; öneri seçili gelir, yazdığınız onun yerine geçer), sonra önizleme,
`A` + `evet` ile onay ve sonuç gelir.

**Örnek 2 — beta.com'da A @ = 1.2.3.4 ise TXT kaydını "v=spf1 ip4:1.2.3.4 -all" yap (çapraz kural).**
`1` › `↓` `↓` `Enter` (*Çapraz: X ise Y'yi ayarla*). İlk pencere kapsamdır: `beta` yazın (liste
süzülür), `Tab` ile listeye geçin, **Space** ile işaretleyin, **Enter** = Tamam:

```
│ ╭ Kural 1 · Hangi alan adlarında? ─────────────────────────────────────────╮ │
│ │ ( ) İşin varsayılan kapsamı: tüm etkin alan adları                       │ │
│ │ (•) Yalnız şunlar:                                                       │ │
│ │ Ara [ beta_______________________________________ ] 1 / 67 gösteriliyor  │ │
│ │ ▶ [x] beta.com                                              ✓ etkin      │ │
│ │ Sonuç: bu kural 1 alan adına bakacak: beta.com                           │ │
 ↑↓ satır · Space işaretle · Enter tamam · Tab sonraki · Esc vazgeç
```

Sonra K1 değeri `1.2.3.4`, yeni TXT değeri `v=spf1 ip4:1.2.3.4 -all`, "hangisi" (değerden önerilen
`"v=spf1" ile başlayan`) `Enter`:

```
┃ EĞER [beta.com alan adında]                                                  ┃
┃ K1 [@] adlı [A] kayıtlarından [en az biri] [tam olarak 1.2.3.4] ise […]      ┃
┃ İSE E1 [AYARLA] [@] adlı [TXT] kaydı → [v=spf1 ip4:1.2.3.4 -all] […]         ┃
┃         hangisi ["v=spf1" ile başlayan] · yoksa [ekle] · birden çoksa        ┃
┃         [çakışma say]                                                        ┃
```

Koşul A'ya, eylem TXT'ye bakar; A farklıysa kural o alan adında uymaz. "Yalnız şunlar" seçip hiçbir
alan adı işaretlemezseniz pencere kapanmaz ve `✗ Henüz seçim yok` der (sessizce "her alan adı" olmaz).

**Örnek 3 — bulunan her kayıt için (`for_each`).** `N` (+ Kural) başlangıç listesini açar
("Boş kural" seçili gelir); `↓` `↓` `↓` `Enter` (*Bulunan her kayıt için …*). K1 değeri `1.2.3.4`,
yeni değer `eski-ip={match.content}`:

```
┃ K1 [her ad] adlı [A] kayıtlarından [en az biri] [tam olarak 1.2.3.4] ise     ┃
┃ İSE E1 [K1'in bulduğu HER kayıt için] [AYARLA] [{match.sub}] adlı [TXT]      ┃
┃         kaydı → [eski-ip={match.content}] […]                                ┃
┃         örn. K1 www.alpha.com.tr'yi bulursa → TXT www.alpha.com.tr =         ┃
┃         "eski-ip=1.2.3.4"                                                    ┃
```

Aynı işe VEYA ve olumsuz koşullu bir rapor kuralı da eklenebilir: `N` `Enter` (boş kural),
`[+ Koşul ekle]` ile `MX @ "google" içeren`, panel kenarındaki `[+ Koşul]` ile `TXT _dmarc "v=DMARC1"
ile başlayan`; `[VE]` parçasında `VEYA`, K2'nin nicelik parçasında `hiçbiri` seçilir. Önizlemenin
**Alan adları** sekmesi her kuralın her alan adındaki sonucunu koşul koşul anlatır:

```
│ Kural 3 'Google VEYA DMARC yok': EVET        │
│   K1: @ adlı MX kayıtlarından en az biri     │
│   "google" içeren → HAYIR                    │
│       bulunan: mail.example.net              │
│   VEYA K2: _dmarc adlı TXT kayıtlarından     │
│   hiçbiri "v=DMARC1" ile başlayan değil →    │
│   EVET                                       │
│       bulunan: (kayıt yok)                   │
```

İpuçları: yeni koşul/eylemin ilk penceresinde **Esc** eklemeyi geri alır (yarım satır kalmaz);
seçili kural boşken **Başlangıç… (B)** yeni kural eklemek yerine o kuralı doldurur; "Yalnız bul
(rapor)" ile başlayan kurala eylem eklenince "Rapor" adı kaldırılır.

### Kural kavramı

```text
İŞ (jobs/<ad>.toml)           ad, açıklama, hesap, Account ID, varsayılan kapsam
└─ KURALLAR (sıralı)          her biri: ad, ● açık / ○ kapalı, kendi kapsamı (isteğe bağlı)
   └─ Kural n
      ├─ EĞER [kapsam]                         boşsa işin kapsamı
      ├─ K1..Km  koşul satırları, [VE]/[VEYA]
      └─ İSE E1..Ek eylem satırları            yoksa: yalnızca rapor
```

- **Koşul (K)**: `K1 [@] adlı [A] kayıtlarından [en az biri] [tam olarak 203.0.113.10] ise`.
  Nicelik `hiçbiri` olumsuz koşuldur ("böyle bir kayıt YOKSA").
- **Eylem (E)**: `[AYARLA]` (kaydı bu değere getir, yoksa ekle) / `[DEĞİŞTİR]` / `[SİL]`.
  `[K1'in bulduğu HER kayıt için]` (**her eşleşen kayıt için**, `for_each`) eylemi koşulun bulduğu her
  kayda ayrı uygular; `{match.sub}` gibi yer tutucularla birlikte kullanılır.
- **Parça**: köşeli parantez içindeki her öğe; Enter ya da tıkla penceresi açılır, serbest yazılır ya
  da öneriden seçilir. Hiçbir alan kilitli değildir. `[? …]` doldurulması gereken parçadır.
- Kurallar sırayla ama hepsi alan adının **İLK** haline göre değerlendirilir; iki eylem aynı kaydı
  hedeflerse ikincisi önizlemede **çakışma** olur. Desenler, yer tutucular ve örnekler için yukarıdaki
  [İş dosyası referansı](#iş-dosyası-referansı) bölümüne ve TUI'de **F1 › Kurallar / Parçalar / Desenler /
  Yer tutucular** konularına bakın.

### Hiç terminal kullanmadıysanız: adım adım

**0. Programı açın.** Terminal uygulamasını açın (Linux: "Terminal"; macOS: Uygulamalar ›
İzlenceler › Terminal; Windows: "Terminal" / Windows Terminal), `cfdns` yazıp **Enter**'a basın
(program PATH'te değilse bulunduğu klasörde `./cfdns`, Windows'ta `.\cfdns.exe`). Programdan çıkmak için her zaman
**Q** (ana menüde) ya da **Ctrl+C** kullanabilirsiniz; program önce sorar.

**1. Kurulum (yalnızca ilk açılışta).** Henüz hesap yoksa program 3 adımlık kurulumla hesabınızı
tanıtır; panel başlığındaki gösterge hangi adımda olduğunuzu söyler (`1 / 3 ━━━───`).

```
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

- **Token oluşturun (2/3).** Ekrandaki adımları tarayıcıda izleyin: dash.cloudflare.com › sağ üstte
  kişi simgesi › **My Profile** › **API Tokens** › **Create Token** › **"Edit zone DNS"** şablonu ›
  izinler **Zone · DNS · Edit** ve **Zone · Zone · Read**, kapsam **All zones** › Create Token. Çıkan
  uzun metni kopyalayın (Cloudflare bir daha göstermez). Küçük pencerede metin kaydırılır.
- **Hesabı tanıtın (3/3).** Hesaba kısa bir ad verin (`ornek`). Token iki yoldan verilebilir:
  **Token'ı buraya yapıştıracağım** (ekranda yalnızca `********` görünür; ayar dosyasına yalnız sizin
  okuyabileceğiniz izinle yazılır) ya da **Ortam değişkeninden** (önerilen; token dosyaya yazılmaz:
  `Q` ile çıkın, `export CF_API_TOKEN_ORNEK='<token>'` — Windows PowerShell'de
  `$env:CF_API_TOKEN_ORNEK='<token>'` —, `cfdns`). Seçeneklerin üzerindeyken
  **←→**/**↑↓** seçer; yazmaya başlarsanız yazdığınız seçili yöntemin kutusuna gider.
- `[ Kaydet ve test et ]` (ya da **Ctrl+S**) hesabı kaydeder ve token'ı Cloudflare'e sorar. Sonuç
  "Bağlantı testi" panelinde (`✓ bağlı`), sonraki adımlar "Sırada ne var?" panelinde yazar;
  `[ Yeni iş: kural yaz ]` ile başlarsınız.

**2. Ana menü.** **↑↓** + **Enter**, **1-6** tuşları ya da fareyle tek tık.

```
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

**3. İşi yazın (Adım 1/4 — iş düzenleyici).** `1 Yeni iş: kural yaz` iş düzenleyiciyi açar. Panelde
başlangıç noktaları listelenir; ilki **Boş kural**dır. Seçtiğiniz yalnızca BİR kural ekler, her parçası
sonradan değişir:

| Başlangıç noktası | Eklenen kural |
|---|---|
| Boş kural | Kapsam, koşul ve eylemleri siz eklersiniz (`[+ Koşul]`, `[+ Eylem]`) |
| A kaydı IP'sini değiştir | Her alan adında A: eski IP → yeni IP |
| Çapraz: X ise Y'yi ayarla | Bir kayda bak (K1), başka bir kaydı ayarla (E1) |
| Bulunan her kayıt için … | K1'in bulduğu her kayda ayrı değişiklik (`{match.sub}`) |
| DMARC'ı standartlaştır / SPF'i güncelle / MX sunucusunu değiştir / Kayıt sil | v1 şablonlarının kural karşılıkları (DMARC: `_dmarc`'ta hangisi [değeri ne olursa] · birden çoksa [ilkini güncelle, diğerlerini SİL] — `jobs/dmarc-standart.toml` ile aynı) |
| Yalnız bul (rapor) | Eylemsiz kural: kimde var, listeler |

Bir başlangıç noktası seçince boş parçaların pencereleri sırayla açılır (**yürüyüş**); her **Enter**
yazdığınızı ya da önerilen değeri kabul eder, **Esc** yürüyüşü bitirir. Pencerede önceden dolu değer
ters renkle (seçili) görünür: ilk yazdığınız karakter onun yerine geçer, **←/→** ile seçim kalkar ve
yazdığınız eklenir; öneri listesinde ilk **↓** mevcut değerden sonrakine geçer. Alt satırdaki ipucu
Enter'ın o anda ne yaptığını yazar (kapsam listesinde `Space işaretle · Enter tamam`). Örnek: "herhangi bir alan
adında A kaydı 203.0.113.10 ise 198.51.100.20 yap" → `1`, `↓` `Enter` (A kaydı IP'sini değiştir), eski
IP yaz `Enter`, `Enter` (seçim K1'deki değerle dolu gelir), yeni IP yaz `Enter`, `P` (önizle).
"ornek.com.tr'de A @ = X ise TXT'yi Y yap" (çapraz kural) için **Çapraz** başlangıç noktası kapsamı,
K1 değerini, yeni TXT değerini ve "hangisi" seçimini sorar.

```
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
┃      [ Öneri: "v=spf1" ile başlayan ]                                         ┃
┗[+ Koşul (K)]━[+ Eylem (E)]━[Kopyala]━[Sil]━━━━━━━━━━━━━━━━━━━━━━ ✓ geçerli ┛
```

- Panel sekmeleri: **Cümle** (yukarıdaki), **Tablo** (aynı parçalar sütunlu), **Canlı** (kayıtlar
  izninizle bir kez okunur, kural yerelde denenir; diske yazılmaz) ve **TOML** (dosyada nasıl görüneceği).
  Canlı denemede `[Alan adı seç…]` ile yalnız birkaç alan adında (virgüllü, `*` desenli) deneyebilirsiniz;
  okunan kayıtlar oturum boyunca (aynı hesapla) yeniden kullanılır. Geniş pencerede (120x40 ve üstü)
  Canlı deneme ayrı bir alt paneldir.
- Hatalı ya da eksik parça `✗` ile işaretlenir; varsa `[ Öneri: … ]` düğmesi tek tuşla düzeltir. Hata
  varken `‹Önizle (P)›` devre dışıdır. `⚠` uyarıları (örn. `@`'da bilerek seçilmiş TXT "fark etmez",
  parçada `[⚠ değeri ne olursa]`) engellemez; `@`'da TXT "hangisi" hiç seçilmemişse ise `✗` hatadır.
- `[ Kaydet (S) ]` (ya da **Ctrl+S**) işi `jobs/` klasörüne `[[rules]]` biçiminde yazar (DNS'e dokunmaz).
  İşe ad verilmemişse önce ad sorulur. Eski biçimli dosyalar (`[[conditions]]`/`[[actions]]`) **Kural 1**
  olarak açılır, önizleme aynı kalır. Sorunlu (✗) bir taslak işin kendi dosyasının üzerine asla
  yazılmaz: çıkarken "Kaydet" seçilirse `*.taslak.toml` önerilir.
- Kayıt okuma sürerken `[Durdur (D)]` (Tab ile de ulaşılır) okumayı keser; düzenleyiciden çıkmak da
  okumayı durdurur. Hesap ya da Account ID değişince okunmuş kayıtlar bırakılır (başka hesabın
  sonucu gösterilmez).
- **Ctrl+Z / Ctrl+Y** taslakta geri / ileri; **Alt+↑/↓** kuralı ya da satırı taşır; **F5** Cümle ⇄ Canlı.

Başka ekranlardan da iş başlatılabilir: **Alan adlarım** › `[ DMARC işi başlat ]` (K1 seçili satırın
MX'iyle dolu), **DNS kaydı ara** › `[Bundan kural yap (K)]` (seçili kayıt K1 olur: tip, ad, tam değer) ve
`[ Bunlarla iş başlat ]`, **Kayıtlı işlerim** › `[ Düzenle ]`.

**4. Önizleme (Adım 2/4 — hiçbir şey değişmez).** Program alan adlarını Cloudflare'den yalnızca okur ve
ne olacağını tek cümleyle özetler. Her satır hangi kuraldan geldiğini (**Kural** sütunu) gösterir;
**Kurallar** sekmesi kural başına sayıları, **Alan adları** sekmesi her alan adında her kuralın neden
uyduğunu ya da uymadığını listeler. Seçili satırın **ÖNCE / SONRA** değerleri altta görünür; eski kayıtta
olup yenisinde olmayan parçalar (örn. DMARC `rua=`) uyarılır. Satırların `[x]` kutularıyla (Space ya da
tık) tek tek seçim yapılır; `[ JSON… ]` önizlemeyi dosyaya kaydeder; `[ İşi düzenle (E) ]` seçili kalemin
kuralına döner.

**5. Onay (Adım 3/4 — DEĞİŞİKLİK MODU).** Çift çizgili (`╔═╗`) pencere ne değişeceğini, kural kırılımını ve
riskleri bir kez daha yazar; `evet` yazıp **Enter**'a basmadan hiçbir şey değişmez. **Esc** = vazgeç.

**6. Uygulama ve sonuç (Adım 4/4).** Uygulama sürerken `[ Güvenli durdur ]` yeni istek başlatmaz,
sürmekte olanı bitirip kaydeder. Sonuç ekranında hangi satırın ne olduğu yazar; durdurduysanız kalanlar
için `[ Tekrar önizle ]` yeter (uygulananlar "zaten doğru" görünür).

**7. Geçmiş ve geri alma.** `5 Geçmiş ve geri alma` her işlemi tabloda listeler (`✓` bitti, `✗` hatalı
kalem var, `■` durduruldu, `⚠` yarım kaldı, `↺` geri alma). Ayrıntı panelinde başarı göstergesi ve
**Kurallar** satırı (kural başına başarılı değişiklik) görünür. `[ Ayrıntı ]` işlemin kalemlerini **kurala
göre gruplu** gösterir; kural bilgisi işlemin `plan.json` ve `job.toml` dosyalarından okunur (eski
işlemlerde hepsi "Kural 1" altında):

```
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

`[ Geri al… ]` önce bir **geri alma önizlemesi** hazırlar (`↺ GERİ ALMA` kipi); yine `evet` yazmadan
hiçbir şey değişmez.

### Ekranlar (kısa)

| Ekran | Ne işe yarar? | Değiştirir mi? |
|---|---|---|
| Kurulum 1-3 / Bağlantı testi | İlk açılışta hesap kurulumu (adım göstergeli paneller) | Yalnız ayar dosyası |
| Ana menü | 1-6 seçenek, "Nasıl çalışır", son işlem; geniş pencerede hesap özeti | Hayır |
| 1 İş düzenleyici | Serbest kural yazımı: kurallar (sıra, aç/kapa, kapsam), koşullar (çoklu, VE/VEYA, tip, ad deseni, tam/başlar/içerir/regex, harf duyarlılığı, en az biri/hepsi/hiçbiri), eylemler (AYARLA/DEĞİŞTİR/SİL, her eşleşen kayıt için, yer tutucular, TTL, proxy, öncelik, not, yoksa/çoksa); Cümle/Tablo/Canlı/TOML | Hayır (Kaydet yalnız dosya yazar) |
| 2 Kayıtlı işlerim | `jobs/` içindeki işler, kural sayısı, "Bu iş ne yapar?", başka dosya aç, örnek dosya yaz | Hayır |
| 3 Alan adlarım | Alan adları tablosu, durumları, e-posta (MX) sunucuları ve dağılımı; satırdan DMARC işi | Hayır |
| 4 DNS kaydı ara | Tüm alan adlarında tip/ad/alan adı deseni/içerik ile arama, JSON'a kaydetme, kayıttan kural | Hayır |
| Önizleme | Ne değişeceği, kural sütunu/süzgeci, ÖNCE/SONRA, kayıp etiket uyarısı, seçim, arama, JSON | Hayır |
| Onay | `evet` ile onay, kural kırılımı | **Evet** |
| Uygulanıyor / Sonuç | İlerleme, güvenli durdurma, satır ayrıntısı, geri alma yolu | **Evet** |
| 5 Geçmiş / İşlem ayrıntısı | İşlemler, tüm değişiklik günlüğü, kurala göre gruplu kalemler, ÖNCE/İSTENEN/SONRA, teknik JSON, geri alma | Hayır (geri alma onaylıdır) |
| 6 Cloudflare hesapları | Hesap tablosu, ekle/düzenle, bağlantı testi, token'ın gördüğü Cloudflare hesapları | Yalnız ayar dosyası |
| Yardım (F1) | Konular: Bu ekran, Kurallar, Parçalar, Desenler, Yer tutucular, Sözlük, Tuşlar ve fare, Güvenlik, Sık sorulanlar, Ayarlar | Hayır |

### Tuşlar ve fare

| Tuş | Her ekranda anlamı |
|---|---|
| `↑` `↓` | Listede / alanlar arasında hareket |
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

**Fare:** düğmelere (panel kenarındakiler dahil), parçalara, tablo satırlarına, onay kutularına,
sekmelere ve üstteki "Ana menü › …" yoluna tıklanabilir; tekerlek imlecin altındaki paneli kaydırır,
kaydırma çubuğunda `▲/▼` bir satır, ray bir sayfa kaydırır. Satıra ikinci tık = aç. Pencere dışına tık
yalnızca küçük seçim pencerelerini kapatır. Soluk (o işlemde kullanılmayan) bir alana tıklarsanız
nedeni yazılır. Metin kopyalamak için **Shift** basılıyken fareyle seçin ya da `--no-mouse` /
`CFDNS_NO_MOUSE=1` kullanın.

### Güvenlik

- Önizleme, arama, canlı deneme ve listeler **hiçbir şeyi değiştirmez**; değiştiren tek adım `evet` yazılan onaydır.
- Canlı deneme kayıtları yalnızca izninizle ve yalnızca okuyarak alır; önbellek bellekte kalır, diske yazılmaz.
- Her değişiklik kaydedilir; her işlem Geçmiş'ten **önizlenerek** geri alınabilir.
- Uygulamadan hemen önce her kayıt yeniden okunur; arada değişmiş kayda dokunulmaz (çakışma).
- Önizlemeden sonra seçili hesap değişirse uygulama yapılmaz; önizlemenin yenilenmesi istenir.
- Kaydedilmemiş iş varken çıkmaya/geri gitmeye çalışırsanız program sorar.
- Token hiçbir zaman ekranda, günlükte ya da hata mesajında görünmez.
- `CFDNS_API_BASE` ayarlıysa (test sunucusu) her ekranın üstünde uyarı şeridi görünür.

**Görünüm:** renk paleti `CFDNS_THEME=koyu|acik|notr` ile seçilir (yoksa `COLORFGBG`'den, o da yoksa
her iki zeminde okunur nötr palet); renk hiçbir zaman tek bilgi taşıyıcı değildir (her durumda simge +
metin: `✓ ✗ ⚠ + ~ - ! ? ■ ● ○`; odak ayrıca kalın kenar ve `▶` ile görünür). Zebra satırlar yalnızca
256 renkli terminalde ve bilinen temada çizilir (`CFDNS_ZEBRA=0` kapatır). Simgeler görünmüyorsa
`CFDNS_ASCII=1` (ya da UTF-8 olmayan yerel ayar ya da `TERM=linux`/`vt100`/`vt220` metin konsolu)
ASCII karşılıklarını kullanır; `CFDNS_ASCII=0` ASCII kipini her durumda kapatır. `NO_COLOR` ayarlıysa
renk kullanılmaz.

## Log dizini yapısı

Varsayılan kök: Linux `~/.local/share/cfdns`, macOS `~/Library/Application Support/cfdns`,
Windows `%APPDATA%\cfdns` (config'te `log_dir` ile değiştirilebilir).

```
~/.local/share/cfdns/
  changes.jsonl              # TÜM run'ların append-only birleşik kaydı (her satır bir JSON kayıt)
  changes.log                # aynı bilginin insan-okur hali (grep dostu)
  runs/<run_id>/
    job.toml                 # çalışan iş tanımı
    plan.json                # uygulanan plan (seçimler dahil)
    changes.jsonl            # bu run'ın kayıtları
    summary.json             # özet (başlangıç/bitiş, başarılı/başarısız, rollback_of)
```

- `run_id` biçimi: `YYYYMMDDTHHMMSSZ-<job-adı>` (aynı saniyede çakışırsa `-2`, `-3`...).
- Her kalem için önce `intent` (API çağrısından hemen önce), sonra `done` ya da `failed` kaydı yazılır;
  her yazımdan sonra dosya diske senkronlanır. `intent` olup `done`/`failed` olmayan kalem,
  sürecin o anda kesildiğini gösterir; rollback bu kalemleri canlı durumla değerlendirir.
  Yarım kalmış (disk dolu vb.) satır sonraki kayıtları bozmaz; okunamayan satırlar atlanıp uyarılır.
- JSON kayıtlarında değişiklik öncesi kaydın tamamı (`before`), istenen hal (`requested`) ve
  API'nin döndürdüğü son hal (`after`) bulunur; rollback bunları kullanır.

## Ortam değişkenleri

| Değişken | Anlam |
|----------|-------|
| `CFDNS_CONFIG` | Config dosyası yolu (varsayılanlar için bkz. [Yapılandırma](#yapılandırma-ve-profiller)) |
| `CF_API_TOKEN_<PROFIL>` | Profil için son çare token |
| `CFDNS_API_BASE` | API taban adresi (test/smoke için; varsayılan `https://api.cloudflare.com/client/v4`). `http://` sadece loopback (127.0.0.1/localhost) için kabul edilir; ayarlıyken CLI ve TUI uyarı gösterir |

## Lisans

MIT — ayrıntılar için [LICENSE](LICENSE) dosyasına bakın.
