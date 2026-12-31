pub mod commands;
mod updater;
mod validation;

use commands::AppState;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::Manager;
use ws_cleaner::load_default_rules;
use ws_platform::create_provider;
use ws_rollback::{DiagnosticLogger, RollbackStore};

fn is_allowed_navigation(url: &tauri::Url) -> bool {
    let scheme = url.scheme();
    if scheme == "tauri" || scheme == "about" {
        return true;
    }
    if matches!(scheme, "http" | "https") {
        if let Some(host) = url.host_str() {
            if host.eq_ignore_ascii_case("tauri.localhost") {
                return true;
            }
            #[cfg(debug_assertions)]
            if (host == "localhost" || host == "127.0.0.1") && url.port() == Some(1420) {
                return true;
            }
        }
    }
    false
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let provider = create_provider();
    let rollback = Arc::new(RollbackStore::new_default());
    let logger = Arc::new(DiagnosticLogger::new(rollback.data_dir()));
    let rules = load_default_rules();
    logger.info(
        "app",
        &format!(
            "startup version={} mock={} elevated={} helper={} portable={}",
            env!("CARGO_PKG_VERSION"),
            provider.is_mock_mode(),
            provider.is_elevated(),
            ws_helper::is_helper_available(),
            ws_platform::detect_portable_mode()
        ),
    );

    let state = AppState {
        provider,
        rollback,
        logger,
        rules,
        last_hash_lookup: Mutex::new(None),
        cancel_tokens: Mutex::new(HashMap::new()),
        frontend_log_limiter: Mutex::new((
            std::time::Instant::now(),
            0,
            String::new(),
            std::time::Instant::now() - std::time::Duration::from_secs(10),
        )),
    };

    let nav_guard = tauri::plugin::Builder::<tauri::Wry>::new("nav-guard")
        .on_navigation(|_webview, url| is_allowed_navigation(url))
        .build();

    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    }));

    builder
        .plugin(nav_guard)
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::get_system_overview,
            commands::run_smart_scan,
            commands::get_cleaner_rules,
            commands::scan_cleaner,
            commands::execute_clean,
            commands::reset_mock_sandbox,
            commands::analyze_storage,
            commands::find_duplicates,
            commands::delete_files,
            commands::get_default_scan_roots,
            commands::get_history,
            commands::clear_history,
            commands::list_restore_points,
            commands::create_restore_point,
            commands::get_settings,
            commands::save_settings,
            commands::set_virustotal_api_key,
            commands::clear_virustotal_api_key,
            // Phase 2: Optimizer, Debloater, Winget & Undo
            commands::get_startup_items,
            commands::toggle_startup_item,
            commands::get_tweaks,
            commands::toggle_tweak,
            commands::get_services,
            commands::set_service_start_type,
            commands::apply_service_profile,
            commands::get_dns_preset,
            commands::set_dns_preset,
            commands::flush_dns,
            commands::get_appx_packages,
            commands::remove_appx_packages,
            commands::list_winget_upgrades,
            commands::upgrade_winget_packages,
            commands::undo_history_entry,
            // Phase 3: Driver Manager
            commands::get_driver_inventory,
            commands::check_driver_updates,
            commands::install_driver_updates,
            commands::list_driver_backups,
            commands::create_driver_backup,
            commands::restore_driver_backup,
            commands::delete_driver_backup,
            commands::scan_pnp_devices,
            commands::repair_driver_device,
            // Phase 4: Security, Malware Finder & Quarantine
            commands::get_defender_status,
            commands::run_security_scan,
            commands::run_persistence_audit,
            commands::lookup_file_hash,
            commands::quarantine_threat,
            commands::list_quarantine,
            commands::restore_quarantine_entry,
            commands::delete_quarantine_entry,
            // Phase 5 (v0.4.0): Deep Uninstaller, System Repair & In-App Updater
            commands::list_installed_programs,
            commands::uninstall_program,
            commands::scan_program_leftovers,
            commands::remove_program_leftovers,
            commands::run_system_repair,
            commands::check_app_update,
            commands::download_and_launch_update,
            // Phase 6 (v0.5.0): Cancellation & Diagnostics
            commands::cancel_operation,
            commands::log_frontend_error,
            commands::export_diagnostic_log,
        ])
        .run(tauri::generate_context!())
        .expect("error while running WINSpeedster");
}
