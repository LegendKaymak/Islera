# Islera 2.0

**Masaüstünüz. Yeniden tasarlandı.** Windows 11 ve Windows 10 22H2 için Rust ile yazılmış yerel bir Dynamic Island.
Geliştirici: Legend Kaymak. [English](README.md)

![Açık ada, medya](docs/pictures/open-media.png)

> **[En yeni sürümü indirin](https://github.com/LegendKaymak/Islera/releases/latest)**: `Islera-2.14.0.zip` dosyasını alın, açın ve `islera.exe`yi başlatın. Windows 11 ve 10 ile aynı masaüstüne sahip Windows Server 2025 ve 2022’de denendi. [Test notları](TESTING.md)

Windows 10’da Liquid Glass için Islera’da Bulanıklık açık olsun, Dengeli veya Akıcı profili kullanın; Windows’un saydamlık ayarı fark etmez. Ekran yakalama dışlaması doğrulanamazsa cam opak görünür. Diğer bulanık temalar Windows 10’da doğrudan opak çizilir. Cam etkinken Ada ve Dock ekran paylaşımında görünmeyebilir.

## Neler yapar

- Üç tür: **Dynamic Island**, üst kenardan sarkan **Çentik** ve yalnızca gerektiğinde çıkan **Hyper Island**
- Beş adımlı kurulumda tür, renk, görünüm, hareket ve başlangıç tercihleri seçilir
- Ana ekranın üst ortasındaki sabit adada saati, çalan müziği ve süren sayaçları gösterir
- Üzerine gelince, tıklayınca ya da **Ctrl+Alt+H** ile on üç sekmeye açılır: medya, arama, yapay zekâ, takvim, yapılacaklar, notlar, widget'lar, sistem, zamanlayıcı, pano, raf, duvar kâğıtları, denetimler
- Müzik çalarken süren sayaç ya da dönüştürülen dosya adadan bir damla gibi kopup yanında durur
- İsterseniz şarkı ya da sayaç ilerledikçe adanın çevresinde bir ışık dolaşır
- On dokuz tema, aralarında arkasındaki masaüstünü büken, iOS 27 tarzı **Liquid Glass** ve Material 3 Expressive tarzı **M3 Koyu** ile **M3 Açık** da var (renkler vurgu renginden türer, şekiller değişir, ilerleme çizgileri dalgalanır, kaydırıcılar kalın, anahtarlar onay işaretli); vurgu rengi temadan, Windows'tan, duvar kâğıdından ya da albüm kapağından gelir
- Türkçe ve İngilizce; ayarlar anında uygulanır
- Dört hareket tarzı: sakin, dengeli, esnek, hızlı. Kapak küçük adadan açık adaya uçar, rakamlar döner
- Anlık bildirimler: Caps Lock, klavye dili, ses, mikrofon, kulaklık, parlaklık, pil, USB, internet. Ses, parlaklık ve dil için Windows'un kendi göstergesi bu sırada çıkmaz (kapatılabilir)
- Oyun göstergesi: tam ekran oyun açılınca ada FPS, işlemci, ekran kartı ve belleği gösteren ince bir şerit olur; oyun bitince geri gelir, ne kadar ve kaç FPS ile oynadığınızı söyler. Ctrl+Alt+F açar, kapatır ve tanımadığı bir oyunu öğretir
- Oyun modu adayı kaldırır; Ctrl+Alt+H ya da Dock'un menüsü geri getirir
- Güncellemeler: günde bir kez bu projenin GitHub'daki yayınlarına bakar; yeni sürüm bilgisayar boştayken yerine geçer (isterseniz yalnızca haber verir ya da hiç bakmaz)
- Yapay zekâ kısayolları: Claude, ChatGPT, Gemini, Grok, Perplexity, Kimi ve sizin ekledikleriniz, kendi logolarıyla
- Raf sekmesi: dosyaları adaya bırakın, tekrar dışarı sürükleyin; resimleri (PNG, JPG, PDF, BMP, TIFF), sesleri (MP3, M4A, WAV, FLAC) ve videoları (MP4) Windows'un kendi araçlarıyla çevirin; tüm ekranın ya da bir bölgenin ekran görüntüsü
- Yazdığınız şehir ya da (izin verirseniz) bulunduğunuz yer için hava durumu ve sonraki üç gün (Open-Meteo)
- Medya sekmesinde zamanlı şarkı sözleri, isteğe bağlı (LRCLIB)
- Ctrl+Alt+M ile her uygulamada mikrofonu susturma
- Duvar kâğıtları sekmesi: sakin, doğa, uzay, şehir, sade, anime, Bing'in günün resmi ve fotoğraflar, ekranınıza göre kesilir; kendi duvar kâğıdınız saklanır ve tek tık uzaktadır; isterseniz her gün yenisi
- Hesap yok, telemetri yok. Kendisi yalnızca bu logoları (Google'ın simge servisinden, bir kez, kapatılabilir) ve duvar kâğıtlarını (Wallhaven, Picsum ve Bing'den, yalnızca sekmeyi kullanırken ya da "Her gün" açıkken), hava durumunu (Open-Meteo, yalnızca yazdığınız şehir ya da izin verdiğiniz yaklaşık konum), sözleri (LRCLIB, yalnızca açtığınızda) ve kendi yeni sürümlerini (GitHub, kapatılabilir) indirir; yapay zekâ ve web araması tarayıcınızda açılır

- Alt, sol veya sağ kenarda adanın temasında Dock (isteğe bağlı): Windows'ta sabitlediğiniz ve açık uygulamalarınız, Başlat ve Ara; ucunda hava, hızlı ayarlar (Win+A) ve saat (Win+N); imlecin altında büyüyen, sürükleyip yerini değiştirebildiğiniz simgeler; büyütülen pencerelerin üstünde durur, son düğmesiyle aşağı iner; sizi çağıran uygulama zıplar
- İndirme ilerlemesi ve okunmamış işareti uygulamanın simgesinde görünür, iş bitince onay işareti çizilir
- Windows görev çubuğu gizliyken öteki uygulamaların saat yanındaki simgeleri (Discord, Steam…) Dock’ta durur
- Uygulamanın bütün pencereleri Dock düğmesinin üstünde canlı resimli kartlar olarak; tıklayınca öne gelir, X ile kapanır
- Dock'ta sağ tık menüleri, aynı temada: uygulamanın son dosyaları ve görevleri, yönetici olarak çalıştırma, pencereleri kapatma, Başlat'ta Win+X menüsünün tamamı, saat, ses ve ağ ayarları, Görev Yöneticisi
- Dock'un üstünde açılan, aynı temada bir Başlat menüsü: arama, sabitlenenler, tüm uygulamalar, kilitle, uyku, yeniden başlat, kapat
- Dock'un üstünde aynı temada hızlı ayarlar ve bildirimler: Wi-Fi ağları, Bluetooth, parlaklık, ses çıkışı, koyu mod; uygulamaların bildirimleri ve takvim

Dock henüz beta. Açılınca Windows görev çubuğunun yerine geçer; saatin yanındaki uygulama simgeleri de Dock’a gelir. Kurulumdaki ve Dock ayarlarındaki düğme ikisini birlikte tutar. Dock menüsü, normal çıkış, bekçi işlem, sonraki açılış ve `islera.exe --restore-taskbar` kurtarma yollarını önce bir test sisteminde doğrulayın.

## Kullanım

Kaynak arşivini açıp proje dizininde `cargo build --locked --release -p islera` komutuyla derleyin. Çıktı `target/release/islera.exe` yolundadır. Hazır paket kullanıyorsanız ZIP’i açıp `islera.exe` dosyasını başlatın. Exe henüz imzalı olmadığı için SmartScreen soracaktır.
Kaldırmak için "Windows ile başlat" ayarını kapatın, tepsi simgesinden çıkın ve klasörü silin.

Exe'nin yanındaki `portable.txt` ayarları oradaki `data` klasöründe tutar. O dosya yoksa ayarlar
`%LOCALAPPDATA%\Islera` klasörüne yazılır.

## Lisans

[MIT](LICENSE). Bazı bölümler [PixelPerch](https://github.com/Rover1218/PixelPerch) (MIT) projesinden uyarlandı:
[COMPONENT_MAP.md](COMPONENT_MAP.md), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

<!-- next -->
## 2.0 sürümündeki değişiklikler

- İlerleme dalgası 1,4 saniyede bir tam tur atar ve çizginin iki ucunda yataylaşır.
- Müzik ve sayaç çizgileri yumuşatıldı. Sabit göstergeler yuvarlak uçlu. Yükleme şeklinin boyut sıçraması giderildi.
- Yeni profillerde simgeler 36, aralık 6 ve dock yüksekliği 46 birim. Kayıtlı boyutlar korunur.
- Dock açıkken Windows görev çubuğunun yerine geçer (2.0.1), sistem tepsisi de gizlenir. İkisini birlikte tutan bir düğme var. Günlük kullanım öncesi Windows’ta kurtarmayı doğrula.
- Dönüştürme sırasında piksel biçimi belirlenir, geçici medya dosyası gerçek uzantısını korur ve Windows hataları gösterilir. Windows kodekleri gerekir.
- Duvar kâğıdı işçisi son altı dosyayı saklar, uygun JPEG’leri yeniden kodlamaz ve onay süresini kaydeder. 300 ms hedefi henüz doğrulanmadı.
- Ada eski profillerde de ana ekranın üst ortasında sabittir. Dosya ve kaydırıcı sürükleme korunur.
- Raf kaydırması sesten ayrıldı. Uzantılar korunur, tıklama alanları görünür karolarla sınırlıdır. Not listesi genişliğe uyum sağlar.
- Dock simgelerini sürükleyerek sırala. Sağ tıkla sabitle, aç, kapat veya görev çubuğunu geri getir. Üzerine gelince gruptaki ilk pencerenin DWM önizlemesi istenir. Rozet pencere sayısıdır. Alt, sol veya sağ kenardaki tek Dock ana ekranda kalabilir ya da imleci izleyebilir. Otomatik gizleme isteğe bağlıdır.
- Masaüstü sabitken cam efekti daha seyrek güncellenir. Raf küçük resimleri ilk kullanımda yüklenir. Dock artık kullanılmayan simgeleri bırakır. Paylaşılan ayarlar yerel uygulama yollarını ve görev çubuğu iznini taşımaz.
