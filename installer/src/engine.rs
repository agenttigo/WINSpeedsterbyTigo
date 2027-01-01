use serde::{Deserialize, Serialize};
#[cfg(any(windows, test))]
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallerMode {
    Clean,
    Upgrade,
    Repair,
    Downgrade,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallerState {
    pub target_version: String,
    pub installed_version: Option<String>,
    pub mode: InstallerMode,
    pub install_dir: String,
    pub can_uninstall: bool,
    pub helper_running: bool,
    pub payload_embedded: bool,
    pub is_windows: bool,
    pub is_mock_mode: bool,
    pub requires_elevation: bool,
    pub is_elevated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallerAction {
    Install,
    Upgrade,
    Repair,
    Downgrade,
    Uninstall,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallerProgressEvent {
    pub stage: String,
    pub message_hu: String,
    pub message_en: String,
    pub percent: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallerRunResult {
    pub success: bool,
    pub exit_code: i32,
    pub action: InstallerAction,
    pub cancelled: bool,
    pub message_hu: String,
    pub message_en: String,
}

#[cfg(windows)]
#[derive(Debug, Clone, Default)]
pub struct DetectedInstall {
    pub version: Option<String>,
    pub install_dir: Option<PathBuf>,
    pub uninstall_string: Option<String>,
}

pub const TARGET_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(all(windows, feature = "embed-payload"))]
const EMBEDDED_PAYLOAD: &[u8] = include_bytes!("../payload/nsis-setup.exe");
#[cfg(all(windows, feature = "embed-payload"))]
const EMBEDDED_SHA256: &str = include_str!("../payload/nsis-setup.sha256");

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn classify_install_mode(installed_version: Option<&str>, target_version: &str) -> InstallerMode {
    let Some(installed) = installed_version.map(str::trim).filter(|s| !s.is_empty()) else {
        return InstallerMode::Clean;
    };
    let target = target_version.trim();
    match (parse_semver(installed), parse_semver(target)) {
        (Some(cur), Some(tgt)) => {
            if tgt > cur {
                InstallerMode::Upgrade
            } else if tgt == cur {
                InstallerMode::Repair
            } else {
                InstallerMode::Downgrade
            }
        }
        _ => {
            if installed.eq_ignore_ascii_case(target) {
                InstallerMode::Repair
            } else {
                InstallerMode::Upgrade
            }
        }
    }
}

#[cfg(any(all(windows, feature = "embed-payload"), test))]
pub fn constant_time_eq_hex(a: &str, b: &str) -> bool {
    let ab = a.trim().as_bytes();
    let bb = b.trim().as_bytes();
    if ab.len() != 64 || bb.len() != 64 {
        return false;
    }
    let mut invalid = 0u8;
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        invalid |= (!x.is_ascii_hexdigit() as u8) | (!y.is_ascii_hexdigit() as u8);
        diff |= x.to_ascii_lowercase() ^ y.to_ascii_lowercase();
    }
    invalid == 0 && diff == 0
}

pub fn is_silent_arg<S: AsRef<std::ffi::OsStr>>(args: &[S]) -> bool {
    args.iter().skip(1).any(|arg| {
        let s = arg.as_ref().to_string_lossy();
        let trimmed = s.trim();
        trimmed.eq_ignore_ascii_case("/S")
            || trimmed.eq_ignore_ascii_case("--silent")
            || trimmed.eq_ignore_ascii_case("-s")
    })
}

pub fn is_allow_downgrade_arg<S: AsRef<std::ffi::OsStr>>(args: &[S]) -> bool {
    args.iter().skip(1).any(|arg| {
        arg.as_ref()
            .to_string_lossy()
            .trim()
            .eq_ignore_ascii_case("--allow-downgrade")
    })
}

#[cfg(any(windows, test))]
fn is_windows_absolute(raw: &str) -> bool {
    let b = raw.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

#[cfg(any(windows, test))]
fn normalize_win_path(raw: &str) -> String {
    raw.replace('/', "\\")
        .trim_end_matches(['\\', ' '])
        .to_ascii_lowercase()
}

#[cfg(any(windows, test))]
pub fn is_user_drop_directory(path: &Path) -> bool {
    let norm = format!("\\{}\\", normalize_win_path(&path.to_string_lossy()));
    norm.contains(r"\downloads\")
        || norm.contains(r"\temp\")
        || norm.contains(r"\appdata\local\temp\")
        || norm.contains(r"\windows\temp\")
}

#[cfg(any(windows, test))]
pub fn extract_install_dir_from_display_icon(raw: &str) -> Option<PathBuf> {
    extract_parent_if_exe(raw, "winspeedster.exe", true)
}

#[cfg(any(windows, test))]
fn extract_parent_if_exe(raw: &str, expected_exe: &str, strip_icon_index: bool) -> Option<PathBuf> {
    let mut trimmed = raw.trim();
    if strip_icon_index {
        if let Some((before_comma, after_comma)) = trimmed.rsplit_once(',') {
            let idx = after_comma.trim();
            if !idx.is_empty() && idx.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
                trimmed = before_comma.trim();
            }
        }
    }
    if trimmed.is_empty() || trimmed.len() > 4096 || trimmed.chars().any(|c| c.is_control()) {
        return None;
    }
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        trimmed = &trimmed[1..trimmed.len() - 1];
    }
    if trimmed.contains('"')
        || trimmed.is_empty()
        || trimmed.starts_with(r"\\")
        || trimmed.starts_with("//")
        || !is_windows_absolute(trimmed)
        || trimmed.split(['\\', '/']).any(|seg| seg == "..")
    {
        return None;
    }
    let normalized = trimmed.replace('/', "\\");
    let (parent_str, file_name) = normalized.rsplit_once('\\')?;
    if !file_name.eq_ignore_ascii_case(expected_exe) || parent_str.len() < 3 {
        return None;
    }
    let parent = PathBuf::from(parent_str);
    if is_user_drop_directory(&parent) {
        return None;
    }
    Some(parent)
}

#[cfg(any(windows, test))]
pub fn validate_uninstaller_path(raw: &str, install_dir: Option<&Path>) -> Result<PathBuf, String> {
    let mut trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 || trimmed.chars().any(|c| c.is_control()) {
        return Err("Invalid uninstaller path.".to_string());
    }
    // Strip wrapping double quotes only when both sides match, rejecting embedded quotes/args.
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        trimmed = &trimmed[1..trimmed.len() - 1];
    }
    if trimmed.contains('"') || trimmed.is_empty() {
        return Err("Uninstaller command must be a bare executable path.".to_string());
    }
    if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
        return Err("UNC and device paths are not permitted.".to_string());
    }
    if !(Path::new(trimmed).is_absolute() || is_windows_absolute(trimmed)) {
        return Err("Uninstaller path must be absolute.".to_string());
    }
    if trimmed.split(['\\', '/']).any(|seg| seg == "..") {
        return Err("Parent traversal is not permitted in uninstaller path.".to_string());
    }
    let path = PathBuf::from(trimmed);
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Parent traversal is not permitted in uninstaller path.".to_string());
    }
    let file_name = trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if file_name != "uninstall.exe" {
        return Err("Unexpected uninstaller binary name.".to_string());
    }
    let Some(dir) = install_dir else {
        return Err("InstallLocation is required to validate the uninstaller.".to_string());
    };
    if is_user_drop_directory(dir) {
        return Err("Refusing to execute uninstaller from a temporary or Downloads folder.".to_string());
    }
    let norm_dir = normalize_win_path(&dir.to_string_lossy());
    let expected = format!("{norm_dir}\\uninstall.exe");
    let actual = normalize_win_path(trimmed);
    if norm_dir.is_empty() || actual != expected {
        return Err("Uninstaller must reside directly inside the install directory.".to_string());
    }
    Ok(path)
}

#[cfg(windows)]
pub fn harden_process_dll_search() {
    use windows::Win32::System::LibraryLoader::{
        SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };
    unsafe {
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
}

#[cfg(not(windows))]
pub fn harden_process_dll_search() {}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ffi::OsStr;
    use std::fs::{self, OpenOptions};
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::process::Command;
    use std::ptr;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_CANCELLED, ERROR_MORE_DATA, HANDLE, MAX_PATH,
    };
    #[cfg(feature = "embed-payload")]
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    #[cfg(feature = "embed-payload")]
    use windows::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    #[cfg(feature = "embed-payload")]
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    #[cfg(feature = "embed-payload")]
    use windows::Win32::Storage::FileSystem::CreateDirectoryW;
    use windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
        HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY, REG_SAM_FLAGS, REG_SZ,
        REG_VALUE_TYPE,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetExitCodeProcess, OpenProcess, OpenProcessToken,
        QueryFullProcessImageNameW, WaitForSingleObject, INFINITE, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
        SHELLEXECUTEINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_DELETE: u32 = 0x0000_0004;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
    const WAIT_TIMEOUT_MS: u32 = 300_000;
    const WAIT_OBJECT_0: u32 = 0;

    #[cfg(feature = "embed-payload")]
    const MAX_PAYLOAD_BYTES: usize = 150 * 1024 * 1024;
    #[cfg(feature = "embed-payload")]
    const SDDL_REVISION_1: u32 = 1;

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    fn system32_dir() -> PathBuf {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        PathBuf::from(format!(r"{}\System32", root.trim_end_matches(['\\', '/'])))
    }

    #[cfg(feature = "embed-payload")]
    fn is_reparse_point(path: &Path) -> bool {
        match fs::symlink_metadata(path) {
            Ok(meta) => meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0,
            Err(_) => true,
        }
    }

    fn check_no_reparse_ancestors(path: &Path, require_leaf: bool) -> Result<(), String> {
        let mut current = PathBuf::new();
        let mut parts: Vec<PathBuf> = Vec::new();
        for comp in path.components() {
            current.push(comp);
            parts.push(current.clone());
        }
        for (idx, p) in parts.iter().enumerate() {
            if idx == 0 {
                continue;
            }
            match fs::symlink_metadata(p) {
                Ok(meta) => {
                    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                        return Err("Path contains a symlink or junction.".to_string());
                    }
                }
                Err(_) if !require_leaf && idx + 1 == parts.len() => continue,
                Err(_) if !require_leaf => return Ok(()),
                Err(_) => return Err("Path component could not be verified.".to_string()),
            }
        }
        Ok(())
    }

    pub fn is_current_process_elevated() -> bool {
        let mut token = HANDLE::default();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenElevation,
                Some(&mut elevation as *mut _ as *mut _),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut ret_len,
            )
        };
        unsafe {
            let _ = CloseHandle(token);
        }
        ok.is_ok() && elevation.TokenIsElevated != 0
    }

    fn read_reg_string(hkey: HKEY, name: &str) -> Option<String> {
        let wname = to_wide(name);
        let mut reg_type = REG_VALUE_TYPE(0);
        let mut buf_len: u32 = 0;
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(wname.as_ptr()),
                None,
                Some(&mut reg_type),
                None,
                Some(&mut buf_len),
            )
        };
        // Intentionally reject REG_EXPAND_SZ to prevent unexpanded environment variable injection.
        if status.is_err() || reg_type != REG_SZ || buf_len == 0 || buf_len > 8192 || buf_len % 2 != 0
        {
            return None;
        }
        let mut buf = vec![0u8; buf_len as usize];
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(wname.as_ptr()),
                None,
                Some(&mut reg_type),
                Some(buf.as_mut_ptr()),
                Some(&mut buf_len),
            )
        };
        if status.is_err() || reg_type != REG_SZ || buf_len % 2 != 0 {
            return None;
        }
        let used = (buf_len as usize).min(buf.len());
        let units: Vec<u16> = buf[..used]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
        let val = String::from_utf16_lossy(&units[..end]).trim().to_string();
        if val.is_empty() {
            None
        } else {
            Some(val)
        }
    }

    fn is_trusted_display_name(name: &str) -> bool {
        let lower = name.trim().to_ascii_lowercase();
        lower == "winspeedster" || lower == "winspeedster by tigo"
    }

    fn read_install_from_subkey(
        root: HKEY,
        subkey_path: &str,
        access: u32,
        is_hkcu: bool,
    ) -> Option<DetectedInstall> {
        let wpath = to_wide(subkey_path);
        let mut hkey = HKEY::default();
        let status = unsafe {
            RegOpenKeyExW(
                root,
                PCWSTR(wpath.as_ptr()),
                0,
                REG_SAM_FLAGS(access),
                &mut hkey,
            )
        };
        if status.is_err() {
            return None;
        }
        let version = read_reg_string(hkey, "DisplayVersion");
        let display_name = read_reg_string(hkey, "DisplayName");
        let publisher = read_reg_string(hkey, "Publisher");
        let install_loc = read_reg_string(hkey, "InstallLocation");
        let display_icon = read_reg_string(hkey, "DisplayIcon");
        let uninstall_string = read_reg_string(hkey, "UninstallString");
        unsafe {
            let _ = RegCloseKey(hkey);
        }

        // Verify DisplayName strictly; accept unset/"N/A" Publisher for upgrades from <= 1.0.1.
        if !display_name
            .as_deref()
            .map(is_trusted_display_name)
            .unwrap_or(false)
        {
            return None;
        }
        if let Some(pub_str) = publisher.as_deref() {
            let pl = pub_str.trim().to_ascii_lowercase();
            if !pl.is_empty()
                && pl != "n/a"
                && !(pl.contains("tigo") || pl.contains("winspeedster") || pl.contains("agenttigo"))
            {
                return None;
            }
        }
        let install_dir = install_loc
            .map(PathBuf::from)
            .filter(|p| !is_user_drop_directory(p))
            .or_else(|| {
                display_icon
                    .as_deref()
                    .and_then(extract_install_dir_from_display_icon)
            })
            .or_else(|| {
                // Only machine-wide HKLM entries may fall back to UninstallString parent.
                if is_hkcu {
                    None
                } else {
                    uninstall_string
                        .as_deref()
                        .and_then(|s| extract_parent_if_exe(s, "uninstall.exe", false))
                }
            })?;
        if is_hkcu && is_user_drop_directory(&install_dir) {
            return None;
        }
        if version.is_none() && uninstall_string.is_none() {
            return None;
        }
        Some(DetectedInstall {
            version,
            install_dir: Some(install_dir),
            uninstall_string,
        })
    }

    fn scan_uninstall_key(root: HKEY, access: u32, is_hkcu: bool) -> Option<DetectedInstall> {
        const BASE: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
        for candidate in ["WINSpeedster", "WINSpeedster by Tigo"] {
            let path = format!(r"{BASE}\{candidate}");
            if let Some(found) = read_install_from_subkey(root, &path, access, is_hkcu) {
                return Some(found);
            }
        }
        let wbase = to_wide(BASE);
        let mut parent = HKEY::default();
        let status = unsafe {
            RegOpenKeyExW(
                root,
                PCWSTR(wbase.as_ptr()),
                0,
                REG_SAM_FLAGS(access),
                &mut parent,
            )
        };
        if status.is_err() {
            return None;
        }
        let mut idx = 0u32;
        let mut matched: Option<DetectedInstall> = None;
        loop {
            let mut name_buf = vec![0u16; MAX_PATH as usize];
            let mut name_len = name_buf.len() as u32;
            let enum_res = unsafe {
                RegEnumKeyExW(
                    parent,
                    idx,
                    PWSTR(name_buf.as_mut_ptr()),
                    &mut name_len,
                    None,
                    PWSTR::null(),
                    None,
                    None,
                )
            };
            if enum_res == ERROR_MORE_DATA {
                idx += 1;
                continue;
            }
            if enum_res.is_err() {
                break;
            }
            idx += 1;
            let sub_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            if !sub_name.eq_ignore_ascii_case("winspeedster")
                && !sub_name.eq_ignore_ascii_case("winspeedster by tigo")
            {
                continue;
            }
            let full = format!(r"{BASE}\{sub_name}");
            if let Some(found) = read_install_from_subkey(root, &full, access, is_hkcu) {
                matched = Some(found);
                break;
            }
        }
        unsafe {
            let _ = RegCloseKey(parent);
        }
        matched
    }

    pub fn detect_install() -> DetectedInstall {
        // Strictly prefer machine-wide HKLM entries before falling back to HKCU.
        let views = [
            (HKEY_LOCAL_MACHINE, (KEY_READ | KEY_WOW64_64KEY).0, false),
            (HKEY_LOCAL_MACHINE, (KEY_READ | KEY_WOW64_32KEY).0, false),
            (HKEY_CURRENT_USER, (KEY_READ | KEY_WOW64_64KEY).0, true),
            (HKEY_CURRENT_USER, (KEY_READ | KEY_WOW64_32KEY).0, true),
        ];
        for (root, access, is_hkcu) in views {
            if let Some(found) = scan_uninstall_key(root, access, is_hkcu) {
                return found;
            }
        }
        DetectedInstall::default()
    }

    pub fn default_install_dir() -> String {
        let base = std::env::var("ProgramW6432")
            .or_else(|_| std::env::var("ProgramFiles"))
            .unwrap_or_else(|_| r"C:\Program Files".to_string());
        format!(r"{}\WINSpeedster", base.trim_end_matches(['\\', '/']))
    }

    fn process_image_is_ours(pid: u32, known_dir: Option<&Path>) -> bool {
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) };
        let Ok(handle) = handle else {
            // Higher-integrity ws-helper.exe cannot be opened from standard user: fail closed.
            return true;
        };
        if handle.is_invalid() {
            return true;
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe {
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
        };
        unsafe {
            let _ = CloseHandle(handle);
        }
        if ok.is_err() || len == 0 {
            return true;
        }
        let img = normalize_win_path(&String::from_utf16_lossy(&buf[..len as usize]));
        if let Some(dir) = known_dir {
            let expected = normalize_win_path(&dir.to_string_lossy());
            if !expected.is_empty() && img.starts_with(&expected) {
                return true;
            }
        }
        img.contains("winspeedster")
    }

    pub fn is_ws_helper_running() -> bool {
        let detected = detect_install();
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        let Ok(snap) = snap else {
            return false;
        };
        if snap.is_invalid() {
            return false;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut running = false;
        if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                if name.eq_ignore_ascii_case("ws-helper.exe")
                    && process_image_is_ours(entry.th32ProcessID, detected.install_dir.as_deref())
                {
                    running = true;
                    break;
                }
                if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                    break;
                }
            }
        }
        unsafe {
            let _ = CloseHandle(snap);
        }
        running
    }

    enum ExecOutcome {
        Exited(i32),
        Cancelled,
        TimedOut,
        Failed,
    }

    fn run_elevated_exe(
        exe_path: &Path,
        args: &str,
        silent_ui: bool,
        infinite_wait: bool,
    ) -> ExecOutcome {
        let verb = to_wide("runas");
        let file = to_wide(&exe_path.to_string_lossy());
        let params = to_wide(args);
        let work_dir = to_wide(&system32_dir().to_string_lossy());
        let mut f_mask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        if silent_ui {
            f_mask |= SEE_MASK_FLAG_NO_UI;
        }
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: f_mask,
            lpVerb: PCWSTR(verb.as_ptr()),
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: if args.is_empty() {
                PCWSTR(ptr::null())
            } else {
                PCWSTR(params.as_ptr())
            },
            // Explicitly pin lpDirectory to System32 to avoid CWD DLL hijacking.
            lpDirectory: PCWSTR(work_dir.as_ptr()),
            nShow: if args.eq_ignore_ascii_case("/S") {
                SW_HIDE.0
            } else {
                SW_SHOWNORMAL.0
            },
            ..Default::default()
        };
        if let Err(err) = unsafe { ShellExecuteExW(&mut info) } {
            return if err.code() == ERROR_CANCELLED.to_hresult() {
                ExecOutcome::Cancelled
            } else {
                ExecOutcome::Failed
            };
        }
        let proc_handle: HANDLE = info.hProcess;
        if proc_handle.is_invalid() {
            return ExecOutcome::Failed;
        }
        let timeout = if infinite_wait {
            INFINITE
        } else {
            WAIT_TIMEOUT_MS
        };
        let wait = unsafe { WaitForSingleObject(proc_handle, timeout) };
        let outcome = if wait.0 == WAIT_OBJECT_0 {
            let mut exit_code: u32 = 1;
            let _ = unsafe { GetExitCodeProcess(proc_handle, &mut exit_code) };
            ExecOutcome::Exited(exit_code as i32)
        } else {
            ExecOutcome::TimedOut
        };
        unsafe {
            let _ = CloseHandle(proc_handle);
        }
        outcome
    }

    #[cfg(feature = "embed-payload")]
    fn create_protected_dir(path: &Path) -> Result<(), String> {
        let sddl = to_wide("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;OW)");
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl.as_ptr()),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
        };
        if converted.is_err() {
            return Err("Could not prepare staging directory security descriptor.".to_string());
        }
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: false.into(),
        };
        let wpath = to_wide(&path.to_string_lossy());
        let created = unsafe { CreateDirectoryW(PCWSTR(wpath.as_ptr()), Some(&sa)) };
        unsafe {
            if !sd.0.is_null() {
                let _ = LocalFree(HLOCAL(sd.0));
            }
        }
        created.map_err(|_| "Could not create isolated staging directory.".to_string())
    }

    #[cfg(feature = "embed-payload")]
    fn sweep_stale_staging_dirs(base: &Path) {
        let Ok(entries) = fs::read_dir(base) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with("ws-setup-") {
                continue;
            }
            let p = entry.path();
            if is_reparse_point(&p) {
                continue;
            }
            let _ = fs::remove_dir_all(&p);
        }
    }

    #[cfg(feature = "embed-payload")]
    fn prepare_temp_dir() -> Result<PathBuf, String> {
        use directories::ProjectDirs;
        use uuid::Uuid;

        let base = ProjectDirs::from("io", "tigo", "WINSpeedster")
            .map(|d| d.cache_dir().to_path_buf())
            .unwrap_or_else(std::env::temp_dir);
        check_no_reparse_ancestors(&base, false)?;
        fs::create_dir_all(&base).map_err(|_| "Failed to prepare cache directory.".to_string())?;
        check_no_reparse_ancestors(&base, true)?;
        sweep_stale_staging_dirs(&base);

        let run_dir = base.join(format!("ws-setup-{}", Uuid::new_v4()));
        create_protected_dir(&run_dir)?;
        check_no_reparse_ancestors(&run_dir, true)?;
        Ok(run_dir)
    }

    #[cfg(feature = "embed-payload")]
    fn open_staged_readonly(path: &Path) -> std::io::Result<std::fs::File> {
        let mut last_err = None;
        for attempt in 0..3u32 {
            match OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
                .open(path)
            {
                Ok(f) => return Ok(f),
                Err(e) => {
                    let transient = matches!(e.raw_os_error(), Some(32) | Some(33));
                    last_err = Some(e);
                    if transient && attempt < 2 {
                        std::thread::sleep(std::time::Duration::from_millis(150));
                        continue;
                    }
                    break;
                }
            }
        }
        Err(last_err.unwrap_or_else(|| std::io::Error::other("Failed to reopen staged payload.")))
    }

    #[cfg(feature = "embed-payload")]
    pub fn run_embedded_payload<F: FnMut(InstallerProgressEvent)>(
        action: InstallerAction,
        silent_mode: bool,
        mut on_progress: F,
    ) -> InstallerRunResult {
        use sha2::{Digest, Sha256};
        use std::io::{Read, Write};

        if EMBEDDED_PAYLOAD.is_empty() || EMBEDDED_PAYLOAD.len() > MAX_PAYLOAD_BYTES {
            return InstallerRunResult {
                success: false,
                exit_code: 2,
                action,
                cancelled: false,
                message_hu: "A beágyazott telepítőcsomag sérült vagy érvénytelen méretű.".to_string(),
                message_en: "The embedded installer payload is empty or invalid.".to_string(),
            };
        }
        let expected_sha = EMBEDDED_SHA256.trim();
        if expected_sha.len() != 64 {
            return InstallerRunResult {
                success: false,
                exit_code: 2,
                action,
                cancelled: false,
                message_hu: "A beágyazott SHA-256 ellenőrzőösszeg érvénytelen.".to_string(),
                message_en: "The embedded SHA-256 checksum is invalid.".to_string(),
            };
        }

        on_progress(InstallerProgressEvent {
            stage: "extract".to_string(),
            message_hu: "Telepítőcsomag kicsomagolása...".to_string(),
            message_en: "Extracting installer payload...".to_string(),
            percent: 20,
        });

        let temp_dir = match prepare_temp_dir() {
            Ok(d) => d,
            Err(_) => {
                return InstallerRunResult {
                    success: false,
                    exit_code: 4,
                    action,
                    cancelled: false,
                    message_hu: "Nem sikerült biztonságos ideiglenes mappát létrehozni.".to_string(),
                    message_en: "Failed to prepare a safe staging directory.".to_string(),
                };
            }
        };
        let exe_path = temp_dir.join("winspeedster-setup-payload.exe");

        // Write exclusively, flush, and close the write handle before CreateProcessW/SEC_IMAGE mapping.
        let mut write_file = match OpenOptions::new()
            .create_new(true)
            .write(true)
            .share_mode(0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(&exe_path)
        {
            Ok(f) => f,
            Err(_) => {
                let _ = fs::remove_dir_all(&temp_dir);
                return InstallerRunResult {
                    success: false,
                    exit_code: 4,
                    action,
                    cancelled: false,
                    message_hu: "Nem sikerült létrehozni a telepítő csomagfájlját.".to_string(),
                    message_en: "Failed to create the staged payload file.".to_string(),
                };
            }
        };

        if write_file
            .write_all(EMBEDDED_PAYLOAD)
            .and_then(|_| write_file.flush())
            .is_err()
        {
            drop(write_file);
            let _ = fs::remove_dir_all(&temp_dir);
            return InstallerRunResult {
                success: false,
                exit_code: 4,
                action,
                cancelled: false,
                message_hu: "Nem sikerült kiírni a telepítőcsomagot.".to_string(),
                message_en: "Failed to write the staged payload file.".to_string(),
            };
        }
        drop(write_file);

        on_progress(InstallerProgressEvent {
            stage: "verify".to_string(),
            message_hu: "SHA-256 integritás ellenőrzése...".to_string(),
            message_en: "Verifying SHA-256 integrity...".to_string(),
            percent: 45,
        });

        // Reopen read-only with FILE_SHARE_READ so concurrent writes/deletes stay blocked without ERROR_SHARING_VIOLATION.
        let mut read_lock = match open_staged_readonly(&exe_path) {
            Ok(f) => f,
            Err(_) => {
                let _ = fs::remove_dir_all(&temp_dir);
                return InstallerRunResult {
                    success: false,
                    exit_code: 3,
                    action,
                    cancelled: false,
                    message_hu: "Nem sikerült olvasásra megnyitni a kicsomagolt telepítőt.".to_string(),
                    message_en: "Failed to reopen the staged payload read-only.".to_string(),
                };
            }
        };

        let mut hasher = Sha256::new();
        let mut buf = [0u8; 64 * 1024];
        loop {
            match read_lock.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => hasher.update(&buf[..n]),
                Err(_) => {
                    drop(read_lock);
                    let _ = fs::remove_dir_all(&temp_dir);
                    return InstallerRunResult {
                        success: false,
                        exit_code: 3,
                        action,
                        cancelled: false,
                        message_hu: "Olvasási hiba a SHA-256 ellenőrzés közben.".to_string(),
                        message_en: "Read error during SHA-256 verification.".to_string(),
                    };
                }
            }
        }
        let actual_sha = format!("{:x}", hasher.finalize());
        if !constant_time_eq_hex(&actual_sha, expected_sha) {
            drop(read_lock);
            let _ = fs::remove_dir_all(&temp_dir);
            return InstallerRunResult {
                success: false,
                exit_code: 3,
                action,
                cancelled: false,
                message_hu: "A SHA-256 ellenőrzés sikertelen. A telepítés biztonsági okból leállt.".to_string(),
                message_en: "SHA-256 verification failed. Setup stopped for safety.".to_string(),
            };
        }

        on_progress(InstallerProgressEvent {
            stage: "install".to_string(),
            message_hu: "Rendszergazdai jóváhagyás és telepítés folyamatban...".to_string(),
            message_en: "Waiting for administrator approval and installing...".to_string(),
            percent: 72,
        });

        // Keep `read_lock` open (read-only + FILE_SHARE_READ) so other processes cannot overwrite/delete it.
        let run_res = run_elevated_exe(&exe_path, "/S", silent_mode, false);
        let timed_out = matches!(run_res, ExecOutcome::TimedOut);
        drop(read_lock);
        if !timed_out {
            let _ = fs::remove_file(&exe_path);
            let _ = fs::remove_dir_all(&temp_dir);
        }

        match run_res {
            ExecOutcome::Exited(0) => {
                on_progress(InstallerProgressEvent {
                    stage: "done".to_string(),
                    message_hu: "Telepítés befejezve.".to_string(),
                    message_en: "Setup completed.".to_string(),
                    percent: 100,
                });
                InstallerRunResult {
                    success: true,
                    exit_code: 0,
                    action,
                    cancelled: false,
                    message_hu: "A WINSpeedster telepítése sikeresen befejeződött.".to_string(),
                    message_en: "WINSpeedster was installed successfully.".to_string(),
                }
            }
            ExecOutcome::Exited(code) => InstallerRunResult {
                success: false,
                exit_code: code,
                action,
                cancelled: false,
                message_hu: format!("A telepítő hibával lépett ki (kód: {code})."),
                message_en: format!("The installer exited with code {code}."),
            },
            ExecOutcome::Cancelled => InstallerRunResult {
                success: false,
                exit_code: 1223,
                action,
                cancelled: true,
                message_hu: "A rendszergazdai jóváhagyást (UAC) megszakítottad.".to_string(),
                message_en: "Administrator approval (UAC) was cancelled.".to_string(),
            },
            ExecOutcome::TimedOut => InstallerRunResult {
                success: false,
                exit_code: 1460,
                action,
                cancelled: false,
                message_hu: "A telepítő nem fejeződött be 5 percen belül.".to_string(),
                message_en: "Setup did not finish within 5 minutes.".to_string(),
            },
            ExecOutcome::Failed => InstallerRunResult {
                success: false,
                exit_code: 1,
                action,
                cancelled: false,
                message_hu: "Nem sikerült elindítani a telepítőt.".to_string(),
                message_en: "Failed to launch the installer payload.".to_string(),
            },
        }
    }

    #[cfg(not(feature = "embed-payload"))]
    pub fn run_embedded_payload<F: FnMut(InstallerProgressEvent)>(
        action: InstallerAction,
        _silent_mode: bool,
        _on_progress: F,
    ) -> InstallerRunResult {
        InstallerRunResult {
            success: false,
            exit_code: 2,
            action,
            cancelled: false,
            message_hu: "Ez a fejlesztői build nem tartalmaz beágyazott NSIS telepítőcsomagot.".to_string(),
            message_en: "This dev build does not include an embedded NSIS payload.".to_string(),
        }
    }

    pub fn run_uninstall<F: FnMut(InstallerProgressEvent)>(
        detected: &DetectedInstall,
        prompt_vault_delete: bool,
        mut on_progress: F,
    ) -> InstallerRunResult {
        let Some(raw) = detected.uninstall_string.as_deref() else {
            return InstallerRunResult {
                success: false,
                exit_code: 1,
                action: InstallerAction::Uninstall,
                cancelled: false,
                message_hu: "Nem található érvényes eltávolító bejegyzés.".to_string(),
                message_en: "No valid uninstall entry was found.".to_string(),
            };
        };
        let path = match validate_uninstaller_path(raw, detected.install_dir.as_deref()) {
            Ok(p) => p,
            Err(_) => {
                return InstallerRunResult {
                    success: false,
                    exit_code: 1,
                    action: InstallerAction::Uninstall,
                    cancelled: false,
                    message_hu: "Biztonsági ellenőrzés elutasította az eltávolító útvonalát.".to_string(),
                    message_en: "Security check rejected the uninstaller path.".to_string(),
                };
            }
        };
        if check_no_reparse_ancestors(&path, true).is_err() || !path.is_file() {
            return InstallerRunResult {
                success: false,
                exit_code: 1,
                action: InstallerAction::Uninstall,
                cancelled: false,
                message_hu: "Az eltávolító fájl hiányzik vagy nem biztonságos.".to_string(),
                message_en: "Uninstaller binary is missing or unsafe.".to_string(),
            };
        }

        // Keep a read-only handle allowing read+delete so NSIS can self-delete uninstall.exe while blocking writes.
        let lock_handle = match OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(&path)
        {
            Ok(f) => f,
            Err(_) => {
                return InstallerRunResult {
                    success: false,
                    exit_code: 1,
                    action: InstallerAction::Uninstall,
                    cancelled: false,
                    message_hu: "Nem sikerült zárolni az eltávolító fájlt indítás előtt.".to_string(),
                    message_en: "Could not lock the uninstaller binary before launch.".to_string(),
                };
            }
        };

        on_progress(InstallerProgressEvent {
            stage: "uninstall".to_string(),
            message_hu: if prompt_vault_delete {
                "Interaktív eltávolítás indítása (mentéstörlési rákérdezéssel)...".to_string()
            } else {
                "Eltávolítás indítása (mentések megőrzésével)...".to_string()
            },
            message_en: if prompt_vault_delete {
                "Launching interactive uninstall (will prompt for backups)...".to_string()
            } else {
                "Running silent uninstall (preserving backups)...".to_string()
            },
            percent: 55,
        });

        let args = if prompt_vault_delete { "" } else { "/S" };
        let run_res = run_elevated_exe(&path, args, !prompt_vault_delete, prompt_vault_delete);
        drop(lock_handle);

        match run_res {
            ExecOutcome::Exited(0) => {
                on_progress(InstallerProgressEvent {
                    stage: "done".to_string(),
                    message_hu: "Eltávolítás befejezve.".to_string(),
                    message_en: "Uninstall completed.".to_string(),
                    percent: 100,
                });
                InstallerRunResult {
                    success: true,
                    exit_code: 0,
                    action: InstallerAction::Uninstall,
                    cancelled: false,
                    message_hu: "A WINSpeedster eltávolítása befejeződött.".to_string(),
                    message_en: "WINSpeedster was uninstalled.".to_string(),
                }
            }
            ExecOutcome::Exited(code) => InstallerRunResult {
                success: false,
                exit_code: code,
                action: InstallerAction::Uninstall,
                cancelled: false,
                message_hu: format!("Az eltávolító hibával lépett ki (kód: {code})."),
                message_en: format!("The uninstaller exited with code {code}."),
            },
            ExecOutcome::Cancelled => InstallerRunResult {
                success: false,
                exit_code: 1223,
                action: InstallerAction::Uninstall,
                cancelled: true,
                message_hu: "A rendszergazdai jóváhagyást (UAC) megszakítottad.".to_string(),
                message_en: "Administrator approval (UAC) was cancelled.".to_string(),
            },
            ExecOutcome::TimedOut => InstallerRunResult {
                success: false,
                exit_code: 1460,
                action: InstallerAction::Uninstall,
                cancelled: false,
                message_hu: "Az eltávolító nem fejeződött be időben.".to_string(),
                message_en: "The uninstaller timed out.".to_string(),
            },
            ExecOutcome::Failed => InstallerRunResult {
                success: false,
                exit_code: 1,
                action: InstallerAction::Uninstall,
                cancelled: false,
                message_hu: "Nem sikerült elindítani az eltávolítót.".to_string(),
                message_en: "Failed to launch the uninstaller.".to_string(),
            },
        }
    }

    pub fn launch_app(detected: &DetectedInstall) -> Result<(), String> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(dir) = detected.install_dir.clone() {
            candidates.push(dir);
        }
        candidates.push(PathBuf::from(default_install_dir()));
        // Never fall back to user-writable %LOCALAPPDATA% when running elevated (CWE-427/CWE-250).
        if !is_current_process_elevated() {
            if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
                let base = local_app_data.trim_end_matches(['\\', '/']);
                if !base.is_empty() {
                    candidates.push(PathBuf::from(format!(r"{base}\WINSpeedster")));
                }
            }
        }

        let mut target: Option<(PathBuf, PathBuf)> = None;
        for dir in candidates {
            if is_user_drop_directory(&dir) || check_no_reparse_ancestors(&dir, true).is_err() {
                continue;
            }
            let exe = dir.join("winspeedster.exe");
            if check_no_reparse_ancestors(&exe, true).is_ok() && exe.is_file() {
                target = Some((dir, exe));
                break;
            }
        }
        let Some((dir, exe)) = target else {
            return Err("Installed winspeedster.exe was not found or is unsafe.".to_string());
        };

        // Retry briefly for transient Windows Defender scans locking a freshly written binary.
        for attempt in 0..5u32 {
            match Command::new(&exe).current_dir(&dir).spawn() {
                Ok(_) => return Ok(()),
                Err(e) => {
                    let transient = matches!(e.raw_os_error(), Some(32) | Some(33));
                    if transient && attempt < 4 {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        continue;
                    }
                    return Err("Failed to launch WINSpeedster.".to_string());
                }
            }
        }
        Err("Failed to launch WINSpeedster.".to_string())
    }
}

#[cfg(windows)]
pub fn get_state() -> InstallerState {
    let detected = win_impl::detect_install();
    let mode = classify_install_mode(detected.version.as_deref(), TARGET_VERSION);
    let can_uninstall = detected
        .uninstall_string
        .as_deref()
        .map(|s| validate_uninstaller_path(s, detected.install_dir.as_deref()).is_ok())
        .unwrap_or(false);
    InstallerState {
        target_version: TARGET_VERSION.to_string(),
        installed_version: detected.version,
        mode,
        install_dir: detected
            .install_dir
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(win_impl::default_install_dir),
        can_uninstall,
        helper_running: win_impl::is_ws_helper_running(),
        payload_embedded: cfg!(feature = "embed-payload"),
        is_windows: true,
        is_mock_mode: false,
        requires_elevation: true,
        is_elevated: win_impl::is_current_process_elevated(),
    }
}

#[cfg(not(windows))]
pub fn get_state() -> InstallerState {
    InstallerState {
        target_version: TARGET_VERSION.to_string(),
        installed_version: Some("0.5.0".to_string()),
        mode: classify_install_mode(Some("0.5.0"), TARGET_VERSION),
        install_dir: r"C:\Program Files\WINSpeedster".to_string(),
        can_uninstall: true,
        helper_running: false,
        payload_embedded: false,
        is_windows: false,
        is_mock_mode: true,
        requires_elevation: false,
        is_elevated: false,
    }
}

#[cfg(windows)]
pub fn execute_action<F: FnMut(InstallerProgressEvent)>(
    action: InstallerAction,
    prompt_vault_delete: bool,
    silent_mode: bool,
    on_progress: F,
) -> InstallerRunResult {
    if win_impl::is_ws_helper_running() {
        return InstallerRunResult {
            success: false,
            exit_code: 42,
            action,
            cancelled: false,
            message_hu: "A ws-helper.exe segédfolyamat még fut. Várd meg a végét, majd próbáld újra.".to_string(),
            message_en: "ws-helper.exe is still running. Wait for it to finish, then retry.".to_string(),
        };
    }
    let detected = win_impl::detect_install();
    match action {
        InstallerAction::Uninstall => {
            win_impl::run_uninstall(&detected, prompt_vault_delete, on_progress)
        }
        InstallerAction::Install
        | InstallerAction::Upgrade
        | InstallerAction::Repair
        | InstallerAction::Downgrade => {
            win_impl::run_embedded_payload(action, silent_mode, on_progress)
        }
    }
}

#[cfg(not(windows))]
pub fn execute_action<F: FnMut(InstallerProgressEvent)>(
    action: InstallerAction,
    _prompt_vault_delete: bool,
    _silent_mode: bool,
    mut on_progress: F,
) -> InstallerRunResult {
    let steps = [
        ("extract", "Csomag előkészítése (előnézet)...", "Preparing package (preview)...", 25u8),
        ("verify", "SHA-256 integritás ellenőrzése (előnézet)...", "Verifying SHA-256 integrity (preview)...", 55u8),
        ("install", "Telepítési lépések szimulálása...", "Simulating setup steps...", 85u8),
        ("done", "Előnézet kész.", "Preview completed.", 100u8),
    ];
    for (stage, hu, en, pct) in steps {
        on_progress(InstallerProgressEvent {
            stage: stage.to_string(),
            message_hu: hu.to_string(),
            message_en: en.to_string(),
            percent: pct,
        });
        std::thread::sleep(std::time::Duration::from_millis(260));
    }
    InstallerRunResult {
        success: true,
        exit_code: 0,
        action,
        cancelled: false,
        message_hu: "Előnézeti mód: Windows rendszeren itt fut le a valódi UAC-védett telepítő.".to_string(),
        message_en: "Preview mode: on Windows this runs the real UAC-protected installer.".to_string(),
    }
}

#[cfg(windows)]
pub fn launch_installed_app() -> Result<(), String> {
    let detected = win_impl::detect_install();
    win_impl::launch_app(&detected)
}

#[cfg(not(windows))]
pub fn launch_installed_app() -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_modes_correctly() {
        assert_eq!(classify_install_mode(None, "0.6.0"), InstallerMode::Clean);
        assert_eq!(classify_install_mode(Some(""), "0.6.0"), InstallerMode::Clean);
        assert_eq!(classify_install_mode(Some("0.5.0"), "0.6.0"), InstallerMode::Upgrade);
        assert_eq!(classify_install_mode(Some("v0.5.9"), "0.6.0"), InstallerMode::Upgrade);
        assert_eq!(classify_install_mode(Some("0.6.0"), "0.6.0"), InstallerMode::Repair);
        assert_eq!(classify_install_mode(Some("0.7.0"), "0.6.0"), InstallerMode::Downgrade);
    }

    #[test]
    fn constant_time_hex_validation() {
        let a = "a".repeat(64);
        let b = "A".repeat(64);
        let c = format!("{}b", "a".repeat(63));
        assert!(constant_time_eq_hex(&a, &b));
        assert!(!constant_time_eq_hex(&a, &c));
        assert!(!constant_time_eq_hex("abc", "abc"));
        assert!(!constant_time_eq_hex(&"z".repeat(64), &"z".repeat(64)));
    }

    #[test]
    fn silent_and_downgrade_arg_detection() {
        let args_silent: Vec<String> = vec!["setup.exe".into(), "/S".into()];
        let args_flag: Vec<String> = vec!["setup.exe".into(), "--silent".into()];
        let args_downgrade: Vec<String> = vec!["setup.exe".into(), "/S".into(), "--allow-downgrade".into()];
        let args_none: Vec<String> = vec!["setup.exe".into(), "/foo".into()];
        assert!(is_silent_arg(&args_silent));
        assert!(is_silent_arg(&args_flag));
        assert!(!is_silent_arg(&args_none));
        assert!(is_allow_downgrade_arg(&args_downgrade));
        assert!(!is_allow_downgrade_arg(&args_silent));
    }

    #[test]
    fn uninstaller_path_guards() {
        let install_dir = Path::new(r"C:\Program Files\WINSpeedster");
        assert!(validate_uninstaller_path(
            r#""C:\Program Files\WINSpeedster\uninstall.exe""#,
            Some(install_dir)
        )
        .is_ok());
        assert!(validate_uninstaller_path(
            r"C:\Program Files\WINSpeedster\uninstall.exe",
            Some(install_dir)
        )
        .is_ok());
        assert!(validate_uninstaller_path(
            r"C:\Program Files\WINSpeedster\uninstall.exe",
            None
        )
        .is_err());
        assert!(validate_uninstaller_path(
            r"C:\Users\Alice\Downloads\WINSpeedster\uninstall.exe",
            Some(Path::new(r"C:\Users\Alice\Downloads\WINSpeedster"))
        )
        .is_err());
        assert!(validate_uninstaller_path(
            r#""C:\Program Files\WINSpeedster\uninstall.exe" /arg"#,
            Some(install_dir)
        )
        .is_err());
        assert!(validate_uninstaller_path(
            r"\\server\share\uninstall.exe",
            Some(install_dir)
        )
        .is_err());
        assert!(validate_uninstaller_path(
            r"C:\Program Files\WINSpeedster\..\Other\uninstall.exe",
            Some(install_dir)
        )
        .is_err());
        assert!(validate_uninstaller_path(
            r"C:\Other\uninstall.exe",
            Some(install_dir)
        )
        .is_err());
        assert!(validate_uninstaller_path(
            r"C:\Program Files\WINSpeedster\cmd.exe",
            Some(install_dir)
        )
        .is_err());
    }

    #[test]
    fn display_icon_install_dir_extraction() {
        assert_eq!(
            extract_install_dir_from_display_icon(
                r#""C:\Program Files\WINSpeedster\winspeedster.exe",0"#
            ),
            Some(PathBuf::from(r"C:\Program Files\WINSpeedster"))
        );
        assert_eq!(
            extract_install_dir_from_display_icon(
                r"C:\Program Files\WINSpeedster\winspeedster.exe,0"
            ),
            Some(PathBuf::from(r"C:\Program Files\WINSpeedster"))
        );
        assert_eq!(
            extract_install_dir_from_display_icon(
                r"C:\Program Files\WINSpeedster\winspeedster.exe"
            ),
            Some(PathBuf::from(r"C:\Program Files\WINSpeedster"))
        );
        assert_eq!(
            extract_install_dir_from_display_icon(
                r"C:\Users\Alice\Downloads\WINSpeedster\winspeedster.exe,0"
            ),
            None
        );
        assert_eq!(
            extract_install_dir_from_display_icon(r"\\server\share\winspeedster.exe"),
            None
        );
        assert_eq!(
            extract_install_dir_from_display_icon(
                r"C:\Program Files\WINSpeedster\..\Other\winspeedster.exe"
            ),
            None
        );
        assert_eq!(
            extract_install_dir_from_display_icon(r"C:\Program Files\WINSpeedster\evil.exe,0"),
            None
        );
    }
}
