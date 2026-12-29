//! 12-language localization (TR, EN, DE, RU, AR, SL, ES, ZH, PT, PT-BR, FR, HI)
//! for `power_tools` popups, reports, overlay, and webcam mirror.

use crate::i18n::{Lang, LANG_COUNT};

pub fn pick(lang: Lang, t: [&'static str; LANG_COUNT]) -> &'static str {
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
            "V-Control — Poročilo o bateriji in napajalniku",
            "V-Control — Informe de batería y adaptador",
            "V-Control — 电池与适配器报告",
            "V-Control — Relatório de bateria e adaptador",
            "V-Control — Relatório de bateria e carregador",
            "V-Control — Rapport batterie et adaptateur",
            "V-Control — बैटरी और एडाप्टर रिपोर्ट",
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
            "Berljiva baterija ni zaznana (namizni računalnik ali baterija ni vstavljena).",
            "No se detectó una batería legible (equipo de escritorio o sin batería).",
            "未检测到可读电池（台式机或未安装电池）。",
            "Nenhuma bateria legível detetada (computador de secretária ou sem bateria).",
            "Nenhuma bateria legível detectada (desktop ou sem bateria instalada).",
            "Aucune batterie lisible détectée (PC fixe ou batterie absente).",
            "कोई पठनीय बैटरी नहीं मिली (डेस्कटॉप सिस्टम या बैटरी नहीं लगी)।",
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
            "Vir napajanja",
            "Fuente de energía",
            "电源",
            "Fonte de energia",
            "Fonte de energia",
            "Source d’alimentation",
            "पावर स्रोत",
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
            "Napajalnik (AC)",
            "Corriente (AC)",
            "交流电源 (AC)",
            "Corrente (AC)",
            "Tomada (AC)",
            "Secteur (AC)",
            "चार्जर (AC)",
        ],
    )
}

pub fn val_battery(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Pilde",
            "Battery",
            "Akku",
            "От батареи",
            "البطارية",
            "Baterija",
            "Batería",
            "电池",
            "Bateria",
            "Bateria",
            "Batterie",
            "बैटरी",
        ],
    )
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
            "Neznano",
            "Desconocido",
            "未知",
            "Desconhecido",
            "Desconhecido",
            "Inconnu",
            "अज्ञात",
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
            "Raven napolnjenosti",
            "Nivel de carga",
            "当前电量",
            "Nível de carga",
            "Nível de carga",
            "Niveau de charge",
            "चार्ज स्तर",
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
            "Stanje baterije",
            "Salud de la batería",
            "电池健康度",
            "Saúde da bateria",
            "Saúde da bateria",
            "Santé de la batterie",
            "बैटरी स्वास्थ्य",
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
            "Število ciklov",
            "Ciclos de carga",
            "循环次数",
            "Ciclos de carga",
            "Contagem de ciclos",
            "Nombre de cycles",
            "चक्र संख्या",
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
            "Kapaciteta (polna / zasnovana)",
            "Capacidad (llena / diseño)",
            "容量（满充 / 设计）",
            "Capacidade (cheia / desenho)",
            "Capacidade (cheia / projeto)",
            "Capacité (pleine / nominale)",
            "क्षमता (पूर्ण / डिज़ाइन)",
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
            "Preostala energija",
            "Energía restante",
            "剩余电量",
            "Energia restante",
            "Energia restante",
            "Énergie restante",
            "शेष ऊर्जा",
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
            "Moč polnjenja / praznjenja",
            "Potencia de carga / descarga",
            "充 / 放电功率",
            "Potência de carga / descarga",
            "Potência de carga / descarga",
            "Puissance charge / décharge",
            "चार्ज / डिस्चार्ज पावर",
        ],
    )
}

pub fn state_charging(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Şarj oluyor",
            "Charging",
            "Lädt",
            "Заряжается",
            "قيد الشحن",
            "Polnjenje",
            "Cargando",
            "充电中",
            "A carregar",
            "Carregando",
            "En charge",
            "चार्ज हो रहा है",
        ],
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
            "Praznjenje",
            "Descargando",
            "放电中",
            "A descarregar",
            "Descarregando",
            "En décharge",
            "डिस्चार्ज हो रहा है",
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
            "Mirovanje / Polna",
            "Reposo / Completa",
            "待机 / 已充满",
            "Repouso / Cheia",
            "Ociosa / Cheia",
            "Repos / Pleine",
            "निष्क्रिय / पूर्ण",
        ],
    )
}

pub fn lbl_voltage(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Gerilim",
            "Voltage",
            "Spannung",
            "Напряжение",
            "الجهد",
            "Napetost",
            "Voltaje",
            "电压",
            "Tensão",
            "Tensão",
            "Tension",
            "वोल्टेज",
        ],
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
            "Kemija / Ime",
            "Química / Nombre",
            "化学类型 / 名称",
            "Química / Nome",
            "Química / Nome",
            "Chimie / Nom",
            "रसायन / नाम",
        ],
    )
}

pub fn lbl_hp_abo(lang: Lang) -> &'static str {
    pick(lang, ["HP Adaptive Battery Optimizer"; LANG_COUNT])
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
            "Ni podprto ali BIOS WMI ni na voljo",
            "No compatible o BIOS WMI no disponible",
            "不支持或无法读取 BIOS WMI",
            "Não suportado ou BIOS WMI indisponível",
            "Não suportado ou BIOS WMI indisponível",
            "Non pris en charge ou BIOS WMI indisponible",
            "समर्थित नहीं या BIOS WMI उपलब्ध नहीं",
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
            "Omogočeno (BIOS)",
            "Activado (BIOS)",
            "已启用 (BIOS)",
            "Ativado (BIOS)",
            "Ativado (BIOS)",
            "Activé (BIOS)",
            "सक्रिय (BIOS)",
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
            "Onemogočeno (BIOS)",
            "Desactivado (BIOS)",
            "已禁用 (BIOS)",
            "Desativado (BIOS)",
            "Desativado (BIOS)",
            "Désactivé (BIOS)",
            "बंद (BIOS)",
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
            "V-Control — Opozorilo: praznjenje baterije na napajalniku",
            "V-Control — Aviso: descarga de batería con corriente",
            "V-Control — 警告：接通电源时电池仍在掉电",
            "V-Control — Aviso: descarga da bateria na corrente",
            "V-Control — Aviso: bateria descarregando na tomada",
            "V-Control — Alerte : décharge batterie sur secteur",
            "V-Control — चेतावनी: चार्जर पर बैटरी घट रही है",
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
            "OPOZORILO: Baterija se prazni, čeprav je naprava priključena na napajalnik (AC)!\n\nNapajalnik je morda prešibak za trenutno obremenitev, kabel je zrahljan ali pa uporabljate šibkejši USB-C polnilnik.",
            "AVISO: La batería se está descargando pese a estar conectada a la corriente (AC).\n\nEl adaptador puede ser insuficiente para la carga actual, estar flojo o tratarse de un cargador USB-C de menor potencia.",
            "警告：设备已连接交流电源，但电池仍在放电！\n\n在高负载下适配器功率可能不足（混合供电），或线缆松动、连接了低功率 USB-C 充电器。",
            "AVISO: A bateria está a descarregar mesmo ligada à corrente (AC)!\n\nO adaptador pode ter potência insuficiente para a carga atual, estar mal ligado ou ser um carregador USB-C de menor potência.",
            "AVISO: A bateria está descarregando mesmo conectada à tomada (AC)!\n\nO carregador pode ter potência insuficiente para a carga atual, estar frouxo ou ser um carregador USB-C de menor potência.",
            "ATTENTION : la batterie se décharge malgré le branchement secteur (AC) !\n\nL’adaptateur peut être sous-dimensionné pour la charge actuelle, mal branché ou remplacé par un chargeur USB-C moins puissant.",
            "चेतावनी: चार्जर (AC) जुड़े होने के बावजूद बैटरी घट रही है!\n\nवर्तमान लोड के लिए एडाप्टर की क्षमता कम हो सकती है, केबल ढीली हो सकती है या कम वाट का USB-C चार्जर जुड़ा हो सकता है।",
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
            "OPOZORILO: Zaznano praznjenje baterije na napajalniku!",
            "AVISO: Se detectó descarga de batería con corriente.",
            "警告：检测到接通电源时电池掉电！",
            "AVISO: Detetada descarga da bateria na corrente!",
            "AVISO: Descarga de bateria detectada na tomada!",
            "ALERTE : décharge de batterie détectée sur secteur !",
            "चेतावनी: AC पावर पर बैटरी घटना पाया गया!",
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
            "Stanje napajalnika je normalno (brez praznjenja na AC).",
            "Estado del adaptador normal (sin descarga en AC).",
            "适配器状态正常（交流供电下无掉电）。",
            "Estado do adaptador normal (sem descarga em AC).",
            "Status do carregador normal (sem descarga na tomada).",
            "État de l’adaptateur normal (aucune décharge sur secteur).",
            "एडाप्टर स्थिति सामान्य है (AC पर बैटरी नहीं घट रही)।",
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
            "V-Control — Procesi na RTX GPU",
            "V-Control — Procesos usando la GPU RTX",
            "V-Control — 正在使用 RTX GPU 的进程",
            "V-Control — Processos a usar a GPU RTX",
            "V-Control — Processos usando a GPU RTX",
            "V-Control — Processus utilisant le GPU RTX",
            "V-Control — RTX GPU उपयोग करने वाली प्रक्रियाएँ",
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
            "NVML (nvml.dll) ni bilo mogoče naložiti ali NVIDIA RTX GPU ni bila zaznana.\nTa poizvedba se izvede samo na zahtevo uporabnika.",
            "No se pudo cargar NVML (nvml.dll) o no se detectó una GPU NVIDIA RTX.\nEsta consulta se ejecuta solo a petición del usuario.",
            "无法加载 NVML (nvml.dll) 或未检测到 NVIDIA RTX GPU。\n此查询仅在用户主动请求时执行。",
            "Não foi possível carregar NVML (nvml.dll) ou nenhuma GPU NVIDIA RTX foi detetada.\nEsta consulta é executada apenas a pedido.",
            "Não foi possível carregar NVML (nvml.dll) ou nenhuma GPU NVIDIA RTX foi detectada.\nEsta consulta roda somente sob demanda.",
            "Impossible de charger NVML (nvml.dll) ou aucun GPU NVIDIA RTX détecté.\nCette requête s’exécute uniquement à la demande.",
            "NVML (nvml.dll) लोड नहीं हो सका या कोई NVIDIA RTX GPU नहीं मिला।\nयह जाँच केवल उपयोगकर्ता के अनुरोध पर चलती है।",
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
            "Trenutno noben proces ne uporablja ločene NVIDIA GPU (GPU morda miruje).",
            "Ningún proceso activo usa actualmente la GPU NVIDIA dedicada (puede estar en reposo).",
            "当前没有活跃进程占用独立 NVIDIA GPU（显卡可能处于休眠状态）。",
            "Nenhum processo ativo está a usar a GPU NVIDIA dedicada (pode estar em repouso).",
            "Nenhum processo ativo está usando a GPU NVIDIA dedicada (pode estar ociosa/suspensa).",
            "Aucun processus actif n’utilise actuellement le GPU NVIDIA dédié (peut être en veille).",
            "अभी कोई सक्रिय प्रक्रिया डेडिकेटेड NVIDIA GPU का उपयोग नहीं कर रही (GPU निष्क्रिय हो सकता है)।",
        ],
    )
}

pub fn gpu_procs_header_gpu(lang: Lang) -> &'static str {
    pick(lang, ["GPU"; LANG_COUNT])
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
            "Stanje napajanja",
            "Estado de energía",
            "功耗状态",
            "Estado de energia",
            "Estado de energia",
            "État d’alimentation",
            "पावर स्थिति",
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
            "Opomba: Ne preverja se v ozadju, da se speča dGPU ne prebuja po nepotrebnem.",
            "Nota: No se consulta en segundo plano para no despertar innecesariamente la dGPU.",
            "提示：不会在后台轮询，以免不必要地唤醒休眠中的独显。",
            "Nota: Não é consultado em segundo plano para não acordar a dGPU sem necessidade.",
            "Nota: Não é consultado em segundo plano para não acordar a dGPU sem necessidade.",
            "Note : non interrogé en arrière-plan pour ne pas réveiller inutilement le dGPU.",
            "नोट: बैकग्राउंड में स्वतः जाँच नहीं होती ताकि सोया हुआ dGPU अनावश्यक न जागे।",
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
            "[DEMO NAČIN — Simulirani podatki; sistemske nastavitve se ne spremenijo]",
            "[MODO DEMO — Datos simulados; no se modifican ajustes reales del sistema]",
            "[演示模式 — 模拟数据；不会修改任何真实系统设置]",
            "[MODO DEMO — Dados simulados; nenhuma definição real é alterada]",
            "[MODO DEMO — Dados simulados; nenhuma configuração real é alterada]",
            "[MODE DÉMO — Données simulées ; aucun paramètre réel n’est modifié]",
            "[डेमो मोड — सिम्युलेटेड डेटा; कोई वास्तविक सिस्टम सेटिंग नहीं बदली जाती]",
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
            "V-Control — Začasna zaščita pokrova",
            "V-Control — Protección temporal de tapa",
            "V-Control — 临时合盖保护",
            "V-Control — Proteção temporária da tampa",
            "V-Control — Proteção temporária da tampa",
            "V-Control — Protection temporaire du capot",
            "V-Control — अस्थायी लिड सुरक्षा",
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
            "Začasno zaščito pokrova je mogoče vklopiti SAMO na napajalniku (AC).\nNa bateriji je zaradi varnosti onemogočena.",
            "La protección temporal de tapa SOLO puede activarse con corriente (AC).\nEn batería está bloqueada por seguridad.",
            "临时合盖保护仅可在接通交流电源 (AC) 时启用。\n出于安全考虑，电池模式下禁止开启。",
            "A proteção temporária da tampa SÓ pode ser ativada na corrente (AC).\nEm bateria está bloqueada por segurança.",
            "A proteção temporária da tampa SÓ pode ser ativada na tomada (AC).\nNa bateria fica bloqueada por segurança.",
            "La protection temporaire du capot ne peut être activée QUE sur secteur (AC).\nElle est bloquée sur batterie par sécurité.",
            "अस्थायी लिड सुरक्षा केवल चार्जर (AC) पर ही चालू की जा सकती है।\nसुरक्षा के लिए बैटरी पर यह बंद रहती है।",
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
            "Začasne zaščite pokrova ni mogoče vklopiti med aktivno toplotno zaščito.",
            "No se puede activar la protección temporal de tapa mientras la protección térmica esté activa.",
            "过热保护处于触发状态时，无法启用临时合盖保护。",
            "Não é possível ativar a proteção temporária da tampa com a proteção térmica ativa.",
            "Não é possível ativar a proteção temporária da tampa com a proteção térmica ativa.",
            "Impossible d’activer la protection temporaire du capot pendant la protection thermique.",
            "थर्मल सुरक्षा (उच्च तापमान) सक्रिय रहते अस्थायी लिड सुरक्षा चालू नहीं हो सकती।",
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
            "Dejanje ob zaprtju pokrova (AC) v Windows je že nastavljeno na 'Ne naredi ničesar'. Spremembe niso bile izvedene.",
            "La acción al cerrar la tapa en AC ya está en 'No hacer nada'. No se realizaron cambios.",
            "Windows 接通电源时的合盖操作已设为“不采取任何操作”，未作更改。",
            "A ação ao fechar a tampa em AC já está definida para 'Não fazer nada'. Nenhuma alteração feita.",
            "A ação ao fechar a tampa na tomada já está como 'Nada a fazer'. Nenhuma alteração feita.",
            "L’action à la fermeture du capot sur secteur est déjà sur « Ne rien faire ». Aucune modification.",
            "Windows में AC पर लिड बंद करने की क्रिया पहले से 'कुछ न करें' पर सेट है। कोई बदलाव नहीं किया गया।",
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
        Lang::Sl => format!(
            "OPOZORILO — VARNOSTNO OBVESTILO\n\n\
             Začasna zaščita pokrova na napajalniku (AC) prepreči spanje ob zaprtju pokrova za največ {minutes} minut.\n\n\
             • Zaprt pokrov lahko omeji pretok zraka; prenosnika NIKOLI ne dajajte v torbo.\n\
             • Izvirna nastavitev Windows se samodejno povrne ob preklopu na baterijo, po {minutes} min, ob pregretju, izhodu ali celo zrušitvi.\n\
             • Nastavitev se ne spremeni, dokler ni potrjena varna povrnitev.\n\n\
             Ali potrjujete vklop začasne zaščite pokrova?"
        ),
        Lang::Es => format!(
            "AVISO — ADVERTENCIA DE SEGURIDAD\n\n\
             La protección temporal de tapa evita la suspensión al cerrar la tapa con corriente (AC) hasta {minutes} minutos.\n\n\
             • Cerrar la tapa puede restringir el flujo de aire; NUNCA guardes el portátil en una funda o mochila.\n\
             • El ajuste original se restaura automáticamente al pasar a batería, tras {minutes} min, por alta temperatura, al salir o incluso ante un fallo.\n\
             • No se modifica nada hasta verificar el mecanismo de restauración.\n\n\
             ¿Confirmas activar la protección temporal de tapa?"
        ),
        Lang::Zh => format!(
            "警告 — 安全提示\n\n\
             临时合盖保护会在接通交流电源 (AC) 时阻止合盖休眠，最长持续 {minutes} 分钟。\n\n\
             • 合盖可能影响键盘上方散热风道，切勿将笔记本放入包或内胆包中。\n\
             • 切换电池、超过 {minutes} 分钟、高温触发、退出应用甚至意外崩溃时，都会自动恢复原始 Windows 设置。\n\
             • 在确认崩溃安全回滚机制前不会修改任何系统设置。\n\n\
             是否确认启用临时合盖保护？"
        ),
        Lang::Pt => format!(
            "AVISO — NOTA DE SEGURANÇA\n\n\
             A proteção temporária da tampa impede a suspensão ao fechar a tampa na corrente (AC) até {minutes} minutos.\n\n\
             • Fechar a tampa pode limitar a ventilação; NUNCA coloque o portátil numa mala ou capa.\n\
             • A definição original é reposta automaticamente em bateria, após {minutes} min, por alta temperatura, ao sair ou mesmo em caso de falha.\n\
             • Nada é alterado sem verificar o mecanismo de reposição segura.\n\n\
             Confirma a ativação da proteção temporária da tampa?"
        ),
        Lang::PtBr => format!(
            "AVISO — ALERTA DE SEGURANÇA\n\n\
             A proteção temporária da tampa impede a suspensão ao fechar a tampa na tomada (AC) por até {minutes} minutos.\n\n\
             • Fechar a tampa pode restringir a ventilação; NUNCA coloque o notebook dentro de mochila ou capa.\n\
             • A configuração original é restaurada automaticamente na bateria, após {minutes} min, em alta temperatura, ao sair ou mesmo em caso de travamento.\n\
             • Nenhuma configuração é alterada antes de verificar a restauração segura.\n\n\
             Confirma ativar a proteção temporária da tampa?"
        ),
        Lang::Fr => format!(
            "ATTENTION — AVIS DE SÉCURITÉ\n\n\
             La protection temporaire du capot empêche la mise en veille à la fermeture sur secteur (AC) pendant {minutes} minutes maximum.\n\n\
             • Fermer le capot peut réduire la ventilation ; ne placez JAMAIS l’ordinateur dans un sac ou une housse.\n\
             • Le réglage d’origine est restauré automatiquement sur batterie, après {minutes} min, en cas de surchauffe, à la fermeture ou même après un plantage.\n\
             • Aucun paramètre n’est modifié tant que la restauration sécurisée n’est pas vérifiée.\n\n\
             Confirmez-vous l’activation de la protection temporaire du capot ?"
        ),
        Lang::Hi => format!(
            "चेतावनी — सुरक्षा सूचना\n\n\
             अस्थायी लिड सुरक्षा चार्जर (AC) पर लिड बंद करने पर अधिकतम {minutes} मिनट तक स्लीप को रोकती है।\n\n\
             • बंद लिड हवा का प्रवाह कम कर सकता है; लैपटॉप को कभी बैग या कवर में न रखें।\n\
             • बैटरी पर जाने, {minutes} मिनट बाद, अधिक तापमान, ऐप बंद होने या क्रैश होने पर भी मूल सेटिंग स्वतः बहाल हो जाती है।\n\
             • सुरक्षित रोलबैक सत्यापित होने तक कोई सेटिंग नहीं बदली जाती।\n\n\
             क्या आप अस्थायी लिड सुरक्षा चालू करने की पुष्टि करते हैं?"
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
            "Varne povrnitve ni bilo mogoče potrditi, zato nastavitev pokrova Windows NI bila spremenjena.",
            "No se pudo verificar la restauración segura, por lo que NO se modificó el ajuste de tapa.",
            "无法验证回滚保护机制，因此未修改 Windows 合盖设置。",
            "Não foi possível verificar a reposição segura; a definição da tampa NÃO foi alterada.",
            "Não foi possível verificar a restauração segura; a configuração da tampa NÃO foi alterada.",
            "La protection de restauration n’a pas pu être vérifiée ; le réglage du capot n’a PAS été modifié.",
            "रोलबैक सुरक्षा सत्यापित नहीं हो सकी, इसलिए Windows लिड सेटिंग नहीं बदली गई।",
        ],
    );
    format!("{prefix}\n\n({reason})")
}

pub fn overlay_hdr(lang: Lang) -> &'static str {
    pick(lang, ["V-CONTROL HUD"; LANG_COUNT])
}

pub fn overlay_fps(lang: Lang) -> &'static str {
    pick(lang, ["FPS"; LANG_COUNT])
}

pub fn overlay_ram(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "RAM",
            "RAM",
            "RAM",
            "ОЗУ",
            "الذاكرة",
            "RAM",
            "RAM",
            "内存",
            "RAM",
            "RAM",
            "RAM",
            "RAM",
        ],
    )
}

pub fn overlay_cpu(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "CPU",
            "CPU",
            "CPU",
            "ЦП",
            "المعالج",
            "CPU",
            "CPU",
            "CPU",
            "CPU",
            "CPU",
            "CPU",
            "CPU",
        ],
    )
}

pub fn overlay_gpu(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "GPU",
            "GPU",
            "GPU",
            "ГП",
            "الرسوميات",
            "GPU",
            "GPU",
            "GPU",
            "GPU",
            "GPU",
            "GPU",
            "GPU",
        ],
    )
}

pub fn overlay_fan(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "FAN",
            "FAN",
            "LÜFT",
            "ВЕНТ",
            "المروحة",
            "VENT",
            "VENT",
            "风扇",
            "VENT",
            "VENT",
            "VENT",
            "फ़ैन",
        ],
    )
}

pub fn overlay_pwr(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "GÜÇ",
            "PWR",
            "LEIST",
            "ПИТ",
            "الطاقة",
            "MOČ",
            "POT",
            "功耗",
            "POT",
            "POT",
            "PUIS",
            "पावर",
        ],
    )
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
            "! PRAZNJENJE NA AC",
            "! DESCARGA EN AC",
            "! 插电掉电",
            "! DESCARGA EM AC",
            "! DESCARGA NA TOMADA",
            "! DÉCHARGE SECTEUR",
            "! AC बैटरी घट रही",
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
            "! TOPLOTNA ZAŠČITA",
            "! PROTECCIÓN TÉRMICA",
            "! 过热保护",
            "! PROTEÇÃO TÉRMICA",
            "! PROTEÇÃO TÉRMICA",
            "! PROTECTION THERM.",
            "! थर्मल सुरक्षा",
        ],
    )
}

// ── Webcam Mirror Mode ───────────────────────────────────────────────────────

pub fn webcam_title(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "V-Control — Webcam Aynalama Modu",
            "V-Control — Webcam Mirror Mode",
            "V-Control — Webcam-Spiegelmodus",
            "V-Control — Зеркальный режим веб-камеры",
            "V-Control — وضع عكس الكاميرا",
            "V-Control — Način zrcaljenja kamere",
            "V-Control — Modo espejo de cámara",
            "V-Control — 摄像头镜像模式",
            "V-Control — Modo espelho da câmara",
            "V-Control — Modo espelho da webcam",
            "V-Control — Mode miroir webcam",
            "V-Control — वेबकैम मिरर मोड",
        ],
    )
}

pub fn webcam_hw_enabled(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Webcam aynalama donanım/sürücü düzeyinde etkinleştirildi (0% CPU).\nTüm uygulamalarda fiziksel kameranız otomatik olarak aynalı görünür.",
            "Webcam mirroring enabled at the hardware/driver level (0% CPU).\nYour physical camera is now mirrored system-wide across all apps.",
            "Webcam-Spiegelung auf Hardware-/Treiberebene aktiviert (0 % CPU).\nIhre physische Kamera ist jetzt systemweit gespiegelt.",
            "Зеркалирование веб-камеры включено на уровне драйвера (0% CPU).\nФизическая камера теперь отзеркалена во всех приложениях.",
            "تم تفعيل عكس الكاميرا على مستوى العتاد/التعريف (0% CPU).\nتظهر الكاميرا معكوسة الآن في جميع التطبيقات.",
            "Zrcaljenje kamere je omogočeno na ravni gonilnika (0 % CPU).\nFizična kamera je zdaj zrcaljena v vseh aplikacijah.",
            "Espejo de cámara activado a nivel de controlador (0 % CPU).\nTu cámara física ahora se refleja en todas las aplicaciones.",
            "已在硬件/驱动层启用摄像头镜像（0% CPU）。\n所有应用中的物理摄像头现已系统级镜像。",
            "Espelhamento da câmara ativado ao nível do controlador (0% CPU).\nA câmara física está agora espelhada em todas as aplicações.",
            "Espelhamento da webcam ativado no nível de driver (0% CPU).\nSua câmera física agora aparece espelhada em todos os apps.",
            "Miroir webcam activé au niveau du pilote (0 % CPU).\nVotre caméra physique est désormais inversée dans toutes les applications.",
            "वेबकैम मिररिंग हार्डवेयर/ड्राइवर स्तर पर सक्रिय हुई (0% CPU)।\nआपका कैमरा अब सभी ऐप्स में सिस्टम-व्यापी मिरर दिखेगा।",
        ],
    )
}

pub fn webcam_vcam_enabled(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Sistem genelinde hafif aynalı kamera etkinleştirildi: «V-Control Mirror».\n\n• Boşta %0 CPU (kamera kapalı kalır, yalnızca bir uygulama kullandığında çalışır).\n• Discord, Zoom, Chrome, Teams vb. uygulamalarda kamera olarak «V-Control Mirror» seçin.\n• Kapatmak için düğmeye tekrar tıklayın.",
            "Lightweight system-wide mirrored camera enabled: \"V-Control Mirror\".\n\n• 0% CPU when idle (physical camera opens only while an app streams).\n• Select \"V-Control Mirror\" in Discord, Zoom, Chrome, Teams, etc.\n• Click the button again to disable and remove it cleanly.",
            "Leichtgewichtige systemweite Spiegelkamera aktiviert: „V-Control Mirror“.\n\n• 0 % CPU im Leerlauf (Kamera wird nur bei aktiver Nutzung geöffnet).\n• Wählen Sie „V-Control Mirror“ in Discord, Zoom, Chrome, Teams usw.\n• Zum Deaktivieren erneut klicken.",
            "Включена лёгкая системная зеркальная камера: «V-Control Mirror».\n\n• 0% CPU в простое (камера открывается только во время трансляции).\n• Выберите «V-Control Mirror» в Discord, Zoom, Chrome, Teams и др.\n• Нажмите ещё раз, чтобы выключить.",
            "تم تفعيل الكاميرا المعكوسة الخفيفة على مستوى النظام: «V-Control Mirror».\n\n• استهلاك 0% CPU عند الخمول (تفتح الكاميرا فقط عند استخدام تطبيق لها).\n• اختر «V-Control Mirror» في Discord أو Zoom أو Chrome أو Teams.\n• اضغط مرة أخرى لإيقافها وإزالتها.",
            "Omogočena je lahka sistemska zrcalna kamera: »V-Control Mirror«.\n\n• 0 % CPU v mirovanju (kamera se odpre le ob uporabi).\n• V aplikacijah Discord, Zoom, Chrome, Teams izberite »V-Control Mirror«.\n• Ponovno kliknite za izklop.",
            "Cámara espejo ligera activada en todo el sistema: «V-Control Mirror».\n\n• 0 % CPU en reposo (solo se abre cuando una app la usa).\n• Selecciona «V-Control Mirror» en Discord, Zoom, Chrome, Teams, etc.\n• Pulsa de nuevo para desactivarla.",
            "已启用轻量系统级镜像摄像头：「V-Control Mirror」。\n\n• 空闲时 0% CPU（仅在应用调用时打开物理摄像头）。\n• 请在 Discord、Zoom、Chrome、Teams 等应用中选择「V-Control Mirror」。\n• 再次点击即可关闭并移除。",
            "Câmara espelhada leve ativada no sistema: «V-Control Mirror».\n\n• 0% CPU em repouso (a câmara só abre quando uma app a utiliza).\n• Selecione «V-Control Mirror» no Discord, Zoom, Chrome, Teams, etc.\n• Clique novamente para desativar.",
            "Webcam espelhada leve ativada no sistema: «V-Control Mirror».\n\n• 0% CPU em repouso (a câmera só abre quando um app a utiliza).\n• Selecione «V-Control Mirror» no Discord, Zoom, Chrome, Teams etc.\n• Clique novamente para desativar.",
            "Caméra miroir légère activée dans tout le système : « V-Control Mirror ».\n\n• 0 % CPU au repos (la caméra ne s’ouvre que lorsqu’une app l’utilise).\n• Sélectionnez « V-Control Mirror » dans Discord, Zoom, Chrome, Teams, etc.\n• Cliquez à nouveau pour désactiver.",
            "हल्का सिस्टम-व्यापी मिरर कैमरा सक्रिय: «V-Control Mirror»।\n\n• निष्क्रिय होने पर 0% CPU (कैमरा केवल ऐप द्वारा उपयोग पर खुलता है)।\n• Discord, Zoom, Chrome, Teams आदि में «V-Control Mirror» चुनें।\n• बंद करने के लिए बटन फिर दबाएँ।",
        ],
    )
}

pub fn webcam_disabled(lang: Lang) -> &'static str {
    pick(
        lang,
        [
            "Webcam aynalama modu kapatıldı ve kamera varsayılan haline döndürüldü.",
            "Webcam mirror mode disabled and camera restored to normal.",
            "Webcam-Spiegelmodus deaktiviert und Kamera wiederhergestellt.",
            "Зеркальный режим веб-камеры отключён, камера возвращена в исходный вид.",
            "تم إيقاف وضع عكس الكاميرا وإعادتها إلى الوضع الطبيعي.",
            "Zrcaljenje kamere je izklopljeno in kamera je povrnjena v običajno stanje.",
            "Modo espejo desactivado y cámara restaurada a la normalidad.",
            "已关闭摄像头镜像模式并恢复正常。",
            "Modo espelho desativado e câmara reposta ao normal.",
            "Modo espelho desativado e webcam restaurada ao normal.",
            "Mode miroir désactivé et caméra rétablie à la normale.",
            "वेबकैम मिरर मोड बंद किया गया और कैमरा सामान्य स्थिति में लौटा।",
        ],
    )
}

pub fn webcam_failed(lang: Lang, reason: &str) -> String {
    let prefix = pick(
        lang,
        [
            "Webcam aynalama etkinleştirilemedi.",
            "Could not enable webcam mirror mode.",
            "Webcam-Spiegelmodus konnte nicht aktiviert werden.",
            "Не удалось включить зеркальный режим веб-камеры.",
            "تعذر تفعيل وضع عكس الكاميرا.",
            "Načina zrcaljenja kamere ni bilo mogoče omogočiti.",
            "No se pudo activar el modo espejo de cámara.",
            "无法启用摄像头镜像模式。",
            "Não foi possível ativar o modo espelho da câmara.",
            "Não foi possível ativar o modo espelho da webcam.",
            "Impossible d’activer le mode miroir webcam.",
            "वेबकैम मिरर मोड सक्रिय नहीं हो सका।",
        ],
    );
    format!("{prefix}\n\n({reason})")
}
