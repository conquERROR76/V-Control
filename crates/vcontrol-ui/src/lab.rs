use crate::{
    i18n::{self, Lang},
    state::AppState,
    win_util::{to_wide_null, PowerSource},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf, time::Instant};
use vcontrol_core::control::{evaluate_single_curve as rpm, Keyboard, Profile};
use windows::{
    core::{w, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        System::Threading::*,
        UI::{
            Controls::Dialogs::*,
            Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
            Shell::ShellExecuteW,
            WindowsAndMessaging::*,
        },
    },
};
#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub board: String,
    pub bios: String,
    pub selected: String,
    pub rules: BTreeMap<String, String>,
    pub auto: bool,
    pub night: usize,
    pub hold: usize,
    pub single: usize,
    pub double: usize,
    pub thermal: bool,
    pub timeout: usize,
    pub keep: bool,
    pub battery: bool,
}
#[derive(Default)]
pub struct Automation {
    pub waiting: u8,
    pub pressed: Option<Instant>,
    pub checked: bool,
    pub previous: Option<String>,
    pub last: Option<String>,
    pub candidate: Option<String>,
    pub original: Option<Keyboard>,
    pub sent: Option<Keyboard>,
    pub sent_at: Option<Instant>,
}
const TEXT: [[&str; 12]; 28] = [
    [
        "Enerji ve ekran",
        "Power and display",
        "Energie und Anzeige",
        "Питание и дисплей",
        "الطاقة والشاشة",
        "Energija in zaslon",
        "Energía y pantalla",
        "电源与显示",
        "Energia e ecrã",
        "Energia e tela",
        "Énergie et affichage",
        "पावर और डिस्प्ले",
    ],
    [
        "Tanı ve doğrulama",
        "Diagnostics and verification",
        "Diagnose und Prüfung",
        "Диагностика и проверка",
        "التشخيص والتحقق",
        "Diagnostika in preverjanje",
        "Diagnóstico y verificación",
        "诊断与验证",
        "Diagnóstico e verificação",
        "Diagnóstico e verificação",
        "Diagnostic et vérification",
        "निदान और सत्यापन",
    ],
    [
        "Profiller ve kurallar",
        "Profiles and rules",
        "Profile und Regeln",
        "Профили и правила",
        "الملفات والقواعد",
        "Profili in pravila",
        "Perfiles y reglas",
        "配置与规则",
        "Perfis e regras",
        "Perfis e regras",
        "Profils et règles",
        "प्रोफ़ाइल और नियम",
    ],
    [
        "OMEN tuşu ve aydınlatma",
        "OMEN key and lighting",
        "OMEN-Taste und Licht",
        "Клавиша OMEN и подсветка",
        "زر OMEN والإضاءة",
        "Tipka OMEN in osvetlitev",
        "Tecla OMEN e iluminación",
        "OMEN 键与背光",
        "Tecla OMEN e iluminação",
        "Tecla OMEN e iluminação",
        "Touche OMEN et éclairage",
        "OMEN कुंजी और लाइटिंग",
    ],
    [
        "Pil sağlığı ve adaptör",
        "Battery and adapter",
        "Akku und Netzteil",
        "Батарея и адаптер",
        "البطارية والشاحن",
        "Baterija in napajalnik",
        "Batería y adaptador",
        "电池与适配器",
        "Bateria e adaptador",
        "Bateria e carregador",
        "Batterie et adaptateur",
        "बैटरी और एडाप्टर",
    ],
    [
        "GPU kullanan uygulamalar",
        "GPU applications",
        "GPU-Prozesse",
        "Приложения GPU",
        "تطبيقات الرسوميات",
        "Aplikacije z GPU",
        "Aplicaciones con GPU",
        "GPU 占用程序",
        "Aplicações GPU",
        "Aplicativos usando GPU",
        "Applications GPU",
        "GPU उपयोग करने वाले ऐप्स",
    ],
    [
        "Oyun göstergesi",
        "Game overlay",
        "Spielanzeige",
        "Игровой оверлей",
        "مؤشرات اللعب",
        "Prekrivni prikaz igre",
        "Superposición de juego",
        "游戏浮窗",
        "Sobreposição de jogo",
        "Sobreposição de jogo",
        "Overlay de jeu",
        "गेम ओवरले",
    ],
    [
        "Pil 60 Hz / Priz maks.",
        "Battery 60 Hz / AC max",
        "Akku 60 Hz / Netz Max.",
        "Батарея 60 Гц / сеть макс.",
        "بطارية 60 هرتز / شاحن أقصى",
        "Baterija 60 Hz / AC maks.",
        "Batería 60 Hz / AC máx.",
        "电池 60 Hz / 插电最高",
        "Bateria 60 Hz / AC máx.",
        "Bateria 60 Hz / AC máx.",
        "Batterie 60 Hz / secteur max",
        "बैटरी 60 Hz / AC अधिकतम",
    ],
    [
        "CPU Boost otomatik",
        "Auto CPU boost",
        "CPU-Boost automatisch",
        "Автоускорение CPU",
        "تعزيز المعالج تلقائيًا",
        "Samodejni CPU Boost",
        "CPU Boost automático",
        "自动 CPU 睿频",
        "CPU Boost automático",
        "CPU Boost automático",
        "CPU Boost auto",
        "ऑटो CPU बूस्ट",
    ],
    [
        "Geçici kapak koruması",
        "Temporary lid protection",
        "Temporärer Deckelschutz",
        "Временная защита крышки",
        "حماية الغطاء المؤقتة",
        "Začasna zaščita pokrova",
        "Protección temporal de tapa",
        "临时合盖保护",
        "Proteção temporária da tampa",
        "Proteção temporária da tampa",
        "Protection temporaire du capot",
        "अस्थायी लिड सुरक्षा",
    ],
    [
        "Hall analizi ve servis raporu",
        "Hall and service report",
        "Hall- und Servicebericht",
        "Анализ Холла и отчёт",
        "تحليل هول والتقرير",
        "Hall analiza in servisno poročilo",
        "Análisis Hall e informe",
        "霍尔分析与服务报告",
        "Análise Hall e relatório",
        "Análise Hall e relatório",
        "Analyse Hall et rapport",
        "हॉल विश्लेषण और सेवा रिपोर्ट",
    ],
    [
        "Doğrulama sihirbazı",
        "Verification wizard",
        "Prüfassistent",
        "Мастер проверки",
        "معالج التحقق",
        "Čarovnik za preverjanje",
        "Asistente de verificación",
        "验证向导",
        "Assistente de verificação",
        "Assistente de verificação",
        "Assistant de vérification",
        "सत्यापन विज़ार्ड",
    ],
    [
        "Çift fan sağlık testi",
        "Dual fan health test",
        "Beide Lüfter prüfen",
        "Проверка вентиляторов",
        "اختبار المروحتين",
        "Test obeh ventilatorjev",
        "Prueba de doble ventilador",
        "双风扇健康检测",
        "Teste das duas ventoinhas",
        "Teste das duas ventoinhas",
        "Test des deux ventilateurs",
        "डुअल फ़ैन स्वास्थ्य परीक्षण",
    ],
    [
        "Cihaz uyumluluğu",
        "Device compatibility",
        "Gerätekompatibilität",
        "Совместимость",
        "التوافق",
        "Združljivost naprave",
        "Compatibilidad del equipo",
        "设备兼容性",
        "Compatibilidade",
        "Compatibilidade",
        "Compatibilité",
        "डिवाइस संगतता",
    ],
    [
        "Kart bilgisini dışa aktar",
        "Export board info",
        "Board-Daten exportieren",
        "Экспорт данных платы",
        "تصدير معلومات اللوحة",
        "Izvozi podatke plošče",
        "Exportar datos de placa",
        "导出主板信息",
        "Exportar dados da placa",
        "Exportar dados da placa",
        "Exporter infos carte",
        "बोर्ड जानकारी निर्यात करें",
    ],
    [
        "Eğriyi geçmişte dene",
        "Simulate fan curves",
        "Kurven simulieren",
        "Проверить кривые",
        "محاكاة المنحنيات",
        "Simuliraj krivulje",
        "Simular curvas",
        "模拟风扇曲线",
        "Simular curvas",
        "Simular curvas",
        "Simuler les courbes",
        "फ़ैन कर्व सिमुलेट करें",
    ],
    [
        "Profil",
        "Profile",
        "Profil",
        "Профиль",
        "الملف",
        "Profil",
        "Perfil",
        "配置",
        "Perfil",
        "Perfil",
        "Profil",
        "प्रोफ़ाइल",
    ],
    [
        "Profili dışa aktar",
        "Export profile",
        "Profil exportieren",
        "Экспорт профиля",
        "تصدير الملف",
        "Izvozi profil",
        "Exportar perfil",
        "导出配置",
        "Exportar perfil",
        "Exportar perfil",
        "Exporter le profil",
        "प्रोफ़ाइल निर्यात करें",
    ],
    [
        "Profil içe aktar",
        "Import profile",
        "Profil importieren",
        "Импорт профиля",
        "استيراد الملف",
        "Uvozi profil",
        "Importar perfil",
        "导入配置",
        "Importar perfil",
        "Importar perfil",
        "Importer un profil",
        "प्रोफ़ाइल आयात करें",
    ],
    [
        "EXE eşleştir / kaldır",
        "Assign / unassign EXE",
        "EXE zuordnen / lösen",
        "Привязать / убрать EXE",
        "ربط أو إزالة EXE",
        "Dodeli / odstrani EXE",
        "Asignar / quitar EXE",
        "关联 / 取消关联 EXE",
        "Associar / remover EXE",
        "Vincular / remover EXE",
        "Associer / retirer EXE",
        "EXE जोड़ें / हटाएँ",
    ],
    [
        "Uygulama profilleri",
        "App profiles",
        "App-Profile",
        "Профили программ",
        "ملفات التطبيقات",
        "Profili aplikacij",
        "Perfiles por app",
        "应用配置",
        "Perfis de aplicações",
        "Perfis de aplicativos",
        "Profils d’applications",
        "ऐप प्रोफ़ाइल",
    ],
    [
        "Gece",
        "Night",
        "Nacht",
        "Ночь",
        "الليل",
        "Noč",
        "Noche",
        "夜间",
        "Noite",
        "Noite",
        "Nuit",
        "रात",
    ],
    [
        "Tek basış",
        "Single press",
        "Einmal",
        "Одно нажатие",
        "ضغطة واحدة",
        "En klik",
        "Pulsación simple",
        "单击",
        "Toque simples",
        "Toque único",
        "Appui simple",
        "सिंगल प्रेस",
    ],
    [
        "Çift basış",
        "Double press",
        "Zweimal",
        "Двойное нажатие",
        "ضغطتان",
        "Dvojni klik",
        "Doble pulsación",
        "双击",
        "Duplo toque",
        "Toque duplo",
        "Double appui",
        "डबल प्रेस",
    ],
    [
        "Isıya göre RGB",
        "Thermal RGB",
        "Temperatur-RGB",
        "RGB по температуре",
        "لون حسب الحرارة",
        "Toplotni RGB",
        "RGB térmico",
        "温控 RGB",
        "RGB térmico",
        "RGB térmico",
        "RGB thermique",
        "थर्मल RGB",
    ],
    [
        "Boşta ışığı kapat",
        "Idle timeout",
        "Licht aus nach",
        "Гасить через",
        "إطفاء بعد",
        "Izklop v mirovanju",
        "Apagar al inactivo",
        "空闲关闭背光",
        "Desligar em inatividade",
        "Apagar ao ficar ocioso",
        "Extinction si inactif",
        "निष्क्रिय समय-सीमा",
    ],
    [
        "Işığı açık tut",
        "Keep light on",
        "Licht anlassen",
        "Не гасить свет",
        "إبقاء الإضاءة",
        "Ohrani osvetlitev",
        "Mantener luz encendida",
        "保持背光常亮",
        "Manter luz ligada",
        "Manter luz ligada",
        "Garder allumé",
        "लाइट चालू रखें",
    ],
    [
        "Pilde ışığı kapat",
        "Lights off on battery",
        "Akkubetrieb ohne Licht",
        "Без света от батареи",
        "إطفاء على البطارية",
        "Izklopi luč na bateriji",
        "Sin luz en batería",
        "电池模式关灯",
        "Sem luz na bateria",
        "Apagar na bateria",
        "Éteindre sur batterie",
        "बैटरी पर लाइट बंद",
    ],
];
pub fn sections(l: Lang) -> [&'static str; 4] {
    std::array::from_fn(|i| l.pick(TEXT[i]))
}
pub fn selected(s: &AppState) -> String {
    s.find_profile(&s.settings.lab.selected)
        .map_or_else(|| "Balanced".into(), |p| p.name)
}
pub fn summary(s: &AppState) -> String {
    let l = s.lang();
    let Some(st) = &s.status else {
        return l
            .pick([
                "Servis bağlı değil · Hall raporları ve Windows araçları kullanılabilir",
                "Offline · Hall reports and Windows tools available",
                "Offline · Hall-Berichte und Windows-Tools verfügbar",
                "Автономно · Доступны отчёты Холла и средства Windows",
                "غير متصل · تتوفر تقارير هول وأدوات ويندوز",
                "Brez povezave · Na voljo so Hall poročila in orodja Windows",
                "Sin conexión · Informes Hall y herramientas de Windows disponibles",
                "离线 · 可使用霍尔报告与 Windows 工具",
                "Offline · Relatórios Hall e ferramentas Windows disponíveis",
                "Offline · Relatórios Hall e ferramentas do Windows disponíveis",
                "Hors ligne · Rapports Hall et outils Windows disponibles",
                "ऑफ़लाइन · हॉल रिपोर्ट और Windows उपकरण उपलब्ध हैं",
            ])
            .into();
    };
    let text = if s.bios_changed {
        l.pick([
            "BIOS değişti · Yeniden doğrula",
            "BIOS changed · Verify again",
            "BIOS geändert · Erneut prüfen",
            "BIOS изменён · Повторите проверку",
            "تغير BIOS · أعد التحقق",
            "BIOS spremenjen · Znova preveri",
            "BIOS cambiado · Verifica de nuevo",
            "BIOS 已变更 · 请重新验证",
            "BIOS alterado · Verificar novamente",
            "BIOS alterado · Verificar novamente",
            "BIOS modifié · Vérifier à nouveau",
            "BIOS बदला गया · पुनः सत्यापित करें",
        ])
    } else {
        i18n::strings(l).section_features_overview
    };
    format!(
        "{}   /   BIOS {}      ·      {}   {}/5",
        st.board_id,
        st.bios_version,
        text,
        st.features.len()
    )
}
pub fn enabled(s: &AppState, i: usize) -> bool {
    let c = &s.settings.lab;
    match i {
        0..=5 => s.switches[i],
        28 => s.switches[6],
        16 => c.auto,
        17 => c.night != 0,
        20 => c.thermal,
        21 => c.timeout != 0,
        22 => c.keep,
        23 => c.battery,
        _ => false,
    }
}
pub fn label(s: &AppState, i: usize) -> String {
    let l = s.lang();
    let c = &s.settings.lab;
    let t = i18n::strings(l);
    let extra = match i {
        12 => i18n::profile_label(&selected(s), l).to_owned(),
        16 => c.rules.len().to_string(),
        17 => ["—", "22–07", "23–08", "00–08", "20–06"][c.night % 5].into(),
        18 | 19 | 24 => [
            if i == 18 { "V-Control" } else { "—" },
            t.tray_profiles,
            t.mode_max,
            t.mode_auto,
            "Lab",
        ][if i == 18 {
            c.single
        } else if i == 24 {
            c.hold
        } else {
            c.double
        } % 5]
            .into(),
        21 => format!("{} s", [0, 30, 60, 180, 300][c.timeout % 5]),
        _ => String::new(),
    };
    let mut title = match i {
        24 => l.pick([
            "Uzun basış (tekrar)",
            "Hold (repeat)",
            "Halten (Wiederholung)",
            "Удержание (повтор)",
            "ضغط مطول (تكرار)",
            "Držanje (ponovitev)",
            "Mantener (repetir)",
            "长按（重复）",
            "Manter premido (repetir)",
            "Segurar (repetir)",
            "Appui long (répéter)",
            "दबाए रखें (दोहराएँ)",
        ]),
        25 => l.pick([
            "GPU’suz kopya oluştur",
            "Copy without GPU",
            "Kopie ohne GPU",
            "Копия без GPU",
            "نسخة بدون GPU",
            "Kopija brez GPU",
            "Copia sin GPU",
            "创建无 GPU 副本",
            "Copiar sem GPU",
            "Copiar sem GPU",
            "Copie sans GPU",
            "GPU के बिना कॉपी",
        ]),
        27 => l.pick([
            "Lab klasörünü aç",
            "Open Lab folder",
            "Lab-Ordner öffnen",
            "Открыть папку Lab",
            "فتح مجلد المختبر",
            "Odpri mapo Lab",
            "Abrir carpeta Lab",
            "打开 Lab 文件夹",
            "Abrir pasta Lab",
            "Abrir pasta Lab",
            "Ouvrir le dossier Lab",
            "Lab फ़ोल्डर खोलें",
        ]),
        26 => l.pick([
            "Uygulama kuralları",
            "App rules",
            "App-Regeln",
            "Правила приложений",
            "قواعد التطبيقات",
            "Pravila aplikacij",
            "Reglas de apps",
            "应用规则",
            "Regras de apps",
            "Regras de apps",
            "Règles d’apps",
            "ऐप नियम",
        ]),
        28 => l.pick([
            "Webcam aynalama",
            "Webcam mirror",
            "Webcam spiegeln",
            "Зеркало веб-камеры",
            "عكس الكاميرا",
            "Zrcaljenje kamere",
            "Espejo de cámara",
            "摄像头镜像",
            "Espelhar câmara",
            "Espelhar webcam",
            "Miroir webcam",
            "वेबकैम मिरर",
        ]),
        _ => l.pick(TEXT[i + 4]),
    }
    .to_owned();
    if !extra.is_empty() {
        title.push_str("  ·  ");
        title.push_str(&extra)
    }
    if enabled(s, i) {
        title.insert_str(0, "✓ ")
    }
    title
}
pub fn pick_file(hwnd: HWND, exe: bool) -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: 1024,
        lpstrFilter: if exe {
            w!("EXE\0*.exe\0")
        } else {
            w!("JSON\0*.json\0")
        },
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(
        &buf[..buf.iter().position(|v| *v == 0)?],
    )))
}

pub fn pick_any_file(hwnd: HWND) -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: 1024,
        lpstrFilter: w!("Programs & Shortcuts\0*.exe;*.lnk;*.bat;*.cmd;*.url\0All Files\0*.*\0"),
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(
        &buf[..buf.iter().position(|v| *v == 0)?],
    )))
}

pub fn save_json_file(hwnd: HWND, default_name: &str) -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let safe: String = default_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let suggested = format!("{}.json", safe.trim());
    let wide: Vec<u16> = suggested.encode_utf16().collect();
    let copy_len = wide.len().min(buf.len() - 1);
    buf[..copy_len].copy_from_slice(&wide[..copy_len]);
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: 1024,
        lpstrFilter: w!("V-Control Profile (*.json)\0*.json\0"),
        lpstrDefExt: w!("json"),
        Flags: OFN_NOCHANGEDIR | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    if !unsafe { GetSaveFileNameW(&mut ofn) }.as_bool() {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(
        &buf[..buf.iter().position(|v| *v == 0)?],
    )))
}

pub fn export_profile_to_path(
    board_id: &str,
    profile: &Profile,
    path: &std::path::Path,
) -> Result<(), String> {
    let share = Share {
        board: board_id.to_string(),
        profile: profile.clone(),
    };
    let bytes = serde_json::to_vec_pretty(&share).map_err(|e| e.to_string())?;
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

pub fn import_profile_from_path(s: &mut AppState, path: &std::path::Path) -> Result<String, String> {
    use std::io::Read;
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    f.take(65536)
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    let mut p = if let Ok(share) = serde_json::from_slice::<Share>(&raw) {
        share.profile
    } else {
        serde_json::from_slice::<Profile>(&raw).map_err(|e| e.to_string())?
    };
    if p.name.trim().is_empty()
        || p.name.chars().count() > 28
        || p.name.chars().any(char::is_control)
    {
        return Err("Invalid profile name".into());
    }
    p.fans.validate()?;
    if s.find_profile(&p.name).is_some() {
        p.name = unique(s, &p.name);
    }
    let name = p.name.clone();
    s.settings.custom_profiles.push(p);
    Ok(name)
}

pub fn launch_custom_target(target: &str) -> Result<(), String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err("Empty OMEN key target".into());
    }
    let wide = to_wide_null(trimmed);
    let rc = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
        .0 as usize
    };
    if rc <= 32 {
        return Err(format!("Could not launch target (code {rc})"));
    }
    Ok(())
}
pub fn foreground() -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut n = 1024;
        let result =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        result.ok()?;
        Some(String::from_utf16_lossy(&buf[..n as usize]).to_lowercase())
    }
}
#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(t: *mut SYSTEMTIME);
    fn GetTickCount() -> u32;
}
pub fn night(n: usize) -> bool {
    let mut t = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut t) };
    in_window(n, t.wHour)
}
fn in_window(n: usize, h: u16) -> bool {
    match n {
        1 => !(7..22).contains(&h),
        2 => !(8..23).contains(&h),
        3 => h < 8,
        4 => !(6..20).contains(&h),
        _ => false,
    }
}
pub fn lighting(s: &AppState, original: Keyboard) -> Keyboard {
    let c = &s.settings.lab;
    let mut k = original;
    let mut last = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    let idle = unsafe {
        GetLastInputInfo(&mut last).as_bool()
            && GetTickCount().wrapping_sub(last.dwTime) / 1000
                >= [0, 30, 60, 180, 300][c.timeout % 5]
    };
    if c.keep {
        k.on = true
    }
    if night(c.night) {
        for v in k.zones.iter_mut().flatten() {
            *v /= 4;
        }
    }
    if c.thermal {
        if let Some(t) = s.hot_temp_c() {
            k.zones = [if t >= 80 {
                [255, 90, 12]
            } else if t >= 65 {
                [255, 221, 0]
            } else {
                [65, 140, 255]
            }; 4];
        }
    }
    if (idle && c.timeout != 0) || (c.battery && matches!(s.power_source, PowerSource::Battery(_)))
    {
        k.on = false
    }
    k
}
pub fn wizard(fan: bool, lang: Lang) -> bool {
    let Some(exe) = std::env::current_exe()
        .ok()
        .map(|p| p.with_file_name("vcontrol-service.exe"))
    else {
        return false;
    };
    let path = to_wide_null(&exe.to_string_lossy());
    let args = to_wide_null(&format!(
        "verify-ui {} {}",
        if fan { "fan" } else { "all" },
        lang.code()
    ));
    unsafe {
        ShellExecuteW(
            None,
            w!("runas"),
            PCWSTR(path.as_ptr()),
            PCWSTR(args.as_ptr()),
            None,
            SW_HIDE,
        )
        .0 as usize
            > 32
    }
}
#[derive(Serialize, Deserialize)]
struct Share {
    board: String,
    profile: Profile,
}
pub fn dir() -> Result<PathBuf, String> {
    let p = crate::hall::folder()
        .ok_or("LOCALAPPDATA")?
        .with_file_name("Lab");
    std::fs::create_dir_all(&p).map_err(|e| e.to_string())?;
    Ok(p)
}
fn output(name: &str, ext: &str, data: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let path = dir()?.join(format!(
        "{name}-{}.{ext}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
    ));
    std::fs::File::create_new(&path)
        .and_then(|mut f| f.write_all(data))
        .map_err(|e| e.to_string())?;
    if ext=="json"{
        std::process::Command::new("explorer.exe").arg("/select,").arg(path).spawn().map_err(|e|e.to_string())?;
        return Ok(())
    }
    let path = to_wide_null(&path.to_string_lossy());
    unsafe {
        if ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(path.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
        .0 as usize
            <= 32
        {
            return Err("Lab: open failed".into());
        }
    }
    Ok(())
}
pub fn export(s: &AppState, id: usize) -> Result<(), String> {
    if id == 11 {
        return simulate(s);
    }
    let st = s
        .status
        .as_ref()
        .ok_or(i18n::strings(s.lang()).offline_title)?;
    let bytes=if id==10{serde_json::to_vec_pretty(&serde_json::json!({"board_id":st.board_id,"bios":st.bios_version,"features":st.features}))}
 else{serde_json::to_vec_pretty(&Share{board:st.board_id.clone(),profile:s.find_profile(&selected(s)).ok_or("Profile")?})}.map_err(|e|e.to_string())?;
    output(if id == 10 { "board" } else { "profile" }, "json", &bytes)
}
pub fn import(s: &mut AppState, path: PathBuf) -> Result<(), String> {
    use std::io::Read;
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let share: Share = serde_json::from_reader(f.take(65536)).map_err(|e| e.to_string())?;
    let mut p = share.profile;
    if share.board.is_empty()
        || s.status.as_ref().is_none_or(|v| v.board_id != share.board)
        || p.name.trim().is_empty()
        || p.name.chars().count() > 28
        || p.name.chars().any(char::is_control)
    {
        return Err("Board / profile name".into());
    }
    if s.find_profile(&p.name).is_some() {
        p.name = unique(s, &p.name);
    }
    p.fans.validate()?;
    s.settings.lab.selected = p.name.clone();
    s.settings.custom_profiles.push(p);
    Ok(())
}
fn simulate(s: &AppState) -> Result<(), String> {
    vcontrol_core::control::FanSetting::Curve {
        points: s.curves.clone(),
    }
    .validate()?;
    let t = i18n::strings(s.lang());
    let mut paths=[String::new(),String::new()];
    let mut table=String::new();
    let mut override_active=false;
    let total=s.temp_history.len().saturating_sub(1).max(1);
    let mut count = 0;
    for (i, v) in s.temp_history.iter().enumerate() {
        let Some(hot) = v.cpu_c.max(v.gpu_c) else {
            continue;
        };
        count += 1;
        if v.cpu_c >= Some(90) || v.gpu_c >= Some(84){override_active=true;}
        else if v.cpu_c.is_none_or(|t|t<=85)&&v.gpu_c.is_none_or(|t|t<=79){override_active=false;}
        for (n,path) in paths.iter_mut().enumerate(){
            let y=if override_active{10}else{235-rpm(&s.curves[n],hot)*210/6100};
            path.push_str(&format!("{},{} ",i*940/total+25,y));
        }
        let val = |n: usize| {
            if override_active {
                t.mode_max.into()
            } else {
                rpm(&s.curves[n], hot).to_string()
            }
        };
        let fmt = |v: Option<u32>| v.map_or("—".into(), |x| x.to_string());
        table.push_str(&format!(
            "<tr><td>{i}<td>{}<td>{}<td>{}<td>{}<td>{}<td>{}",
            fmt(v.cpu_c),
            fmt(v.gpu_c),
            val(0),
            val(1),fmt(v.gpu_mhz),v.gpu_w.map_or("—".to_owned(),|w|format!("{w:.1}"))
        ));
    }
    if count == 0 {
        return Err(t.badge_unknown.into());
    }
    let report=format!(r##"<!doctype html><meta charset=utf-8><title>V-Control · {title}</title>
<style>body{{background:#0d0d0f;color:#f5f5f7;font:16px 'Segoe UI',sans-serif;width:min(960px,94vw);margin:4vh auto}}td,th{{padding:9px;border-bottom:1px solid #35353e;text-align:right}}table{{width:100%}}svg{{background:#18181d;border-radius:15px}}h1,b{{color:#fd0}}em{{color:#95caff}}th{{position:sticky;top:0;background:#18181d}}</style>
<h1>V-Control. &nbsp; {title}</h1><p>{subtitle}</p>
<p><b>● {left}</b>　<em>● {right}</em>　 · 　{count} {samples}</p>
<svg viewBox="0 0 990 260"><path stroke="#373740" d="M25 235h940M25 130h940M25 25h940"/><polyline points="{}" stroke="#fd0" fill="none" stroke-width="4"/><polyline points="{}" stroke="#95caff" stroke-dasharray="6 4" fill="none" stroke-width="3"/></svg>
<table><thead><tr><th>#<th>CPU °C<th>GPU °C<th>{left} RPM<th>{right} RPM<th>GPU MHz<th>GPU W</thead><tbody>{table}</tbody></table>"##,paths[0],paths[1],title=label(s,11),subtitle=s.lang().pick(["Taslak eğrinin hedef hızları · Donanıma yazılmadı","Draft targets · No hardware writes","Sollwerte · Kein Hardwarezugriff","Расчётные обороты · Без записи","السرعات المستهدفة · لم تتغير إعدادات الجهاز","Ciljne hitrosti osnutka · Brez pisanja v strojno opremo","Objetivos del borrador · Sin escritura en hardware","草稿目标转速 · 未写入硬件","Alvos do rascunho · Sem escrita no hardware","Metas do rascunho · Sem escrita no hardware","Cibles du brouillon · Aucune écriture matérielle","ड्राफ़्ट लक्ष्य · हार्डवेयर में कोई लेखन नहीं"]),left=if s.settings.swap_fans{t.metric_fan_right}else{t.metric_fan_left},right=if s.settings.swap_fans{t.metric_fan_left}else{t.metric_fan_right},samples=s.lang().pick(["örnek","samples","Messwerte","замеров","عينة","vzorcev","muestras","样本","amostras","amostras","échantillons","नमूने"]));
    output("simulation", "html", report.as_bytes())
}
#[test]
fn interpolation() {
    let c = crate::settings::default_quiet_curve();
    assert_eq!(rpm(&c, 45), 2000);
    assert_eq!(rpm(&c, 60), 2400);
}
#[test]
fn midnight() {
    assert!(in_window(1, 23) && in_window(1, 0) && !in_window(1, 7));
}

pub fn unique(s: &AppState, name: &str) -> String {
    let base: String = name.chars().take(20).collect();
    for n in 1.. {
        let value = format!("{base} #{n}");
        if s.find_profile(&value).is_none() {
            return value;
        }
    }
    unreachable!()
}
#[test]
fn duplicate_profiles_never_replace() {
    let s = AppState::new(false, Default::default(), false);
    assert_eq!(unique(&s, "Quiet"), "Quiet #1");
}
