cfdns {{VERSION}} — Cloudflare hesaplarında toplu DNS kaydı denetleme/değiştirme aracı (TUI + CLI).

Kurulum programı yoktur: arşivi açın, içindeki `cfdns` (Windows'ta `cfdns.exe`) programını çalıştırın. Rust, OpenSSL ya da Visual C++ paketi gerekmez.

## Hangi dosya hangi sistem için?

| Sisteminiz | Dosya |
|------------|-------|
| Windows 10/11 (çoğu bilgisayar, x64) | `cfdns-{{VERSION}}-x86_64-pc-windows-msvc.zip` |
| Windows on ARM (ARM64) | `cfdns-{{VERSION}}-aarch64-pc-windows-msvc.zip` |
| macOS — Apple Silicon (M1/M2/M3/M4…) | `cfdns-{{VERSION}}-aarch64-apple-darwin.tar.gz` |
| macOS — Intel | `cfdns-{{VERSION}}-x86_64-apple-darwin.tar.gz` |
| Linux — x86_64 / amd64 (her dağıtım, statik) | `cfdns-{{VERSION}}-x86_64-unknown-linux-musl.tar.gz` |
| Linux — aarch64 / arm64 (her dağıtım, statik) | `cfdns-{{VERSION}}-aarch64-unknown-linux-musl.tar.gz` |
| Doğrulama | `SHA256SUMS.txt` |

Her arşivde: program, `README.md`, `LICENSE`, `config.example.toml` (örnek ayar), `jobs/` (örnek iş dosyaları) ve `docs/` (ayrıntılı belgeler).

## Kurulum

### Linux

```bash
tar -xzf cfdns-{{VERSION}}-x86_64-unknown-linux-musl.tar.gz     # ARM: aarch64-unknown-linux-musl
cd cfdns-{{VERSION}}-x86_64-unknown-linux-musl
./cfdns tui
```

`chmod` gerekmez. Her yerden `cfdns` yazmak için PATH'teki bir klasöre koyun:
`install -Dm755 cfdns ~/.local/bin/cfdns` ya da `sudo install -m755 cfdns /usr/local/bin/`.

### macOS

```bash
cd ~/Downloads
tar -xzf cfdns-{{VERSION}}-aarch64-apple-darwin.tar.gz          # Intel Mac: x86_64-apple-darwin
cd cfdns-{{VERSION}}-aarch64-apple-darwin
xattr -d com.apple.quarantine cfdns                           # Gatekeeper engeli (bir kez)
./cfdns tui
```

Program imzasızdır; `xattr` satırı olmadan macOS "geliştirici doğrulanamadı" diyebilir ("No such xattr" çıktısı sorun değildir). Alternatif: Finder'da sağ tık › **Aç**. `chmod` gerekmez. PATH için: `sudo mv cfdns /usr/local/bin/`.

### Windows

1. `cfdns-{{VERSION}}-x86_64-pc-windows-msvc.zip` dosyasına sağ tık › **Tümünü ayıkla**.
2. Açılan klasörde Shift + sağ tık › **Terminalde aç** (Windows Terminal önerilir).
3. `.\cfdns.exe tui` yazıp Enter.

**SmartScreen** "Windows bilgisayarınızı korudu" derse (program imzasız): **Ek bilgi › Yine de çalıştır**. Eski konsolda simgeler bozuk görünürse: `$env:CFDNS_ASCII='1'`.

## İlk adımlar

- `cfdns tui` (ya da yalnızca `cfdns`): etkileşimli arayüz. Hesap yoksa 3 adımlık kurulum Cloudflare API token'ı oluşturmayı ve hesabı tanıtmayı adım adım anlatır.
- `cfdns --version`, `cfdns --help`: sürüm ve komutlar.
- Ayar dosyası: Linux `~/.config/cfdns/config.toml`, macOS `~/Library/Application Support/cfdns/config.toml`, Windows `%APPDATA%\cfdns\config.toml` (`CFDNS_CONFIG` ile değiştirilebilir).
- Ayrıntılı kullanım: arşivdeki `README.md` ve `docs/` klasörü ya da https://github.com/taygun08/cfdns#readme

## SHA256 doğrulama

`SHA256SUMS.txt` dosyasını arşivle aynı klasöre indirin:

```bash
sha256sum -c --ignore-missing SHA256SUMS.txt          # Linux
shasum -a 256 -c --ignore-missing SHA256SUMS.txt      # macOS
```

```powershell
Get-FileHash .\cfdns-{{VERSION}}-x86_64-pc-windows-msvc.zip -Algorithm SHA256   # Windows; çıktıyı SHA256SUMS.txt ile karşılaştırın
```
