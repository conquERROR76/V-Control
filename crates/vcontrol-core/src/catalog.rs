//! The only Windows services V-Control may ever modify. Exact names, no patterns.
//! `hpatchmon` and `shpamsvc` are Windows services and must never appear here.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Advice {
    /// Telemetry or diagnostics: safe to disable for most users.
    Disable,
    /// Disable only if the named HP feature is not used.
    Optional,
}

#[derive(Debug, Clone, Copy)]
pub struct HpService {
    pub name: &'static str,
    pub advice: Advice,
    pub effect_tr: &'static str,
    pub effect_en: &'static str,
}

pub const HP_SERVICES: &[HpService] = &[
    HpService { name: "HpTouchpointAnalyticsService", advice: Advice::Disable,
        effect_tr: "HP'ye kullanım ve sağlık verisi gönderen telemetri. Kapatınca bir özellik kaybı beklenmez.",
        effect_en: "Telemetry that sends usage and health data to HP. No feature loss expected." },
    HpService { name: "HPDiagsCap", advice: Advice::Disable,
        effect_tr: "HP tanılama köprüsü. HP Support Assistant donanım testleri çalışmayabilir.",
        effect_en: "HP diagnostics bridge. HP Support Assistant hardware tests may stop working." },
    HpService { name: "HPNetworkCap", advice: Advice::Optional,
        effect_tr: "HP ağ özellikleri (OMEN Network Booster). İnternet bağlantısını etkilemez.",
        effect_en: "HP network features (OMEN Network Booster). Internet access is not affected." },
    HpService { name: "HPAppHelperCap", advice: Advice::Optional,
        effect_tr: "HP uygulamalarının yardımcı servisi. HP Support Assistant ve OMEN Gaming Hub eksik çalışır.",
        effect_en: "Helper for HP apps. HP Support Assistant and OMEN Gaming Hub lose features." },
    HpService { name: "HPSysInfoCap", advice: Advice::Optional,
        effect_tr: "HP uygulamalarına sistem bilgisi verir. HP uygulamaları cihazı tanıyamayabilir.",
        effect_en: "Provides system info to HP apps. HP apps may fail to identify the device." },
    HpService { name: "HPOmenCap", advice: Advice::Optional,
        effect_tr: "OMEN Gaming Hub donanım köprüsü. Kapatınca Gaming Hub performans ve ışık ayarları çalışmaz.",
        effect_en: "OMEN Gaming Hub hardware bridge. Gaming Hub performance and lighting controls stop working." },
];

pub fn lookup(name: &str) -> Option<&'static HpService> {
    HP_SERVICES.iter().find(|s| s.name.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_services_are_never_listed() {
        assert!(super::lookup("hpatchmon").is_none());
        assert!(super::lookup("shpamsvc").is_none());
        assert!(super::lookup("hpomencap").is_some());
    }
}
