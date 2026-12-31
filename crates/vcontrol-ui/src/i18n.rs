//! Localization: Twelve languages with instant switching.

use serde::{Deserialize, Serialize};
use vcontrol_core::catalog::{Advice, HpService};
use vcontrol_core::control::{Feature, GpuPower, MuxMode};
use vcontrol_core::protocol::ThermalMode;

pub const URL_BUY_ME_A_COFFEE: &str = "https://buymeacoffee.com/bykyo";
pub const URL_GITHUB_ISSUES: &str = "https://github.com/conquERROR76/V-Control/issues";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Lang {
    #[default]
    Tr,
    En,
    De,
    Ru,
    Ar,
    Sl,
    Es,
    Zh,
    Pt,
    PtBr,
    Fr,
    Hi,
}
#[path = "ar.rs"]
mod ar;
#[path = "de.rs"]
mod de;
#[path = "es.rs"]
mod es;
#[path = "fr.rs"]
mod fr;
#[path = "hi.rs"]
mod hi;
#[path = "pt.rs"]
mod pt;
#[path = "pt_br.rs"]
mod pt_br;
#[path = "ru.rs"]
mod ru;
#[path = "sl.rs"]
mod sl;
#[path = "zh.rs"]
mod zh;

pub const LANG_COUNT: usize = 12;

impl Lang {
    pub const ALL: [Self; LANG_COUNT] = [
        Self::Tr,
        Self::En,
        Self::De,
        Self::Ru,
        Self::Ar,
        Self::Sl,
        Self::Es,
        Self::Zh,
        Self::Pt,
        Self::PtBr,
        Self::Fr,
        Self::Hi,
    ];
    pub fn code(self) -> &'static str {
        [
            "TR", "EN", "DE", "RU", "AR", "SL", "ES", "ZH", "PT", "PT-BR", "FR", "HI",
        ][self as usize]
    }
    pub fn name(self) -> &'static str {
        [
            "Türkçe",
            "English",
            "Deutsch",
            "Русский",
            "العربية",
            "Slovenščina",
            "Español",
            "中文",
            "Português",
            "Português (BR)",
            "Français",
            "हिन्दी",
        ][self as usize]
    }
    pub fn pick(self, t: [&'static str; LANG_COUNT]) -> &'static str {
        t[self as usize]
    }
}

pub struct Strings {
    pub window_title: &'static str,
    pub window_title_demo: &'static str,
    pub tray_show: &'static str,
    pub first_close_notice: &'static str,
    pub shutdown_failed: &'static str,
    pub tray_quit: &'static str,
    pub tray_profiles: &'static str,
    pub tray_fan_presets: &'static str,

    // Tabs
    pub tab_status: &'static str,
    pub tab_fans: &'static str,
    pub tab_profiles: &'static str,
    pub tab_keyboard: &'static str,
    pub tab_gpu: &'static str,
    pub tab_unbloat: &'static str,
    pub tab_settings: &'static str,

    pub demo_badge: &'static str,
    pub demo_banner: &'static str,
    pub demo_sim_override: &'static str,
    pub demo_sim_locked: &'static str,

    pub status_connected: &'static str,
    pub status_connecting: &'static str,
    pub status_offline: &'static str,
    pub status_security_error: &'static str,
    pub status_demo: &'static str,

    pub report_device: &'static str,
    pub retry_connect: &'static str,
    pub start_service: &'static str,
    pub dismiss: &'static str,

    pub offline_title: &'static str,
    pub offline_body: &'static str,
    pub security_title: &'static str,

    // Feature gating
    pub feature_locked_prefix: &'static str,
    pub feature_locked_hint: &'static str,
    pub feature_verified: &'static str,
    pub feature_locked: &'static str,
    pub verify_button: &'static str,

    // Status page
    pub section_hardware: &'static str,
    pub board_label: &'static str,
    pub bios_label: &'static str,
    pub badge_read_only: &'static str,
    pub badge_verified: &'static str,
    pub badge_unknown: &'static str,
    pub metric_cpu_temp: &'static str,
    pub metric_gpu_temp: &'static str,
    pub metric_gpu_power: &'static str,
    pub metric_mode: &'static str,
    pub metric_fan_left: &'static str,
    pub metric_fan_right: &'static str,
    pub thermal_mode_label: &'static str,
    pub mode_auto: &'static str,
    pub mode_performance: &'static str,
    pub mode_max: &'static str,
    pub thermal_verified_hint: &'static str,
    pub section_temp_history: &'static str,
    pub temp_history_subtitle: &'static str,
    pub legend_cpu: &'static str,
    pub legend_gpu: &'static str,
    pub legend_override: &'static str,
    pub section_features_overview: &'static str,

    // Thermal override
    pub override_active_title: &'static str,
    pub override_active_body: &'static str,
    pub override_standby_note: &'static str,

    // Fans page
    pub section_fan_control: &'static str,
    pub fan_left_title: &'static str,
    pub fan_right_title: &'static str,
    pub fan_mode_auto: &'static str,
    pub fan_mode_max: &'static str,
    pub fan_mode_manual: &'static str,
    pub fan_mode_curve: &'static str,
    pub fan_linked: &'static str,
    pub fan_unlinked: &'static str,
    pub fan_swap_lr: &'static str,
    pub fan_swapped_badge: &'static str,
    pub fan_manual_apply: &'static str,
    pub fan_rpm_range_hint: &'static str,
    pub fan_curve_title: &'static str,
    pub fan_curve_hint: &'static str,
    pub fan_curve_add_pt: &'static str,
    pub fan_curve_del_pt: &'static str,
    pub fan_curve_reset: &'static str,
    pub fan_curve_apply: &'static str,
    pub fan_curve_selected: &'static str,
    pub fan_auto_desc: &'static str,
    pub fan_max_desc: &'static str,

    // Profiles page
    pub section_profiles: &'static str,
    pub profiles_subtitle: &'static str,
    pub profile_builtin_badge: &'static str,
    pub profile_custom_badge: &'static str,
    pub profile_apply: &'static str,
    pub profile_active: &'static str,
    pub profile_delete: &'static str,
    pub profile_save_title: &'static str,
    pub profile_name_placeholder: &'static str,
    pub profile_save_btn: &'static str,
    pub profile_quiet_name: &'static str,
    pub profile_quiet_desc: &'static str,
    pub profile_balanced_name: &'static str,
    pub profile_balanced_desc: &'static str,
    pub profile_perf_name: &'static str,
    pub profile_perf_desc: &'static str,
    pub profile_max_name: &'static str,
    pub profile_max_desc: &'static str,
    pub section_power_autoswitch: &'static str,
    pub power_source_label: &'static str,
    pub power_ac: &'static str,
    pub power_battery: &'static str,
    pub power_unknown: &'static str,
    pub power_on_ac_label: &'static str,
    pub power_on_battery_label: &'static str,

    // Keyboard page
    pub section_keyboard: &'static str,
    pub kb_power_label: &'static str,
    pub kb_on: &'static str,
    pub kb_off: &'static str,
    pub kb_all_zones: &'static str,
    pub kb_zone_prefix: &'static str,
    pub kb_color_presets: &'static str,
    pub kb_theme_presets: &'static str,
    pub kb_apply: &'static str,

    // GPU page
    pub section_gpu_power: &'static str,
    pub gpu_power_desc: &'static str,
    pub gpu_base_title: &'static str,
    pub gpu_base_desc: &'static str,
    pub gpu_extra_title: &'static str,
    pub gpu_extra_desc: &'static str,
    pub gpu_boost_title: &'static str,
    pub gpu_boost_desc: &'static str,
    pub section_mux: &'static str,
    pub mux_reboot_warning: &'static str,
    pub mux_hybrid_title: &'static str,
    pub mux_hybrid_desc: &'static str,
    pub mux_discrete_title: &'static str,
    pub mux_discrete_desc: &'static str,
    pub mux_modal_title: &'static str,
    pub mux_modal_body: &'static str,
    pub mux_modal_confirm: &'static str,

    // UnbloatHP page
    pub section_unbloat: &'static str,
    pub ram_saved_label: &'static str,
    pub ram_active_label: &'static str,
    pub btn_disable_recommended: &'static str,
    pub btn_rollback_all: &'static str,
    pub advice_disable: &'static str,
    pub advice_optional: &'static str,
    pub svc_running: &'static str,
    pub svc_disabled: &'static str,
    pub svc_stopped: &'static str,
    pub svc_not_installed: &'static str,
    pub svc_unverified: &'static str,
    pub btn_disable: &'static str,
    pub btn_restore: &'static str,
    pub btn_unavailable: &'static str,
    pub modal_title: &'static str,
    pub modal_body: &'static str,
    pub modal_snapshot_note: &'static str,
    pub modal_cancel: &'static str,
    pub modal_confirm: &'static str,
    pub modal_nothing_to_disable: &'static str,

    // Settings page
    pub section_settings_general: &'static str,
    pub setting_language: &'static str,
    pub setting_startup: &'static str,
    pub setting_startup_hint: &'static str,
    pub setting_close_behavior: &'static str,
    pub setting_close_tray: &'static str,
    pub setting_start_minimized: &'static str,
    pub section_settings_tray: &'static str,
    pub setting_tray_mode: &'static str,
    pub setting_tray_single: &'static str,
    pub setting_tray_two: &'static str,
    pub setting_tray_slot1: &'static str,
    pub setting_tray_slot2: &'static str,
    pub setting_tray_temp: &'static str,
    pub setting_tray_temp_off: &'static str,
    pub setting_tray_temp_cpu: &'static str,
    pub setting_tray_temp_gpu: &'static str,
    pub setting_tray_preview: &'static str,
    pub setting_swap_fans: &'static str,
    pub setting_enabled: &'static str,
    pub setting_disabled: &'static str,
    pub section_settings_about: &'static str,
    pub setting_memory_label: &'static str,
    pub setting_boards_label: &'static str,
    pub fan_orientation_hint: &'static str,
    pub setting_update_auto: &'static str,
    pub btn_check_updates: &'static str,
    pub btn_open_release: &'static str,
    pub update_checking: &'static str,
    pub update_up_to_date: &'static str,
    pub update_available: &'static str,
    pub update_failed: &'static str,

    // Footer
    pub footer_tagline: &'static str,
    pub btn_buy_me_a_coffee: &'static str,
    pub btn_github_feedback: &'static str,

    // Toasts
    pub toast_probe_copied: &'static str,
    pub toast_probe_clipboard_failed: &'static str,
    pub toast_probe_offline: &'static str,
    pub toast_mode_updated: &'static str,
    pub toast_fans_updated: &'static str,
    pub toast_profile_applied: &'static str,
    pub toast_profile_saved: &'static str,
    pub toast_profile_deleted: &'static str,
    pub toast_keyboard_updated: &'static str,
    pub toast_gpu_updated: &'static str,
    pub toast_mux_updated: &'static str,
    pub toast_service_disabled: &'static str,
    pub toast_service_restored: &'static str,
    pub toast_recommended_done: &'static str,
    pub toast_rollback_done: &'static str,
    pub toast_startup_updated: &'static str,
    pub toast_startup_demo_note: &'static str,
    pub toast_busy: &'static str,
    pub toast_invalid_rpm: &'static str,
    pub toast_enter_profile_name: &'static str,

    // v0.0.8 additions
    pub kb_type_label: &'static str,
    pub kb_type_four_zone: &'static str,
    pub kb_type_single_rgb: &'static str,
    pub kb_type_single_white: &'static str,
    pub kb_single_white_hint: &'static str,
    pub setting_tray_two_temps: &'static str,
    pub setting_omen_key: &'static str,
    pub setting_omen_toggle: &'static str,
    pub setting_omen_cycle: &'static str,
    pub setting_omen_custom: &'static str,
    pub setting_omen_target_placeholder: &'static str,
    pub btn_browse: &'static str,
    pub profile_export: &'static str,
    pub profile_import: &'static str,
    pub update_notify_title: &'static str,
}

const TR: Strings = Strings {
    window_title: "V-Control — Donanım & UnbloatHP",
    window_title_demo: "V-Control — Donanım & UnbloatHP [DEMO]",
    tray_show: "V-Control'ü aç",
    tray_quit: "V-Control'ü kapat",
    first_close_notice: "V-Control arka planda çalışıyor. Tamamen kapatmak için simgeye sağ tıkla > V-Control'ü kapat.",
    shutdown_failed: "Fan denetiminin BIOS'a güvenle devredildiği doğrulanamadı. V-Control çalışmaya devam ediyor.",
    tray_profiles: "Profiller",
    tray_fan_presets: "Fan Ön Ayarları",

    tab_status: "Durum",
    tab_fans: "Fanlar",
    tab_profiles: "Profiller",
    tab_keyboard: "Klavye",
    tab_gpu: "GPU",
    tab_unbloat: "UnbloatHP",
    tab_settings: "Ayarlar",

    demo_badge: "DEMO",
    demo_banner: "DEMO MODU — Veriler simülasyondur; gerçek donanıma veya servislere dokunulmaz.",
    demo_sim_override: "Termal Koruma",
    demo_sim_locked: "Doğrulanmamış",

    status_connected: "Servis Bağlı",
    status_connecting: "Bağlanıyor...",
    status_offline: "Servis Çalışmıyor",
    status_security_error: "Güvenlik Hatası",
    status_demo: "Demo Verisi",

    report_device: "Cihazımı Raporla",
    retry_connect: "Tekrar Dene",
    start_service: "Servisi Başlat",
    dismiss: "Kapat",

    offline_title: "VControlSvc servisi çalışmıyor",
    offline_body: "Donanım okumak veya HP servislerini yönetmek için arka plan servisi (VControlSvc) çalışıyor olmalıdır. Arayüz standart yetkiyle çalışır; doğrudan sisteme dokunmaz.",
    security_title: "IPC güvenlik doğrulaması başarısız",

    feature_locked_prefix: "Özellik kilitli:",
    feature_locked_hint: "Bu kart/BIOS için henüz doğrulanmadı. Etkinleştirmek için yönetici olarak `vcontrol-service.exe verify` çalıştırın.",
    feature_verified: "Doğrulandı",
    feature_locked: "Kilitli",
    verify_button: "Doğrula",

    section_hardware: "Donanım ve Termal Mod",
    board_label: "Anakart",
    bios_label: "BIOS",
    badge_read_only: "Salt-Okunur (Güvenli Mod)",
    badge_verified: "Yazma Doğrulandı",
    badge_unknown: "Bağlantı Bekleniyor",
    metric_cpu_temp: "CPU Sıcaklık",
    metric_gpu_temp: "GPU Sıcaklık",
    metric_gpu_power: "GPU Güç",
    metric_mode: "Termal Mod",
    metric_fan_left: "Sol Fan",
    metric_fan_right: "Sağ Fan",
    thermal_mode_label: "Termal Mod Seçimi",
    mode_auto: "Auto",
    mode_performance: "Performance",
    mode_max: "Max",
    thermal_verified_hint: "Auto seçimi 3 adımlı güvenli BIOS el devri uygular.",
    section_temp_history: "Sıcaklık Geçmişi (CPU / GPU)",
    temp_history_subtitle: "Son 2 dakikalık canlı sensör grafiği · Kesikli çizgiler termal koruma eşiklerini gösterir (CPU 90°C / GPU 84°C).",
    legend_cpu: "CPU",
    legend_gpu: "GPU",
    legend_override: "Koruma Eşiği",
    section_features_overview: "Doğrulanmış Donanım Özellikleri",

    override_active_title: "TERMAL KORUMA AKTİF — Fanlar Maksimum Hızda Kilitli",
    override_active_body: "CPU ≥ 90°C veya GPU ≥ 84°C eşiği aşıldı. Donanım güvenliği için manuel ve eğri ayarları geçici olarak devre dışı bırakıldı.",
    override_standby_note: "Güvenlik eşiği: CPU ≥ 90°C veya GPU ≥ 84°C olduğunda servis fanları otomatik maksimuma alır. 0 RPM asla gönderilmez.",

    section_fan_control: "Çift Fan Kontrolü",
    fan_left_title: "Sol Fan (L)",
    fan_right_title: "Sağ Fan (R)",
    fan_mode_auto: "Auto (BIOS)",
    fan_mode_max: "Max",
    fan_mode_manual: "Manuel RPM",
    fan_mode_curve: "Özel Eğri",
    fan_linked: "Bağlı (Senkron)",
    fan_unlinked: "Bağımsız",
    fan_swap_lr: "Sol / Sağ Değiştir",
    fan_swapped_badge: "Sol↔Sağ Ters",
    fan_manual_apply: "RPM Uygula",
    fan_rpm_range_hint: "Güvenli aralık: 2000 – 6100 RPM · Kaydırıcıyı sürükleyin veya sayı kutusuna yazıp Enter'a basın.",
    fan_curve_title: "Fan Eğrisi",
    fan_curve_hint: "Noktaları sürükleyerek sıcaklık–RPM eğrisini düzenleyin (CPU/GPU'dan sıcak olanı baz alınır).",
    fan_curve_add_pt: "+ Nokta",
    fan_curve_del_pt: "- Sil",
    fan_curve_reset: "Varsayılan",
    fan_curve_apply: "Eğriyi Uygula",
    fan_curve_selected: "Seçili nokta",
    fan_auto_desc: "BIOS kendi termal tablosuna göre her iki fanı otomatik yönetir.",
    fan_max_desc: "Her iki fan maksimum güvenli hıza alınır. Yoğun yük veya oyun sırasında etkilidir.",

    section_profiles: "Performans Profilleri",
    profiles_subtitle: "Tek tıkla termal mod, fan eğrisi ve GPU güç seviyesini birlikte uygulayın.",
    profile_builtin_badge: "Yerleşik",
    profile_custom_badge: "Özel",
    profile_apply: "Uygula",
    profile_active: "Aktif",
    profile_delete: "Sil",
    profile_save_title: "Mevcut Ayarları Yeni Profil Olarak Kaydet",
    profile_name_placeholder: "Profil adı yazın (örn. Gece, Yayın)...",
    profile_save_btn: "Profili Kaydet",
    profile_quiet_name: "Sessiz (Quiet)",
    profile_quiet_desc: "Auto termal · Düşük devirli sessiz eğri · GPU Base",
    profile_balanced_name: "Dengeli (Balanced)",
    profile_balanced_desc: "Auto termal · Otomatik BIOS fan · GPU Extra",
    profile_perf_name: "Performans (Performance)",
    profile_perf_desc: "Performance termal · Agresif fan eğrisi · GPU Boost",
    profile_max_name: "Maksimum (Max)",
    profile_max_desc: "Max termal · Maksimum fan hızı · GPU Boost",
    section_power_autoswitch: "Güç Kaynağına Göre Otomatik Geçiş (AC / Pil)",
    power_source_label: "Mevcut Güç",
    power_ac: "Prizde (AC)",
    power_battery: "Pilde",
    power_unknown: "Bilinmiyor",
    power_on_ac_label: "Prizde (AC) Profili",
    power_on_battery_label: "Pilde Profili",

    section_keyboard: "Klavye Aydınlatması (4 Bölge RGB)",
    kb_power_label: "Aydınlatma Durumu",
    kb_on: "Açık",
    kb_off: "Kapalı",
    kb_all_zones: "Tüm Bölgeler",
    kb_zone_prefix: "Bölge",
    kb_color_presets: "Renk Ön Ayarları",
    kb_theme_presets: "Çok Bölgeli Temalar",
    kb_apply: "Klavyeye Uygula",

    section_gpu_power: "GPU Güç Seviyesi (TGP / Dynamic Boost)",
    gpu_power_desc: "NVIDIA ekran kartı için termal güç bütçesini belirler.",
    gpu_base_title: "Base (Temel)",
    gpu_base_desc: "Standart temel TGP. Daha serin ve sessiz çalışma, pilde ideal.",
    gpu_extra_title: "Extra (Özel TGP)",
    gpu_extra_desc: "Yükseltilmiş özel TGP limiti. Dengeli oyun performansı.",
    gpu_boost_title: "Boost (Dynamic Boost / PPAB)",
    gpu_boost_desc: "Özel TGP + NVIDIA Dynamic Boost. Maksimum GPU performansı.",
    section_mux: "MUX Anahtarı (Grafik Modu)",
    mux_reboot_warning: "ÖNEMLİ: MUX modu değişikliği yalnızca bilgisayarı yeniden başlattıktan (reboot) sonra etkinleşir.",
    mux_hybrid_title: "Hybrid (Optimus)",
    mux_hybrid_desc: "Dahili ve harici GPU birlikte çalışır. Pil ömrü için önerilir.",
    mux_discrete_title: "Discrete (Yalnızca dGPU)",
    mux_discrete_desc: "Ekran doğrudan harici GPU'ya bağlanır. En düşük gecikme ve maksimum FPS.",
    mux_modal_title: "MUX Modunu Değiştir (Yeniden Başlatma Gerekir)",
    mux_modal_body: "MUX anahtarını değiştirmek üzeresiniz. Bu değişiklik BIOS düzeyinde kaydedilir ve sistem yeniden başlatılmadan etkinleşmez. Devam etmek istiyor musunuz?",
    mux_modal_confirm: "Değiştir ve Kaydet",

    section_unbloat: "UnbloatHP — HP Servis Yöneticisi",
    ram_saved_label: "Kazanılan RAM",
    ram_active_label: "Aktif HP RAM",
    btn_disable_recommended: "Önerilenleri Kapat",
    btn_rollback_all: "Tümünü Geri Al",
    advice_disable: "Önerilen",
    advice_optional: "İsteğe Bağlı",
    svc_running: "Çalışıyor",
    svc_disabled: "Devre Dışı",
    svc_stopped: "Durduruldu",
    svc_not_installed: "Kurulu Değil",
    svc_unverified: "Doğrulanamadı",
    btn_disable: "Devre Dışı Bırak",
    btn_restore: "Geri Yükle",
    btn_unavailable: "Kullanılamaz",
    modal_title: "Önerilen Servisleri Devre Dışı Bırak",
    modal_body: "Aşağıdaki yalnızca 'Önerilen' olarak işaretlenmiş doğrulanmış HP telemetri/tanılama servisleri devre dışı bırakılacak:",
    modal_snapshot_note: "Değişiklikten önce otomatik yedek (snapshot) alınır. İstediğiniz zaman 'Tümünü Geri Al' ile eski haline döndürebilirsiniz.",
    modal_cancel: "İptal",
    modal_confirm: "Onayla ve Kapat",
    modal_nothing_to_disable: "Devre dışı bırakılacak aktif önerilen servis bulunamadı.",

    section_settings_general: "Genel Uygulama Ayarları",
    setting_language: "Uygulama Dili",
    setting_startup: "Windows ile Başlat (Kullanıcı Düzeyi)",
    setting_startup_hint: "HKCU\\...\\Run üzerinden yönetici yetkisi gerektirmeden başlar.",
    setting_close_behavior: "Kapatma (X) Davranışı",
    setting_close_tray: "Tepsiye Küçült",
    setting_start_minimized: "Başlangıçta Tepsiye Küçült",
    section_settings_tray: "Sistem Tepsisi (Tray) Düzeni",
    setting_tray_mode: "Tepsi Simge Düzeni",
    setting_tray_single: "Tek Logo Simgesi",
    setting_tray_two: "İki Fan Simgesi (Canlı RPM)",
    setting_tray_slot1: "1. Tepsi Simgesi",
    setting_tray_slot2: "2. Tepsi Simgesi",
    setting_tray_temp: "Tepsi Sıcaklık Simgesi",
    setting_tray_temp_off: "Kapalı",
    setting_tray_temp_cpu: "CPU °C",
    setting_tray_temp_gpu: "GPU °C",
    setting_tray_preview: "Canlı Tepsi Önizlemesi",
    setting_swap_fans: "Sol / Sağ Fan Yerini Değiştir",
    setting_enabled: "Açık",
    setting_disabled: "Kapalı",
    section_settings_about: "Uygulama ve Kaynak Kullanımı",
    setting_memory_label: "Arayüz Bellek Kullanımı (Working Set)",
    setting_boards_label: "Anakart Veritabanı",
    fan_orientation_hint: "Klavye başındaki kullanıcıya göre: Sol el = Sol Fan · Sağ el = Sağ Fan",
    setting_update_auto: "Başlangıçta Güncelleme Kontrolü",
    btn_check_updates: "Güncellemeleri Kontrol Et",
    btn_open_release: "Yeni Sürümü Aç",
    update_checking: "GitHub sürümleri kontrol ediliyor...",
    update_up_to_date: "Güncel",
    update_available: "Yeni sürüm mevcut",
    update_failed: "Kontrol edilemedi (çevrimdışı)",

    footer_tagline: concat!("v",env!("CARGO_PKG_VERSION")," · Sürücüsüz (WMI + NVML) · bykyo"),
    btn_buy_me_a_coffee: "Buy Me a Coffee",
    btn_github_feedback: "GitHub Öneri / Geri Bildirim",

    toast_probe_copied: "Donanım raporu (JSON) panoya kopyalandı ve GitHub Issues açıldı.",
    toast_probe_clipboard_failed: "Rapor alındı ancak panoya kopyalanamadı; GitHub Issues açıldı.",
    toast_probe_offline: "Rapor oluşturmak için VControlSvc servisi çalışıyor olmalıdır.",
    toast_mode_updated: "Termal mod güncellendi.",
    toast_fans_updated: "Fan ayarları uygulandı.",
    toast_profile_applied: "Profil uygulandı.",
    toast_profile_saved: "Özel profil kaydedildi.",
    toast_profile_deleted: "Özel profil silindi.",
    toast_keyboard_updated: "Klavye aydınlatması güncellendi.",
    toast_gpu_updated: "GPU güç seviyesi güncellendi.",
    toast_mux_updated: "MUX modu kaydedildi. Etkinleşmesi için bilgisayarı yeniden başlatın.",
    toast_service_disabled: "Servis devre dışı bırakıldı.",
    toast_service_restored: "Servis geri yüklendi.",
    toast_recommended_done: "Önerilen HP servisleri devre dışı bırakıldı.",
    toast_rollback_done: "Tüm HP servisleri son yedekten geri yüklendi.",
    toast_startup_updated: "Windows başlangıç ayarı güncellendi.",
    toast_startup_demo_note: "Demo modunda gerçek Windows kayıt defterine yazılmaz (simüle edildi).",
    toast_busy: "Önceki işlem tamamlanıyor, lütfen bekleyin...",
    toast_invalid_rpm: "RPM değeri 2000 ile 6100 arasında olmalıdır.",
    toast_enter_profile_name: "Lütfen bir profil adı girin.",
    kb_type_label: "Klavye Tipi",
    kb_type_four_zone: "4 Bölgeli RGB",
    kb_type_single_rgb: "Tek Bölge RGB",
    kb_type_single_white: "Tek Beyaz Işık",
    kb_single_white_hint: "Tek renkli klavye modu: yalnızca Açık / Kapalı komutu gönderilir.",
    setting_tray_two_temps: "İki Sıcaklık (CPU+GPU)",
    setting_omen_key: "OMEN Tuşu",
    setting_omen_toggle: "V-Control Aç/Gizle",
    setting_omen_cycle: "Profil Değiştir",
    setting_omen_custom: "Özel Uygulama / Dosya",
    setting_omen_target_placeholder: "Uygulama yolu (.exe), dosya veya URL (https://...)",
    btn_browse: "Gözat...",
    profile_export: "Dışa Aktar",
    profile_import: "Dosyadan İçe Aktar",
    update_notify_title: "V-Control Güncellemesi Hazır",
};

const EN: Strings = Strings {
    window_title: "V-Control — Hardware & UnbloatHP",
    window_title_demo: "V-Control — Hardware & UnbloatHP [DEMO]",
    tray_show: "Open V-Control",
    tray_quit: "Quit V-Control",
    first_close_notice: "V-Control is running in the background. Right-click the tray icon > Quit V-Control to shut it down completely.",
    shutdown_failed: "The safe return of fan control to the BIOS could not be verified. V-Control is still running.",
    tray_profiles: "Profiles",
    tray_fan_presets: "Fan Presets",

    tab_status: "Status",
    tab_fans: "Fans",
    tab_profiles: "Profiles",
    tab_keyboard: "Keyboard",
    tab_gpu: "GPU",
    tab_unbloat: "UnbloatHP",
    tab_settings: "Settings",

    demo_badge: "DEMO",
    demo_banner: "DEMO MODE — All hardware and service telemetry shown is simulated; nothing real is modified.",
    demo_sim_override: "Thermal Override",
    demo_sim_locked: "Unverified State",

    status_connected: "Service Connected",
    status_connecting: "Connecting...",
    status_offline: "Service Not Running",
    status_security_error: "Security Error",
    status_demo: "Demo Data",

    report_device: "Report my device",
    retry_connect: "Retry",
    start_service: "Start Service",
    dismiss: "Dismiss",

    offline_title: "VControlSvc service is not running",
    offline_body: "The privileged background service (VControlSvc) must be running to read telemetry or manage HP services. This UI runs unprivileged and never touches hardware directly.",
    security_title: "IPC security verification failed",

    feature_locked_prefix: "Feature locked:",
    feature_locked_hint: "Not yet verified for this board/BIOS. Run `vcontrol-service.exe verify` as administrator to verify and enable.",
    feature_verified: "Verified",
    feature_locked: "Locked",
    verify_button: "Verify",

    section_hardware: "Hardware & Thermal Mode",
    board_label: "Board",
    bios_label: "BIOS",
    badge_read_only: "Read-Only (Safe Mode)",
    badge_verified: "Write Verified",
    badge_unknown: "Waiting for Service",
    metric_cpu_temp: "CPU Temp",
    metric_gpu_temp: "GPU Temp",
    metric_gpu_power: "GPU Power",
    metric_mode: "Thermal Mode",
    metric_fan_left: "Left Fan",
    metric_fan_right: "Right Fan",
    thermal_mode_label: "Thermal Mode",
    mode_auto: "Auto",
    mode_performance: "Performance",
    mode_max: "Max",
    thermal_verified_hint: "Selecting Auto performs the 3-step safe BIOS handback.",
    section_temp_history: "Temperature History (CPU / GPU)",
    temp_history_subtitle: "Live 2-minute sensor history · Dashed lines mark safety override thresholds (CPU 90°C / GPU 84°C).",
    legend_cpu: "CPU",
    legend_gpu: "GPU",
    legend_override: "Override Limit",
    section_features_overview: "Verified Hardware Features",

    override_active_title: "THERMAL OVERRIDE ACTIVE — Fans Locked at Maximum",
    override_active_body: "CPU ≥ 90°C or GPU ≥ 84°C exceeded. Manual and custom curve settings are temporarily overridden for safety.",
    override_standby_note: "Safety guard: if CPU ≥ 90°C or GPU ≥ 84°C, the service automatically forces maximum fan speed. 0 RPM is never sent.",

    section_fan_control: "Dual Fan Control",
    fan_left_title: "Left Fan (L)",
    fan_right_title: "Right Fan (R)",
    fan_mode_auto: "Auto (BIOS)",
    fan_mode_max: "Max",
    fan_mode_manual: "Manual RPM",
    fan_mode_curve: "Custom Curve",
    fan_linked: "Linked",
    fan_unlinked: "Independent",
    fan_swap_lr: "Swap Left / Right",
    fan_swapped_badge: "L↔R Swapped",
    fan_manual_apply: "Apply RPM",
    fan_rpm_range_hint: "Safe range: 2000 – 6100 RPM · Drag sliders or click the number box, type RPM, and press Enter.",
    fan_curve_title: "Fan Curve",
    fan_curve_hint: "Drag points to edit each fan's temp–RPM curve (driven by the hotter of CPU and GPU).",
    fan_curve_add_pt: "+ Point",
    fan_curve_del_pt: "- Remove",
    fan_curve_reset: "Reset",
    fan_curve_apply: "Apply Curve",
    fan_curve_selected: "Selected point",
    fan_auto_desc: "BIOS controls both fans automatically using its built-in thermal table.",
    fan_max_desc: "Both fans run at maximum safe speed. Ideal for heavy sustained load or gaming.",

    section_profiles: "Performance Profiles",
    profiles_subtitle: "Apply thermal mode, fan behavior, and GPU power level together in one click.",
    profile_builtin_badge: "Built-in",
    profile_custom_badge: "Custom",
    profile_apply: "Apply",
    profile_active: "Active",
    profile_delete: "Delete",
    profile_save_title: "Save Current Settings as New Profile",
    profile_name_placeholder: "Enter profile name (e.g. Night, Stream)...",
    profile_save_btn: "Save Profile",
    profile_quiet_name: "Quiet",
    profile_quiet_desc: "Auto thermal · Gentle low-noise curve · GPU Base",
    profile_balanced_name: "Balanced",
    profile_balanced_desc: "Auto thermal · Automatic BIOS fans · GPU Extra",
    profile_perf_name: "Performance",
    profile_perf_desc: "Performance thermal · Aggressive fan curve · GPU Boost",
    profile_max_name: "Max",
    profile_max_desc: "Max thermal · Maximum fan speed · GPU Boost",
    section_power_autoswitch: "Auto-Switch on AC vs Battery",
    power_source_label: "Power Source",
    power_ac: "AC Power",
    power_battery: "Battery",
    power_unknown: "Unknown",
    power_on_ac_label: "On AC Power",
    power_on_battery_label: "On Battery",

    section_keyboard: "Keyboard Lighting (4-Zone RGB)",
    kb_power_label: "Backlight Power",
    kb_on: "On",
    kb_off: "Off",
    kb_all_zones: "All Zones",
    kb_zone_prefix: "Zone",
    kb_color_presets: "Color Presets",
    kb_theme_presets: "Multi-Zone Themes",
    kb_apply: "Apply to Keyboard",

    section_gpu_power: "GPU Power Level (TGP / Dynamic Boost)",
    gpu_power_desc: "Controls the thermal power budget of the discrete NVIDIA GPU.",
    gpu_base_title: "Base",
    gpu_base_desc: "Standard base TGP. Cooler and quieter, ideal for battery.",
    gpu_extra_title: "Extra (Custom TGP)",
    gpu_extra_desc: "Increased custom TGP limit for balanced gaming.",
    gpu_boost_title: "Boost (Dynamic Boost / PPAB)",
    gpu_boost_desc: "Custom TGP plus NVIDIA Dynamic Boost for peak GPU output.",
    section_mux: "MUX Switch (Graphics Mode)",
    mux_reboot_warning: "IMPORTANT: Changing MUX mode only takes effect after rebooting the laptop.",
    mux_hybrid_title: "Hybrid (Optimus)",
    mux_hybrid_desc: "Uses iGPU and dGPU together. Recommended for battery life.",
    mux_discrete_title: "Discrete (dGPU Only)",
    mux_discrete_desc: "Routes display directly to dGPU for lowest latency and peak FPS.",
    mux_modal_title: "Switch MUX Mode (Reboot Required)",
    mux_modal_body: "You are about to change the MUX switch mode. This is saved at BIOS level and will not take effect until you reboot Windows. Continue?",
    mux_modal_confirm: "Switch & Save",

    section_unbloat: "UnbloatHP — HP Service Manager",
    ram_saved_label: "RAM Saved",
    ram_active_label: "Active HP RAM",
    btn_disable_recommended: "Disable Recommended",
    btn_rollback_all: "Rollback All",
    advice_disable: "Recommended",
    advice_optional: "Optional",
    svc_running: "Running",
    svc_disabled: "Disabled",
    svc_stopped: "Stopped",
    svc_not_installed: "Not Installed",
    svc_unverified: "Unverified",
    btn_disable: "Disable",
    btn_restore: "Restore",
    btn_unavailable: "Unavailable",
    modal_title: "Disable Recommended Services",
    modal_body: "The following verified HP telemetry/diagnostics services marked 'Recommended' will be disabled:",
    modal_snapshot_note: "A snapshot is saved automatically before changes. You can restore everything anytime via 'Rollback All'.",
    modal_cancel: "Cancel",
    modal_confirm: "Confirm & Disable",
    modal_nothing_to_disable: "No active recommended services remain to disable.",

    section_settings_general: "General Application Settings",
    setting_language: "Application Language",
    setting_startup: "Start with Windows (Per-User)",
    setting_startup_hint: "Uses HKCU\\...\\Run — requires no administrator elevation.",
    setting_close_behavior: "Close Button (X) Behaviour",
    setting_close_tray: "Minimize to Tray",
    setting_start_minimized: "Start Minimized to Tray",
    section_settings_tray: "System Tray Layout",
    setting_tray_mode: "Tray Icon Layout",
    setting_tray_single: "Single Logo Icon",
    setting_tray_two: "Two Fan Icons (Live RPM)",
    setting_tray_slot1: "Tray Icon 1",
    setting_tray_slot2: "Tray Icon 2",
    setting_tray_temp: "Temperature Tray Icon",
    setting_tray_temp_off: "Off",
    setting_tray_temp_cpu: "CPU °C",
    setting_tray_temp_gpu: "GPU °C",
    setting_tray_preview: "Live Tray Preview",
    setting_swap_fans: "Swap Left / Right Fans",
    setting_enabled: "On",
    setting_disabled: "Off",
    section_settings_about: "About & Memory Footprint",
    setting_memory_label: "UI Memory Usage (Working Set)",
    setting_boards_label: "Board Database",
    fan_orientation_hint: "Seated keyboard view: Left hand = Left Fan · Right hand = Right Fan",
    setting_update_auto: "Check Updates on Startup",
    btn_check_updates: "Check for Updates",
    btn_open_release: "Open Release",
    update_checking: "Checking GitHub releases...",
    update_up_to_date: "Up to date",
    update_available: "Update available",
    update_failed: "Check failed (offline)",

    footer_tagline: concat!("v",env!("CARGO_PKG_VERSION")," · Driverless (WMI + NVML) · bykyo"),
    btn_buy_me_a_coffee: "Buy Me a Coffee",
    btn_github_feedback: "GitHub Feedback",

    toast_probe_copied: "Hardware probe JSON copied to clipboard and GitHub Issues opened.",
    toast_probe_clipboard_failed: "Probe succeeded, but clipboard copy failed; GitHub Issues opened.",
    toast_probe_offline: "VControlSvc must be running to collect a hardware probe.",
    toast_mode_updated: "Thermal mode updated.",
    toast_fans_updated: "Fan settings applied.",
    toast_profile_applied: "Profile applied.",
    toast_profile_saved: "Custom profile saved.",
    toast_profile_deleted: "Custom profile deleted.",
    toast_keyboard_updated: "Keyboard lighting updated.",
    toast_gpu_updated: "GPU power level updated.",
    toast_mux_updated: "MUX mode saved. Reboot Windows for the change to take effect.",
    toast_service_disabled: "Service disabled.",
    toast_service_restored: "Service restored.",
    toast_recommended_done: "Recommended HP services disabled.",
    toast_rollback_done: "All HP services restored from snapshot.",
    toast_startup_updated: "Start with Windows setting updated.",
    toast_startup_demo_note: "Demo mode does not modify the real Windows registry (simulated).",
    toast_busy: "Previous operation in progress, please wait...",
    toast_invalid_rpm: "RPM must be between 2000 and 6100.",
    toast_enter_profile_name: "Please enter a profile name.",
    kb_type_label: "Keyboard Type",
    kb_type_four_zone: "4-Zone RGB",
    kb_type_single_rgb: "Single-Zone RGB",
    kb_type_single_white: "Single White",
    kb_single_white_hint: "Single-color backlight mode: only On / Off power is sent.",
    setting_tray_two_temps: "Two Temps (CPU+GPU)",
    setting_omen_key: "OMEN Key",
    setting_omen_toggle: "Toggle V-Control",
    setting_omen_cycle: "Cycle Profile",
    setting_omen_custom: "Custom App / File",
    setting_omen_target_placeholder: "App path (.exe), file, or URL (https://...)",
    btn_browse: "Browse...",
    profile_export: "Export",
    profile_import: "Import File",
    update_notify_title: "V-Control Update Available",
};

pub fn strings(lang: Lang) -> &'static Strings {
    match lang {
        Lang::Tr => &TR,
        Lang::En => &EN,
        Lang::De => &de::TEXT,
        Lang::Ru => &ru::TEXT,
        Lang::Ar => &ar::TEXT,
        Lang::Sl => &sl::TEXT,
        Lang::Es => &es::TEXT,
        Lang::Zh => &zh::TEXT,
        Lang::Pt => &pt::TEXT,
        Lang::PtBr => &pt_br::TEXT,
        Lang::Fr => &fr::TEXT,
        Lang::Hi => &hi::TEXT,
    }
}

pub fn service_effect(svc: &HpService, lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => svc.effect_tr,
        Lang::En => svc.effect_en,
        _ => match svc.name {
            "HpTouchpointAnalyticsService" => lang.pick([
                svc.effect_tr,
                svc.effect_en,
                "Nutzungs- und Gerätedaten an HP. Kein Funktionsverlust erwartet.",
                "Передаёт данные об устройстве в HP. Потери функций не ожидается.",
                "يرسل بيانات الاستخدام والجهاز إلى HP. لا يُتوقع فقدان وظائف.",
                "Pošilja podatke o uporabi in napravi družbi HP. Izguba funkcij ni pričakovana.",
                "Envía datos de uso y dispositivo a HP. No se espera pérdida de funciones.",
                "向 HP 发送使用与设备数据，通常不影响任何功能。",
                "Envia dados de utilização e do dispositivo à HP. Sem perda de funções esperada.",
                "Envia dados de uso e do aparelho à HP. Sem perda de funções esperada.",
                "Envoie des données d’utilisation et d’appareil à HP. Aucune perte de fonction attendue.",
                "HP को उपयोग और डिवाइस डेटा भेजता है। किसी सुविधा के नुकसान की आशंका नहीं।",
            ]),
            "HPDiagsCap" => lang.pick([
                svc.effect_tr,
                svc.effect_en,
                "Hardwaretests in HP Support Assistant können ausfallen.",
                "Тесты оборудования в HP Support Assistant могут перестать работать.",
                "قد تتوقف اختبارات الأجهزة في HP Support Assistant.",
                "Preizkusi strojne opreme v HP Support Assistant morda ne bodo delovali.",
                "Las pruebas de hardware en HP Support Assistant pueden dejar de funcionar.",
                "HP Support Assistant 中的硬件检测可能无法运行。",
                "Os testes de hardware no HP Support Assistant podem deixar de funcionar.",
                "Os testes de hardware no HP Support Assistant podem parar de funcionar.",
                "Les tests matériels de HP Support Assistant peuvent ne plus fonctionner.",
                "HP Support Assistant में हार्डवेयर परीक्षण बंद हो सकते हैं।",
            ]),
            "HPNetworkCap" => lang.pick([
                svc.effect_tr,
                svc.effect_en,
                "OMEN Network Booster entfällt. Internet bleibt verfügbar.",
                "Отключает OMEN Network Booster. Интернет останется доступен.",
                "يتوقف OMEN Network Booster ويبقى الإنترنت متاحًا.",
                "Onemogoči OMEN Network Booster. Internet ostane na voljo.",
                "Desactiva OMEN Network Booster. Internet sigue funcionando con normalidad.",
                "停用 OMEN Network Booster，网络连接保持正常。",
                "Desativa o OMEN Network Booster. A Internet continua disponível.",
                "Desativa o OMEN Network Booster. A internet continua funcionando normalmente.",
                "Désactive OMEN Network Booster. Internet reste disponible.",
                "OMEN Network Booster बंद होता है। इंटरनेट सामान्य रूप से चलता रहेगा।",
            ]),
            "HPAppHelperCap" => lang.pick([
                svc.effect_tr,
                svc.effect_en,
                "Einige Funktionen von HP Support Assistant und OMEN Gaming Hub entfallen.",
                "Часть функций HP Support Assistant и OMEN Gaming Hub отключится.",
                "قد تتعطل بعض وظائف HP Support Assistant وOMEN Gaming Hub.",
                "Nekatere funkcije HP Support Assistant in OMEN Gaming Hub ne bodo delovale.",
                "Algunas funciones de HP Support Assistant y OMEN Gaming Hub dejarán de funcionar.",
                "HP Support Assistant 和 OMEN Gaming Hub 的部分功能将不可用。",
                "Algumas funções do HP Support Assistant e do OMEN Gaming Hub deixarão de funcionar.",
                "Alguns recursos do HP Support Assistant e do OMEN Gaming Hub deixarão de funcionar.",
                "Certaines fonctions de HP Support Assistant et OMEN Gaming Hub ne fonctionneront plus.",
                "HP Support Assistant और OMEN Gaming Hub की कुछ सुविधाएँ बंद हो सकती हैं।",
            ]),
            "HPSysInfoCap" => lang.pick([
                svc.effect_tr,
                svc.effect_en,
                "HP-Apps erkennen das Gerät eventuell nicht mehr.",
                "Приложения HP могут не распознать устройство.",
                "قد يتعذر على تطبيقات HP التعرف على الجهاز.",
                "Aplikacije HP morda ne bodo več prepoznale naprave.",
                "Es posible que las aplicaciones de HP no reconozcan el equipo.",
                "HP 应用可能无法识别设备信息。",
                "As aplicações HP podem deixar de reconhecer o dispositivo.",
                "Os aplicativos da HP podem não reconhecer o aparelho.",
                "Les applications HP risquent de ne plus reconnaître l’appareil.",
                "HP ऐप्स डिवाइस को पहचानने में विफल हो सकते हैं।",
            ]),
            "HPOmenCap" => lang.pick([
                svc.effect_tr,
                svc.effect_en,
                "OMEN Gaming Hub verliert Leistungs- und Lichtsteuerung.",
                "В OMEN Gaming Hub отключится управление мощностью и подсветкой.",
                "يتوقف التحكم بالأداء والإضاءة في OMEN Gaming Hub.",
                "OMEN Gaming Hub izgubi nadzor zmogljivosti in osvetlitve.",
                "OMEN Gaming Hub perderá el control de rendimiento e iluminación.",
                "OMEN Gaming Hub 将失去性能与灯光控制功能。",
                "O OMEN Gaming Hub perde o controlo de desempenho e iluminação.",
                "O OMEN Gaming Hub perde o controle de desempenho e iluminação.",
                "OMEN Gaming Hub perdra le contrôle des performances et de l’éclairage.",
                "OMEN Gaming Hub में प्रदर्शन और लाइटिंग नियंत्रण बंद हो जाएगा।",
            ]),
            _ => svc.effect_en,
        },
    }
}

pub fn advice_label(advice: Advice, lang: Lang) -> &'static str {
    let s = strings(lang);
    match advice {
        Advice::Disable => s.advice_disable,
        Advice::Optional => s.advice_optional,
    }
}

pub fn thermal_mode_label(mode: Option<ThermalMode>, lang: Lang) -> &'static str {
    let s = strings(lang);
    match mode {
        Some(ThermalMode::Auto) => s.mode_auto,
        Some(ThermalMode::Performance) => s.mode_performance,
        Some(ThermalMode::Max) => s.mode_max,
        None => "—",
    }
}

pub fn gpu_power_label(level: Option<GpuPower>, lang: Lang) -> &'static str {
    let s = strings(lang);
    match level {
        Some(GpuPower::Base) => s.gpu_base_title,
        Some(GpuPower::Extra) => s.gpu_extra_title,
        Some(GpuPower::Boost) => s.gpu_boost_title,
        None => "—",
    }
}

pub fn mux_label(mode: Option<MuxMode>, lang: Lang) -> &'static str {
    let s = strings(lang);
    match mode {
        Some(MuxMode::Hybrid) => s.mux_hybrid_title,
        Some(MuxMode::Discrete) => s.mux_discrete_title,
        None => "—",
    }
}

pub fn feature_name(feature: Feature, lang: Lang) -> &'static str {
    match (feature, lang) {
        (Feature::Thermal, Lang::Tr) => "Termal Mod",
        (Feature::Thermal, Lang::En) => "Thermal Mode",
        (Feature::Fan, Lang::Tr) => "Fan Kontrolü",
        (Feature::Fan, Lang::En) => "Fan Control",
        (Feature::GpuPower, Lang::Tr) => "GPU Güç",
        (Feature::GpuPower, Lang::En) => "GPU Power",
        (Feature::Keyboard, Lang::Tr) => "Klavye RGB",
        (Feature::Keyboard, Lang::En) => "Keyboard RGB",
        (Feature::Mux, Lang::Tr) => "MUX Anahtarı",
        (Feature::Mux, Lang::En) => "MUX Switch",
        (Feature::Thermal, _) => strings(lang).thermal_mode_label,
        (Feature::Fan, _) => strings(lang).tab_fans,
        (Feature::GpuPower, _) => strings(lang).metric_gpu_power,
        (Feature::Keyboard, _) => strings(lang).tab_keyboard,
        (Feature::Mux, _) => "MUX",
    }
}

pub fn feature_locked_reason(feature: Feature, lang: Lang) -> String {
    let s = strings(lang);
    format!(
        "{} {} — {}",
        s.feature_locked_prefix,
        feature_name(feature, lang),
        s.feature_locked_hint
    )
}

pub fn profile_label(name: &str, lang: Lang) -> &str {
    let s = strings(lang);
    match name {
        "Quiet" => s.profile_quiet_name,
        "Balanced" => s.profile_balanced_name,
        "Performance" => s.profile_perf_name,
        "Max" => s.profile_max_name,
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_language_is_turkish_with_utf8_characters() {
        assert_eq!(Lang::default(), Lang::Tr);
        let tr = strings(Lang::Tr);
        assert!(tr.section_unbloat.contains('ö') || tr.btn_disable_recommended.contains('Ö'));
        assert!(tr.btn_rollback_all.contains('ü'));
        assert!(tr.btn_disable.contains('ş'));
        assert!(tr.report_device.contains('ı'));
        assert_eq!(tr.tray_quit, "V-Control'ü kapat");
        assert_eq!(strings(Lang::En).tray_quit, "Quit V-Control");
        for lang in Lang::ALL {
            let s = strings(lang);
            assert!(s.first_close_notice.contains(s.tray_quit));
            assert!(s.first_close_notice.encode_utf16().count() < 256);
            assert!(s.shutdown_failed.contains("BIOS"));
        }
        assert!(tr
            .feature_locked_hint
            .contains("vcontrol-service.exe verify"));
        assert!(strings(Lang::En)
            .feature_locked_hint
            .contains("vcontrol-service.exe verify"));
        assert_ne!(Lang::Tr, Lang::En);
    }
}
