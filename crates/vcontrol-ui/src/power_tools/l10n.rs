//! 5-language localization (TR, EN, DE, RU, AR) for `power_tools` popups, reports, and overlay.

use crate::i18n::Lang;

pub fn pick(lang: Lang, t: [&'static str; 5]) -> &'static str {
    lang.pick(t)
}

pub fn battery_report_title(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "V-Control — Pil ve Adaptör Raporu",
            "V-Control — Battery & Adapter Report",
            "V-Control — Akku- und Netzteilbericht",
            "V-Control — Отчёт о батарее и адаптере",
            "V-Control — تقرير البطارية والمحول",
        ],
    )
}

pub fn battery_none(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Sistemde okunabilir bir pil bulunamadı (masaüstü veya pil takılı değil).",
            "No readable battery detected (desktop system or no battery installed).",
            "Kein lesbarer Akku erkannt (Desktop-System oder kein Akku installiert).",
            "Читаемая батарея не обнаружена (настольный ПК или батарея не установлена).",
            "لم يتم العثور على بطارية قابلة للقراءة (جهاز مكتبي أو لا توجد بطارية).",
        ],
    )
}

pub fn lbl_power_source(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Güç Kaynağı",
            "Power Source",
            "Stromquelle",
            "Источник питания",
            "مصدر الطاقة",
        ],
    )
}

pub fn val_ac(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Prizde (AC)",
            "AC Adapter",
            "Netzteil (AC)",
            "Сеть (AC)",
            "متصل بالكهرباء (AC)",
        ],
    )
}

pub fn val_battery(lang: Lang) -> &'static str {
    pick(lang, ["Pilde", "Battery", "Akku", "От батареи", "البطارية"])
}

pub fn val_unknown(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Bilinmiyor",
            "Unknown",
            "Unbekannt",
            "Неизвестно",
            "غير معروف",
        ],
    )
}

pub fn lbl_charge_level(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Şarj Seviyesi",
            "Charge Level",
            "Ladestand",
            "Уровень заряда",
            "مستوى الشحن",
        ],
    )
}

pub fn lbl_health(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Pil Sağlığı",
            "Battery Health",
            "Akkuzustand",
            "Здоровье батареи",
            "صحة البطارية",
        ],
    )
}

pub fn lbl_cycles(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Döngü Sayısı",
            "Cycle Count",
            "Ladezyklen",
            "Число циклов",
            "عدد الدورات",
        ],
    )
}

pub fn lbl_capacity(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Kapasite (Dolu / Tasarım)",
            "Capacity (Full / Design)",
            "Kapazität (Voll / Design)",
            "Ёмкость (полная / проектная)",
            "السعة (الكاملة / التصميمية)",
        ],
    )
}

pub fn lbl_remaining(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Kalan Enerji",
            "Remaining Energy",
            "Restenergie",
            "Остаток энергии",
            "الطاقة المتبقية",
        ],
    )
}

pub fn lbl_power_rate(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Şarj / Deşarj Gücü",
            "Charge / Discharge Power",
            "Lade-/Entladeleistung",
            "Мощность заряда/разряда",
            "قدرة الشحن / التفريغ",
        ],
    )
}

pub fn state_charging(lang: Lang) -> &'static str {
    pick(
        lang,
        ["Şarj oluyor", "Charging", "Lädt", "Заряжается", "قيد الشحن"],
    )
}

pub fn state_discharging(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Deşarj oluyor",
            "Discharging",
            "Entlädt",
            "Разряжается",
            "قيد التفريغ",
        ],
    )
}

pub fn state_idle(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Dengede / Dolu",
            "Idle / Full",
            "Ruhend / Voll",
            "Ожидание / Полная",
            "خامل / ممتلئ",
        ],
    )
}

pub fn lbl_voltage(lang: Lang) -> &'static str {
    pick(
        lang,
        ["Gerilim", "Voltage", "Spannung", "Напряжение", "الجهد"],
    )
}

pub fn lbl_chemistry(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Kimya / Ad",
            "Chemistry / Name",
            "Chemie / Name",
            "Химия / Имя",
            "الكيمياء / الاسم",
        ],
    )
}

pub fn lbl_hp_abo(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "HP Adaptive Battery Optimizer",
            "HP Adaptive Battery Optimizer",
            "HP Adaptive Battery Optimizer",
            "HP Adaptive Battery Optimizer",
            "HP Adaptive Battery Optimizer",
        ],
    )
}

pub fn abo_unsupported(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Desteklenmiyor veya BIOS WMI okunamadı",
            "Not supported or BIOS WMI unavailable",
            "Nicht unterstützt oder BIOS-WMI nicht verfügbar",
            "Не поддерживается или BIOS WMI недоступен",
            "غير مدعوم أو BIOS WMI غير متاح",
        ],
    )
}

pub fn abo_enabled(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Etkin (BIOS)",
            "Enabled (BIOS)",
            "Aktiviert (BIOS)",
            "Включён (BIOS)",
            "مفعّل (BIOS)",
        ],
    )
}

pub fn abo_disabled(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Devre Dışı (BIOS)",
            "Disabled (BIOS)",
            "Deaktiviert (BIOS)",
            "Отключён (BIOS)",
            "معطّل (BIOS)",
        ],
    )
}

pub fn ac_drain_title(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "V-Control — Adaptörde Pil Azalması Uyarısı",
            "V-Control — Battery Drain on AC Warning",
            "V-Control — Warnung: Akkuentladung am Netzteil",
            "V-Control — Предупреждение: разряд батареи от сети",
            "V-Control — تحذير: استنزاف البطارية أثناء الشحن",
        ],
    )
}

pub fn ac_drain_body(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "UYARI: Cihaz prize (AC) bağlı olmasına rağmen pil deşarj oluyor!\n\nAdaptör gücü yüksek yükte yetersiz kalıyor olabilir (hibrit güç çekimi), kablo/adaptör gevşek olabilir veya düşük watt'lı USB-C şarj cihazı takılı olabilir.",
            "WARNING: Battery is draining while connected to AC power!\n\nThe AC adapter may be undersized for current load (hybrid power draw), loosely connected, or a lower-wattage USB-C charger may be attached.",
            "WARNUNG: Der Akku entlädt sich trotz angeschlossenem Netzteil!\n\nDas Netzteil könnte unter hoher Last zu schwach sein (Hybrid-Entladung), locker sitzen oder ein USB-C-Ladegerät mit geringerer Leistung sein.",
            "ВНИМАНИЕ: Батарея разряжается, несмотря на подключение к сети (AC)!\n\nМощности адаптера может не хватать под высокой нагрузкой, разъём может быть ослаблен или подключена маломощная USB-C зарядка.",
            "تحذير: البطارية تفرغ رغم توصيل الجهاز بالكهرباء (AC)!\n\nقد تكون قدرة المحول غير كافية للحمل الحالي أو الكابل غير محكم أو يتم استخدام شاحن USB-C بقدرة منخفضة.",
        ],
    )
}

pub fn ac_drain_status_warn(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "UYARI: Adaptörde pil azalması tespit edildi!",
            "WARNING: Battery drain detected on AC power!",
            "WARNUNG: Akkuentladung am Netzteil erkannt!",
            "ВНИМАНИЕ: Обнаружен разряд батареи от сети!",
            "تحذير: تم اكتشاف استنزاف للبطارية على الكهرباء!",
        ],
    )
}

pub fn ac_drain_status_ok(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Adaptör durumu normal (AC üzerinde pil azalması yok).",
            "Adapter status normal (no battery drain on AC).",
            "Netzteilstatus normal (keine Akkuentladung am Netzteil).",
            "Адаптер в норме (разряда от сети нет).",
            "حالة المحول طبيعية (لا يوجد استنزاف على الكهرباء).",
        ],
    )
}

pub fn gpu_procs_title(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "V-Control — RTX GPU Kullanan Süreçler",
            "V-Control — Processes Using RTX GPU",
            "V-Control — Prozesse mit RTX-GPU-Nutzung",
            "V-Control — Процессы, использующие RTX GPU",
            "V-Control — العمليات المستخدمة لبطاقة RTX GPU",
        ],
    )
}

pub fn gpu_procs_unavailable(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "NVML (nvml.dll) yüklenemedi veya NVIDIA RTX GPU bulunamadı.\nBu sorgu yalnızca kullanıcı isteğiyle çalıştırılır.",
            "Could not load NVML (nvml.dll) or no NVIDIA RTX GPU was detected.\nThis query runs strictly on user demand.",
            "NVML (nvml.dll) konnte nicht geladen werden oder keine NVIDIA RTX-GPU gefunden.\nDiese Abfrage erfolgt nur auf Benutzeranforderung.",
            "Не удалось загрузить NVML (nvml.dll) или NVIDIA RTX GPU не найдена.\nЭтот запрос выполняется только по запросу пользователя.",
            "تعذر تحميل NVML (nvml.dll) أو لم يتم العثور على بطاقة NVIDIA RTX.\nيتم تشغيل هذا الاستعلام عند طلب المستخدم فقط.",
        ],
    )
}

pub fn gpu_procs_empty(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Şu anda harici NVIDIA GPU'yu kullanan aktif süreç yok (GPU uyku/boşta modunda olabilir).",
            "No active processes are currently using the discrete NVIDIA GPU (GPU may be idle/sleeping).",
            "Derzeit nutzen keine aktiven Prozesse die dedizierte NVIDIA-GPU (GPU evtl. im Ruhemodus).",
            "Сейчас нет активных процессов на дискретной NVIDIA GPU (GPU может быть в режиме сна).",
            "لا توجد عمليات نشطة تستخدم بطاقة NVIDIA المنفصلة حاليًا (قد تكون في وضع السكون).",
        ],
    )
}

pub fn gpu_procs_header_gpu(lang: Lang) -> &'static str {
    pick(lang, ["GPU", "GPU", "GPU", "GPU", "GPU"])
}

pub fn gpu_procs_header_pstate(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Güç Durumu",
            "Power State",
            "Leistungszustand",
            "Состояние питания",
            "حالة الطاقة",
        ],
    )
}

pub fn gpu_procs_on_demand_note(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Not: Arka planda otomatik sorgulanmaz; uyuyan dGPU gereksiz yere uyandırılmaz.",
            "Note: Not polled in the background so a sleeping dGPU is never woken unnecessarily.",
            "Hinweis: Wird nicht im Hintergrund abgefragt, um eine schlafende dGPU nicht zu wecken.",
            "Примечание: Не опрашивается в фоне, чтобы не будить спящую dGPU.",
            "ملاحظة: لا يتم الاستعلام في الخلفية لتجنب إيقاظ dGPU أثناء السكون.",
        ],
    )
}

pub fn demo_note(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "[DEMO MODU — Simüle edilmiş veri; gerçek sistem ayarı değiştirilmez]",
            "[DEMO MODE — Simulated data; no real system settings are modified]",
            "[DEMO-MODUS — Simulierte Daten; keine echten Systemeinstellungen geändert]",
            "[ДЕМО-РЕЖИМ — Имитация данных; реальные настройки системы не изменяются]",
            "[وضع التجربة — بيانات محاكاة؛ لا يتم تعديل أي إعدادات حقيقية]",
        ],
    )
}

pub fn lid_title(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "V-Control — Geçici Kapak Koruması",
            "V-Control — Temporary Lid Protection",
            "V-Control — Temporärer Deckelschutz",
            "V-Control — Временная защита крышки",
            "V-Control — حماية الغطاء المؤقتة",
        ],
    )
}

pub fn lid_ac_only_error(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Geçici kapak koruması YALNIZCA prizde (AC) etkinleştirilebilir.\nPilde bu özellik güvenlik nedeniyle kapalıdır.",
            "Temporary lid protection can ONLY be enabled on AC power.\nIt is blocked on battery for safety.",
            "Temporärer Deckelschutz kann NUR am Netzteil (AC) aktiviert werden.\nIm Akkubetrieb ist er aus Sicherheitsgründen gesperrt.",
            "Временная защита крышки доступна ТОЛЬКО от сети (AC).\nОт батареи она заблокирована в целях безопасности.",
            "يمكن تفعيل حماية الغطاء المؤقتة فقط عند التوصيل بالكهرباء (AC).\nوهي محظورة على البطارية للسلامة.",
        ],
    )
}

pub fn lid_thermal_error(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Termal koruma (yüksek sıcaklık) aktifken geçici kapak koruması açılamaz.",
            "Temporary lid protection cannot be enabled while thermal override (high temperature) is active.",
            "Temporärer Deckelschutz kann bei aktivem Überhitzungsschutz nicht aktiviert werden.",
            "Нельзя включить временную защиту крышки при активной тепловой защите.",
            "لا يمكن تفعيل حماية الغطاء المؤقتة أثناء تفعيل الحماية الحرارية.",
        ],
    )
}

pub fn lid_already_do_nothing(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Windows güç planında AC kapak kapatma eylemi zaten 'Hiçbir şey yapma' olarak ayarlı. Değişiklik yapılmadı.",
            "Windows AC lid-close action is already set to 'Do nothing'. No changes were made.",
            "Die Windows-Aktion beim Schließen des Deckels (AC) ist bereits auf 'Nichts unternehmen' eingestellt. Keine Änderung vorgenommen.",
            "В плане питания Windows для закрытия крышки от сети уже выбрано 'Действие не требуется'. Изменения не вносились.",
            "إجراء إغلاق الغطاء على الكهرباء مضبوط بالفعل على 'عدم القيام بأي إجراء'. لم يتم إجراء أي تغيير.",
        ],
    )
}

pub fn lid_confirm_body(lang: Lang, minutes: u64) -> String {
    match lang {
        Lang::Tr => format!(
            "DİKKAT — GÜVENLİK UYARISI\n\n\
             Geçici kapak koruması, cihaz prize (AC) bağlıyken kapak kapatıldığında uykuya geçmeyi en fazla {minutes} dakika boyunca engeller.\n\n\
             • Kapalı kapak klavye üzerindeki hava akışını kısıtlayabilir; cihazı kesinlikle çanta/kılıf içine koymayın.\n\
             • Prizden çıkarıldığında, süre dolduğunda ({minutes} dk), aşırı ısınmada, uygulama kapandığında veya çökse bile orijinal Windows kapak ayarı otomatik geri yüklenir.\n\
             • Geri alma koruyucusu doğrulanmadan hiçbir Windows ayarı değiştirilmez.\n\n\
             Devam etmek ve geçici kapak korumasını etkinleştirmek istiyor musunuz?"
        ),
        Lang::En => format!(
            "WARNING — SAFETY NOTICE\n\n\
             Temporary lid protection prevents sleeping when the lid is closed on AC power for up to {minutes} minutes.\n\n\
             • Closing the lid can restrict airflow above the keyboard; NEVER place the laptop inside a bag or sleeve.\n\
             • Your original Windows lid action is automatically restored on battery switch, after {minutes} min, on high temperature, on app exit, or even if the app crashes.\n\
             • No Windows setting is modified until crash-safe rollback is verified.\n\n\
             Do you explicitly confirm enabling temporary lid protection?"
        ),
        Lang::De => format!(
            "ACHTUNG — SICHERHEITSHINWEIS\n\n\
             Der temporäre Deckelschutz verhindert im Netzbetrieb (AC) für maximal {minutes} Minuten den Ruhezustand beim Schließen des Deckels.\n\n\
             • Ein geschlossener Deckel kann die Luftzufuhr einschränken; das Gerät NIEMALS in eine Tasche legen.\n\
             • Bei Wechsel auf Akku, nach {minutes} Min., bei Überhitzung, beim Beenden oder selbst bei einem Absturz wird die ursprüngliche Einstellung automatisch wiederhergestellt.\n\
             • Ohne verifizierte Rücksetzsicherung wird keine Einstellung geändert.\n\n\
             Möchten Sie den temporären Deckelschutz ausdrücklich aktivieren?"
        ),
        Lang::Ru => format!(
            "ВНИМАНИЕ — ПРЕДУПРЕЖДЕНИЕ О БЕЗОПАСНОСТИ\n\n\
             Временная защита крышки отключает сон при закрытии крышки от сети (AC) не более чем на {minutes} минут.\n\n\
             • Закрытая крышка может ухудшать вентиляцию; НИКОГДА не убирайте ноутбук в сумку или чехол.\n\
             • Исходная настройка Windows автоматически вернётся при переходе на батарею, через {minutes} мин., при перегреве, выходе или даже сбое приложения.\n\
             • Никакие настройки не изменяются, пока не подтверждена защита отката.\n\n\
             Подтвердить включение временной защиты крышки?"
        ),
        Lang::Ar => format!(
            "تحذير — تنبيه سلامة\n\n\
             تمنع حماية الغطاء المؤقتة وضع السكون عند إغلاق الغطاء أثناء التوصيل بالكهرباء (AC) لمدة أقصاها {minutes} دقيقة.\n\n\
             • قد يحد إغلاق الغطاء من التهوية فوق لوحة المفاتيح؛ لا تضع الجهاز أبدًا داخل حقيبة.\n\
             • تتم استعادة إعداد الغطاء الأصلي تلقائيًا عند التحول للبطارية، أو بعد {minutes} دقيقة، أو عند ارتفاع الحرارة، أو عند الإغلاق أو حتى تعطل التطبيق.\n\
             • لن يتم تغيير أي إعداد في Windows قبل التحقق من ضمان الاستعادة.\n\n\
             هل تؤكد تفعيل حماية الغطاء المؤقتة؟"
        ),
    }
}

pub fn lid_guard_failed(lang: Lang, reason: &str) -> String {
    let prefix = pick(
        lang,
        [
            "Geri alma güvencesi doğrulanamadığı için Windows kapak ayarı DEĞİŞTİRİLMEDİ.",
            "Rollback protection could not be verified, so the Windows lid setting was NOT modified.",
            "Die Rücksetzsicherung konnte nicht verifiziert werden; die Deckeleinstellung wurde NICHT geändert.",
            "Не удалось подтвердить защиту отката, поэтому настройка крышки Windows НЕ изменена.",
            "تعذر التحقق من ضمان الاستعادة، لذا لم يتم تعديل إعداد الغطاء في Windows.",
        ],
    );
    format!("{prefix}\n\n({reason})")
}

pub fn overlay_hdr(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "V-CONTROL HUD",
            "V-CONTROL HUD",
            "V-CONTROL HUD",
            "V-CONTROL HUD",
            "V-CONTROL HUD",
        ],
    )
}

pub fn overlay_fps(lang: Lang) -> &'static str {
    pick(lang, ["FPS", "FPS", "FPS", "FPS", "FPS"])
}

pub fn overlay_ram(lang: Lang) -> &'static str {
    pick(lang, ["RAM", "RAM", "RAM", "ОЗУ", "الذاكرة"])
}

pub fn overlay_cpu(lang: Lang) -> &'static str {
    pick(lang, ["CPU", "CPU", "CPU", "ЦП", "المعالج"])
}

pub fn overlay_gpu(lang: Lang) -> &'static str {
    pick(lang, ["GPU", "GPU", "GPU", "ГП", "الرسوميات"])
}

pub fn overlay_fan(lang: Lang) -> &'static str {
    pick(lang, ["FAN", "FAN", "LÜFT", "ВЕНТ", "المروحة"])
}

pub fn overlay_pwr(lang: Lang) -> &'static str {
    pick(lang, ["GÜÇ", "PWR", "LEIST", "ПИТ", "الطاقة"])
}

pub fn overlay_ac_drain(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "! AC PİL AZALIYOR",
            "! AC BATTERY DRAIN",
            "! AC AKKU ENTLÄDT",
            "! РАЗРЯД ОТ СЕТИ",
            "! استنزاف على AC",
        ],
    )
}

pub fn overlay_thermal_warn(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "! TERMAL KORUMA",
            "! THERMAL OVERRIDE",
            "! HITZESCHUTZ",
            "! ТЕРМОЗАЩИТА",
            "! حماية حرارية",
        ],
    )
}
