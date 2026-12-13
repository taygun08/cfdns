# Kurulum

[README'ye dön](../README.md)

Hazır derlenmiş sürümler [Releases sayfasındadır](https://github.com/taygun08/cfdns/releases/latest).
Kurulum programı yoktur: arşivi açın, içindeki `cfdns` (Windows'ta `cfdns.exe`) programını
çalıştırın. Rust, OpenSSL ya da Visual C++ paketi kurmanız gerekmez.

- [Hangi dosyayı indirmeliyim?](#hangi-dosyayı-indirmeliyim)
- [Windows](#windows)
- [macOS](#macos)
- [Linux](#linux)
- [SHA256 doğrulama](#sha256-doğrulama)
- [Sonraki adım](#sonraki-adım)
- [Kaynaktan derleme](#kaynaktan-derleme)

## Hangi dosyayı indirmeliyim?

| Sisteminiz | İndirilecek dosya |
|------------|-------------------|
| Windows 10/11 (çoğu bilgisayar) | `cfdns-<sürüm>-x86_64-pc-windows-msvc.zip` |
| Windows on ARM (ör. Snapdragon dizüstüler) | `cfdns-<sürüm>-aarch64-pc-windows-msvc.zip` |
| macOS, Apple Silicon (M1, M2, M3, M4…) | `cfdns-<sürüm>-aarch64-apple-darwin.tar.gz` |
| macOS, Intel işlemcili Mac | `cfdns-<sürüm>-x86_64-apple-darwin.tar.gz` |
| Linux, 64 bit PC/sunucu (x86_64 / amd64) | `cfdns-<sürüm>-x86_64-unknown-linux-musl.tar.gz` |
| Linux, ARM 64 bit (aarch64 / arm64; ör. Raspberry Pi 4/5 64 bit, ARM sunucular) | `cfdns-<sürüm>-aarch64-unknown-linux-musl.tar.gz` |

**İşlemcinizi bilmiyorsanız:**

| Sistem | Nereye bakılır | Ne yazar |
|--------|----------------|----------|
| macOS | Sol üstte Apple menüsü › **Bu Mac Hakkında** | "Yonga: Apple M…" ise Apple Silicon, "İşlemci: Intel…" ise Intel |
| Linux | Terminalde `uname -m` | `x86_64` ya da `aarch64` |
| Windows | **Ayarlar › Sistem › Hakkında › Sistem türü** | "x64 tabanlı işlemci" ya da "ARM tabanlı işlemci" |

Linux sürümleri statik derlenmiştir. Her dağıtımda (Ubuntu, Debian, Fedora, Alpine, Arch…) çalışır.

**Her arşivde şunlar var:** program, `README.md`, `LICENSE`, `config.example.toml` (örnek ayar
dosyası) ve `jobs/` (örnek iş dosyaları). v0.1.0'dan sonraki sürümlerde `docs/` (bu belgeler) da
pakete girer; o zamana kadar belgelerin güncel hali GitHub'daki `docs/` klasöründedir.

## Windows

1. `…-x86_64-pc-windows-msvc.zip` dosyasını indirin. Sağ tık › **Tümünü ayıkla** › **Ayıkla**.
2. Açılan klasörün içinde aynı adlı ikinci bir klasör (`cfdns-<sürüm>-…`) vardır. Ona da girin:
   `cfdns.exe`'yi gördüğünüz klasör doğru klasördür.
3. O klasörde boş bir yere sağ tık:
   - Windows 11: **Terminalde aç**
   - Windows 10: **Shift** basılıyken sağ tık › **PowerShell penceresini burada aç**

   (Ya da bir terminal açıp `cd` ile o klasöre gidin.)
4. Şunu yazıp Enter'a basın:

```powershell
.\cfdns.exe tui
```

Komut satırı kullanımı için: `.\cfdns.exe --help`.

**Sık karşılaşılanlar:**

- **SmartScreen** "Windows bilgisayarınızı korudu" diyebilir. Program imzasız olduğu için çıkar.
  **Ek bilgi › Yine de çalıştır** deyin. Emin olmak için [SHA256 doğrulamasını](#sha256-doğrulama) yapın.
- En iyi görünüm **Windows Terminal**'dedir (Windows 11'de varsayılan). Eski konsolda simgeler
  bozuk görünürse ASCII kipine geçin:

  ```powershell
  $env:CFDNS_ASCII='1'
  ```

- Her yerden `cfdns` yazarak çalıştırmak için `cfdns.exe`'yi bir klasöre koyun (ör.
  `%LOCALAPPDATA%\Programs\cfdns`) ve o klasörü **Ortam Değişkenleri › Path**'e ekleyin.

## macOS

```bash
cd ~/Downloads
# Intel Mac'te aarch64 yerine x86_64 yazın
tar -xzf cfdns-*-aarch64-apple-darwin.tar.gz
cd cfdns-*-aarch64-apple-darwin
xattr -d com.apple.quarantine cfdns     # Gatekeeper engelini kaldırır
./cfdns tui
```

- Program imzasızdır. `xattr` satırı olmadan macOS "geliştirici doğrulanamadı" diyebilir.
  `xattr` "No such xattr" derse sorun yoktur.
- `xattr` yerine şunlar da olur: Finder'da `cfdns`'e sağ tık › **Aç** › **Aç**; ya da
  **Sistem Ayarları › Gizlilik ve Güvenlik › Yine de Aç**.
- `chmod` gerekmez; çalıştırma izni arşivle gelir.
- Her yerden `cfdns` yazmak için: `sudo mv cfdns /usr/local/bin/` (ya da `~/.local/bin` gibi
  PATH'teki bir klasöre taşıyın).

## Linux

```bash
cd ~/Downloads                  # dosyayı indirdiğiniz klasör
# ARM'de x86_64 yerine aarch64 yazın
tar -xzf cfdns-*-x86_64-unknown-linux-musl.tar.gz
cd cfdns-*-x86_64-unknown-linux-musl
./cfdns tui
```

- `chmod` gerekmez.
- Her yerden çalıştırmak için iki yol:

  ```bash
  install -Dm755 cfdns ~/.local/bin/cfdns     # ~/.local/bin PATH'te olmalı
  sudo install -m755 cfdns /usr/local/bin/    # tüm kullanıcılar için
  ```

## SHA256 doğrulama

Releases sayfasındaki `SHA256SUMS.txt` her arşivin özetini içerir. Onu arşivle aynı klasöre
indirin ve çalıştırın:

```bash
sha256sum -c --ignore-missing SHA256SUMS.txt          # Linux
shasum -a 256 -c --ignore-missing SHA256SUMS.txt      # macOS
```

Windows'ta çıkan değeri `SHA256SUMS.txt`'deki satırla karşılaştırın:

```powershell
Get-FileHash .\cfdns-*-x86_64-pc-windows-msvc.zip -Algorithm SHA256
```

## Sonraki adım

- `cfdns tui` (ya da yalnızca `cfdns`) arayüzü açar. Hesap yoksa 3 adımlık kurulum sizi Cloudflare
  token'ı oluşturmaya ve hesabınızı tanıtmaya yönlendirir. Ayrıntı:
  [KULLANIM.md › Hiç terminal kullanmadıysanız](KULLANIM.md#hiç-terminal-kullanmadıysanız).
- `cfdns --version` sürümü, `cfdns --help` tüm komutları gösterir.

## Kaynaktan derleme

Rust 1.88 ya da daha yenisi gerekir ([rustup.rs](https://rustup.rs)).

```bash
git clone https://github.com/taygun08/cfdns.git
cd cfdns
cargo install --locked --path .
cfdns --help
```

Program `~/.cargo/bin/cfdns` olarak kurulur (Windows'ta `%USERPROFILE%\.cargo\bin\cfdns.exe`).
OpenSSL gerekmez; TLS için rustls kullanılır.
