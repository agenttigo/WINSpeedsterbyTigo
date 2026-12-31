use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use uuid::Uuid;
use ws_helper::{dispatch_request_cancellable, HelperRequest, HelperResponse};

const MAX_REQUEST_BYTES: u64 = 1024 * 1024;

fn read_request(path: &Path) -> Result<HelperRequest, String> {
    let meta = fs::symlink_metadata(path).map_err(|_| "Request file not found.".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_REQUEST_BYTES {
        return Err("Invalid request file.".to_string());
    }
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut raw = String::new();
    file.take(MAX_REQUEST_BYTES)
        .read_to_string(&mut raw)
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&raw).map_err(|_| "Malformed helper request JSON.".to_string())
}

fn write_response(path: &Path, resp: &HelperResponse) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err("Response path must not be a symlink.".to_string());
        }
    }
    let parent = path
        .parent()
        .ok_or_else(|| "Invalid response path.".to_string())?;
    let json = serde_json::to_string(resp).map_err(|e| e.to_string())?;
    let tmp = parent.join(format!(".resp.{}.tmp", Uuid::new_v4()));
    {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp).map_err(|e| e.to_string())?;
        f.write_all(json.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(path);
        if let Err(e2) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("Failed to write response: {e}; {e2}"));
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--selftest") {
        println!("ws-helper ok");
        return;
    }

    let mut req_path: Option<PathBuf> = None;
    let mut resp_path: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--request" if i + 1 < args.len() => {
                req_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--response" if i + 1 < args.len() => {
                resp_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            _ => {
                eprintln!("Invalid arguments.");
                std::process::exit(2);
            }
        }
    }

    let (Some(req_p), Some(resp_p)) = (req_path, resp_path) else {
        eprintln!("Usage: ws-helper --request <file> --response <file>");
        std::process::exit(2);
    };

    let valid_names = req_p.file_name() == Some(std::ffi::OsStr::new("request.json"))
        && resp_p.file_name() == Some(std::ffi::OsStr::new("response.json"));
    let same_real_parent = match (req_p.parent(), resp_p.parent()) {
        (Some(rp), Some(sp)) if rp == sp => fs::symlink_metadata(rp)
            .map(|m| m.is_dir() && !m.file_type().is_symlink())
            .unwrap_or(false),
        _ => false,
    };
    if !valid_names || !same_real_parent {
        eprintln!("Invalid IPC request/response path layout.");
        std::process::exit(2);
    }

    let provider = ws_platform::create_provider();

    #[cfg(windows)]
    if !provider.is_elevated() {
        let _ = write_response(
            &resp_p,
            &HelperResponse::err("Helper must run with administrator privileges (UAC)."),
        );
        std::process::exit(1);
    }

    let cancel = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    let cancel_flag = req_p.parent().map(|p| p.join("cancel.flag"));
    let watcher = cancel_flag.map(|flag_path| {
        let c = cancel.clone();
        let d = done.clone();
        std::thread::spawn(move || {
            while !d.load(Ordering::Relaxed) {
                let is_real_flag = fs::symlink_metadata(&flag_path)
                    .map(|m| m.is_file() && !m.file_type().is_symlink())
                    .unwrap_or(false);
                if is_real_flag {
                    c.store(true, Ordering::Relaxed);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        })
    });

    let response = match read_request(&req_p) {
        Ok(req) => match dispatch_request_cancellable(provider.as_ref(), req, &cancel) {
            Ok(data) => HelperResponse::success(data),
            Err(err) => HelperResponse::err(err),
        },
        Err(err) => HelperResponse::err(err),
    };

    done.store(true, Ordering::Relaxed);
    if let Some(h) = watcher {
        let _ = h.join();
    }

    let exit_code = if response.ok { 0 } else { 1 };
    if write_response(&resp_p, &response).is_err() {
        std::process::exit(1);
    }
    std::process::exit(exit_code);
}
