//! Y1 yardım içerikleri: her `ScreenId` için `page`, konu metinleri `tab`
//! (v2: Kurallar, Parçalar, Desenler, Yer tutucular konuları; sözlükte kural terimleri).
//! Altyapı (konu listesi, kaydırma, "Ayarlar" konusu) `screens/help.rs`'tedir.
//!
//! Her sayfa: ekranın amacı, düğmelerin listesi (etiket + ne yapar), boş/hata durumlarında ne
//! yapılır ve kısayollar. Sözlük §5.6 tablosuyla tutarlıdır (test: `glossary_matches_spec`).
//! Metinler satır satırdır; Core gövdeyi pencere genişliğine göre sarar.

use crate::tui::screen::ScreenId;
use crate::tui::screens::help::{HelpPage, HelpTab};

/// "Bu ekran" sekmesinin sayfası.
pub fn page(id: ScreenId) -> HelpPage {
    let (title, body): (&str, &str) = match id {
        ScreenId::Small => ("Pencere çok küçük", SMALL),
        ScreenId::Menu => ("Ana menü", MENU),
        ScreenId::Welcome => ("Karşılama (Kurulum 1/3)", WELCOME),
        ScreenId::TokenGuide => ("Token nasıl oluşturulur (Kurulum 2/3)", TOKEN_GUIDE),
        ScreenId::AccountForm => ("Hesap ekle / düzenle", ACCOUNT_FORM),
        ScreenId::VerifyResult => ("Bağlantı testi sonucu", VERIFY_RESULT),
        ScreenId::Accounts => ("Cloudflare hesapları", ACCOUNTS),
        ScreenId::AccountPicker => ("Hesap seçin", ACCOUNT_PICKER),
        ScreenId::CfAccounts => ("Token'ın eriştiği Cloudflare hesapları", CF_ACCOUNTS),
        ScreenId::Zones => ("Alan adlarım", ZONES),
        ScreenId::Records => ("DNS kaydı ara", RECORDS),
        ScreenId::Jobs => ("Kayıtlı işlerim", JOBS),
        ScreenId::Editor => return editor_page(),
        ScreenId::Scan => ("Önizleme hazırlanıyor", SCAN),
        ScreenId::Preview => ("Önizleme ekranı", PREVIEW),
        ScreenId::Detail => ("Değişiklik ayrıntısı", DETAIL),
        ScreenId::ConfirmApply => ("Uygulama onayı", CONFIRM),
        ScreenId::Applying => ("Uygulanıyor", APPLYING),
        ScreenId::Result => ("Sonuç", RESULT),
        ScreenId::History => ("Geçmiş ve geri alma", HISTORY),
        ScreenId::RunDetail => ("İşlem ayrıntısı", RUN_DETAIL),
        ScreenId::Help => ("Yardım ve sözlük", HELP),
    };
    HelpPage {
        title: title.into(),
        body: body.into(),
    }
}

/// İş düzenleyici (E1) sayfası (`page(ScreenId::Editor)`).
pub fn editor_page() -> HelpPage {
    HelpPage {
        title: "İş düzenleyici".into(),
        body: EDITOR.into(),
    }
}

/// Konu metinleri (Kurallar, Parçalar, Desenler, Yer tutucular, Sözlük, Tuşlar ve fare,
/// Güvenlik, Sık sorulanlar). "Bu ekran" ve "Ayarlar" `screens/help.rs`'te üretilir.
pub fn tab(t: HelpTab) -> &'static str {
    match t {
        HelpTab::Rules => RULES,
        HelpTab::Pieces => PIECES,
        HelpTab::Patterns => PATTERNS,
        HelpTab::Placeholders => PLACEHOLDERS,
        HelpTab::Glossary => GLOSSARY,
        HelpTab::Keys => KEYS,
        HelpTab::Safety => SAFETY,
        HelpTab::Faq => FAQ,
        HelpTab::ThisScreen | HelpTab::Settings => "",
    }
}

// ====================================================================== ekran sayfaları

const SMALL: &str = "\
cfdns'in düzgün görünmesi için pencere en az 80 sütun x 24 satır olmalıdır.
• Pencerenin köşesinden sürükleyerek büyütün ya da yazı boyutunu küçültün (Ctrl ve - tuşları).
• Devam eden bir işlem varsa arka planda sürer; hiçbir şey kaybolmaz.
• Pencere büyüyünce kaldığınız ekran aynen görünür.
• Çıkmak için: Ctrl+C.";

const MENU: &str = "\
Buradan başlarsınız. Bu ekranda hiçbir şey değişmez.
Seçenekler (↑↓ ve Enter, 1-6 tuşu ya da fareyle tek tık):
• 1 Yeni iş: kural yaz: iş düzenleyiciyi açar. İşi \"EĞER … İSE …\" kurallarıyla serbestçe yazarsınız; başlangıç noktaları (A kaydı, çapraz kural, her eşleşen kayıt için, DMARC, SPF, MX, kayıt silme, yalnız rapor) isteğe bağlıdır ve hiçbir alanı kilitlemez.
• 2 Kayıtlı işlerim: daha önce kaydettiğiniz işleri açar, önizler, düzenler.
• 3 Alan adlarım: alan adlarınızı (domain), durumlarını ve e-posta (MX) sunucularını gösterir. Yalnızca okur.
• 4 DNS kaydı ara: tüm alan adlarınızda bir kaydı bulur. Yalnızca okur.
• 5 Geçmiş ve geri alma: yapılan değişiklikleri gösterir; gerekirse geri alırsınız.
• 6 Cloudflare hesapları: hesap ekleme, bağlantı testi, çalışılacak hesabı seçme.
Düğmeler:
• [ Aç ]: imleçteki seçeneği açar.
• [ Yardım (F1) ]: bu yardımı açar.
• [ Çıkış (Q) ]: programı kapatır (önce sorar).
\"Nasıl çalışır\" paneli akışı özetler: kural yaz → önizle → \"evet\" ile onayla → sonuç. \"Son işlem\" paneli en son uygulanan işi gösterir; [ Geçmişte göster ] onun ayrıntısını açar. Geniş pencerede sağda \"Hesap özeti\" (alan adı sayısı, son işlemler) görünür. Yarım kalmış bir işlem varsa \"⚠ Yarım kalmış işlem\" ve [ İncele ] görünür.
Hesap seçilmemişse Cloudflare'e bağlanan seçeneklerin (1, 3, 4) altında \"⚠ Önce bir hesap seçin (6)\" yazar; onları açarsanız önce hesap seçmeniz istenir. Kayıtlı işlerim (2) ve Geçmiş (5) hesap seçmeden de açılır.
Kısayollar: 1-6 doğrudan açar · ? yardım · Q ya da Esc çıkış.";

const WELCOME: &str = "\
cfdns'i ilk kez açıyorsunuz: henüz tanımlı bir Cloudflare hesabı yok. Bu ekranda hiçbir şey değişmez.
cfdns, Cloudflare'de yönettiğiniz çok sayıda alan adının (domain) DNS kayıtlarını tek seferde ve güvenle değiştirir.
Nasıl çalışır? 1 Hesap → 2 Kural (EĞER … İSE …) → 3 Önizleme (hiçbir şey değişmez) → 4 Uygula ('evet' yazarak) → 5 Sonuç (geri alınabilir).
Düğmeler:
• [ Başlayalım ]: Cloudflare'de token oluşturma adımlarını gösterir (Kurulum 2/3).
• [ Zaten token'ım var: hesap ekle ]: doğrudan hesap formunu açar (Kurulum 3/3).
• [ Çıkış (Q) ]: programı kapatır.
Ayar dosyası okunamazsa bu ekran yerine hata kutusu çıkar; dosyayı düzeltip cfdns'i yeniden başlatın.";

const TOKEN_GUIDE: &str = "\
Token, programın sizin adınıza Cloudflare'e bağlanmasını sağlayan anahtardır. Bu ekranda hiçbir şey değişmez.
Adımlar (tarayıcıda):
• dash.cloudflare.com → sağ üstteki kişi simgesi → My Profile (Profilim) → API Tokens.
• Create Token → \"Edit zone DNS\" şablonunda Use template.
• Permissions (İzinler): Zone · DNS · Edit ve Zone · Zone · Read. İkincisi yoksa + Add more ile ekleyin.
• Zone Resources: Include · All zones from an account · hesabınız (yalnız o hesabın alan adları).
• Continue to summary → Create Token → görünen uzun metni KOPYALAYIN (bir daha gösterilmez).
İsteğe bağlı: \"Erişilen hesaplar\" listesi için Account · Account Settings · Read izni.
Hesaba ait token (Account API Tokens) kullanıyorsanız sonraki adımda Gelişmiş seçenekler › Account ID alanını doldurun.
Düğmeler: [ İleri: token'ı girin ] → hesap formu · [ Geri ] → karşılama.";

const ACCOUNT_FORM: &str = "\
Hesaba kısa bir ad verin ve token'ın nereden okunacağını seçin. Yalnızca ayar dosyası yazılır; DNS kayıtları değişmez.
Alanlar:
• Hesap adı: kendi verdiğiniz kısa ad (harf, rakam, - ve _). Örn: ornek.
• Token nereden okunsun?: \"Ortam değişkeninden\" (önerilen; token dosyaya yazılmaz) ya da \"Token'ı buraya yapıştıracağım\" (ayar dosyasına yazılır; Linux/macOS'ta izin 600).
• Ortam değişkeninin adı: örn. CF_API_TOKEN_ORNEK. Yanında \"tanımlı / tanımlı değil\" yazar; değer asla gösterilmez.
• Token: yapıştırılan değer yalnızca 8 yıldız ve uzunluk olarak görünür.
• Gelişmiş seçenekler: Account ID (hesaba ait token'da gerekli) ve açıklama.
Düğmeler:
• [ Kaydet ve test et ]: ayar dosyasını yazar, hesabı seçer ve bağlantıyı dener. Hatalı alan varken devre dışıdır; basınca ilk hatalı alana gider.
• [ Geri ]: formdan çıkar (doldurduysanız önce sorar).
Düzenle kipinde ad değiştirilemez; token alanını boş bırakırsanız eski token korunur. Kaydedince ayar dosyasındaki elle yazılmış yorumlar korunmaz.";

const VERIFY_RESULT: &str = "\
cfdns token'ın çalışıp çalışmadığını Cloudflare'e sordu. Hiçbir şey değişmedi.
Sonuçlar:
• ✓ Token geçerli ve etkin: her şey hazır.
• ✗ Cloudflare token'ı reddetti: yanlış kopyalanmış ya da iptal edilmiş olabilir → [ Hesabı düzenle (E) ].
• ⚠ Token etkin değil: önizleme ve uygulama başarısız olur; Cloudflare panelinden token'ı kontrol edin.
• ✗ Ortam değişkeni tanımlı değil: terminalde tanımlayıp (Linux/macOS: export AD='…', Windows PowerShell: $env:AD='…') cfdns'i yeniden başlatın.
• ✗ Hesaba ait token, Account ID yok: Hesabı düzenle › Gelişmiş › Account ID.
• ✗ Cloudflare'e ulaşılamadı: internet bağlantınızı kontrol edip [ Tekrar dene (T) ].
Düğmeler: [ Yeni iş: kural yaz ] iş düzenleyiciyi açar · [ Ana menü ] · [ Başka hesap ekle (N) ] · (Hesaplar'dan gelindiyse) [ Hesaplara dön ].
Doğrulama sürerken beklemek zorunda değilsiniz; düğmeler çalışır.";

const ACCOUNTS: &str = "\
Bu programa tanıttığınız Cloudflare hesapları. Token'lar hiçbir zaman gösterilmez. Bu ekranda hiçbir şey değişmez.
● işareti şu an kullanılan hesabı gösterir. Durum: ✓ bağlı · ⚠ etkin değil · ✗ token yok · ✗ reddedildi · ✗ bağlanamadı · · test edilmedi.
Düğmeler:
• [ Bu hesabı kullan (U) ] (Enter da): hesabı seçer ve bağlantıyı dener. Yüklü işin hesabı farklıysa sorar. Uygulama sürerken hesap değiştirilemez.
• [ Test et (T) ]: seçili satırdaki hesabın bağlantısını yeniden dener.
• [ Yeni (N) ]: yeni hesap formu.
• [ Düzenle (E) ]: seçili hesabı değiştirir (token, Account ID, açıklama).
• [ Erişilen hesaplar… ]: bu token'ın gördüğü Cloudflare hesaplarını listeler.
• [ Geri ]: önceki ekran.
Fare: satıra tık seçer, seçili satıra ikinci tık = Kullan. Üst çubuktaki hesap adına tıklayınca da bu ekran açılır.
Hesap yoksa: [ Yeni (N) ] ile ekleyin.";

const ACCOUNT_PICKER: &str = "\
Açmak istediğiniz ekran bir Cloudflare hesabı gerektiriyor. Bu ekranda hiçbir şey değişmez.
• Listeden bir hesap seçip [ Seç ve devam et ]'e basın; hesap doğrulanır ve istediğiniz ekran açılır.
• [ Yeni (N) ]: yeni hesap ekler; kayıttan sonra bu seçiciye dönersiniz.
• [ Geri ] / Esc: vazgeçer.
Tek hesabınız varsa bu seçici gösterilmez; o hesap otomatik seçilir.";

const CF_ACCOUNTS: &str = "\
Seçili hesabın token'ının görebildiği Cloudflare hesapları (account) ve kimlikleri (Account ID). Bu ekranda hiçbir şey değişmez; yalnızca istersiniz ayar dosyası güncellenir.
Token birden fazla Cloudflare hesabına erişiyorsa önizleme varsayılan olarak hepsindeki alan adlarını tarar.
Düğmeler:
• [ Bu kimliği kaydet (S) ]: seçili Account ID'yi hesap ayarına yazar (tek hesaba kısıtlar). Önce sorar.
• [ Kısıtlamayı kaldır ]: Account ID'yi siler (tüm hesaplar). Önce sorar.
• [ Yenile (Y) ]: listeyi Cloudflare'den yeniden okur.
• [ Geri ].
İş bazında kısıtlama: İş düzenleyici › İş sekmesi › Account ID.
Liste boşsa: token'a \"Account Settings · Read\" izni verilmemiş olabilir; bu, alan adı işlemleri için gerekli DEĞİLDİR.";

const ZONES: &str = "\
Hesaptaki alan adları (domain), durumları ve e-postaların gittiği sunucular (MX). Bu ekranda hiçbir şey değişmez; Cloudflare yalnızca okunur.
• Ara: alan adında ve MX değerinde arar (büyük/küçük harf fark etmez).
• [x] E-posta sunucusunu (MX) göster: her alan adının MX kayıtlarını da okur. Çok alan adında yavaş olabilir; okuma sürerken [ Durdur ] güvenlidir.
• \"○ bekliyor\" alan adları Cloudflare kurulumu bitmemiş olanlardır; işlere varsayılan olarak dahil edilmez.
• Gelişmiş: Account ID ile tek Cloudflare hesabına kısıtlama.
Düğmeler:
• [ DMARC işi başlat (N) ]: iş düzenleyiciyi DMARC başlangıç noktasıyla açar; K1 (MX) değeri seçili satırın MX'iyle dolu gelir (MX yoksa devre dışı). Kuralın her parçası sonradan değişir.
• [ Kayıtlarını ara (/) ] (Enter da): bu alan adında DNS kaydı arar.
• [ Yenile (Y) ] · [ Geri ].
Boşsa: hesapta alan adı yok ya da token'ın Zone · Read izni yok.";

const RECORDS: &str = "\
Tüm alan adlarınızda belirli DNS kayıtlarını bulur. Örn: kayıt tipi TXT, isim _dmarc. Bu ekranda hiçbir şey değişmez.
Alanlar:
• Kayıt tipi (zorunlu): A, AAAA, CNAME, MX, TXT… Yazarak süzebilirsiniz.
• İsim: @ = alan adının kendisi; _dmarc → _dmarc.<alan adı>.
• Alan adları: * = hepsi; *.com.tr; virgülle birden çok. Bekleyen alan adları da dahildir.
• İçerik şunu içersin: büyük/küçük harf fark etmez.
• Gelişmiş: Account ID.
Düğmeler:
• [ Ara ]: aramayı başlatır (tarama sürerken [ Durdur ] güvenlidir).
• [ JSON kaydet… (J) ]: sonuçları teknik biçimde (JSON) yeni bir dosyaya yazar.
• [ Bunlarla iş başlat (N) ]: aramadaki tip/isim/içerik ile K1 koşulu dolu boş bir kural açar.
• [Bundan kural yap (K)] (sonuç panelinin alt kenarı): seçili kayıt K1 olur (tip, ad, tam değer); iş düzenleyici açılır. Tab ile de odaklanır.
• [ Geri ].
Hiç kayıt yoksa: isim alanına alan adının tamamını değil yalnız başını yazın (_dmarc, @, www). [ Filtreleri temizle ] ile baştan başlayın.";

const JOBS: &str = "\
İş, \"EĞER … İSE …\" kurallarından oluşan bir tariftir (hangi alan adlarında, hangi koşulda, ne değişecek). Bu ekranda hiçbir şey değişmez.
Liste ./jobs ve ayar klasöründeki jobs/ içindeki .toml dosyalarını gösterir. ● = kaydedilmemiş değişikliği olan iş.
Alttaki \"Bu iş ne yapar?\" bölümü seçili işi sade Türkçe ile anlatır.
Düğmeler:
• [ Önizle (P) ] (Enter da): işi yükler ve önizlemeyi hazırlar. Hiçbir şey değişmez.
• [ Düzenle (E) ]: işi iş düzenleyicide açar (eski biçimli dosya Kural 1 olarak açılır).
• [ Yeni (N) ]: boş bir işle iş düzenleyiciyi açar.
• [ Yenile (Y) ]: klasörleri yeniden tarar.
• [ Başka dosya aç… ]: listede olmayan bir iş dosyasını açar.
• [ Örnek dosya yaz… ]: açıklamalı örnek iş dosyası yazar.
• [ Kopyasını düzenle ]: işin kopyasını (ad-kopya) yeni iş olarak açar.
Okunamayan dosyada \"✗ okunamadı\" yazar; dosyayı bir metin düzenleyicide düzeltip [ Yenile ]'ye basın. Dosya asla silinmez.
İş başka bir Cloudflare hesabı için yazılmışsa üstte uyarı çıkar; önizlemede hangi hesabın kullanılacağı sorulur.";

const SCAN: &str = "\
Alan adlarınız ve kayıtları Cloudflare'den OKUNUYOR. Hiçbir şey değişmez.
• Çubuk kaç alan adının okunduğunu, \"koşulu sağlayan\" sayısı şimdiye kadar eşleşenleri gösterir.
• [ Durdur ] (Esc da) güvenlidir: tarama bırakılır, geldiğiniz ekrana dönersiniz; hiçbir şey değişmez.
Geri alma taramasında geri alınacak kayıtların ŞU ANKİ hâli okunur.
Hata olursa hata kutusu çıkar: [ Tekrar dene ] ya da [ Kapat ].";

const PREVIEW: &str = "\
Bu ekran, işiniz uygulanırsa NE DEĞİŞECEĞİNİ gösterir. Burada hiçbir şey değişmez; Cloudflare yalnızca okunur.
Üstteki özet cümlesi kaç alan adında ne olacağını söyler.
Sekmeler: Değişecekler / Çakışma-Hata / Tümü / Alan adları (neden seçildi ya da seçilmedi).
• [x] kutusu: o satır uygulanacak mı? Kaldırırsanız ona dokunulmaz. Space ya da kutuya tık.
• Alttaki ÖNCE / SONRA paneli seçili satırın tam değerlerini gösterir.
• ⚠ etiket kaybı: eski kayıtta olup yenisinde olmayan parçalar (örn. DMARC rua=). Yalnızca uyarıdır.
• + eklenecek · ~ güncellenecek · - SİLİNECEK · = zaten doğru · · atlandı · ! çakışma (program karar veremedi, dokunmayacak; elle bakın) · ✗ hata.
Düğmeler:
• [ Uygula… (A) ]: onay penceresini açar; 'evet' yazmanız istenir. Seçili satır yoksa devre dışı.
• [ Ayrıntı (D) ] (Enter ya da ikinci tık): seçili satırın tüm alanları.
• [ JSON… (J) ]: önizlemenin tamamını teknik biçimde dosyaya kaydeder.
• [ İşi düzenle (E) ]: iş düzenleyiciye döner; seçili kalemin kuralına odaklanır.
• [ Görünenleri seç (+) ] / [ Hiçbirini seçme (-) ]: yalnızca görünen satırları etkiler.
• [ Ara… ] (/): alan adına göre süzer; Esc aramayı temizler.
• [ Geri ]: önizlemeyi bırakır (sorulmaz; yeniden üretilebilir).
Geri alma önizlemesinde başlıklar ŞU AN / GERİ ALINCA olur; \"? belirsiz\" kalemler varsayılan olarak seçili gelmez.";

const DETAIL: &str = "\
Seçili değişikliğin öncesi ve sonrası, tüm alanlarıyla (içerik, TTL, Proxy, öncelik, not, kayıt kimliği). Hiçbir şey değişmez.
• ÖNCE: şu an Cloudflare'de olan. SONRA: uygulanırsa olacak.
• Eklenecek kayıtta ÖNCE \"(yok, yeni eklenecek)\"; silinecek kayıtta SONRA \"(kayıt silinecek)\" yazar.
• Aynı adda \"hangisi\" seçimine uymayan kayıt varsa ⚠ \"Bu adda N TXT kaydı var ama seçimine uymadı\" satırı çıkar: yeni kayıt onların YANINA eklenir.
• Güncellenecek kayıtta ⚠ \"seçimine uymayan 1 v=DMARC1 kaydı daha var\" yazıyorsa güncelleme uygulansa da adda iki DMARC kalır; _dmarc'ta \"hangisi\"ni \"fark etmez\", \"birden çoksa\"yı \"ilkini güncelle, diğerlerini SİL\" yapın.
Düğmeler: [ Geri ] · [ ◀ Önceki ] / [ Sonraki ▶ ] (← → da) · [ İşareti değiştir ] (Space) · [ Teknik (JSON) ].
Geri almada başlıklar ŞU AN / GERİ ALINCA olur.";

const CONFIRM: &str = "\
DEĞİŞİKLİK MODU: bu adım Cloudflare'deki DNS kayıtlarını GERÇEKTEN DEĞİŞTİRİR.
Pencere neyin değişeceğini özetler: hesap, iş, kaç alan adında kaç ekleme/güncelleme/silme, dokunulmayacaklar ve uyarılar (etiket kaybı, TEST SUNUCUSU, hesap uyuşmazlığı, eski önizleme).
• Onaylamak için kutuya tam olarak evet yazın (büyük/küçük harf fark etmez). \"e\" ya da \"yes\" kabul edilmez.
• [ Uygula ]: 'evet' yazılana kadar devre dışıdır.
• [ Vazgeç ] (Esc): hiçbir şey yapmadan önizlemeye döner. Varsayılan seçenektir.
Bir şey ters giderse: Geçmiş › bu işlem › [ Geri al ]. Uygulamadan hemen önce her kayıt yeniden okunur; bu arada değişmiş olana dokunulmaz.";

const APPLYING: &str = "\
Değişiklikler ŞU ANDA Cloudflare'de uygulanıyor. Lütfen pencereyi kapatmayın.
• Çubuk kaç değişikliğin bittiğini, liste her birinin sonucunu gösterir.
• Her değişiklik önce günlüğe yazılır; yapılanlar sonradan geri alınabilir. İşlem no (run ID) ekranda yazar.
• [ Güvenli durdur ]: yeni değişiklik başlatılmaz, süren istek bitirilip kaydedilir. Yapılanlar yerinde kalır.
• Uygulama sürerken Esc / Geri çalışmaz; hesap değiştirilemez.
• Ctrl+C: çıkmak isteyip istemediğiniz sorulur. İkinci Ctrl+C zorla çıkar (önerilmez).
Bitince sonuç ekranı kendiliğinden açılır.";

const RESULT: &str = "\
Uygulamanın sonucu. İşlem bitti; bu ekranda başka bir şey değişmez.
• Üstteki cümle kaçının başarılı, kaçının başarısız olduğunu söyler.
• ✓ başarılı · ✗ başarısız · — uygulanmadı (durduruldu) · ! dokunulmadı (çakışma — elle bakılmalı).
• Başarısız satırın nedeni sade dille yazar; Enter tam mesajı gösterir.
• İşlem no ve kayıt klasörü altta yazar. Metni kopyalamak için Shift tuşuna basılı tutarak fareyle seçin.
Düğmeler:
• [ Ana menü ] (Esc).
• [ Bu işlemi geri al… (R) ]: önce bir geri alma önizlemesi gösterir; onaylamadan hiçbir şey değişmez.
• [ Geçmişte göster ]: bu işlemin ayrıntısı.
• [ Tekrar önizle ]: önizlemeyi yeniden hazırlar. Tamamlanmış bir işten sonra doğrulama içindir (beklenen: hepsi zaten istenen durumda). İşlemi DURDURDUYSANIZ kalanları uygulamanın yolu budur: uygulananlar \"zaten doğru\" görünür, kalanlar yine listelenir; [ Uygula… ] ile tamamlarsınız.";

const HISTORY: &str = "\
Bu programla yapılan her işlem (en yeni üstte). Bu ekranda hiçbir şey değişmez.
Sekmeler (←→ ya da tık):
• İşlemler: her uygulama bir satırdır. Durum: ✓ bitti, hata yok · ✗ bitti, hatalı kalem var · ⚠ yarım kaldı (program kesilmiş ya da durdurulmuş) · ↺ geri alma işlemi.
• Tüm değişiklik günlüğü: tüm işlemlerdeki değişiklikler kalem başına tek satır (en yeni altta). \"? sonucu bilinmiyor\" = işlem o kalemde yarıda kesildi.
Alttaki panel seçili işlemin başarı göstergesini, \"Kurallar\" satırını (kural başına başarılı değişiklik), işlem no'yu ve kayıt klasörünü gösterir; geri alınmışsa ne zaman geri alındığını yazar. Günlük sekmesinde seçili kalemin kuralı da yazar.
Düğmeler (İşlemler):
• [ Ayrıntı (D) ] (Enter ya da ikinci tık): işlemde değişen her kayıt.
• [ Geri al… (R) ]: işlemin tersini hazırlar; önce ÖNİZLEME gösterilir, onaylamadan hiçbir şey değişmez. Başarılı değişikliği olmayan işlemde devre dışıdır.
• [ Yenile (Y) ]: listeyi yeniden okur.
• [ Geri ].
Düğmeler (Tüm değişiklik günlüğü):
• [ İşleme git (D) ]: seçili kaydın işlemini açar.
• [ 50 daha ]: daha eski 50 kaydı yükler.
• [ Yenile (Y) ] · [ Geri ].
Henüz işlem yoksa: [ Yeni iş: kural yaz ] ile başlayın. Geçmiş okunamazsa klasör yolu yazar; klasörü kontrol edip [ Yenile ]'ye basın.";

const RUN_DETAIL: &str = "\
Bu işlemde yapılan her değişiklik ve sonucu. Bu ekranda hiçbir şey değişmez.
• Sonuç: ✓ tamamlandı · ✗ başarısız · ? sonucu bilinmiyor (işlem yarıda kesildi; geri alma önizlemesinde \"? belirsiz\" olarak görünür).
• Her satır bir değişikliktir: \"başlatıldı\" kaydı ile sonucu tek satırda birleştirilir. [ ] Ham günlüğü göster işaretlenirse kayıtlar ayrı ayrı görünür.
• Kalemler kurala göre gruplanır (\"── Kural 1 'A taşıma' (3) ──\"); Kural sütunu kuralın numarasıdır. Kural bilgisi işlemin plan.json ve job.toml dosyalarından okunur; eski işlemlerde hepsi \"Kural 1\" altında toplanır, plan.json yoksa gruplama yapılmaz ve Kural sütunu — olur.
• Alttaki panel: ÖNCE (değişiklikten önceki hâl), İSTENEN (hedef değer), SONRA (Cloudflare'in yanıtı), Mesaj ve Kural (kural + eylem, örn. Kural 1 'A taşıma' · E1 DEĞİŞTİR).
Düğmeler:
• [ Geri al… (R) ]: bu işlemin tersini hazırlar; önce önizleme gösterilir.
• [ Teknik (JSON) ]: seçili satırın günlükteki ham kaydı.
• [ Geri ].
Enter ya da satıra ikinci tık: tüm alanlarıyla tam ayrıntı penceresi.
Günlükte okunamayan satır varsa üstte \"⚠ Günlükte n satır okunamadı, atlandı\" yazar; diğer kayıtlar ve geri alma yine çalışır.";

const HELP: &str = "\
Yardım ve sözlük. Bu ekranda hiçbir şey değişmez.
• Konular (solda): Bu ekran · Kurallar · Parçalar · Desenler · Yer tutucular · Sözlük · Tuşlar ve fare · Güvenlik · Sık sorulanlar · Ayarlar. ↑↓, ←→ ya da tık ile seçin.
• Tab metne geçer; ↑↓, PgUp/PgDn ya da tekerlek ile kaydırın. Konum sağ altta yazar (1-14 / 31).
• [ Kapat ] (Esc ya da F1): kaldığınız ekrana döner. Arkadaki işlemler sürer.";

const EDITOR: &str = "\
Kural düzenleyici. Kaydetmek ve önizlemek DNS'e dokunmaz.
Bir iş, sırayla değerlendirilen kurallardan oluşur. Her kural bir cümledir:
  EĞER [kapsam] K1 [ad] adlı [tip] kayıtlarından [nicelik] [değer] ise
  İSE  E1 [AYARLA] [ad] adlı [tip] kaydı → [yeni değer]
Köşeli parantez içindeki her parça değişir: Enter ya da tık, o parçanın penceresini açar. Hiçbir alan kilitli değildir; başlangıç noktası yalnızca bir kural ekler.
• Kural şeridi (üstte): İş sekmesi ve kurallar (● açık / ○ kapalı, ✗ sorun sayısı). PgUp/PgDn önceki/sonraki kural.
• Panel sekmeleri: Cümle · Tablo · Canlı · TOML. Canlı deneme kayıtları izninizle bir kez okur, yerelde dener; diske yazmaz.
• Kenar düğmeleri: [+ Koşul] [+ Eylem] [Kopyala] [Sil] [↑][↓] [● Açık] […].
Kurallar birbirinin sonucunu görmez; hepsi alan adının İLK haline bakar. İki eylem aynı kaydı hedeflerse ikincisi \"çakışma\" olur.
Düğmeler: [ Önizle (P) ] (hata varken devre dışı) · [ Kaydet (S) ] · [ + Kural (N) ] · [ Başlangıç… (B) ] · [ Geri ] (kaydedilmemişse sorar).
Tuşlar: ←→ parçalar · Alt+↑/Alt+↓ taşı · Ctrl+Z / Ctrl+Y taslakta geri / ileri · F5 Cümle ⇄ Canlı · { yer tutucu listesi.";

// ====================================================================== konular (v2)

const RULES: &str = "\
Bir iş (jobs/<ad>.toml) sıralı kurallardan oluşur. Her kural: EĞER (kapsam + koşullar) İSE (eylemler).
• Kapsam: kuralın baktığı alan adları. Boşsa işin kapsamı kullanılır.
• Koşullar (K1, K2 …): VE (hepsi sağlanmalı) ya da VEYA (en az biri yeterli) ile birleşir; kural başına tek bağlaç vardır. Karışık mantık için kuralı kopyalayın.
• Eylemler (E1, E2 …): AYARLA (kaydı bu değere getir, yoksa ekle) / DEĞİŞTİR / SİL.
• Eylemsiz kural \"yalnızca rapor\"dur: koşulu sağlayan alan adlarını listeler, hiçbir şeyi değiştirmez.
• Koşulsuz kural kapsamdaki her alan adında çalışır (kartta ⚠ ile uyarılır).
Değerlendirme:
• Koşullar, kuralın çalıştığı alan adının KENDİ kayıtlarına bakar.
• Her alan adının kayıtları bir kez okunur. Kurallar sırayla ama hepsi alan adının İLK haline göre değerlendirilir: bir kuralın değişikliği diğerinin koşulunu etkilemez.
• İki eylem (aynı ya da farklı kuraldan) aynı kaydı hedeflerse ikincisi \"çakışma\" olur; önizlemede ! ile görünür ve uygulanmaz.
• ○ kapalı kural önizlemede ve uygulamada atlanır; ● açık kural çalışır.
• Sıra önemlidir: Alt+↑ / Alt+↓ ya da [↑][↓] kenar düğmeleriyle taşınır; K/E numaraları ve \"her eşleşen kayıt için\" referansları kendiliğinden güncellenir.
Örnekler:
• Her alan adında A 203.0.113.10 ise 198.51.100.20 yap: K1 A * tam olarak 203.0.113.10; E1 DEĞİŞTİR A her ad, 203.0.113.10 olanları → 198.51.100.20.
• ornek.com.tr'de A @ = 203.0.113.10 ise TXT'yi güncelle (çapraz kural): kapsam ornek.com.tr; K1 A @ tam olarak 203.0.113.10; E1 AYARLA TXT @ → yeni değer, hangisi \"v=spf1\" ile başlayan.
• A kaydı 203.0.113.10 olan HER ad için aynı addaki TXT'yi ayarla: K1 A * tam olarak 203.0.113.10; E1 [K1'in bulduğu HER kayıt için] AYARLA TXT {match.sub} → değer.
Önizlemede her değişiklik hangi kuraldan geldiğini (Kural sütunu) gösterir; geçmişte kalemler kurala göre gruplanır.";

const PIECES: &str = "\
Kural cümlesindeki köşeli parantezli her öğe bir parçadır. Enter, tık ya da ←→ ile gelip Enter: parça penceresi açılır. Serbest yazabilir ya da öneriden seçebilirsiniz; liste yalnızca öneridir.
• [kapsam]: her alan adında / ornek.com.tr alan adında / 3 alan adında: … / *.com.tr alan adlarında (test-* hariç) / … (bekleyenler dahil).
• [ad]: kayıt adı deseni (bkz. Desenler). DEĞİŞTİR/SİL'de [her ad] olabilir.
• [tip]: A, AAAA, CNAME, MX, TXT, NS, SRV, CAA … Listede olmayan tip de yazılabilir.
• [nicelik]: en az biri / hepsi / hiçbiri. \"hiçbiri\" olumsuz koşuldur: böyle bir kayıt YOKSA sağlanır.
• [değer] ve [seçim]: değeri ne olursa / tam olarak … / \"…\" ile başlayan / \"…\" içeren / regex /…/; harf duyarlıysa sonuna (harf duyarlı) eklenir. '*' burada joker DEĞİLDİR, harfiyen aranır: her değer için \"değeri ne olursa\" seçin.
• [VE] / [VEYA]: koşulların nasıl birleşeceği; 2. koşuldan itibaren görünür.
• [AYARLA] [DEĞİŞTİR] [SİL]: eylem türü. Tür değişince diğer alanlar korunur. SİL ve \"ilkini güncelle, diğerlerini SİL\" kırmızı yazılır.
• [yeni değer]: yazılacak içerik; yer tutucular kullanılabilir (bkz. Yer tutucular).
• hangisi [seçim] (AYARLA): aynı addaki kayıtlardan hangisine dokunulacağı; seçime uymayan mevcut kayıt güncellenmez. _dmarc, _mta-sts, _smtp._tls ve <seçici>._domainkey yalnız tek bir işin TXT'sini taşır: orada \"fark etmez\" + \"ilkini güncelle, diğerlerini SİL\" (teke indir) önerilen yoldur, TXT ne olursa olsun güncellenir, fazlası silinir (DMARC başlangıç noktası böyle gelir). Diğer adlarda (@, www …) TXT'de \"hangisi\" seçilmeden kalırsa (yeni değişikliğin varsayılanı) hatadır; \"fark etmez\" bilerek seçilirse parça [⚠ değeri ne olursa] olur ve ⚠ uyarı verir (SPF ve doğrulama TXT'leri de değişir; SPF için \"v=spf1\" ile başlayan seçin), \"teke indir\" ile birlikte ise hatadır. '*' yazmayın (joker değildir): F2 uygun seçime çevirir.
• yoksa [ekle / dokunma] · birden çoksa [çakışma say / ilkini güncelle, diğerlerini SİL / hepsini güncelle].
• Ek ayarlar (varsayılan dışındaysa satırda): TTL, proxy, öncelik, not, seçimde harf duyarlılığı. Hepsi \"Tüm ayarlar…\" penceresinde.
• [K1'in bulduğu HER kayıt için]: \"her eşleşen kayıt için\" (for_each). Eylem, koşulun eşleştirdiği her kayıt için ayrı çalışır; altında örnek satırı görünür.
• [? …]: doldurulması gereken boş parça. ✗ hatalı parça; satırın altında ileti ve varsa [ Öneri: … ] düğmesi çıkar.
• Satır sonundaki […] menüsü: Tüm ayarlar…, Yukarı taşı, Aşağı taşı, Kopyala, Sil.
Hatalı ya da eksik parça varken [ Önizle ] devre dışıdır; taslak yine de saklanır, hiçbir şey kaybolmaz.";

const PATTERNS: &str = "\
Kayıt adı bir desendir ve kuralın çalıştığı alan adına göre yorumlanır (örnek alan adı: alpha.com.tr):
• @ : alan adının kendisi → alpha.com.tr
• * : alan adındaki HER ad (@ dahil) — yalnız ad ve kapsam alanlarında; değer/\"hangisi\"de '*' joker değildir
• www : göreli tam ad → www.alpha.com.tr
• *.mail : \"mail\" ile biten alt adlar → a.mail.alpha.com.tr
• srv-* : \"srv-\" ile başlayan adlar → srv-1.alpha.com.tr
• ad.com. (sonda nokta): mutlak ad; alan adı eklenmez
• [*] : adı tam olarak \"*\" olan kayıt (joker kayıt)
AYARLA'da ad tek bir kayıt olmalıdır, desen olamaz. Desenle birden çok kayda dokunmak için DEĞİŞTİR/SİL ya da \"her eşleşen kayıt için\" + {match.sub} kullanın.
Kapsam desenleri alan adı seçer: * = hepsi, *.com.tr = .com.tr ile bitenler, virgülle birden çok; hariç tutulanlar ayrıca yazılır (örn. test-*). Bekleyen (kurulumu bitmemiş) alan adları varsayılan olarak dahil edilmez.";

const PLACEHOLDERS: &str = "\
Yeni değerde ve AYARLA adında kullanılabilen yer tutucular. Metin alanında { yazınca liste açılır; kullanılamayanlar nedenleriyle soluk görünür.
• {zone}: alan adının kendisi (her yerde). Örn. rua=mailto:dmarc@{zone}.
• {old}: yalnız DEĞİŞTİR'de; kaydın mevcut değeri. Örn. {old} include:_spf.yeni.net.
• {1} … {9}: yalnız DEĞİŞTİR'de ve seçim regex ise; yakalama grupları.
• {match.name}: yalnız \"her eşleşen kayıt için\" açıkken; eşleşen kaydın tam adı (FQDN).
• {match.sub}: eşleşen kaydın alan adına göre adı; alan adının kendisi için @.
• {match.content}: eşleşen kaydın değeri.
• {match.type}: eşleşen kaydın tipi.
Örnek: \"A kaydı 1.2.3.4 olan her ad için aynı addaki TXT'yi y yap\": K1 A * tam olarak 1.2.3.4; E1 [K1'in bulduğu HER kayıt için] AYARLA TXT {match.sub} → y.
Pencerelerdeki \"Örnek:\" satırı yer tutucuları kapsamdaki ilk alan adıyla, motorla aynı biçimde açar. Kurala uymayan yer tutucuda parça ✗ gösterir ve nedenini yazar.";

// ====================================================================== sekmeler

const GLOSSARY: &str = "\
Ekranda kullanılan sözcükler ve teknik karşılıkları (parantez içinde).
• Cloudflare hesabı / hesap (profile): bu programa tanıttığınız hesap; \"hesap adı\" kendi verdiğiniz kısa addır.
• Cloudflare hesabı (account) / Account ID (account_id): Cloudflare'deki asıl hesap ve kimliği. Yalnız Gelişmiş seçeneklerde ve Erişilen hesaplar ekranında görünür.
• API anahtarı (token): programın sizin adınıza Cloudflare'e bağlanmasını sağlayan anahtar. Bir şifre gibidir; ekranda asla gösterilmez.
• ortam değişkeni (token_env): token'ı dosyaya yazmadan terminalde tutmanın yolu (Linux/macOS: export AD='…'; Windows PowerShell: $env:AD='…').
• alan adı (domain) (zone): ornek.com gibi.
• DNS kaydı (record): alan adının bir ayarı (MX, TXT, A …).
• @ : alan adının kendisi (örn. ornek.com'un kendi MX kaydı).
• iş tanımı / iş (job): hangi alan adlarında, hangi koşulda, ne değişecek tarifi. .toml dosyası olarak kaydedilir.
• koşul (condition): bir alan adının işleme alınması için sağlaması gereken şart.
• en az biri / hepsi / hiçbiri (quantifier any/all/none): koşula kaç kaydın uyması gerektiği.
• fark etmez / tam olarak / … ile başlar / … içerir / düzenli ifade (regex) (match any/exact/prefix/contains/regex): değerin nasıl karşılaştırılacağı.
• kaydı bu değere getir (yoksa ekle) / değeri değiştir / kayıtları sil (upsert / replace / delete): değişiklik türleri.
• hangi mevcut kayıtlar? (select): değişikliğin hangi kayda dokunacağı.
• kayıt yoksa: ekle / dokunma (atla) (on_missing create/skip).
• birden fazlaysa: çakışma say, dokunma / ilkini güncelle, diğerlerini SİL / hepsini güncelle (on_duplicates conflict/collapse/update_all).
• Proxy (turuncu bulut): değiştirme / açık / kapalı (proxied): trafiğin Cloudflare üzerinden geçip geçmediği. Yalnız A, AAAA, CNAME.
• önizleme (hiçbir şey değişmez) (plan / dry-run): ne değişeceğini gösterir; Cloudflare yalnızca okunur.
• uygula (apply): değişiklikleri Cloudflare'de yapar. Yalnızca 'evet' yazıp onaylayınca.
• eklenecek / güncellenecek / SİLİNECEK / zaten doğru / atlandı / çakışma — elle bakılmalı / hata (Create/Update/Delete/NoChange/Skip/Conflict/Error): önizlemedeki satır türleri.
• işlem, işlem no (run ID) (run, run_id): bir uygulamanın kaydı ve numarası.
• günlük; başlatıldı / tamamlandı / başarısız (journal, intent/done/failed): her değişiklik önce \"başlatıldı\", sonra sonucu ile günlüğe yazılır.
• geri al (rollback): bir işlemin başarılı değişikliklerini eski hâline döndürür.
• önizlemeden/işlemden sonra elle değiştirilmiş (çakışma) (drift): kayıt bu arada başkası tarafından değiştirilmiş; üzerine yazılmaz.
• belirsiz (sonucu kaydedilememiş) (uncertain): Cloudflare yanıtı alınamamış ya da işlem yarıda kesilmiş kalem.
• bekliyor (kurulumu bitmemiş) (pending): Cloudflare'de kurulumu tamamlanmamış alan adı.
Kayıt tipleri ve diğer terimler:
• MX: e-posta sunucusu kaydı; e-postaların hangi sunucuya gideceğini söyler.
• TXT: serbest metin kaydı; DMARC, SPF ve doğrulama kodları burada durur.
• DMARC: _dmarc TXT kaydı; sahte e-postalara ne yapılacağını söyler (p=none / quarantine / reject). rua= ve ruf= rapor adresleridir.
• SPF: alan adının kendi (@) \"v=spf1 …\" TXT kaydı; hangi sunucuların e-posta gönderebileceğini söyler.
• TTL: kaydın ne kadar süre önbellekte tutulacağı (saniye). 1 = otomatik.
• {zone}: değişiklik değerinde yazılırsa her alan adının kendi adıyla değişir.
• glob (* deseni): alan adı seçmek için desen. * = hepsi, *.com.tr = .com.tr ile bitenler.
• regex (düzenli ifade): ileri düzey metin deseni. Bilmiyorsanız \"… içerir\" kullanın.
Kural düzenleyici:
• kural (rule): EĞER (kapsam, koşullar) İSE (eylemler) cümlesi. İş sıralı kurallardan oluşur.
• koşul (K1, K2 …) (condition): kuralın sağlanması için gereken şart; VE/VEYA (match all/any) ile birleşir.
• eylem (E1, E2 …) (action): koşul sağlanınca yapılacak değişiklik.
• AYARLA / DEĞİŞTİR / SİL (upsert / replace / delete): eylem türleri.
• parça (chip): kural cümlesindeki değiştirilebilir öğe, [ ] içinde.
• kapsam (zones): kuralın baktığı alan adları; boşsa işin kapsamı.
• desen (name pattern): kayıt adı; @, *, www, *.mail, srv-*, ad.com., [*].
• her eşleşen kayıt için (for_each): eylemin, koşulun bulduğu her kayıt için ayrı çalışması.
• yer tutucu (placeholder): {zone}, {old}, {1}…{9}, {match.name}, {match.sub}, {match.content}, {match.type}.
• başlangıç noktası (şablon): yalnızca bir kural ekler; hiçbir şeyi kilitlemez.
• yalnızca rapor (eylemsiz kural): koşulu sağlayanları listeler, değiştirmez.
• canlı deneme (yerel dry-run): okunmuş kayıtlarla yerelde deneme; kesin sonuç önizlemededir.
• taslakta geri / ileri (Ctrl+Z / Ctrl+Y): düzenleyicide yapılanı geri alır. \"Geri al\" sözcüğü yalnızca DNS geri alma (rollback) içindir.";

const KEYS: &str = "\
Tuşlar her ekranda aynı anlama gelir:
• ↑ ↓ : hareket (liste, seçenek grubu, form alanları)
• ← → : sekme / seçenek / düğme çubuğunda gezinme; yazı alanında imleç
• Enter : odaktakini etkinleştir (düğmeye bas, satırı aç, formda sonraki alan); yoksa ana düğme
• Esc : geri / vazgeç (pencerede güvenli seçenek). Uygulama sürerken çalışmaz. Aramada önce aramayı temizler.
• Tab / Shift+Tab : sonraki / önceki alan ya da düğme
• Space : işaretle (onay kutusu, tek seçim, liste satırı)
• PgUp/PgDn, Home/End : sayfa / baş / son
• / : arama alanına git (aramalı ekranlarda)
• F1, ? : yardım (? yazı alanı dışında)
• Ctrl+C : çıkış (onaylı); uygulama sürerken ikinci Ctrl+C zorla çıkar
• Ctrl+S : kaydet (Kaydet düğmesi olan ekranlarda)
• Ctrl+U : yazı alanını temizle
• Harf / Alt+harf : düğmede parantez içinde yazan kısayol, örn. [ Önizle (P) ] için P. Yazı alanındayken Alt+harf.
• 1-6, Q : yalnız ana menüde (Q karşılama ekranında da)
İş düzenleyicide:
• ← → : parçalar arasında; ↑ ↓ : üst / alt satır; PgUp/PgDn : önceki / sonraki kural
• Alt+↑ / Alt+↓ : kuralı ya da koşulu/eylemi taşı (görünür karşılığı: [↑][↓] kenar düğmeleri)
• Ctrl+Z / Ctrl+Y : taslakta geri / ileri (silinen kural da geri gelir)
• F5 : Cümle ⇄ Canlı sekmesi
• { : metin alanında yer tutucu listesini açar
• F2 : değer/\"hangisi\" penceresinde '*' uyarısı çıkınca önerilen seçime çevirir (görünür karşılığı: [ F2: … ] düğmesi)
Gizli kısayol yoktur: her eylem ekranda bir düğme olarak görünür. Silme gibi yıkıcı düğmelerin kısayolu yoktur.
Fare:
• Düğmeye tıklayın: basıp AYNI yerde bırakınca çalışır (başka yerde bırakırsanız iptal).
• Liste satırına tık seçer; seçili satıra ikinci tık açar. Onay kutusuna tık işaretler. Sekmeye tık geçer.
• Tekerlek, imlecin altındaki listeyi ya da metni 3 satır kaydırır.
• Pencere açıkken pencere dışına tık yok sayılır.
• Değiştiren eylemler fareyle yalnızca onay penceresini açar; onay yine 'evet' yazmayı gerektirir.
Metin kopyalamak için Shift tuşuna basılı tutarak fareyle seçin.
Fareyi kapatmak için: cfdns tui --no-mouse ya da CFDNS_NO_MOUSE=1 (terminalin kendi metin seçimi çalışır).
Simgeler görünmüyorsa: CFDNS_ASCII=1 (✓ yerine OK, ⚠ yerine ! …).";

const SAFETY: &str = "\
Ne zaman bir şey değişir?
• YALNIZCA onay penceresinde 'evet' yazıp [ Uygula ]'ya bastığınızda (Adım 3/4). O ekranlarda üstte ters renkli \"DEĞİŞİKLİK MODU\" yazar.
• Önizleme, Alan adlarım, DNS kaydı ara, Geçmiş yalnızca okur. Her ekranın ikinci satırı \"hiçbir şey değişmez\" ya da \"DEĞİŞTİRİR\" diye söyler.
• İşi kaydetmek yalnızca iş dosyasını yazar; hesap eklemek yalnızca ayar dosyasını yazar.
'evet' onayı:
• Tam olarak evet yazılmalıdır (büyük/küçük harf fark etmez). Varsayılan seçenek her zaman Vazgeç'tir.
Güvenli durdurma:
• Uygulama sürerken [ Güvenli durdur ]: yeni istek başlatılmaz, süren istek bitirilip kaydedilir. Yapılmış olanlar yerinde kalır ve geri alınabilir.
Geri alma:
• Geçmiş ve geri alma › işlem › [ Geri al… ]. Önce ÖNİZLEME gösterilir; geri alma da yeni bir işlem olarak kaydedilir.
• Eklenenler silinir, silinenler geri eklenir, güncellenenler eski değerine döner.
Belirsiz kalemler:
• Program kesilmiş ya da Cloudflare yanıt vermemişse bazı kalemlerin sonucu bilinmez (\"? belirsiz\"). Geri almada bunlar şu anki duruma göre hesaplanır ve varsayılan olarak SEÇİLİ GELMEZ.
Sonradan değişmiş kayıtlar (drift):
• Önizlemeden ya da işlemden sonra elle değiştirilmiş kayda dokunulmaz; çakışma olarak gösterilir, elle bakılmalı.
Token gizliliği:
• Token ekranda (yalnız 8 yıldız), günlükte ve hata mesajlarında gösterilmez. Hata ayrıntısındaki uzun anahtarlar *** ile gizlenir.
TEST SUNUCUSU uyarısı:
• CFDNS_API_BASE ayarlıysa istekler gerçek Cloudflare yerine o adrese gider; her ekranda üstte uyarı şeridi çıkar.";

const FAQ: &str = "\
Hiçbir alan adı eşleşmedi, ne yapayım?
• Koşuldaki değeri kontrol edin: Türkçe karakter (ı/i), sondaki nokta, yazım hatası. Önizleme \"En yakın gerçek MX\" önerir.
• Alan adları \"bekleyen\" olabilir; yalnız etkinler taranıyorsa onlar atlanır.
• Doğru Cloudflare hesabında olduğunuzu üst çubuktan kontrol edin.
Çakışma ne demek?
• Program hangi kaydı değiştireceğine karar veremedi (örn. 2 ayrı DMARC kaydı). O alan adına DOKUNMAZ; Cloudflare panelinden fazlalığı silip önizlemeyi yenileyin ya da değişiklikte \"Birden fazlaysa\" seçeneğini \"ilkini güncelle, diğerlerini SİL\" (teke indir) yapın.
• \"adda zaten v=DMARC1 var\": bu adda bir DMARC kaydı var ama \"hangisi\" seçiminize uymadı; ikinci DMARC eklenmez. _dmarc'ta \"hangisi\"ni \"fark etmez\" yapın (ne olursa olsun güncellenir; ya da \"v=DMARC1\" ile başlayan), mevcut kayıt güncellenir.
Yanlış uyguladım, ne yapayım?
• Ana menü › 5 Geçmiş ve geri alma › işlemi seçin › [ Geri al… ]. Önce önizleme gelir; 'evet' ile onaylayınca eski hâline döner.
Token etkin değil diyor.
• Cloudflare panelinde (My Profile › API Tokens) token'ın etkin ve süresinin dolmamış olduğunu kontrol edin; sonra Cloudflare hesapları › [ Test et ].
Bekleyen alan adı nedir?
• Cloudflare'e eklenmiş ama ad sunucuları henüz Cloudflare'e çevrilmemiş alan adıdır. İşler varsayılan olarak bunlara dokunmaz.
\"rua= kayboluyor\" uyarısı ne?
• Yeni DMARC değerinde eski kayıttaki rua=/ruf= rapor adresleri yok demektir; DMARC raporları artık o adrese gitmez. İstemiyorsanız yeni değere rua=mailto:… ekleyin. Uyarı uygulamayı engellemez.
Komut satırı (CLI) karşılıkları:
• Ana menü: cfdns (ya da cfdns tui [--job DOSYA] [--profile HESAP] [--no-mouse])
• Cloudflare hesapları: cfdns profiles list · profiles add AD --token-env DEĞİŞKEN (ya da --token-stdin) [--account-id] [--description] [--force] · profiles verify AD
• Erişilen hesaplar: cfdns accounts -p HESAP
• Alan adlarım: cfdns zones -p HESAP [--mx] [--account-id ID]
• DNS kaydı ara: cfdns records -p HESAP -t TİP [--name AD] [--zones DESEN] [--content-contains METİN] [--account-id ID] [--json]
• Kayıtlı işlerim / örnek dosya: cfdns job new --out DOSYA [--force]
• Önizleme: cfdns plan --job DOSYA [-p HESAP] [--all] [--json] [--out DOSYA]
• Uygula: cfdns apply --job DOSYA [-p HESAP] [--only ALAN,…] (TUI her zaman 'evet' ister; --yes yalnız CLI'dadır)
• Geçmiş: cfdns runs · Tüm değişiklik günlüğü: cfdns log [-n N] · İşlem ayrıntısı: cfdns log --run İŞLEM_NO
• Geri alma: cfdns rollback İŞLEM_NO [-p HESAP]
• Ayar dosyası: --config YOL ya da CFDNS_CONFIG.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_screen_has_help() {
        for id in ScreenId::ALL {
            let p = page(id);
            assert!(!p.title.is_empty() && !p.body.is_empty(), "{id:?}");
            // Her sayfa düğmeleri ya da ne yapılacağını anlatır.
            assert!(
                p.body.contains('[') || p.body.contains("•"),
                "{id:?} sayfasında düğme/madde yok"
            );
        }
        for t in [
            HelpTab::Glossary,
            HelpTab::Keys,
            HelpTab::Safety,
            HelpTab::Faq,
        ] {
            assert!(!tab(t).is_empty());
        }
        assert_eq!(tab(HelpTab::Settings), "");
    }

    /// Sözlük §5.6 ile tutarlı: her satırın "ekranda" karşılığı ve teknik terimi metinde geçer.
    #[test]
    fn glossary_matches_spec() {
        const SPEC: [(&str, &str); 25] = [
            ("profile", "Cloudflare hesabı / hesap"),
            ("account_id", "Account ID"),
            ("token", "API anahtarı (token)"),
            ("token_env", "ortam değişkeni"),
            ("zone", "alan adı (domain)"),
            ("record", "DNS kaydı"),
            ("@", "alan adının kendisi"),
            ("job", "iş tanımı / iş"),
            ("condition", "koşul"),
            ("quantifier any/all/none", "en az biri / hepsi / hiçbiri"),
            (
                "match any/exact/prefix/contains/regex",
                "fark etmez / tam olarak / … ile başlar / … içerir / düzenli ifade (regex)",
            ),
            (
                "upsert / replace / delete",
                "kaydı bu değere getir (yoksa ekle) / değeri değiştir / kayıtları sil",
            ),
            ("select", "hangi mevcut kayıtlar?"),
            ("on_missing create/skip", "kayıt yoksa: ekle / dokunma (atla)"),
            (
                "on_duplicates conflict/collapse/update_all",
                "birden fazlaysa: çakışma say, dokunma / ilkini güncelle, diğerlerini SİL / hepsini güncelle",
            ),
            ("proxied", "Proxy (turuncu bulut): değiştirme / açık / kapalı"),
            ("plan / dry-run", "önizleme (hiçbir şey değişmez)"),
            ("apply", "uygula"),
            (
                "Create/Update/Delete/NoChange/Skip/Conflict/Error",
                "eklenecek / güncellenecek / SİLİNECEK / zaten doğru / atlandı / çakışma — elle bakılmalı / hata",
            ),
            ("run, run_id", "işlem, işlem no (run ID)"),
            (
                "journal, intent/done/failed",
                "günlük; başlatıldı / tamamlandı / başarısız",
            ),
            ("rollback", "geri al"),
            ("drift", "önizlemeden/işlemden sonra elle değiştirilmiş (çakışma)"),
            ("uncertain", "belirsiz (sonucu kaydedilememiş)"),
            ("pending", "bekliyor (kurulumu bitmemiş)"),
        ];
        for (tech, screen) in SPEC {
            assert!(GLOSSARY.contains(screen), "sözlükte yok: {screen}");
            assert!(GLOSSARY.contains(tech), "sözlükte teknik terim yok: {tech}");
        }
        for extra in [
            "MX",
            "TXT",
            "DMARC",
            "SPF",
            "TTL",
            "Proxy (turuncu bulut)",
            "@",
            "{zone}",
            "glob (* deseni)",
            "regex",
        ] {
            assert!(GLOSSARY.contains(extra), "sözlükte yok: {extra}");
        }
    }

    #[test]
    fn keys_safety_faq_cover_spec_topics() {
        assert!(KEYS.contains("Metin kopyalamak için Shift tuşuna basılı tutarak fareyle seçin."));
        assert!(KEYS.contains("--no-mouse") && KEYS.contains("CFDNS_NO_MOUSE=1"));
        for t in [
            "Ne zaman bir şey değişir?",
            "'evet'",
            "Güvenli durdurma",
            "Geri alma",
            "Belirsiz",
            "drift",
            "Token gizliliği",
            "TEST SUNUCUSU",
        ] {
            assert!(SAFETY.contains(t), "Güvenlik: {t}");
        }
        for t in [
            "Hiçbir alan adı eşleşmedi",
            "Çakışma ne demek?",
            "Yanlış uyguladım",
            "Token etkin değil",
            "Bekleyen alan adı nedir?",
            "rua= kayboluyor",
            "Komut satırı (CLI) karşılıkları",
            "cfdns rollback",
            "cfdns log --run",
        ] {
            assert!(FAQ.contains(t), "SSS: {t}");
        }
    }

    #[test]
    fn help_texts_are_proper_turkish_utf8() {
        // ASCII Türkçe (ornek: "degisir", "islem") kalmasın.
        let all: String = ScreenId::ALL
            .iter()
            .map(|id| page(*id).body)
            .chain([GLOSSARY, KEYS, SAFETY, FAQ].iter().map(|s| s.to_string()))
            .collect();
        for bad in [" degis", " islem", " hicbir", " sec", " guvenli", " cikis"] {
            assert!(!all.to_lowercase().contains(bad), "ASCII Türkçe: '{bad}'");
        }
    }

    /// v2 konuları ve iş düzenleyici sayfası: kural, parça, desen, yer tutucu kavramları;
    /// sözlükte kural terimleri ve "her eşleşen kayıt için"; tuşlarda Alt+↑↓, Ctrl+Z/Y, F5, `{`.
    #[test]
    fn v2_topics_cover_rule_concepts() {
        for t in [
            HelpTab::Rules,
            HelpTab::Pieces,
            HelpTab::Patterns,
            HelpTab::Placeholders,
        ] {
            assert!(!tab(t).is_empty(), "{t:?}");
        }
        assert!(RULES.contains("İLK haline"), "değerlendirme sırası");
        assert!(RULES.contains("çakışma"));
        assert!(RULES.contains("çapraz kural"));
        assert!(PIECES.contains("her eşleşen kayıt için"));
        assert!(PIECES.contains("hiçbiri"));
        // "hangisi": _dmarc gibi tek amaçlı adlarda "fark etmez" + "teke indir" önerilen yol;
        // @'da TXT "fark etmez" uyarı, "teke indir" ile birlikte hata.
        assert!(PIECES.contains(
            "orada \"fark etmez\" + \"ilkini güncelle, diğerlerini SİL\" (teke indir) önerilen yoldur"
        ));
        assert!(PIECES.contains("TXT'de \"hangisi\" seçilmeden kalırsa"));
        assert!(PIECES.contains(
            "\"fark etmez\" bilerek seçilirse parça [⚠ değeri ne olursa] olur ve ⚠ uyarı verir"
        ));
        assert!(!PIECES.contains("TXT'de zorunludur"));
        assert!(FAQ.contains("_dmarc'ta \"hangisi\"ni \"fark etmez\" yapın"));
        for p in ["@", "*.mail", "srv-*", "ad.com.", "[*]"] {
            assert!(PATTERNS.contains(p), "Desenler: {p}");
        }
        for p in [
            "{zone}",
            "{old}",
            "{1} … {9}",
            "{match.name}",
            "{match.sub}",
            "{match.content}",
            "{match.type}",
        ] {
            assert!(PLACEHOLDERS.contains(p), "Yer tutucular: {p}");
        }
        for (screen, tech) in [
            ("kural", "rule"),
            ("koşul (K1, K2 …)", "condition"),
            ("eylem (E1, E2 …)", "action"),
            ("AYARLA / DEĞİŞTİR / SİL", "upsert / replace / delete"),
            ("parça", "chip"),
            ("desen", "name pattern"),
            ("her eşleşen kayıt için", "for_each"),
            ("başlangıç noktası", "şablon"),
            ("yalnızca rapor", "eylemsiz kural"),
        ] {
            assert!(GLOSSARY.contains(screen), "sözlükte yok: {screen}");
            assert!(GLOSSARY.contains(tech), "sözlükte teknik terim yok: {tech}");
        }
        for k in ["Alt+↑ / Alt+↓", "Ctrl+Z / Ctrl+Y", "F5", "{ :"] {
            assert!(KEYS.contains(k), "Tuşlar: {k}");
        }
        let e = editor_page();
        assert_eq!(e.title, "İş düzenleyici");
        assert!(e.body.contains("EĞER [kapsam]") && e.body.contains('['));
        assert_eq!(page(ScreenId::Editor).title, "İş düzenleyici");
        // Hiçbir sayfada eski (sihirbaz) dili kalmadı
        for id in ScreenId::ALL {
            let b = page(id).body.to_lowercase();
            assert!(!b.contains("sihirbaz"), "{id:?}");
            assert!(!b.contains("toplu değişiklik hazırla"), "{id:?}");
        }
        assert!(page(ScreenId::Menu).body.contains("Yeni iş: kural yaz"));
        assert!(page(ScreenId::Records)
            .body
            .contains("[Bundan kural yap (K)]"));
        assert!(page(ScreenId::RunDetail)
            .body
            .contains("kurala göre gruplanır"));
    }
}
