# V-Control — Teknik Mimari (ARCHITECTURE)

## 1. Sistem Diyagramı

```mermaid
flowchart LR
    UI["vcontrol-ui\nYetkisiz Rust Arayüz + Tray\n(~10-15 MB RAM)"]
    PIPE["ACL'li Named Pipe\n\\\\.\\pipe\\vcontrol-ipc\n(Sadece İzinli Komutlar)"]
    SVC["vcontrol-service\nYetkili Windows Servisi\n(LocalSystem)"]
    WD["vcontrol-watchdog\nBağımsız Emniyet Süreci"]
    WMI["HP WMI BIOS\nroot\\wmi:hpqBIntM\n& hpqBEvnt (OMEN Tuşu)"]
    SCM["Windows Service Manager\n(UnbloatHP + Snapshot/Rollback)"]
    NVML["NVIDIA NVML\n(nvml.dll - GPU Sensörü)"]
    DB["boards/*.json\nDoğrulanmış Anakart Veritabanı"]

    UI <--> PIPE
    PIPE <--> SVC
    SVC --> WMI
    SVC --> SCM
    SVC --> NVML
    SVC --> DB
    WD -.->|Heartbeat / Çökme Tespiti| SVC
    WD -.->|Acil BIOS Auto Handback| WMI
```

---

## 2. Cargo Workspace Yapısı (Planlanan)

```text
V-Control\
├── Cargo.toml                  # Workspace root
├── PROJECT_SPEC.md             # Ana şartname & doğrulama kayıtları
├── ARCHITECTURE.md             # Bu dosya
├── README.md                   # GitHub vitrin dokümanı
├── boards/
│   └── 8BD4.json               # Doğrulanmış / test edilecek anakart profilleri
├── crates/
│   ├── vcontrol-core/          # Paylaşılan modeller, IPC protokolü, BoardDB, i18n, whitelist
│   ├── vcontrol-service/       # Windows servisi: WMI BIOS, hpqBEvnt, NVML, UnbloatHP SCM, ThermalGuard
│   ├── vcontrol-watchdog/      # Ayrı süreç: heartbeat izleme & acil BIOS Auto geri yükleme
│   └── vcontrol-ui/            # Yetkisiz masaüstü arayüzü + sistem tepsisi (bykyo tema, TR/EN)
└── docs/
    └── images/                 # Sadece gerçek uygulama ekran görüntüleri + 16:9 banner
```

---

## 3. Güvenlik Sınırları (IPC Sözleşmesi)

`vcontrol-ui` hiçbir zaman yönetici yetkisiyle çalışmaz. `vcontrol-service` yalnızca şu sınırlı ve doğrulanmış JSON-RPC / bincode komutlarını kabul eder:

| Komut | Yetki / Doğrulama | Açıklama |
|---|---|---|
| `GetStatus` | Salt-okunur | BoardID, BIOS, mod, fan RPM, GPU °C/W, servis RAM özeti |
| `RunProbe` | Salt-okunur | Anonim donanım & WMI yetenek raporu (GitHub Issue şablonu) |
| `SetThermalMode(Auto \| Performance \| Max)` | `BoardDB.write_verified == true` | Yalnızca doğrulanmış kartta çalışır; sonrası RPM doğrular |
| `RestoreAuto` | Her zaman izinli | 3 adımlı güvenli BIOS Auto handback (`0x2E {0,0}` yasak) |
| `SetHpServiceState(name, Disabled \| Restore)` | Yalnızca `HP_SERVICE_WHITELIST` | Snapshot almadan değişiklik yapmaz; Windows servislerini reddeder |
| `RollbackAllServices` | Her zaman izinli | Son snapshot'taki orijinal başlangıç tiplerini geri yükler |

---

## 4. `hpqBIntM` WMI Güvenlik Kuralları

- **Zaman Aşımı Koruması:** BIOS WMI çağrıları ana olay döngüsünü kilitlememesi için ayrı bir işçi iş parçacığında/sürecinde zaman aşımıyla çalışır.
- **3 Adımlı `Max -> Auto` El Devri:**
  1. Max Fan kapat (`0x27 {0}`)
  2. Güvenli hava akışı tavanı / kısa bekleme
  3. BIOS otomatik kontrolünü geri ver (`0x1A {fanControlByBios = 1}`)
- **Kapanış / Uyku:** `PBT_APMSUSPEND`, `PBT_APMRESUMEAUTOMATIC` ve `SERVICE_CONTROL_PRESHUTDOWN` olaylarında BIOS durumu güvenli şekilde senkronize edilir.
