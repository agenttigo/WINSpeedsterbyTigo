use crate::{collect_sysinfo_overview, SystemProvider};
use chrono::Utc;
use directories::ProjectDirs;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use serde::{Deserialize, Serialize};
use sysinfo::System;
use walkdir::WalkDir;
use ws_types::{
    AppxCategory, AppxPackageItem, DefenderStatus, DnsPreset, DriverClass, DriverHealthStatus,
    DriverInstallResult, DriverItem, DriverRepairAction, DriverUpdateItem, DriverUpdateSource,
    InstalledProgram, PersistenceAuditItem, PersistenceAuditResult, ProgramScope, RestorePointInfo,
    ServiceStartType, StartupImpact, StartupItem, StartupSource, SystemOverview,
    SystemRepairAction, SystemRepairResult, ThreatFinding, ThreatSeverity, WingetUpgradeItem,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MockDriversState {
    drivers: Vec<DriverItem>,
    wua_updates: Vec<DriverUpdateItem>,
}

impl MockDriversState {
    fn default_seeded() -> Self {
        let drivers = vec![
            DriverItem {
                id: "drv_nvidia_rtx4070".into(),
                device_name: "NVIDIA GeForce RTX 4070".into(),
                class: DriverClass::Display,
                manufacturer: "NVIDIA".into(),
                driver_version: "31.0.15.5244".into(),
                driver_date: "2024-05-14".into(),
                inf_name: "oem14.inf".into(),
                hardware_id: r"PCI\VEN_10DE&DEV_2786&SUBSYS_000010DE".into(),
                is_signed: true,
                signer: Some("Microsoft Windows Hardware Compatibility Publisher".into()),
                status: DriverHealthStatus::Healthy,
                problem_code: 0,
                age_days: 0,
                troubleshooting: None,
            },
            DriverItem {
                id: "drv_realtek_lan".into(),
                device_name: "Realtek PCIe 2.5GbE Family Controller".into(),
                class: DriverClass::Network,
                manufacturer: "Realtek".into(),
                driver_version: "10.68.815.2023".into(),
                driver_date: "2023-08-15".into(),
                inf_name: "oem21.inf".into(),
                hardware_id: r"PCI\VEN_10EC&DEV_8125&SUBSYS_812510EC".into(),
                is_signed: true,
                signer: Some("Microsoft Windows Hardware Compatibility Publisher".into()),
                status: DriverHealthStatus::Healthy,
                problem_code: 0,
                age_days: 0,
                troubleshooting: None,
            },
            DriverItem {
                id: "drv_intel_bt".into(),
                device_name: "Intel(R) Wireless Bluetooth(R)".into(),
                class: DriverClass::Bluetooth,
                manufacturer: "Intel Corporation".into(),
                driver_version: "22.180.0.2".into(),
                driver_date: "2023-06-11".into(),
                inf_name: "oem33.inf".into(),
                hardware_id: r"USB\VID_8087&PID_0033".into(),
                is_signed: true,
                signer: Some("Microsoft Windows Hardware Compatibility Publisher".into()),
                status: DriverHealthStatus::Error,
                problem_code: 28,
                age_days: 0,
                troubleshooting: None,
            },
            DriverItem {
                id: "drv_legacy_serial".into(),
                device_name: "Legacy USB-Serial Bridge CH340".into(),
                class: DriverClass::Usb,
                manufacturer: "WCH (Unsigned)".into(),
                driver_version: "3.5.2019.1".into(),
                driver_date: "2019-03-16".into(),
                inf_name: "oem48.inf".into(),
                hardware_id: r"USB\VID_1A86&PID_7523".into(),
                is_signed: false,
                signer: None,
                status: DriverHealthStatus::Warning,
                problem_code: 0,
                age_days: 0,
                troubleshooting: None,
            },
            DriverItem {
                id: "drv_realtek_audio".into(),
                device_name: "Realtek High Definition Audio".into(),
                class: DriverClass::Audio,
                manufacturer: "Realtek".into(),
                driver_version: "6.0.9718.1".into(),
                driver_date: "2026-08-22".into(),
                inf_name: "oem8.inf".into(),
                hardware_id: r"HDAUDIO\FUNC_01&VEN_10EC&DEV_1220".into(),
                is_signed: true,
                signer: Some("Microsoft Windows Hardware Compatibility Publisher".into()),
                status: DriverHealthStatus::Healthy,
                problem_code: 0,
                age_days: 0,
                troubleshooting: None,
            },
            DriverItem {
                id: "drv_nvme_std".into(),
                device_name: "Standard NVM Express Controller".into(),
                class: DriverClass::Storage,
                manufacturer: "Standard NVM Express".into(),
                driver_version: "10.0.26100.1882".into(),
                driver_date: "2026-06-21".into(),
                inf_name: "stornvme.inf".into(),
                hardware_id: r"PCI\VEN_144D&DEV_A80A".into(),
                is_signed: true,
                signer: Some("Microsoft Windows".into()),
                status: DriverHealthStatus::Healthy,
                problem_code: 0,
                age_days: 0,
                troubleshooting: None,
            },
            DriverItem {
                id: "drv_intel_me".into(),
                device_name: "Intel(R) Management Engine Interface".into(),
                class: DriverClass::Chipset,
                manufacturer: "Intel".into(),
                driver_version: "2345.5.42.0".into(),
                driver_date: "2024-11-08".into(),
                inf_name: "oem17.inf".into(),
                hardware_id: r"PCI\VEN_8086&DEV_7AE8".into(),
                is_signed: true,
                signer: Some("Microsoft Windows Hardware Compatibility Publisher".into()),
                status: DriverHealthStatus::Healthy,
                problem_code: 0,
                age_days: 0,
                troubleshooting: None,
            },
            DriverItem {
                id: "drv_amd_smbus".into(),
                device_name: "Intel(R) PCI Express Root Port".into(),
                class: DriverClass::Chipset,
                manufacturer: "Intel".into(),
                driver_version: "10.1.19600.8418".into(),
                driver_date: "2026-04-12".into(),
                inf_name: "oem3.inf".into(),
                hardware_id: r"PCI\VEN_8086&DEV_7A38".into(),
                is_signed: true,
                signer: Some("Microsoft Windows Hardware Compatibility Publisher".into()),
                status: DriverHealthStatus::Healthy,
                problem_code: 0,
                age_days: 0,
                troubleshooting: None,
            },
            DriverItem {
                id: "drv_usb_xhci".into(),
                device_name: "USB xHCI Compliant Host Controller".into(),
                class: DriverClass::Usb,
                manufacturer: "Generic USB xHCI".into(),
                driver_version: "10.0.26100.2454".into(),
                driver_date: "2026-10-05".into(),
                inf_name: "usbxhci.inf".into(),
                hardware_id: r"PCI\VEN_8086&DEV_7AE0".into(),
                is_signed: true,
                signer: Some("Microsoft Windows".into()),
                status: DriverHealthStatus::Healthy,
                problem_code: 0,
                age_days: 0,
                troubleshooting: None,
            },
            DriverItem {
                id: "drv_hid_mouse".into(),
                device_name: "HID-compliant mouse".into(),
                class: DriverClass::Input,
                manufacturer: "Microsoft".into(),
                driver_version: "10.0.26100.1150".into(),
                driver_date: "2026-03-01".into(),
                inf_name: "msmouse.inf".into(),
                hardware_id: r"HID\VID_046D&PID_C547".into(),
                is_signed: true,
                signer: Some("Microsoft Windows".into()),
                status: DriverHealthStatus::Healthy,
                problem_code: 0,
                age_days: 0,
                troubleshooting: None,
            },
        ];

        let wua_updates = vec![
            DriverUpdateItem {
                update_id: "wua_intel_bt_23100".into(),
                title: "Intel Corporation - Bluetooth - 23.100.0.4".into(),
                device_name: "Intel(R) Wireless Bluetooth(R)".into(),
                class: DriverClass::Bluetooth,
                current_version: Some("22.180.0.2".into()),
                available_version: "23.100.0.4".into(),
                release_date: Some("2026-11-12".into()),
                size_bytes: 28_400_000,
                source: DriverUpdateSource::WindowsUpdate,
                is_whql: true,
                can_auto_install: true,
                vendor_url: None,
            },
            DriverUpdateItem {
                update_id: "wua_realtek_lan_1073".into(),
                title: "Realtek - Net - 10.73.815.2026".into(),
                device_name: "Realtek PCIe 2.5GbE Family Controller".into(),
                class: DriverClass::Network,
                current_version: Some("10.68.815.2023".into()),
                available_version: "10.73.815.2026".into(),
                release_date: Some("2026-09-20".into()),
                size_bytes: 11_200_000,
                source: DriverUpdateSource::WindowsUpdate,
                is_whql: true,
                can_auto_install: true,
                vendor_url: None,
            },
            DriverUpdateItem {
                update_id: "wua_intel_me_2428".into(),
                title: "Intel - System - 2428.6.1.0".into(),
                device_name: "Intel(R) Management Engine Interface".into(),
                class: DriverClass::Chipset,
                current_version: Some("2345.5.42.0".into()),
                available_version: "2428.6.1.0".into(),
                release_date: Some("2026-10-08".into()),
                size_bytes: 16_800_000,
                source: DriverUpdateSource::WindowsUpdate,
                is_whql: true,
                can_auto_install: true,
                vendor_url: None,
            },
        ];

        Self {
            drivers,
            wua_updates,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MockServiceState {
    start_type: ServiceStartType,
    running: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MockOptimizerState {
    startup_items: Vec<StartupItem>,
    tweaks: HashMap<String, bool>,
    services: HashMap<String, MockServiceState>,
    dns_preset: DnsPreset,
    appx_packages: Vec<AppxPackageItem>,
    winget_upgrades: Vec<WingetUpgradeItem>,
    #[serde(default)]
    installed_programs: Vec<InstalledProgram>,
}

impl MockOptimizerState {
    fn default_seeded() -> Self {
        let startup_items = vec![
            StartupItem {
                id: "hkcu:OneDrive".into(),
                name: "Microsoft OneDrive".into(),
                command: r#""C:\Users\User\AppData\Local\Microsoft\OneDrive\OneDrive.exe" /background"#.into(),
                location: r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run".into(),
                source: StartupSource::RegistryHkcu,
                enabled: true,
                impact: StartupImpact::High,
                publisher: Some("Microsoft Corporation".into()),
                requires_admin: false,
            },
            StartupItem {
                id: "hkcu:Discord".into(),
                name: "Discord".into(),
                command: r#""C:\Users\User\AppData\Local\Discord\Update.exe" --processStart Discord.exe"#.into(),
                location: r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run".into(),
                source: StartupSource::RegistryHkcu,
                enabled: true,
                impact: StartupImpact::High,
                publisher: Some("Discord Inc.".into()),
                requires_admin: false,
            },
            StartupItem {
                id: "hkcu:Spotify".into(),
                name: "Spotify".into(),
                command: r#""C:\Users\User\AppData\Roaming\Spotify\Spotify.exe" --autostart"#.into(),
                location: r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run".into(),
                source: StartupSource::RegistryHkcu,
                enabled: true,
                impact: StartupImpact::Medium,
                publisher: Some("Spotify AB".into()),
                requires_admin: false,
            },
            StartupItem {
                id: "hklm:AdobeCC".into(),
                name: "Adobe Creative Cloud".into(),
                command: r#""C:\Program Files\Adobe\Adobe Creative Cloud\ACC\Creative Cloud.exe" --showwindow=false"#.into(),
                location: r"HKLM\Software\Microsoft\Windows\CurrentVersion\Run".into(),
                source: StartupSource::RegistryHklm,
                enabled: true,
                impact: StartupImpact::High,
                publisher: Some("Adobe Inc.".into()),
                requires_admin: true,
            },
            StartupItem {
                id: "hkcu:Steam".into(),
                name: "Steam Client Bootstrapper".into(),
                command: r#""C:\Program Files (x86)\Steam\steam.exe" -silent"#.into(),
                location: r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run".into(),
                source: StartupSource::RegistryHkcu,
                enabled: false,
                impact: StartupImpact::High,
                publisher: Some("Valve Corporation".into()),
                requires_admin: false,
            },
            StartupItem {
                id: "folder:EpicGames".into(),
                name: "EpicGamesLauncher".into(),
                command: r"C:\Users\User\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup\EpicGames.lnk".into(),
                location: "Startup Folder".into(),
                source: StartupSource::StartupFolder,
                enabled: true,
                impact: StartupImpact::Medium,
                publisher: Some("Epic Games, Inc.".into()),
                requires_admin: false,
            },
            StartupItem {
                id: "task:EdgeUpdate".into(),
                name: "Microsoft Edge Update Task".into(),
                command: r"ScheduledTask: \MicrosoftEdgeUpdateTaskMachineCore".into(),
                location: "Task Scheduler".into(),
                source: StartupSource::ScheduledTask,
                enabled: true,
                impact: StartupImpact::Low,
                publisher: Some("Microsoft Corporation".into()),
                requires_admin: true,
            },
            StartupItem {
                id: "hklm:RealtekAudio".into(),
                name: "Realtek HD Audio Manager".into(),
                command: r#""C:\Program Files\Realtek\Audio\HDA\RtkAudUService64.exe" -background"#.into(),
                location: r"HKLM\Software\Microsoft\Windows\CurrentVersion\Run".into(),
                source: StartupSource::RegistryHklm,
                enabled: true,
                impact: StartupImpact::Low,
                publisher: Some("Realtek Semiconductor".into()),
                requires_admin: true,
            },
        ];

        let mut tweaks = HashMap::new();
        for (id, val) in [
            ("privacy_telemetry", false),
            ("privacy_ad_id", false),
            ("privacy_start_suggestions", false),
            ("privacy_activity_history", false),
            ("perf_game_mode", true),
            ("perf_power_plan", false),
            ("perf_background_apps", false),
            ("ui_show_extensions", false),
            ("ui_disable_bing_search", false),
            ("ui_classic_context_menu", false),
        ] {
            tweaks.insert(id.to_string(), val);
        }

        let mut services = HashMap::new();
        for (name, start_type, running) in [
            ("DiagTrack", ServiceStartType::Automatic, true),
            ("dmwappushservice", ServiceStartType::Manual, false),
            ("MapsBroker", ServiceStartType::Automatic, false),
            ("RetailDemo", ServiceStartType::Manual, false),
            ("Fax", ServiceStartType::Manual, false),
            ("SysMain", ServiceStartType::Automatic, true),
            ("WSearch", ServiceStartType::Automatic, true),
            ("XblAuthManager", ServiceStartType::Manual, false),
        ] {
            services.insert(
                name.to_string(),
                MockServiceState { start_type, running },
            );
        }

        let appx_packages = vec![
            AppxPackageItem {
                package_name: "Clipchamp.Clipchamp".into(),
                package_full_name: "Clipchamp.Clipchamp_3.1.120_x64__yxz26nhyzhsrt".into(),
                display_name: "Microsoft Clipchamp".into(),
                publisher: "Microsoft Corp.".into(),
                version: "3.1.120.0".into(),
                category: AppxCategory::Bloatware,
                protected: false,
                description_hu: "Előre telepített webes videószerkesztő.".into(),
                description_en: "Preinstalled web-based video editor.".into(),
            },
            AppxPackageItem {
                package_name: "Microsoft.MicrosoftSolitaireCollection".into(),
                package_full_name: "Microsoft.MicrosoftSolitaireCollection_4.20_x64__8wekyb3d8bbwe".into(),
                display_name: "Solitaire & Casual Games".into(),
                publisher: "Microsoft Studios".into(),
                version: "4.20.912.0".into(),
                category: AppxCategory::Bloatware,
                protected: false,
                description_hu: "Előre telepített kártyajáték-gyűjtemény.".into(),
                description_en: "Preinstalled card and casual games bundle.".into(),
            },
            AppxPackageItem {
                package_name: "Microsoft.BingNews".into(),
                package_full_name: "Microsoft.BingNews_4.55.622_x64__8wekyb3d8bbwe".into(),
                display_name: "Microsoft News".into(),
                publisher: "Microsoft Corp.".into(),
                version: "4.55.622.0".into(),
                category: AppxCategory::Bloatware,
                protected: false,
                description_hu: "Híraggregátor alkalmazás értesítésekkel.".into(),
                description_en: "News feed app with push notifications.".into(),
            },
            AppxPackageItem {
                package_name: "Microsoft.BingWeather".into(),
                package_full_name: "Microsoft.BingWeather_4.53.621_x64__8wekyb3d8bbwe".into(),
                display_name: "MSN Weather".into(),
                publisher: "Microsoft Corp.".into(),
                version: "4.53.621.0".into(),
                category: AppxCategory::Bloatware,
                protected: false,
                description_hu: "Időjárás-jelentő widget és alkalmazás.".into(),
                description_en: "Weather forecast app and widget backend.".into(),
            },
            AppxPackageItem {
                package_name: "Microsoft.WindowsFeedbackHub".into(),
                package_full_name: "Microsoft.WindowsFeedbackHub_1.2408_x64__8wekyb3d8bbwe".into(),
                display_name: "Feedback Hub".into(),
                publisher: "Microsoft Corp.".into(),
                version: "1.2408.110.0".into(),
                category: AppxCategory::Optional,
                protected: false,
                description_hu: "Microsoft visszajelzés-beküldő alkalmazás.".into(),
                description_en: "Microsoft feedback and diagnostics submission app.".into(),
            },
            AppxPackageItem {
                package_name: "Microsoft.YourPhone".into(),
                package_full_name: "Microsoft.YourPhone_1.24102_x64__8wekyb3d8bbwe".into(),
                display_name: "Phone Link".into(),
                publisher: "Microsoft Corp.".into(),
                version: "1.24102.98.0".into(),
                category: AppxCategory::Optional,
                protected: false,
                description_hu: "Telefonos értesítések és SMS szinkronizáció.".into(),
                description_en: "Syncs phone notifications, calls, and texts.".into(),
            },
            AppxPackageItem {
                package_name: "Microsoft.Copilot".into(),
                package_full_name: "Microsoft.Copilot_1.0.21_x64__8wekyb3d8bbwe".into(),
                display_name: "Microsoft Copilot".into(),
                publisher: "Microsoft Corp.".into(),
                version: "1.0.21.0".into(),
                category: AppxCategory::Bloatware,
                protected: false,
                description_hu: "Beépített Copilot web-wrapper alkalmazás.".into(),
                description_en: "Preinstalled Copilot desktop wrapper app.".into(),
            },
            AppxPackageItem {
                package_name: "Microsoft.WindowsStore".into(),
                package_full_name: "Microsoft.WindowsStore_22410_x64__8wekyb3d8bbwe".into(),
                display_name: "Microsoft Store".into(),
                publisher: "Microsoft Corp.".into(),
                version: "22410.1401.0".into(),
                category: AppxCategory::Protected,
                protected: true,
                description_hu: "Védett rendszerösszetevő az alkalmazásfrissítésekhez.".into(),
                description_en: "Protected OS component required for Store updates.".into(),
            },
            AppxPackageItem {
                package_name: "Microsoft.SecHealthUI".into(),
                package_full_name: "Microsoft.SecHealthUI_1000.26100_x64__8wekyb3d8bbwe".into(),
                display_name: "Windows Security".into(),
                publisher: "Microsoft Corp.".into(),
                version: "1000.26100.0".into(),
                category: AppxCategory::Protected,
                protected: true,
                description_hu: "Védett Windows Defender biztonsági központ.".into(),
                description_en: "Protected Windows Defender Security interface.".into(),
            },
            AppxPackageItem {
                package_name: "Microsoft.WindowsTerminal".into(),
                package_full_name: "Microsoft.WindowsTerminal_1.21.2911_x64__8wekyb3d8bbwe".into(),
                display_name: "Windows Terminal".into(),
                publisher: "Microsoft Corp.".into(),
                version: "1.21.2911.0".into(),
                category: AppxCategory::Protected,
                protected: true,
                description_hu: "Védett parancssori alkalmazás.".into(),
                description_en: "Protected modern Windows command-line host.".into(),
            },
        ];

        let winget_upgrades = vec![
            WingetUpgradeItem {
                id: "Google.Chrome".into(),
                name: "Google Chrome".into(),
                installed_version: "131.0.6778.86".into(),
                available_version: "132.0.6834.111".into(),
                source: "winget".into(),
            },
            WingetUpgradeItem {
                id: "Microsoft.VisualStudioCode".into(),
                name: "Microsoft Visual Studio Code".into(),
                installed_version: "1.95.3".into(),
                available_version: "1.96.4".into(),
                source: "winget".into(),
            },
            WingetUpgradeItem {
                id: "7zip.7zip".into(),
                name: "7-Zip".into(),
                installed_version: "24.08".into(),
                available_version: "24.09".into(),
                source: "winget".into(),
            },
            WingetUpgradeItem {
                id: "VideoLAN.VLC".into(),
                name: "VLC media player".into(),
                installed_version: "3.0.20".into(),
                available_version: "3.0.21".into(),
                source: "winget".into(),
            },
            WingetUpgradeItem {
                id: "Git.Git".into(),
                name: "Git".into(),
                installed_version: "2.47.0".into(),
                available_version: "2.48.1".into(),
                source: "winget".into(),
            },
            WingetUpgradeItem {
                id: "Microsoft.PowerToys".into(),
                name: "Microsoft PowerToys".into(),
                installed_version: "0.86.0".into(),
                available_version: "0.88.0".into(),
                source: "winget".into(),
            },
        ];

        let installed_programs = vec![
            InstalledProgram {
                id: "hklm64:7-Zip".into(),
                display_name: "7-Zip 24.09 (x64)".into(),
                publisher: "Igor Pavlov".into(),
                version: "24.09".into(),
                install_date: "20261110".into(),
                estimated_size_kb: 5_800,
                install_location: None,
                scope: ProgramScope::Machine,
                has_quiet_uninstall: true,
                requires_admin: true,
            },
            InstalledProgram {
                id: "hklm64:PDF24Creator".into(),
                display_name: "PDF24 Creator".into(),
                publisher: "geek software GmbH".into(),
                version: "11.35.0".into(),
                install_date: "20261002".into(),
                estimated_size_kb: 412_000,
                install_location: None,
                scope: ProgramScope::Machine,
                has_quiet_uninstall: true,
                requires_admin: true,
            },
            InstalledProgram {
                id: "hkcu:Discord".into(),
                display_name: "Discord".into(),
                publisher: "Discord Inc.".into(),
                version: "1.0.9175".into(),
                install_date: "20260918".into(),
                estimated_size_kb: 248_000,
                install_location: None,
                scope: ProgramScope::User,
                has_quiet_uninstall: true,
                requires_admin: false,
            },
            InstalledProgram {
                id: "hklm64:VLC".into(),
                display_name: "VLC media player".into(),
                publisher: "VideoLAN".into(),
                version: "3.0.20".into(),
                install_date: "20260825".into(),
                estimated_size_kb: 145_000,
                install_location: None,
                scope: ProgramScope::Machine,
                has_quiet_uninstall: true,
                requires_admin: true,
            },
        ];

        Self {
            startup_items,
            tweaks,
            services,
            dns_preset: DnsPreset::Dhcp,
            appx_packages,
            winget_upgrades,
            installed_programs,
        }
    }
}

pub struct MockWindowsProvider {
    sys: Mutex<System>,
    sandbox_root: PathBuf,
    restore_points_file: PathBuf,
    optimizer_state_file: PathBuf,
    drivers_state_file: PathBuf,
    env_map: HashMap<String, PathBuf>,
}

impl MockWindowsProvider {
    pub fn new() -> Self {
        let (cache_base, data_base) =
            if let Some(proj) = ProjectDirs::from("io", "tigo", "WINSpeedster") {
                (proj.cache_dir().to_path_buf(), proj.data_local_dir().to_path_buf())
            } else {
                let tmp = std::env::temp_dir().join("WINSpeedsterDev");
                (tmp.join("cache"), tmp.join("data"))
            };

        let sandbox_root = cache_base.join("mock_windows_fs");
        let restore_points_file = data_base.join("mock_restore_points.json");
        let optimizer_state_file = data_base.join("mock_optimizer_state.json");
        let drivers_state_file = data_base.join("mock_drivers_state.json");

        let mut env_map = HashMap::new();
        env_map.insert("TEMP".to_string(), sandbox_root.join("Temp"));
        env_map.insert("LOCALAPPDATA".to_string(), sandbox_root.join("LocalAppData"));
        env_map.insert("APPDATA".to_string(), sandbox_root.join("AppData"));
        env_map.insert("USERPROFILE".to_string(), sandbox_root.join("UserProfile"));
        env_map.insert("WINDIR".to_string(), sandbox_root.join("Windows"));
        env_map.insert("PROGRAMDATA".to_string(), sandbox_root.join("ProgramData"));

        let mut sys = System::new_all();
        sys.refresh_cpu_usage();

        let provider = Self {
            sys: Mutex::new(sys),
            sandbox_root,
            restore_points_file,
            optimizer_state_file,
            drivers_state_file,
            env_map,
        };

        // Seed sandbox only on first creation
        if !provider.sandbox_root.exists() {
            let _ = provider.seed_sandbox();
        }
        provider.ensure_default_restore_point();
        provider.ensure_optimizer_state();
        provider.ensure_drivers_state();
        provider
    }

    fn ensure_drivers_state(&self) {
        if self.drivers_state_file.exists() {
            return;
        }
        let state = MockDriversState::default_seeded();
        let _ = self.save_drivers_state(&state);
    }

    fn load_drivers_state(&self) -> MockDriversState {
        fs::read_to_string(&self.drivers_state_file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(MockDriversState::default_seeded)
    }

    fn save_drivers_state(&self, state: &MockDriversState) -> Result<(), String> {
        if let Some(parent) = self.drivers_state_file.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
        fs::write(&self.drivers_state_file, json).map_err(|e| e.to_string())
    }

    fn ensure_optimizer_state(&self) {
        if self.optimizer_state_file.exists() {
            return;
        }
        let state = MockOptimizerState::default_seeded();
        let _ = self.save_optimizer_state(&state);
    }

    fn load_optimizer_state(&self) -> MockOptimizerState {
        fs::read_to_string(&self.optimizer_state_file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(MockOptimizerState::default_seeded)
    }

    fn save_optimizer_state(&self, state: &MockOptimizerState) -> Result<(), String> {
        if let Some(parent) = self.optimizer_state_file.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
        fs::write(&self.optimizer_state_file, json).map_err(|e| e.to_string())
    }

    fn recycle_bin_dir(&self) -> PathBuf {
        self.sandbox_root.join("RecycleBin")
    }

    fn write_dummy_file(path: &Path, size_bytes: usize, seed: u8) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut file = File::create(path).map_err(|e| e.to_string())?;
        let chunk_len = 8192.min(size_bytes.max(1));
        let mut buf = vec![seed; chunk_len];
        for (i, b) in buf.iter_mut().enumerate() {
            *b = seed.wrapping_add((i % 251) as u8);
        }
        let mut remaining = size_bytes;
        while remaining > 0 {
            let to_write = remaining.min(buf.len());
            file.write_all(&buf[..to_write]).map_err(|e| e.to_string())?;
            remaining -= to_write;
        }
        Ok(())
    }

    fn seed_sandbox(&self) -> Result<(), String> {
        let local = &self.env_map["LOCALAPPDATA"];
        let roaming = &self.env_map["APPDATA"];
        let temp = &self.env_map["TEMP"];
        let windir = &self.env_map["WINDIR"];
        let prog = &self.env_map["PROGRAMDATA"];
        let user = &self.env_map["USERPROFILE"];
        let recycle = self.recycle_bin_dir();

        // ~21 MB total of realistic safe dummy cache files
        let samples: Vec<(PathBuf, usize, u8)> = vec![
            // Windows System
            (temp.join("win_setup_a81f.tmp"), 1_450_000, 11),
            (temp.join("chrome_installer_old.tmp"), 980_000, 12),
            (temp.join("aria-debug-4120.log"), 420_000, 13),
            (temp.join("update_unpack/pkg_01.cab"), 1_120_000, 14),
            (windir.join("Temp/DISM_cache_01.tmp"), 890_000, 21),
            (windir.join("Temp/CBS_persist.log"), 340_000, 22),
            (local.join("Microsoft/Windows/Explorer/thumbcache_256.db"), 760_000, 31),
            (local.join("Microsoft/Windows/Explorer/thumbcache_1024.db"), 1_310_000, 32),
            (local.join("D3DSCache/dx12_shader_001.bin"), 1_640_000, 41),
            (local.join("D3DSCache/dx12_pipeline_002.bin"), 1_180_000, 42),
            (prog.join("Microsoft/Windows/WER/ReportArchive/app_crash_01.wer"), 210_000, 51),
            (local.join("CrashDumps/explorer.exe.8812.dmp"), 1_240_000, 52),
            (windir.join("SoftwareDistribution/Download/KB5049981_part.esd"), 2_050_000, 55),
            // Recycle Bin
            (recycle.join("old_archive_export.zip"), 1_850_000, 61),
            (recycle.join("screen_recording_draft.mp4"), 1_420_000, 62),
            // Browsers
            (local.join("Google/Chrome/User Data/Default/Cache/f_0001a2"), 1_320_000, 71),
            (local.join("Google/Chrome/User Data/Default/Cache/f_0001b9"), 960_000, 72),
            (local.join("Google/Chrome/User Data/Default/Code Cache/js/chunk_01"), 480_000, 73),
            (local.join("Microsoft/Edge/User Data/Default/Cache/f_000441"), 890_000, 81),
            (local.join("Microsoft/Edge/User Data/Default/Code Cache/js/edge_01"), 410_000, 82),
            (local.join("Mozilla/Firefox/Profiles/default.dev/cache2/entries/A19F2C"), 730_000, 91),
            (local.join("BraveSoftware/Brave-Browser/User Data/Default/Cache/f_0010"), 540_000, 95),
            // Dev & Gaming
            (roaming.join("npm-cache/_cacache/index-v5/pack_01"), 680_000, 101),
            (local.join("pnpm/store/v3/tmp_pkg_99"), 510_000, 102),
            (user.join(".cargo/registry/cache/crate_bundle_01.crate"), 940_000, 111),
            (local.join("pip/Cache/http-v2/wheel_cache_01"), 620_000, 112),
            (local.join("NuGet/v3-cache/pkg_index_01.dat"), 430_000, 113),
            (local.join("Steam/htmlcache/Cache/f_00281a"), 790_000, 121),
            (local.join("EpicGamesLauncher/Saved/webcache_4430/cache_01.bin"), 640_000, 122),
            // Also seed two intentional duplicate files inside sandbox/Documents for duplicate finder demos
            (user.join("Documents/Backups/report_2026_copy_A.pdf"), 524_288, 200),
            (user.join("Documents/Archive/report_2026_copy_B.pdf"), 524_288, 200),
            (user.join("Downloads/installer_backup_1.bin"), 1_048_576, 210),
            (user.join("Downloads/installer_backup_2.bin"), 1_048_576, 210),
        ];

        for (path, size, seed) in samples {
            Self::write_dummy_file(&path, size, seed)?;
        }

        // Harmless self-test demo files for Phase 4 Malware Finder (never real malware)
        let dbl_ext = user.join("Downloads/invoice_2026.pdf.exe");
        if let Some(parent) = dbl_ext.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&dbl_ext, b"WINSpeedster harmless double-extension test file\n")
            .map_err(|e| e.to_string())?;

        let sig_demo = temp.join("ws_demo_dropper.ps1");
        if let Some(parent) = sig_demo.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(
            &sig_demo,
            b"# Harmless test script\n# WINSPEEDSTER-SAFE-TEST-SIGNATURE-V1\n",
        )
        .map_err(|e| e.to_string())?;

        // Seed dummy leftover folders for Deep Uninstaller demo
        let _ = Self::write_dummy_file(&roaming.join("Discord/Cache/data_0"), 420_000, 141);
        let _ = Self::write_dummy_file(&local.join("PDF24/temp/job_01.tmp"), 310_000, 142);

        Ok(())
    }

    fn ensure_default_restore_point(&self) {
        if self.restore_points_file.exists() {
            return;
        }
        let initial = vec![RestorePointInfo {
            sequence_number: 1,
            description: "WINSpeedster initial baseline (simulated)".to_string(),
            created_at: Utc::now().to_rfc3339(),
            restore_point_type: "APPLICATION_INSTALL".to_string(),
            is_mock: true,
        }];
        let _ = self.save_restore_points(&initial);
    }

    fn load_restore_points(&self) -> Vec<RestorePointInfo> {
        fs::read_to_string(&self.restore_points_file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save_restore_points(&self, items: &[RestorePointInfo]) -> Result<(), String> {
        if let Some(parent) = self.restore_points_file.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(items).map_err(|e| e.to_string())?;
        fs::write(&self.restore_points_file, json).map_err(|e| e.to_string())
    }
}

impl Default for MockWindowsProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemProvider for MockWindowsProvider {
    fn get_system_overview(&self) -> SystemOverview {
        let mut sys = self.sys.lock().unwrap_or_else(|e| e.into_inner());
        collect_sysinfo_overview(&mut sys, true, true, "macOS Dev · Windows 11 Sim")
    }

    fn is_elevated(&self) -> bool {
        true
    }

    fn is_mock_mode(&self) -> bool {
        true
    }

    fn expand_env_path(&self, raw: &str) -> Option<PathBuf> {
        let mut expanded = raw.to_string();
        for (key, value) in &self.env_map {
            let token = format!("%{}%", key);
            if expanded.to_uppercase().contains(&token) {
                let replacement = value.to_string_lossy().to_string();
                let upper = expanded.to_uppercase();
                if let Some(idx) = upper.find(&token) {
                    expanded.replace_range(idx..idx + token.len(), &replacement);
                }
            }
        }
        let normalized = expanded.replace('\\', "/");
        Some(PathBuf::from(normalized))
    }

    fn query_recycle_bin(&self) -> Result<(u64, u64), String> {
        let dir = self.recycle_bin_dir();
        if !dir.exists() {
            return Ok((0, 0));
        }
        let mut bytes = 0u64;
        let mut count = 0u64;
        for entry in WalkDir::new(&dir).into_iter().filter_map(Result::ok) {
            if entry.file_type().is_file() {
                if let Ok(meta) = entry.metadata() {
                    bytes += meta.len();
                    count += 1;
                }
            }
        }
        Ok((bytes, count))
    }

    fn empty_recycle_bin(&self) -> Result<(u64, u64), String> {
        let dir = self.recycle_bin_dir();
        if !dir.exists() {
            return Ok((0, 0));
        }
        let mut bytes = 0u64;
        let mut count = 0u64;
        for entry in WalkDir::new(&dir).into_iter().filter_map(Result::ok) {
            if entry.file_type().is_file() {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                if fs::remove_file(entry.path()).is_ok() {
                    bytes += size;
                    count += 1;
                }
            }
        }
        Ok((bytes, count))
    }

    fn list_restore_points(&self) -> Result<Vec<RestorePointInfo>, String> {
        let mut items = self.load_restore_points();
        items.sort_by(|a, b| b.sequence_number.cmp(&a.sequence_number));
        Ok(items)
    }

    fn create_restore_point(&self, description: &str) -> Result<RestorePointInfo, String> {
        let mut items = self.load_restore_points();
        let next_seq = items.iter().map(|i| i.sequence_number).max().unwrap_or(0) + 1;
        let item = RestorePointInfo {
            sequence_number: next_seq,
            description: description.trim().to_string(),
            created_at: Utc::now().to_rfc3339(),
            restore_point_type: "MODIFY_SETTINGS".to_string(),
            is_mock: true,
        };
        items.push(item.clone());
        self.save_restore_points(&items)?;
        Ok(item)
    }

    fn default_scan_roots(&self) -> Vec<String> {
        let mut roots = vec![self.sandbox_root.to_string_lossy().to_string()];
        if let Some(home) = std::env::var_os("HOME") {
            let home_path = PathBuf::from(home);
            let downloads = home_path.join("Downloads");
            if downloads.exists() {
                roots.push(downloads.to_string_lossy().to_string());
            }
            let docs = home_path.join("Documents");
            if docs.exists() {
                roots.push(docs.to_string_lossy().to_string());
            }
        }
        roots
    }

    fn reset_mock_sandbox(&self) -> Result<(), String> {
        if self.sandbox_root.exists() {
            fs::remove_dir_all(&self.sandbox_root).map_err(|e| e.to_string())?;
        }
        let state = MockOptimizerState::default_seeded();
        self.save_optimizer_state(&state)?;
        let drv_state = MockDriversState::default_seeded();
        self.save_drivers_state(&drv_state)?;
        self.seed_sandbox()
    }

    fn list_startup_items(&self) -> Result<Vec<StartupItem>, String> {
        Ok(self.load_optimizer_state().startup_items)
    }

    fn set_startup_enabled(&self, item_id: &str, enabled: bool) -> Result<bool, String> {
        let mut state = self.load_optimizer_state();
        let item = state
            .startup_items
            .iter_mut()
            .find(|i| i.id == item_id)
            .ok_or_else(|| format!("Startup item not found: {item_id}"))?;
        let previous = item.enabled;
        item.enabled = enabled;
        self.save_optimizer_state(&state)?;
        Ok(previous)
    }

    fn get_tweak_state(&self, tweak_id: &str) -> Result<bool, String> {
        Ok(*self
            .load_optimizer_state()
            .tweaks
            .get(tweak_id)
            .unwrap_or(&false))
    }

    fn set_tweak_state(&self, tweak_id: &str, applied: bool) -> Result<bool, String> {
        let mut state = self.load_optimizer_state();
        let previous = state.tweaks.insert(tweak_id.to_string(), applied).unwrap_or(false);
        self.save_optimizer_state(&state)?;
        Ok(previous)
    }

    fn query_service_state(&self, service_name: &str) -> Result<(ServiceStartType, bool), String> {
        let state = self.load_optimizer_state();
        let entry = state
            .services
            .get(service_name)
            .ok_or_else(|| format!("Service not found: {service_name}"))?;
        Ok((entry.start_type, entry.running))
    }

    fn set_service_start_type(
        &self,
        service_name: &str,
        start_type: ServiceStartType,
    ) -> Result<ServiceStartType, String> {
        let mut state = self.load_optimizer_state();
        let entry = state
            .services
            .get_mut(service_name)
            .ok_or_else(|| format!("Service not found: {service_name}"))?;
        let previous = entry.start_type;
        entry.start_type = start_type;
        entry.running = start_type == ServiceStartType::Automatic;
        self.save_optimizer_state(&state)?;
        Ok(previous)
    }

    fn get_dns_preset(&self) -> Result<DnsPreset, String> {
        Ok(self.load_optimizer_state().dns_preset)
    }

    fn set_dns_preset(&self, preset: DnsPreset) -> Result<DnsPreset, String> {
        let mut state = self.load_optimizer_state();
        let previous = state.dns_preset;
        state.dns_preset = preset;
        self.save_optimizer_state(&state)?;
        Ok(previous)
    }

    fn flush_dns(&self) -> Result<String, String> {
        Ok("Simulated DNS resolver cache flush completed.".to_string())
    }

    fn list_appx_packages(&self) -> Result<Vec<AppxPackageItem>, String> {
        Ok(self.load_optimizer_state().appx_packages)
    }

    fn remove_appx_package(&self, package_name: &str) -> Result<(), String> {
        let mut state = self.load_optimizer_state();
        let before = state.appx_packages.len();
        state
            .appx_packages
            .retain(|p| !p.package_name.eq_ignore_ascii_case(package_name));
        if state.appx_packages.len() == before {
            return Err(format!("Package not found: {package_name}"));
        }
        self.save_optimizer_state(&state)
    }

    fn list_winget_upgrades(&self) -> Result<Vec<WingetUpgradeItem>, String> {
        Ok(self.load_optimizer_state().winget_upgrades)
    }

    fn upgrade_winget_package(&self, package_id: &str, interactive: bool) -> Result<String, String> {
        let mut state = self.load_optimizer_state();
        let before = state.winget_upgrades.len();
        state
            .winget_upgrades
            .retain(|u| !u.id.eq_ignore_ascii_case(package_id));
        if state.winget_upgrades.len() == before {
            return Err(format!("Upgrade not found: {package_id}"));
        }
        self.save_optimizer_state(&state)?;
        if interactive {
            Ok(format!("Simulated interactive installer launched for {package_id}."))
        } else {
            Ok(format!("Simulated upgrade completed for {package_id}."))
        }
    }

    fn list_drivers(&self) -> Result<Vec<DriverItem>, String> {
        Ok(self.load_drivers_state().drivers)
    }

    fn check_wua_driver_updates(&self) -> Result<Vec<DriverUpdateItem>, String> {
        Ok(self.load_drivers_state().wua_updates)
    }

    fn install_wua_driver_updates(
        &self,
        update_ids: &[String],
    ) -> Result<DriverInstallResult, String> {
        let mut state = self.load_drivers_state();
        let mut installed_ids = Vec::new();
        let mut failed = Vec::new();
        let mut logs = Vec::new();

        for id in update_ids {
            if let Some(pos) = state.wua_updates.iter().position(|u| u.update_id == *id) {
                let upd = state.wua_updates.remove(pos);
                if let Some(drv) = state
                    .drivers
                    .iter_mut()
                    .find(|d| d.device_name == upd.device_name)
                {
                    drv.driver_version = upd.available_version.clone();
                    drv.driver_date = upd
                        .release_date
                        .clone()
                        .unwrap_or_else(|| Utc::now().format("%Y-%m-%d").to_string());
                    drv.problem_code = 0;
                    drv.status = DriverHealthStatus::Healthy;
                }
                installed_ids.push(id.clone());
                logs.push(format!("[OK] Installed {}", upd.title));
            } else {
                failed.push(format!("Update not found: {id}"));
            }
        }
        self.save_drivers_state(&state)?;
        Ok(DriverInstallResult {
            installed_ids,
            failed,
            reboot_required: true,
            backup_path: None,
            output: logs.join("\n"),
        })
    }

    fn export_drivers(&self, target_dir: &Path) -> Result<(usize, u64), String> {
        let state = self.load_drivers_state();
        let mut count = 0usize;
        let mut total_bytes = 0u64;
        for drv in state.drivers.iter().filter(|d| d.inf_name.starts_with("oem")) {
            let folder = target_dir.join(drv.inf_name.trim_end_matches(".inf"));
            fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
            let inf_path = folder.join(&drv.inf_name);
            let content = format!(
                "; Simulated backup for {}\n; Version: {}\n; HardwareId: {}\n",
                drv.device_name, drv.driver_version, drv.hardware_id
            );
            fs::write(&inf_path, content.as_bytes()).map_err(|e| e.to_string())?;
            total_bytes += content.len() as u64;

            let sys_path = folder.join(format!("{}.sys", drv.id));
            let sys_bytes = vec![0x5Au8; 64 * 1024];
            fs::write(&sys_path, &sys_bytes).map_err(|e| e.to_string())?;
            total_bytes += sys_bytes.len() as u64;
            count += 1;
        }
        Ok((count, total_bytes))
    }

    fn restore_drivers_from_dir(&self, source_dir: &Path) -> Result<String, String> {
        let inf_count = WalkDir::new(source_dir)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| {
                e.file_type().is_file()
                    && e.path()
                        .extension()
                        .map(|x| x.eq_ignore_ascii_case("inf"))
                        .unwrap_or(false)
            })
            .count();
        if inf_count == 0 {
            return Err("No .inf driver packages found in backup directory.".to_string());
        }
        Ok(format!(
            "Simulated pnputil restore verified {inf_count} driver package(s)."
        ))
    }

    fn scan_pnp_devices(&self) -> Result<String, String> {
        Ok("Simulated PnP hardware scan completed: all buses refreshed.".to_string())
    }

    fn repair_driver_device(
        &self,
        device_id: &str,
        action: DriverRepairAction,
    ) -> Result<String, String> {
        let mut state = self.load_drivers_state();
        let drv = state
            .drivers
            .iter_mut()
            .find(|d| d.id == device_id)
            .ok_or_else(|| "Device not found.".to_string())?;
        drv.problem_code = 0;
        drv.status = if drv.is_signed {
            DriverHealthStatus::Healthy
        } else {
            DriverHealthStatus::Warning
        };
        let name = drv.device_name.clone();
        self.save_drivers_state(&state)?;
        let verb = match action {
            DriverRepairAction::Enable => "enabled",
            DriverRepairAction::Restart => "restarted",
        };
        Ok(format!("Simulated pnputil {verb}: {name}."))
    }

    fn get_defender_status(&self) -> Result<DefenderStatus, String> {
        Ok(DefenderStatus {
            enabled: true,
            realtime_protection: true,
            signature_version: "1.421.842.0".to_string(),
            signature_updated_at: Utc::now().to_rfc3339(),
            exclusions_paths: vec![r"C:\Users\User\AppData\Local\Temp".to_string()],
            exclusions_processes: Vec::new(),
            exclusions_extensions: vec![".tmp".to_string()],
            is_mock: true,
        })
    }

    fn run_defender_scan(
        &self,
        target_path: Option<&Path>,
    ) -> Result<(Vec<ThreatFinding>, String), String> {
        let scope = target_path
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "Quick Scan".to_string());
        Ok((
            Vec::new(),
            format!("Simulated Windows Defender MpCmdRun ({scope}): 0 threats found."),
        ))
    }

    fn run_persistence_audit(&self) -> Result<PersistenceAuditResult, String> {
        Ok(PersistenceAuditResult {
            items: vec![
                PersistenceAuditItem {
                    id: "def_excl_temp".into(),
                    category: "defender".into(),
                    severity: ThreatSeverity::High,
                    title_hu: "Kockázatos Windows Defender kizárás".into(),
                    title_en: "Risky Windows Defender exclusion".into(),
                    detail: r"C:\Users\User\AppData\Local\Temp".into(),
                    location: "Defender ExclusionPath".into(),
                },
                PersistenceAuditItem {
                    id: "hosts_redirect".into(),
                    category: "hosts".into(),
                    severity: ThreatSeverity::Medium,
                    title_hu: "Egyedi bejegyzés a hosts fájlban".into(),
                    title_en: "Custom entry found in hosts file".into(),
                    detail: "185.199.108.153 telemetry-check.example (simulated)".into(),
                    location: r"C:\Windows\System32\drivers\etc\hosts".into(),
                },
            ],
            checked_areas: 4,
            audited_at: Utc::now().to_rfc3339(),
        })
    }

    fn list_installed_programs(&self) -> Result<Vec<InstalledProgram>, String> {
        let mut state = self.load_optimizer_state();
        if state.installed_programs.is_empty() {
            state.installed_programs = MockOptimizerState::default_seeded().installed_programs;
            let _ = self.save_optimizer_state(&state);
        }
        Ok(state.installed_programs)
    }

    fn uninstall_program(&self, program_id: &str, quiet: bool) -> Result<String, String> {
        let mut state = self.load_optimizer_state();
        let before = state.installed_programs.len();
        state.installed_programs.retain(|p| p.id != program_id);
        if state.installed_programs.len() == before {
            return Err(format!("Program not found: {program_id}"));
        }
        self.save_optimizer_state(&state)?;
        let mode = if quiet { "silent" } else { "interactive" };
        Ok(format!("Simulated {mode} uninstall completed for {program_id}."))
    }

    fn run_system_repair(&self, action: SystemRepairAction) -> Result<SystemRepairResult, String> {
        let (reboot_required, output) = match action {
            SystemRepairAction::SfcScannow => (
                false,
                "Simulated sfc /scannow\nBeginning system scan. This process will take some time.\nVerification 100% complete.\nWindows Resource Protection did not find any integrity violations.".to_string(),
            ),
            SystemRepairAction::DismRestoreHealth => (
                false,
                "Simulated DISM /Online /Cleanup-Image /RestoreHealth\nDeployment Image Servicing and Management tool\n[==========================100.0%==========================]\nThe restore operation completed successfully.".to_string(),
            ),
            SystemRepairAction::NetworkReset => (
                true,
                "Simulated network reset\n=== netsh winsock reset ===\nSuccessfully reset the Winsock Catalog.\n\n=== netsh int ip reset ===\nResetting OK!\n\n=== ipconfig /flushdns ===\nSuccessfully flushed the DNS Resolver Cache.".to_string(),
            ),
            SystemRepairAction::SsdTrim => (
                false,
                "Simulated Optimize-Volume -ReTrim\nC: Trim completed cleanly on 512 GB NVMe SSD.".to_string(),
            ),
        };
        Ok(SystemRepairResult {
            action,
            success: true,
            reboot_required,
            output,
            duration_ms: 42,
            completed_at: Utc::now().to_rfc3339(),
        })
    }
}
