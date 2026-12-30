pub mod troubleshoot;
pub mod vendor;

use chrono::Utc;
#[cfg(not(windows))]
use directories::ProjectDirs;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use troubleshoot::build_troubleshooting_guide;
use vendor::{build_vendor_advisories, classify_driver_health, compute_age_days};
use ws_platform::SystemProvider;
use ws_types::{
    DriverBackupInfo, DriverHealthStatus, DriverInstallResult, DriverInventorySummary,
    DriverRepairAction, DriverUpdateItem,
};

const MAX_METADATA_BYTES: u64 = 1024 * 1024;

pub fn default_backup_root() -> PathBuf {
    #[cfg(windows)]
    {
        let base = std::env::var("PROGRAMDATA")
            .ok()
            .filter(|v| {
                let b = v.as_bytes();
                b.len() >= 3
                    && b[0].is_ascii_alphabetic()
                    && b[1] == b':'
                    && (b[2] == b'\\' || b[2] == b'/')
                    && !v.contains('\0')
            })
            .unwrap_or_else(|| r"C:\ProgramData".to_string());
        PathBuf::from(base)
            .join("WINSpeedster")
            .join("driver_backups")
    }
    #[cfg(not(windows))]
    {
        if let Some(proj) = ProjectDirs::from("io", "tigo", "WINSpeedster") {
            proj.data_local_dir().join("driver_backups")
        } else {
            std::env::temp_dir()
                .join("WINSpeedsterData")
                .join("driver_backups")
        }
    }
}

fn validate_backup_id(backup_id: &str) -> Result<&str, String> {
    let trimmed = backup_id.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(format!("Invalid backup identifier: {backup_id}"));
    }
    Ok(trimmed)
}

fn ensure_contained_real_dir(backup_root: &Path, safe_id: &str) -> Result<PathBuf, String> {
    let dir = backup_root.join(safe_id);
    let meta = fs::symlink_metadata(&dir)
        .map_err(|_| format!("Backup directory not found: {safe_id}"))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("Backup directory must not be a symlink.".to_string());
    }
    let canon_root = fs::canonicalize(backup_root)
        .map_err(|_| "Could not resolve backup root directory.".to_string())?;
    let canon_dir = fs::canonicalize(&dir)
        .map_err(|_| "Could not resolve backup directory.".to_string())?;
    if !canon_dir.starts_with(&canon_root) || canon_dir == canon_root {
        return Err("Backup directory escapes backup root.".to_string());
    }
    Ok(canon_dir)
}

fn is_valid_update_id(id: &str) -> bool {
    let t = id.trim();
    !t.is_empty()
        && t.len() <= 64
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn scan_driver_inventory(
    provider: &dyn SystemProvider,
) -> Result<DriverInventorySummary, String> {
    let mut drivers = provider.list_drivers()?;
    for drv in &mut drivers {
        drv.age_days = compute_age_days(&drv.driver_date);
        drv.status = classify_driver_health(drv);
        drv.troubleshooting = build_troubleshooting_guide(drv);
    }

    drivers.sort_by(|a, b| {
        let rank = |s: DriverHealthStatus| match s {
            DriverHealthStatus::Error => 0,
            DriverHealthStatus::Warning => 1,
            DriverHealthStatus::Healthy => 2,
        };
        rank(a.status)
            .cmp(&rank(b.status))
            .then_with(|| a.device_name.to_lowercase().cmp(&b.device_name.to_lowercase()))
    });

    let total_count = drivers.len();
    let problem_count = drivers.iter().filter(|d| d.problem_code != 0).count();
    let unsigned_count = drivers.iter().filter(|d| !d.is_signed).count();
    let outdated_hint_count = drivers.iter().filter(|d| d.age_days > 730).count();

    Ok(DriverInventorySummary {
        drivers,
        total_count,
        problem_count,
        unsigned_count,
        outdated_hint_count,
        scanned_at: Utc::now().to_rfc3339(),
    })
}

pub fn check_driver_updates(
    provider: &dyn SystemProvider,
) -> Result<Vec<DriverUpdateItem>, String> {
    let mut updates = provider.check_wua_driver_updates()?;
    if let Ok(inv) = scan_driver_inventory(provider) {
        let advisories = build_vendor_advisories(&inv.drivers, &updates);
        updates.extend(advisories);
    }
    Ok(updates)
}

pub fn backup_drivers(
    provider: &dyn SystemProvider,
    backup_root: &Path,
    label: Option<&str>,
) -> Result<DriverBackupInfo, String> {
    fs::create_dir_all(backup_root).map_err(|e| e.to_string())?;
    let stamp = Utc::now().format("%Y%m%d_%H%M%S_%3f").to_string();
    let id = format!("backup_{stamp}");
    let target_dir = backup_root.join(&id);
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;

    let (driver_count, total_bytes) = match provider.export_drivers(&target_dir) {
        Ok(res) => res,
        Err(e) => {
            let _ = fs::remove_dir_all(&target_dir);
            return Err(e);
        }
    };

    let clean_label = label
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("Driver backup {}", Utc::now().format("%Y-%m-%d %H:%M")));

    let info = DriverBackupInfo {
        id,
        label: clean_label,
        path: target_dir.to_string_lossy().to_string(),
        created_at: Utc::now().to_rfc3339(),
        driver_count,
        total_bytes,
        is_mock: provider.is_mock_mode(),
    };

    let meta_json = serde_json::to_string_pretty(&info).map_err(|e| e.to_string())?;
    fs::write(target_dir.join("metadata.json"), meta_json).map_err(|e| e.to_string())?;
    Ok(info)
}

pub fn list_driver_backups(backup_root: &Path) -> Result<Vec<DriverBackupInfo>, String> {
    if !backup_root.exists() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in fs::read_dir(backup_root).map_err(|e| e.to_string())? {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let meta_path = path.join("metadata.json");
        if let Ok(file) = File::open(&meta_path) {
            let mut raw = String::new();
            if file
                .take(MAX_METADATA_BYTES)
                .read_to_string(&mut raw)
                .is_ok()
            {
                if let Ok(info) = serde_json::from_str::<DriverBackupInfo>(&raw) {
                    items.push(info);
                }
            }
        }
    }
    items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(items)
}

pub fn restore_driver_backup(
    provider: &dyn SystemProvider,
    backup_root: &Path,
    backup_id: &str,
) -> Result<String, String> {
    let safe_id = validate_backup_id(backup_id)?;
    let dir = ensure_contained_real_dir(backup_root, safe_id)?;
    provider.restore_drivers_from_dir(&dir)
}

pub fn delete_driver_backup(backup_root: &Path, backup_id: &str) -> Result<(), String> {
    let safe_id = validate_backup_id(backup_id)?;
    let dir = ensure_contained_real_dir(backup_root, safe_id)?;
    fs::remove_dir_all(&dir).map_err(|e| e.to_string())
}

pub fn is_valid_device_id(device_id: &str) -> bool {
    let clean = device_id.trim();
    !clean.is_empty()
        && clean.len() <= 256
        && !clean.starts_with('-')
        && !clean.starts_with('/')
        && !clean.chars().any(|c| c.is_control())
}

pub fn scan_pnp_devices(provider: &dyn SystemProvider) -> Result<String, String> {
    provider.scan_pnp_devices()
}

pub fn repair_driver_device(
    provider: &dyn SystemProvider,
    device_id: &str,
    action: DriverRepairAction,
) -> Result<String, String> {
    if !is_valid_device_id(device_id) {
        return Err("Invalid device instance identifier.".to_string());
    }
    let drivers = provider.list_drivers()?;
    let found = drivers
        .iter()
        .find(|d| d.id == device_id)
        .ok_or_else(|| "Device not found in current driver inventory.".to_string())?;
    provider.repair_driver_device(&found.id, action)
}

pub fn install_driver_updates(
    provider: &dyn SystemProvider,
    backup_root: &Path,
    update_ids: &[String],
    auto_backup: bool,
) -> Result<DriverInstallResult, String> {
    if update_ids.is_empty() {
        return Err("No driver updates selected.".to_string());
    }
    if update_ids.len() > 50 {
        return Err("Too many driver updates selected (max 50).".to_string());
    }
    for id in update_ids {
        if !is_valid_update_id(id) {
            return Err("Invalid driver update identifier.".to_string());
        }
    }
    let backup_path = if auto_backup {
        let info = backup_drivers(
            provider,
            backup_root,
            Some("Auto-backup before driver update"),
        )?;
        Some(info.path)
    } else {
        None
    };
    let mut res = provider.install_wua_driver_updates(update_ids)?;
    res.backup_path = backup_path;
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use ws_types::{DriverClass, DriverItem, RestorePointInfo, SystemOverview};

    struct FakeDriverProvider {
        drivers: Vec<DriverItem>,
        installed: Mutex<Vec<String>>,
        restored_from: Mutex<Option<String>>,
    }

    impl FakeDriverProvider {
        fn new() -> Self {
            Self {
                drivers: vec![
                    DriverItem {
                        id: "ok_audio".into(),
                        device_name: "Realtek Audio".into(),
                        class: DriverClass::Audio,
                        manufacturer: "Realtek".into(),
                        driver_version: "6.0.9500.1".into(),
                        driver_date: "2026-10-01".into(),
                        inf_name: "oem12.inf".into(),
                        hardware_id: r"HDAUDIO\FUNC_01&VEN_10EC".into(),
                        is_signed: true,
                        signer: Some("Microsoft Windows Hardware Compatibility".into()),
                        status: DriverHealthStatus::Healthy,
                        problem_code: 0,
                        age_days: 0,
                        troubleshooting: None,
                    },
                    DriverItem {
                        id: "old_gpu".into(),
                        device_name: "NVIDIA GeForce RTX 4070".into(),
                        class: DriverClass::Display,
                        manufacturer: "NVIDIA".into(),
                        driver_version: "31.0.15.5244".into(),
                        driver_date: "2024-05-14".into(),
                        inf_name: "oem4.inf".into(),
                        hardware_id: r"PCI\VEN_10DE&DEV_2786".into(),
                        is_signed: true,
                        signer: Some("NVIDIA Corporation".into()),
                        status: DriverHealthStatus::Healthy,
                        problem_code: 0,
                        age_days: 0,
                        troubleshooting: None,
                    },
                    DriverItem {
                        id: "broken_bt".into(),
                        device_name: "Intel Wireless Bluetooth".into(),
                        class: DriverClass::Bluetooth,
                        manufacturer: "Intel".into(),
                        driver_version: "22.180.0.2".into(),
                        driver_date: "2023-08-10".into(),
                        inf_name: "oem20.inf".into(),
                        hardware_id: r"USB\VID_8087&PID_0033".into(),
                        is_signed: true,
                        signer: Some("Intel Corporation".into()),
                        status: DriverHealthStatus::Healthy,
                        problem_code: 28,
                        age_days: 0,
                        troubleshooting: None,
                    },
                ],
                installed: Mutex::new(Vec::new()),
                restored_from: Mutex::new(None),
            }
        }
    }

    impl SystemProvider for FakeDriverProvider {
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
        fn list_drivers(&self) -> Result<Vec<DriverItem>, String> {
            Ok(self.drivers.clone())
        }
        fn check_wua_driver_updates(&self) -> Result<Vec<DriverUpdateItem>, String> {
            Ok(vec![])
        }
        fn install_wua_driver_updates(
            &self,
            update_ids: &[String],
        ) -> Result<DriverInstallResult, String> {
            *self.installed.lock().unwrap() = update_ids.to_vec();
            Ok(DriverInstallResult {
                installed_ids: update_ids.to_vec(),
                failed: vec![],
                reboot_required: true,
                backup_path: None,
                output: "ok".into(),
            })
        }
        fn export_drivers(&self, target_dir: &Path) -> Result<(usize, u64), String> {
            fs::write(target_dir.join("test.inf"), b"stub").map_err(|e| e.to_string())?;
            Ok((1, 4))
        }
        fn restore_drivers_from_dir(&self, source_dir: &Path) -> Result<String, String> {
            *self.restored_from.lock().unwrap() =
                Some(source_dir.to_string_lossy().to_string());
            Ok("restored".into())
        }
        fn scan_pnp_devices(&self) -> Result<String, String> {
            Ok("scanned".into())
        }
        fn repair_driver_device(
            &self,
            _device_id: &str,
            _action: DriverRepairAction,
        ) -> Result<String, String> {
            Ok("repaired".into())
        }
    }

    fn temp_root(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("ws_drivers_test_{label}_{nanos}"))
    }

    #[test]
    fn vendor_detection_and_health_classification() {
        let (vendor, url) =
            vendor::detect_vendor_url(r"PCI\VEN_10DE&DEV_2786", "NVIDIA", "GeForce").unwrap();
        assert_eq!(vendor, "NVIDIA");
        assert!(url.contains("nvidia.com"));

        assert!(vendor::compute_age_days("2020-01-01") > 1000);
        assert!(vendor::compute_age_days("20240514000000.000000-000") > 365);

        let p = FakeDriverProvider::new();
        let updates = check_driver_updates(&p).unwrap();
        assert!(updates.iter().any(|u| u.vendor_url.as_deref().unwrap_or("").contains("nvidia.com")));
    }

    #[test]
    fn inventory_sorts_errors_and_warnings_first() {
        let p = FakeDriverProvider::new();
        let inv = scan_driver_inventory(&p).unwrap();
        assert_eq!(inv.total_count, 3);
        assert_eq!(inv.problem_count, 1);
        assert_eq!(inv.drivers[0].id, "broken_bt");
        assert_eq!(inv.drivers[0].status, DriverHealthStatus::Error);
        assert_eq!(inv.drivers[1].id, "old_gpu");
        assert_eq!(inv.drivers[1].status, DriverHealthStatus::Warning);
        assert_eq!(inv.drivers[2].id, "ok_audio");
        assert_eq!(inv.drivers[2].status, DriverHealthStatus::Healthy);
    }

    #[test]
    fn backup_list_restore_delete_and_traversal_guard() {
        let root = temp_root("backup");
        let p = FakeDriverProvider::new();

        let info = backup_drivers(&p, &root, Some("Pre-GPU")).unwrap();
        assert_eq!(info.driver_count, 1);
        assert_eq!(info.label, "Pre-GPU");

        let list = list_driver_backups(&root).unwrap();
        assert_eq!(list.len(), 1);

        assert!(restore_driver_backup(&p, &root, "../evil").is_err());
        assert!(delete_driver_backup(&root, "..\\evil").is_err());
        assert!(restore_driver_backup(&p, &root, "D:ImportantData").is_err());
        assert!(delete_driver_backup(&root, "D:ImportantData").is_err());

        let msg = restore_driver_backup(&p, &root, &info.id).unwrap();
        assert_eq!(msg, "restored");
        assert!(p.restored_from.lock().unwrap().is_some());

        delete_driver_backup(&root, &info.id).unwrap();
        assert!(list_driver_backups(&root).unwrap().is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn install_runs_auto_backup_when_enabled() {
        let root = temp_root("install");
        let p = FakeDriverProvider::new();

        let res = install_driver_updates(&p, &root, &["wua_1".into()], true).unwrap();
        assert!(res.reboot_required);
        assert!(res.backup_path.is_some());
        assert_eq!(list_driver_backups(&root).unwrap().len(), 1);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn troubleshooting_guide_covers_error_codes_and_repair_validation() {
        let p = FakeDriverProvider::new();
        let inv = scan_driver_inventory(&p).unwrap();

        // Code 28 Bluetooth gets troubleshooting guide + Intel vendor + Catalog URL
        let bt = inv.drivers.iter().find(|d| d.id == "broken_bt").unwrap();
        let bt_guide = bt.troubleshooting.as_ref().unwrap();
        assert!(bt_guide.headline_en.contains("Code 28"));
        assert_eq!(bt_guide.vendor_name.as_deref(), Some("Intel"));
        assert!(bt_guide
            .catalog_url
            .as_deref()
            .unwrap()
            .contains("USB%5CVID_8087%26PID_0033"));
        assert!(!bt_guide.can_enable_device);

        // Code 22 offers enable-device action
        let mut disabled = bt.clone();
        disabled.problem_code = 22;
        disabled.status = DriverHealthStatus::Error;
        let g22 = build_troubleshooting_guide(&disabled).unwrap();
        assert!(g22.can_enable_device);

        // Code 43 Display mentions GPU and allows restart
        let mut gpu_err = inv.drivers.iter().find(|d| d.id == "old_gpu").unwrap().clone();
        gpu_err.problem_code = 43;
        gpu_err.status = DriverHealthStatus::Error;
        let g43 = build_troubleshooting_guide(&gpu_err).unwrap();
        assert!(g43.can_restart_device);
        assert!(g43.cause_en.contains("GPU"));

        // Unsigned warning returns guide
        let mut unsigned = inv.drivers.iter().find(|d| d.id == "ok_audio").unwrap().clone();
        unsigned.is_signed = false;
        unsigned.status = DriverHealthStatus::Warning;
        assert!(build_troubleshooting_guide(&unsigned).is_some());

        // Healthy signed recent driver returns None
        let audio = inv.drivers.iter().find(|d| d.id == "ok_audio").unwrap();
        assert!(audio.troubleshooting.is_none());

        // Repair rejects unknown or flag-like device IDs
        assert!(repair_driver_device(&p, "--help", DriverRepairAction::Restart).is_err());
        assert!(repair_driver_device(&p, "unknown_dev", DriverRepairAction::Enable).is_err());
        assert_eq!(
            repair_driver_device(&p, "broken_bt", DriverRepairAction::Restart).unwrap(),
            "repaired"
        );
    }
}
