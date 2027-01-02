# V-Control — UnbloatHP · Proje Şartnamesi (PROJECT_SPEC)

> **Proje Adı:** V-Control  
> **Slogan:** UnbloatHP  
> **Durum:** Faz 0 — Mimari & Donanım Doğrulaması Tamamlandı (Kodlamaya Hazır)  
> **Dil & Teknoloji:** Rust (Native Windows — sıfır Electron/WebView2, sıfır özel kernel sürücüsü)  
> **Hedef Bellek Tüketimi:** ~10–15 MB RAM (sistem tepsisinde ~4–8 MB)

---

## 1. Amaç ve Vizyon

HP OMEN, Victus ve diğer HP dizüstü bilgisayar kullanıcılarını **300–450+ MB RAM tüketen** ağır HP OMEN Gaming Hub (OGH) ve arka plan telemetri/yardımcı servislerinden **güvenle, tek tıkla ve geri alınabilir şekilde** kurtarmak; aynı zamanda sürücüsüz (**WMI-only + NVML**) ve failsafe korumalı donanım yönetimi sunmak ("HP'nin G-Helper'ı").

### Neden `omen-rs` / `OmenCore` / `OmenMon` Yerine V-Control?
| Özellik | OmenMon | OmenCore | `omen-rs` | **V-Control (Hedef)** |
|---|---|---|---|---|
| Teknoloji & RAM | C# (~15–30 MB) | C#/.NET (~100 MB) | Rust (~24 MB) | **Rust (~10–15 MB)** |
| Kernel Sürücüsü | WinRing0 (Defender bloklu) | WMI + ops. PawnIO | Sürücüsüz (WMI) | **%100 Sürücüsüz (WMI + NVML)** |
| Anti-Cheat (Vanguard / EAC) | Riskli | PawnIO'da belirsiz | Uyumlu | **En güvenli (Sürücüsüz)** |
| HP Servis Temizleyici + Rollback | Yok | Kısmi | Yok (sadece process kill) | **Evrensel, tek tıkla + Rollback + RAM sayacı** |
| OMEN Tuşu Devralma (`hpqBEvnt`) | Var | Var | Yok | **Var (dar filtreli WMI dinleyici)** |
| Anakart Veritabanı (`BoardID`) | Kısmi | Var | Yok (tek kart `8C9C`) | **JSON izin listesi + bilinmeyende Salt-Okunur** |
| Yetki İzolasyonu | Tek süreç (Admin) | Servis + UI | Tek süreç (Admin) | **Yetkisiz UI ↔ ACL'li Named Pipe ↔ Yetkili Servis + Watchdog** |
| Marka & Dil | EN | EN | EN/TR | **bykyo paleti, TR (varsayılan) + EN** |

---

## 2. Doğrulanmış Referans Donanım (2026-12-29 Salt-Okunur Test)

- **Cihaz:** HP Victus by HP Gaming Laptop `16-s0xxx`
- **Anakart (`BoardID`):** `8BD4` (Rev `79.57`)
- **BIOS:** `F.32` (01.04.2026)
- **CPU / GPU:** AMD Ryzen 7 7840HS / NVIDIA GeForce RTX 4060 Laptop GPU
- **Kurulu Anti-Cheat:** Riot Vanguard (`vgc`) + Easy Anti-Cheat (EAC)
- **Doğrulanan WMI Sınıfları (`root\wmi`):**
  - `hpqBIntM` (BIOS komut arayüzü — Admin/SYSTEM yetkisi zorunlu)
  - `hpqBEvnt` (`EventID: UInt32`, `EventData: UInt32` — OMEN tuşu: `EventID=29, EventData=8613`)
  - `hpqBDataIn`, `hpqBDataOut0 / 4 / 128 / 1024 / 4096`
- **GPU Sensörü (`nvml.dll` / `nvidia-smi`):** Standart yetkide bile anlık sıcaklık (`°C`) ve güç (`W`) okunuyor.
- **Mevcut Aktif HP Servisleri (6 adet `Running / Automatic`, toplam ~319 MB RAM):**
  - `HPOmenCap`
  - `HpTouchpointAnalyticsService`
  - `HPAppHelperCap`
  - `HPDiagsCap`
  - `HPNetworkCap`
  - `HPSysInfoCap`
- **Kritik Güvenlik Notu:** `hpatchmon` ve `shpamsvc` isimlerinde `hp` geçse de **Windows sistem servisleridir**. V-Control asla wildcard/regex ile servis kapatmaz; yalnızca **doğrulanmış servis whitelist'i + HP dijital imza / binary yolu doğrulaması** kullanır.

---

## 3. Ürün Katmanları

### Katman 1 — Evrensel HP Servis Yöneticisi (**UnbloatHP** — Her HP Laptopta Çalışır)
- Doğrulanmış HP bloatware/telemetri servislerini listeler, her birinin RAM tüketimini ve kapatılmasının etkisini açıkça gösterir.
- **Asla dokunulmayacaklar:** AMD Chipset/PMF, Intel DTT, ACPI, ses/ağ/ekran sürücüleri, Windows çekirdek servisleri.
- Silme yerine güvenli **`Disabled`** geçişi + öncesinde otomatik **Snapshot (yedek)** + **Tek Tıkla Rollback**.
- Canlı **"Kazanılan RAM (MB)"** göstergesi.

### Katman 2 — Sürücüsüz Donanım Kontrolü (WMI-Only + NVML)
- **OMEN Tuşu Devralma:** `root\wmi` üzerinde `SELECT * FROM hpqBEvnt WHERE EventID = 29 AND EventData = 8613` ile V-Control penceresini açma/gizleme.
- **Anakart Veritabanı (`boards/*.json`):**
  - Doğrulanmış `BoardID + BIOS` çiftlerinde: Auto / Performance / Max Fan, RPM okuma, NVML GPU izleme.
  - Bilinmeyen anakartlarda: Otomatik **Salt-Okunur (Güvenli Mod)** + tek tıkla **"Cihazımı Raporla"** (GitHub Issues için anonim `--probe` WMI dökümü oluşturur).
- **WMI Güvenli El Devri (`omen-rs` dersleri):**
  - `MaxFan -> Auto` geçişinde asla doğrudan `0x2E {0, 0}` gönderilmez (0 RPM kilitlenme riski). 3 adımlı güvenli BIOS Auto handback uygulanır.
  - Bilinen `8BD4` firmware anomalileri (fanın 15–20 sn sonra düşmesi / 0 RPM'de kalması) için yazma sonrası **gerçek RPM doğrulaması** yapılır.

### Katman 3 — Termal Güvenlik ve Failsafe (Zorunlu)
1. **Yetki Ayrımı:** Yetkisiz Rust UI ↔ ACL'li Named Pipe (`\\.\pipe\vcontrol-ipc`) ↔ Yetkili Windows Servisi (`VControlSvc`, `LocalSystem`). Servis ham WMI komutu kabul etmez; yalnızca sınırları denetlenen komutlar (`GetTelemetry`, `SetMode`, `RestoreAuto`, `ManageService`, `RollbackServices`, `RunProbe`) kabul eder.
2. **Ayrı Watchdog Süreci (`vcontrol-watchdog`):** Ana servis çökerse veya yanıt vermezse BIOS Auto modunu zorla geri yükler.
3. **EC Keep-Alive & `ThermalGuard`:** Manuel/Max modda EC 120 sn watchdog yenilemesi; sensör donarsa, kaybolursa veya fan stall tespit edilirse acil Max → ardından BIOS Auto'ya dönüş.
4. **Sistem Olayları:** Uyku, uyanma, güç kaynağı değişimi (AC/Batarya) ve `WM_ENDSESSION` (kapanış/oturum kapatma) olaylarında otomatik durum senkronizasyonu ve BIOS Auto handback.
5. **MVP Sınırı:** İlk sürümde 0 RPM fan durdurma, doğrudan EC yazma, undervolt ve kernel sürücüsü **yoktur**.

---

## 4. Zorunlu Standartlar (bykyo)

- **Tema & Renk Paleti:** `#0D0D0F` (koyu zemin), `#18181D` (kart yüzeyi), `#F5F5F7` (kırık beyaz metin), `#FFDD00` (bykyo vurgu sarısı).
- **Çift Dil:** Varsayılan **Türkçe (TR)**, eksiksiz **İngilizce (EN)** dil desteği ve anlık dil değiştirici (`i18n`).
- **Zorunlu Butonlar:** Uygulama içinde görünür **Buy Me a Coffee** (`https://buymeacoffee.com/bykyo`) ve **GitHub Öneri / Geri Bildirim (Issues)** butonu.
- **GitHub Vitrini:** Gerçek çalışan uygulama ekran görüntüleri (sahte UI mockup yok), Mermaid `flowchart LR` mimari diyagramı, 16:9 bykyo banner.

---

## 5. Geliştirme Fazları

- **Faz 1 — İskelet & Salt-Okunur Probe:** Cargo workspace kurulumu (`core`, `service`, `watchdog`, `ui`), `8BD4` üzerinde yükseltilmiş (Admin) `--probe` ile `0x2D`, `0x2F`, `0x28`, `0x23` baytlarının gerçek doğrulaması.
- **Faz 2 — Evrensel UnbloatHP Servis Yöneticisi:** Whitelist + dijital imza doğrulamalı HP servis tarayıcı, Snapshot/Rollback motoru, RAM kazanım ölçümü.
- **Faz 3 — WMI Kontrol + OMEN Tuşu + Watchdog:** `VControlSvc` Windows servisi, ACL'li Named Pipe IPC, `hpqBEvnt` OMEN tuşu dinleyici, Auto/Performance/Max + 3 adımlı Auto handback + `ThermalGuard`.
- **Faz 4 — Native Rust UI (bykyo) & Paketleme:** Ultra hafif native arayüz (`Win32 + Direct2D` veya `Slint`/`egui` değerlendirmesi), sistem tepsisi, TR+EN, Buy Me a Coffee + GitHub Issues, "Cihazımı Raporla" akışı, tek kurulum/portable paket.
