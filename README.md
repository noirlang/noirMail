<p align="center">
  <img src="packaging/icons/noirmail-256.png" width="112" alt="noirMail simgesi">
</p>

<h1 align="center">noirMail</h1>

<p align="center">
  Rust ve GPUI ile yazılmış, Türkçe arayüzlü, OpenPGP destekli yerel e-posta istemcisi.
</p>

<p align="center">
  <a href="https://github.com/noirlang/noirMail/releases/latest"><img src="https://img.shields.io/github/v/release/noirlang/noirMail?label=s%C3%BCr%C3%BCm" alt="Son sürüm"></a>
  <a href="https://github.com/noirlang/noirMail/actions/workflows/release.yml"><img src="https://github.com/noirlang/noirMail/actions/workflows/release.yml/badge.svg" alt="Sürüm derlemesi"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/lisans-MIT-blue" alt="MIT lisansı"></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows-555" alt="Linux ve Windows">
</p>

<p align="center">
  <a href="https://github.com/noirlang/noirMail/releases/latest"><b>İndir</b></a> ·
  <a href="#özellikler">Özellikler</a> ·
  <a href="#ekran-görüntüleri">Ekran görüntüleri</a> ·
  <a href="#kurulum">Kurulum</a> ·
  <a href="#derleme">Derleme</a>
</p>

![noirMail ana penceresi, koyu tema](docs/screenshots/main-dark.png)

noirMail, macOS'un Mail uygulamasından esinlenen sade bir arayüzle birden çok hesabı tek pencerede
toplar. İletiler önce diskteki önbellekten açılır, HTML güvenli biçimde çizilir, uzak içerik siz izin
verene kadar engellenir; şifreli postayı GnuPG ile gönderip okuyabilirsiniz.

## Özellikler

- **Birden çok hesap:** Gmail, iCloud, Outlook, Yahoo!, Aol., Fastmail, Yandex, Zoho, GMX,
  Proton (Bridge) ve elle girilen her IMAP/SMTP sunucusu. Tüm Gelen Kutuları gibi ortak görünümler.
- **Önce önbellek:** Liste ve iletiler diskteki önbellekten anında açılır, sunucudan gelen yenisiyle
  güncellenir.
- **Doğru HTML:** İletiler Rust tarafında temizlenip (`core/src/message/html`) bir ağaç olarak çizilir;
  betik, form ve dış istek hiçbir zaman çalışmaz. Orijinal, Okuyucu ve Düz Metin görünümleri.
- **Uzak içerik izni:** Uzak resimler engellidir; "Uzak İçeriği Yükle" ile yalnızca o ileti için,
  herkese açık adreslerden, noirMail'in kendi isteğiyle getirilir.
- **OpenPGP (GnuPG):**
  - Yazarken alıcıların anahtarları sistem anahtarlığında aranır; hepsi bulunursa ileti PGP/MIME
    olarak şifrelenir. Bcc alıcıları iletide adı geçmeyen (anonim) alıcı olarak eklenir.
  - Gelen şifreli iletiler (PGP/MIME ve satır içi) yalnızca "Şifreyi Çöz" ile çözülür. Parolayı
    GnuPG'nin kendi pinentry penceresi sorar; çözülen metin diske yazılmaz. Bütünlük koruması
    olmayan ve EFAIL biçimindeki iletiler reddedilir. İmza durumu gösterilir.
- **Gönderimi geri al:** Gönderilen ileti giden kutusunda birkaç saniye bekler; ana pencerede geri
  sayım ve **Geri Al** (Ctrl+Z) görünür, ardından sonuç bildirilir.
- **Ayrı pencereler:** Yeni ileti, ileti görüntüleme ve Ayarlar kendi pencerelerinde açılır.
- **Yerel kişi fotoğrafları:** Gönderenin avatarına tıklayıp fotoğraf ekleyebilirsiniz; yalnızca bu
  bilgisayarda, sahibine özel izinlerle saklanır.
- **Klavye:** Apple Mail kısayolları (Linux ve Windows'ta ⌘ yerine Ctrl). Tam liste Ayarlar →
  Kısayollar'da.

## Ekran görüntüleri

| Açık tema | Uzak içerik engeli |
| --- | --- |
| ![Açık temada ana pencere ve ekli dosyalar](docs/screenshots/main-light.png) | ![Bir bültende engellenen uzak içerik ve Uzak İçeriği Yükle düğmesi](docs/screenshots/remote-dark.png) |

| Yanıt yazma | Ayarlar |
| --- | --- |
| ![Alıntılı yanıt penceresi; Kime, Cc, Bcc ve Konu alanları](docs/screenshots/compose-dark.png) | ![Ayarlar penceresinin Genel sekmesi](docs/screenshots/settings-dark.png) |

Görüntülerdeki hesap, kişiler ve iletiler uydurmadır.

## Kurulum

Hazır paketler [Sürümler](https://github.com/noirlang/noirMail/releases) sayfasındadır:

| Sistem | Paket | Kurulum |
| --- | --- | --- |
| Windows 10/11 (x86_64) | `noirmail-<sürüm>-x86_64-setup.exe` | Çalıştırıp yönergeleri izleyin |
| Debian / Ubuntu 22.04+ | `noirmail_<sürüm>-1_amd64.deb` | `sudo apt install ./noirmail_<sürüm>-1_amd64.deb` |
| Fedora / openSUSE | `noirmail-<sürüm>-1.x86_64.rpm` | `sudo dnf install ./noirmail-<sürüm>-1.x86_64.rpm` |
| Arch Linux | `noirmail-<sürüm>-1-x86_64.pkg.tar.zst` | `sudo pacman -U noirmail-<sürüm>-1-x86_64.pkg.tar.zst` |
| Diğer Linux dağıtımları | `noirmail-<sürüm>-x86_64.AppImage` | `chmod +x` ile çalıştırılabilir yapıp açın |

PGP için GnuPG gerekir (Windows'ta [Gpg4win](https://gpg4win.org)).

### Sürüm yayınlama

`app/Cargo.toml` içindeki sürümü güncelleyip aynı sürümle bir etiket gönderin:

```bash
git tag v0.0.1 && git push origin v0.0.1
```

`.github/workflows/release.yml` Windows kurucusunu ve Linux paketlerini derler, ardından
sürümü bu dosyalarla yayınlar. Etiket, `app/Cargo.toml` sürümüyle aynı olmalıdır. Workflow'u
elle çalıştırmak paketleri yalnızca artifact olarak üretir. Paket tanımları `packaging/` içindedir.

## Derleme

Rust 1.88 veya daha yenisi gerekir.

```bash
cargo run --release
```

Linux'ta GPUI için Wayland/X11 geliştirme paketleri gerekir (Arch: `wayland libxkbcommon vulkan-icd-loader
fontconfig`; Debian/Ubuntu: `libwayland-dev libxkbcommon-dev libvulkan-dev libfontconfig-dev`).
PGP için sistemde `gpg` (GnuPG 2.2+) kurulu olmalıdır.

Testler:

```bash
cargo test --workspace
```

## Depo düzeni

| Klasör | İçerik |
| --- | --- |
| `app/` | noirMail uygulaması (`noirmail`): pencereler, arayüz, Türkçe metinler |
| `noir-ui/` | Yeniden kullanılabilir GPUI denetimleri ve tasarım belirteçleri (`noir-ui`) |
| `core/` | Posta motoru (`noirmail-core`): hesaplar, sağlayıcılar, önbellek, giden kutusu, HTML temizleyici, OpenPGP |
| `packaging/` | Paket tanımları: masaüstü girdisi, ikonlar, nfpm (deb/rpm/Arch) ve Windows kurucusu (Inno Setup) |
| `.github/workflows/` | Paketleri derleyip sürüm yayınlayan GitHub Actions |

Ayrıntılar için [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) ve [docs/SECURITY.md](docs/SECURITY.md).

## Veriler nerede

noirMail kendi klasörlerini kullanır (`~/.config/noirmail`, `~/.cache/noirmail`,
`~/.local/state/noirmail`), hepsi yalnızca sahibince okunabilir. Parolalar sistem anahtarlığında
(Secret Service / Keychain) `tr.noirlang.noirmail.credentials.v1` hizmet adıyla tutulur.

## Lisans

MIT. Posta motoru, Jason Lee'nin [omamail](https://github.com/huacnlee/omamail) projesinden gelir; telif
bildirimleri [LICENSE](LICENSE) dosyasındadır. Simgeler Lucide (ISC) kaynaklıdır; Apple yazı tipleri ve
SF Symbols dağıtılmaz.
