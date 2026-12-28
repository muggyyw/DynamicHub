<p align="center"><img src="assets/logo.png" width="96" alt=""></p>

# Dynamic Hub

[English](README.md)

Windows ekranının üst kenarında duran, küçük ve uyarlanabilir bir merkez. Bıraktığın sekmeyi
küçük bir kapsülde gösterir, bir şey olunca büyür, tıklayınca tam panele dönüşür.

**[Microsoft Store](https://apps.microsoft.com/detail/9mvfvfsnpvfw)** · **[Kurulum dosyası](../../releases/latest)** · Windows 10 (1809) veya üzeri, 64 bit · ücretsiz ve açık kaynak

<p align="center">
  <img src="docs/images/tr-looks.jpg" width="828" alt="Beş görünüm: klasik, çentik, kapak renkli çentik, baloncuklar, kapak rengi">
  <img src="docs/images/tr-media.jpg" width="410" alt="Kapak renklerinde medya paneli">
  <img src="docs/images/tr-bubbles.jpg" width="410" alt="Zamanlayıcılar, sekmeler baloncuk hâlinde">
  <img src="docs/images/tr-side.jpg" width="410" alt="Sol kenarda dikey duran hub">
  <img src="docs/images/tr-system.jpg" width="410" alt="Sistem paneli">
  <img src="docs/images/tr-notification.jpg" width="410" alt="Bildirim">
  <img src="docs/images/tr-settings.jpg" width="410" alt="Ayarlar: Görünüm">
</p>

Görüntüler Windows'ta çalışan uygulamadan alındı, başlıklar sonradan eklendi. Şarkı hayalîdir.

## Neler yapıyor?

- **Medya**: çalan parça, kapağı, denetimleri ve o uygulamanın sesi
- **Sistem**: işlemci, bellek, ekran kartı, ağ ve disk; istersen kapsülde canlı
- **Bildirimler**: diğer uygulamaların bildirimleri Windows pencereleri yerine hub'da, değiştirilebilen veya kapatılabilen yumuşak seslerle
- **Beş görünüm**: klasik, çentik, albüm kapağının renklerinde çentik, baloncuklar, kapak rengi
- **Oyunda**: tıklamalar hub'ın içinden geçip oyuna gider; gizle, ekranda tut veya yalnızca bildirimler görünsün
- **Her yerde**: kapsülü ekranın istediğin yerine sürükle; sol ve sağ kenarda dikey durur
- **Zamanlayıcı, kronometre, odak süresi, takvim ve hatırlatıcılar**
- **Dosya rafı**: dosyaları bırak, başka yere sürükle, ilerlemesini görerek kopyala veya taşı
- **Pano geçmişi**: şifreli, sen açana kadar kapalı
- **Ses, parlaklık, uygulama başlatıcı**, açık ve koyu tema, Türkçe ve İngilizce

Tek bir yerel program (Rust ve Direct2D). **Hesap, telemetri ve reklam yok.**
[Ölçümler](docs/PERFORMANCE.md) · [Gizlilik](PRIVACY.md) · [Bilinen sınırlamalar](docs/LIMITATIONS.md) (İngilizce)

## Kurulum

**[Microsoft Store'dan indir](https://apps.microsoft.com/detail/9mvfvfsnpvfw)**: Microsoft imzalar, SmartScreen uyarısı çıkmaz, yeni sürümü kendisi haber verir.
Bu sürümde Windows 11'de *Rahatsız etmeyin*'i, Windows 10'da *Odaklanma yardımı → Yalnızca alarmlar*'ı açmadıkça Windows kendi bildirimlerini de gösterir.

Ya da GitHub'daki kurulum dosyasını kullan; o sürüm bildirimleri yalnızca hub'da gösterebilir. İkisini birden kurma.

1. [Releases](../../releases/latest) sayfasından `DynamicHub-<sürüm>-setup.exe` dosyasını indir.
2. Çalıştır. Yönetici izni gerekmez.

GitHub'daki dosya **henüz imzalı değil**, bu yüzden Windows SmartScreen uyarabilir. Güveniyorsan
*Ek bilgi → Yine de çalıştır* seç. Dosyanın özetini release'deki `SHA256SUMS.txt` ile
karşılaştırabilir veya programı kendin derleyebilirsin.

| Kısayol | |
|---|---|
| `Ctrl+Alt+Space` | Hub'ı aç veya kapat |
| `Ctrl+Alt+V` | Pano geçmişi (açıldıysa) |
| `Ctrl+Alt+H` | Gizle veya göster |
| `Ctrl+Tab`, `Tab`, `Esc` | Sekmeler, denetimler, kapat |

## Lisans

[MIT](LICENSE). Başkalarına ait bileşenler: [üçüncü taraf bildirimleri](THIRD-PARTY-NOTICES.md).
