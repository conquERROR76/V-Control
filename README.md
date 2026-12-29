![V-Control · bykyo](docs/images/banner.svg)

# V-Control.

HP Victus ve OMEN için Türkçe, İngilizce, Almanca, Rusça ve Arapça Windows kontrol paneli. Fanları ve güç profillerini yönetir, kapak ve ekran olaylarını izler. Özel bir çekirdek sürücüsü kurmaz.

**[v0.0.1 indir](https://github.com/conquERROR76/V-Control/releases/tag/v0.0.1)** · [Hall rehberi](docs/HALL.md) · [HP yazılımları](docs/HP-BLOATWARE.md) · [Geri bildirim](https://github.com/conquERROR76/V-Control/issues) · [Buy Me a Coffee](https://buymeacoffee.com/bykyo)

## Hızlı başlangıç

1. Releases bölümünden **V-Control-v0.0.1-windows-x64.zip** dosyasını indir ve yeni bir klasöre çıkar. Paket dijital imzasızdır. SHA-256 değerini sürümdeki dosyayla karşılaştırabilirsin.
2. **Hall testleri için** doğrudan `vcontrol-ui.exe` açıp **Hall** sekmesine geç. Bu testler yönetici izni veya kurulu V-Control servisi istemez.
3. **Donanım ve HP servisleri için** `kur.cmd` dosyasını çalıştır ve yönetici iznini onayla. Uygulamayı Başlat menüsünden aç. Kaldırmadan önce HP servislerini **Tümünü Geri Al** ile geri yükle, ardından `kaldir.cmd` çalıştır.

## Ekran ve klavye ışığı birlikte kesildiğinde

**Chrome testi** yerel bir sayfada 10 dakika boyunca sabit görüntü, kaydırma ve çizim arasında geçiş yapar. **Gerçek kullanım** 30 dakika boyunca kapak, ekran gücü ve uyku olaylarını izler. **Ctrl + Alt + F8** gözlemini zaman damgasıyla işaretler. **Değişken yük** ve **CPU GHz** ayrı testlerdir. [Sonuçları yorumla](docs/HALL.md).

![Hall ekranı · Servis kurulmadan doğrudan çalıştırılan uygulama](docs/images/hall-v001.png)

## Fanlar ve profiller

İki fan için bağımsız RPM hedefleri ve sıcaklık eğrileri, tek veya çift tepsi simgesi, pil ve adaptör profilleri. GPU gücü, MUX ve klavye aydınlatması modele bağlıdır. Aşağıdaki görüntüler çalışan uygulamanın demo modundan alınmıştır.

![Fan eğrileri](docs/images/fans-v001.png)
![Güç profilleri](docs/images/profiles-v001.png)

**Donanım sınırı** · 8BD4 / F.32 üzerinde yazma doğrulanmadı. Doğrulanmamış işlevler kilitli kalır. `--probe` salt okunur rapor üretir. Yönetici `verify` komutu donanım ayarlarını değiştirebilir ve Hall testi için gerekmez. Fan veya performans modu için kullandığın HP uygulamalarını destek doğrulanana kadar koru.

## Mimari

```mermaid
flowchart LR
    UI["vcontrol-ui\nYetkisiz Rust Arayüz + Tray"]
    PIPE["ACL'li Named Pipe\n\\\\.\\pipe\\vcontrol-ipc"]
    SVC["vcontrol-service\nYetkili Windows Servisi"]
    WD["vcontrol-watchdog\nEmniyet Süreci"]
    WMI["HP WMI BIOS\nhpqBIntM & hpqBEvnt"]
    SCM["Windows SCM\nUnbloatHP + Rollback"]
    NVML["NVIDIA NVML\nGPU Sensörü"]
    DB["boards/*.json\nAnakart Veritabanı"]

    UI --> HALL["Yerel Hall testleri · Windows güç bildirimleri ve PDH"]
    UI <--> PIPE
    PIPE <--> SVC
    SVC --> WMI
    SVC --> SCM
    SVC --> NVML
    SVC --> DB
    WD -.-> SVC
    WD -.-> WMI
```

## Derleme

Windows x64 üzerinde Rust MSVC araç zinciriyle `cargo test --workspace --locked` ve `cargo clippy --workspace --all-targets -- -D warnings` çalıştır. `scripts\package.ps1` dağıtım klasörünü ve ZIP paketini oluşturur.

[Servis ayrıntıları](docs/SERVICE.md) · [MIT lisansı](LICENSE)
