pub mod catalog;
pub mod safety;

use catalog::{find_service, find_tweak, SERVICE_CATALOG, TWEAK_CATALOG};
use safety::{
    is_protected_appx, is_protected_service, is_valid_appx_name, is_valid_program_id,
    is_valid_startup_id, is_valid_winget_id,
};
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path};
use std::time::Instant;
use walkdir::WalkDir;
use ws_platform::SystemProvider;
use ws_types::{
    AppxCategory, AppxPackageItem, DnsPreset, InstalledProgram, LeftoverItem, ServiceItem,
    ServiceProfile, ServiceSnapshot, ServiceStartType, StartupItem, SystemRepairAction,
    SystemRepairResult, TweakItem, UndoPayload, WingetUpgradeItem, WingetUpgradeResult,
};

pub fn list_startup_items(provider: &dyn SystemProvider) -> Result<Vec<StartupItem>, String> {
    provider.list_startup_items()
}

pub fn set_startup_enabled(
    provider: &dyn SystemProvider,
    item_id: &str,
    enabled: bool,
) -> Result<UndoPayload, String> {
    if !is_valid_startup_id(item_id) {
        return Err("Invalid startup item identifier.".to_string());
    }
    let previous_enabled = provider.set_startup_enabled(item_id, enabled)?;
    Ok(UndoPayload::StartupToggle {
        item_id: item_id.to_string(),
        previous_enabled,
    })
}

pub fn list_tweaks(provider: &dyn SystemProvider) -> Result<Vec<TweakItem>, String> {
    let mut items = Vec::with_capacity(TWEAK_CATALOG.len());
    for def in TWEAK_CATALOG {
        let applied = provider.get_tweak_state(def.id).unwrap_or(false);
        items.push(TweakItem {
            id: def.id.to_string(),
            category: def.category,
            name_hu: def.name_hu.to_string(),
            name_en: def.name_en.to_string(),
            description_hu: def.description_hu.to_string(),
            description_en: def.description_en.to_string(),
            risk: def.risk,
            requires_admin: def.requires_admin,
            applied,
        });
    }
    Ok(items)
}

pub fn set_tweak_applied(
    provider: &dyn SystemProvider,
    tweak_id: &str,
    applied: bool,
) -> Result<UndoPayload, String> {
    if find_tweak(tweak_id).is_none() {
        return Err(format!("Unknown tweak id: {tweak_id}"));
    }
    let previous_applied = provider.set_tweak_state(tweak_id, applied)?;
    Ok(UndoPayload::TweakToggle {
        tweak_id: tweak_id.to_string(),
        previous_applied,
    })
}

pub fn list_services(provider: &dyn SystemProvider) -> Result<Vec<ServiceItem>, String> {
    let mut items = Vec::with_capacity(SERVICE_CATALOG.len());
    for def in SERVICE_CATALOG {
        let (start_type, running) = provider
            .query_service_state(def.name)
            .unwrap_or((def.default_start, false));
        items.push(ServiceItem {
            name: def.name.to_string(),
            display_name: def.display_name.to_string(),
            description_hu: def.description_hu.to_string(),
            description_en: def.description_en.to_string(),
            start_type,
            running,
            default_start: def.default_start,
            recommended_start: def.recommended_start,
            gaming_start: def.gaming_start,
            note_hu: def.note_hu.map(|s| s.to_string()),
            note_en: def.note_en.map(|s| s.to_string()),
        });
    }
    Ok(items)
}

pub fn set_service_start_type(
    provider: &dyn SystemProvider,
    service_name: &str,
    start_type: ServiceStartType,
) -> Result<UndoPayload, String> {
    if is_protected_service(service_name) {
        return Err(format!("Service is protected and cannot be modified: {service_name}"));
    }
    let def = find_service(service_name)
        .ok_or_else(|| format!("Service is not in the curated safe catalog: {service_name}"))?;
    let previous_start = provider.set_service_start_type(def.name, start_type)?;
    Ok(UndoPayload::ServiceChanges {
        items: vec![ServiceSnapshot {
            name: def.name.to_string(),
            previous_start,
        }],
    })
}

pub fn apply_service_profile(
    provider: &dyn SystemProvider,
    profile: ServiceProfile,
) -> Result<UndoPayload, String> {
    let mut snapshots = Vec::new();
    for def in SERVICE_CATALOG {
        if is_protected_service(def.name) {
            continue;
        }
        let target = def.target_for(profile);
        let (current, _) = match provider.query_service_state(def.name) {
            Ok(state) => state,
            Err(_) => continue,
        };
        if current == target {
            continue;
        }
        let previous = provider.set_service_start_type(def.name, target)?;
        snapshots.push(ServiceSnapshot {
            name: def.name.to_string(),
            previous_start: previous,
        });
    }
    Ok(UndoPayload::ServiceChanges { items: snapshots })
}

pub fn get_dns_preset(provider: &dyn SystemProvider) -> Result<DnsPreset, String> {
    provider.get_dns_preset()
}

pub fn set_dns_preset(
    provider: &dyn SystemProvider,
    preset: DnsPreset,
) -> Result<UndoPayload, String> {
    let previous_preset = provider.set_dns_preset(preset)?;
    Ok(UndoPayload::DnsChange { previous_preset })
}

pub fn flush_dns(provider: &dyn SystemProvider) -> Result<String, String> {
    provider.flush_dns()
}

pub fn list_appx_packages(provider: &dyn SystemProvider) -> Result<Vec<AppxPackageItem>, String> {
    let mut pkgs = provider.list_appx_packages()?;
    for pkg in &mut pkgs {
        if is_protected_appx(&pkg.package_name) {
            pkg.protected = true;
            pkg.category = AppxCategory::Protected;
        }
    }
    pkgs.sort_by(|a, b| {
        let rank = |c: AppxCategory| match c {
            AppxCategory::Bloatware => 0,
            AppxCategory::Optional => 1,
            AppxCategory::Protected => 2,
        };
        rank(a.category)
            .cmp(&rank(b.category))
            .then_with(|| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
    });
    Ok(pkgs)
}

pub fn remove_appx_packages(
    provider: &dyn SystemProvider,
    package_names: &[String],
) -> Result<Vec<String>, String> {
    let mut removed = Vec::new();
    for name in package_names {
        if !is_valid_appx_name(name) {
            return Err(format!("Invalid AppX package name: {name}"));
        }
        if is_protected_appx(name) {
            return Err(format!("Protected system package cannot be removed: {name}"));
        }
    }
    for name in package_names {
        provider.remove_appx_package(name)?;
        removed.push(name.clone());
    }
    Ok(removed)
}

pub fn list_winget_upgrades(
    provider: &dyn SystemProvider,
) -> Result<Vec<WingetUpgradeItem>, String> {
    provider.list_winget_upgrades()
}

pub fn upgrade_winget_packages(
    provider: &dyn SystemProvider,
    package_ids: &[String],
    interactive: bool,
) -> Result<WingetUpgradeResult, String> {
    let start = Instant::now();
    let mut updated_ids = Vec::new();
    let mut failed = Vec::new();
    let mut logs = Vec::new();

    for id in package_ids {
        if !is_valid_winget_id(id) {
            return Err(format!("Invalid winget package identifier: {id}"));
        }
    }

    for id in package_ids {
        match provider.upgrade_winget_package(id, interactive) {
            Ok(out) => {
                updated_ids.push(id.clone());
                if !out.trim().is_empty() {
                    logs.push(format!("[OK] {id}: {}", out.trim()));
                }
            }
            Err(err) => {
                failed.push(format!("{id}: {err}"));
                logs.push(format!("[ERR] {id}: {err}"));
            }
        }
    }

    Ok(WingetUpgradeResult {
        updated_ids,
        failed,
        output: logs.join("\n"),
        duration_ms: start.elapsed().as_millis() as u64,
    })
}

// --- Phase 5 (v0.4.0): Deep Uninstaller, Leftover Scanner & System Repair ---

const LEFTOVER_STOP_WORDS: &[&str] = &[
    "microsoft",
    "windows",
    "system",
    "common",
    "shared",
    "software",
    "program",
    "programs",
    "files",
    "desktop",
    "default",
    "public",
    "temp",
    "cache",
    "users",
    "local",
    "roaming",
    "corp",
    "corporation",
    "inc",
    "llc",
    "ltd",
    "gmbh",
    "technologies",
    "studio",
    "studios",
    "update",
    "updater",
    "client",
    "media",
    "player",
    "creator",
    "setup",
    "installer",
    "x64",
    "x86",
    "64-bit",
    "32-bit",
    // Multi-app vendors / generic nouns (never match top-level shared folders)
    "adobe",
    "apple",
    "intel",
    "nvidia",
    "oracle",
    "python",
    "unity",
    "steam",
    "valve",
    "discord",
    "epic",
    "brave",
    "google",
    "mozilla",
    "chrome",
    "firefox",
    "audio",
    "video",
    "driver",
    "tools",
    "server",
    "games",
    "office",
    "cloud",
    "network",
    "security",
];

pub fn list_installed_programs(
    provider: &dyn SystemProvider,
) -> Result<Vec<InstalledProgram>, String> {
    let mut items = provider.list_installed_programs()?;
    items.sort_by(|a, b| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()));
    Ok(items)
}

pub fn uninstall_program(
    provider: &dyn SystemProvider,
    program_id: &str,
    quiet: bool,
) -> Result<String, String> {
    if !is_valid_program_id(program_id) {
        return Err("Invalid program identifier.".to_string());
    }
    provider.uninstall_program(program_id, quiet)
}

fn extract_app_tokens(display_name: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut seen = HashSet::new();
    // Match strictly against display_name tokens (never publisher-only, to avoid shared vendor folders)
    for word in display_name.split(|c: char| !c.is_alphanumeric() && c != '-') {
        let trimmed = word.trim_matches('-').to_lowercase();
        if trimmed.len() < 4 || trimmed.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if LEFTOVER_STOP_WORDS.contains(&trimmed.as_str()) {
            continue;
        }
        if seen.insert(trimmed.clone()) {
            tokens.push(trimmed);
        }
    }
    tokens
}

fn compute_dir_size(path: &Path) -> (u64, u64) {
    let mut size = 0u64;
    let mut files = 0u64;
    for entry in WalkDir::new(path)
        .follow_links(false)
        .follow_root_links(false)
        .max_depth(16)
        .into_iter()
        .take(50_000)
        .filter_map(Result::ok)
    {
        if entry.file_type().is_file() {
            if let Ok(m) = entry.metadata() {
                size = size.saturating_add(m.len());
                files += 1;
            }
        }
    }
    (size, files)
}

pub fn scan_program_leftovers(
    provider: &dyn SystemProvider,
    display_name: &str,
    publisher: &str,
    install_location: Option<&str>,
    whitelist: &[String],
) -> Vec<LeftoverItem> {
    let tokens = extract_app_tokens(display_name);
    let pub_tokens = extract_app_tokens(publisher);
    let mut found = Vec::new();
    let mut seen_paths = HashSet::new();

    if let Some(loc) = install_location.map(str::trim).filter(|s| !s.is_empty()) {
        let p = Path::new(loc);
        let depth = p
            .components()
            .filter(|c| matches!(c, Component::Normal(_)))
            .count();
        if p.is_absolute()
            && depth >= 3
            && !ws_cleaner::is_protected_path(p, whitelist)
            && fs::symlink_metadata(p)
                .map(|m| m.is_dir() && !m.file_type().is_symlink())
                .unwrap_or(false)
        {
            let (size_bytes, file_count) = compute_dir_size(p);
            let path_str = p.to_string_lossy().to_string();
            if seen_paths.insert(path_str.to_lowercase()) {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| path_str.clone());
                found.push(LeftoverItem {
                    path: path_str,
                    name,
                    size_bytes,
                    file_count,
                    location_kind: "InstallDir".to_string(),
                });
            }
        }
    }

    if tokens.is_empty() {
        return found;
    }

    for (env_var, kind) in [
        ("%APPDATA%", "AppData"),
        ("%LOCALAPPDATA%", "LocalAppData"),
        ("%PROGRAMDATA%", "ProgramData"),
    ] {
        let Some(root) = provider.expand_env_path(env_var) else {
            continue;
        };
        if !fs::symlink_metadata(&root)
            .map(|m| m.is_dir() && !m.file_type().is_symlink())
            .unwrap_or(false)
        {
            continue;
        }
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_dir() {
                continue;
            }
            if ws_cleaner::is_protected_path(&p, whitelist) {
                continue;
            }
            let dir_name = entry.file_name().to_string_lossy().to_string();
            let dir_lower = dir_name.to_lowercase();
            if matches!(
                dir_lower.as_str(),
                "microsoft" | "windows" | "packages" | "temp" | "programs" | "google" | "mozilla"
            ) {
                continue;
            }
            let matched = tokens
                .iter()
                .any(|t| dir_lower == *t || (t.len() >= 5 && dir_lower.contains(t.as_str())));
            if matched {
                let path_str = p.to_string_lossy().to_string();
                if seen_paths.insert(path_str.to_lowercase()) {
                    let (size_bytes, file_count) = compute_dir_size(&p);
                    found.push(LeftoverItem {
                        path: path_str,
                        name: dir_name,
                        size_bytes,
                        file_count,
                        location_kind: kind.to_string(),
                    });
                }
                continue;
            }

            // If this top-level folder matches the publisher, inspect 1 level deeper for app-specific subfolders
            // without ever suggesting deletion of the shared top-level vendor folder itself.
            let is_vendor_dir = pub_tokens
                .iter()
                .any(|pt| dir_lower == *pt || (pt.len() >= 5 && dir_lower.contains(pt.as_str())));
            if is_vendor_dir {
                if let Ok(sub_entries) = fs::read_dir(&p) {
                    for sub in sub_entries.flatten() {
                        let sp = sub.path();
                        let Ok(sm) = fs::symlink_metadata(&sp) else {
                            continue;
                        };
                        if sm.file_type().is_symlink() || !sm.is_dir() {
                            continue;
                        }
                        if ws_cleaner::is_protected_path(&sp, whitelist) {
                            continue;
                        }
                        let sub_name = sub.file_name().to_string_lossy().to_string();
                        let sub_lower = sub_name.to_lowercase();
                        let sub_matched = tokens.iter().any(|t| {
                            sub_lower == *t || (t.len() >= 5 && sub_lower.contains(t.as_str()))
                        });
                        if !sub_matched {
                            continue;
                        }
                        let sp_str = sp.to_string_lossy().to_string();
                        if !seen_paths.insert(sp_str.to_lowercase()) {
                            continue;
                        }
                        let (size_bytes, file_count) = compute_dir_size(&sp);
                        found.push(LeftoverItem {
                            path: sp_str,
                            name: format!("{dir_name}/{sub_name}"),
                            size_bytes,
                            file_count,
                            location_kind: kind.to_string(),
                        });
                    }
                }
            }
        }
    }

    found.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
    found
}

pub fn run_system_repair(
    provider: &dyn SystemProvider,
    action: SystemRepairAction,
) -> Result<SystemRepairResult, String> {
    provider.run_system_repair(action)
}

pub fn run_system_repair_cancellable(
    provider: &dyn SystemProvider,
    action: SystemRepairAction,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<SystemRepairResult, String> {
    provider.run_system_repair_cancellable(action, cancel)
}

pub fn apply_undo(provider: &dyn SystemProvider, payload: &UndoPayload) -> Result<(), String> {
    match payload {
        UndoPayload::StartupToggle {
            item_id,
            previous_enabled,
        } => {
            if !is_valid_startup_id(item_id) {
                return Err("Invalid startup item identifier in undo payload.".to_string());
            }
            provider.set_startup_enabled(item_id, *previous_enabled)?;
            Ok(())
        }
        UndoPayload::TweakToggle {
            tweak_id,
            previous_applied,
        } => {
            if find_tweak(tweak_id).is_none() {
                return Err("Unknown tweak id in undo payload.".to_string());
            }
            provider.set_tweak_state(tweak_id, *previous_applied)?;
            Ok(())
        }
        UndoPayload::ServiceChanges { items } => {
            for snap in items {
                if is_protected_service(&snap.name) {
                    return Err(format!(
                        "Refusing to modify protected service in undo payload: {}",
                        snap.name
                    ));
                }
                let def = find_service(&snap.name).ok_or_else(|| {
                    format!(
                        "Refusing to modify uncataloged service in undo payload: {}",
                        snap.name
                    )
                })?;
                provider.set_service_start_type(def.name, snap.previous_start)?;
            }
            Ok(())
        }
        UndoPayload::DnsChange { previous_preset } => {
            provider.set_dns_preset(*previous_preset)?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use ws_types::{RestorePointInfo, StartupImpact, StartupSource, SystemOverview};

    struct FakeProvider {
        startups: Mutex<HashMap<String, bool>>,
        tweaks: Mutex<HashMap<String, bool>>,
        services: Mutex<HashMap<String, ServiceStartType>>,
        dns: Mutex<DnsPreset>,
        removed_pkgs: Mutex<Vec<String>>,
        winget_calls: Mutex<Vec<(String, bool)>>,
    }

    impl FakeProvider {
        fn new() -> Self {
            let mut startups = HashMap::new();
            startups.insert("discord".into(), true);

            let mut tweaks = HashMap::new();
            tweaks.insert("ui_show_extensions".into(), false);

            let mut services = HashMap::new();
            for def in SERVICE_CATALOG {
                services.insert(def.name.to_string(), def.default_start);
            }

            Self {
                startups: Mutex::new(startups),
                tweaks: Mutex::new(tweaks),
                services: Mutex::new(services),
                dns: Mutex::new(DnsPreset::Dhcp),
                removed_pkgs: Mutex::new(Vec::new()),
                winget_calls: Mutex::new(Vec::new()),
            }
        }
    }

    impl SystemProvider for FakeProvider {
        fn get_system_overview(&self) -> SystemOverview {
            unreachable!()
        }
        fn is_elevated(&self) -> bool {
            true
        }
        fn is_mock_mode(&self) -> bool {
            true
        }
        fn expand_env_path(&self, _raw: &str) -> Option<PathBuf> {
            None
        }
        fn query_recycle_bin(&self) -> Result<(u64, u64), String> {
            Ok((0, 0))
        }
        fn empty_recycle_bin(&self) -> Result<(u64, u64), String> {
            Ok((0, 0))
        }
        fn list_restore_points(&self) -> Result<Vec<RestorePointInfo>, String> {
            Ok(vec![])
        }
        fn create_restore_point(&self, _description: &str) -> Result<RestorePointInfo, String> {
            unreachable!()
        }
        fn default_scan_roots(&self) -> Vec<String> {
            vec![]
        }
        fn reset_mock_sandbox(&self) -> Result<(), String> {
            Ok(())
        }
        fn list_startup_items(&self) -> Result<Vec<StartupItem>, String> {
            let map = self.startups.lock().unwrap();
            Ok(map
                .iter()
                .map(|(id, enabled)| StartupItem {
                    id: id.clone(),
                    name: id.clone(),
                    command: "cmd".into(),
                    location: "HKCU".into(),
                    source: StartupSource::RegistryHkcu,
                    enabled: *enabled,
                    impact: StartupImpact::High,
                    publisher: None,
                    requires_admin: false,
                })
                .collect())
        }
        fn set_startup_enabled(&self, item_id: &str, enabled: bool) -> Result<bool, String> {
            let mut map = self.startups.lock().unwrap();
            let prev = map.insert(item_id.to_string(), enabled).unwrap_or(false);
            Ok(prev)
        }
        fn get_tweak_state(&self, tweak_id: &str) -> Result<bool, String> {
            Ok(*self.tweaks.lock().unwrap().get(tweak_id).unwrap_or(&false))
        }
        fn set_tweak_state(&self, tweak_id: &str, applied: bool) -> Result<bool, String> {
            let mut map = self.tweaks.lock().unwrap();
            let prev = map.insert(tweak_id.to_string(), applied).unwrap_or(false);
            Ok(prev)
        }
        fn query_service_state(&self, service_name: &str) -> Result<(ServiceStartType, bool), String> {
            let map = self.services.lock().unwrap();
            let start = *map.get(service_name).ok_or_else(|| "missing".to_string())?;
            Ok((start, start == ServiceStartType::Automatic))
        }
        fn set_service_start_type(
            &self,
            service_name: &str,
            start_type: ServiceStartType,
        ) -> Result<ServiceStartType, String> {
            let mut map = self.services.lock().unwrap();
            let prev = map.insert(service_name.to_string(), start_type).unwrap();
            Ok(prev)
        }
        fn get_dns_preset(&self) -> Result<DnsPreset, String> {
            Ok(*self.dns.lock().unwrap())
        }
        fn set_dns_preset(&self, preset: DnsPreset) -> Result<DnsPreset, String> {
            let mut g = self.dns.lock().unwrap();
            let prev = *g;
            *g = preset;
            Ok(prev)
        }
        fn remove_appx_package(&self, package_name: &str) -> Result<(), String> {
            self.removed_pkgs
                .lock()
                .unwrap()
                .push(package_name.to_string());
            Ok(())
        }
        fn upgrade_winget_package(&self, package_id: &str, interactive: bool) -> Result<String, String> {
            self.winget_calls
                .lock()
                .unwrap()
                .push((package_id.to_string(), interactive));
            Ok(if interactive {
                "Updated interactively".to_string()
            } else {
                "Updated silently".to_string()
            })
        }
    }

    #[test]
    fn protected_appx_cannot_be_removed() {
        let p = FakeProvider::new();
        let err = remove_appx_packages(&p, &["Microsoft.WindowsStore".into()]).unwrap_err();
        assert!(err.contains("Protected"));
        assert!(p.removed_pkgs.lock().unwrap().is_empty());

        let removed = remove_appx_packages(&p, &["Clipchamp.Clipchamp".into()]).unwrap();
        assert_eq!(removed, vec!["Clipchamp.Clipchamp"]);
    }

    #[test]
    fn protected_services_cannot_be_modified() {
        let p = FakeProvider::new();
        let err = set_service_start_type(&p, "WinDefend", ServiceStartType::Disabled).unwrap_err();
        assert!(err.contains("protected"));
    }

    #[test]
    fn service_profile_apply_and_undo_round_trip() {
        let p = FakeProvider::new();
        let undo = apply_service_profile(&p, ServiceProfile::Gaming).unwrap();
        assert_eq!(
            p.query_service_state("DiagTrack").unwrap().0,
            ServiceStartType::Disabled
        );
        assert_eq!(
            p.query_service_state("SysMain").unwrap().0,
            ServiceStartType::Manual
        );

        apply_undo(&p, &undo).unwrap();
        assert_eq!(
            p.query_service_state("DiagTrack").unwrap().0,
            ServiceStartType::Automatic
        );
        assert_eq!(
            p.query_service_state("SysMain").unwrap().0,
            ServiceStartType::Automatic
        );
    }

    #[test]
    fn startup_and_tweak_toggle_and_undo_round_trip() {
        let p = FakeProvider::new();

        let s_undo = set_startup_enabled(&p, "discord", false).unwrap();
        assert!(!p.list_startup_items().unwrap()[0].enabled);
        apply_undo(&p, &s_undo).unwrap();
        assert!(p.list_startup_items().unwrap()[0].enabled);

        let t_undo = set_tweak_applied(&p, "ui_show_extensions", true).unwrap();
        assert!(p.get_tweak_state("ui_show_extensions").unwrap());
        apply_undo(&p, &t_undo).unwrap();
        assert!(!p.get_tweak_state("ui_show_extensions").unwrap());

        let d_undo = set_dns_preset(&p, DnsPreset::Cloudflare).unwrap();
        assert_eq!(p.get_dns_preset().unwrap(), DnsPreset::Cloudflare);
        apply_undo(&p, &d_undo).unwrap();
        assert_eq!(p.get_dns_preset().unwrap(), DnsPreset::Dhcp);
    }

    #[test]
    fn security_rejects_wildcards_injection_and_flag_ids() {
        let p = FakeProvider::new();

        // AppX wildcard rejection
        assert!(remove_appx_packages(&p, &["*".into()]).is_err());
        assert!(remove_appx_packages(&p, &["Microsoft.WindowsStor?".into()]).is_err());
        assert!(remove_appx_packages(&p, &["Clipchamp;calc".into()]).is_err());
        assert!(p.removed_pkgs.lock().unwrap().is_empty());

        // Undo ServiceChanges rejects uncataloged / PowerShell injection names and protected services
        let bad_undo = UndoPayload::ServiceChanges {
            items: vec![ServiceSnapshot {
                name: "$(whoami)".into(),
                previous_start: ServiceStartType::Disabled,
            }],
        };
        assert!(apply_undo(&p, &bad_undo).is_err());

        let protected_undo = UndoPayload::ServiceChanges {
            items: vec![ServiceSnapshot {
                name: "SecurityHealthService".into(),
                previous_start: ServiceStartType::Disabled,
            }],
        };
        assert!(apply_undo(&p, &protected_undo).is_err());

        // Winget leading-dash flag injection rejection
        assert!(upgrade_winget_packages(&p, &["--all".into()], false).is_err());
        assert!(upgrade_winget_packages(&p, &["-s msstore".into()], false).is_err());

        // Interactive flag forwarding
        let res = upgrade_winget_packages(&p, &["geeksoftwareGmbH.PDF24Creator".into()], true)
            .expect("interactive upgrade ok");
        assert_eq!(res.updated_ids, vec!["geeksoftwareGmbH.PDF24Creator"]);
        assert_eq!(
            *p.winget_calls.lock().unwrap(),
            vec![("geeksoftwareGmbH.PDF24Creator".to_string(), true)]
        );

        // Startup wildcard rejection
        assert!(set_startup_enabled(&p, "task:\\*", false).is_err());
    }

    #[test]
    fn program_id_validation_and_leftover_scanner() {
        assert!(is_valid_program_id("hklm64:7-Zip"));
        assert!(is_valid_program_id("hklm32:{1234-ABCD}"));
        assert!(is_valid_program_id("hkcu:Discord"));
        assert!(!is_valid_program_id("hkcr:Evil"));
        assert!(!is_valid_program_id("hklm64:foo\\bar"));
        assert!(!is_valid_program_id("hklm64:.."));

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("ws_opt_leftover_{nanos}"));
        let appdata = root.join("AppData");
        std::fs::create_dir_all(appdata.join("PDF24")).unwrap();
        std::fs::create_dir_all(appdata.join("Microsoft")).unwrap();
        std::fs::write(appdata.join("PDF24").join("cfg.dat"), vec![1u8; 512]).unwrap();

        struct EnvFake {
            appdata: PathBuf,
        }
        impl SystemProvider for EnvFake {
            fn get_system_overview(&self) -> SystemOverview { unreachable!() }
            fn is_elevated(&self) -> bool { true }
            fn is_mock_mode(&self) -> bool { true }
            fn expand_env_path(&self, raw: &str) -> Option<PathBuf> {
                if raw == "%APPDATA%" { Some(self.appdata.clone()) } else { None }
            }
            fn query_recycle_bin(&self) -> Result<(u64, u64), String> { Ok((0, 0)) }
            fn empty_recycle_bin(&self) -> Result<(u64, u64), String> { Ok((0, 0)) }
            fn list_restore_points(&self) -> Result<Vec<RestorePointInfo>, String> { Ok(vec![]) }
            fn create_restore_point(&self, _: &str) -> Result<RestorePointInfo, String> { unreachable!() }
            fn default_scan_roots(&self) -> Vec<String> { vec![] }
            fn reset_mock_sandbox(&self) -> Result<(), String> { Ok(()) }
        }

        let fake = EnvFake { appdata };
        let items = scan_program_leftovers(&fake, "PDF24 Creator", "Microsoft Corp.", None, &[]);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "PDF24");
        assert_eq!(items[0].size_bytes, 512);
        let _ = std::fs::remove_dir_all(root);
    }
}
