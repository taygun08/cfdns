# İş dosyası referansı

[README'ye dön](../README.md)

İş (job) dosyası, cfdns'in ne yapacağını anlatan bir TOML dosyasıdır. Arayüz kaydettiğinizde bu
dosyayı kendisi yazar; elle de yazabilirsiniz.

- Yorumlu boş bir dosya: `cfdns job new --out benim-isim.toml`
- Hazır örnekler: [`jobs/`](../jobs/) klasörü
  ([`ornek-a-kaydi-degistir.toml`](../jobs/ornek-a-kaydi-degistir.toml),
  [`ornek-capraz-kural.toml`](../jobs/ornek-capraz-kural.toml),
  [`ornek-her-eslesme.toml`](../jobs/ornek-her-eslesme.toml),
  [`dmarc-standart.toml`](../jobs/dmarc-standart.toml) — eski tek kurallık biçim, hâlâ geçerli)

İçindekiler:

- [Kural nedir](#kural-nedir)
- [Kurallar nasıl değerlendirilir](#kurallar-nasıl-değerlendirilir)
- [Tam referans](#tam-referans)
- [Kayıt adı desenleri](#kayıt-adı-desenleri)
- [Yer tutucular](#yer-tutucular)
- [Eşleşme: content ve select](#eşleşme-content-ve-select)
- [Upsert: yoksa, birden çoksa](#upsert-yoksa-birden-çoksa)
- [Hangi kayıt güncellenir (select): fark etmez ve tek amaçlı adlar](#hangi-kayıt-güncellenir-select-fark-etmez-ve-tek-amaçlı-adlar)
- [Yıldız uyarısı](#yıldız-uyarısı)
- [Örnekler](#örnekler)
- [Eski biçim](#eski-biçim)

---

## Kural nedir

Bir iş, sırayla değerlendirilen **kurallardan** oluşur. Her kural tek bir cümledir:

> **EĞER** &lt;koşullar (VE / VEYA)&gt; **İSE** → &lt;eylemler&gt;

Koşul bir kayıt tipine (ör. A), eylem başka bir kayıt tipine (ör. TXT) bakabilir. Böylece
"x alan adında A @ = 1.2.3.4 ise TXT'yi şu yap" gibi **çapraz kurallar** yazılabilir.

Arayüzdeki karşılıklar:

| Dosyada | Arayüzde |
|---------|----------|
| `kind = "upsert"` | AYARLA |
| `kind = "replace"` | DEĞİŞTİR |
| `kind = "delete"` | SİL |
| `quantifier = "any" / "all" / "none"` | en az biri / hepsi / hiçbiri |
| `match = "all" / "any"` | VE / VEYA |
| `select = { mode = "any" }` | hangisi: fark etmez (değeri ne olursa) |
| `on_duplicates = "collapse"` | birden çoksa: teke indir |
| `for_each = 1` | K1'in bulduğu HER kayıt için |

## Kurallar nasıl değerlendirilir

- **Tek okuma, ilk durum.** Her alan adının kayıtları bir kez okunur. Kurallar sırayla ama
  **hepsi aynı ilk duruma göre** değerlendirilir. Bir kuralın planladığı değişiklik sonraki kuralın
  koşulunu etkilemez. Örnek: kural 1'in oluşturacağı TXT, kural 2 için "yok" sayılır.
- **Kapsam.** Kural kendi `zones`'unu verirse o geçerlidir; yoksa işin `[zones]`'u. Kapsam
  dışındaki alan adında kural atlanır.
- **Kapalı kural.** `enabled = false` olan kural atlanır.
- **Çakışma.** İki eylem (aynı ya da farklı kuraldan) **aynı kaydı** hedeflerse ikincisi
  `conflict` olur ve uygulanmaz. Kayıt henüz yoksa da aynısı geçerlidir: iki eylem aynı yere
  kayıt **oluşturacaksa** (aynı tip ve ad, birinin `select`'i ötekinin oluşturacağı içeriğe
  uyuyorsa) ikincisi `conflict` olur. Örnek: "SPF ekle" + "SPF yoksa varsayılan".
- **Eylemsiz kural** geçerlidir; yalnızca rapor üretir ("hangi alan adlarında A 1.2.3.4 var?").
- **Hangi kuraldan geldi.** Planda her kalemin kaynağı görünür: CLI tablosunda `KURAL` sütunu
  (`kural.eylem`), kalem notlarında `Kural 2 'ad' — …`.

---

## Tam referans

Tüm alanlar, açıklamalarıyla. Yorum satırları (`#`) dosyada kalabilir.

```toml
name = "ornek-is"               # zorunlu — günlükte ve run_id'de görünür
description = "..."             # isteğe bağlı
account = "ornek"               # zorunlu — ayar dosyasındaki profil adı
                                #   (--profile verilirse onun yerine geçer)
# isteğe bağlı — yalnız bu Cloudflare hesabı
#   (profildeki account_id yerine geçer)
account_id = "0123456789abcdef"

[zones]                         # TÜM kurallar için varsayılan kapsam
# desen listesi: "*" hepsi, "*.com.tr" .com.tr ile bitenler,
#   "ornek.com" yalnız o alan adı
include = ["*"]                 # varsayılan ["*"]
exclude = ["test-*.com"]        # hariç tutulacaklar
active_only = true              # yalnız etkin alan adları (varsayılan)

[[rules]]                       # 0..n kural, sırayla
name = "DMARC standardı"        # isteğe bağlı — plan notlarında görünür
enabled = true                  # varsayılan true
# match: all = koşulların HEPSİ (VE, varsayılan) | any = EN AZ BİRİ (VEYA)
match = "all"
# isteğe bağlı — yoksa yukarıdaki [zones] geçerli
zones = { include = ["*.com.tr"], exclude = [] }

# 0..n koşul (koşulsuz kural her alan adında sağlanır)
[[rules.conditions]]
type = "MX"                     # kayıt tipi
name = "@"                      # ad deseni (aşağıya bakın); varsayılan "@"
# quantifier: any = en az biri | all = hepsi (en az 1 kayıt)
#   | none = hiçbiri ("böyle kayıt YOK")
quantifier = "any"
content = { mode = "exact", value = "mail.example.net", case_sensitive = false }

[[rules.actions]]
# upsert: bu tip ve addaki kaydı content değerine getir; yoksa oluştur
kind = "upsert"
type = "TXT"
# tam ad olmalı (desen olamaz); yer tutucu kullanılabilir
name = "_dmarc"
content = "v=DMARC1; p=none; rua=mailto:dmarc@{zone}"
# select (hangisi): mevcut kayıtlardan hangileri güncellenir.
#   any = "fark etmez".
# TXT'de yazılmazsa any sayılır, ama yalnız _dmarc gibi tek amaçlı adlarda.
select = { mode = "any" }
on_missing = "create"           # create | skip
# on_duplicates: conflict (varsayılan) | update_all
#   | collapse = teke indir: biri kalır, diğerleri SİLİNİR
on_duplicates = "collapse"
# ttl: isteğe bağlı; yoksa güncellemede mevcut korunur, oluşturmada auto (1)
ttl = 3600
comment = "cfdns"               # isteğe bağlı
# proxied = false               # isteğe bağlı; yalnız A/AAAA/CNAME
# priority = 10                 # isteğe bağlı; MX/SRV
# for_each = 1                  # isteğe bağlı; aşağıya bakın

[[rules.actions]]
# replace: select ile eşleşen kayıtların içeriğini değiştir
kind = "replace"
type = "MX"
name = "@"                      # isteğe bağlı desen; yoksa tüm alan adı
select = { mode = "exact", value = "eski-mx.ornek.com" }
content = "yeni-mx.ornek.com"   # ayrıca {old} ve (regex select'te) {1}..{9}
ttl = 300                       # isteğe bağlı

[[rules.actions]]
kind = "delete"                 # select ile eşleşen kayıtları sil
type = "TXT"
name = "@"                      # isteğe bağlı desen; yoksa tüm alan adı
select = { mode = "contains", value = "eski-dogrulama=" }
```

Eylem türleri kısaca:

| `kind` | Ne yapar | `name` |
|--------|----------|--------|
| `upsert` | Kaydı `content` değerine getirir; yoksa oluşturur | Somut olmalı (desen olamaz) |
| `replace` | `select`'e uyan kayıtların içeriğini değiştirir | Desen olabilir; yazılmazsa tüm zone |
| `delete` | `select`'e uyan kayıtları siler | Desen olabilir; yazılmazsa tüm zone |

---

## Kayıt adı desenleri

`name` alanında kullanılır.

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

Kurallar:

- Koşullarda ve replace/delete'te `name` desen olabilir.
- **Upsert'te `name` somut olmalıdır.** Joker kaydı oluşturmak için `name = "[*]"` yazın.
- `{www,api}` gibi seçenek sözdizimi desteklenmez (doğrulama hatası). Her ad için ayrı koşul ya da
  eylem yazın.
- Upsert'te mutlak ad alan adının dışını gösteriyorsa (`www.baska.com.`) kalem `conflict` olur.

---

## Yer tutucular

| Yer tutucu | Değer | Nerede |
|------------|-------|--------|
| `{zone}` | alan adı (`ornek.com`) | her yerde (eylem name/content/select, koşul değeri) |
| `{match.name}` | eşleşen kaydın tam adı (`www.ornek.com`) | sadece `for_each` olan eylemlerde |
| `{match.sub}` | eşleşen kaydın zone'a göreli adı (`www`; apex için `@`) | sadece `for_each` |
| `{match.content}` | eşleşen kaydın (normalize) içeriği | sadece `for_each` |
| `{match.type}` | eşleşen kaydın tipi (`A`) | sadece `for_each` |
| `{old}` | değiştirilen kaydın mevcut (normalize) içeriği | sadece replace `content` |
| `{1}`..`{9}` | select regex'inin yakalama grupları | sadece replace `content`, `select.mode = "regex"` |

**Doğrulama.** Şu durumlarda iş geçersizdir (hata örneği: `Kural 2, Eylem 1: …`):

- `{match.*}` `for_each` olmadan kullanılırsa,
- `{old}` ya da `{1}` replace `content` dışında kullanılırsa,
- regex'te olmayan bir grup numarası kullanılırsa,
- bilinmeyen bir yer tutucu yazılırsa (`{Zone}`, `{match.Sub}`).

Regex değerlerindeki niceleyiciler (`\d{2}`, `{1,3}`) yer tutucu sayılmaz.

### `for_each` ayrıntıları

`for_each = k`: eylem, aynı kuraldaki k. koşulun **eşleştirdiği her kayıt için** ayrı uygulanır.

- `{match.sub}` apex'te `@`'dır. Bileşik adda apex'e indirgenir: `_meta.{match.sub}` apex için
  `_meta`, `www` için `_meta.www` olur.
- DEĞİŞTİR/SİL'de `name` verilmezse eylem **eşleşen kaydın adıyla** sınırlıdır; zone geneline yayılmaz.
- `match = "any"` (VEYA) kuralında `for_each`'in gösterdiği koşul **sağlanmamışsa** eylem
  uygulanmaz. Koşulun kısmi eşleşmeleri kullanılmaz (plan notu: `kosul k saglanmadi`).
- Aynı sonuca çıkan örnekler (ör. aynı isimde iki eşleşen A) tek kaleme indirilir.
- TXT'de `{old}`, `{match.content}` ya da `{1}` ile gelen değer tırnakla başlasa bile tek metin
  olarak tırnaklanır; değer kesilmez.

---

## Eşleşme: content ve select

Koşuldaki `content` ve eylemdeki `select` aynı biçimdedir:

| Alan | Değerler |
|------|----------|
| `mode` | `any` (her şey), `exact`, `prefix`, `contains`, `regex` |
| `value` | aranan metin |
| `case_sensitive` | harf duyarlılığı; varsayılan `false` |

Karşılaştırmalar **normalize edilmiş** içerikle yapılır:

- **TXT:** dış tırnaklar kaldırılır, `"a" "b"` parçaları birleştirilir. Tırnaklı ve tırnaksız aynı sayılır.
- **MX, CNAME, NS:** küçük harfe çevrilir, sondaki nokta yok sayılır.

TXT içerikleri Cloudflare'e tırnaklı yazılır.

---

## Upsert: yoksa, birden çoksa

Upsert, aynı `type` ve `name` altındaki kayıtlardan `select`'e uyanlara bakar:

| `select`'e uyan kayıt | Ne olur |
|-----------------------|---------|
| Yok | `on_missing`: `create` ise oluşturur, `skip` ise atlar |
| Bir tane, içerik aynı | Değişiklik yok |
| Bir tane, içerik farklı | Güncellenir (ttl, proxied ve comment korunur) |
| Birden fazla | `on_duplicates` belirler |

`on_duplicates` değerleri:

| Değer | Ne olur |
|-------|---------|
| `conflict` (varsayılan) | Dokunmaz, `CONFLICT` raporlar |
| `collapse` | Teke indirir: biri kalır, **diğerleri silinir** |
| `update_all` | Hepsini yeni değere getirir |

`collapse`'ta kalan kayıt şu sırayla seçilir:

1. zaten istenen değerdeki kayıt,
2. yoksa yeni değerle aynı `v=ETIKET`'i taşıyan (ör. ilk `v=DMARC1`),
3. o da yoksa ilki.

Aynı adda `select`'e uymayan diğer kayıtlara (ör. başka TXT'ler) dokunulmaz.

---

## Hangi kayıt güncellenir (select): fark etmez ve tek amaçlı adlar

**Tek amaçlı adlar** yalnız tek bir işin TXT'sini taşır:

- `_dmarc`, `_mta-sts`, `_smtp._tls`, `<seçici>._domainkey`
- alt alan adlı biçimleri de: `_dmarc.posta`, `_dmarc.ornek.com.`, `_dmarc.{match.sub}`

**Bu adlarda:**

- "fark etmez" + "teke indir" (`select = { mode = "any" }` + `on_duplicates = "collapse"`)
  **önerilen yoldur**. Oradaki TXT ne olursa olsun güncellenir, fazlası silinir.
- `select` yazılmazsa da "fark etmez" sayılır.

**Diğer adlarda (`@`, `www` …):**

- TXT/SPF upsert'te `select` **yazılmazsa hatadır**. Yoksa sessizce doğrulama TXT'lerini ezerdi.
- Bilerek `select = { mode = "any" }` yazmak geçerlidir, ama aynı addaki **tüm** TXT'leri (SPF,
  doğrulama kayıtları …) yeni değere getirir. Arayüz bunu ⚠ uyarısıyla söyler ve
  `"v=spf1" ile başlayan` gibi dar bir seçim önerir. Arayüzde "hangisi" hiç seçilmemişse, dosyada
  yazılmamış `select` gibi hatadır.
- `on_duplicates = "collapse"` + `select = any` **hatadır** (SPF/doğrulama TXT'leri silinirdi).

**Diğer tiplerde (A, MX …)** de `collapse` + `any` hatadır.
**Replace ve delete'te** `select = any` kabul edilmez.

---

## Yıldız uyarısı

**"Hangisi"ne (`select`) ve koşul değerine `*` yazmayın.**

- Ad alanlarında `*` "her ad" demektir.
- Ama `exact`, `prefix` ve `contains` karşılaştırmasında `*` **literal** aranır. `exact "*"` içeriği
  tam olarak `*` olan kaydı seçer.
- Sonuç: mevcut `v=DMARC1; p=quarantine` kaydı seçime uymaz ve upsert yanına **ikinci** bir DMARC
  kaydı eklemeye çalışır. İki DMARC kaydı DMARC'ı geçersiz kılar.
- Bu yüzden bu kiplerde tek başına `*`, `.*`, `%`, `?` hatadır.

**Doğrusu:**

| Ne istiyorsunuz | "Hangisi" |
|-----------------|-----------|
| `_dmarc`'ta ne varsa güncellensin | **fark etmez** (`select = { mode = "any" }`), "teke indir" ile |
| Yalnız DMARC kayıtlarına dokunulsun | `v=DMARC1` ile başlayan |
| `@`'daki SPF | `v=spf1` ile başlayan ("fark etmez" orada doğrulama TXT'lerini de değiştirir) |

Arayüzde "fark etmez" parçada "değeri ne olursa" diye görünür. Regex'te `.*` zaten "herhangi" demektir.

**Ek emniyetler:**

- Yeni TXT/SPF içeriği `v=ETIKET` ile başlıyor ve adda aynı etiketli ama seçime uymayan bir kayıt
  varsa, motor ekleme yerine **çakışma** üretir.
- Önizleme de eklenecek kalemde "Bu adda N TXT kaydı var ama "hangisi" seçimine uymadı" der.
- Arayüzde değer ya da "hangisi" penceresine yalnızca `*` yazınca pencerede uyarı çıkar. **F2**
  uygun seçime çevirir: `_dmarc` gibi tek amaçlı adlarda ve TXT dışındaki AYARLA'da "fark etmez",
  diğer TXT adlarında `"v=spf1" ile başlayan` gibi bir önek.

---

## Örnekler

### Örnek 1: herhangi bir alan adında A x ise y yap

Tüm alan adlarında, herhangi bir addaki A `203.0.113.10` → `198.51.100.20`.

- Zaten `198.51.100.20` olan kayıtlar "değişiklik yok" olarak raporlanır.
- Başka değerdeki A kayıtlarına dokunulmaz.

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

### Örnek 2: x alan adında A @ = x ise TXT'yi y yap (çapraz kural)

Yalnız `ornek.com.tr`'de ve yalnız A @ `203.0.113.10` ise apex SPF (TXT) güncellenir ya da
oluşturulur. Diğer alan adları etkilenmez; A farklıysa kural eşleşmez.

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

### Örnek 3: her eşleşme için (`for_each`)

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

### Örnek 4: VEYA, olumsuz koşul, birden fazla kural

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

### Örnek 5: belirli bir MX'i kullanan alan adlarında DMARC standardı

Apex MX kaydı `mail.example.net` olan alan adlarında `_dmarc` TXT kaydı
`v=DMARC1; p=none; sp=none; adkim=r; aspf=r` olur; DMARC yoksa oluşturulur.
[`jobs/dmarc-standart.toml`](../jobs/dmarc-standart.toml) ile aynı kuraldır.

```toml
name = "dmarc-standart"
account = "ornek"

[[rules]]
[[rules.conditions]]
type = "MX"
name = "@"
content = { mode = "exact", value = "mail.example.net" }

[[rules.actions]]
kind = "upsert"
type = "TXT"
name = "_dmarc"
content = "v=DMARC1; p=none; sp=none; adkim=r; aspf=r"
select = { mode = "any" }
on_missing = "create"
on_duplicates = "collapse"
```

Neden "fark etmez" ve "teke indir"? `_dmarc` adı yalnız DMARC içindir. Oradaki TXT ne olursa olsun
(eski politika, bozuk ya da eski bir not) yeni değere getirilir, fazlası silinir.

Planda `_dmarc`'ta birden fazla TXT olan alan adlarında kayıt **teke indirilir**:

- Zaten istenen değerdeki kayıt (yoksa ilk `v=DMARC1` kaydı, o da yoksa ilki) güncellenip kalır.
- **Diğerleri silinir.** `_dmarc`'taki DMARC olmayan TXT'ler de silinir (ör. `baska-dogrulama=1`);
  `_dmarc`'ta ikinci bir TXT DMARC'ı bozar.

Silmeleri istemiyorsanız:

- önizlemede o kalemleri işaretten çıkarın, ya da
- `on_duplicates = "conflict"` yazın: birden fazlaysa dokunmaz, `CONFLICT` raporlar.

Yalnız DMARC kayıtlarına dokunmak için dar seçim: `select = { mode = "prefix", value = "v=DMARC1" }`.

CLI ile adım adım uygulama: [CLI.md › Örnek akış](CLI.md#örnek-akış-dmarc).

---

## Eski biçim

En üstte `[[conditions]]` / `[[actions]]` olan dosyalar (ör. `jobs/dmarc-standart.toml`) eski
biçimdir.

- Yüklenirken tek kurala (`rules[0]`) çevrilir ve aynı planı üretir.
- İki biçim aynı dosyada birlikte kullanılamaz.
- Arayüz ve CLI bir işi kaydederken her zaman `[[rules]]` biçimini yazar.

**Eski biçimdeki adlar.** Eski dosyalarda isimler desen değildi: `name = "*"` yalnız joker kaydı
(`*.ornek.com`), `"*.mail"` literal adı gösterirdi. Bu dosyalar yüklenirken desen karakterleri
literal yapılır (`"*"` → `"[*]"`); plan değişmez.
