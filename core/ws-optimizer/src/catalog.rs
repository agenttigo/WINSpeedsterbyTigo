use ws_types::{ServiceProfile, ServiceStartType, TweakCategory, TweakRisk};

pub struct TweakDef {
    pub id: &'static str,
    pub category: TweakCategory,
    pub name_hu: &'static str,
    pub name_en: &'static str,
    pub description_hu: &'static str,
    pub description_en: &'static str,
    pub risk: TweakRisk,
    pub requires_admin: bool,
}

pub struct ServiceDef {
    pub name: &'static str,
    pub display_name: &'static str,
    pub description_hu: &'static str,
    pub description_en: &'static str,
    pub default_start: ServiceStartType,
    pub recommended_start: ServiceStartType,
    pub gaming_start: ServiceStartType,
    pub note_hu: Option<&'static str>,
    pub note_en: Option<&'static str>,
}

impl ServiceDef {
    pub fn target_for(&self, profile: ServiceProfile) -> ServiceStartType {
        match profile {
            ServiceProfile::Default => self.default_start,
            ServiceProfile::Recommended => self.recommended_start,
            ServiceProfile::Gaming => self.gaming_start,
        }
    }
}

pub const TWEAK_CATALOG: &[TweakDef] = &[
    TweakDef {
        id: "privacy_telemetry",
        category: TweakCategory::Privacy,
        name_hu: "Telemetria csökkentése (AllowTelemetry = 0)",
        name_en: "Minimize Telemetry (AllowTelemetry = 0)",
        description_hu: "A diagnosztikai adatgyűjtést a legalacsonyabb szintre állítja a rendszer-házirendben.",
        description_en: "Sets Windows diagnostic data collection to its lowest policy level.",
        risk: TweakRisk::Moderate,
        requires_admin: true,
    },
    TweakDef {
        id: "privacy_ad_id",
        category: TweakCategory::Privacy,
        name_hu: "Hirdetési azonosító kikapcsolása",
        name_en: "Disable Advertising ID",
        description_hu: "Megakadályozza, hogy az alkalmazások felhasználói hirdetési azonosítót használjanak.",
        description_en: "Stops apps from using the Windows advertising ID for tracking.",
        risk: TweakRisk::Safe,
        requires_admin: false,
    },
    TweakDef {
        id: "privacy_start_suggestions",
        category: TweakCategory::Privacy,
        name_hu: "Start menü tippek és javaslatok tiltása",
        name_en: "Disable Start Menu Suggestions & Tips",
        description_hu: "Kikapcsolja a promóciós alkalmazás-javaslatokat és a rendszer-tippeket.",
        description_en: "Turns off promoted app suggestions and Windows tips in Start.",
        risk: TweakRisk::Safe,
        requires_admin: false,
    },
    TweakDef {
        id: "privacy_activity_history",
        category: TweakCategory::Privacy,
        name_hu: "Tevékenységi előzmények feltöltésének tiltása",
        name_en: "Disable Activity History Upload",
        description_hu: "Megállítja az alkalmazás-használati előzmények szinkronizálását.",
        description_en: "Prevents Windows from syncing activity history to the cloud.",
        risk: TweakRisk::Safe,
        requires_admin: true,
    },
    TweakDef {
        id: "perf_game_mode",
        category: TweakCategory::Performance,
        name_hu: "Windows Játékmód bekapcsolása",
        name_en: "Enable Windows Game Mode",
        description_hu: "Priorizálja a játékokat és visszafogja a háttér-frissítéseket játék közben.",
        description_en: "Prioritizes game processes and limits background updates during play.",
        risk: TweakRisk::Safe,
        requires_admin: false,
    },
    TweakDef {
        id: "perf_power_plan",
        category: TweakCategory::Performance,
        name_hu: "Nagy teljesítményű energiagazdálkodás",
        name_en: "High Performance Power Plan",
        description_hu: "Magasabb CPU válaszidő asztali gépekhez (laptopon több energiát fogyaszt).",
        description_en: "Faster CPU ramp-up for desktops (uses more battery on laptops).",
        risk: TweakRisk::Moderate,
        requires_admin: true,
    },
    TweakDef {
        id: "perf_background_apps",
        category: TweakCategory::Performance,
        name_hu: "Háttérben futó UWP appok korlátozása",
        name_en: "Restrict Background UWP Apps",
        description_hu: "Csökkenti a használaton kívüli áruházi alkalmazások háttértevékenységét.",
        description_en: "Reduces idle background activity for Store apps.",
        risk: TweakRisk::Safe,
        requires_admin: false,
    },
    TweakDef {
        id: "ui_show_extensions",
        category: TweakCategory::UiAndShell,
        name_hu: "Fájlkiterjesztések megjelenítése",
        name_en: "Show File Name Extensions",
        description_hu: "Az Intéző mindig megjeleníti a fájlok valódi kiterjesztését (.exe, .pdf stb.).",
        description_en: "Shows real file extensions in Explorer to prevent spoofed filenames.",
        risk: TweakRisk::Safe,
        requires_admin: false,
    },
    TweakDef {
        id: "ui_disable_bing_search",
        category: TweakCategory::UiAndShell,
        name_hu: "Bing webes keresés tiltása a Start menüben",
        name_en: "Disable Bing Search in Start Menu",
        description_hu: "A Start kereső csak a helyi fájlokban és programokban keres — gyorsabb és tisztább.",
        description_en: "Limits Start search to local apps and files for faster responses.",
        risk: TweakRisk::Safe,
        requires_admin: false,
    },
    TweakDef {
        id: "ui_classic_context_menu",
        category: TweakCategory::UiAndShell,
        name_hu: "Klasszikus jobbklikk menü (Windows 11)",
        name_en: "Classic Context Menu (Windows 11)",
        description_hu: "Közvetlenül a teljes jobbklikk menüt nyitja meg extra kattintás nélkül.",
        description_en: "Opens the full legacy context menu without clicking 'Show more options'.",
        risk: TweakRisk::Safe,
        requires_admin: false,
    },
];

pub const SERVICE_CATALOG: &[ServiceDef] = &[
    ServiceDef {
        name: "DiagTrack",
        display_name: "Connected User Experiences and Telemetry",
        description_hu: "Microsoft diagnosztikai és telemetriai adatgyűjtő szolgáltatás.",
        description_en: "Microsoft diagnostic and telemetry data collection service.",
        default_start: ServiceStartType::Automatic,
        recommended_start: ServiceStartType::Disabled,
        gaming_start: ServiceStartType::Disabled,
        note_hu: None,
        note_en: None,
    },
    ServiceDef {
        name: "dmwappushservice",
        display_name: "WAP Push Message Routing Service",
        description_hu: "Vezeték nélküli eszközmenedzsment üzenetirányítás, gyakran telemetriával együtt fut.",
        description_en: "Device management push routing often paired with telemetry.",
        default_start: ServiceStartType::Manual,
        recommended_start: ServiceStartType::Disabled,
        gaming_start: ServiceStartType::Disabled,
        note_hu: None,
        note_en: None,
    },
    ServiceDef {
        name: "MapsBroker",
        display_name: "Downloaded Maps Manager",
        description_hu: "Offline Windows térképek letöltéséért és frissítéséért felel.",
        description_en: "Handles offline downloaded maps for the Windows Maps app.",
        default_start: ServiceStartType::Automatic,
        recommended_start: ServiceStartType::Manual,
        gaming_start: ServiceStartType::Disabled,
        note_hu: None,
        note_en: None,
    },
    ServiceDef {
        name: "RetailDemo",
        display_name: "Retail Demo Service",
        description_hu: "Bolti bemutató módhoz szükséges szolgáltatás, otthoni gépen felesleges.",
        description_en: "Store display demo service not needed on personal PCs.",
        default_start: ServiceStartType::Manual,
        recommended_start: ServiceStartType::Disabled,
        gaming_start: ServiceStartType::Disabled,
        note_hu: None,
        note_en: None,
    },
    ServiceDef {
        name: "Fax",
        display_name: "Windows Fax Service",
        description_hu: "Régi faxküldő és -fogadó szolgáltatás.",
        description_en: "Legacy fax sending and receiving service.",
        default_start: ServiceStartType::Manual,
        recommended_start: ServiceStartType::Disabled,
        gaming_start: ServiceStartType::Disabled,
        note_hu: None,
        note_en: None,
    },
    ServiceDef {
        name: "SysMain",
        display_name: "SysMain (Superfetch)",
        description_hu: "Előtölti a gyakran használt alkalmazásokat a memóriába.",
        description_en: "Preloads frequently used apps into memory.",
        default_start: ServiceStartType::Automatic,
        recommended_start: ServiceStartType::Automatic,
        gaming_start: ServiceStartType::Manual,
        note_hu: Some("SSD-s játékos gépeken Kézi állásban csökkentheti a háttér-lemezterhelést."),
        note_en: Some("On SSD gaming PCs, Manual can reduce background disk bursts."),
    },
    ServiceDef {
        name: "WSearch",
        display_name: "Windows Search",
        description_hu: "Háttérben indexeli a fájlokat a gyorsabb keresésért.",
        description_en: "Indexes files in the background for instant Windows Search.",
        default_start: ServiceStartType::Automatic,
        recommended_start: ServiceStartType::Automatic,
        gaming_start: ServiceStartType::Manual,
        note_hu: Some("Kikapcsolva a fájlkeresés lassabb lesz az Intézőben."),
        note_en: Some("Disabling slows down file search inside Explorer."),
    },
    ServiceDef {
        name: "XblAuthManager",
        display_name: "Xbox Live Auth Manager",
        description_hu: "Xbox Live bejelentkezés és hitelesítés.",
        description_en: "Handles Xbox Live authentication and tokens.",
        default_start: ServiceStartType::Manual,
        recommended_start: ServiceStartType::Manual,
        gaming_start: ServiceStartType::Manual,
        note_hu: Some("Xbox Game Pass / Microsoft Store játékokhoz hagyd Kézi (Manual) módban."),
        note_en: Some("Keep Manual if you use Xbox Game Pass or Microsoft Store games."),
    },
];

pub fn find_tweak(tweak_id: &str) -> Option<&'static TweakDef> {
    TWEAK_CATALOG.iter().find(|t| t.id == tweak_id)
}

pub fn find_service(service_name: &str) -> Option<&'static ServiceDef> {
    SERVICE_CATALOG
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(service_name))
}
