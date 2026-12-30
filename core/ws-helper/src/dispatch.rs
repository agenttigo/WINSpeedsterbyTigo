use crate::protocol::HelperRequest;
use std::path::Path;
use ws_platform::{ensure_admin_only_dir, SystemProvider};

fn validate_label(raw: &str, max_len: usize) -> Result<String, String> {
    let clean = raw.trim();
    if clean.is_empty() || clean.chars().count() > max_len || clean.chars().any(|c| c.is_control())
    {
        return Err("Invalid text argument.".to_string());
    }
    Ok(clean.to_string())
}

fn validate_whitelist(list: &[String]) -> Result<(), String> {
    if list.len() > 100 {
        return Err("Whitelist exceeds maximum of 100 entries.".to_string());
    }
    for entry in list {
        let trimmed = entry.trim();
        if trimmed.is_empty() || trimmed.len() > 4096 || trimmed.chars().any(|c| c.is_control()) {
            return Err("Invalid whitelist entry.".to_string());
        }
    }
    Ok(())
}

/// Executes a single strictly validated request inside the elevated helper boundary.
/// Every argument is re-validated here so the helper never trusts the unprivileged GUI.
pub fn dispatch_request(
    provider: &dyn SystemProvider,
    req: HelperRequest,
) -> Result<serde_json::Value, String> {
    match req {
        HelperRequest::ListRestorePoints => {
            let points = provider.list_restore_points()?;
            let _ = ws_platform::save_restore_points_cache(&points);
            serde_json::to_value(points).map_err(|e| e.to_string())
        }
        HelperRequest::CreateRestorePoint { description } => {
            let desc = validate_label(&description, 128)?;
            let point = provider.create_restore_point(&desc)?;
            if let Ok(points) = provider.list_restore_points() {
                let _ = ws_platform::save_restore_points_cache(&points);
            }
            serde_json::to_value(point).map_err(|e| e.to_string())
        }
        HelperRequest::SetStartupEnabled { item_id, enabled } => {
            if !ws_optimizer::safety::is_valid_startup_id(&item_id) {
                return Err("Invalid startup item identifier.".to_string());
            }
            let items = ws_optimizer::list_startup_items(provider)?;
            let found = items
                .iter()
                .find(|i| i.id == item_id)
                .ok_or_else(|| "Startup item not found.".to_string())?;
            let undo = ws_optimizer::set_startup_enabled(provider, &found.id, enabled)?;
            serde_json::to_value(undo).map_err(|e| e.to_string())
        }
        HelperRequest::SetTweakState { tweak_id, applied } => {
            if ws_optimizer::catalog::find_tweak(&tweak_id).is_none() {
                return Err("Unknown tweak id.".to_string());
            }
            let undo = ws_optimizer::set_tweak_applied(provider, &tweak_id, applied)?;
            serde_json::to_value(undo).map_err(|e| e.to_string())
        }
        HelperRequest::SetServiceStartType {
            service_name,
            start_type,
        } => {
            let def = ws_optimizer::catalog::find_service(&service_name)
                .ok_or_else(|| "Service is not in the allowlisted catalog.".to_string())?;
            let undo = ws_optimizer::set_service_start_type(provider, def.name, start_type)?;
            serde_json::to_value(undo).map_err(|e| e.to_string())
        }
        HelperRequest::ApplyServiceProfile { profile } => {
            let undo = ws_optimizer::apply_service_profile(provider, profile)?;
            serde_json::to_value(undo).map_err(|e| e.to_string())
        }
        HelperRequest::SetDnsPreset { preset } => {
            let undo = ws_optimizer::set_dns_preset(provider, preset)?;
            serde_json::to_value(undo).map_err(|e| e.to_string())
        }
        HelperRequest::UpgradeWingetPackages {
            package_ids,
            interactive,
        } => {
            if package_ids.len() > 50 {
                return Err("Too many packages requested in a single batch.".to_string());
            }
            for id in &package_ids {
                if !ws_optimizer::safety::is_valid_winget_id(id) {
                    return Err("Invalid winget package identifier.".to_string());
                }
            }
            let res = ws_optimizer::upgrade_winget_packages(provider, &package_ids, interactive)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        HelperRequest::InstallDriverUpdates {
            update_ids,
            auto_backup,
        } => {
            let root = ws_drivers::default_backup_root();
            ensure_admin_only_dir(&root)?;
            let res = ws_drivers::install_driver_updates(provider, &root, &update_ids, auto_backup)?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        HelperRequest::CreateDriverBackup { label } => {
            let clean_label = match label {
                Some(raw) if !raw.trim().is_empty() => Some(validate_label(&raw, 128)?),
                _ => None,
            };
            let root = ws_drivers::default_backup_root();
            ensure_admin_only_dir(&root)?;
            let info = ws_drivers::backup_drivers(provider, &root, clean_label.as_deref())?;
            serde_json::to_value(info).map_err(|e| e.to_string())
        }
        HelperRequest::RestoreDriverBackup { backup_id } => {
            let root = ws_drivers::default_backup_root();
            ensure_admin_only_dir(&root)?;
            let msg = ws_drivers::restore_driver_backup(provider, &root, &backup_id)?;
            serde_json::to_value(msg).map_err(|e| e.to_string())
        }
        HelperRequest::DeleteDriverBackup { backup_id } => {
            let root = ws_drivers::default_backup_root();
            ensure_admin_only_dir(&root)?;
            ws_drivers::delete_driver_backup(&root, &backup_id)?;
            Ok(serde_json::Value::Null)
        }
        HelperRequest::ScanPnpDevices => {
            let msg = ws_drivers::scan_pnp_devices(provider)?;
            serde_json::to_value(msg).map_err(|e| e.to_string())
        }
        HelperRequest::RepairDriverDevice { device_id, action } => {
            let msg = ws_drivers::repair_driver_device(provider, &device_id, action)?;
            serde_json::to_value(msg).map_err(|e| e.to_string())
        }
        HelperRequest::QuarantineFile {
            file_path,
            reason,
            whitelist,
        } => {
            let clean_reason = validate_label(&reason, 200)?;
            validate_whitelist(&whitelist)?;
            let qroot = ws_security::default_quarantine_root();
            ensure_admin_only_dir(&qroot)?;
            let entry = ws_security::quarantine_file(
                &qroot,
                Path::new(&file_path),
                &clean_reason,
                &whitelist,
            )?;
            serde_json::to_value(entry).map_err(|e| e.to_string())
        }
        HelperRequest::RestoreQuarantineEntry {
            entry_id,
            whitelist,
        } => {
            validate_whitelist(&whitelist)?;
            let qroot = ws_security::default_quarantine_root();
            ensure_admin_only_dir(&qroot)?;
            let restored = ws_security::restore_quarantine_entry(&qroot, &entry_id, &whitelist)?;
            serde_json::to_value(restored).map_err(|e| e.to_string())
        }
        HelperRequest::DeleteQuarantineEntry { entry_id } => {
            let qroot = ws_security::default_quarantine_root();
            ensure_admin_only_dir(&qroot)?;
            ws_security::delete_quarantine_entry(&qroot, &entry_id)?;
            Ok(serde_json::Value::Null)
        }
    }
}
