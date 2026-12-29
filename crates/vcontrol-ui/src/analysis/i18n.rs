//! Five-language localization for the Hall Diagnostic Center & Technical Service Report
//! (Türkçe, English, Deutsch, Русский, العربية).

use crate::i18n::Lang;

use super::model::{FanAnomalyKind, IncidentCategory, OverallVerdict, Severity, WinEventKind};

pub struct ReportStrings {
    pub doc_title: &'static str,
    pub subtitle: &'static str,
    pub service_badge: &'static str,
    pub anon_badge: &'static str,
    pub anon_note: &'static str,
    pub pdf_ready_label: &'static str,
    pub open_pdf_btn: &'static str,
    pub print_hint: &'static str,
    pub demo_notice: &'static str,

    // Metadata labels
    pub meta_report_id: &'static str,
    pub meta_generated: &'static str,
    pub meta_model: &'static str,
    pub meta_board: &'static str,
    pub meta_bios: &'static str,
    pub meta_power: &'static str,
    pub meta_mode: &'static str,

    // KPI cards
    pub kpi_verdict: &'static str,
    pub kpi_hall_paired: &'static str,
    pub kpi_display_4101: &'static str,
    pub kpi_sleep_wake: &'static str,
    pub kpi_power_cuts: &'static str,
    pub kpi_peak_temp: &'static str,
    pub kpi_perf_drop: &'static str,
    pub kpi_fan_dev: &'static str,

    // Sections
    pub sec_verdict: &'static str,
    pub sec_blackbox: &'static str,
    pub sec_blackbox_desc: &'static str,
    pub sec_archives: &'static str,
    pub sec_thermal_perf: &'static str,
    pub sec_fan_dev: &'static str,
    pub sec_hall_csv: &'static str,
    pub sec_monthly: &'static str,
    pub sec_win_events: &'static str,
    pub sec_correlated: &'static str,

    // Chart titles & empty states
    pub chart_blackbox_title: &'static str,
    pub chart_fan_title: &'static str,
    pub chart_sessions_title: &'static str,
    pub chart_monthly_title: &'static str,
    pub chart_no_data: &'static str,
    pub legend_cpu_c: &'static str,
    pub legend_gpu_c: &'static str,
    pub legend_cpu_ghz: &'static str,
    pub legend_fan1: &'static str,
    pub legend_fan2: &'static str,
    pub legend_expected: &'static str,
    pub legend_incidents: &'static str,
    pub legend_events: &'static str,

    // Table headers
    #[allow(dead_code)]
    pub col_session: &'static str,
    pub col_date: &'static str,
    pub col_mode: &'static str,
    pub col_duration: &'static str,
    pub col_samples: &'static str,
    pub col_lid: &'static str,
    pub col_blackout: &'static str,
    pub col_sleep: &'static str,
    pub col_paired: &'static str,
    pub col_ghz_avg_min: &'static str,
    pub col_temp_peak: &'static str,
    pub col_delta: &'static str,
    pub col_status: &'static str,

    pub col_month: &'static str,
    pub col_sessions_cnt: &'static str,
    pub col_cpu_avg_peak: &'static str,
    pub col_gpu_avg_peak: &'static str,
    pub col_cpu_ghz: &'static str,
    pub col_4101: &'static str,
    pub col_power_cut: &'static str,
    pub col_fan_anom: &'static str,

    pub col_time: &'static str,
    pub col_category: &'static str,
    pub col_hall_event: &'static str,
    pub col_win_event: &'static str,
    pub col_offset: &'static str,
    pub col_telemetry: &'static str,

    pub col_archive: &'static str,
    pub col_trigger: &'static str,
    pub col_window: &'static str,
    pub col_last_state: &'static str,
    pub col_power_match: &'static str,

    pub col_provider: &'static str,
    pub col_event_id: &'static str,
    pub col_event_type: &'static str,
    pub col_detail: &'static str,

    // Metric sub-labels
    pub lbl_nominal_ghz: &'static str,
    pub lbl_avg_min_ghz: &'static str,
    pub lbl_clock_stability: &'static str,
    pub lbl_throttle_episodes: &'static str,
    pub lbl_severe_drops: &'static str,
    pub lbl_override_hits: &'static str,
    pub lbl_hot_samples: &'static str,
    pub lbl_fw_limit_37: &'static str,

    pub lbl_fan1_stats: &'static str,
    pub lbl_fan2_stats: &'static str,
    pub lbl_max_imbalance: &'static str,
    pub lbl_target_dev: &'static str,
    pub lbl_stalls: &'static str,
    pub lbl_underspeed: &'static str,
    pub lbl_overspeed: &'static str,

    pub empty_sessions: &'static str,
    pub empty_archives: &'static str,
    pub empty_correlated: &'static str,
    pub empty_win_events: &'static str,
    pub empty_monthly: &'static str,
    pub empty_fan_anom: &'static str,
    pub win_log_unavailable: &'static str,

    pub yes: &'static str,
    pub no: &'static str,
    pub footer_note: &'static str,
    pub btn_coffee: &'static str,
    pub btn_feedback: &'static str,
}

pub fn strings(lang: Lang) -> &'static ReportStrings {
    match lang {
        Lang::Tr => &TR,
        Lang::En => &EN,
        Lang::De => &DE,
        Lang::Ru => &RU,
        Lang::Ar => &AR,
    }
}

pub fn is_rtl(lang: Lang) -> bool {
    lang == Lang::Ar
}

pub fn severity_label(lang: Lang, sev: Severity) -> &'static str {
    match (lang, sev) {
        (Lang::Tr, Severity::Ok) => "Normal",
        (Lang::Tr, Severity::Info) => "Bilgi",
        (Lang::Tr, Severity::Warning) => "Uyarı",
        (Lang::Tr, Severity::Critical) => "Kritik",

        (Lang::En, Severity::Ok) => "Normal",
        (Lang::En, Severity::Info) => "Info",
        (Lang::En, Severity::Warning) => "Warning",
        (Lang::En, Severity::Critical) => "Critical",

        (Lang::De, Severity::Ok) => "Normal",
        (Lang::De, Severity::Info) => "Info",
        (Lang::De, Severity::Warning) => "Warnung",
        (Lang::De, Severity::Critical) => "Kritisch",

        (Lang::Ru, Severity::Ok) => "Норма",
        (Lang::Ru, Severity::Info) => "Инфо",
        (Lang::Ru, Severity::Warning) => "Внимание",
        (Lang::Ru, Severity::Critical) => "Критично",

        (Lang::Ar, Severity::Ok) => "طبيعي",
        (Lang::Ar, Severity::Info) => "معلومة",
        (Lang::Ar, Severity::Warning) => "تحذير",
        (Lang::Ar, Severity::Critical) => "حرج",
    }
}

pub fn verdict_title(lang: Lang, v: OverallVerdict) -> &'static str {
    match (lang, v) {
        (Lang::Tr, OverallVerdict::Healthy) => "Anomali Saptanmadı — Sistem Stabil",
        (Lang::Tr, OverallVerdict::HallSensorFaultSuspected) => {
            "Hall Sensörü / Kapak Anahtarı Arızası Şüphesi"
        }
        (Lang::Tr, OverallVerdict::GpuTdrDisplay4101) => {
            "GPU Sürücü Sıfırlaması (Display 4101) Tespit Edildi"
        }
        (Lang::Tr, OverallVerdict::ThermalThrottlingDetected) => {
            "Termal Kısma ve CPU Frekans Düşüşü Tespit Edildi"
        }
        (Lang::Tr, OverallVerdict::FanHardwareDeviation) => {
            "Fan Sapması / Soğutma Dengesizliği Tespit Edildi"
        }
        (Lang::Tr, OverallVerdict::PowerInterruptionDetected) => {
            "Beklenmeyen Güç Kesintisi / Kapanma Kaydı"
        }
        (Lang::Tr, OverallVerdict::MixedAnomalies) => {
            "Çoklu Donanım / Sistem Anomalisi Tespit Edildi"
        }

        (Lang::En, OverallVerdict::Healthy) => "No Anomalies Detected — System Stable",
        (Lang::En, OverallVerdict::HallSensorFaultSuspected) => {
            "Hall Sensor / Lid Switch Fault Suspected"
        }
        (Lang::En, OverallVerdict::GpuTdrDisplay4101) => "GPU Driver Reset (Display 4101) Detected",
        (Lang::En, OverallVerdict::ThermalThrottlingDetected) => {
            "Thermal Throttling & CPU Clock Drop Detected"
        }
        (Lang::En, OverallVerdict::FanHardwareDeviation) => {
            "Fan Deviation / Cooling Imbalance Detected"
        }
        (Lang::En, OverallVerdict::PowerInterruptionDetected) => {
            "Unexpected Power Interruption / Shutdown Logged"
        }
        (Lang::En, OverallVerdict::MixedAnomalies) => {
            "Multiple Hardware / System Anomalies Detected"
        }

        (Lang::De, OverallVerdict::Healthy) => "Keine Auffälligkeiten — System stabil",
        (Lang::De, OverallVerdict::HallSensorFaultSuspected) => {
            "Verdacht auf Hall-Sensor- / Deckelschalter-Defekt"
        }
        (Lang::De, OverallVerdict::GpuTdrDisplay4101) => "GPU-Treiber-Reset (Display 4101) erkannt",
        (Lang::De, OverallVerdict::ThermalThrottlingDetected) => {
            "Thermisches Throttling & CPU-Taktabfall erkannt"
        }
        (Lang::De, OverallVerdict::FanHardwareDeviation) => {
            "Lüfterabweichung / Kühlungsungleichgewicht erkannt"
        }
        (Lang::De, OverallVerdict::PowerInterruptionDetected) => {
            "Unerwartete Stromunterbrechung / Abschaltung erkannt"
        }
        (Lang::De, OverallVerdict::MixedAnomalies) => "Mehrere Hardware- / Systemanomalien erkannt",

        (Lang::Ru, OverallVerdict::Healthy) => "Аномалии не обнаружены — система стабильна",
        (Lang::Ru, OverallVerdict::HallSensorFaultSuspected) => {
            "Подозрение на сбой датчика Холла / крышки"
        }
        (Lang::Ru, OverallVerdict::GpuTdrDisplay4101) => {
            "Обнаружен сброс драйвера GPU (Display 4101)"
        }
        (Lang::Ru, OverallVerdict::ThermalThrottlingDetected) => {
            "Обнаружен троттлинг и падение частоты ЦП"
        }
        (Lang::Ru, OverallVerdict::FanHardwareDeviation) => {
            "Обнаружено отклонение / дисбаланс вентиляторов"
        }
        (Lang::Ru, OverallVerdict::PowerInterruptionDetected) => {
            "Зафиксировано внезапное отключение питания"
        }
        (Lang::Ru, OverallVerdict::MixedAnomalies) => {
            "Обнаружено несколько аппаратных/системных аномалий"
        }

        (Lang::Ar, OverallVerdict::Healthy) => "لم يتم رصد أعطال — النظام مستقر",
        (Lang::Ar, OverallVerdict::HallSensorFaultSuspected) => {
            "اشتباه في عطل حساس هول / مفتاح الغطاء"
        }
        (Lang::Ar, OverallVerdict::GpuTdrDisplay4101) => {
            "تم رصد إعادة تعيين تعريف الرسوميات (Display 4101)"
        }
        (Lang::Ar, OverallVerdict::ThermalThrottlingDetected) => {
            "تم رصد اختناق حراري وانخفاض تردد المعالج"
        }
        (Lang::Ar, OverallVerdict::FanHardwareDeviation) => "تم رصد انحراف أو عدم توازن في المراوح",
        (Lang::Ar, OverallVerdict::PowerInterruptionDetected) => {
            "تم تسجيل انقطاع مفاجئ للطاقة / إيقاف غير متوقع"
        }
        (Lang::Ar, OverallVerdict::MixedAnomalies) => "تم رصد عدة أعطال في العتاد / النظام",
    }
}

pub fn verdict_guidance(lang: Lang, v: OverallVerdict) -> &'static str {
    match (lang, v) {
        (Lang::Tr, OverallVerdict::Healthy) => "Geçmiş Hall CSV kayıtları, Windows olay günlüğü, sıcaklık/GHz eğrisi ve fan dengesi normal sınırlarda. Düzenli gözlem için kara kutu kaydı aktif tutulabilir.",
        (Lang::Tr, OverallVerdict::HallSensorFaultSuspected) => "Kapak açıkken kapak kapanma/uyku veya ekran kararması eşleşmeleri saptandı. Yetkili serviste Hall sensör kartı, kablo bağlantısı ve anakart sensör hattı (özellikle yüksek sıcaklık altında) incelenmelidir.",
        (Lang::Tr, OverallVerdict::GpuTdrDisplay4101) => "Windows Sistem günlüğünde Display 4101 (GPU sürücü yanıt vermedi ve kurtarıldı) kaydı mevcut. Hall sensöründen önce GPU sürücüsü temiz kurulum (DDU), VRAM sıcaklığı ve güç profili doğrulanmalıdır.",
        (Lang::Tr, OverallVerdict::ThermalThrottlingDetected) => "Yüksek sıcaklık altında belirgin CPU frekans düşüşü veya termal kısma saptandı. Termal macun, soğutma bloğu teması ve hava kanalları teknik serviste kontrol edilmelidir.",
        (Lang::Tr, OverallVerdict::FanHardwareDeviation) => "Fan devrinde dengesizlik, sıcaklık altında durma (0 RPM) veya hedef eğriden sapma gözlendi. Fan rulmanı, PWM hattı ve soğutma modülü kontrol edilmelidir.",
        (Lang::Tr, OverallVerdict::PowerInterruptionDetected) => "Beklenmeyen güç kesintisi (Kernel-Power 41 / EventLog 6008) saptandı. Kesinti öncesi 5 dakikalık kara kutu arşivindeki sıcaklık ve frekans verileriyle birlikte adaptör ve anakart güç hattı incelenmelidir.",
        (Lang::Tr, OverallVerdict::MixedAnomalies) => "Birden fazla alt sistemde (Hall/uyku, Display 4101, termal kısma veya fan sapması) eşzamanlı bulgular var. Aşağıdaki eşleştirme tablosu ve PDF teknik servis raporuyla kapsamlı servis incelemesi önerilir.",

        (Lang::En, OverallVerdict::Healthy) => "Past Hall CSV sessions, Windows Event Log, temperature/GHz curves, and fan balance are within normal limits. Keep the black-box recorder active for ongoing monitoring.",
        (Lang::En, OverallVerdict::HallSensorFaultSuspected) => "Lid-closure/sleep or display-blackout correlations were recorded while in operation. Have authorized service inspect the Hall sensor board, ribbon cable, and thermal proximity on the motherboard.",
        (Lang::En, OverallVerdict::GpuTdrDisplay4101) => "Windows System Log contains Display 4101 (GPU driver TDR recovery) events. Verify clean GPU driver installation, VRAM/GPU temperatures, and power delivery before replacing Hall hardware.",
        (Lang::En, OverallVerdict::ThermalThrottlingDetected) => "Significant CPU frequency drops or thermal throttling occurred under elevated temperatures. Inspect thermal paste, heatsink contact, and airflow vents at technical service.",
        (Lang::En, OverallVerdict::FanHardwareDeviation) => "Fan RPM imbalance, stall under heat (0 RPM), or deviation from expected target curve was detected. Inspect fan bearings, PWM connector, and cooling assembly.",
        (Lang::En, OverallVerdict::PowerInterruptionDetected) => "Unexpected power loss (Kernel-Power 41 / EventLog 6008) was logged. Review the pre-interruption 5-minute black-box archive alongside AC adapter and motherboard power rails.",
        (Lang::En, OverallVerdict::MixedAnomalies) => "Findings span multiple subsystems (Hall/sleep, Display 4101, thermal throttling, or fan deviation). Provide this anonymized HTML/PDF technical service report for full diagnostics.",

        (Lang::De, OverallVerdict::Healthy) => "Hall-CSV-Protokolle, Windows-Ereignisprotokoll, Temperatur-/GHz-Verlauf und Lüfterbalance liegen im Normalbereich.",
        (Lang::De, OverallVerdict::HallSensorFaultSuspected) => "Deckel-/Ruhezustand- oder Bildschirmabschaltungen wurden korreliert erkannt. Hall-Sensorplatine, Flachbandkabel und Wärmeeinfluss im Service prüfen lassen.",
        (Lang::De, OverallVerdict::GpuTdrDisplay4101) => "Display-4101-Ereignisse (GPU-Treiber-Reset) im Windows-Systemprotokoll gefunden. Vor einem Hall-Tausch GPU-Treiber, GPU-Temperaturen und Stromversorgung prüfen.",
        (Lang::De, OverallVerdict::ThermalThrottlingDetected) => "Deutlicher CPU-Taktabfall bzw. thermisches Throttling bei hoher Temperatur erkannt. Wärmeleitpaste, Kühlkörper und Luftwege prüfen.",
        (Lang::De, OverallVerdict::FanHardwareDeviation) => "Lüfterungleichgewicht, Stillstand unter Last (0 RPM) oder Abweichung von der Sollkurve erkannt. Lüfterlager und PWM-Ansteuerung prüfen.",
        (Lang::De, OverallVerdict::PowerInterruptionDetected) => "Unerwarteter Stromverlust (Kernel-Power 41 / EventLog 6008) protokolliert. 5-Minuten-Blackbox-Archiv vor dem Ausfall mit Netzteil und Stromversorgung prüfen.",
        (Lang::De, OverallVerdict::MixedAnomalies) => "Mehrere Teilsysteme zeigen Auffälligkeiten. Diesen anonymisierten technischen Servicebericht (HTML/PDF) für eine vollständige Prüfung verwenden.",

        (Lang::Ru, OverallVerdict::Healthy) => "История Hall CSV, журнал событий Windows, температуры/частоты ЦП и баланс вентиляторов в норме.",
        (Lang::Ru, OverallVerdict::HallSensorFaultSuspected) => "Зафиксированы совпадения закрытия крышки/сна или погасания экрана. Рекомендуется проверить плату датчика Холла, шлейф и нагрев зоны датчика в сервисе.",
        (Lang::Ru, OverallVerdict::GpuTdrDisplay4101) => "В журнале Windows обнаружены события Display 4101 (сброс видеодрайвера). Проверьте драйвер GPU, температуры и питание до замены датчика Холла.",
        (Lang::Ru, OverallVerdict::ThermalThrottlingDetected) => "Выявлено существенное снижение частоты ЦП или термотроттлинг при высокой температуре. Проверьте термопасту, прижим радиатора и систему охлаждения.",
        (Lang::Ru, OverallVerdict::FanHardwareDeviation) => "Обнаружен дисбаланс оборотов, остановка вентилятора под нагревом или отклонение от целевой кривой. Проверьте вентиляторы и управление PWM.",
        (Lang::Ru, OverallVerdict::PowerInterruptionDetected) => "Зафиксировано аварийное отключение питания (Kernel-Power 41 / EventLog 6008). Изучите 5-минутный архив чёрного ящика перед сбоем и цепи питания.",
        (Lang::Ru, OverallVerdict::MixedAnomalies) => "Выявлены отклонения сразу в нескольких подсистемах. Передайте этот анонимный технический отчёт (HTML/PDF) в сервисный центр.",

        (Lang::Ar, OverallVerdict::Healthy) => "سجلات Hall CSV وسجل أحداث Windows ومنحنيات الحرارة والتردد وتوازن المراوح ضمن الحدود الطبيعية.",
        (Lang::Ar, OverallVerdict::HallSensorFaultSuspected) => "تم رصد ارتباط بين إغلاق الغطاء/السكون أو انطفاء الشاشة. يُنصح بفحص لوحة حساس هول والكابل وتأثير الحرارة في مركز الصيانة.",
        (Lang::Ar, OverallVerdict::GpuTdrDisplay4101) => "يحتوي سجل النظام على أحداث Display 4101 (إعادة تعيين تعريف الرسوميات). تحقق من تعريف الرسوميات وحرارة GPU قبل استبدال حساس هول.",
        (Lang::Ar, OverallVerdict::ThermalThrottlingDetected) => "تم رصد انخفاض ملحوظ في تردد المعالج أو اختناق حراري. يُنصح بفحص المعجون الحراري وتلامس المشتت وممرات الهواء.",
        (Lang::Ar, OverallVerdict::FanHardwareDeviation) => "تم رصد عدم توازن في سرعة المراوح أو توقف تحت الحرارة أو انحراف عن المنحنى المتوقع. افحص المراوح وخط PWM.",
        (Lang::Ar, OverallVerdict::PowerInterruptionDetected) => "تم تسجيل انقطاع طاقة مفاجئ (Kernel-Power 41 / EventLog 6008). راجع أرشيف الصندوق الأسود لآخر 5 دقائق قبل الانقطاع مع الشاحن ودائرة الطاقة.",
        (Lang::Ar, OverallVerdict::MixedAnomalies) => "توجد مؤشرات في عدة أنظمة فرعية معًا. يُنصح بتقديم هذا التقرير الفني المجهّل (HTML/PDF) للفحص الشامل.",
    }
}

pub fn win_event_label(lang: Lang, kind: WinEventKind) -> &'static str {
    match (lang, kind) {
        (Lang::Tr, WinEventKind::DisplayTdr4101) => "Display 4101 (GPU Sürücü Kurtarma)",
        (Lang::Tr, WinEventKind::SleepEnter) => "Uyku Moduna Geçiş (KP 42)",
        (Lang::Tr, WinEventKind::SleepResume) => "Uykudan Uyanma (KP 107)",
        (Lang::Tr, WinEventKind::ModernStandbyEnter) => "Modern Bekleme Giriş (KP 506)",
        (Lang::Tr, WinEventKind::ModernStandbyExit) => "Modern Bekleme Çıkış (KP 507)",
        (Lang::Tr, WinEventKind::WakeTroubleshooter) => "Uyanma Kaynağı (PT 1)",
        (Lang::Tr, WinEventKind::UnexpectedPowerLoss41) => "Beklenmeyen Güç Kesintisi (KP 41)",
        (Lang::Tr, WinEventKind::UnexpectedShutdown6008) => "Beklenmeyen Kapanma (6008)",
        (Lang::Tr, WinEventKind::PlannedShutdown1074) => "Planlı Kapanma / Yeniden Başlatma (1074)",
        (Lang::Tr, WinEventKind::CpuFirmwareThrottle37) => "Firmware CPU Hız Sınırı (37)",

        (Lang::En, WinEventKind::DisplayTdr4101) => "Display 4101 (GPU Driver TDR)",
        (Lang::En, WinEventKind::SleepEnter) => "Enter Sleep (KP 42)",
        (Lang::En, WinEventKind::SleepResume) => "Resume from Sleep (KP 107)",
        (Lang::En, WinEventKind::ModernStandbyEnter) => "Modern Standby Enter (KP 506)",
        (Lang::En, WinEventKind::ModernStandbyExit) => "Modern Standby Exit (KP 507)",
        (Lang::En, WinEventKind::WakeTroubleshooter) => "Wake Source (PT 1)",
        (Lang::En, WinEventKind::UnexpectedPowerLoss41) => "Unexpected Power Loss (KP 41)",
        (Lang::En, WinEventKind::UnexpectedShutdown6008) => "Unexpected Shutdown (6008)",
        (Lang::En, WinEventKind::PlannedShutdown1074) => "Planned Shutdown / Restart (1074)",
        (Lang::En, WinEventKind::CpuFirmwareThrottle37) => "Firmware CPU Speed Limit (37)",

        (Lang::De, WinEventKind::DisplayTdr4101) => "Display 4101 (GPU-Treiber-TDR)",
        (Lang::De, WinEventKind::SleepEnter) => "Energiesparmodus (KP 42)",
        (Lang::De, WinEventKind::SleepResume) => "Aufwachen (KP 107)",
        (Lang::De, WinEventKind::ModernStandbyEnter) => "Modern Standby Ein (KP 506)",
        (Lang::De, WinEventKind::ModernStandbyExit) => "Modern Standby Aus (KP 507)",
        (Lang::De, WinEventKind::WakeTroubleshooter) => "Aufwachquelle (PT 1)",
        (Lang::De, WinEventKind::UnexpectedPowerLoss41) => "Unerwarteter Stromverlust (KP 41)",
        (Lang::De, WinEventKind::UnexpectedShutdown6008) => "Unerwartetes Herunterfahren (6008)",
        (Lang::De, WinEventKind::PlannedShutdown1074) => "Geplantes Herunterfahren (1074)",
        (Lang::De, WinEventKind::CpuFirmwareThrottle37) => "Firmware-CPU-Drosselung (37)",

        (Lang::Ru, WinEventKind::DisplayTdr4101) => "Display 4101 (Сброс драйвера GPU)",
        (Lang::Ru, WinEventKind::SleepEnter) => "Переход в сон (KP 42)",
        (Lang::Ru, WinEventKind::SleepResume) => "Выход из сна (KP 107)",
        (Lang::Ru, WinEventKind::ModernStandbyEnter) => "Вход Modern Standby (KP 506)",
        (Lang::Ru, WinEventKind::ModernStandbyExit) => "Выход Modern Standby (KP 507)",
        (Lang::Ru, WinEventKind::WakeTroubleshooter) => "Источник пробуждения (PT 1)",
        (Lang::Ru, WinEventKind::UnexpectedPowerLoss41) => "Аварийная потеря питания (KP 41)",
        (Lang::Ru, WinEventKind::UnexpectedShutdown6008) => "Неожиданное завершение (6008)",
        (Lang::Ru, WinEventKind::PlannedShutdown1074) => "Плановое выключение (1074)",
        (Lang::Ru, WinEventKind::CpuFirmwareThrottle37) => "Ограничение частоты ЦП (37)",

        (Lang::Ar, WinEventKind::DisplayTdr4101) => "Display 4101 (إعادة تعيين تعريف GPU)",
        (Lang::Ar, WinEventKind::SleepEnter) => "دخول السكون (KP 42)",
        (Lang::Ar, WinEventKind::SleepResume) => "الاستيقاظ من السكون (KP 107)",
        (Lang::Ar, WinEventKind::ModernStandbyEnter) => "دخول الاستعداد الحديث (KP 506)",
        (Lang::Ar, WinEventKind::ModernStandbyExit) => "خروج الاستعداد الحديث (KP 507)",
        (Lang::Ar, WinEventKind::WakeTroubleshooter) => "مصدر الاستيقاظ (PT 1)",
        (Lang::Ar, WinEventKind::UnexpectedPowerLoss41) => "فقدان طاقة مفاجئ (KP 41)",
        (Lang::Ar, WinEventKind::UnexpectedShutdown6008) => "إيقاف غير متوقع (6008)",
        (Lang::Ar, WinEventKind::PlannedShutdown1074) => "إيقاف مجدول / إعادة تشغيل (1074)",
        (Lang::Ar, WinEventKind::CpuFirmwareThrottle37) => "تقييد تردد المعالج من Firmware (37)",
    }
}

pub fn incident_category_label(lang: Lang, cat: IncidentCategory) -> &'static str {
    match (lang, cat) {
        (Lang::Tr, IncidentCategory::HallSensorSuspected) => "Hall Sensörü Şüphesi",
        (Lang::Tr, IncidentCategory::GpuDriverTdr4101) => "GPU TDR (Display 4101)",
        (Lang::Tr, IncidentCategory::SleepWakeCorrelated) => "Uyku / Uyanma Eşleşmesi",
        (Lang::Tr, IncidentCategory::UnexpectedPowerInterruption) => {
            "Kesinti Öncesi Kara Kutu Eşleşmesi"
        }
        (Lang::Tr, IncidentCategory::ThermalThrottleDrop) => "Termal / GHz Düşüşü",
        (Lang::Tr, IncidentCategory::FanDeviation) => "Fan Sapması",

        (Lang::En, IncidentCategory::HallSensorSuspected) => "Hall Sensor Suspected",
        (Lang::En, IncidentCategory::GpuDriverTdr4101) => "GPU TDR (Display 4101)",
        (Lang::En, IncidentCategory::SleepWakeCorrelated) => "Sleep / Wake Correlated",
        (Lang::En, IncidentCategory::UnexpectedPowerInterruption) => {
            "Pre-Interruption Black-Box Match"
        }
        (Lang::En, IncidentCategory::ThermalThrottleDrop) => "Thermal / GHz Drop",
        (Lang::En, IncidentCategory::FanDeviation) => "Fan Deviation",

        (Lang::De, IncidentCategory::HallSensorSuspected) => "Hall-Sensor-Verdacht",
        (Lang::De, IncidentCategory::GpuDriverTdr4101) => "GPU-TDR (Display 4101)",
        (Lang::De, IncidentCategory::SleepWakeCorrelated) => "Ruhezustand / Aufwachen",
        (Lang::De, IncidentCategory::UnexpectedPowerInterruption) => "Blackbox vor Stromausfall",
        (Lang::De, IncidentCategory::ThermalThrottleDrop) => "Thermischer Taktabfall",
        (Lang::De, IncidentCategory::FanDeviation) => "Lüfterabweichung",

        (Lang::Ru, IncidentCategory::HallSensorSuspected) => "Подозрение на датчик Холла",
        (Lang::Ru, IncidentCategory::GpuDriverTdr4101) => "Сброс GPU (Display 4101)",
        (Lang::Ru, IncidentCategory::SleepWakeCorrelated) => "Совпадение сна / пробуждения",
        (Lang::Ru, IncidentCategory::UnexpectedPowerInterruption) => "Чёрный ящик до отключения",
        (Lang::Ru, IncidentCategory::ThermalThrottleDrop) => "Троттлинг / падение GHz",
        (Lang::Ru, IncidentCategory::FanDeviation) => "Отклонение вентилятора",

        (Lang::Ar, IncidentCategory::HallSensorSuspected) => "اشتباه حساس هول",
        (Lang::Ar, IncidentCategory::GpuDriverTdr4101) => "إعادة تعيين GPU (Display 4101)",
        (Lang::Ar, IncidentCategory::SleepWakeCorrelated) => "تطابق السكون / الاستيقاظ",
        (Lang::Ar, IncidentCategory::UnexpectedPowerInterruption) => {
            "تطابق الصندوق الأسود قبل الانقطاع"
        }
        (Lang::Ar, IncidentCategory::ThermalThrottleDrop) => "اختناق حراري / هبوط التردد",
        (Lang::Ar, IncidentCategory::FanDeviation) => "انحراف المروحة",
    }
}

pub fn fan_anomaly_label(lang: Lang, kind: FanAnomalyKind) -> &'static str {
    match (lang, kind) {
        (Lang::Tr, FanAnomalyKind::StallUnderHeat) => "Sıcaklık Altında Fan Durması (0 RPM)",
        (Lang::Tr, FanAnomalyKind::LeftRightImbalance) => "Sol / Sağ Fan Dengesizliği",
        (Lang::Tr, FanAnomalyKind::UnderSpeedUnderHeat) => "Yüksek Sıcaklıkta Düşük Devir",
        (Lang::Tr, FanAnomalyKind::OverSpeedAtIdle) => "Düşük Sıcaklıkta Aşırı Devir",
        (Lang::Tr, FanAnomalyKind::TargetCurveDeviation) => "Hedef Eğriden / RPM'den Sapma",

        (Lang::En, FanAnomalyKind::StallUnderHeat) => "Fan Stall Under Heat (0 RPM)",
        (Lang::En, FanAnomalyKind::LeftRightImbalance) => "Left / Right Fan Imbalance",
        (Lang::En, FanAnomalyKind::UnderSpeedUnderHeat) => "Under-Speed Under High Temp",
        (Lang::En, FanAnomalyKind::OverSpeedAtIdle) => "Over-Speed at Low Temp",
        (Lang::En, FanAnomalyKind::TargetCurveDeviation) => "Target Curve / RPM Deviation",

        (Lang::De, FanAnomalyKind::StallUnderHeat) => "Lüfterstillstand bei Hitze (0 RPM)",
        (Lang::De, FanAnomalyKind::LeftRightImbalance) => "Links-/Rechts-Ungleichgewicht",
        (Lang::De, FanAnomalyKind::UnderSpeedUnderHeat) => "Zu geringe Drehzahl bei Hitze",
        (Lang::De, FanAnomalyKind::OverSpeedAtIdle) => "Überdrehzahl im Leerlauf",
        (Lang::De, FanAnomalyKind::TargetCurveDeviation) => "Abweichung von Sollkurve",

        (Lang::Ru, FanAnomalyKind::StallUnderHeat) => "Остановка вентилятора при нагреве (0 RPM)",
        (Lang::Ru, FanAnomalyKind::LeftRightImbalance) => "Дисбаланс левого/правого вентилятора",
        (Lang::Ru, FanAnomalyKind::UnderSpeedUnderHeat) => "Низкие обороты при высокой температуре",
        (Lang::Ru, FanAnomalyKind::OverSpeedAtIdle) => "Избыточные обороты в простое",
        (Lang::Ru, FanAnomalyKind::TargetCurveDeviation) => "Отклонение от целевой кривой",

        (Lang::Ar, FanAnomalyKind::StallUnderHeat) => "توقف المروحة تحت الحرارة (0 RPM)",
        (Lang::Ar, FanAnomalyKind::LeftRightImbalance) => "عدم توازن المروحة اليسرى/اليمنى",
        (Lang::Ar, FanAnomalyKind::UnderSpeedUnderHeat) => "سرعة منخفضة تحت حرارة عالية",
        (Lang::Ar, FanAnomalyKind::OverSpeedAtIdle) => "سرعة مفرطة عند الخمول",
        (Lang::Ar, FanAnomalyKind::TargetCurveDeviation) => "انحراف عن المنحنى المستهدف",
    }
}

const TR: ReportStrings = ReportStrings {
    doc_title: "V-Control · Hall Tanı Merkezi ve Teknik Servis Raporu",
    subtitle: "Anonim Yerel Donanım Tanılama, Olay Eşleştirme ve 5 Dakikalık Kara Kutu Analizi",
    service_badge: "TEKNİK SERVİS RAPORU",
    anon_badge: "ANONİM & YEREL · AĞ BAĞLANTISI YOK",
    anon_note: "Gizlilik garantisi: Kullanıcı adı, bilgisayar adı, Windows SID, IP adresi ve kişisel dosya yolları rapordan otomatik olarak temizlenmiştir.",
    pdf_ready_label: "Otomatik PDF Teknik Servis Raporu:",
    open_pdf_btn: "PDF Raporunu Aç",
    print_hint: "Ctrl+P ile yazdırılabilir",
    demo_notice: "Demo modu aktifken oluşturuldu — canlı sensör değerleri simüle edilmiştir.",

    meta_report_id: "Rapor Kimliği",
    meta_generated: "Oluşturulma (UTC)",
    meta_model: "Cihaz Modeli",
    meta_board: "Anakart Kimliği",
    meta_bios: "BIOS Sürümü",
    meta_power: "Güç Kaynağı",
    meta_mode: "Termal Mod",

    kpi_verdict: "Genel Tanı",
    kpi_hall_paired: "Eşleşen Hall Olayı",
    kpi_display_4101: "Display 4101 (TDR)",
    kpi_sleep_wake: "Uyku / Uyanma",
    kpi_power_cuts: "Ani Güç Kesintisi",
    kpi_peak_temp: "Tepe Sıcaklık (CPU / GPU)",
    kpi_perf_drop: "CPU GHz Düşüşü",
    kpi_fan_dev: "Fan Sapma Olayı",

    sec_verdict: "1. Teknik Servis Özeti ve Kök Neden Değerlendirmesi",
    sec_blackbox: "2. 5 Dakikalık Kara Kutu Kalıcı Örneklemesi",
    sec_blackbox_desc: "Son 300 saniyelik kesintisiz sıcaklık, CPU GHz, fan devri ve güç/kapak olay çizelgesi.",
    sec_archives: "Kapanma / Kesinti Öncesi Kara Kutu Arşivleri",
    sec_thermal_perf: "3. Sıcaklık, CPU GHz ve Performans Düşüş Analizi",
    sec_fan_dev: "4. Fan Sapması ve Soğutma Dengesi Analizi",
    sec_hall_csv: "5. Geçmiş Hall CSV Oturum Karşılaştırması",
    sec_monthly: "6. Aylık Karşılaştırma ve Trend Analizi",
    sec_win_events: "7. Windows Display 4101 ve Güç/Uyku Olay Kayıtları",
    sec_correlated: "Olay Eşleştirme Matrisi (Hall / Kara Kutu ↔ Windows)",

    chart_blackbox_title: "5 Dakikalık Kara Kutu · Sıcaklık (°C) ve CPU Frekansı (GHz)",
    chart_fan_title: "Fan Devir Grafiği (RPM) ve Hedef / Sapma Analizi",
    chart_sessions_title: "Geçmiş Hall CSV Oturumları · Tepe Sıcaklık ve Ortalama GHz",
    chart_monthly_title: "Aylık Trend · Ortalama CPU °C, GHz ve Olay Sayısı",
    chart_no_data: "Bu grafik için henüz yeterli örnek birikmedi.",
    legend_cpu_c: "CPU °C",
    legend_gpu_c: "GPU °C",
    legend_cpu_ghz: "CPU GHz",
    legend_fan1: "Fan 1 (Sol)",
    legend_fan2: "Fan 2 (Sağ)",
    legend_expected: "Hedef RPM",
    legend_incidents: "Olaylar",
    legend_events: "İşaret / Olay",

    col_session: "Oturum",
    col_date: "Tarih (UTC)",
    col_mode: "Mod",
    col_duration: "Süre",
    col_samples: "Örnek",
    col_lid: "Kapak",
    col_blackout: "Kararma",
    col_sleep: "Uyku",
    col_paired: "Hall Eşl.",
    col_ghz_avg_min: "Ort / Min GHz",
    col_temp_peak: "Tepe CPU/GPU",
    col_delta: "Baz Farkı",
    col_status: "Durum",

    col_month: "Ay",
    col_sessions_cnt: "Oturum",
    col_cpu_avg_peak: "CPU Ort / Tepe",
    col_gpu_avg_peak: "GPU Ort / Tepe",
    col_cpu_ghz: "CPU GHz (Ort/Min)",
    col_4101: "4101",
    col_power_cut: "Kesinti",
    col_fan_anom: "Fan Sapma",

    col_time: "Zaman (UTC)",
    col_category: "Kategori",
    col_hall_event: "Hall / Kara Kutu Olayı",
    col_win_event: "Windows Olayı",
    col_offset: "Fark",
    col_telemetry: "Telemetri",

    col_archive: "Arşiv",
    col_trigger: "Tetikleyici",
    col_window: "Zaman Aralığı (UTC)",
    col_last_state: "Kesinti Öncesi Son Durum",
    col_power_match: "41 / 6008 Eşleşmesi",

    col_provider: "Kaynak",
    col_event_id: "ID",
    col_event_type: "Olay Türü",
    col_detail: "Anonim Detay",

    lbl_nominal_ghz: "Nominal / P95 GHz",
    lbl_avg_min_ghz: "Ortalama / Min GHz",
    lbl_clock_stability: "Frekans Kararlılığı",
    lbl_throttle_episodes: "Termal Kısma Atağı",
    lbl_severe_drops: "Sert GHz Düşüşü",
    lbl_override_hits: "Termal Override",
    lbl_hot_samples: "≥85°C / ≥90°C Örnek",
    lbl_fw_limit_37: "Firmware Sınırı (ID 37)",

    lbl_fan1_stats: "Fan 1 (Ort / Min–Maks)",
    lbl_fan2_stats: "Fan 2 (Ort / Min–Maks)",
    lbl_max_imbalance: "Maks Sol/Sağ Farkı",
    lbl_target_dev: "Hedef Sapması",
    lbl_stalls: "Sıcaklıkta Durma (0 RPM)",
    lbl_underspeed: "Yetersiz Devir",
    lbl_overspeed: "Aşırı Devir (Boşta)",

    empty_sessions: "Henüz kayıtlı geçmiş Hall CSV oturumu bulunamadı (%LOCALAPPDATA%\\V-Control\\Hall).",
    empty_archives: "Henüz kapanma, uyku veya kesinti öncesi kara kutu arşivi oluşmadı.",
    empty_correlated: "Hall / kara kutu olayları ile Windows Display 4101 veya güç olayları arasında eşleşen anomali bulunamadı.",
    empty_win_events: "Windows Sistem günlüğünde Display 4101 veya ilgili güç/uyku olayı bulunamadı.",
    empty_monthly: "Aylık karşılaştırma için veri biriktikçe bu tablo otomatik dolacaktır.",
    empty_fan_anom: "Örneklenen dönem boyunca fan sapması veya dengesizliği saptanmadı.",
    win_log_unavailable: "Windows Olay Günlüğü okunamadı (salt okunur sorgu başarısız veya erişim kısıtlı).",

    yes: "Evet",
    no: "Hayır",
    footer_note: "V-Control tarafından tamamen yerel ve çevrimdışı oluşturulmuştur · bykyo tasarım dili.",
    btn_coffee: "Buy Me a Coffee",
    btn_feedback: "GitHub Öneri / Geri Bildirim",
};

const EN: ReportStrings = ReportStrings {
    doc_title: "V-Control · Hall Diagnostic Center & Technical Service Report",
    subtitle: "Anonymized Local Hardware Diagnostics, Event Correlation & 5-Minute Black-Box Analysis",
    service_badge: "TECHNICAL SERVICE REPORT",
    anon_badge: "ANONYMIZED & LOCAL · OFFLINE",
    anon_note: "Privacy guarantee: Windows username, computer name, SIDs, IP addresses, and personal user paths are automatically stripped.",
    pdf_ready_label: "Automatic PDF Technical Service Report:",
    open_pdf_btn: "Open PDF Report",
    print_hint: "Print-ready via Ctrl+P",
    demo_notice: "Generated while Demo Mode was active — live sensor telemetry is simulated.",

    meta_report_id: "Report ID",
    meta_generated: "Generated (UTC)",
    meta_model: "Device Model",
    meta_board: "Board ID",
    meta_bios: "BIOS Version",
    meta_power: "Power Source",
    meta_mode: "Thermal Mode",

    kpi_verdict: "Overall Verdict",
    kpi_hall_paired: "Paired Hall Events",
    kpi_display_4101: "Display 4101 (TDR)",
    kpi_sleep_wake: "Sleep / Wake Events",
    kpi_power_cuts: "Unexpected Power Cuts",
    kpi_peak_temp: "Peak Temp (CPU / GPU)",
    kpi_perf_drop: "CPU GHz Drop",
    kpi_fan_dev: "Fan Deviations",

    sec_verdict: "1. Technical Service Summary & Root-Cause Assessment",
    sec_blackbox: "2. 5-Minute Persistent Black-Box Sampling",
    sec_blackbox_desc: "Rolling 300-second timeline of CPU/GPU temperature, CPU GHz, fan RPM, and power/lid events.",
    sec_archives: "Pre-Shutdown & Pre-Interruption Black-Box Archives",
    sec_thermal_perf: "3. Temperature, CPU GHz & Performance Drop Analysis",
    sec_fan_dev: "4. Fan Deviation & Cooling Balance Analysis",
    sec_hall_csv: "5. Historical Hall CSV Session Comparison",
    sec_monthly: "6. Monthly Comparison & Trend Analysis",
    sec_win_events: "7. Windows Display 4101 & Power / Sleep Event Log",
    sec_correlated: "Event Correlation Matrix (Hall / Black-Box ↔ Windows)",

    chart_blackbox_title: "5-Minute Black-Box · Temperature (°C) & CPU Frequency (GHz)",
    chart_fan_title: "Fan Speed (RPM) & Expected Curve Deviation",
    chart_sessions_title: "Historical Hall CSV Sessions · Peak Temp & Average GHz",
    chart_monthly_title: "Monthly Trend · Avg CPU °C, GHz & Incident Count",
    chart_no_data: "Not enough samples recorded for this chart yet.",
    legend_cpu_c: "CPU °C",
    legend_gpu_c: "GPU °C",
    legend_cpu_ghz: "CPU GHz",
    legend_fan1: "Fan 1 (Left)",
    legend_fan2: "Fan 2 (Right)",
    legend_expected: "Expected RPM",
    legend_incidents: "Incidents",
    legend_events: "Marker / Event",

    col_session: "Session",
    col_date: "Date (UTC)",
    col_mode: "Mode",
    col_duration: "Duration",
    col_samples: "Samples",
    col_lid: "Lid",
    col_blackout: "Blackout",
    col_sleep: "Sleep",
    col_paired: "Hall Pair",
    col_ghz_avg_min: "Avg / Min GHz",
    col_temp_peak: "Peak CPU/GPU",
    col_delta: "vs Baseline",
    col_status: "Status",

    col_month: "Month",
    col_sessions_cnt: "Sessions",
    col_cpu_avg_peak: "CPU Avg / Peak",
    col_gpu_avg_peak: "GPU Avg / Peak",
    col_cpu_ghz: "CPU GHz (Avg/Min)",
    col_4101: "4101",
    col_power_cut: "Power Cut",
    col_fan_anom: "Fan Dev",

    col_time: "Time (UTC)",
    col_category: "Category",
    col_hall_event: "Hall / Black-Box Event",
    col_win_event: "Windows Event",
    col_offset: "Offset",
    col_telemetry: "Telemetry",

    col_archive: "Archive",
    col_trigger: "Trigger",
    col_window: "Window (UTC)",
    col_last_state: "Last Pre-Cut State",
    col_power_match: "41 / 6008 Match",

    col_provider: "Provider",
    col_event_id: "ID",
    col_event_type: "Event Type",
    col_detail: "Anonymized Detail",

    lbl_nominal_ghz: "Nominal / P95 GHz",
    lbl_avg_min_ghz: "Average / Min GHz",
    lbl_clock_stability: "Clock Stability",
    lbl_throttle_episodes: "Thermal Throttle Episodes",
    lbl_severe_drops: "Severe Clock Drops",
    lbl_override_hits: "Thermal Overrides",
    lbl_hot_samples: "≥85°C / ≥90°C Samples",
    lbl_fw_limit_37: "Firmware Limit (ID 37)",

    lbl_fan1_stats: "Fan 1 (Avg / Min–Max)",
    lbl_fan2_stats: "Fan 2 (Avg / Min–Max)",
    lbl_max_imbalance: "Max L/R Imbalance",
    lbl_target_dev: "Target Deviation",
    lbl_stalls: "Stall Under Heat (0 RPM)",
    lbl_underspeed: "Under-Speed Events",
    lbl_overspeed: "Over-Speed at Idle",

    empty_sessions: "No historical Hall CSV sessions found yet.",
    empty_archives: "No pre-shutdown, suspend, or pre-interruption black-box archives recorded yet.",
    empty_correlated: "No correlated anomalies found between Hall/Black-Box events and Windows Display 4101 or power logs.",
    empty_win_events: "No Display 4101 or relevant sleep/power events found in the Windows System log.",
    empty_monthly: "Monthly comparison populates automatically as sessions and telemetry accumulate.",
    empty_fan_anom: "No fan deviations or imbalances were detected across sampled telemetry.",
    win_log_unavailable: "Windows Event Log could not be queried (read-only query failed or access restricted).",

    yes: "Yes",
    no: "No",
    footer_note: "Generated locally & offline by V-Control · bykyo design palette.",
    btn_coffee: "Buy Me a Coffee",
    btn_feedback: "GitHub Feedback / Issues",
};

const DE: ReportStrings = ReportStrings {
    doc_title: "V-Control · Hall-Diagnosezentrum & Technischer Servicebericht",
    subtitle: "Anonymisierte lokale Hardware-Diagnose, Ereigniskorrelation & 5-Minuten-Blackbox",
    service_badge: "TECHNISCHER SERVICEBERICHT",
    anon_badge: "ANONYMISIERT & LOKAL · OFFLINE",
    anon_note: "Datenschutzgarantie: Benutzername, Computername, SIDs, IP-Adressen und persönliche Pfade werden automatisch entfernt.",
    pdf_ready_label: "Automatischer PDF-Servicebericht:",
    open_pdf_btn: "PDF-Bericht öffnen",
    print_hint: "Druckbereit per Strg+P",
    demo_notice: "Im Demo-Modus erstellt — Live-Sensordaten sind simuliert.",

    meta_report_id: "Berichts-ID",
    meta_generated: "Erstellt (UTC)",
    meta_model: "Gerätemodell",
    meta_board: "Board-ID",
    meta_bios: "BIOS-Version",
    meta_power: "Stromquelle",
    meta_mode: "Thermomodus",

    kpi_verdict: "Gesamtbewertung",
    kpi_hall_paired: "Hall-Korrelationen",
    kpi_display_4101: "Display 4101 (TDR)",
    kpi_sleep_wake: "Ruhezustand / Aufwachen",
    kpi_power_cuts: "Stromausfälle",
    kpi_peak_temp: "Spitzentemp. (CPU / GPU)",
    kpi_perf_drop: "CPU-GHz-Abfall",
    kpi_fan_dev: "Lüfterabweichungen",

    sec_verdict: "1. Service-Zusammenfassung & Ursachenanalyse",
    sec_blackbox: "2. 5-Minuten-Blackbox-Daueraufzeichnung",
    sec_blackbox_desc: "Fortlaufende 300-Sekunden-Aufzeichnung von Temperatur, CPU-GHz, Lüfter-RPM und Ereignissen.",
    sec_archives: "Blackbox-Archive vor Abschaltung / Unterbrechung",
    sec_thermal_perf: "3. Temperatur-, CPU-GHz- & Leistungsabfallanalyse",
    sec_fan_dev: "4. Lüfterabweichungs- & Kühlungsbalance-Analyse",
    sec_hall_csv: "5. Vergleich früherer Hall-CSV-Sitzungen",
    sec_monthly: "6. Monatsvergleich & Trendanalyse",
    sec_win_events: "7. Windows Display 4101 & Energie-/Ruhezustandsereignisse",
    sec_correlated: "Ereigniskorrelationsmatrix (Hall / Blackbox ↔ Windows)",

    chart_blackbox_title: "5-Minuten-Blackbox · Temperatur (°C) & CPU-Takt (GHz)",
    chart_fan_title: "Lüfterdrehzahl (RPM) & Sollkurven-Abweichung",
    chart_sessions_title: "Hall-CSV-Sitzungen · Spitzentemperatur & Ø GHz",
    chart_monthly_title: "Monatstrend · Ø CPU °C, GHz & Vorfälle",
    chart_no_data: "Noch nicht genügend Messwerte für dieses Diagramm.",
    legend_cpu_c: "CPU °C",
    legend_gpu_c: "GPU °C",
    legend_cpu_ghz: "CPU GHz",
    legend_fan1: "Lüfter 1 (Links)",
    legend_fan2: "Lüfter 2 (Rechts)",
    legend_expected: "Soll-RPM",
    legend_incidents: "Vorfälle",
    legend_events: "Ereignis",

    col_session: "Sitzung",
    col_date: "Datum (UTC)",
    col_mode: "Modus",
    col_duration: "Dauer",
    col_samples: "Werte",
    col_lid: "Deckel",
    col_blackout: "Ausfall",
    col_sleep: "Ruhe",
    col_paired: "Hall-Paar",
    col_ghz_avg_min: "Ø / Min GHz",
    col_temp_peak: "Max CPU/GPU",
    col_delta: "vs Basis",
    col_status: "Status",

    col_month: "Monat",
    col_sessions_cnt: "Sitzungen",
    col_cpu_avg_peak: "CPU Ø / Max",
    col_gpu_avg_peak: "GPU Ø / Max",
    col_cpu_ghz: "CPU GHz (Ø/Min)",
    col_4101: "4101",
    col_power_cut: "Ausfall",
    col_fan_anom: "Lüfterabw.",

    col_time: "Zeit (UTC)",
    col_category: "Kategorie",
    col_hall_event: "Hall / Blackbox",
    col_win_event: "Windows-Ereignis",
    col_offset: "Abstand",
    col_telemetry: "Telemetrie",

    col_archive: "Archiv",
    col_trigger: "Auslöser",
    col_window: "Zeitraum (UTC)",
    col_last_state: "Letzter Zustand",
    col_power_match: "41 / 6008 Treffer",

    col_provider: "Quelle",
    col_event_id: "ID",
    col_event_type: "Ereignistyp",
    col_detail: "Anonymes Detail",

    lbl_nominal_ghz: "Nominal / P95 GHz",
    lbl_avg_min_ghz: "Ø / Min GHz",
    lbl_clock_stability: "Taktstabilität",
    lbl_throttle_episodes: "Throttling-Episoden",
    lbl_severe_drops: "Starke Taktabfälle",
    lbl_override_hits: "Thermo-Override",
    lbl_hot_samples: "≥85°C / ≥90°C Werte",
    lbl_fw_limit_37: "Firmware-Limit (ID 37)",

    lbl_fan1_stats: "Lüfter 1 (Ø / Min–Max)",
    lbl_fan2_stats: "Lüfter 2 (Ø / Min–Max)",
    lbl_max_imbalance: "Max. L/R-Differenz",
    lbl_target_dev: "Soll-Abweichung",
    lbl_stalls: "Stillstand bei Hitze",
    lbl_underspeed: "Unterdrehzahl",
    lbl_overspeed: "Überdrehzahl (Leerlauf)",

    empty_sessions: "Noch keine früheren Hall-CSV-Sitzungen gefunden.",
    empty_archives: "Noch keine Blackbox-Archive vor Abschaltung oder Ausfall vorhanden.",
    empty_correlated: "Keine korrelierten Auffälligkeiten zwischen Hall/Blackbox und Windows-Ereignissen.",
    empty_win_events: "Keine Display-4101- oder relevanten Energieereignisse im Systemprotokoll.",
    empty_monthly: "Der Monatsvergleich füllt sich automatisch mit wachsenden Daten.",
    empty_fan_anom: "Keine Lüfterabweichungen im erfassten Zeitraum festgestellt.",
    win_log_unavailable: "Windows-Ereignisprotokoll konnte nicht gelesen werden.",

    yes: "Ja",
    no: "Nein",
    footer_note: "Lokal & offline erstellt von V-Control · bykyo Farbpalette.",
    btn_coffee: "Buy Me a Coffee",
    btn_feedback: "GitHub Feedback / Issues",
};

const RU: ReportStrings = ReportStrings {
    doc_title: "V-Control · Центр диагностики Холла и технический отчёт",
    subtitle: "Анонимная локальная диагностика, сопоставление событий и 5-минутный чёрный ящик",
    service_badge: "ТЕХНИЧЕСКИЙ ОТЧЁТ ДЛЯ СЕРВИСА",
    anon_badge: "АНОНИМНО И ЛОКАЛЬНО · ОФЛАЙН",
    anon_note: "Гарантия приватности: имя пользователя, имя ПК, SID, IP-адреса и личные пути автоматически удалены.",
    pdf_ready_label: "Автоматический PDF-отчёт для сервиса:",
    open_pdf_btn: "Открыть PDF-отчёт",
    print_hint: "Готов к печати (Ctrl+P)",
    demo_notice: "Создано в демо-режиме — живые показатели датчиков смоделированы.",

    meta_report_id: "ID отчёта",
    meta_generated: "Создан (UTC)",
    meta_model: "Модель",
    meta_board: "Плата",
    meta_bios: "Версия BIOS",
    meta_power: "Питание",
    meta_mode: "Терморежим",

    kpi_verdict: "Итог",
    kpi_hall_paired: "Совпадения Холла",
    kpi_display_4101: "Display 4101 (TDR)",
    kpi_sleep_wake: "Сон / Пробуждение",
    kpi_power_cuts: "Сбои питания",
    kpi_peak_temp: "Пик темп. (ЦП / ГП)",
    kpi_perf_drop: "Падение GHz ЦП",
    kpi_fan_dev: "Откл. вентиляторов",

    sec_verdict: "1. Сводка для сервиса и оценка первопричины",
    sec_blackbox: "2. 5-минутная запись чёрного ящика",
    sec_blackbox_desc: "Непрерывное окно 300 секунд: температуры, частота ЦП, обороты вентиляторов и события.",
    sec_archives: "Архивы чёрного ящика до выключения / сбоя",
    sec_thermal_perf: "3. Анализ температур, частоты ЦП и падения производительности",
    sec_fan_dev: "4. Анализ отклонения и баланса вентиляторов",
    sec_hall_csv: "5. Сравнение прошлых сессий Hall CSV",
    sec_monthly: "6. Помесячное сравнение и тренды",
    sec_win_events: "7. Журнал Windows: Display 4101 и события питания/сна",
    sec_correlated: "Матрица сопоставления событий (Hall / Чёрный ящик ↔ Windows)",

    chart_blackbox_title: "5-минутный чёрный ящик · Температура (°C) и частота ЦП (GHz)",
    chart_fan_title: "Обороты вентиляторов (RPM) и отклонение от цели",
    chart_sessions_title: "Прошлые сессии Hall CSV · Пик температуры и средняя GHz",
    chart_monthly_title: "Помесячный тренд · Средняя ЦП °C, GHz и инциденты",
    chart_no_data: "Пока недостаточно данных для построения графика.",
    legend_cpu_c: "ЦП °C",
    legend_gpu_c: "ГП °C",
    legend_cpu_ghz: "ЦП GHz",
    legend_fan1: "Вентилятор 1",
    legend_fan2: "Вентилятор 2",
    legend_expected: "Целевой RPM",
    legend_incidents: "Инциденты",
    legend_events: "Событие",

    col_session: "Сессия",
    col_date: "Дата (UTC)",
    col_mode: "Режим",
    col_duration: "Длит.",
    col_samples: "Точки",
    col_lid: "Крышка",
    col_blackout: "Гашение",
    col_sleep: "Сон",
    col_paired: "Совп.",
    col_ghz_avg_min: "Сред / Мин GHz",
    col_temp_peak: "Пик ЦП/ГП",
    col_delta: "К базе",
    col_status: "Статус",

    col_month: "Месяц",
    col_sessions_cnt: "Сессии",
    col_cpu_avg_peak: "ЦП Сред / Пик",
    col_gpu_avg_peak: "ГП Сред / Пик",
    col_cpu_ghz: "ЦП GHz (Ср/Мин)",
    col_4101: "4101",
    col_power_cut: "Сбой пит.",
    col_fan_anom: "Вент. откл.",

    col_time: "Время (UTC)",
    col_category: "Категория",
    col_hall_event: "Событие Hall / ЧЯ",
    col_win_event: "Событие Windows",
    col_offset: "Сдвиг",
    col_telemetry: "Телеметрия",

    col_archive: "Архив",
    col_trigger: "Триггер",
    col_window: "Окно (UTC)",
    col_last_state: "Последнее состояние",
    col_power_match: "Совп. 41 / 6008",

    col_provider: "Источник",
    col_event_id: "ID",
    col_event_type: "Тип события",
    col_detail: "Анонимные детали",

    lbl_nominal_ghz: "Номинал / P95 GHz",
    lbl_avg_min_ghz: "Средняя / Мин GHz",
    lbl_clock_stability: "Стабильность частоты",
    lbl_throttle_episodes: "Эпизоды троттлинга",
    lbl_severe_drops: "Резкие просадки GHz",
    lbl_override_hits: "Термо-override",
    lbl_hot_samples: "Точки ≥85°C / ≥90°C",
    lbl_fw_limit_37: "Лимит Firmware (ID 37)",

    lbl_fan1_stats: "Вент. 1 (Ср / Мин–Макс)",
    lbl_fan2_stats: "Вент. 2 (Ср / Мин–Макс)",
    lbl_max_imbalance: "Макс. дисбаланс Л/П",
    lbl_target_dev: "Откл. от цели",
    lbl_stalls: "Остановка при нагреве",
    lbl_underspeed: "Заниженные обороты",
    lbl_overspeed: "Завышенные в простое",

    empty_sessions: "Прошлые CSV-файлы диагностики Холла пока не найдены.",
    empty_archives: "Архивы чёрного ящика перед выключением или сбоем ещё не созданы.",
    empty_correlated: "Совпадающих аномалий между Hall/чёрным ящиком и журналом Windows не найдено.",
    empty_win_events: "События Display 4101 или сна/питания в системном журнале Windows не найдены.",
    empty_monthly: "Помесячное сравнение заполняется автоматически по мере накопления данных.",
    empty_fan_anom: "Отклонения и дисбаланс вентиляторов не зафиксированы.",
    win_log_unavailable: "Не удалось прочитать журнал событий Windows.",

    yes: "Да",
    no: "Нет",
    footer_note: "Создано локально и офлайн в V-Control · палитра bykyo.",
    btn_coffee: "Buy Me a Coffee",
    btn_feedback: "GitHub Предложения / Issues",
};

const AR: ReportStrings = ReportStrings {
    doc_title: "V-Control · مركز تشخيص حساس هول والتقرير الفني للصيانة",
    subtitle: "تشخيص محلي مجهّل للعتاد، ربط الأحداث، وتحليل الصندوق الأسود لآخر 5 دقائق",
    service_badge: "تقرير فني للصيانة",
    anon_badge: "مجهّل ومحلي · دون اتصال",
    anon_note: "ضمان الخصوصية: يتم إزالة اسم المستخدم واسم الجهاز ومعرّفات SID وعناوين IP والمسارات الشخصية تلقائيًا.",
    pdf_ready_label: "تقرير PDF الفني التلقائي:",
    open_pdf_btn: "فتح تقرير PDF",
    print_hint: "جاهز للطباعة عبر Ctrl+P",
    demo_notice: "تم الإنشاء أثناء الوضع التجريبي — قراءات الحساسات الحية محاكاة.",

    meta_report_id: "معرّف التقرير",
    meta_generated: "تاريخ الإنشاء (UTC)",
    meta_model: "طراز الجهاز",
    meta_board: "معرّف اللوحة",
    meta_bios: "إصدار BIOS",
    meta_power: "مصدر الطاقة",
    meta_mode: "الوضع الحراري",

    kpi_verdict: "التقييم العام",
    kpi_hall_paired: "تطابقات هول",
    kpi_display_4101: "Display 4101 (TDR)",
    kpi_sleep_wake: "السكون / الاستيقاظ",
    kpi_power_cuts: "انقطاعات مفاجئة",
    kpi_peak_temp: "أعلى حرارة (CPU / GPU)",
    kpi_perf_drop: "هبوط تردد CPU",
    kpi_fan_dev: "انحرافات المراوح",

    sec_verdict: "1. ملخص الصيانة الفنية وتقييم السبب الجذري",
    sec_blackbox: "2. التسجيل الدائم للصندوق الأسود (5 دقائق)",
    sec_blackbox_desc: "سجل مستمر لآخر 300 ثانية للحرارة وتردد المعالج وسرعة المراوح وأحداث الطاقة والغطاء.",
    sec_archives: "أرشيف الصندوق الأسود قبل الإيقاف / الانقطاع",
    sec_thermal_perf: "3. تحليل الحرارة وتردد المعالج وهبوط الأداء",
    sec_fan_dev: "4. تحليل انحراف المراوح وتوازن التبريد",
    sec_hall_csv: "5. مقارنة جلسات Hall CSV السابقة",
    sec_monthly: "6. المقارنة الشهرية واتجاه الأداء",
    sec_win_events: "7. سجل أحداث Windows: Display 4101 والطاقة والسكون",
    sec_correlated: "مصفوفة ربط الأحداث (Hall / الصندوق الأسود ↔ Windows)",

    chart_blackbox_title: "الصندوق الأسود (5 دقائق) · الحرارة (°C) وتردد المعالج (GHz)",
    chart_fan_title: "سرعة المراوح (RPM) والانحراف عن المنحنى",
    chart_sessions_title: "جلسات Hall CSV السابقة · أعلى حرارة ومتوسط التردد",
    chart_monthly_title: "الاتجاه الشهري · متوسط حرارة CPU والتردد والحوادث",
    chart_no_data: "لا توجد عينات كافية لهذا الرسم البياني بعد.",
    legend_cpu_c: "CPU °C",
    legend_gpu_c: "GPU °C",
    legend_cpu_ghz: "CPU GHz",
    legend_fan1: "مروحة 1 (يسار)",
    legend_fan2: "مروحة 2 (يمين)",
    legend_expected: "السرعة المستهدفة",
    legend_incidents: "الحوادث",
    legend_events: "حدث / علامة",

    col_session: "الجلسة",
    col_date: "التاريخ (UTC)",
    col_mode: "الوضع",
    col_duration: "المدة",
    col_samples: "العينات",
    col_lid: "الغطاء",
    col_blackout: "انطفاء",
    col_sleep: "سكون",
    col_paired: "تطابق",
    col_ghz_avg_min: "متوسط / أدنى GHz",
    col_temp_peak: "أعلى CPU/GPU",
    col_delta: "الفرق",
    col_status: "الحالة",

    col_month: "الشهر",
    col_sessions_cnt: "الجلسات",
    col_cpu_avg_peak: "CPU متوسط / ذروة",
    col_gpu_avg_peak: "GPU متوسط / ذروة",
    col_cpu_ghz: "CPU GHz (متوسط/أدنى)",
    col_4101: "4101",
    col_power_cut: "انقطاع",
    col_fan_anom: "انحراف مروحة",

    col_time: "الوقت (UTC)",
    col_category: "الفئة",
    col_hall_event: "حدث هول / الصندوق الأسود",
    col_win_event: "حدث Windows",
    col_offset: "الفارق",
    col_telemetry: "القياسات",

    col_archive: "الأرشيف",
    col_trigger: "المُحفّز",
    col_window: "النطاق الزمني (UTC)",
    col_last_state: "آخر حالة قبل الانقطاع",
    col_power_match: "تطابق 41 / 6008",

    col_provider: "المصدر",
    col_event_id: "المعرّف",
    col_event_type: "نوع الحدث",
    col_detail: "تفاصيل مجهّلة",

    lbl_nominal_ghz: "التردد الاسمي / P95",
    lbl_avg_min_ghz: "المتوسط / الأدنى",
    lbl_clock_stability: "استقرار التردد",
    lbl_throttle_episodes: "نوبات الاختناق الحراري",
    lbl_severe_drops: "هبوط حاد في التردد",
    lbl_override_hits: "تجاوز حراري",
    lbl_hot_samples: "عينات ≥85°C / ≥90°C",
    lbl_fw_limit_37: "تقييد Firmware (ID 37)",

    lbl_fan1_stats: "مروحة 1 (متوسط / أدنى–أعلى)",
    lbl_fan2_stats: "مروحة 2 (متوسط / أدنى–أعلى)",
    lbl_max_imbalance: "أقصى فرق يسار/يمين",
    lbl_target_dev: "انحراف عن الهدف",
    lbl_stalls: "توقف تحت الحرارة",
    lbl_underspeed: "سرعة غير كافية",
    lbl_overspeed: "سرعة مفرطة بالخمول",

    empty_sessions: "لم يتم العثور على جلسات Hall CSV سابقة بعد.",
    empty_archives: "لا توجد أرشيفات صندوق أسود قبل الإيقاف أو الانقطاع بعد.",
    empty_correlated: "لم يتم العثور على أعطال مرتبطة بين أحداث هول وسجل Windows.",
    empty_win_events: "لم يتم العثور على أحداث Display 4101 أو سكون/طاقة في سجل النظام.",
    empty_monthly: "تمتلئ المقارنة الشهرية تلقائيًا مع تراكم البيانات.",
    empty_fan_anom: "لم يتم رصد أي انحراف أو عدم توازن في المراوح.",
    win_log_unavailable: "تعذر قراءة سجل أحداث Windows.",

    yes: "نعم",
    no: "لا",
    footer_note: "تم إنشاؤه محليًا ودون اتصال بواسطة V-Control · لوحة ألوان bykyo.",
    btn_coffee: "Buy Me a Coffee",
    btn_feedback: "اقتراحات وملاحظات GitHub",
};
