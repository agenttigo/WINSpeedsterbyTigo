use crate::{collect_sysinfo_overview, json_string_list, parse_ps_json_array, SystemProvider};
use chrono::Utc;
use std::env;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use sysinfo::{Disks, System};
use walkdir::WalkDir;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, S_FALSE, S_OK};
use windows::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::{
    SHEmptyRecycleBinW, SHQueryRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI,
    SHERB_NOSOUND, SHQUERYRBINFO,
};
use ws_types::{
    AppxCategory, AppxPackageItem, DefenderStatus, DnsPreset, DriverClass, DriverHealthStatus,
    DriverInstallResult, DriverItem, DriverRepairAction, DriverUpdateItem, DriverUpdateSource,
    InstalledProgram, PersistenceAuditItem, PersistenceAuditResult, ProgramScope, RestorePointInfo,
    ServiceStartType, StartupImpact, StartupItem, StartupSource, SystemOverview,
    SystemRepairAction, SystemRepairResult, ThreatFinding, ThreatSeverity, ThreatSource,
    WingetUpgradeItem, CANCELLED_ERR,
};

const CREATE_NO_WINDOW: u32 = 0x08000000;

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let should_uninit = hr == S_OK || hr == S_FALSE;
        Self { should_uninit }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

pub struct WindowsProvider {
    sys: Mutex<System>,
}

impl WindowsProvider {
    pub fn new() -> Self {
        let mut sys = System::new_all();
        sys.refresh_cpu_usage();
        Self {
            sys: Mutex::new(sys),
        }
    }

    fn check_token_elevation() -> bool {
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
                return false;
            }
            let mut elevation = TOKEN_ELEVATION::default();
            let mut ret_len = 0u32;
            let result = GetTokenInformation(
                token,
                TokenElevation,
                Some(&mut elevation as *mut _ as *mut _),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret_len,
            );
            let _ = CloseHandle(token);
            result.is_ok() && elevation.TokenIsElevated != 0
        }
    }

    fn expand_windows_vars(raw: &str) -> String {
        let mut result = String::with_capacity(raw.len());
        let mut chars = raw.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '%' {
                let mut var_name = String::new();
                let mut closed = false;
                while let Some(&next) = chars.peek() {
                    chars.next();
                    if next == '%' {
                        closed = true;
                        break;
                    }
                    var_name.push(next);
                }
                if closed && !var_name.is_empty() {
                    if let Ok(val) = env::var(&var_name) {
                        result.push_str(&val);
                    } else {
                        result.push('%');
                        result.push_str(&var_name);
                        result.push('%');
                    }
                } else {
                    result.push('%');
                    result.push_str(&var_name);
                }
            } else {
                result.push(ch);
            }
        }
        result
    }

    fn system32_exe(rel: &str) -> Result<PathBuf, String> {
        let path = crate::windows_system32_dir()?.join(rel);
        if !path.is_file() {
            return Err(format!("System executable not found: {rel}"));
        }
        Ok(path)
    }

    fn powershell_exe() -> Result<PathBuf, String> {
        Self::system32_exe(r"WindowsPowerShell\v1.0\powershell.exe")
    }

    fn pnputil_exe() -> Result<PathBuf, String> {
        Self::system32_exe("pnputil.exe")
    }

    fn ipconfig_exe() -> Result<PathBuf, String> {
        Self::system32_exe("ipconfig.exe")
    }

    fn winget_exe() -> Result<PathBuf, String> {
        if let Ok(local) = env::var("LOCALAPPDATA") {
            let candidate = PathBuf::from(local)
                .join("Microsoft")
                .join("WindowsApps")
                .join("winget.exe");
            // App Execution Aliases are reparse points; symlink_metadata detects them reliably.
            if std::fs::symlink_metadata(&candidate).is_ok() {
                return Ok(candidate);
            }
        }
        if let Ok(pf) = env::var("ProgramFiles") {
            let apps = PathBuf::from(pf).join("WindowsApps");
            if let Ok(entries) = std::fs::read_dir(apps) {
                let mut candidates: Vec<(String, PathBuf)> = entries
                    .flatten()
                    .filter_map(|entry| {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if !name.starts_with("Microsoft.DesktopAppInstaller_") {
                            return None;
                        }
                        let exe = entry.path().join("winget.exe");
                        if std::fs::symlink_metadata(&exe).is_ok() {
                            Some((name, exe))
                        } else {
                            None
                        }
                    })
                    .collect();
                candidates.sort_by(|a, b| b.0.cmp(&a.0));
                if let Some((_, exe)) = candidates.into_iter().next() {
                    return Ok(exe);
                }
            }
        }
        Err("winget.exe was not found in a trusted WindowsApps location.".to_string())
    }

    fn is_valid_service_name(name: &str) -> bool {
        !name.is_empty()
            && name.len() <= 64
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
    }

    fn is_valid_appx_name(name: &str) -> bool {
        !name.is_empty()
            && name.len() <= 128
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    }

    fn is_valid_winget_id(id: &str) -> bool {
        let bytes = id.as_bytes();
        !bytes.is_empty()
            && bytes.len() <= 128
            && bytes[0].is_ascii_alphanumeric()
            && bytes
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
    }

    fn is_guid(s: &str) -> bool {
        let b = s.as_bytes();
        if b.len() != 36 {
            return false;
        }
        for (i, &ch) in b.iter().enumerate() {
            if matches!(i, 8 | 13 | 18 | 23) {
                if ch != b'-' {
                    return false;
                }
            } else if !ch.is_ascii_hexdigit() {
                return false;
            }
        }
        true
    }

    fn map_driver_class(raw: &str) -> DriverClass {
        match raw.trim().to_uppercase().as_str() {
            "DISPLAY" => DriverClass::Display,
            "NET" | "NETWORK" => DriverClass::Network,
            "MEDIA" | "AUDIOENDPOINT" | "SOUND" => DriverClass::Audio,
            "SCSIADAPTER" | "DISKDRIVE" | "HDC" | "VOLUME" => DriverClass::Storage,
            "SYSTEM" | "CHIPSET" => DriverClass::Chipset,
            "USB" | "USBDEVICE" => DriverClass::Usb,
            "BLUETOOTH" => DriverClass::Bluetooth,
            "HIDCLASS" | "MOUSE" | "KEYBOARD" => DriverClass::Input,
            _ => DriverClass::Other,
        }
    }

    fn find_mpcmdrun() -> Option<PathBuf> {
        let platform_root = PathBuf::from(r"C:\ProgramData\Microsoft\Windows Defender\Platform");
        if platform_root.exists() {
            let mut candidates: Vec<PathBuf> = std::fs::read_dir(&platform_root)
                .ok()?
                .filter_map(Result::ok)
                .map(|e| e.path().join("MpCmdRun.exe"))
                .filter(|p| p.exists())
                .collect();
            candidates.sort();
            if let Some(latest) = candidates.pop() {
                return Some(latest);
            }
        }
        let fallback = PathBuf::from(r"C:\Program Files\Windows Defender\MpCmdRun.exe");
        fallback.exists().then_some(fallback)
    }

    fn ps_command_with_env(script: &str, envs: &[(&str, &str)]) -> Result<String, String> {
        let exe = Self::powershell_exe()?;
        let mut cmd = Command::new(exe);
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .creation_flags(CREATE_NO_WINDOW);
        for (k, v) in envs {
            cmd.env(k, v);
        }
        let output = cmd
            .output()
            .map_err(|e| format!("Failed to launch PowerShell: {e}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if stderr.is_empty() {
                "PowerShell command failed".to_string()
            } else {
                stderr
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn ps_command(script: &str) -> Result<String, String> {
        Self::ps_command_with_env(script, &[])
    }

    /// Reads up to `MAX_PIPE_BYTES` while draining remaining bytes so the child never blocks on a full pipe.
    fn read_bounded_pipe(mut reader: impl std::io::Read) -> Vec<u8> {
        const MAX_PIPE_BYTES: usize = 1024 * 1024;
        let mut out = Vec::new();
        let mut chunk = [0u8; 8192];
        while let Ok(n) = reader.read(&mut chunk) {
            if n == 0 {
                break;
            }
            let room = MAX_PIPE_BYTES.saturating_sub(out.len());
            if room > 0 {
                out.extend_from_slice(&chunk[..n.min(room)]);
            }
        }
        out
    }

    /// Runs a CLI command with bounded piped stdout/stderr, a hard timeout, and Job Object process-tree kill on cancel.
    fn run_cmd_cancellable(
        exe: &Path,
        args: &[&str],
        cancel: &AtomicBool,
        max_duration: std::time::Duration,
    ) -> Result<(bool, Vec<u8>, Vec<u8>), String> {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };

        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED_ERR.to_string());
        }

        let job = unsafe { CreateJobObjectW(None, None) }.ok();
        if let Some(j) = job {
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            unsafe {
                let _ = SetInformationJobObject(
                    j,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
            }
        }

        let mut child = Command::new(exe)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| {
                if let Some(j) = job {
                    unsafe {
                        let _ = CloseHandle(j);
                    }
                }
                format!("Failed to launch {}: {e}", exe.display())
            })?;

        if let Some(j) = job {
            let proc_handle = HANDLE(child.as_raw_handle());
            unsafe {
                let _ = AssignProcessToJobObject(j, proc_handle);
            }
        }

        let stdout_handle = child
            .stdout
            .take()
            .map(|r| std::thread::spawn(move || Self::read_bounded_pipe(r)));
        let stderr_handle = child
            .stderr
            .take()
            .map(|r| std::thread::spawn(move || Self::read_bounded_pipe(r)));

        let started = std::time::Instant::now();
        let mut aborted_err: Option<String> = None;

        let status_opt = loop {
            if cancel.load(Ordering::Relaxed) {
                aborted_err = Some(CANCELLED_ERR.to_string());
                break None;
            }
            if started.elapsed() >= max_duration {
                aborted_err = Some(format!("{} timed out.", exe.display()));
                break None;
            }
            match child.try_wait() {
                Ok(Some(st)) => break Some(st),
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(200)),
                Err(e) => {
                    aborted_err = Some(format!("Failed waiting for {}: {e}", exe.display()));
                    break None;
                }
            }
        };

        if status_opt.is_none() {
            if let Some(j) = job {
                unsafe {
                    let _ = TerminateJobObject(j, 1);
                    let _ = CloseHandle(j);
                }
            }
            let _ = child.kill();
            let _ = child.wait();
            if let Some(h) = stdout_handle {
                let _ = h.join();
            }
            if let Some(h) = stderr_handle {
                let _ = h.join();
            }
            return Err(aborted_err.unwrap_or_else(|| CANCELLED_ERR.to_string()));
        }

        if let Some(j) = job {
            unsafe {
                let _ = CloseHandle(j);
            }
        }
        let stdout = stdout_handle
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        let stderr = stderr_handle
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        Ok((status_opt.unwrap().success(), stdout, stderr))
    }
}

impl Default for WindowsProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemProvider for WindowsProvider {
    fn get_system_overview(&self) -> SystemOverview {
        let mut sys = self.sys.lock().unwrap_or_else(|e| e.into_inner());
        let elevated = Self::check_token_elevation();
        collect_sysinfo_overview(&mut sys, elevated, false, "Windows Native")
    }

    fn is_elevated(&self) -> bool {
        Self::check_token_elevation()
    }

    fn is_mock_mode(&self) -> bool {
        false
    }

    fn expand_env_path(&self, raw: &str) -> Option<PathBuf> {
        let expanded = Self::expand_windows_vars(raw);
        if expanded.contains('%') {
            return None;
        }
        Some(PathBuf::from(expanded))
    }

    fn query_recycle_bin(&self) -> Result<(u64, u64), String> {
        let _com = ComGuard::init();
        unsafe {
            let mut info = SHQUERYRBINFO {
                cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
                i64Size: 0,
                i64NumItems: 0,
            };
            let hr = SHQueryRecycleBinW(PCWSTR::null(), &mut info);
            if hr.is_err() {
                return Err(format!("SHQueryRecycleBinW failed: {hr:?}"));
            }
            Ok((info.i64Size.max(0) as u64, info.i64NumItems.max(0) as u64))
        }
    }

    fn empty_recycle_bin(&self) -> Result<(u64, u64), String> {
        let _com = ComGuard::init();
        let (bytes, count) = self.query_recycle_bin().unwrap_or((0, 0));
        if count == 0 && bytes == 0 {
            return Ok((0, 0));
        }
        unsafe {
            let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
            let hr = SHEmptyRecycleBinW(None, PCWSTR::null(), flags);
            if hr.is_err() {
                return Err(format!("SHEmptyRecycleBinW failed: {hr:?}"));
            }
        }
        Ok((bytes, count))
    }

    fn list_restore_points(&self) -> Result<Vec<RestorePointInfo>, String> {
        let script = r#"
$pts = Get-ComputerRestorePoint -ErrorAction Stop | Sort-Object SequenceNumber -Descending | ForEach-Object {
  $iso = ''
  try { $iso = $_.ConvertToDateTime($_.CreationTime).ToString('o') } catch { $iso = [string]$_.CreationTime }
  [PSCustomObject]@{
    SequenceNumber = $_.SequenceNumber
    Description = $_.Description
    CreationTime = $iso
    RestorePointType = $_.RestorePointType
  }
}
if ($null -eq $pts) { '[]' } else { ConvertTo-Json -InputObject @($pts) -Compress }
"#;
        let out = Self::ps_command(script)?;
        let parsed = parse_ps_json_array(&out, "restore points")?;
        let mut items = Vec::new();
        for v in parsed {
            let seq = v.get("SequenceNumber").and_then(|x| x.as_u64()).unwrap_or(0);
            let desc = v
                .get("Description")
                .and_then(|x| x.as_str())
                .unwrap_or("Restore Point")
                .to_string();
            let created = v
                .get("CreationTime")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let rtype = v
                .get("RestorePointType")
                .and_then(|x| x.as_u64())
                .map(|code| match code {
                    0 => "APPLICATION_INSTALL",
                    1 => "APPLICATION_UNINSTALL",
                    10 => "DEVICE_DRIVER_INSTALL",
                    12 => "MODIFY_SETTINGS",
                    _ => "SYSTEM",
                })
                .unwrap_or("SYSTEM")
                .to_string();
            items.push(RestorePointInfo {
                sequence_number: seq,
                description: desc,
                created_at: created,
                restore_point_type: rtype,
                is_mock: false,
            });
        }
        let _ = crate::save_restore_points_cache(&items);
        Ok(items)
    }

    fn create_restore_point(&self, description: &str) -> Result<RestorePointInfo, String> {
        if !self.is_elevated() {
            return Err("Administrator privileges (UAC) are required to create a System Restore Point.".to_string());
        }
        let clean = description.trim();
        if clean.is_empty() || clean.chars().count() > 128 || clean.chars().any(|c| c.is_control()) {
            return Err("Invalid restore point description.".to_string());
        }
        let before_max_seq = self
            .list_restore_points()
            .ok()
            .and_then(|v| v.first().map(|p| p.sequence_number))
            .unwrap_or(0);
        let script = r#"
$wsWarn = $null
Checkpoint-Computer -Description $env:WS_RP_DESC -RestorePointType 'MODIFY_SETTINGS' -ErrorAction Stop -WarningVariable wsWarn -WarningAction SilentlyContinue
if ($wsWarn) { Write-Output ($wsWarn -join '; ') }
"#;
        let warn_out = Self::ps_command_with_env(script, &[("WS_RP_DESC", clean)])?;
        let warn_trimmed = warn_out.trim();
        let after = self.list_restore_points().unwrap_or_default();
        if let Some(created) = after.iter().find(|p| p.sequence_number > before_max_seq) {
            return Ok(created.clone());
        }
        if !warn_trimmed.is_empty() {
            return Err(format!(
                "Windows skipped creating a new restore point (existing points cached): {warn_trimmed}"
            ));
        }
        if let Some(existing) = after.iter().find(|p| p.description == clean) {
            return Ok(existing.clone());
        }
        Ok(RestorePointInfo {
            sequence_number: before_max_seq,
            description: clean.to_string(),
            created_at: Utc::now().to_rfc3339(),
            restore_point_type: "MODIFY_SETTINGS".to_string(),
            is_mock: false,
        })
    }

    fn default_scan_roots(&self) -> Vec<String> {
        let mut roots = Vec::new();
        if let Ok(profile) = env::var("USERPROFILE") {
            let p = PathBuf::from(&profile);
            let downloads = p.join("Downloads");
            if downloads.exists() {
                roots.push(downloads.to_string_lossy().to_string());
            }
            let docs = p.join("Documents");
            if docs.exists() {
                roots.push(docs.to_string_lossy().to_string());
            }
        }
        let disks = Disks::new_with_refreshed_list();
        for d in disks.list() {
            let mp = d.mount_point().to_string_lossy().to_string();
            if !roots.contains(&mp) {
                roots.push(mp);
            }
        }
        roots
    }

    fn reset_mock_sandbox(&self) -> Result<(), String> {
        Ok(())
    }

    fn list_startup_items(&self) -> Result<Vec<StartupItem>, String> {
        let script = r#"
$items = @()
function Get-ApprovedState($approvedPath, $name) {
  try {
    $prop = Get-ItemProperty -Path $approvedPath -Name $name -ErrorAction Stop
    $bytes = $prop.$name
    if ($bytes -and $bytes.Length -gt 0) {
      return ($bytes[0] -eq 2 -or $bytes[0] -eq 6)
    }
  } catch {}
  return $true
}
foreach ($scope in @(
  @{ path = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'; approved = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'; source = 'registryHkcu'; prefix = 'hkcu'; admin = $false; loc = 'HKCU\...\Run' },
  @{ path = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Run'; approved = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'; source = 'registryHklm'; prefix = 'hklm'; admin = $true; loc = 'HKLM\...\Run' }
)) {
  if (Test-Path $scope.path) {
    $props = (Get-ItemProperty -Path $scope.path).PSObject.Properties | Where-Object { $_.Name -notlike 'PS*' }
    foreach ($p in $props) {
      $cmd = [string]$p.Value
      $enabled = Get-ApprovedState $scope.approved $p.Name
      $impact = if ($cmd -match '(?i)adobe|teams|discord|onedrive|steam|epic|chrome|edge') { 'high' } elseif ($cmd -match '(?i)spotify|slack|skype|zoom') { 'medium' } else { 'low' }
      $items += [PSCustomObject]@{
        id = "$($scope.prefix):$($p.Name)"
        name = $p.Name
        command = $cmd
        location = $scope.loc
        source = $scope.source
        enabled = [bool]$enabled
        impact = $impact
        publisher = $null
        requiresAdmin = $scope.admin
      }
    }
  }
}
$folder = [Environment]::GetFolderPath('Startup')
if (Test-Path $folder) {
  Get-ChildItem -Path $folder -File -ErrorAction SilentlyContinue | Where-Object { $_.Name -ne 'desktop.ini' } | ForEach-Object {
    $items += [PSCustomObject]@{
      id = "folder:$($_.Name)"
      name = [System.IO.Path]::GetFileNameWithoutExtension($_.Name)
      command = $_.FullName
      location = 'Startup Folder'
      source = 'startupFolder'
      enabled = $true
      impact = 'medium'
      publisher = $null
      requiresAdmin = $false
    }
  }
}
Get-ScheduledTask -ErrorAction SilentlyContinue | Where-Object {
  $_.TaskPath -notlike '\Microsoft\*' -and ($_.Triggers | Where-Object { $_.CimClass.CimClassName -like '*Logon*' })
} | ForEach-Object {
  $items += [PSCustomObject]@{
    id = "task:$($_.TaskPath)$($_.TaskName)"
    name = $_.TaskName
    command = "ScheduledTask: $($_.TaskPath)$($_.TaskName)"
    location = 'Task Scheduler'
    source = 'scheduledTask'
    enabled = ($_.State -ne 'Disabled')
    impact = 'low'
    publisher = $null
    requiresAdmin = $true
  }
}
if ($items.Count -eq 0) { '[]' } else { ConvertTo-Json -InputObject @($items) -Compress -Depth 3 }
"#;
        let out = Self::ps_command(script)?;
        let parsed = parse_ps_json_array(&out, "startup")?;
        let mut items = Vec::new();
        for v in parsed {
            let source = match v.get("source").and_then(|x| x.as_str()).unwrap_or("") {
                "registryHklm" => StartupSource::RegistryHklm,
                "startupFolder" => StartupSource::StartupFolder,
                "scheduledTask" => StartupSource::ScheduledTask,
                _ => StartupSource::RegistryHkcu,
            };
            let impact = match v.get("impact").and_then(|x| x.as_str()).unwrap_or("") {
                "high" => StartupImpact::High,
                "medium" => StartupImpact::Medium,
                _ => StartupImpact::Low,
            };
            items.push(StartupItem {
                id: v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                name: v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                command: v.get("command").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                location: v.get("location").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                source,
                enabled: v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(true),
                impact,
                publisher: v.get("publisher").and_then(|x| x.as_str()).map(|s| s.to_string()),
                requires_admin: v.get("requiresAdmin").and_then(|x| x.as_bool()).unwrap_or(false),
            });
        }
        Ok(items)
    }

    fn set_startup_enabled(&self, item_id: &str, enabled: bool) -> Result<bool, String> {
        let (kind, rest) = item_id
            .split_once(':')
            .ok_or_else(|| format!("Invalid startup item id: {item_id}"))?;
        if (kind == "hklm" || kind == "task") && !self.is_elevated() {
            return Err("Administrator privileges (UAC) are required for this startup entry.".to_string());
        }
        if rest.is_empty()
            || rest.len() > 256
            || rest
                .chars()
                .any(|c| c.is_control() || matches!(c, '*' | '?' | '[' | ']'))
        {
            return Err("Invalid characters in startup item identifier.".to_string());
        }
        let target_byte = if enabled { "2" } else { "3" };
        let out = match kind {
            "hkcu" | "hklm" => {
                let approved = if kind == "hkcu" {
                    r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
                } else {
                    r"HKLM:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
                };
                let script = r#"
$path = $env:WS_APPROVED_PATH
$name = $env:WS_ENTRY_NAME
$tb = [byte]$env:WS_TARGET_BYTE
$prev = $true
try {
  $prop = Get-ItemProperty -Path $path -Name $name -ErrorAction Stop
  if ($prop.$name -and $prop.$name.Length -gt 0) { $prev = ($prop.$name[0] -eq 2 -or $prop.$name[0] -eq 6) }
} catch {}
if (-not (Test-Path $path)) { New-Item -Path $path -Force | Out-Null }
$bytes = [byte[]]($tb,0,0,0,0,0,0,0,0,0,0,0)
Set-ItemProperty -Path $path -Name $name -Value $bytes -Type Binary -Force | Out-Null
if ($prev) { 'true' } else { 'false' }
"#;
                Self::ps_command_with_env(
                    script,
                    &[
                        ("WS_APPROVED_PATH", approved),
                        ("WS_ENTRY_NAME", rest),
                        ("WS_TARGET_BYTE", target_byte),
                    ],
                )?
            }
            "task" => {
                let (task_path, task_name) = match rest.rfind('\\') {
                    Some(idx) => (&rest[..=idx], &rest[idx + 1..]),
                    None => ("\\", rest),
                };
                let enable_flag = if enabled { "1" } else { "0" };
                let script = r#"
$t = Get-ScheduledTask -ErrorAction Stop | Where-Object { $_.TaskPath -eq $env:WS_TASK_PATH -and $_.TaskName -eq $env:WS_TASK_NAME } | Select-Object -First 1
if (-not $t) { throw 'Scheduled task not found' }
$prev = ($t.State -ne 'Disabled')
if ($env:WS_ENABLE -eq '1') {
  Enable-ScheduledTask -TaskPath $t.TaskPath -TaskName $t.TaskName -ErrorAction Stop | Out-Null
} else {
  Disable-ScheduledTask -TaskPath $t.TaskPath -TaskName $t.TaskName -ErrorAction Stop | Out-Null
}
if ($prev) { 'true' } else { 'false' }
"#;
                Self::ps_command_with_env(
                    script,
                    &[
                        ("WS_TASK_PATH", task_path),
                        ("WS_TASK_NAME", task_name),
                        ("WS_ENABLE", enable_flag),
                    ],
                )?
            }
            _ => {
                return Err("Startup folder toggling is handled via Explorer in Phase 2.".to_string());
            }
        };
        Ok(out.trim().eq_ignore_ascii_case("true"))
    }

    fn get_tweak_state(&self, tweak_id: &str) -> Result<bool, String> {
        let script = match tweak_id {
            "privacy_telemetry" => r#"try { (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DataCollection' -Name AllowTelemetry -ErrorAction Stop).AllowTelemetry -eq 0 } catch { $false }"#,
            "privacy_ad_id" => r#"try { (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo' -Name Enabled -ErrorAction Stop).Enabled -eq 0 } catch { $false }"#,
            "privacy_start_suggestions" => r#"try { (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager' -Name SystemPaneSuggestionsEnabled -ErrorAction Stop).SystemPaneSuggestionsEnabled -eq 0 } catch { $false }"#,
            "privacy_activity_history" => r#"try { (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\System' -Name EnableActivityFeed -ErrorAction Stop).EnableActivityFeed -eq 0 } catch { $false }"#,
            "perf_game_mode" => r#"try { (Get-ItemProperty 'HKCU:\Software\Microsoft\GameBar' -Name AutoGameModeEnabled -ErrorAction Stop).AutoGameModeEnabled -eq 1 } catch { $false }"#,
            "perf_power_plan" => r#"(powercfg /getactivescheme) -match '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c|e9a42b02-d5df-448d-aa00-03f14749eb61'"#,
            "perf_background_apps" => r#"try { (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications' -Name GlobalUserDisabled -ErrorAction Stop).GlobalUserDisabled -eq 1 } catch { $false }"#,
            "ui_show_extensions" => r#"try { (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name HideFileExt -ErrorAction Stop).HideFileExt -eq 0 } catch { $false }"#,
            "ui_disable_bing_search" => r#"try { (Get-ItemProperty 'HKCU:\Software\Policies\Microsoft\Windows\Explorer' -Name DisableSearchBoxSuggestions -ErrorAction Stop).DisableSearchBoxSuggestions -eq 1 } catch { $false }"#,
            "ui_classic_context_menu" => r#"Test-Path 'HKCU:\Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32'"#,
            _ => return Err(format!("Unknown tweak id: {tweak_id}")),
        };
        let out = Self::ps_command(script)?;
        Ok(out.trim().eq_ignore_ascii_case("true"))
    }

    fn set_tweak_state(&self, tweak_id: &str, applied: bool) -> Result<bool, String> {
        let needs_admin = matches!(
            tweak_id,
            "privacy_telemetry" | "privacy_activity_history" | "perf_power_plan"
        );
        if needs_admin && !self.is_elevated() {
            return Err("Administrator privileges (UAC) are required for this system tweak.".to_string());
        }
        let previous = self.get_tweak_state(tweak_id).unwrap_or(false);
        let script = match tweak_id {
            "privacy_telemetry" => {
                let v = if applied { 0 } else { 1 };
                format!(r#"New-Item -Path 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DataCollection' -Force | Out-Null; Set-ItemProperty -Path 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DataCollection' -Name AllowTelemetry -Type DWord -Value {v} -Force"#)
            }
            "privacy_ad_id" => {
                let v = if applied { 0 } else { 1 };
                format!(r#"New-Item -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo' -Force | Out-Null; Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo' -Name Enabled -Type DWord -Value {v} -Force"#)
            }
            "privacy_start_suggestions" => {
                let v = if applied { 0 } else { 1 };
                format!(r#"New-Item -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager' -Force | Out-Null; Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager' -Name SystemPaneSuggestionsEnabled -Type DWord -Value {v} -Force; Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager' -Name SubscribedContent-338388Enabled -Type DWord -Value {v} -Force"#)
            }
            "privacy_activity_history" => {
                let v = if applied { 0 } else { 1 };
                format!(r#"New-Item -Path 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\System' -Force | Out-Null; Set-ItemProperty -Path 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\System' -Name EnableActivityFeed -Type DWord -Value {v} -Force; Set-ItemProperty -Path 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\System' -Name PublishUserActivities -Type DWord -Value {v} -Force"#)
            }
            "perf_game_mode" => {
                let v = if applied { 1 } else { 0 };
                format!(r#"New-Item -Path 'HKCU:\Software\Microsoft\GameBar' -Force | Out-Null; Set-ItemProperty -Path 'HKCU:\Software\Microsoft\GameBar' -Name AutoGameModeEnabled -Type DWord -Value {v} -Force"#)
            }
            "perf_power_plan" => {
                let guid = if applied {
                    "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"
                } else {
                    "381b4222-f694-41f0-9685-ff5bb260df2e"
                };
                format!("powercfg /setactive {guid}")
            }
            "perf_background_apps" => {
                let v = if applied { 1 } else { 0 };
                format!(r#"New-Item -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications' -Force | Out-Null; Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications' -Name GlobalUserDisabled -Type DWord -Value {v} -Force"#)
            }
            "ui_show_extensions" => {
                let v = if applied { 0 } else { 1 };
                format!(r#"Set-ItemProperty -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -Name HideFileExt -Type DWord -Value {v} -Force"#)
            }
            "ui_disable_bing_search" => {
                let v = if applied { 1 } else { 0 };
                format!(r#"New-Item -Path 'HKCU:\Software\Policies\Microsoft\Windows\Explorer' -Force | Out-Null; Set-ItemProperty -Path 'HKCU:\Software\Policies\Microsoft\Windows\Explorer' -Name DisableSearchBoxSuggestions -Type DWord -Value {v} -Force"#)
            }
            "ui_classic_context_menu" => {
                if applied {
                    r#"New-Item -Path 'HKCU:\Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32' -Force | Out-Null; Set-ItemProperty -Path 'HKCU:\Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32' -Name '(Default)' -Value '' -Force"#.to_string()
                } else {
                    r#"Remove-Item -Path 'HKCU:\Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}' -Recurse -Force -ErrorAction SilentlyContinue"#.to_string()
                }
            }
            _ => return Err(format!("Unknown tweak id: {tweak_id}")),
        };
        Self::ps_command(&script)?;
        Ok(previous)
    }

    fn query_service_state(&self, service_name: &str) -> Result<(ServiceStartType, bool), String> {
        if !Self::is_valid_service_name(service_name) {
            return Err("Invalid service name.".to_string());
        }
        let script = r#"
$svc = Get-CimInstance Win32_Service -ErrorAction Stop | Where-Object { $_.Name -eq $env:WS_SVC_NAME } | Select-Object -First 1
if (-not $svc) { throw 'Service not found' }
[PSCustomObject]@{ startMode = $svc.StartMode; running = ($svc.State -eq 'Running') } | ConvertTo-Json -Compress
"#;
        let out = Self::ps_command_with_env(script, &[("WS_SVC_NAME", service_name)])?;
        let v: serde_json::Value =
            serde_json::from_str(&out).map_err(|e| format!("Failed to parse service JSON: {e}"))?;
        let start = match v.get("startMode").and_then(|x| x.as_str()).unwrap_or("") {
            "Auto" => ServiceStartType::Automatic,
            "Disabled" => ServiceStartType::Disabled,
            _ => ServiceStartType::Manual,
        };
        let running = v.get("running").and_then(|x| x.as_bool()).unwrap_or(false);
        Ok((start, running))
    }

    fn set_service_start_type(
        &self,
        service_name: &str,
        start_type: ServiceStartType,
    ) -> Result<ServiceStartType, String> {
        if !self.is_elevated() {
            return Err("Administrator privileges (UAC) are required to change service startup types.".to_string());
        }
        if !Self::is_valid_service_name(service_name) {
            return Err("Invalid service name.".to_string());
        }
        let (previous, _) = self.query_service_state(service_name)?;
        let mode = match start_type {
            ServiceStartType::Automatic => "Automatic",
            ServiceStartType::Manual => "Manual",
            ServiceStartType::Disabled => "Disabled",
        };
        let script = "Set-Service -Name $env:WS_SVC_NAME -StartupType $env:WS_SVC_MODE -ErrorAction Stop";
        Self::ps_command_with_env(
            script,
            &[("WS_SVC_NAME", service_name), ("WS_SVC_MODE", mode)],
        )?;
        Ok(previous)
    }

    fn get_dns_preset(&self) -> Result<DnsPreset, String> {
        let script = r#"
$nic = Get-NetAdapter -Physical -ErrorAction SilentlyContinue | Where-Object { $_.Status -eq 'Up' } | Select-Object -First 1
if (-not $nic) { 'dhcp'; return }
$dns = (Get-DnsClientServerAddress -InterfaceIndex $nic.ifIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue).ServerAddresses
if (-not $dns -or $dns.Count -eq 0) { 'dhcp' }
elseif ($dns -contains '1.1.1.1') { 'cloudflare' }
elseif ($dns -contains '9.9.9.9') { 'quad9' }
elseif ($dns -contains '8.8.8.8') { 'google' }
else { 'dhcp' }
"#;
        let out = Self::ps_command(script)?;
        Ok(match out.trim().to_lowercase().as_str() {
            "cloudflare" => DnsPreset::Cloudflare,
            "quad9" => DnsPreset::Quad9,
            "google" => DnsPreset::Google,
            _ => DnsPreset::Dhcp,
        })
    }

    fn set_dns_preset(&self, preset: DnsPreset) -> Result<DnsPreset, String> {
        if !self.is_elevated() {
            return Err("Administrator privileges (UAC) are required to change DNS settings.".to_string());
        }
        let previous = self.get_dns_preset().unwrap_or(DnsPreset::Dhcp);
        let script = match preset {
            DnsPreset::Dhcp => r#"Get-NetAdapter -Physical | Where-Object { $_.Status -eq 'Up' } | ForEach-Object { Set-DnsClientServerAddress -InterfaceIndex $_.ifIndex -ResetServerAddresses -ErrorAction Stop }"#.to_string(),
            DnsPreset::Cloudflare => r#"Get-NetAdapter -Physical | Where-Object { $_.Status -eq 'Up' } | ForEach-Object { Set-DnsClientServerAddress -InterfaceIndex $_.ifIndex -ServerAddresses @('1.1.1.1','1.0.0.1') -ErrorAction Stop }"#.to_string(),
            DnsPreset::Quad9 => r#"Get-NetAdapter -Physical | Where-Object { $_.Status -eq 'Up' } | ForEach-Object { Set-DnsClientServerAddress -InterfaceIndex $_.ifIndex -ServerAddresses @('9.9.9.9','149.112.112.112') -ErrorAction Stop }"#.to_string(),
            DnsPreset::Google => r#"Get-NetAdapter -Physical | Where-Object { $_.Status -eq 'Up' } | ForEach-Object { Set-DnsClientServerAddress -InterfaceIndex $_.ifIndex -ServerAddresses @('8.8.8.8','8.8.4.4') -ErrorAction Stop }"#.to_string(),
        };
        Self::ps_command(&script)?;
        let _ = self.flush_dns();
        Ok(previous)
    }

    fn flush_dns(&self) -> Result<String, String> {
        let exe = Self::ipconfig_exe()?;
        let output = Command::new(exe)
            .arg("/flushdns")
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to run ipconfig: {e}"))?;
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !output.status.success() {
            return Err(if text.is_empty() {
                "ipconfig /flushdns failed".to_string()
            } else {
                text
            });
        }
        Ok(text)
    }

    fn list_appx_packages(&self) -> Result<Vec<AppxPackageItem>, String> {
        let script = r#"
$pkgs = Get-AppxPackage | Where-Object { -not $_.IsFramework -and -not $_.NonRemovable } | Sort-Object Name | Select-Object Name, PackageFullName, Publisher, Version
if ($null -eq $pkgs) { '[]' } else { ConvertTo-Json -InputObject @($pkgs) -Compress }
"#;
        let out = Self::ps_command(script)?;
        let parsed = parse_ps_json_array(&out, "AppX")?;
        let mut items = Vec::new();
        for v in parsed {
            let pkg_name = v.get("Name").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let lower = pkg_name.to_lowercase();
            let category = if lower.contains("clipchamp")
                || lower.contains("solitaire")
                || lower.contains("bingnews")
                || lower.contains("bingweather")
                || lower.contains("copilot")
                || lower.contains("zune")
                || lower.contains("gethelp")
                || lower.contains("getstarted")
            {
                AppxCategory::Bloatware
            } else {
                AppxCategory::Optional
            };
            let display = pkg_name
                .split('.')
                .next_back()
                .unwrap_or(&pkg_name)
                .to_string();
            items.push(AppxPackageItem {
                package_name: pkg_name,
                package_full_name: v
                    .get("PackageFullName")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                display_name: display,
                publisher: v
                    .get("Publisher")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                version: v
                    .get("Version")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                category,
                protected: false,
                description_hu: "Telepített UWP / Microsoft Store csomag.".to_string(),
                description_en: "Installed UWP / Microsoft Store package.".to_string(),
            });
        }
        Ok(items)
    }

    fn remove_appx_package(&self, package_name: &str) -> Result<(), String> {
        if !Self::is_valid_appx_name(package_name) {
            return Err("Invalid AppX package name.".to_string());
        }
        let script = "$pkgs = Get-AppxPackage -ErrorAction Stop | Where-Object { $_.Name -eq $env:WS_PKG_NAME }; if (-not $pkgs) { throw 'Package not found' }; $pkgs | Remove-AppxPackage -ErrorAction Stop";
        Self::ps_command_with_env(script, &[("WS_PKG_NAME", package_name)])?;
        Ok(())
    }

    fn list_winget_upgrades(&self) -> Result<Vec<WingetUpgradeItem>, String> {
        let exe = Self::winget_exe()?;
        let output = Command::new(exe)
            .args([
                "upgrade",
                "--accept-source-agreements",
                "--disable-interactivity",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("winget is not available: {e}"))?;
        let text = String::from_utf8_lossy(&output.stdout);
        let lines: Vec<&str> = text.lines().collect();

        // Find the header separator line (e.g. "--------")
        let sep_idx = match lines.iter().position(|l| l.trim().starts_with("---") && l.trim().len() >= 10) {
            Some(i) if i > 0 => i,
            _ => return Ok(Vec::new()),
        };

        let header = lines[sep_idx - 1];
        let id_col = header.find("Id").map(|b| header[..b].chars().count()).unwrap_or(0);
        let ver_col = header.find("Version").map(|b| header[..b].chars().count()).unwrap_or(0);
        let avail_col = header.find("Available").map(|b| header[..b].chars().count()).unwrap_or(0);
        let header_chars = header.chars().count();
        let src_col = header
            .find("Source")
            .map(|b| header[..b].chars().count())
            .unwrap_or(header_chars);
        if id_col == 0 || ver_col <= id_col || avail_col <= ver_col {
            return Ok(Vec::new());
        }

        let mut items = Vec::new();
        for line in &lines[sep_idx + 1..] {
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with("The following packages")
                || trimmed.ends_with("upgrades available.")
            {
                break;
            }
            let chars: Vec<char> = line.chars().collect();
            if chars.len() < avail_col {
                continue;
            }
            let slice = |start: usize, end: usize| -> String {
                let s = start.min(chars.len());
                let e = end.min(chars.len());
                if s >= e {
                    String::new()
                } else {
                    chars[s..e].iter().collect::<String>().trim().to_string()
                }
            };
            let name = slice(0, id_col);
            let id = slice(id_col, ver_col);
            let installed_version = slice(ver_col, avail_col);
            let available_version = slice(avail_col, src_col);
            let source = if src_col < chars.len() {
                slice(src_col, chars.len())
            } else {
                "winget".to_string()
            };
            if !id.is_empty() && !available_version.is_empty() {
                items.push(WingetUpgradeItem {
                    id,
                    name,
                    installed_version,
                    available_version,
                    source,
                });
            }
        }
        Ok(items)
    }

    fn upgrade_winget_package(&self, package_id: &str, interactive: bool) -> Result<String, String> {
        if !Self::is_valid_winget_id(package_id) {
            return Err("Invalid winget package identifier.".to_string());
        }
        let exe = Self::winget_exe()?;
        let mut cmd = Command::new(exe);
        cmd.args([
            "upgrade",
            "--id",
            package_id,
            "--exact",
            "--accept-package-agreements",
            "--accept-source-agreements",
        ]);
        if interactive {
            cmd.arg("--interactive");
        } else {
            cmd.args(["--silent", "--disable-interactivity"]);
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let output = cmd
            .output()
            .map_err(|e| format!("Failed to run winget: {e}"))?;
        let clean_out = crate::sanitize_winget_output(&String::from_utf8_lossy(&output.stdout));
        if !output.status.success() {
            let clean_err = crate::sanitize_winget_output(&String::from_utf8_lossy(&output.stderr));
            let msg = if !clean_err.is_empty() && !clean_out.is_empty() {
                format!("{clean_out} | {clean_err}")
            } else if !clean_err.is_empty() {
                clean_err
            } else if !clean_out.is_empty() {
                clean_out
            } else {
                format!(
                    "winget exited with status {}",
                    output.status.code().unwrap_or(-1)
                )
            };
            return Err(msg);
        }
        Ok(clean_out)
    }

    fn list_drivers(&self) -> Result<Vec<DriverItem>, String> {
        let script = r#"
$errMap = @{}
Get-CimInstance Win32_PnPEntity -ErrorAction SilentlyContinue | ForEach-Object {
  if ($_.DeviceID) { $errMap[$_.DeviceID] = [int]$_.ConfigManagerErrorCode }
}
$items = Get-CimInstance Win32_PnPSignedDriver -ErrorAction Stop | Where-Object { $_.DeviceName -and $_.DeviceID } | ForEach-Object {
  $d = if ($_.DriverDate) { $_.DriverDate.ToString('yyyy-MM-dd') } else { '' }
  $code = if ($errMap.ContainsKey($_.DeviceID)) { $errMap[$_.DeviceID] } else { 0 }
  [PSCustomObject]@{
    id = $_.DeviceID
    deviceName = $_.DeviceName
    deviceClass = [string]$_.DeviceClass
    manufacturer = [string]$_.Manufacturer
    driverVersion = [string]$_.DriverVersion
    driverDate = $d
    infName = [string]$_.InfName
    hardwareId = [string]$_.HardWareID
    isSigned = [bool]$_.IsSigned
    signer = if ($_.Signer) { [string]$_.Signer } else { $null }
    problemCode = $code
  }
}
if ($null -eq $items) { '[]' } else { ConvertTo-Json -InputObject @($items) -Compress -Depth 2 }
"#;
        let out = Self::ps_command(script)?;
        let parsed = parse_ps_json_array(&out, "driver inventory")?;
        let mut drivers = Vec::new();
        for v in parsed {
            let problem_code = v.get("problemCode").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            let is_signed = v.get("isSigned").and_then(|x| x.as_bool()).unwrap_or(false);
            let status = if problem_code != 0 {
                DriverHealthStatus::Error
            } else if !is_signed {
                DriverHealthStatus::Warning
            } else {
                DriverHealthStatus::Healthy
            };
            drivers.push(DriverItem {
                id: v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                device_name: v.get("deviceName").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                class: Self::map_driver_class(v.get("deviceClass").and_then(|x| x.as_str()).unwrap_or("")),
                manufacturer: v.get("manufacturer").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                driver_version: v.get("driverVersion").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                driver_date: v.get("driverDate").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                inf_name: v.get("infName").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                hardware_id: v.get("hardwareId").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                is_signed,
                signer: v.get("signer").and_then(|x| x.as_str()).map(|s| s.to_string()),
                status,
                problem_code,
                age_days: 0,
                troubleshooting: None,
            });
        }
        Ok(drivers)
    }

    fn check_wua_driver_updates(&self) -> Result<Vec<DriverUpdateItem>, String> {
        let script = r#"
$session = New-Object -ComObject Microsoft.Update.Session
$searcher = $session.CreateUpdateSearcher()
$res = $searcher.Search("IsInstalled=0 and Type='Driver' and IsHidden=0")
$items = @()
foreach ($u in $res.Updates) {
  $rel = if ($u.DriverVerDate) { $u.DriverVerDate.ToString('yyyy-MM-dd') } else { $null }
  $items += [PSCustomObject]@{
    updateId = $u.Identity.UpdateID
    title = $u.Title
    deviceName = if ($u.DriverModel) { $u.DriverModel } else { $u.Title }
    driverClass = [string]$u.DriverClass
    releaseDate = $rel
    sizeBytes = [int64]$u.MaxDownloadSize
  }
}
if ($items.Count -eq 0) { '[]' } else { ConvertTo-Json -InputObject @($items) -Compress -Depth 2 }
"#;
        let out = Self::ps_command(script)?;
        let parsed = parse_ps_json_array(&out, "WUA updates")?;
        let mut updates = Vec::new();
        for v in parsed {
            let release_date = v
                .get("releaseDate")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string());
            updates.push(DriverUpdateItem {
                update_id: v.get("updateId").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                title: v.get("title").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                device_name: v.get("deviceName").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                class: Self::map_driver_class(v.get("driverClass").and_then(|x| x.as_str()).unwrap_or("")),
                current_version: None,
                available_version: release_date.clone().unwrap_or_else(|| "WHQL".to_string()),
                release_date,
                size_bytes: v.get("sizeBytes").and_then(|x| x.as_u64()).unwrap_or(0),
                source: DriverUpdateSource::WindowsUpdate,
                is_whql: true,
                can_auto_install: true,
                vendor_url: None,
            });
        }
        Ok(updates)
    }

    fn install_wua_driver_updates(
        &self,
        update_ids: &[String],
    ) -> Result<DriverInstallResult, String> {
        if !self.is_elevated() {
            return Err("Administrator privileges (UAC) are required to install driver updates.".to_string());
        }
        if update_ids.is_empty() || update_ids.len() > 50 {
            return Err("Invalid number of driver updates selected.".to_string());
        }
        for id in update_ids {
            if !Self::is_guid(id.trim()) {
                return Err("Invalid Windows Update driver identifier.".to_string());
            }
        }
        let joined_ids = update_ids
            .iter()
            .map(|id| id.trim())
            .collect::<Vec<_>>()
            .join(",");
        let script = r#"
$targetIds = $env:WS_UPDATE_IDS -split ','
$session = New-Object -ComObject Microsoft.Update.Session
$searcher = $session.CreateUpdateSearcher()
$res = $searcher.Search("IsInstalled=0 and Type='Driver' and IsHidden=0")
$toInstall = New-Object -ComObject Microsoft.Update.UpdateColl
foreach ($u in $res.Updates) {
  if ($targetIds -contains $u.Identity.UpdateID) {
    if (-not $u.EulaAccepted) { $u.AcceptEula() }
    [void]$toInstall.Add($u)
  }
}
if ($toInstall.Count -eq 0) {
  [PSCustomObject]@{ installed = @(); failed = @('No matching updates found'); reboot = $false } | ConvertTo-Json -Compress
  return
}
$dl = $session.CreateUpdateDownloader()
$dl.Updates = $toInstall
[void]$dl.Download()
$inst = $session.CreateUpdateInstaller()
$inst.Updates = $toInstall
$r = $inst.Install()
$ok = @()
$bad = @()
for ($i = 0; $i -lt $toInstall.Count; $i++) {
  $uid = $toInstall.Item($i).Identity.UpdateID
  if ($r.GetUpdateResult($i).ResultCode -eq 2) { $ok += $uid } else { $bad += $uid }
}
[PSCustomObject]@{ installed = $ok; failed = $bad; reboot = [bool]$r.RebootRequired } | ConvertTo-Json -Compress
"#;
        let out = Self::ps_command_with_env(script, &[("WS_UPDATE_IDS", &joined_ids)])?;
        let v: serde_json::Value = serde_json::from_str(&out)
            .map_err(|e| format!("Failed to parse WUA install result: {e}"))?;
        let installed_ids = json_string_list(&v, "installed");
        let failed = json_string_list(&v, "failed");
        let reboot_required = v.get("reboot").and_then(|x| x.as_bool()).unwrap_or(false);
        Ok(DriverInstallResult {
            installed_ids,
            failed,
            reboot_required,
            backup_path: None,
            output: out,
        })
    }

    fn export_drivers(&self, target_dir: &Path) -> Result<(usize, u64), String> {
        if !self.is_elevated() {
            return Err("Administrator privileges (UAC) are required to export drivers with pnputil.".to_string());
        }
        let exe = Self::pnputil_exe()?;
        let target_str = target_dir.to_string_lossy().to_string();
        let output = Command::new(exe)
            .args(["/export-driver", "*", &target_str])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to launch pnputil: {e}"))?;
        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let out = String::from_utf8_lossy(&output.stdout).trim().to_string();
            return Err(if err.is_empty() { out } else { err });
        }

        let mut inf_count = 0usize;
        let mut total_bytes = 0u64;
        for entry in WalkDir::new(target_dir)
            .follow_links(false)
            .follow_root_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            if entry.file_type().is_file() {
                total_bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
                if entry
                    .path()
                    .extension()
                    .map(|x| x.eq_ignore_ascii_case("inf"))
                    .unwrap_or(false)
                {
                    inf_count += 1;
                }
            }
        }
        Ok((inf_count, total_bytes))
    }

    fn restore_drivers_from_dir(&self, source_dir: &Path) -> Result<String, String> {
        if !self.is_elevated() {
            return Err("Administrator privileges (UAC) are required to restore drivers with pnputil.".to_string());
        }
        let exe = Self::pnputil_exe()?;
        let pattern = format!("{}\\*.inf", source_dir.to_string_lossy());
        let output = Command::new(exe)
            .args(["/add-driver", &pattern, "/subdirs", "/install"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to launch pnputil: {e}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if stderr.is_empty() { stdout } else { stderr });
        }
        Ok(stdout)
    }

    fn scan_pnp_devices(&self) -> Result<String, String> {
        if !self.is_elevated() {
            return Err("Administrator privileges (UAC) are required to rescan hardware devices.".to_string());
        }
        let exe = Self::pnputil_exe()?;
        let output = Command::new(exe)
            .args(["/scan-devices"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to launch pnputil: {e}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if stderr.is_empty() { stdout } else { stderr });
        }
        Ok(stdout)
    }

    fn repair_driver_device(
        &self,
        device_id: &str,
        action: DriverRepairAction,
    ) -> Result<String, String> {
        if !self.is_elevated() {
            return Err("Administrator privileges (UAC) are required to repair hardware devices.".to_string());
        }
        let clean = device_id.trim();
        if clean.is_empty()
            || clean.len() > 256
            || clean.starts_with('-')
            || clean.starts_with('/')
            || clean.chars().any(|c| c.is_control())
        {
            return Err("Invalid device instance identifier.".to_string());
        }
        let flag = match action {
            DriverRepairAction::Enable => "/enable-device",
            DriverRepairAction::Restart => "/restart-device",
        };
        let exe = Self::pnputil_exe()?;
        let output = Command::new(exe)
            .args([flag, clean])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to launch pnputil: {e}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if stderr.is_empty() { stdout } else { stderr });
        }
        Ok(stdout)
    }

    fn get_defender_status(&self) -> Result<DefenderStatus, String> {
        let script = r#"
$st = Get-MpComputerStatus -ErrorAction Stop
$pref = Get-MpPreference -ErrorAction Stop
[PSCustomObject]@{
  enabled = [bool]$st.AntivirusEnabled
  realtime = [bool]$st.RealTimeProtectionEnabled
  sigVer = [string]$st.AntivirusSignatureVersion
  sigDate = if ($st.AntivirusSignatureLastUpdated) { $st.AntivirusSignatureLastUpdated.ToString('o') } else { '' }
  exclPaths = @($pref.ExclusionPath | Where-Object { $_ })
  exclProcs = @($pref.ExclusionProcess | Where-Object { $_ })
  exclExts = @($pref.ExclusionExtension | Where-Object { $_ })
} | ConvertTo-Json -Compress -Depth 3
"#;
        let out = Self::ps_command(script)?;
        let v: serde_json::Value =
            serde_json::from_str(&out).map_err(|e| format!("Failed to parse Defender JSON: {e}"))?;
        Ok(DefenderStatus {
            enabled: v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false),
            realtime_protection: v.get("realtime").and_then(|x| x.as_bool()).unwrap_or(false),
            signature_version: v.get("sigVer").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            signature_updated_at: v.get("sigDate").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            exclusions_paths: json_string_list(&v, "exclPaths"),
            exclusions_processes: json_string_list(&v, "exclProcs"),
            exclusions_extensions: json_string_list(&v, "exclExts"),
            is_mock: false,
        })
    }

    fn run_defender_scan(
        &self,
        target_path: Option<&Path>,
    ) -> Result<(Vec<ThreatFinding>, String), String> {
        let exe = Self::find_mpcmdrun()
            .ok_or_else(|| "Windows Defender MpCmdRun.exe was not found.".to_string())?;
        let mut cmd = Command::new(exe);
        cmd.arg("-Scan");
        if let Some(p) = target_path {
            let raw = p.to_string_lossy();
            if raw.trim().is_empty()
                || raw.starts_with('-')
                || raw.starts_with(r"\\")
                || raw.starts_with("//")
                || raw.contains('\0')
            {
                return Err("Invalid Defender scan target path.".to_string());
            }
            let meta = std::fs::symlink_metadata(p)
                .map_err(|_| "Defender scan target does not exist.".to_string())?;
            if meta.file_type().is_symlink() {
                return Err("Symlinks are not permitted as Defender scan targets.".to_string());
            }
            let canon = std::fs::canonicalize(p)
                .map_err(|_| "Could not resolve Defender scan target path.".to_string())?;
            let canon_str = canon.to_string_lossy();
            let clean = canon_str.strip_prefix(r"\\?\").unwrap_or(&canon_str);
            if clean.starts_with('-') {
                return Err("Invalid Defender scan target path.".to_string());
            }
            cmd.args(["-ScanType", "3", "-File"]).arg(clean);
        } else {
            cmd.args(["-ScanType", "1"]);
        }
        let output = cmd
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("Failed to launch MpCmdRun.exe: {e}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let code = output.status.code().unwrap_or(-1);

        if code == 2 {
            let finding = ThreatFinding {
                id: format!("defender_{}", Utc::now().timestamp_millis()),
                title: "Windows Defender detected a threat".to_string(),
                description_hu: "A Microsoft Defender kártevőt észlelt a vizsgálat során. Nyisd meg a Windows Biztonság ablakot a részletekért.".to_string(),
                description_en: "Microsoft Defender reported a threat. Open Windows Security for remediation details.".to_string(),
                severity: ThreatSeverity::Critical,
                source: ThreatSource::Defender,
                file_path: target_path.map(|p| p.to_string_lossy().to_string()),
                sha256: None,
                rule_name: "MpCmdRun_ExitCode_2".to_string(),
                can_quarantine: target_path.map(|p| p.is_file()).unwrap_or(false),
            };
            return Ok((vec![finding], stdout));
        }
        if code != 0 {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if stderr.is_empty() { stdout } else { stderr });
        }
        Ok((
            Vec::new(),
            if stdout.is_empty() {
                "Windows Defender scan finished: no threats found.".to_string()
            } else {
                stdout
            },
        ))
    }

    fn run_persistence_audit(&self) -> Result<PersistenceAuditResult, String> {
        let script = r#"
$findings = @()
try {
  $pref = Get-MpPreference -ErrorAction Stop
  foreach ($ep in @($pref.ExclusionPath)) {
    if ($ep -and ($ep -match '(?i)^[a-z]:\\?$|temp|appdata|downloads|programdata')) {
      $findings += [PSCustomObject]@{ id = "excl_$ep"; category = 'defender'; severity = 'high'; titleHu = 'Kockázatos Defender kizárási útvonal'; titleEn = 'Risky Defender exclusion path'; detail = [string]$ep; location = 'Defender ExclusionPath' }
    }
  }
  foreach ($ee in @($pref.ExclusionExtension)) {
    if ($ee -and ($ee -match '(?i)^\.?(exe|ps1|bat|cmd|vbs|dll)$')) {
      $findings += [PSCustomObject]@{ id = "ext_$ee"; category = 'defender'; severity = 'high'; titleHu = 'Futtatható kiterjesztés kizárva a Defenderből'; titleEn = 'Executable extension excluded from Defender'; detail = [string]$ee; location = 'Defender ExclusionExtension' }
    }
  }
} catch {}
try {
  $hosts = "$env:WINDIR\System32\drivers\etc\hosts"
  if (Test-Path $hosts) {
    Get-Content $hosts -ErrorAction SilentlyContinue | Where-Object { $_ -notmatch '^\s*#' -and $_.Trim() -ne '' } | ForEach-Object {
      $line = $_.Trim()
      if ($line -notmatch '127\.0\.0\.1\s+localhost|::1\s+localhost') {
        $findings += [PSCustomObject]@{ id = "hosts_$($line.GetHashCode())"; category = 'hosts'; severity = 'medium'; titleHu = 'Egyedi bejegyzés a hosts fájlban'; titleEn = 'Custom entry in hosts file'; detail = $line; location = $hosts }
      }
    }
  }
} catch {}
try {
  $inet = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings' -ErrorAction SilentlyContinue
  if ($inet -and $inet.ProxyEnable -eq 1) {
    $findings += [PSCustomObject]@{ id = 'proxy_enabled'; category = 'proxy'; severity = 'medium'; titleHu = 'Aktív rendszerproxy észlelve'; titleEn = 'Active system proxy detected'; detail = [string]$inet.ProxyServer; location = 'HKCU Internet Settings' }
  }
} catch {}
foreach ($runPath in @('HKCU:\Software\Microsoft\Windows\CurrentVersion\Run', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Run')) {
  try {
    if (Test-Path $runPath) {
      (Get-ItemProperty $runPath).PSObject.Properties | Where-Object { $_.Name -notlike 'PS*' } | ForEach-Object {
        $cmd = [string]$_.Value
        if ($cmd -match '(?i)\\temp\\|\\appdata\\local\\temp\\') {
          $findings += [PSCustomObject]@{ id = "run_$($_.Name)"; category = 'startup'; severity = 'high'; titleHu = 'Temp mappából induló program'; titleEn = 'Startup entry executing from Temp'; detail = "$($_.Name): $cmd"; location = $runPath }
        }
      }
    }
  } catch {}
}
if ($findings.Count -eq 0) { '[]' } else { ConvertTo-Json -InputObject @($findings) -Compress -Depth 3 }
"#;
        let out = Self::ps_command(script)?;
        let parsed = parse_ps_json_array(&out, "audit")?;
        let items: Vec<PersistenceAuditItem> = parsed
            .into_iter()
            .map(|v| {
                let severity = match v.get("severity").and_then(|x| x.as_str()).unwrap_or("") {
                    "critical" => ThreatSeverity::Critical,
                    "high" => ThreatSeverity::High,
                    "medium" => ThreatSeverity::Medium,
                    _ => ThreatSeverity::Low,
                };
                PersistenceAuditItem {
                    id: v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    category: v.get("category").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    severity,
                    title_hu: v.get("titleHu").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    title_en: v.get("titleEn").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    detail: v.get("detail").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    location: v.get("location").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                }
            })
            .collect();
        Ok(PersistenceAuditResult {
            items,
            checked_areas: 4,
            audited_at: Utc::now().to_rfc3339(),
        })
    }

    fn list_installed_programs(&self) -> Result<Vec<InstalledProgram>, String> {
        let script = r#"
$roots = @(
  @{ prefix = 'hklm64'; path = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'; scope = 'machine' },
  @{ prefix = 'hklm32'; path = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*'; scope = 'machine' },
  @{ prefix = 'hkcu'; path = 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'; scope = 'user' }
)
$items = @()
foreach ($r in $roots) {
  if (Test-Path ($r.path -replace '\\\*$', '')) {
    Get-ItemProperty -Path $r.path -ErrorAction SilentlyContinue | ForEach-Object {
      if ($_.SystemComponent -eq 1) { return }
      if (-not $_.DisplayName -or -not $_.UninstallString) { return }
      $key = $_.PSChildName
      if (-not $key) { return }
      $sizeKb = 0
      try { $sizeKb = [int64]$_.EstimatedSize } catch {}
      $items += [PSCustomObject]@{
        id = "$($r.prefix):$key"
        displayName = [string]$_.DisplayName
        publisher = if ($_.Publisher) { [string]$_.Publisher } else { '' }
        version = if ($_.DisplayVersion) { [string]$_.DisplayVersion } else { '' }
        installDate = if ($_.InstallDate) { [string]$_.InstallDate } else { '' }
        estimatedSizeKb = [math]::Max(0, $sizeKb)
        installLocation = if ($_.InstallLocation) { [string]$_.InstallLocation } else { $null }
        scope = $r.scope
        hasQuietUninstall = [bool]($_.QuietUninstallString)
        requiresAdmin = ($r.scope -eq 'machine')
      }
    }
  }
}
if ($items.Count -eq 0) { '[]' } else { ConvertTo-Json -InputObject @($items) -Compress -Depth 2 }
"#;
        let out = Self::ps_command(script)?;
        let parsed = parse_ps_json_array(&out, "installed programs")?;
        let mut programs = Vec::new();
        for v in parsed {
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let display_name = v
                .get("displayName")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if id.is_empty() || display_name.is_empty() {
                continue;
            }
            let scope = if v.get("scope").and_then(|x| x.as_str()) == Some("user") {
                ProgramScope::User
            } else {
                ProgramScope::Machine
            };
            programs.push(InstalledProgram {
                id,
                display_name,
                publisher: v
                    .get("publisher")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                version: v
                    .get("version")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                install_date: v
                    .get("installDate")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                estimated_size_kb: v
                    .get("estimatedSizeKb")
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0),
                install_location: v
                    .get("installLocation")
                    .and_then(|x| x.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                scope,
                has_quiet_uninstall: v
                    .get("hasQuietUninstall")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false),
                requires_admin: v
                    .get("requiresAdmin")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(scope == ProgramScope::Machine),
            });
        }
        Ok(programs)
    }

    fn uninstall_program(&self, program_id: &str, quiet: bool) -> Result<String, String> {
        let (prefix, key) = program_id
            .split_once(':')
            .ok_or_else(|| "Invalid program identifier.".to_string())?;
        if key.is_empty()
            || key.len() > 256
            || key.contains('\\')
            || key.contains('/')
            || key.contains("..")
            || key.chars().any(|c| c.is_control())
        {
            return Err("Invalid program registry key.".to_string());
        }
        let (reg_base, requires_admin) = match prefix {
            "hklm64" => (r"HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", true),
            "hklm32" => (r"HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall", true),
            "hkcu" => (r"HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", false),
            _ => return Err("Unsupported program registry hive.".to_string()),
        };
        if requires_admin && !self.is_elevated() {
            return Err("Administrator privileges (UAC) are required to uninstall machine-wide programs.".to_string());
        }

        let reg_path = format!(r"{reg_base}\{key}");
        let script = r#"
$item = Get-ItemProperty -LiteralPath $env:WS_REG_PATH -ErrorAction Stop
$cmd = if ($env:WS_QUIET -eq '1' -and $item.QuietUninstallString) { [string]$item.QuietUninstallString } else { [string]$item.UninstallString }
if (-not $cmd) { throw 'UninstallString missing' }
Write-Output $cmd
"#;
        let raw_cmd = Self::ps_command_with_env(
            script,
            &[
                ("WS_REG_PATH", &reg_path),
                ("WS_QUIET", if quiet { "1" } else { "0" }),
            ],
        )?;
        let raw_trimmed = raw_cmd.trim();
        let (exe_str, args) = crate::parse_uninstall_command(raw_trimmed)?;
        let exe_base = exe_str
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&exe_str)
            .to_ascii_lowercase();

        // Safe direct msiexec handling for Windows Installer GUID entries
        if exe_base == "msiexec.exe" {
            let mut guid_opt: Option<String> = None;
            for (idx, tok) in args.iter().enumerate() {
                let tl = tok.to_ascii_lowercase();
                if matches!(tl.as_str(), "/x" | "/i" | "-x" | "-i") {
                    if let Some(next) = args.get(idx + 1) {
                        if next.len() == 38
                            && next.starts_with('{')
                            && next.ends_with('}')
                            && Self::is_guid(&next[1..37])
                        {
                            guid_opt = Some(next.clone());
                            break;
                        }
                    }
                } else if (tl.starts_with("/x{") || tl.starts_with("/i{")) && tok.len() == 40 {
                    let g = &tok[2..];
                    if g.ends_with('}') && Self::is_guid(&g[1..37]) {
                        guid_opt = Some(g.to_string());
                        break;
                    }
                }
            }
            let guid = guid_opt
                .ok_or_else(|| "Invalid or missing MSI product code in uninstall string.".to_string())?;
            let msiexec = Self::system32_exe("msiexec.exe")?;
            let mut cmd = Command::new(&msiexec);
            if let Some(dir) = msiexec.parent() {
                cmd.current_dir(dir);
            }
            cmd.args(["/x", &guid]);
            if quiet {
                cmd.arg("/qn");
                cmd.creation_flags(CREATE_NO_WINDOW);
            } else {
                cmd.arg("/qb");
            }
            cmd.stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            let status = cmd
                .status()
                .map_err(|e| format!("Failed to launch msiexec: {e}"))?;
            if !status.success() {
                let code = status.code().unwrap_or(-1);
                if matches!(code, 3010 | 1641) {
                    return Ok("WS_UNINST_REBOOT_REQUIRED".to_string());
                }
                return Err(format!("msiexec exited with status {code}"));
            }
            return Ok(format!("Uninstalled MSI package {guid}."));
        }

        if exe_str.starts_with(r"\\") || exe_str.starts_with("//") || exe_str.contains('\0') {
            return Err("Network and device paths are not permitted for uninstallers.".to_string());
        }
        let exe_path = PathBuf::from(&exe_str);
        if !exe_path.is_absolute() {
            return Err("Uninstaller path must be absolute.".to_string());
        }
        let meta = std::fs::symlink_metadata(&exe_path)
            .map_err(|_| "Uninstaller executable was not found on disk.".to_string())?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err("Uninstaller executable must be a regular file.".to_string());
        }
        let canon = std::fs::canonicalize(&exe_path)
            .map_err(|_| "Unable to resolve uninstaller executable path.".to_string())?;
        // Re-check canonical basename to defeat 8.3 short-name bypasses (e.g., POWERS~1.EXE)
        let canon_base = canon
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if crate::is_blocked_uninstaller_exe(&canon_base) {
            return Err("Refusing to invoke shell interpreter or LOLBin from uninstall string.".to_string());
        }
        if requires_admin {
            let lower_canon = canon.to_string_lossy().to_ascii_lowercase();
            if lower_canon.contains(r"\appdata\local\temp\") || lower_canon.contains(r"\downloads\") {
                return Err("Refusing to run HKLM uninstaller from a user-writable Temp or Downloads folder.".to_string());
            }
        }
        let mut cmd = Command::new(&canon);
        if let Some(dir) = canon.parent() {
            cmd.current_dir(dir);
        }
        cmd.args(&args);
        if quiet {
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let status = cmd
            .status()
            .map_err(|e| format!("Failed to launch uninstaller: {e}"))?;
        if !status.success() {
            let code = status.code().unwrap_or(-1);
            if matches!(code, 3010 | 1641) {
                return Ok("WS_UNINST_REBOOT_REQUIRED".to_string());
            }
            if matches!(code, 19 | 20) {
                // Chromium/Edge/Copilot uninstallers often return 19/20 even after removing the app.
                let still_exists = Self::ps_command_with_env(
                    "if (Test-Path -LiteralPath $env:WS_REG_PATH) { '1' } else { '0' }",
                    &[("WS_REG_PATH", &reg_path)],
                )
                .map(|s| s.trim() != "0")
                .unwrap_or(true);
                if !still_exists {
                    return Ok(format!("Uninstaller completed for {key} (status {code})."));
                }
            }
            return Err(format!("Uninstaller exited with status {code}"));
        }
        Ok(format!("Uninstaller completed for {key}."))
    }

    fn run_system_repair(&self, action: SystemRepairAction) -> Result<SystemRepairResult, String> {
        let cancel = AtomicBool::new(false);
        self.run_system_repair_cancellable(action, &cancel)
    }

    fn run_system_repair_cancellable(
        &self,
        action: SystemRepairAction,
        cancel: &AtomicBool,
    ) -> Result<SystemRepairResult, String> {
        if !self.is_elevated() {
            return Err("Administrator privileges (UAC) are required for Windows system repair tools.".to_string());
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED_ERR.to_string());
        }
        let start = std::time::Instant::now();
        let (success, reboot_required, raw_output) = match action {
            SystemRepairAction::SfcScannow => {
                let sfc = Self::system32_exe("sfc.exe")?;
                let (ok, out_b, err_b) = Self::run_cmd_cancellable(
                    &sfc,
                    &["/scannow"],
                    cancel,
                    std::time::Duration::from_secs(1140),
                )?;
                let stdout = crate::decode_windows_console_output(&out_b);
                let stderr = crate::decode_windows_console_output(&err_b);
                let combined = [stdout, stderr]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                (ok, false, combined)
            }
            SystemRepairAction::DismRestoreHealth => {
                let dism = Self::system32_exe("DISM.exe")?;
                let (ok, out_b, err_b) = Self::run_cmd_cancellable(
                    &dism,
                    &["/Online", "/Cleanup-Image", "/RestoreHealth"],
                    cancel,
                    std::time::Duration::from_secs(1140),
                )?;
                let stdout = crate::decode_windows_console_output(&out_b);
                let stderr = crate::decode_windows_console_output(&err_b);
                let combined = [stdout, stderr]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                (ok, false, combined)
            }
            SystemRepairAction::NetworkReset => {
                let netsh = Self::system32_exe("netsh.exe")?;
                let ipconfig = Self::ipconfig_exe()?;
                let mut logs = Vec::new();
                let mut all_ok = true;
                for (label, exe, args) in [
                    ("netsh winsock reset", &netsh, vec!["winsock", "reset"]),
                    ("netsh int ip reset", &netsh, vec!["int", "ip", "reset"]),
                    ("ipconfig /flushdns", &ipconfig, vec!["/flushdns"]),
                ] {
                    match Self::run_cmd_cancellable(
                        exe,
                        &args,
                        cancel,
                        std::time::Duration::from_secs(120),
                    ) {
                        Ok((ok, out_b, err_b)) => {
                            if !ok {
                                all_ok = false;
                            }
                            let txt = crate::decode_windows_console_output(&out_b);
                            let err_txt = crate::decode_windows_console_output(&err_b);
                            let body = if err_txt.is_empty() {
                                txt
                            } else if txt.is_empty() {
                                err_txt
                            } else {
                                format!("{txt}\n{err_txt}")
                            };
                            logs.push(format!("=== {label} ===\n{body}"));
                        }
                        Err(e) if e.starts_with("WS_CANCELLED") => return Err(e),
                        Err(e) => {
                            all_ok = false;
                            logs.push(format!("=== {label} ===\nError: {e}"));
                        }
                    }
                }
                (all_ok, true, logs.join("\n\n"))
            }
            SystemRepairAction::SsdTrim => {
                let script = r#"
$ssdDisks = @(Get-PhysicalDisk -ErrorAction SilentlyContinue | Where-Object { $_.MediaType -eq 'SSD' } | Select-Object -ExpandProperty DeviceId)
$vols = @(Get-Volume -ErrorAction Stop | Where-Object { $_.DriveLetter -and $_.DriveType -eq 'Fixed' })
$failed = $false
$lines = @()
foreach ($v in $vols) {
  if ($ssdDisks.Count -gt 0) {
    $part = Get-Partition -DriveLetter $v.DriveLetter -ErrorAction SilentlyContinue
    if ($part -and ($ssdDisks -notcontains [string]$part.DiskNumber)) {
      $lines += "$($v.DriveLetter): Skipped (non-SSD media)"
      continue
    }
  }
  try {
    $res = Optimize-Volume -DriveLetter $v.DriveLetter -ReTrim -Verbose -ErrorAction Stop 4>&1
    $msg = ($res | Out-String).Trim()
    $lines += "$($v.DriveLetter): $msg"
  } catch {
    $failed = $true
    $lines += "$($v.DriveLetter): ERROR $($_.Exception.Message)"
  }
}
if ($failed) { Write-Output "WS_TRIM_FAILED" }
$lines -join "`n"
"#;
                let ps_exe = Self::powershell_exe()?;
                let (ps_ok, out_b, err_b) = Self::run_cmd_cancellable(
                    &ps_exe,
                    &[
                        "-NoProfile",
                        "-NonInteractive",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-Command",
                        script,
                    ],
                    cancel,
                    std::time::Duration::from_secs(300),
                )?;
                if !ps_ok {
                    let stderr = crate::decode_windows_console_output(&err_b);
                    return Err(if stderr.is_empty() {
                        "PowerShell command failed".to_string()
                    } else {
                        stderr
                    });
                }
                let raw = String::from_utf8_lossy(&out_b).trim().to_string();
                let ok = !raw.contains("WS_TRIM_FAILED");
                let cleaned = crate::decode_windows_console_output(
                    raw.replace("WS_TRIM_FAILED", "").as_bytes(),
                );
                (ok, false, cleaned)
            }
        };

        let capped = if raw_output.chars().count() > 8000 {
            let skip = raw_output.chars().count() - 8000;
            format!("...{}", raw_output.chars().skip(skip).collect::<String>())
        } else {
            raw_output
        };

        Ok(SystemRepairResult {
            action,
            success,
            reboot_required,
            output: capped,
            duration_ms: start.elapsed().as_millis() as u64,
            completed_at: Utc::now().to_rfc3339(),
        })
    }
}
