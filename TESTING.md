# Test

## Islera 2.12.0 · 28 Aralık 2026

### Gerçek Windows'ta deneme

GitHub'ın makinelerinde, yayınlanan `islera.exe` ile: Windows Server 2025 (yapı 26100, Windows 11 masaüstü) ve Windows Server 2022 (yapı 20348, Windows 10 masaüstü).

| Denetim | Sonuç |
|---|---|
| `packaging/windows/try.ps1` | İki sistemde de hatasız bitti |
| `cargo test --workspace`, Clippy, biçim | Server 2025 üzerinde geçti |
| Liquid Glass | İki sistemde de etkin; ekran yakalamadan dışlandığı iki renkle doğrulandı |
| Görev çubuğu | Program zorla kapatıldığında her seferinde geri geldi |
| Denenmeyen | Ev sürümü Windows 10 22H2, ekran kartlı bilgisayar, Store, Mail ve Copilot simgeleri, ses aygıtı, Wi-Fi, Bluetooth |

### Önceki denetimler (Linux)

Yalnızca eklenen 2.11.0 kaynak arşivinden oluşturuldu. Çalışma ortamı Linux x64, Rust 1.101.0, PowerShell 7 ve MinGW-w64. Bu denetimlerde Windows masaüstü yoktu. Aşağıdaki eski sürümlerin deneme kayıtları bu derleme için geçerli değildir.

| Denetim | Sonuç |
|---|---|
| `cargo test --workspace` | Linux üzerinde 269 test geçti, hata ve atlanan test yok |
| `cargo clippy --workspace --all-targets -- -D warnings` | Geçti |
| `cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings` | Geçti |
| `cargo fmt --all --check` | Geçti |
| `cargo test --locked --workspace --target x86_64-pc-windows-gnu --no-run` | Windows testleri derlendi, çalıştırılmadı |
| `pwsh -File packaging/windows/package.ps1 -Target x86_64-pc-windows-gnu` | Taşınabilir Windows x64 paketi çapraz derlendi. Dosya ve ürün sürümü 2.12.0.0 |
| `packaging/windows/try.ps1` | Linux'ta başlangıçta durdu, yukarıdaki denemede çalıştı. Betiğin sözdizimi ve C# yardımcılarının derlenmesi ayrıca denetlendi |
| Windows ekran görüntüleri, görev çubuğu kurtarması, donanım ve kare süreleri | Bu sürüm için sonuç yok |

### Bulgular ve değişiklikler

| Alan | Bulgu | Değişiklik |
|---|---|---|
| Liquid Glass | Windows 10’da sistem bulanıklığı koşulu örneklemeyi de engelliyordu | Örnekleme yeteneği ayrıldı. Yapı, sistem saydamlığı, performans profili ve kullanıcının seçimi denetleniyor |
| Başlat, hızlı ayarlar, bildirimler ve sağ tık | Geç oluşturulan pencerelerde dışlama sonucu göz ardı ediliyordu. İlk hata diğer pencerelerin sıfırlanmasını engelleyebiliyordu | Her pencere için ayar geri okunuyor. Hata durumunda tüm pencerelerde geri alma deneniyor, eski örnekler bırakılıyor ve opak dolguya geçiliyor |
| Geçici ekran okuma hatası | Örnek yokken ince renk katmanı tek başına kalabiliyordu | Şekil içinde opak yedek dolgu kullanılıyor. Sonraki örneklemede yeniden deneniyor |
| Normal cam | Bulanıklık yokken renk katmanı ve geçişin ikinci rengi saydam kalıyordu | Her iki uç ve opak görünüme geçiş kareleri kapatıldı. Özellikle Saydam olarak seçilen tema ayrı tutuldu |
| Dock | Açık ve koyu zeminde panel sınırı kaybolabiliyordu | Yalnızca Dock gövdesine asgari dolgu, kenar ve gölge eklendi. Simge ve tıklama alanları değişmedi |
| Paket simgeleri | Windows kabuğu küçük simgeyi renkli karo içinde verebiliyordu. Eski resim birkaç gün önbellekte kalıyordu | Tam uygulama kimliğiyle manifestteki resim bulunuyor, büyük unplated PNG öncelikli seçiliyor. Alfa kenarları kırpılıyor. Dock, Başlat ve Arama yeni önbellek anahtarı kullanıyor |
| Hızlı ayarlar ve ses | Ses aygıtı yokken kaydırıcı, mikrofon yokken sessize alma düğmesi sunuluyordu | Eksik aygıtta Windows ses ayarlarına erişim, ses değişiminden sonra gerçek aygıt değerinin okunması |
| Okunabilirlik | Hızlı ayar etiketleri, bildirim takvimindeki günler ve ayarlardaki küçük takvim örneği bazı zeminlerde soluktu | Panel dolgusu ve yazı kontrastı değiştirildi. Efekt kullanılamadığında Denetimler sekmesi opak durumu gösteriyor |
| Taşma | Dar Notlar, Raf ve Dock pencere başlıklarında uzun metinler kesiliyordu | Görünen başlık kısaltılıyor, dosya uzantısına yer ayrılıyor. Belge içeriği değişmiyor |
| Deneme betiği | 12 sekmeye sabit koordinatlarla tıklıyor, bildirim izinlerine yazıyor ve mevcut profili silebiliyordu | 13 sekme, pencere konumuna ve DPI değerine göre tıklama, ayrı profil, mevcut izinlerle deneme ve dışlama için iki renkli kontrol |

### Yazılımsal tarama

Projenin örnek çizicisi ve Inter ile Ada, 13 sekme, dar görünümler, Dock ve kartları, Başlat, menüler, hızlı ayarlar, bildirimler, ses göstergesi, ayarlar ve altı kurulum sayfası tarandı. Son taramada `preview` ve `settings_preview` taşma bildirmedi. Kurulum sayfalarının yapısı ve sırası korunuyor. Örnek çizimler gerçek Windows görüntüsü değildir.

`themes` örneğinde 19 tema, açık ve koyu masaüstü ve 14 sahne kullanıldı. Varsayılan, Windows 10 ve sıfır yoğunlukta yakalama hatası koşulları ayrı ayrı tarandı. Toplam 1.596 sahnede ölçüm eşiğinin altında yazı raporlanmadı. Eşikler normal yazıda 3:1 ve kısa sayısal etiketlerde 2:1. Bu, yazı konumundan renk örnekleyen bir regresyon kontrolüdür. DirectWrite, ekran sürücüsü, hareket ve sistem paketlerindeki gerçek simgeleri ölçmez.

```text
cargo run --release -p hdx-settings --example themes -- out/normal
cargo run --release -p hdx-settings --example themes -- out/ten 0.5 win10
cargo run --release -p hdx-settings --example themes -- out/solid 0 solid
```

### Windows 10 22H2 ve Windows 11 için bekleyen doğrulama

1. Ayrı bir Windows test masaüstünde `cargo test --workspace`, Clippy ve `packaging/windows/package.ps1` çalıştırın. Ardından `packaging/windows/try.ps1` çalıştırın. Bu betik deneme sürecini sonlandırarak görev çubuğu bekçisini sınar ve yerel ekran görüntüleri kaydeder. Kişisel pencereleri açık bırakmayın.
2. `trial` altındaki görüntüleri tek tek kontrol edin. Saydamlık açık, Dengeli profil ve Liquid Glass seçiliyken pencereyi adanın arkasında hareket ettirin. Dışlama etkin olduğunda normal ekran görüntüsünde Ada bulunmayabilir. Görsel doğrulama için harici kamerayla kaydedin. Betiğin renk kontrolü yalnızca dışlamayı sınar.
3. `Liquid Glass` satırlarında dışlama sonucu, etkilenen pencere, API hatası veya geri okunan değerleri inceleyin. Dışlamayı kapatan bir profil seçin, açık renkli yazılı bir sayfada opak görünümü kontrol edin. Sonra eski profile dönün ve diğer pencereleri tek tek açın.
4. Store, Mail ve Copilot kuruluysa sabitlenmiş ve açık durumlarını Dock, Başlat ve Arama üzerinde %100, %125, %150 ve %200 ölçeklerde karşılaştırın. Paket görseli yoksa kabuk yedeği hâlâ karolu olabilir.
5. Ses aygıtı varken ve yokken, bildirim izni açık ve kapalıyken panelleri deneyin. Alt ve iki yan Dock yerleşimini, kurulumun altı sayfasını, sağ tık menülerini, görünürlük ve görev çubuğu kurtarmasını ayrıca denetleyin.
6. Taşınabilir sürümde `data/islera.log`, ortak kurulumda `%LOCALAPPDATA%\Islera\islera.log` dosyasındaki `glass`, `island`, `dock`, `moving`, `late` ve `longest` satırlarını karşılaştırın. Burada donanım ölçümü yapılmadı.

### English verification summary

Linux workspace tests passed (269), as did formatting and strict Clippy checks on Linux and the Windows x64 GNU target. The Windows tests were compiled only. The Windows x64 portable build was cross-compiled. Software previews covered the 13 tabs, Dock, menus, panels, volume, settings and setup. No interactive Windows desktop was available for the trial script. Windows 10 and 11 visuals, packaged application assets, display affinity, hardware, taskbar recovery and frame timing still require native validation.

---


## Islera 2.11.0 · Önceki sürüm

Durum (24 Aralık 2026):

| Denetim | Sonuç |
|---|---|
| Platformdan bağımsız testler | geçti |
| `clippy`, bütün crate'ler, iki hedef | uyarı yok |
| Windows'a özel 37 test (29 birim, 8 tümleşik) | **Wine 9 üzerinde** çalıştırıldı, geçti |
| 19 tema, bütün sayfalar, koyu ve beyaz masaüstü | varsayılan saydamlıkta 3:1 altında kalan yazı yok; saydamlık 0,35 ve 0 iken yalnız Ayarlar'daki küçük takvim örneği ile Dock'taki tarih sınırda (`themes` örneği) |
| Yeni animasyonlar | kare kare çizilip gözle denetlendi (`films` örneği) |
| Gerçek Windows 11'de kullanım | **yapılmadı** |

Bellek, Intel UHD ve NVIDIA ekran kartlı bir dizüstünde (Windows 11 yapı 26300, 1920x1080, %125) ölçüldü; sayılar Görev Yöneticisi'nin gösterdiğidir. 2.6.1: 260 MB. 2.7.0: Dock ile dururken bir dakika sonra 11 MB, on dakika sonra 21–36 MB; yalnız ada bir dakika sonra 2 MB; ada, Başlat ve Ayarlar açılırken 45–90 MB. Ayrıca 2.6.1'den beri her sürüm GitHub'ın Windows Server 2025 (yapı 26100) makinesinde açılıp deneniyor (packaging/windows/try.ps1).

- 2.0.1 ya da başka bir eski sürüm çalışırken yeni `islera.exe`'ye çift tıkla. Eskisi kapanmalı, görev çubuğu bir an görünüp yine gizlenmeli, ada "Islera 2.11.0 · Yeni sürüm" demeli.
- Görev çubuğu gizliyken Discord, Steam gibi uygulamaların simgeleri Dock'ta ya da okun arkasında olmalı. Sol, sağ ve çift tık uygulamanın kendi işini yapmalı; uygulama kapanınca simgesi gitmeli.
- Görev çubuğu gizliyken tarayıcıda büyük bir dosya indir: Dock'taki simgesinde çubuk ilerlemeli, bitince yeşil onay işareti çıkmalı. Islera'dan önce açılmış uygulamalarda bunun için uygulamayı bir kez yeniden başlatmak gerekebilir.
- Islera'dan çıkınca (Dock menüsü > Islera'yı kapat) görev çubuğu ve simgelerin hepsi geri gelmeli.
- Arkadaki bir uygulama seni çağırınca (yeni mesaj, biten kurulum) Dock'taki simgesi zıplamalı, altında turuncu çizgi kalmalı; uygulamaya geçince gitmeli.
- Dock'ta bir simgeyi sürükle: elinin altında gelmeli, ötekiler yer açmalı, bırakınca yerine kaymalı.
- Müzik çalarken geri sayım başlat: adanın sağ ucu uzamalı, arada boyun incelip kopmalı, damla biraz ileri gidip yerine oturmalı; sayacı sıfırlayınca ikisi yeniden akıp birleşmeli. Boyun çevresinde de cam ve gölge düzgün olmalı. Damlaya tıklayınca Zamanlayıcı, adaya tıklayınca müzik açılmalı.
- Müzik sayfasında kapak, çubuk, düğmeler, sözler ve ses birlikte denenmeli; şarkı değişince ve durunca bakılmalı.
- `islera.exe`'yi zipin içinden açıp bilgisayarı yeniden başlat: Islera açılmalı.
- Otomatik gizleme açıkken Dock kenara kaymalı ve imleç ekranın en altına değince geri gelmeli.
- Bir oyunu tam ekran aç: ada kendiliğinden FPS şeridine dönmeli, oyun kapanınca geri gelip "Oyun bitti" demeli (en az üç dakika oynandıysa). Tam ekran videoda, sunumda ve tarayıcıda şerit çıkmamalı.
- Şerit çıkmayan bir oyunda Ctrl+Alt+F: şerit çıkmalı ve o oyunda hep çıkmalı; ikinci basış geri almalı.
- Oyun modunu aç: ada "Ctrl+Alt+H geri getirir" deyip gitmeli. Ctrl+Alt+H, Dock menüsündeki "Adayı göster" ve islera.exe'yi yeniden açmak onu geri getirmeli.
- Ayarlar > Hakkında > Denetle: yayın sayfası yokken "Yayın sayfasında henüz sürüm yok" demeli. İlk yayından sonra bir sonraki sürümde güncellemenin kendisi denenmeli: islera.exe değişmeli, ada yeni sürümü söylemeli, bir dakika sonra islera.old.exe silinmeli.
- islera.log içindeki "in 1 min", "in 10 min" satırları: bellek, işlemci yüzdesi, pencere başına çizim sayısı.

Windows testlerini Linux'ta Wine ile çalıştırmak:

```sh
cargo zigbuild -Zbuild-std=std,panic_unwind,test --target x86_64-pc-windows-gnu -p hdx-platform-windows --tests
wine64 <target>/debug/deps/hdx_platform_windows-*.exe --test-threads=1
wine64 <target>/debug/deps/on_windows-*.exe --test-threads=1
```

Wine 9'da `CoreMessaging.dll` yoktur; `CreateDispatcherQueueController` için hata döndüren boş bir DLL testlerin yanına konur.

## Islera 2.3.0

Platformdan bağımsız testler ve iki yapıda `clippy` temiz. Kartlar beş temada ve yönde gözle denetlendi. Gerçek Windows'ta denenecekler:

- İki ya da daha çok penceresi olan bir uygulamanın üstünde bekle. Her pencerenin canlı resmi, başlığı ve X'i görünmeli; karta geçerken kart kaymamalı.
- Karta tıklayınca o pencere öne gelmeli, X yalnızca onu kapatmalı. Simge durumundaki pencerede uygulamanın simgesi görünmeli.
- Üç pencereli bir uygulamaya art arda tıkla. Üçüne de sırayla gidilmeli. Sabitlenmemiş uygulamaların Dock'taki yeri değişmemeli.
- Bir Mağaza uygulamasında "Görevi sonlandır" yalnızca onu kapatmalı.
- Hızlı ayarların üstünde tekerlek sesi değiştirmeli, Dock'un başka yerinde hiçbir şey yapmamalı.
- Bir dakika sonra islera.log içindeki "after a minute" satırı: işlemci süresi, ekran okuma ve çizim sayısı. 2.0.1'de bu süre 6890 ms idi.

## Islera 2.2.0

Linux'ta çapraz derlendi. Platformdan bağımsız testler (`cargo test --workspace --exclude hdx-platform-windows --exclude islera`) ve iki yapıda `clippy` temiz. Yeni göstergelerin resimleri üç temada gözle denetlendi. Aşağıdakiler gerçek Windows'ta henüz denenmedi:

- Ses tuşlarına bas, basılı tut, sessize al. Yalnızca ada görünmeli, ses her basışta %2 değişmeli.
- Kulaklıktan ya da dokunmatik yüzeyden sesi, sonra parlaklığı değiştir. Windows'un küçük penceresi kalmamalı. Kalıyorsa islera.log içindeki "a small window of Windows is on top" satırı hangi pencere olduğunu söyler.
- Alt+Shift ve Win+Boşluk ile dili değiştir. Win basılıyken liste durmalı, bırakınca gitmeli.
- Tam ekran oyunda, ada gizliyken ve Islera kapandıktan sonra ses tuşları Windows'un kendi göstergesini açmalı. Alt+Tab ve Görev Görünümü hiç etkilenmemeli.
- Dock'ta uygulamaya, Başlat'a, saate, hızlı ayarlara, havaya ve boş yere sağ tıkla. Menü öğenin üstünde, ekranın içinde açılmalı; dışarı tıklayınca ve Esc ile kapanmalı.
- Dosya Gezgini, tarayıcı ve Not Defteri'nde "Son kullanılanlar" ve "Görevler" Windows'taki listeyle aynı olmalı, tıklayınca açılmalı.
- "Görevi sonlandır", "Kapat" ve "Yeniden başlat" ikinci tıklamayı beklemeli. Dosya Gezgini'nde "Görevi sonlandır" hiç olmamalı.
- "Yönetici olarak çalıştır" Windows'un onay penceresini açmalı. "Pencereleri düzenle" ve "Çalıştır" denenmeli.
- Islera Başlat menüsünde bir uygulamaya sağ tıklayıp sabitle. Başlat açık kalmalı, uygulama Dock'a gelmeli.
- Otomatik gizleme açıkken menü açık olduğu sürece Dock kaybolmamalı.
- Ayarlar > Anlık bildirimler > "Yalnızca Islera göstersin" kapalıyken Windows eskisi gibi davranmalı.

## Islera 2.0.0 önizleme sürümünde doğrulama

`cargo fmt --all --check` geçti. Tam test komutu ve Windows derlemesi her aşamada denendi. Uygulama Denetimi bağımlılık derleme betiklerini 4551 hatasıyla engelledi. GNU araçları da içe aktarma kitaplığını oluşturamadı. Güvenlik ayarları değiştirilmedi.

Ayrı bir WASI kopyasında yedi kütüphaneden 143 test geçti. Bu kopyada Serde türetmeleri, JSON okuma/yazma, bazı ayrıştırıcılar ve dosya sistemi testleri dışarıda bırakıldı. Çeviri tabloları kaynak JSON dosyalarından üretildi. Bu bir Windows veya tam çalışma alanı test sonucu değildir. Windows derlemesi yapılabilen bir ortamda proje dizininden şu komutları çalıştırın.

```powershell
cargo test --locked --workspace --exclude hdx-platform-windows --exclude islera
cargo test --locked --workspace
cargo build --locked --release -p islera
```

## Kaynak arşivindeki geçmiş sonuçlar (1.7.0)

`cargo test --workspace`: 173 test. 161 tanesi her sistemde çalışır (davranış, yerleşim, ayarlar, temaların
okunabilirliği, dil dosyaları, takvim, sayaçlar, dock kuralları). `platform-windows` içindeki 12 test yalnızca
Windows'ta çalışır (görev çubuğu işaret dosyası, bekçi, dock şeridi, sabitlenmişler).

1.7.0 için durum (20 Aralık 2026):

| Denetim | Sonuç |
|---|---|
| 161 platform bağımsız test | geçti |
| `clippy`, bütün crate'ler | uyarı yok |
| Windows x64 derlemesi | başarılı, exe 1,4 MB |
| Bütün ekranların önizleme resimleri, dock altı temada | gözle denetlendi |
| 7 Windows testi | derlendi, **çalıştırılmadı** |
| Gerçek Windows 11'de kullanım | **yapılmadı** |
| RAM, CPU, açılış süresi, kare zamanlaması | **ölçülmedi** |

## Windows 10

Deneme, Windows 10'un masaüstüne sahip Windows Server 2022'de (yapı 20348) yapılır. Orada ses, parlaklık,
Wi-Fi ve Bluetooth yok; Windows 10 22H2'de elle bakılacaklar: ses göstergesi iki kez çıkmıyor mu, animasyonlar
akıcı mı (günlükte "moving … late" satırı), ayar penceresinin başlığı koyu mu, Win+A Windows'un panelini açıyor mu.

## Windows 11'de elle test listesi

Önce `islera.exe` dosyasını başlatın. Bir şey ters giderse `data\islera.log` dosyasına bakın.

0. İlk açılışta kurulum ekranı geliyor mu? Tür seçince üstteki ada hemen değişiyor mu?
   Çentik üst kenara yapışık ve omuzlarının arkası da bulanık mı? Hyper Island çizgiye dönüp müzik,
   ses tuşu, sayaç ya da imleçle geri çıkıyor mu?
   Liquid Glass temasında arkadaki pencere kenarda kırılıyor mu, hareket edince güncelleniyor mu?
   Beyaz bir sayfanın üzerinde yazılar koyuya, koyu bir pencerede beyaza dönüyor mu? Açılırken takılma var mı?
   Arama, görev, not ve panoya yazarken Türkçe harfler (ı, ğ, ş) ve AltGr+Q ile @ doğru çıkıyor mu?
   Yapay zekâ sekmesinde altı logo geliyor mu? Ekle düğmesiyle eklenen site açılıyor, çarpıyla siliniyor mu?
   Parola yöneticisinden kopyalanan metin panoda görünmemeli. Not Defteri listeden kapatılabiliyor mu?
1. Ada üst ortada görünüyor mu, arkası bulanık mı?
2. Üzerine gelince açılıyor, ayrılınca kapanıyor mu? Animasyon akıcı mı?
3. Kapalı adanın hemen yanına tıklayınca tıklama alttaki pencereye gidiyor mu?
4. Ctrl+Alt+H açıp kapatıyor mu? Sol ve sağ ok sekme değiştiriyor, Esc kapatıyor mu?
5. Spotify ya da YouTube çalarken kapak, süre, duraklatma, sonraki ve sarma çalışıyor mu?
6. Ses tuşlarında bildirim çıkıyor mu? Denetimler sekmesindeki ses çubuğu çalışıyor mu?
7. Sistem sekmesindeki değerler Görev Yöneticisi ile uyuşuyor mu?
8. 1 dakikalık sayaç bitince ses ve bildirim geliyor mu?
9. Tam ekran video ya da oyunda ada gizleniyor, çıkınca dönüyor mu?
10. Ada boş alandan sürüklenince ana ekranın üst ortasında sabit kalıyor mu?
11. Ayarlar: temalar, kaydırıcılar, dil, dışa ve içe aktarma anında işliyor mu?
12. Çoklu ekran, farklı ölçek (%125, %150), uyku ve uyanma sonrası ada yerinde mi?
13. Explorer yeniden başlayınca tepsi simgesi geri geliyor mu?
14. Raf: Masaüstünden bir dosyayı adaya sürükleyince ada Raf sekmesinde açılıyor mu? Bırakınca dosya
    yerinde kalıyor mu (taşınmamalı)? Karo basılı tutulup bir klasöre sürüklenince kopyalanıyor mu?
15. Bir HEIC ya da PNG'yi JPG ve PDF'e, bir WAV'ı MP3'e, bir MOV'u MP4'e çevirin: yeni dosya aslının
    yanında mı, aslı duruyor mu, ilerleme çubuğu ilerliyor mu?
16. Ekran görüntüsü düğmesi adayı kapatıp ekranı Resimler\Ekran Görüntüleri'ne kaydediyor mu? Bölge
    düğmesi Windows'un ekran alıntısı aracını açıyor mu?
17. Saat kartındaki buluta tıklayıp şehir yazınca hava durumu geliyor mu? Yanlış bir ad yazınca
    "bulunamadı" diyor mu? Ayarlardaki "Unut" şehri siliyor mu?
18. Sözler açıkken çalan satır şarkıyla birlikte ilerliyor mu? Ctrl+Alt+M mikrofonu susturup adada gösteriyor mu?

## Performans

Hedefler: boşta 60 MB altında RAM, %0,5 altında CPU. Günlük dosyası açılış süresini, ilk dakikanın
sonundaki ve çıkıştaki belleği ve işlemci süresini yazar:

```text
ready after … ms, … MB in use
after a minute: … MB, … ms of processor time
```

Bir dakikada 300 ms işlemci süresi, tek çekirdeğin %0,5'idir.

## Dock ve görev çubuğu (gerçek Windows'ta denenecek)

Görev çubuğunun gizlenmesi gerçek bir Windows 11'de çalıştı (kayıtta 1 saniye). Başlat menüsü, hızlı
ayarlar ve bildirim düğmeleri ile konum henüz denenmedi.

1. Ayarlar > Dock > "Dock’u göster" seçeneğini aç. Sabitlediğin uygulamalar Windows'taki sırayla, açık olanlar noktayla görünmeli.
2. Bir uygulamaya tıkla: açılmalı ve zıplamalı. Öndeki penceresine tekrar tıkla: küçülmeli. Birden çok penceresi olanda her tıklama sıradakini getirmeli.
3. Bir pencereyi büyüt: dock'un üstünde durmalı, altına girmemeli.
4. Dock'u aç: görev çubuğu birkaç saniye içinde gitmeli. "Windows görev çubuğunu gizle"yi kapat: eskisi gibi geri gelmeli (otomatik gizleme ayarı dahil).
5. İzole test ortamında gizliyken yalnız ana Islera işlemini sonlandır. Bekçi işlem açık kalsın. Beklenen sonuç birkaç saniye içinde görev çubuğu geri gelmeli (bekçi işlem).
6. Kurtarma işareti kalan bir çökmeden sonra Islera’yı başlat. Görev çubuğu önce geri gelmeli, Dock açıksa birkaç saniye sonra yine gizlenmeli.
7. Acil durumda: `islera.exe --restore-taskbar`.
8. Tam ekran bir video ya da oyunda dock gizlenmeli.
9. Dock'un ucundaki ağ/ses düğmesi hızlı ayarları, saat bildirimleri açmalı; ikinci tıklama kapatmalı.
10. Başlat: menü dock'un üstünde açılmalı, yazınca aramalı, Enter ilk sonucu açmalı, Esc ve dışarı tıklama
    kapatmalı. Kapat ve Yeniden başlat iki tıklama istemeli.
11. Bir uygulamayı dock'tan aç: simge hemen zıplamalı. `islera.log` içindeki "opened after … ms" Windows'un
    payını söyler.
12. Simgeler büyürken camın kenar ışığının önünde kalmalı.
13. Genel bakış > Hava durumu > "Konumumu bul": Windows izin sormalı, sonra hava gelmeli. İzin kapalıysa konum
    ayarları açılmalı.

<!-- next -->
## Yeni Windows kontrolleri

- Bir şarkıyı 10 saniye oynatıp her 1,4 saniyede bir sıçrama olmadığını kontrol et.
- Müziği duraklat, ileri sar ve sayaç başlat. Açık ve koyu temada çizgiyi karşılaştır.
- Dock’u yeni profilde aç. İmleçle büyümeyi ve 32–72 aralığındaki boyut ayarını dene.
- Kurulum ve Dock ekranlarını kontrol et. Test ortamında aç/kapat, normal çıkış, çökme, yeniden başlatma ve --restore-taskbar yollarını iki monitörde dene.
- Türkçe ve boşluklu klasörde PNG → JPG/PDF, WAV → MP3 ve MOV → MP4 dene. Bozuk dosya hatasını ve asılların korunduğunu kontrol et.
- İki resmi art arda seçip ilkine dön. islera.log içinde wallpaper satırlarını karşılaştır, ardından kendi arka planını geri yükle.
- Açık ve kapalı adayı sürükle. Ada yerinde kalmalı. Ardından ses kaydırıcısını ve raftan dosya sürüklemeyi dene.

## Ada taraması

Önizleme örneğine çıktı ve yazı tipi klasörlerinden sonra tema anahtarının son bölümünü verin (örneğin expressive-light). 19 tema × 125 sahne, toplam 2375 PNG tarandı. Segoe UI ile tek satırlık metin genişliği denetimi son turda taşma bildirmedi. Oynatma düğmesinin normal, imleç üstünde ve basılı resimleri her temada farklı. Bu denetim DirectWrite, canlı titreşim veya GPU kare sürelerini ölçmez.

| Bulgu | Düzeltme | Örnek |
|---|---|---|
| Not başlığı üç görünümde sığmıyordu | Genişliğe göre ölçeklenen liste | open-notes, small-notes, en-notes |
| Raf kaydırması sesi değiştiriyordu | Raf tekerleği satırlara iletiliyor | shelf-scrolled |
| Uzun dosya adında uzantı kayboluyordu | Uzantıyı koruyarak kısaltma | shelf-scrolled |
| Kaydırılan karolar görünmeyen alanda da tıklanabiliyordu | Tıklama alanını ızgarayla sınırlama | wall-scrolled, shelf-scrolled |
| Çeviri ve sayaç hareketi aralıklıydı | Yalnız ilgili sekmede zamanlanmış yenileme | shelf-working, open-home |
| Günlük seçim ve kategori basışları görsel tepki vermiyordu | Basılı durumda küçülme | wall-normal |
| Sistem ve FPS grafikleri sivriydi | Örneklerin arasına taşmayan eğri | open-system, game-strip |

## Ek kontroller

- Ayarlar > Hakkında ekranında Türkçe ve İngilizce sürüm bilgisinin 2.12.0 olduğunu kontrol et. Windows dosya özelliklerinde sayısal ürün sürümü 2.12.0.0 olmalı.

- Altı dosya ekleyip rafı kaydır. Ses değişmemeli. Dar görünümde Notlar ve açık temada medya düğmesini kontrol et.
- Dock simgelerini sürükle, sabitle ve yeniden başlat. Sağ tıkla yeni pencere aç, kaydedilmemiş dosyada kapatmayı iptal et. İki farklı DPI ekranında üç kenarı, üzerine gelmeyi, tam ekranı ve otomatik gizlemeyi dene.
- Raf doluyken açılışı ve ilk Raf ziyaretini dene. Sabit masaüstünde bir dakika bekle, islera.log içinde açılış, işlemci ve bellek satırlarını incele. Ayar aktarımından sonra sabitlemeler yerel kalmalı ve görev çubuğu görünmeli.

Valorant'ta elle denenecek: "Tam Ekran"da Islera hiç görünmemeli, oyundan çıkınca "Pencereli Tam Ekran’ı seç" demeli; "Pencereli Tam Ekran"da CPU/GPU/RAM şeridi görünmeli.

Paneller: Wi-Fi ve Bluetooth'u kapatıp açmak, kayıtlı bir ağa geçmek, parlaklık, ses çıkışını değiştirmek ve bir bildirimi silmek gerçek bir dizüstünde elle denenmeli; sanal makinede bu donanımlar yok.
