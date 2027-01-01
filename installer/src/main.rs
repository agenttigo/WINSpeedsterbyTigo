#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;

use engine::{InstallerAction, InstallerRunResult, InstallerState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

struct ActionGuard(Arc<AtomicBool>);

struct BusyReset(Arc<AtomicBool>);
impl Drop for BusyReset {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn is_allowed_navigation(url: &tauri::Url) -> bool {
    let scheme = url.scheme();
    if scheme == "tauri" {
        return true;
    }
    if url.as_str() == "about:blank" {
        return true;
    }
    if matches!(scheme, "http" | "https") {
        if let Some(host) = url.host_str() {
            if host.eq_ignore_ascii_case("tauri.localhost") && url.port().is_none() {
                return true;
            }
            #[cfg(debug_assertions)]
            if (host == "localhost" || host == "127.0.0.1") && url.port() == Some(1421) {
                return true;
            }
        }
    }
    false
}

#[tauri::command]
fn get_installer_state() -> InstallerState {
    engine::get_state()
}

#[tauri::command]
async fn run_installer_action(
    app: AppHandle,
    guard: State<'_, ActionGuard>,
    action: InstallerAction,
    prompt_vault_delete: Option<bool>,
) -> Result<InstallerRunResult, String> {
    if guard
        .0
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Ok(InstallerRunResult {
            success: false,
            exit_code: 42,
            action,
            cancelled: false,
            message_hu: "Egy másik telepítési művelet már folyamatban van.".to_string(),
            message_en: "Another setup operation is already running.".to_string(),
        });
    }
    let busy_reset = BusyReset(Arc::clone(&guard.0));
    let prompt = prompt_vault_delete.unwrap_or(false);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _reset = busy_reset;
        engine::execute_action(action, prompt, false, |evt| {
            let _ = app.emit("ws-installer://progress", evt);
        })
    })
    .await
    .unwrap_or_else(|_| InstallerRunResult {
        success: false,
        exit_code: 1,
        action,
        cancelled: false,
        message_hu: "Belső telepítési hiba történt.".to_string(),
        message_en: "An internal setup error occurred.".to_string(),
    });
    Ok(result)
}

#[tauri::command]
fn launch_installed_app() -> Result<(), String> {
    engine::launch_installed_app()
}

#[tauri::command]
fn close_installer(app: AppHandle) {
    // Gracefully hide and close the window so Windows 11 DWM removes the shadow surface cleanly.
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
        let _ = window.close();
    } else {
        app.exit(0);
    }
}

fn main() {
    engine::harden_process_dll_search();

    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if engine::is_silent_arg(&args) {
        let state = engine::get_state();
        if state.mode == engine::InstallerMode::Downgrade
            && !engine::is_allow_downgrade_arg(&args)
        {
            std::process::exit(5);
        }
        let action = match state.mode {
            engine::InstallerMode::Clean => InstallerAction::Install,
            engine::InstallerMode::Upgrade => InstallerAction::Upgrade,
            engine::InstallerMode::Repair => InstallerAction::Repair,
            engine::InstallerMode::Downgrade => InstallerAction::Downgrade,
        };
        let result = engine::execute_action(action, false, true, |_| {});
        let exit_code = if result.success {
            0
        } else if result.exit_code > 0 {
            result.exit_code
        } else {
            1
        };
        std::process::exit(exit_code);
    }

    let nav_guard = tauri::plugin::Builder::<tauri::Wry>::new("nav-guard")
        .on_navigation(|_webview, url| is_allowed_navigation(url))
        .build();

    tauri::Builder::default()
        .manage(ActionGuard(Arc::new(AtomicBool::new(false))))
        .plugin(nav_guard)
        .invoke_handler(tauri::generate_handler![
            get_installer_state,
            run_installer_action,
            launch_installed_app,
            close_installer,
        ])
        .run(tauri::generate_context!())
        .expect("error while running WINSpeedster Setup");
}
