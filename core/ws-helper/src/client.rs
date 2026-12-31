use crate::protocol::HelperRequest;
#[cfg(windows)]
use crate::protocol::HelperResponse;
use std::fs;
use std::path::PathBuf;

#[cfg(windows)]
const HELPER_EXE_NAME: &str = "ws-helper.exe";
#[cfg(not(windows))]
const HELPER_EXE_NAME: &str = "ws-helper";

/// Strictly resolves the helper executable as a sibling of the current binary.
/// Never searches `PATH` or the current working directory.
pub fn helper_binary_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|_| "Cannot resolve current executable path.")?;
    let dir = exe
        .parent()
        .ok_or_else(|| "Cannot resolve executable directory.")?;
    let candidate = dir.join(HELPER_EXE_NAME);
    let meta = fs::symlink_metadata(&candidate)
        .map_err(|_| "Elevated helper binary is not installed alongside the app.".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Elevated helper binary must be a regular file.".to_string());
    }
    Ok(candidate)
}

pub fn is_helper_available() -> bool {
    helper_binary_path().is_ok()
}

pub fn invoke_elevated(req: &HelperRequest) -> Result<serde_json::Value, String> {
    let cancel = std::sync::atomic::AtomicBool::new(false);
    invoke_elevated_cancellable(req, &cancel)
}

pub fn invoke_elevated_cancellable(
    req: &HelperRequest,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<serde_json::Value, String> {
    #[cfg(windows)]
    {
        invoke_elevated_windows(req, cancel)
    }
    #[cfg(not(windows))]
    {
        let provider = ws_platform::create_provider();
        crate::dispatch::dispatch_request_cancellable(provider.as_ref(), req.clone(), cancel)
    }
}

#[cfg(windows)]
fn invoke_elevated_windows(
    req: &HelperRequest,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<serde_json::Value, String> {
    use std::io::Read;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::Ordering;
    use uuid::Uuid;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{TerminateProcess, WaitForSingleObject};
    use windows::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    const MAX_RESPONSE_BYTES: u64 = 2 * 1024 * 1024;
    let wait_timeout_ms: u32 = match req {
        HelperRequest::RunSystemRepair { .. } => 1_200_000, // 20 min for SFC / DISM
        _ => 300_000,
    };

    let helper_exe = helper_binary_path()?;
    let ipc_base = directories::ProjectDirs::from("io", "tigo", "WINSpeedster")
        .map(|d| d.cache_dir().to_path_buf())
        .ok_or_else(|| "Cannot resolve private local cache directory for helper IPC.".to_string())?;
    let _ = fs::create_dir_all(&ipc_base);
    if fs::symlink_metadata(&ipc_base)
        .map(|m| m.file_type().is_symlink() || !m.is_dir())
        .unwrap_or(true)
    {
        return Err("Helper IPC base directory must be a real directory.".to_string());
    }
    let ipc_dir = ipc_base.join(format!("ws_helper_ipc_{}", Uuid::new_v4()));
    fs::create_dir(&ipc_dir).map_err(|e| format!("Failed to create IPC dir: {e}"))?;

    let req_path = ipc_dir.join("request.json");
    let resp_path = ipc_dir.join("response.json");

    let req_json = match serde_json::to_string(req) {
        Ok(s) => s,
        Err(e) => {
            let _ = fs::remove_dir_all(&ipc_dir);
            return Err(format!("Failed to serialize helper request: {e}"));
        }
    };
    let req_lock = (|| -> Result<fs::File, String> {
        use std::io::Write;
        use std::os::windows::fs::OpenOptionsExt;
        // Deny write/delete sharing so request.json cannot be altered while UAC prompt is open.
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(1) // FILE_SHARE_READ
            .open(&req_path)
            .map_err(|e| format!("Failed to create helper request: {e}"))?;
        f.write_all(req_json.as_bytes())
            .map_err(|e| format!("Failed to write helper request: {e}"))?;
        f.flush()
            .map_err(|e| format!("Failed to flush helper request: {e}"))?;
        Ok(f)
    })();
    let req_handle = match req_lock {
        Ok(h) => h,
        Err(e) => {
            let _ = fs::remove_dir_all(&ipc_dir);
            return Err(e);
        }
    };

    let verb: Vec<u16> = std::ffi::OsStr::new("runas")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let file: Vec<u16> = helper_exe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let params_str = format!(
        "--request \"{}\" --response \"{}\"",
        req_path.to_string_lossy(),
        resp_path.to_string_lossy()
    );
    let params: Vec<u16> = std::ffi::OsStr::new(&params_str)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };

    let launched = unsafe { ShellExecuteExW(&mut sei) };
    if launched.is_err() {
        drop(req_handle);
        let _ = fs::remove_dir_all(&ipc_dir);
        return Err("UAC elevation was cancelled or denied.".to_string());
    }

    if !sei.hProcess.is_invalid() {
        let cancel_flag = ipc_dir.join("cancel.flag");
        let start = std::time::Instant::now();
        let max_wait = std::time::Duration::from_millis(wait_timeout_ms as u64);
        let mut cancel_sent = false;
        let mut cancel_sent_at: Option<std::time::Instant> = None;

        let finished = loop {
            let wait_res = unsafe { WaitForSingleObject(sei.hProcess, 250) };
            if wait_res == WAIT_OBJECT_0 {
                break true;
            }
            if wait_res != WAIT_TIMEOUT {
                break false;
            }
            if cancel.load(Ordering::Relaxed) && !cancel_sent {
                let _ = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&cancel_flag);
                cancel_sent = true;
                cancel_sent_at = Some(std::time::Instant::now());
            }
            if let Some(sent_at) = cancel_sent_at {
                if sent_at.elapsed() >= std::time::Duration::from_secs(10) {
                    break false;
                }
            }
            if start.elapsed() >= max_wait {
                break false;
            }
        };
        let mut terminated = false;
        if !finished {
            unsafe {
                if TerminateProcess(sei.hProcess, 1).is_ok() {
                    let _ = WaitForSingleObject(sei.hProcess, 3_000);
                    terminated = true;
                }
            }
        }
        unsafe {
            let _ = CloseHandle(sei.hProcess);
        }
        if !finished {
            drop(req_handle);
            // Only remove IPC dir after helper exit is confirmed to avoid racing writes
            if terminated {
                let _ = fs::remove_dir_all(&ipc_dir);
            }
            if cancel_sent {
                return Err(ws_types::CANCELLED_ERR.to_string());
            }
            return Err("Elevated helper timed out.".to_string());
        }
    }
    drop(req_handle);

    let read_res = (|| -> Result<HelperResponse, String> {
        let meta = fs::symlink_metadata(&resp_path)
            .map_err(|_| "Elevated helper did not produce a response.".to_string())?;
        if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_RESPONSE_BYTES {
            return Err("Invalid helper response file.".to_string());
        }
        let file = fs::File::open(&resp_path).map_err(|e| e.to_string())?;
        let mut raw = String::new();
        file.take(MAX_RESPONSE_BYTES)
            .read_to_string(&mut raw)
            .map_err(|e| e.to_string())?;
        serde_json::from_str(&raw).map_err(|_| "Malformed helper response JSON.".to_string())
    })();

    let _ = fs::remove_dir_all(&ipc_dir);

    let resp = read_res?;
    if resp.ok {
        Ok(resp.data)
    } else {
        Err(resp
            .error
            .unwrap_or_else(|| "Elevated operation failed.".to_string()))
    }
}
