<p align="center">
  <img src="docs/images/banner.svg" alt="V-Control · bykyo v0.0.10" width="100%" />
</p>

# V-Control.

**HP Victus ve OMEN için sürücüsüz, 12 dilli Windows kontrol, teşhis ve güç otomasyonu merkezi.**
*Driverless, 12-language Windows control, diagnostics, and power automation suite for HP Victus & OMEN.*

<p>
  <a href="https://github.com/conquERROR76/V-Control/releases/tag/v0.0.10"><img src="https://img.shields.io/badge/Release-v0.0.10-FFDD00?style=for-the-badge&labelColor=0D0D0F" alt="Release v0.0.10" /></a>
  <img src="https://img.shields.io/badge/Theme-bykyo_Brand-FFDD00?style=for-the-badge&labelColor=18181D" alt="bykyo Brand Theme" />
  <img src="https://img.shields.io/badge/Languages-12_(TR|EN|DE|RU|AR|SL|ES|ZH|PT|PT--BR|FR|HI)-F5F5F7?style=for-the-badge&labelColor=18181D" alt="12 Languages" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-F5F5F7?style=for-the-badge&labelColor=0D0D0F" alt="License MIT" /></a>
</p>

<p>
  <img src="https://img.shields.io/badge/Windows-10_%2F_11_x64-18181D?style=for-the-badge&labelColor=0D0D0F&logo=windows&logoColor=FFDD00" alt="Windows" />
  <img src="https://img.shields.io/badge/Rust-Workspace-18181D?style=for-the-badge&labelColor=0D0D0F&logo=rust&logoColor=FFDD00" alt="Rust" />
  <img src="https://img.shields.io/badge/Hardware-WMI_%2B_NVML-18181D?style=for-the-badge&labelColor=0D0D0F" alt="WMI + NVML" />
  <img src="https://img.shields.io/badge/Kernel_Driver-None_(Anti--Cheat_Safe)-18181D?style=for-the-badge&labelColor=0D0D0F" alt="Driverless" />
</p>

<p>
  <a href="https://buymeacoffee.com/bykyo"><img src="https://img.shields.io/badge/Buy_Me_a_Coffee-bykyo-FFDD00?style=for-the-badge&labelColor=0D0D0F&logo=buymeacoffee&logoColor=FFDD00" alt="Buy Me a Coffee" /></a>
  <a href="https://github.com/conquERROR76/V-Control/issues"><img src="https://img.shields.io/badge/GitHub-Öneri_%2F_Feedback-F5F5F7?style=for-the-badge&labelColor=18181D&logo=github&logoColor=FFDD00" alt="GitHub Öneri / Feedback" /></a>
</p>

[Hızlı Başlangıç](#hızlı-başlangıç) · [Lab & Yeni Özellikler](#lab--teşhis-güç-ve-kişiselleştirme) · [Hall Sensörü Testleri](#hall-sensörü-testleri) · [Fanlar & Profiller](#fanlar-ve-profiller) · [Mimari](#mimari) · [Sorumluluk Reddi](#sorumluluk-reddi--disclaimer) · [Rehberler](docs/LAB.md)

---

## Hızlı başlangıç

1. [v0.0.10 Releases](https://github.com/conquERROR76/V-Control/releases/tag/v0.0.10) sayfasından **`V-Control-v0.0.10-Setup.exe`** kurulum dosyasını indir ve çalıştır. Kurulum dosyası dijital imzasızdır; `V-Control-v0.0.10-Setup.exe.sha256` dosyasıyla bütünlüğünü doğrulayabilirsin.
2. **Kurulum sihirbazı** `VControlSvc` ve `VControlWatchdog` arka plan servislerini otomatik olarak kurup başlatır, Başlat Menüsü / masaüstü kısayollarını oluşturur, isteğe bağlı olarak Windows başlangıcında sistem tepsisinde açılmayı ayarlar ve **Windows Uygulamalar ve Özellikler** bölümüne temiz kaldırma kaydı ekler.
3. **Kaldırmadan önce:** HP servislerini devre dışı bıraktıysan (UnbloatHP), uygulamadan **Tümünü Geri Al** seçeneğiyle servisleri geri yükle; ardından Windows **Ayarlar → Uygulamalar** üzerinden V-Control'ü kaldırabilirsin.
4. *(İsteğe bağlı taşınabilir kullanım)* Sadece **Hall testleri, Kara Kutu, Servis Raporu ve Windows araçları** için yönetici izni veya kurulu servis gerekmez; taşınabilir paketteki `vcontrol-ui.exe` doğrudan çalıştırılabilir.

## Lab — Teşhis, güç ve kişiselleştirme

**v0.0.9** sürümüyle birlikte **arka planda kalıcı gizleme (`X` = tepsiye gizle + tek seferlik bildirim)**, tüm tepsi simgelerinde ve Windows görev çubuğu Jump List'inde **tek tıkla doğrulanmış tam kapatma ("V-Control'ü kapat": fanları BIOS Auto'ya geri verip doğrular, güç/kamera araçlarını serbest bırakır, Watchdog ve Servisi kalıcı olarak durdurur)**, **yeniden başlatma ve üstüne kurulumda kapanış tercihini koruma**, **kapalı/devre dışı servisleri uygulama açılışında otomatik onarıp başlatma**, **`explorer.exe` yeniden başlatmasında tepsi simgelerini otomatik kurtarma**, **gelişmiş çökme/uyku/uyanma BIOS güvenliği** ve **anti-cheat dostu en az yetki (`PROCESS_VM_READ` kaldırıldı, PresentMon handle & VCam COM düzeltmeleri)** eklendi. **v0.0.8** sürümüyle birlikte **CPU / GPU fan görev etiketleri** (`FW #0 = CPU`, `FW #1 = GPU`), **klavye tipi seçici** (`4 Bölgeli RGB`, `Tek Bölge RGB`, `Tek Beyaz Işık`), **OMEN tuşuna özel uygulama/dosya/URL atama**, canlı tepsi için **İki Sıcaklık (`CPU + GPU`)** modu, **Windows güncelleme bildirimi** (ayarlar güncellemede tamamen korunur) ve **tek tıkla profil dosyası dışa/içe aktarma** eklendi. **v0.0.7** ile gelen 42 kayıtlı HP Victus BIOS `0x2F` fan tablosu düzeltmesi, tek tıkla Doğrula butonu ve **v0.0.6** ile gelen resmi Windows Setup kurulum sihirbazı, UAC'siz sessiz servis başlatma ve **v0.0.5** ile gelen **12 anakartlı HP Victus / OMEN veritabanı** (`boards/*.json`, tümü yerel doğrulama yapılana kadar güvenli salt-okunur), **klavye başındaki kullanıcıya göre Sol/Sağ fan yönü** (sol el = Sol Fan, sağ el = Sağ Fan + tek tıkla ters çevirme), **opsiyonel ve sessiz indirme yapmayan GitHub Releases güncelleme kontrolü** ve **atomik ayar kaydı** da dahildir. **Lab** sekmesi, HP Victus ve OMEN cihazlarda sık yaşanan sorunları teşhis etme, güç tüketimini yönetme ve günlük otomasyon kurma araçlarını tek ekranda toplar. Ayrıntılı kullanım için [Lab Rehberi](docs/LAB.md).

![V-Control v0.0.3 Lab sekmesi](docs/images/lab-v003.png)

| Kategori | Özellikler |
|---|---|
| **Teşhis & Güvenilirlik** | **Hall analiz merkezi**, **5 dakikalık kalıcı Kara Kutu** (uyku/kapanma/çökme kurtarma), **anonim HTML + otomatik PDF teknik servis raporu**, **GUI donanım doğrulama sihirbazı**, **iki aşamalı çift fan sağlık testi**, **BIOS değişiklik uyarısı**, **performans kaybı ve aylık termal trend analizi**, **donanım uyumluluk merkezi** |
| **Akıllı Güç Yönetimi** | **Uygulama/oyun (EXE) bazlı otomatik profiller**, **Pilde 60 Hz / Prizde maks. Hz**, **otomatik CPU Turbo Boost kontrolü**, **pil sağlığı & anlık W + HP ABO + adaptör yetersizliği uyarısı**, **istek üzerine RTX GPU süreç listesi**, **Gece modu**, **AC-özel 30 dk crash-safe geçici kapak koruması**, **tek tıkla sistem genelinde webcam aynalama (`V-Control Mirror`)** |
| **Kişiselleştirme & Performans** | **Sıfır enjeksiyonlu click-through oyun içi HUD** (PresentMon/RTSS gerçek FPS, RAM, °C, RPM, W), **OMEN tuşu tek/çift/uzun basış ataması**, **sıcaklığa göre RGB + klavye ışık zaman aşımı/pilde kapatma**, **salt-okunur fan eğrisi simülatörü**, **anakart doğrulamalı profil paylaşımı (JSON)** |

## Hall sensörü testleri

**Chrome testi** yerel bir sayfada 10 dakika boyunca sabit görüntü, kaydırma ve grafik çizimi arasında geçiş yapar. **Gerçek kullanım** 30 dakika boyunca kapak, ekran gücü ve uyku olaylarını izler. **Ctrl + Alt + F8** ekran ve klavye ışığının birlikte kesildiği anı zaman damgasıyla işaretler; **Lab → Hall analizi ve servis raporu** bu verileri Windows Olay Günlüğü (`Display 4101`, `Kernel-Power 41/42/107/506/507`, `EventLog 6008`, `Kernel-Processor-Power 37`) ile eşleştirir. [Hall rehberi](docs/HALL.md).

![V-Control v0.0.3 Hall ekranı](docs/images/hall-v003.png)

## Fanlar ve profiller

İki fan için bağımsız manuel RPM ve sıcaklık eğrileri, tek veya çift canlı RPM tepsi simgesi, pil ve adaptör profilleri. GPU gücü, MUX ve klavye aydınlatması modele bağlıdır. Profil seçimleri yalnızca servis donanıma başarıyla uyguladıktan sonra aktif olarak işaretlenir.

![V-Control v0.0.3 Fan eğrileri](docs/images/fans-v003.png)
![V-Control v0.0.3 Güç profilleri](docs/images/profiles-v003.png)

**Donanım sınırı** · Dahili 12 anakart profilinin tamamında (`8BD4`, `8C9C`, `8BBE`, `8C99`, `8A25`, `88EE`, `88F8`, `8A42`, `8A4F`, `8BAB`, `8BAD`, `8BC8`) yazma özellikleri kullanıcı tarafından doğrulanana kadar kilitli kalır. Doğrulama sırasında her özellik tek tek denenir, hemen geri alınır ve BIOS güncellendiğinde yeniden doğrulama istenir. Fan veya performans modu için kullandığın HP yazılımlarını destek doğrulanana kadar koru ([HP yazılım rehberi](docs/HP-BLOATWARE.md)).

## Mimari

```mermaid
flowchart LR
    UI["vcontrol-ui\nYetkisiz Rust Arayüz + Tray + HUD"]
    LAB["Lab & Analiz Motoru\nKara Kutu · Hall · Rapor · Güç Otomasyonu"]
    PIPE["ACL'li Named Pipe\n\\\\.\\pipe\\vcontrol-ipc"]
    SVC["vcontrol-service\nYetkili Windows Servisi + Verify Sihirbazı"]
    WD["vcontrol-watchdog\nBağımsız Emniyet Süreci"]
    WMI["HP WMI BIOS\nhpqBIntM & hpqBEvnt"]
    SCM["Windows SCM\nUnbloatHP + Rollback"]
    NVML["NVIDIA NVML\nGPU Sensörü & Süreçler"]
    WIN["Windows API\nOlay Günlüğü · Güç · Ekran · PDH"]
    DB["boards/*.json & verified.json\nAnakart + BIOS Kilidi"]

    UI --> LAB
    LAB --> WIN
    LAB --> NVML
    UI <--> PIPE
    PIPE <--> SVC
    SVC --> WMI
    SVC --> SCM
    SVC --> NVML
    SVC --> DB
    WD -.-> SVC
    WD -.-> WMI
    WD -.-> DB
```

- **Arayüz ve Lab Katmanı (`vcontrol-ui` + `vcontrol-vcam`):** Standart kullanıcı yetkisiyle çalışır; 12 dilli arayüz, tek/çift tepsi simgeleri, Hall testleri, 5 dakikalık Kara Kutu, anonim HTML/PDF servis raporu, oyun içi click-through HUD, boşta %0 CPU sistem genelinde webcam aynalama (`vcontrol_vcam.dll`) ve güç/ekran/uygulama otomasyonlarını yönetir.
- **Güvenli IPC Katmanı (`vcontrol-core` + Named Pipe):** Sıkı ACL politikaları ve boyut sınırlarıyla arayüz ile yetkili servis arasındaki tüm komutları ve anakart/BIOS doğrulama sözleşmesini taşır.
- **Yetkili Servis Katmanı (`vcontrol-service`):** HP WMI BIOS (`hpqBIntM` / `hpqBEvnt`), Windows SCM (UnbloatHP + geri alma), NVML telemetrisi ve iki aşamalı donanım doğrulama sihirbazını (`verify` / `verify-ui`) çalıştırır.
- **Emniyet Katmanı (`vcontrol-watchdog`):** Servis kalp atışını ve BIOS tutarlılığını izler; donma veya kopma durumunda fanları güvenli üç adımlı yöntemle BIOS Auto moduna devreder.

## Sorumluluk Reddi / Disclaimer

> [!WARNING]
> **TR — Sorumluluk Reddi:** V-Control bağımsız, açık kaynaklı bir topluluk projesidir; **HP Inc., OMEN veya Victus ile hiçbir resmi bağı veya ortaklığı yoktur.** Bu yazılım fan hızı, güç profili, BIOS/WMI arayüzleri ve Windows servisleriyle etkileşime girer ve **MIT Lisansı** kapsamında **"OLDUĞU GİBİ" (AS IS)**, herhangi bir garanti verilmeksizin sunulur. Kurulum, donanım doğrulama ve kullanım tamamen kullanıcının kendi sorumluluğundadır; geliştirici olası donanım hasarı, aşırı ısınma, sistem kararsızlığı, veri kaybı veya garanti sorunlarından sorumlu tutulamaz.
>
> **EN — Disclaimer:** V-Control is an independent, open-source community project and is **not affiliated with, endorsed by, or associated with HP Inc., OMEN, or Victus.** This software interacts with fan speeds, power profiles, BIOS/WMI interfaces, and Windows services and is provided **"AS IS"** without warranty of any kind under the [MIT License](LICENSE). Use at your own risk; the author assumes no liability for any hardware damage, thermal issues, system instability, data loss, or warranty impact.

## Derleme

Windows x64 üzerinde Rust MSVC araç zinciri ve [Inno Setup 6](https://jrsoftware.org/isinfo.php) (`ISCC.exe`) ile:

```powershell
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
powershell -ExecutionPolicy Bypass -File scripts\package.ps1
```

Paketleme betiği `dist\V-Control-v0.0.10-Setup.exe` kurulum dosyasını ve `.sha256` doğrulama özetini üretir (isteğe bağlı taşınabilir arşiv için `-IncludeZip` parametresi eklenebilir).

[Lab rehberi](docs/LAB.md) · [Hall rehberi](docs/HALL.md) · [HP yazılımları](docs/HP-BLOATWARE.md) · [Servis ayrıntıları](docs/SERVICE.md) · [MIT lisansı](LICENSE)
