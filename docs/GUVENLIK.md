# Güvenlik

[README'ye dön](../README.md)

cfdns toplu değişiklik yapar; bu yüzden her adımda yanlışlıkla bir şeyin değişmesini önleyecek
şekilde tasarlanmıştır. Bu belge önlemleri bir arada listeler.

## Hiçbir şey sormadan değişmez

- Önizleme, arama, canlı deneme ve listeler **hiçbir şeyi değiştirmez**.
- Değiştiren tek adım `evet` yazılan onaydır. Arayüzde onay penceresi çift çizgilidir (`╔═╗`) ve
  ` DEĞİŞİKLİK MODU ` yazar.
- CLI'da `cfdns plan` yalnız okur. `cfdns apply` ve `cfdns rollback` özet gösterip `evet` ister;
  `--yes` bu onayı bilerek atlar (betik/CI için).
- Önizlemeden sonra seçili hesap değişirse uygulama yapılmaz; önizlemenin yenilenmesi istenir.
- Kaydedilmemiş iş varken çıkmaya ya da geri gitmeye çalışırsanız program sorar.
- `apply --only` içindeki bir zone planda yoksa (yazım hatası) hiçbir şey uygulanmaz.

## Uygulama anında son kontrol

- Her kayıt uygulanmadan hemen önce Cloudflare'den yeniden okunur. Arada değişmiş kayda
  (içerik, ttl, proxied, priority ya da yorum) dokunulmaz; kalem hata olarak günlüğe yazılır.
- Yanıtı alınamayan isteklerde (zaman aşımı/5xx) sonuç Cloudflare'den tekrar okunarak doğrulanır.
  Doğrulanamazsa kalem `[belirsiz]` işaretiyle `failed` yazılır.
- Durdurma güvenlidir: arayüzde `[ Güvenli durdur ]`, CLI'da Ctrl+C yeni istek başlatmaz,
  sürmekte olanı bitirip kaydeder.

## Kural düzeyinde önlemler

- İki eylem aynı kaydı hedeflerse ikincisi **çakışma** olur ve uygulanmaz.
- `@` gibi çok amaçlı adlarda TXT/SPF için "hangisi" (`select`) yazılmazsa iş geçersizdir; doğrulama
  TXT'leri sessizce ezilmez.
- "Hangisi"ne tek başına `*` yazmak hatadır; ikinci bir DMARC kaydı eklenmesini önler.
- Ayrıntılar: [IS-DOSYASI.md › Hangisi](IS-DOSYASI.md#hangi-kayıt-güncellenir-select-fark-etmez-ve-tek-amaçlı-adlar) ve
  [Yıldız uyarısı](IS-DOSYASI.md#yıldız-uyarısı).

## Her değişiklik günlüğe yazılır

- Her kalem için önce `intent`, sonra `done` ya da `failed` kaydı yazılır; her yazımdan sonra dosya
  diske senkronlanır.
- Kayıtta değişiklik öncesi hal (`before`), istenen hal (`requested`) ve Cloudflare'in döndürdüğü
  son hal (`after`) bulunur.
- Günlük yalnız eklenir (append-only); eski kayıtlar değiştirilmez.
- Dosya yapısı: [CLI.md › Günlük klasörü](CLI.md#günlük-klasörü).

## Geri alma

- Her işlem geri alınabilir: arayüzde **5 Geçmiş** › `[ Geri al… ]`, CLI'da `cfdns rollback <run_id>`.
- Geri alma da önce önizlenir (`↺ GERİ ALMA` kipi) ve `evet` ister.
- Run'dan sonra başkası tarafından değiştirilmiş kayıtlara dokunulmaz (`CONFLICT`).
- Ayrıntılar: [CLI.md › Günlük ve geri alma](CLI.md#günlük-ve-geri-alma).

## Token ve ayar dosyası

- Token hiçbir zaman ekranda, günlükte ya da hata mesajında görünmez. Arayüzde yapıştırılan token
  `********` olarak görünür.
- Önerilen yol token'ı ortam değişkeninde tutmaktır; ayar dosyasına yalnız değişkenin adı yazılır.
- Token ayar dosyasına yazılırsa Linux/macOS'ta dosya izni `600` yapılır. Dosya başkalarınca
  okunabilir durumdaysa `cfdns` uyarı verir (Windows'ta bu denetim yapılmaz).
- Token'ı yalnız gereken izinlerle oluşturun: `Zone › Zone › Read` ve `Zone › DNS › Edit`; Zone
  Resources'ta `All zones from an account` ile tek bir hesabın alan adlarıyla sınırlı. Global API
  Key desteklenir ama önerilmez.
- Canlı deneme kayıtları yalnızca izninizle ve yalnızca okuyarak alır. Önbellek bellekte kalır,
  diske yazılmaz.

## Test sunucusu uyarısı

`CFDNS_API_BASE` ayarlıysa (test sunucusu) arayüzde her ekranın üstünde uyarı şeridi, CLI'da uyarı
görünür. `http://` yalnız loopback (127.0.0.1/localhost) için kabul edilir.
