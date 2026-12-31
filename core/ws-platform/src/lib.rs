use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use sysinfo::{Disks, System};
use ws_types::{
    AppxPackageItem, DefenderStatus, DiskInfo, DnsPreset, DriverInstallResult, DriverItem,
    DriverRepairAction, DriverUpdateItem, InstalledProgram, PersistenceAuditResult,
    RestorePointInfo, ServiceStartType, StartupItem, SystemOverview, SystemRepairAction,
    SystemRepairResult, ThreatFinding, WingetUpgradeItem, CANCELLED_ERR,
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
    fn upgrade_winget_package(&self, _package_id: &str, _interactive: bool) -> Result<String, String> {
        Err("Not supported on this provider".to_string())
    }

    // Phase 5 (v0.4.0): Deep Uninstaller & Windows System Repair
    fn list_installed_programs(&self) -> Result<Vec<InstalledProgram>, String> {
        Ok(Vec::new())
    }
    fn uninstall_program(&self, _program_id: &str, _quiet: bool) -> Result<String, String> {
        Err("Not supported on this provider".to_string())
    }
    fn run_system_repair(&self, _action: SystemRepairAction) -> Result<SystemRepairResult, String> {
        Err("Not supported on this provider".to_string())
    }
    fn run_system_repair_cancellable(
        &self,
        action: SystemRepairAction,
        cancel: &AtomicBool,
    ) -> Result<SystemRepairResult, String> {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED_ERR.to_string());
        }
        self.run_system_repair(action)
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
        is_portable: detect_portable_mode(),
        is_mock_mode,
        platform_label: platform_label.to_string(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

/// Detects whether the app is running as a standalone portable executable rather than an installed bundle.
pub fn detect_portable_mode() -> bool {
    #[cfg(windows)]
    {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let Some(dir) = exe.parent() else {
            return false;
        };
        if dir.join("uninstall.exe").is_file() {
            return false;
        }
        let canon = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        let lower = canon.to_string_lossy().to_ascii_lowercase();
        let lower_clean = lower
            .strip_prefix(r"\\?\")
            .unwrap_or(&lower)
            .trim_end_matches(['\\', '/']);
        if lower_clean.ends_with(r"\target\debug") || lower_clean.ends_with(r"\target\release") {
            return false;
        }
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(base) = std::env::var(var) {
                let b = base.trim_end_matches(['\\', '/']).to_ascii_lowercase();
                if !b.is_empty()
                    && (lower_clean == b || lower_clean.starts_with(&format!("{b}\\")))
                {
                    return false;
                }
            }
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let b = format!(
                "{}\\programs\\winspeedster",
                local.trim_end_matches(['\\', '/']).to_ascii_lowercase()
            );
            if lower_clean == b || lower_clean.starts_with(&format!("{b}\\")) {
                return false;
            }
        }
        true
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Resolves the Windows System32 directory directly from the OS via `GetSystemDirectoryW`,
/// never trusting the mutable `SystemRoot` environment variable.
#[cfg(windows)]
pub fn windows_system32_dir() -> Result<PathBuf, String> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use ::windows::Win32::System::SystemInformation::GetSystemDirectoryW;

    let mut buf = [0u16; 260];
    let len = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if len == 0 || len >= buf.len() {
        return Err("GetSystemDirectoryW failed to resolve System32.".to_string());
    }
    let dir = PathBuf::from(OsString::from_wide(&buf[..len]));
    if !dir.is_absolute() || !dir.is_dir() {
        return Err("Resolved System32 directory is invalid.".to_string());
    }
    Ok(dir)
}

/// Creates `dir` and applies restrictive permissions so non-admin users cannot tamper with it.
/// On Windows, uses locale-independent SIDs via `GetSystemDirectoryW`\icacls.exe:
/// SYSTEM + Administrators get Full Control; Authenticated Users get Read-Only access.
pub fn ensure_admin_only_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Failed to create protected directory: {e}"))?;

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let icacls = windows_system32_dir()?.join("icacls.exe");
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

/// Returns the shared restore-points cache path.
/// On Windows, this sits inside `%PROGRAMDATA%\WINSpeedster\` (Admin full control, Authenticated Users read-only)
/// so the non-elevated `asInvoker` GUI can display restore points without triggering an unsolicited UAC prompt.
pub fn restore_points_cache_path() -> PathBuf {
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
            .join("restore_points_cache.json")
    }
    #[cfg(not(windows))]
    {
        std::env::temp_dir().join("winspeedster_dev_restore_points_cache.json")
    }
}

/// Reads the cached restore points list from disk, rejecting symlinks and oversized files.
pub fn load_restore_points_cache() -> Option<Vec<RestorePointInfo>> {
    const MAX_CACHE_BYTES: u64 = 512 * 1024;
    let path = restore_points_cache_path();
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_CACHE_BYTES {
        return None;
    }
    let raw = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str::<Vec<RestorePointInfo>>(&raw).ok()
}

/// Atomically writes the restore points cache inside the protected Admin-ACL directory.
pub fn save_restore_points_cache(items: &[RestorePointInfo]) -> Result<(), String> {
    let path = restore_points_cache_path();
    let parent = path
        .parent()
        .ok_or_else(|| "Invalid restore points cache path.".to_string())?;
    ensure_admin_only_dir(parent)?;
    let json = serde_json::to_string_pretty(items)
        .map_err(|e| format!("Failed to serialize restore points cache: {e}"))?;
    let tmp = parent.join("restore_points_cache.json.tmp");
    std::fs::write(&tmp, json.as_bytes())
        .map_err(|e| format!("Failed to write restore points cache temp file: {e}"))?;
    #[cfg(windows)]
    if path.exists() {
        let _ = std::fs::remove_file(&path);
    }
    std::fs::rename(&tmp, &path)
        .map_err(|e| format!("Failed to finalize restore points cache: {e}"))?;
    Ok(())
}

/// Strips progress spinner noise, block bars, and Microsoft license boilerplate from winget output.
/// Keeps the final meaningful lines (up to 6 lines / 420 chars) so installer exit codes and log paths stay clear.
pub fn sanitize_winget_output(raw: &str) -> String {
    const MAX_LINES: usize = 6;
    const MAX_CHARS: usize = 420;

    let mut lines: Vec<String> = Vec::new();
    for part in raw.split(['\r', '\n']) {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Drop single-char spinner ticks
        if matches!(trimmed, "-" | "\\" | "|" | "/") {
            continue;
        }
        // Drop block progress bars (e.g. "████████░░░░ 12.4 MB / 45.0 MB")
        if trimmed
            .chars()
            .any(|c| matches!(c, '█' | '▓' | '▒' | '░'))
        {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("this application is licensed to you by its owner")
            || lower.contains("microsoft is not responsible for")
        {
            continue;
        }
        if lines.last().map(|l| l.as_str()) == Some(trimmed) {
            continue;
        }
        lines.push(trimmed.to_string());
    }

    if lines.len() > MAX_LINES {
        lines = lines.split_off(lines.len() - MAX_LINES);
    }
    let joined = lines.join(" | ");
    if joined.chars().count() > MAX_CHARS {
        let skip = joined.chars().count() - MAX_CHARS;
        format!("...{}", joined.chars().skip(skip).collect::<String>())
    } else {
        joined
    }
}

/// Decodes Windows CLI output safely. Tools like `sfc.exe` emit UTF-16LE with NUL bytes,
/// while other commands emit UTF-8. Normalizes line breaks and strips control chars.
pub fn decode_windows_console_output(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let decoded = if bytes.len() >= 2 && bytes.len() % 2 == 0 && bytes.iter().filter(|&&b| b == 0).count() > bytes.len() / 6 {
        let mut units = Vec::with_capacity(bytes.len() / 2);
        for chunk in bytes.chunks_exact(2) {
            units.push(u16::from_le_bytes([chunk[0], chunk[1]]));
        }
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };

    decoded
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.chars()
                .filter(|c| !c.is_control() || *c == '\t')
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Returns `true` if `basename` is a Windows shell interpreter or LOLBin that must never run from an UninstallString.
pub fn is_blocked_uninstaller_exe(basename: &str) -> bool {
    let base = basename.trim().to_ascii_lowercase();
    matches!(
        base.as_str(),
        "cmd.exe"
            | "powershell.exe"
            | "pwsh.exe"
            | "wscript.exe"
            | "cscript.exe"
            | "mshta.exe"
            | "rundll32.exe"
            | "regsvr32.exe"
            | "forfiles.exe"
            | "pcalua.exe"
            | "explorer.exe"
            | "control.exe"
            | "installutil.exe"
            | "msbuild.exe"
            | "wmic.exe"
            | "certutil.exe"
            | "bitsadmin.exe"
            | "conhost.exe"
            | "bash.exe"
            | "wsl.exe"
            | "mmc.exe"
            | "schtasks.exe"
    )
}

fn tokenize_command_args(input: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        if ch == '"' {
            chars.next();
            let mut tok = String::new();
            let mut closed = false;
            for c in chars.by_ref() {
                if c == '"' {
                    closed = true;
                    break;
                }
                tok.push(c);
            }
            if !closed {
                return Err("Unterminated quote in uninstall command.".to_string());
            }
            if !tok.is_empty() {
                tokens.push(tok);
            }
        } else {
            let mut tok = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                tok.push(c);
                chars.next();
            }
            if !tok.is_empty() {
                tokens.push(tok);
            }
        }
    }
    Ok(tokens)
}

/// Safely splits a Windows registry `UninstallString` into `(executable, args)` without invoking a shell.
/// Rejects shell metacharacters, network/relative paths, and refuses shell/LOLBin interpreters.
pub fn parse_uninstall_command(raw: &str) -> Result<(String, Vec<String>), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return Err("Invalid uninstall command length.".to_string());
    }
    if trimmed.chars().any(|c| {
        c.is_control() || matches!(c, '|' | '&' | ';' | '>' | '<' | '`' | '$')
    }) {
        return Err("Uninstall command contains unsafe characters.".to_string());
    }

    let tokens = tokenize_command_args(trimmed)?;
    if tokens.is_empty() {
        return Err("Empty uninstall command.".to_string());
    }

    let (exe, args) = if tokens[0].to_ascii_lowercase().ends_with(".exe") {
        (tokens[0].clone(), tokens[1..].to_vec())
    } else if !trimmed.starts_with('"') {
        let lower = trimmed.to_ascii_lowercase();
        let mut match_pos: Option<usize> = None;
        let mut search_from = 0;
        while let Some(rel) = lower[search_from..].find(".exe") {
            let abs = search_from + rel;
            let after = abs + 4;
            if after == lower.len() || lower.as_bytes()[after].is_ascii_whitespace() {
                match_pos = Some(abs);
            }
            search_from = after;
        }
        if let Some(pos) = match_pos {
            let end = pos + 4;
            let exe_part = trimmed[..end].trim().to_string();
            let rest = trimmed[end..].trim();
            let rest_args = if rest.is_empty() {
                Vec::new()
            } else {
                tokenize_command_args(rest)?
            };
            (exe_part, rest_args)
        } else {
            return Err("Uninstall command does not point to an .exe executable.".to_string());
        }
    } else {
        return Err("Uninstall command does not point to an .exe executable.".to_string());
    };

    if exe.starts_with(r"\\") || exe.starts_with("//") {
        return Err("Network and device paths are not permitted for uninstallers.".to_string());
    }

    let exe_lower = exe.to_ascii_lowercase();
    let base = exe_lower.rsplit(['\\', '/']).next().unwrap_or(&exe_lower);
    if is_blocked_uninstaller_exe(base) {
        return Err("Refusing to invoke shell interpreter or LOLBin from uninstall string.".to_string());
    }
    Ok((exe, args))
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

    #[test]
    fn restore_points_cache_round_trip() {
        let sample = vec![RestorePointInfo {
            sequence_number: 42,
            description: "WINSpeedster test point".to_string(),
            created_at: "2026-12-30T10:00:00Z".to_string(),
            restore_point_type: "MODIFY_SETTINGS".to_string(),
            is_mock: false,
        }];
        save_restore_points_cache(&sample).expect("save cache");
        let loaded = load_restore_points_cache().expect("load cache");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].sequence_number, 42);
        assert_eq!(loaded[0].description, "WINSpeedster test point");
        let _ = std::fs::remove_file(restore_points_cache_path());
    }

    #[test]
    fn sanitize_winget_output_cleans_spinner_and_boilerplate() {
        let raw = "\
   -\r\
   \\\r\
   |\r\
Found PDF24 Creator [geeksoftwareGmbH.PDF24Creator] Version 11.36.1\r\n\
This application is licensed to you by its owner.\r\n\
Microsoft is not responsible for, nor does it grant any licenses to, third-party packages.\r\n\
Downloading https://download.pdf24.org/pdf24-creator-11.36.1-x64.exe\r\n\
  ████████████░░░░░░ 12.4 MB / 45.0 MB\r\n\
Successfully verified installer hash\r\n\
Starting package install...\r\n\
Installer failed with exit code: 1\r\n\
Installer failed with exit code: 1\r\n\
Installer log is available at: C:\\Users\\test\\pdf24.log";
        let cleaned = sanitize_winget_output(raw);
        assert!(!cleaned.contains("licensed to you"));
        assert!(!cleaned.contains("Microsoft is not responsible"));
        assert!(!cleaned.contains('█'));
        assert!(cleaned.contains("Installer failed with exit code: 1"));
        assert!(cleaned.contains("pdf24.log"));
        assert_eq!(cleaned.matches("Installer failed with exit code: 1").count(), 1);
    }

    #[test]
    fn decode_windows_console_output_handles_utf16le_and_utf8() {
        let utf16_bytes: Vec<u8> = "Windows Resource Protection\r\nOK"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        let text = decode_windows_console_output(&utf16_bytes);
        assert_eq!(text, "Windows Resource Protection\nOK");

        let utf8_text = decode_windows_console_output(b"Line 1\r\n\r\nLine 2\r");
        assert_eq!(utf8_text, "Line 1\nLine 2");
    }

    #[test]
    fn parse_uninstall_command_parses_safely_and_blocks_shells() {
        let (exe, args) =
            parse_uninstall_command(r#""C:\Program Files\App\uninst.exe" /S --quiet"#).unwrap();
        assert_eq!(exe, r"C:\Program Files\App\uninst.exe");
        assert_eq!(args, vec!["/S", "--quiet"]);

        let (exe2, args2) =
            parse_uninstall_command(r"C:\Program Files\7-Zip\Uninstall.exe /S").unwrap();
        assert_eq!(exe2, r"C:\Program Files\7-Zip\Uninstall.exe");
        assert_eq!(args2, vec!["/S"]);

        assert!(parse_uninstall_command(r#"cmd.exe /c del C:\temp"#).is_err());
        assert!(parse_uninstall_command(r#"powershell.exe -Command calc"#).is_err());
        assert!(parse_uninstall_command(r#""C:\App\u.exe" /S & whoami"#).is_err());
        assert!(parse_uninstall_command(r#""C:\App\u.exe" $(calc)"#).is_err());
    }
}
