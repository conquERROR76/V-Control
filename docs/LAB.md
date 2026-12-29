# V-Control Lab Rehberi / Lab Guide

**Lab** sekmesi V-Control içindeki teşhis, güç yönetimi, otomasyon ve kişiselleştirme araçlarını tek yerde toplar. Donanım doğrulama dışındaki Windows tabanlı araçlar ve Hall analiz merkezi kurulu servis olmadan da çalışır.

## 1. Enerji ve ekran (`Power and display`)

- **Pil sağlığı ve adaptör:** Tasarım kapasitesi, güncel tam şarj kapasitesi, pil sağlığı yüzdesi, döngü sayısı (donanım destekliyorsa), anlık şarj/deşarj gücü (W) ve HP Adaptive Battery Optimizer (ABO) durumunu salt okunur olarak gösterir. Adaptöre bağlıyken pilin sürekli azalması tespit edilirse adaptör yetersizliği uyarısı verir.
- **GPU kullanan uygulamalar:** Yalnızca tıklandığında NVML üzerinden RTX/harici GPU'yu aktif tutan işlemleri ve VRAM kullanımlarını sorgular, ardından NVML'i hemen kapatır (uyuyan dGPU'yu arka planda uyandırmaz).
- **Oyun göstergesi:** Sıfır DLL enjeksiyonuyla tıklama geçirgen (click-through) üst katman gösterir. RAM, CPU/GPU sıcaklığı, sol/sağ fan RPM ve güç tüketimini gösterir; gerçek FPS yalnızca PresentMon veya çalışan RTSS paylaşımlı belleği varsa okunur, uydurma FPS üretilmez.
- **Pil 60 Hz / Priz maks.:** Pilde ekranı 60 Hz'e, adaptörde desteklenen en yüksek yenileme hızına geçirir. Hall testleri sırasında otomatik duraklar; kapatıldığında veya uygulama kapandığında eski yenileme hızını geri yükler.
- **CPU Boost otomatik:** Pilde işlemci Turbo Boost'u kapatır, adaptörde orijinal/aktif ayara döner. Hall testleri sırasında otomatik duraklar; kapatıldığında eski güç planı ayarını geri yükler.
- **Geçici kapak koruması:** Yalnızca adaptörde, açık kullanıcı onayı ve 30 dakika üst sınırı ile çalışır. Kapak ayarını değiştirmeden önce geri alma günlüğü (`lid-rollback.json`) ve harici gözetmen süreci doğrular; pile geçişte, süre dolduğunda, aşırı ısınmada, uygulama kapandığında veya beklenmeyen çökmede orijinal kapak ayarını otomatik geri yükler.
- **Webcam aynalama:** Tek tıkla sistem genelinde kamerayı yatay aynalar. Önce sürücü destekliyorsa %0 CPU donanım aynalamayı (`IAMVideoControl`) dener; standart `usbvideo.sys` sürücülerinde Windows 11'in yerel `MFCreateVirtualCamera` altyapısı ve 185 KB'lık `vcontrol_vcam.dll` ile boşta %0 CPU tüketen `V-Control Mirror` kamerasını açar (yalnızca bir uygulama kamerayı kullandığında yerinde kare çevirir, kapatıldığında temiz şekilde kaldırır).

## 2. Tanı ve doğrulama (`Diagnostics and verification`)

- **Hall analizi ve servis raporu:** Son 5 dakikalık kalıcı kara kutu kayıtlarını, geçmiş Hall CSV oturumlarını ve Windows Olay Günlüğü kayıtlarını (Display 4101, Kernel-Power 41/42/107/506/507, EventLog 6008, Kernel-Processor-Power 37) zaman damgalarıyla eşleştirir. Kişisel kullanıcı/bilgisayar adları ve IP/SID bilgilerini anonimleştirerek yerel HTML + otomatik PDF teknik servis raporu oluşturur. Aylık termal/performans trendleri ve fan sapma analizi rapora dahildir.
- **Doğrulama sihirbazı:** Yönetici izni (UAC) ile grafiksel doğrulama sihirbazını başlatır. Desteklenen özellikleri tek tek sınar, hemen geri alır ve yalnızca onaylanan özellikleri mevcut anakart + BIOS çifti için kaydeder. BIOS sürümü değiştiğinde yeniden doğrulama istenir.
- **Çift fan sağlık testi:** İki fana farklı RPM hedefleri verip ikinci aşamada yer değiştirerek sol ve sağ fanın gerçekten bağımsız çalıştığını ve hedefe uyduğunu doğrular.
- **Cihaz uyumluluğu & Kart bilgisini dışa aktar:** Anakart kimliği, BIOS sürümü ve doğrulanmış özellik durumunu gösterir veya JSON olarak dışa aktarır.
- **Eğriyi geçmişte dene:** Taslak fan eğrilerini son sıcaklık geçmişi üzerinde donanıma hiçbir yazma yapmadan SVG grafik ve tablo halinde simüle eder.

## 3. Profiller ve kurallar (`Profiles and rules`)

- **Profil paylaşımı:** Seçili profili aynı anakart kimliğine sahip cihazlarla paylaşmak için JSON olarak dışa ve içe aktarır; içe aktarmada anakart ve fan eğrisi sınırları doğrulanır.
- **Uygulama profilleri (EXE eşleştir / kaldır):** Belirli bir `.exe` ön plana geldiğinde seçili profili otomatik uygular, çıkıldığında önceki veya güç kaynağına uygun profile döner.
- **Gece modu:** Seçilen saat aralığında (`22–07`, `23–08`, `00–08`, `20–06`) otomatik olarak `Quiet` profiline geçer ve klavye aydınlatmasını kısar.
- **GPU'suz kopya oluştur:** Seçili profilin GPU güç adımı olmayan bir kopyasını oluşturur (GPU güç kontrolünü desteklemeyen modeller için).

## 4. OMEN tuşu ve aydınlatma (`OMEN key and lighting`)

- **OMEN tuşu:** Tek basış, çift basış ve destekleyen cihazlarda uzun basış (tekrar sinyali) için ayrı görevler atanabilir (pencereyi aç/gizle, sonraki profil, Max fan, Auto, Lab).
- **Isıya göre RGB:** Klavye aydınlatmasını sıcaklığa göre renklendirir (<65 °C mavi, 65–79 °C bykyo sarısı, ≥80 °C turuncu-kırmızı).
- **Boşta ışığı kapat / Işığı açık tut / Pilde ışığı kapat:** Belirli boşta kalma süresinde (30–300 sn) veya pil kullanımında klavye ışığını otomatik kapatır; uygulama kapanırken orijinal klavye durumunu geri yükler.

---

## English Summary

The **Lab** tab brings together diagnostics, power automation, profiles, and OMEN key/lighting controls:

- **Power & display:** Read-only battery/adapter health & AC drain detector, on-demand NVML RTX GPU process list, zero-injection click-through game HUD overlay, automatic Battery 60 Hz / AC max Hz, automatic CPU Turbo Boost control, crash-safe AC-only temporary lid-close protection (30 min cap + external rollback guardian), and one-click low-overhead system-wide Webcam Mirror mode (hardware `IAMVideoControl` first, with a 0%-idle-CPU Windows 11 `V-Control Mirror` virtual camera fallback).
- **Diagnostics & verification:** Persistent 5-minute black-box recorder, Hall + Windows Event Log (Display 4101, Kernel-Power, thermal throttle) correlator with anonymized HTML + automatic PDF service report, GUI hardware verification wizard, independent dual-fan health test, BIOS change invalidation alert, hardware compatibility export, and read-only fan curve simulator.
- **Profiles & rules:** Board-checked profile JSON export/import, foreground EXE auto-profiles, scheduled Night mode, and GPU-free profile cloning.
- **OMEN key & lighting:** Single/double/hold OMEN key bindings, thermal RGB lighting, idle timeout, keep-awake, and battery lights-off rules.
