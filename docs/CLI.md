# Komut satırı (CLI)

[README'ye dön](../README.md)

Komut satırı, arayüzün yaptığı her şeyi betiklerden ve CI'dan yapmanızı sağlar. Bu belgede kısaca
Linux yolları (`~/.config/cfdns`, `~/.local/share/cfdns`) kullanılır; macOS ve Windows
karşılıkları [Dosya yerleri](#dosya-yerleri) tablosundadır.

- [Komutlar](#komutlar)
- [Dosya yerleri](#dosya-yerleri)
- [Profiller](#profiller)
- [Ayar dosyası](#ayar-dosyası)
- [Denetim komutları](#denetim-komutları)
- [Örnek akış (DMARC)](#örnek-akış-dmarc)
- [Uygulama nasıl çalışır](#uygulama-nasıl-çalışır)
- [Çıkış kodları](#çıkış-kodları)
- [Günlük ve geri alma](#günlük-ve-geri-alma)
- [Günlük klasörü](#günlük-klasörü)
- [Ortam değişkenleri](#ortam-değişkenleri)

---

## Komutlar

| Komut | Ne yapar | Değiştirir mi? |
|-------|----------|----------------|
| `cfdns` / `cfdns tui` | Etkileşimli arayüz ([KULLANIM.md](KULLANIM.md)) | Onayla |
| `cfdns profiles list` | Profilleri ve token'ın kaynağını listeler (token gösterilmez) | Hayır |
| `cfdns profiles add <ad>` | Profil ekler ya da günceller | Yalnız ayar dosyası |
| `cfdns profiles verify <ad>` | Token'ı Cloudflare'e doğrulatır | Hayır |
| `cfdns accounts -p <profil>` | Token'ın erişebildiği Cloudflare hesapları | Hayır |
| `cfdns zones -p <profil>` | Zone listesi (`--mx` ile apex MX kayıtları da) | Hayır |
| `cfdns records -p <profil> -t <tip>` | Tüm zone'larda kayıt arar | Hayır |
| `cfdns plan --job <dosya>` | Önizleme (dry-run) | Hayır |
| `cfdns apply --job <dosya>` | Planı üretir, onayla uygular | **Evet** |
| `cfdns runs` | Geçmiş işlemleri (run) listeler | Hayır |
| `cfdns log` | Değişiklik günlüğünü gösterir | Hayır |
| `cfdns rollback <run_id>` | Bir run'ın başarılı değişikliklerini geri alır | **Evet** (onayla) |
| `cfdns job new --out <dosya>` | Yorumlu örnek iş dosyası yazar (`--force` üzerine yazar) | Yalnız dosya |

Ortak seçenekler:

| Seçenek | Anlamı |
|---------|--------|
| `--config <yol>` | Ayar dosyası (her komutta geçerli) |
| `-p`, `--profile <ad>` | Profil. `plan`/`apply`'da varsayılan iş dosyasındaki `account`, `rollback`'te run'ın profili |
| `--version`, `--help` | Sürüm ve yardım. Her komutun kendi `--help`'i vardır |

`cfdns tui` seçenekleri: `--job <dosya>` (başlangıçta yüklenecek iş), `-p <profil>` (başlangıçta
seçili hesap), `--no-mouse` (fareyi kapatır; `CFDNS_NO_MOUSE=1` ile aynı).

---

## Dosya yerleri

Ayar dosyasının yeri `CFDNS_CONFIG` ortam değişkeni ya da `--config` ile değiştirilebilir.
`cfdns profiles list` kullanılan yolu yazar. Günlük kökü ayar dosyasındaki `log_dir` ile değişir.

| Sistem | Ayar dosyası | Günlük kökü (varsayılan) |
|--------|--------------|--------------------------|
| Linux | `~/.config/cfdns/config.toml` (`$XDG_CONFIG_HOME` ayarlıysa onun altında) | `~/.local/share/cfdns` (`$XDG_DATA_HOME`) |
| macOS | `~/Library/Application Support/cfdns/config.toml` | `~/Library/Application Support/cfdns` |
| Windows | `%APPDATA%\cfdns\config.toml` (ör. `C:\Users\<ad>\AppData\Roaming\cfdns`) | `%APPDATA%\cfdns` |

Örnek ayar dosyası: [`config.example.toml`](../config.example.toml).

---

## Profiller

Profil, bir Cloudflare hesabına verdiğiniz kısa addır (ör. `ornek`). Token oluşturma adımları
README'nin "İlk kullanım" bölümündedir ([README.md](../README.md)).

### Önerilen: token ortam değişkeninde

```bash
# Profil ekle (ayar dosyasına yalnız değişkenin ADI yazılır)
cfdns profiles add ornek --token-env CF_API_TOKEN_ORNEK

# Token'ı terminale verin. Kalıcı olması için bu satırı
# ~/.bashrc (macOS'ta ~/.zshrc) dosyasının sonuna ekleyin.
export CF_API_TOKEN_ORNEK='...'

# Doğrula
cfdns profiles verify ornek
# Token'ı değil, yalnız kaynağını gösterir: env:CF_... / config / eksik
cfdns profiles list
```

Windows PowerShell'de:

```powershell
$env:CF_API_TOKEN_ORNEK='...'          # yalnız bu pencere için
setx CF_API_TOKEN_ORNEK "..."          # kalıcı; yeni bir terminal açın
```

### Alternatif: token ayar dosyasında

```bash
# Dosyadan
cfdns profiles add musteri-x --token-stdin < token.txt

# Terminalden: yazdığınız token ekranda görünmez
cfdns profiles add musteri-x --token-stdin
```

Linux/macOS'ta dosya izni otomatik `600` yapılır. Windows'ta dosya kullanıcı klasörünüzde durur;
ayrıca izin ayarlanmaz.

### `profiles add` seçenekleri

| Seçenek | Anlamı |
|---------|--------|
| `--token-env <DEĞİŞKEN>` | Token'ı okuyacak ortam değişkeninin adı (önerilen) |
| `--token-stdin` | Token'ı standart girdiden okuyup ayar dosyasına yazar |
| `--account-id <ID>` | Token birden fazla hesaba erişiyorsa tek hesaba kısıtlar |
| `--description "..."` | Açıklama |
| `--force` | Var olan profilin üzerine yazar |

> `profiles add` ayar dosyasını yeniden yazar; elle eklenmiş yorumlar korunmaz.

### `profiles verify`

- Hesap sahipli (account-owned) token'lar için, profilde `account_id` varsa
  `/accounts/<id>/tokens/verify` ucunu da dener.
- Token durumu `active` değilse çıkış kodu `2` olur.

### Kimlik bilgisi öncelik sırası

Her profil için ilk bulunan kullanılır:

1. `api_token` (ayar dosyasında düz metin)
2. `api_token_env` (adı verilen ortam değişkeni)
3. `email` + `api_key` / `api_key_env` (Global API Key; desteklenir ama önerilmez)
4. `CF_API_TOKEN_<PROFIL_ADI_BUYUK>` (son çare; ör. `CF_API_TOKEN_ORNEK`)

- Boş ortam değişkenleri yok sayılır.
- Ayar dosyası başkalarınca okunabilir durumdaysa ve düz metin token içeriyorsa `cfdns` uyarı
  verir. (Linux/macOS; Windows'ta bu denetim yapılmaz.)

---

## Ayar dosyası

| Alan | Açıklama |
|------|----------|
| `log_dir` | Günlük kökü (varsayılan: Linux `~/.local/share/cfdns`, macOS/Windows ayar dosyasıyla aynı klasör) |
| `concurrency` | Aynı anda yapılan API isteği sayısı, 1–16 (varsayılan 4) |
| `[accounts.<ad>]` | Profil: `api_token`, `api_token_env`, `email`, `api_key`, `api_key_env`, `account_id`, `description` |

---

## Denetim komutları

Bunlar yalnız okur; hiçbir şeyi değiştirmez.

```bash
cfdns accounts -p ornek              # token'ın gördüğü hesaplar
cfdns zones -p ornek                 # zone listesi
cfdns zones -p ornek --mx            # + her zone'un apex MX kayıtları

# Tüm zone'larda _dmarc TXT kayıtları (ekrana ya da JSON dosyasına)
cfdns records -p ornek -t TXT --name _dmarc
cfdns records -p ornek -t TXT --name _dmarc --json > dmarc.json

# .com.tr zone'larında içinde "example" geçen MX kayıtları
cfdns records -p ornek -t MX --zones '*.com.tr' --content-contains example
```

`records` seçenekleri:

| Seçenek | Anlamı |
|---------|--------|
| `-t`, `--type` | Kayıt tipi (A, MX, TXT, …) — zorunlu |
| `--name` | İsim: `@` = apex, `_dmarc` → `_dmarc.<zone>` |
| `--zones` | Zone glob listesi (virgülle), ör. `"*.com.tr,ornek.com"` |
| `--content-contains` | İçerik bu metni içersin (büyük/küçük harf duyarsız) |
| `--account-id` | Tek hesaba kısıtla |
| `--json` | JSON çıktı |

`zones` için `--account-id` de vardır (varsayılan: profildeki `account_id`).

---

## Örnek akış (DMARC)

**Hedef:** `ornek` hesabında apex MX kaydı `mail.example.net` olan alan adlarında `_dmarc` TXT
kaydını `v=DMARC1; p=none; sp=none; adkim=r; aspf=r` yapmak; DMARC yoksa oluşturmak.

İş dosyası hazır: [`jobs/dmarc-standart.toml`](../jobs/dmarc-standart.toml). Kuralın açıklaması:
[IS-DOSYASI.md › Örnek 5](IS-DOSYASI.md#örnek-5-belirli-bir-mxi-kullanan-alan-adlarında-dmarc-standardı).

### 1. Ön kontrol: hangi alan adları etkilenecek?

```bash
cfdns zones -p ornek --mx | grep -i mail.example.net
```

### 2. Plan (dry-run): hiçbir şey değişmez

```bash
cfdns plan --job jobs/dmarc-standart.toml
cfdns plan --job jobs/dmarc-standart.toml --all     # değişmeyenler dahil
cfdns plan --job jobs/dmarc-standart.toml --out plan.json   # dosyaya da yaz
cfdns plan --job jobs/dmarc-standart.toml --json    # JSON olarak stdout'a
```

Çıktıda şunlar görünür:

- koşulu sağlayan zone'lar,
- her zone için `CREATE` / `UPDATE` / `DELETE` kalemleri (`"eski" -> "yeni"`),
- bir özet satırı.

`_dmarc`'ta birden fazla TXT olan zone'larda kayıt teke indirilir; fazlası silinir (ayrıntı:
[IS-DOSYASI.md › Örnek 5](IS-DOSYASI.md#örnek-5-belirli-bir-mxi-kullanan-alan-adlarında-dmarc-standardı)).

### 3. Uygula: özet gösterilir, `evet` yazmanız istenir

```bash
cfdns apply --job jobs/dmarc-standart.toml

# Önce yalnız birkaç zone'da deneyin
cfdns apply --job jobs/dmarc-standart.toml --only ornek.com,ornek2.com.tr

# Onaysız (betik/CI)
cfdns apply --job jobs/dmarc-standart.toml --yes
```

Plan uygulama anında yeniden üretilir. Sonunda `run_id`, run klasörü ve günlük yolu yazdırılır.

### 4. Günlük: ne değişti?

```bash
cfdns runs                                      # tüm run'lar (yeni → eski)
cfdns log --run 20261211T100000Z-dmarc-standart
cfdns log -n 100                                # tüm run'lardan son 100 kayıt
less ~/.local/share/cfdns/changes.log
```

`log -n` varsayılanı: genel günlükte 50 kayıt, `--run` ile run'ın tamamı.

Örnek günlük satırı (dosyada tek satırdır; burada okunsun diye bölündü):

```text
2026-12-11T10:00:00Z [20261211T100000Z-dmarc-standart] ornek ornek.com
  UPDATE done TXT _dmarc.ornek.com
  "v=DMARC1; p=reject" -> "v=DMARC1; p=none; sp=none; adkim=r; aspf=r"
  (id=abc123)
```

### 5. Geri alma (gerekirse)

```bash
cfdns rollback 20261211T100000Z-dmarc-standart
cfdns rollback 20261211T100000Z-dmarc-standart --yes   # onaysız
```

Geri almanın nasıl çalıştığı: [Günlük ve geri alma](#günlük-ve-geri-alma).

---

## Uygulama nasıl çalışır

- **Son kontrol (drift).** Her kayıt uygulanmadan hemen önce Cloudflare'den yeniden okunur. Plan
  sonrası değişmişse (içerik, ttl, proxied, priority ya da yorum) uygulanmaz ve hata olarak
  günlüğe yazılır.
- **Sıra.** Aynı isimdeki kalemler (ör. CNAME sil + A oluştur) plan sırasıyla seri, farklı isimler
  paralel uygulanır.
- **Yanıt gelmezse.** Zaman aşımı ya da 5xx durumunda sonuç Cloudflare'den tekrar okunarak
  doğrulanır. Doğrulanamazsa kalem `[belirsiz]` işaretiyle `failed` yazılır.
- **`--only` yazım hatası.** `--only` içindeki bir zone planda yoksa hiçbir şey uygulanmaz ve
  hata verilir.
- **Ctrl+C.** Yeni kalem başlatılmaz; uçuştaki istekler tamamlanıp günlüğe yazılır. İkinci
  Ctrl+C zorla çıkar.

---

## Çıkış kodları

`plan`, `apply` ve `rollback` için:

| Kod | Anlamı |
|-----|--------|
| `0` | Başarılı |
| `1` | Genel hata (ayar, ağ, geçersiz iş dosyası, `--only` eşleşmedi …) |
| `2` | En az bir kalem başarısız |
| `3` | Planda işlenemeyen kalem var (conflict ya da zone okunamadı); bunlara dokunulmadı |
| `130` | Kullanıcı iptali (Ctrl+C); başlatılmamış kalemler uygulanmadı |

`profiles verify` token durumu `active` değilse `2` döner.

---

## Günlük ve geri alma

`cfdns rollback <run_id>` run'daki **başarılı** değişikliklerin tersini planlar:

| Run'daki değişiklik | Geri alma |
|---------------------|-----------|
| create | delete |
| update | eski içerik ve yorum |
| delete | yeniden oluştur |

- Kayıt run'dan sonra başka biri tarafından değiştirilmişse o kalem `CONFLICT` olur ve dokunulmaz.
- Silinen DMARC/SPF/CNAME'in yerine başka bir kayıt gelmişse de `CONFLICT` olur.
- Sonucu günlüğe yazılmamış kalemler (yarıda kesilen apply'da yalnız `intent`'i olanlar,
  `[belirsiz]` failed'lar) canlı durumla değerlendirilir. Planda "belirsiz kalem" notuyla görünür.
- Geri alma da ayrı bir run olarak günlüğe yazılır. `runs` çıktısında `GERİ_ALINAN` sütununda görünür.

---

## Günlük klasörü

Varsayılan kök için [Dosya yerleri](#dosya-yerleri) tablosuna bakın.

```text
~/.local/share/cfdns/
  changes.jsonl      # TÜM run'ların birleşik kaydı (yalnız eklenir;
                     #   satır başına bir JSON)
  changes.log        # aynı bilginin insan-okur hali (grep dostu)
  runs/<run_id>/
    job.toml         # çalışan iş tanımı
    plan.json        # uygulanan plan (seçimler dahil)
    changes.jsonl    # bu run'ın kayıtları
    summary.json     # özet: başlangıç/bitiş, başarılı/başarısız, rollback_of
```

- **`run_id` biçimi:** `YYYYMMDDTHHMMSSZ-<iş-adı>`. Aynı saniyede çakışırsa `-2`, `-3` … eklenir.
- **Kayıt sırası:** Her kalem için önce `intent` (API çağrısından hemen önce), sonra `done` ya da
  `failed` yazılır. Her yazımdan sonra dosya diske senkronlanır.
- **Yarım kalan kalem:** `intent` olup `done`/`failed` olmayan kalem, sürecin o anda kesildiğini
  gösterir. Geri alma bu kalemleri canlı durumla değerlendirir.
- **Bozuk satır:** Yarım kalmış (disk dolu vb.) bir satır sonraki kayıtları bozmaz. Okunamayan
  satırlar atlanır ve uyarılır.
- **İçerik:** JSON kayıtlarında değişiklik öncesi kaydın tamamı (`before`), istenen hal
  (`requested`) ve API'nin döndürdüğü son hal (`after`) bulunur. Geri alma bunları kullanır.

---

## Ortam değişkenleri

| Değişken | Anlamı |
|----------|--------|
| `CFDNS_CONFIG` | Ayar dosyası yolu ([Dosya yerleri](#dosya-yerleri)) |
| `CF_API_TOKEN_<PROFIL>` | Profil için son çare token |
| `CFDNS_API_BASE` | API taban adresi (test için; varsayılan `https://api.cloudflare.com/client/v4`). `http://` yalnız loopback (127.0.0.1/localhost) için kabul edilir. Ayarlıyken CLI ve arayüz uyarı gösterir. |
| `CFDNS_NO_MOUSE=1` | Arayüzde fareyi kapatır (`--no-mouse` ile aynı) |
| `CFDNS_THEME` | Arayüz renk paleti: `koyu`, `acik`, `notr` |
| `CFDNS_ZEBRA=0` | Zebra satırları kapatır |
| `CFDNS_ASCII` | `1`: simgeler yerine ASCII; `0`: ASCII kipini her durumda kapatır |
| `NO_COLOR` | Ayarlıysa renk kullanılmaz |
| `COLORFGBG` | `CFDNS_THEME` yoksa palet seçiminde kullanılır |

Arayüz ayarlarının ayrıntısı: [KULLANIM.md › Görünüm](KULLANIM.md#görünüm).
