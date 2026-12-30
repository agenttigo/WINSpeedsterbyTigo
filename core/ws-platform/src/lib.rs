use std::path::{Path, PathBuf};
use std::sync::Arc;
use sysinfo::{Disks, System};
use ws_types::{
    AppxPackageItem, DefenderStatus, DiskInfo, DnsPreset, DriverInstallResult, DriverItem,
    DriverRepairAction, DriverUpdateItem, PersistenceAuditResult, RestorePointInfo,
    ServiceStartType, StartupItem, SystemOverview, ThreatFinding, WingetUpgradeItem,
};

#[cfg(windows)]
mod windows;
#[cfg(not(windows))]
mod mock;

pub trait SystemProvider: Send + Sync {
    fn get_system_overview(&self) -> SystemOverview;
    fn is_elevated(&self) -> bool;
    fn is_mock_mode(&self) -> bool;
    fn expand_env_path(&self, raw: &str) -> Option<PathBuf>;
    fn query_recycle_bin(&self) -> Result<(u64, u64), String>;
    fn empty_recycle_bin(&self) -> Result<(u64, u64), String>;
    fn list_restore_points(&self) -> Result<Vec<RestorePointInfo>, String>;
    fn create_restore_point(&self, description: &str) -> Result<RestorePointInfo, String>;
    fn default_scan_roots(&self) -> Vec<String>;
    fn reset_mock_sandbox(&self) -> Result<(), String>;

    // Phase 2: Optimizer, Debloater & App Updater
    fn list_startup_items(&self) -> Result<Vec<StartupItem>, String> {
        Ok(Vec::new())
    }
    fn set_startup_enabled(&self, _item_id: &str, _enabled: bool) -> Result<bool, String> {
        Err("Not supported on this provider".to_string())
    }
    fn get_tweak_state(&self, _tweak_id: &str) -> Result<bool, String> {
        Ok(false)
    }
    fn set_tweak_state(&self, _tweak_id: &str, _applied: bool) -> Result<bool, String> {
        Err("Not supported on this provider".to_string())
    }
    fn query_service_state(&self, _service_name: &str) -> Result<(ServiceStartType, bool), String> {
        Err("Not supported on this provider".to_string())
    }
    fn set_service_start_type(
        &self,
        _service_name: &str,
        _start_type: ServiceStartType,
    ) -> Result<ServiceStartType, String> {
        Err("Not supported on this provider".to_string())
    }
    fn get_dns_preset(&self) -> Result<DnsPreset, String> {
        Ok(DnsPreset::Dhcp)
    }
    fn set_dns_preset(&self, _preset: DnsPreset) -> Result<DnsPreset, String> {
        Err("Not supported on this provider".to_string())
    }
    fn flush_dns(&self) -> Result<String, String> {
        Ok("DNS cache flushed".to_string())
    }
    fn list_appx_packages(&self) -> Result<Vec<AppxPackageItem>, String> {
        Ok(Vec::new())
    }
    fn remove_appx_package(&self, _package_name: &str) -> Result<(), String> {
        Err("Not supported on this provider".to_string())
    }
    fn list_winget_upgrades(&self) -> Result<Vec<WingetUpgradeItem>, String> {
        Ok(Vec::new())
    }
    fn upgrade_winget_package(&self, _package_id: &str) -> Result<String, String> {
        Err("Not supported on this provider".to_string())
    }

    // Phase 3: Driver Manager
    fn list_drivers(&self) -> Result<Vec<DriverItem>, String> {
        Ok(Vec::new())
    }
    fn check_wua_driver_updates(&self) -> Result<Vec<DriverUpdateItem>, String> {
        Ok(Vec::new())
    }
    fn install_wua_driver_updates(
        &self,
        _update_ids: &[String],
    ) -> Result<DriverInstallResult, String> {
        Err("Not supported on this provider".to_string())
    }
    fn export_drivers(&self, _target_dir: &Path) -> Result<(usize, u64), String> {
        Err("Not supported on this provider".to_string())
    }
    fn restore_drivers_from_dir(&self, _source_dir: &Path) -> Result<String, String> {
        Err("Not supported on this provider".to_string())
    }
    fn scan_pnp_devices(&self) -> Result<String, String> {
        Err("Not supported on this provider".to_string())
    }
    fn repair_driver_device(
        &self,
        _device_id: &str,
        _action: DriverRepairAction,
    ) -> Result<String, String> {
        Err("Not supported on this provider".to_string())
    }

    // Phase 4: Security & Defender Audit
    fn get_defender_status(&self) -> Result<DefenderStatus, String> {
        Err("Not supported on this provider".to_string())
    }
    fn run_defender_scan(
        &self,
        _target_path: Option<&Path>,
    ) -> Result<(Vec<ThreatFinding>, String), String> {
        Err("Not supported on this provider".to_string())
    }
    fn run_persistence_audit(&self) -> Result<PersistenceAuditResult, String> {
        Ok(PersistenceAuditResult {
            items: Vec::new(),
            checked_areas: 0,
            audited_at: String::new(),
        })
    }
}

pub fn create_provider() -> Arc<dyn SystemProvider> {
    #[cfg(windows)]
    {
        Arc::new(windows::WindowsProvider::new())
    }
    #[cfg(not(windows))]
    {
        Arc::new(mock::MockWindowsProvider::new())
    }
}

pub(crate) fn collect_sysinfo_overview(
    sys: &mut System,
    is_elevated: bool,
    is_mock_mode: bool,
    platform_label: &str,
) -> SystemOverview {
    sys.refresh_cpu_usage();
    sys.refresh_memory();

    let cpus = sys.cpus();
    let cpu_brand = cpus
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown CPU".to_string());
    let cpu_cores = cpus.len();
    let cpu_usage_percent = if cpu_cores > 0 {
        sys.global_cpu_usage()
    } else {
        0.0
    };

    let total_memory_bytes = sys.total_memory();
    let used_memory_bytes = sys.used_memory();
    let memory_usage_percent = if total_memory_bytes > 0 {
        (used_memory_bytes as f64 / total_memory_bytes as f64 * 100.0) as f32
    } else {
        0.0
    };

    let disks_raw = Disks::new_with_refreshed_list();
    let mut disks: Vec<DiskInfo> = Vec::new();
    let mut seen_mounts = std::collections::HashSet::new();

    for disk in disks_raw.list() {
        let mount = disk.mount_point().to_string_lossy().to_string();
        if mount.is_empty() || !seen_mounts.insert(mount.clone()) {
            continue;
        }
        // Skip tiny pseudo/virtual mounts on macOS/Linux
        let total = disk.total_space();
        if total < 1024 * 1024 * 256 {
            continue;
        }
        #[cfg(target_os = "macos")]
        {
            // Hide duplicate macOS System/VM snapshots, keep "/" and "/Volumes/*"
            if mount.starts_with("/System/Volumes/") && mount != "/System/Volumes/Data" {
                continue;
            }
            if mount == "/System/Volumes/Data" {
                continue;
            }
        }
        let avail = disk.available_space();
        let used = total.saturating_sub(avail);
        let pct = if total > 0 {
            (used as f64 / total as f64 * 100.0) as f32
        } else {
            0.0
        };
        let raw_name = disk.name().to_string_lossy().trim().to_string();
        let name = if raw_name.is_empty() {
            mount.clone()
        } else {
            raw_name
        };
        disks.push(DiskInfo {
            name,
            mount_point: mount,
            file_system: disk.file_system().to_string_lossy().to_string(),
            total_bytes: total,
            available_bytes: avail,
            used_bytes: used,
            used_percent: pct,
            is_removable: disk.is_removable(),
        });
    }

    SystemOverview {
        host_name: System::host_name().unwrap_or_else(|| "Workstation".to_string()),
        os_name: System::name().unwrap_or_else(|| std::env::consts::OS.to_string()),
        os_version: System::os_version().unwrap_or_default(),
        kernel_version: System::kernel_version().unwrap_or_default(),
        cpu_brand,
        cpu_cores,
        cpu_usage_percent,
        total_memory_bytes,
        used_memory_bytes,
        memory_usage_percent,
        uptime_seconds: System::uptime(),
        disks,
        is_elevated,
        helper_available: false,
        is_mock_mode,
        platform_label: platform_label.to_string(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

/// Creates `dir` and applies restrictive permissions so non-admin users cannot tamper with it.
/// On Windows, uses locale-independent SIDs via absolute `%SystemRoot%\System32\icacls.exe`:
/// SYSTEM + Administrators get Full Control; Authenticated Users get Read-Only access.
pub fn ensure_admin_only_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Failed to create protected directory: {e}"))?;

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let root = std::env::var("SystemRoot")
            .ok()
            .filter(|v| {
                let b = v.as_bytes();
                b.len() >= 3
                    && b[0].is_ascii_alphabetic()
                    && b[1] == b':'
                    && (b[2] == b'\\' || b[2] == b'/')
                    && !v.contains('\0')
            })
            .unwrap_or_else(|| r"C:\Windows".to_string());
        let icacls = PathBuf::from(root).join("System32").join("icacls.exe");
        if !icacls.is_file() {
            return Err("System32\\icacls.exe not found.".to_string());
        }
        let dir_str = dir.to_string_lossy().to_string();
        let output = Command::new(icacls)
            .args([
                dir_str.as_str(),
                "/inheritance:r",
                "/grant:r",
                "*S-1-5-18:(OI)(CI)F",
                "/grant:r",
                "*S-1-5-32-544:(OI)(CI)F",
                "/grant:r",
                "*S-1-5-11:(OI)(CI)RX",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to execute icacls.exe: {e}"))?;
        if !output.status.success() {
            return Err("Failed to apply Admin-only ACL to protected directory.".to_string());
        }
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }

    Ok(())
}

/// Parses PowerShell `ConvertTo-Json` array output safely.
/// Windows PowerShell 5.1 unwraps single-element arrays into a JSON object (`{...}`),
/// so this accepts both `[...]` arrays and a single `{...}` object.
pub fn parse_ps_json_array(raw: &str, context: &str) -> Result<Vec<serde_json::Value>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "[]" || trimmed == "null" {
        return Ok(Vec::new());
    }
    let val: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|e| format!("Failed to parse {context} JSON: {e}"))?;
    match val {
        serde_json::Value::Array(arr) => Ok(arr),
        serde_json::Value::Object(map) => Ok(vec![serde_json::Value::Object(map)]),
        serde_json::Value::Null => Ok(Vec::new()),
        _ => Err(format!(
            "Failed to parse {context} JSON: expected array or object"
        )),
    }
}

/// Reads a JSON field as a list of strings, handling PowerShell 5.1 single-element string unwrapping.
pub fn json_string_list(v: &serde_json::Value, key: &str) -> Vec<String> {
    match v.get(key) {
        Some(serde_json::Value::Array(arr)) => arr
            .iter()
            .filter_map(|e| e.as_str().map(|s| s.to_string()))
            .collect(),
        Some(serde_json::Value::String(s)) if !s.is_empty() => vec![s.clone()],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ps_json_array_handles_empty_single_object_and_array() {
        assert!(parse_ps_json_array("", "WUA updates").unwrap().is_empty());
        assert!(parse_ps_json_array("  [] ", "WUA updates").unwrap().is_empty());
        assert!(parse_ps_json_array("null", "WUA updates").unwrap().is_empty());

        let single = r#"{"updateId":"abc-123","title":"Intel Bluetooth"}"#;
        let parsed_single = parse_ps_json_array(single, "WUA updates").unwrap();
        assert_eq!(parsed_single.len(), 1);
        assert_eq!(parsed_single[0]["updateId"], "abc-123");

        let multi = r#"[{"a":1},{"a":2}]"#;
        let parsed_multi = parse_ps_json_array(multi, "WUA updates").unwrap();
        assert_eq!(parsed_multi.len(), 2);

        let obj = serde_json::json!({"single": "only-one", "list": ["x", "y"]});
        assert_eq!(json_string_list(&obj, "single"), vec!["only-one"]);
        assert_eq!(json_string_list(&obj, "list"), vec!["x", "y"]);
        assert!(json_string_list(&obj, "missing").is_empty());
    }
}
