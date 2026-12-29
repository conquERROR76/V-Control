# HP laptop ilk kurulum: ne silinmeli, ne kalmalı

Referans cihaz: HP Victus 16-s0xxx (8BD4). Başka modellerde liste değişebilir.
Silmeden önce geri yükleme noktası oluştur. İş/okul bilgisayarında HP Wolf/Sure yazılımları için önce BT'ye sor.

## Kurma / sil

| Program | Neden | Kayıp |
|---|---|---|
| HP Insights / HP Touchpoint Analytics | Telemetri | Beklenmez |
| McAfee (veya başka deneme antivirüsü) | Deneme sürümü; Windows Defender yeterli | Yok |
| HP JumpStart / HP Documentation / Booking, ExpressVPN, Dropbox gibi promosyonlar | Tanıtım | Yok |
| HP Wolf Security, HP Sure Click, Sure Sense | Kurumsal güvenlik katmanı; ev kullanımında gereksiz | Kurumsal politika yoksa yok |
| HP QuickDrop | Telefonla dosya aktarımı | Yalnız bu özellik |
| HP Smart | Sadece HP yazıcı için | HP yazıcın yoksa yok |
| HP Audio Switch | Ses çıkışı seçici; Windows aynı işi yapar | Açılır pencere gider |

## Kullanmıyorsan sil

| Program | Silersen |
|---|---|
| OMEN Gaming Hub (+ OMEN Light Studio) | Performans modu, fan ve klavye ışığı ayarı gider. V-Control doğrulanmış kart olmadan fan/mod yazamaz; `8BD4` henüz doğrulanmadı. |
| HP Support Assistant | Sürücü/BIOS güncellemelerini HP destek sayfasından elle alırsın. HP kendi rehberinde bunu tutmanı öneriyor. |
| myHP | Garanti ve cihaz bilgisi paneli |

## Silme

- AMD chipset / PMF, NVIDIA sürücüsü, Intel DTT
- Ses, Wi-Fi/Bluetooth, touchpad sürücüleri
- HP Hotkey Support / System Event Utility (varsa): parlaklık, ses ve Fn tuşları
- BIOS güncellemesi (Windows Update veya HP destek sayfasından kur)
- `hpatchmon` ve `shpamsvc`: adında "hp" var ama Windows servisi

## Servisler (program listesinde görünmez)

| Servis | Öneri |
|---|---|
| `HpTouchpointAnalyticsService` | Kapat |
| `HPDiagsCap` | Kapat |
| `HPNetworkCap` | OMEN Network Booster kullanmıyorsan kapat |
| `HPAppHelperCap`, `HPSysInfoCap` | HP Support Assistant / OMEN Gaming Hub yoksa kapat |
| `HPOmenCap` | OMEN Gaming Hub yoksa kapat |

Bu servisler DriverStore'daki HP "cap" bileşenlerinden gelir; Windows Update onları geri getirebilir.

## Not

Tablodaki "kayıp" sütunu ürünlerin bilinen işlevine dayanır; her biri bu cihazda silinip denenmedi.
