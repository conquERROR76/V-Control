# Hall tanısı · v0.0.1

## Ekran ve klavye ışığı birlikte gidip geliyorsa

1. Çalışmanı kaydet. Bilgisayarı sert bir zemine koy. Kapağı açık ve sabit tut. Telefon, mıknatıslı kılıf ve saat kayışı gibi olası etkenleri kasadan uzaklaştır. Windows'un uyku ve kapak ayarlarını değiştirme.
2. **Hall → Chrome testi** ile başla. Chrome yeni bir pencerede yerel bir sayfa açar. Sekmeyi önde tut. Her dakika 15’er saniye sabit görüntü, kaydırma, Canvas çizimi ve birleşik yük uygulanır. On dakika sonunda sayfa durur. Bu sayfa Chrome'un kullandığı grafik yolunu zorlar. Donanım hızlandırmasının etkin olduğunu varsaymaz.
3. V-Control bu sırada 30 dakika izler. Sayfayı kapatıp kalan sürede sorunun çıktığı gerçek sekmeleri kullanabilirsin. Doğrudan kendi iş akışını izlemek için **Gerçek kullanım → Başlat** seç. Chrome bulunamazsa izleme yine çalışır. Windows ekran zaman aşımı normal bir kapanma üretebilir. Test boyunca bilgisayarı kullan.
4. Işıklar kesilip döndüğünde **Ctrl + Alt + F8** ile gözlemini işaretle. Kısayol başka uygulamadaysa uyarı görünür. Bu işaret, tuşa bastığın anı kaydeder. Klavye aydınlatması doğrudan ölçülmez. Windows bir olayı bildirmese de gözlemin günlükte kalır.
5. **Durdur** ile izlemeyi, Chrome sekmesindeki **Durdur** ile görüntü testini bitir. Bunlar bağımsız çalışır. **Günlükleri aç** düğmesi sayfanın altındadır.

## Nasıl yorumlanır?

- Kapak fiziksel olarak açıkken tekrar tekrar `lid_closed` ve `lid_open` görülmesi kapak algılama hattını incelemek için önemli bir bulgudur. ±5 s sayacı, kapanmanın beş saniye öncesinde veya sonrasında ekranın kapanması ya da uyku bildirimiyle eşleşen olayları gösterir. Bu süre uygulamanın inceleme aralığıdır.
- Yalnız ekran kapanıyorsa güç zaman aşımı, ekran sürücüsü ve tarayıcı görüntüleme yolu da incelenmelidir. Windows ekranın fiziksel durumunu her an göremeyebilir. Sinyal yoksa, sensör sökülmüşse veya sorun tekrarlanmadıysa sonuç belirsizdir.
- İlk kapak bildirimi başlangıç durumudur. Tekrarlanan aynı bildirim sayacı artırmaz. Uyku sırasında ölçüm yapılamaz. Uyanınca günlüğün zaman damgaları arasındaki boşluğu kontrol et.
- Kapanma, aşırı ısınma veya kararsızlık görürsen testi bitir. Sensörü sökmek gerekmez. Kapak devresi, kablo ve sensör ayrımı için teknik servis gerekir.

## Diğer testler

**Değişken yük** 10 dakika boyunca her dakika 10 sn dinlenme, 15 sn tek iş parçacığı, 20 sn en çok dört, 10 sn en çok iki iş parçacığı ve 5 sn dinlenme uygular. İş parçacığı sayısı mantıksal işlemci sayısına göre sınırlanır. Kapak kapanması veya uyku bildirimi yapay yükü durdurur. İzleme kalan sürede devam eder. Tepsiye gizlemek bu testi durdurmaz.

**CPU GHz** 5 sn boşta ve 15 sn tek iş parçacığı yükünde örnek toplar. Aynı adaptör ve güç profilinde tekrarla. Windows PDH toplam işlemci performansı oranı ve nominal hızdan üretilen tahmindir. Sayaç açılamazsa Windows güç bilgisinin en yüksek çekirdek değeri kullanılır. Sabit değer, güç kısıtlaması veya sensör etkisi kanıtı sayılmaz. Test tepsiye gizlenince durur. Servisten sıcaklık alınabiliyorsa 90 °C CPU veya 84 °C GPU değerinde yapay CPU yükü durur. Sıcaklık verisi her bilgisayarda yoktur. Bu eşikler Chrome sekmesini yönetmez.

## Gizlilik ve günlük

`%LOCALAPPDATA%\V-Control\Hall` içinde her çalıştırma için ayrı CSV oluşur. Chrome testi ayrıca yerel HTML oluşturur. V-Control ziyaret edilen siteleri, pencere adlarını, ekran içeriğini veya yazılan metni toplamaz. Günlükler GitHub'a yüklenmez.

- `unix_ms` UTC zaman damgası, `elapsed_ms` başlangıçtan itibaren milisaniye.
- `lid_open` için 1 açık, 0 kapalı. `display` için 0 kapalı, 1 açık, 2 kısık. `power` için 0 adaptör, 1 pil, 2 kısa süreli kaynak. Boş alan veri yok demektir.
- `user_blackout` elle işaret, `display` ekran bildirimi, `suspend` uyku, `resume` uyanma. `start_pdh` tahmini frekansı, `start_power_info` yedek kaynağı belirtir. `threads` yalnız V-Control CPU yüküdür.
- Windows güç olayları için [Microsoft belgeleri](https://learn.microsoft.com/en-us/windows/win32/power/power-setting-guids) ve [kayıt yöntemi](https://learn.microsoft.com/en-us/windows/win32/power/registering-for-power-events). [HP topluluğunda benzer bir kullanıcı bildirimi](https://h30434.www3.hp.com/t5/Notebook-Hardware-and-Upgrade-Questions/HP-Victus-16-Hall-Sensor-Issue/td-p/9594944) bulunuyor. Bu bildirim tüm modeller için arıza doğrulaması sağlamaz.
