use serde::{Deserialize, Serialize};
use ws_types::{
    DnsPreset, DriverRepairAction, ServiceProfile, ServiceStartType, SystemRepairAction,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum HelperRequest {
    ListRestorePoints,
    CreateRestorePoint {
        description: String,
    },
    SetStartupEnabled {
        item_id: String,
        enabled: bool,
    },
    SetTweakState {
        tweak_id: String,
        applied: bool,
    },
    SetServiceStartType {
        service_name: String,
        start_type: ServiceStartType,
    },
    ApplyServiceProfile {
        profile: ServiceProfile,
    },
    SetDnsPreset {
        preset: DnsPreset,
    },
    UpgradeWingetPackages {
        package_ids: Vec<String>,
        interactive: bool,
    },
    InstallDriverUpdates {
        update_ids: Vec<String>,
        auto_backup: bool,
    },
    CreateDriverBackup {
        label: Option<String>,
    },
    RestoreDriverBackup {
        backup_id: String,
    },
    DeleteDriverBackup {
        backup_id: String,
    },
    ScanPnpDevices,
    RepairDriverDevice {
        device_id: String,
        action: DriverRepairAction,
    },
    QuarantineFile {
        file_path: String,
        reason: String,
        whitelist: Vec<String>,
    },
    RestoreQuarantineEntry {
        entry_id: String,
        whitelist: Vec<String>,
    },
    DeleteQuarantineEntry {
        entry_id: String,
    },
    UninstallProgram {
        program_id: String,
        quiet: bool,
    },
    DeleteLeftoverPaths {
        paths: Vec<String>,
        whitelist: Vec<String>,
    },
    RunSystemRepair {
        action: SystemRepairAction,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelperResponse {
    pub ok: bool,
    #[serde(default)]
    pub data: serde_json::Value,
    #[serde(default)]
    pub error: Option<String>,
}

impl HelperResponse {
    pub fn success(data: serde_json::Value) -> Self {
        Self {
            ok: true,
            data,
            error: None,
        }
    }

    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            data: serde_json::Value::Null,
            error: Some(msg.into()),
        }
    }
}
