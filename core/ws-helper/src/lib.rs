pub mod client;
pub mod dispatch;
pub mod protocol;

pub use client::{
    helper_binary_path, invoke_elevated, invoke_elevated_cancellable, is_helper_available,
};
pub use dispatch::{dispatch_request, dispatch_request_cancellable};
pub use protocol::{HelperRequest, HelperResponse};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use ws_types::{RestorePointInfo, ServiceStartType, SystemOverview};

    struct StubProvider;

    impl ws_platform::SystemProvider for StubProvider {
        fn get_system_overview(&self) -> SystemOverview {
            unreachable!()
        }
        fn is_elevated(&self) -> bool {
            true
        }
        fn is_mock_mode(&self) -> bool {
            true
        }
        fn expand_env_path(&self, _raw: &str) -> Option<PathBuf> {
            None
        }
        fn query_recycle_bin(&self) -> Result<(u64, u64), String> {
            Ok((0, 0))
        }
        fn empty_recycle_bin(&self) -> Result<(u64, u64), String> {
            Ok((0, 0))
        }
        fn list_restore_points(&self) -> Result<Vec<RestorePointInfo>, String> {
            Ok(vec![])
        }
        fn create_restore_point(&self, _description: &str) -> Result<RestorePointInfo, String> {
            unreachable!()
        }
        fn default_scan_roots(&self) -> Vec<String> {
            vec![]
        }
        fn reset_mock_sandbox(&self) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn protocol_round_trip() {
        let req = HelperRequest::SetServiceStartType {
            service_name: "DiagTrack".into(),
            start_type: ServiceStartType::Disabled,
        };
        let json = serde_json::to_string(&req).unwrap();
        assert!(json.contains("setServiceStartType"));
        let decoded: HelperRequest = serde_json::from_str(&json).unwrap();
        assert!(matches!(decoded, HelperRequest::SetServiceStartType { .. }));

        let ok = HelperResponse::success(serde_json::json!({"ok": true}));
        let ok_json = serde_json::to_string(&ok).unwrap();
        let ok_dec: HelperResponse = serde_json::from_str(&ok_json).unwrap();
        assert!(ok_dec.ok);
    }

    #[test]
    fn dispatch_rejects_unsafe_inputs() {
        let p = StubProvider;

        assert!(dispatch_request(
            &p,
            HelperRequest::SetServiceStartType {
                service_name: "$(whoami)".into(),
                start_type: ServiceStartType::Disabled,
            }
        )
        .is_err());

        assert!(dispatch_request(
            &p,
            HelperRequest::SetStartupEnabled {
                item_id: "task:\\*".into(),
                enabled: false,
            }
        )
        .is_err());

        assert!(dispatch_request(
            &p,
            HelperRequest::DeleteDriverBackup {
                backup_id: "D:evil".into(),
            }
        )
        .is_err());

        assert!(dispatch_request(
            &p,
            HelperRequest::QuarantineFile {
                file_path: r"C:\Windows\System32\cmd.exe".into(),
                reason: "test".into(),
                whitelist: vec![],
            }
        )
        .is_err());

        // Helper boundary defense-in-depth checks (v0.4.0)
        assert!(dispatch_request(
            &p,
            HelperRequest::UninstallProgram {
                program_id: "hkcu:UserApp".into(),
                quiet: false,
            }
        )
        .is_err());

        assert!(dispatch_request(
            &p,
            HelperRequest::SetStartupEnabled {
                item_id: "hkcu:Discord".into(),
                enabled: false,
            }
        )
        .is_err());

        assert!(dispatch_request(
            &p,
            HelperRequest::SetTweakState {
                tweak_id: "ui_show_extensions".into(),
                applied: true,
            }
        )
        .is_err());

        assert!(dispatch_request(
            &p,
            HelperRequest::SetServiceStartType {
                service_name: "WinDefend".into(),
                start_type: ServiceStartType::Disabled,
            }
        )
        .is_err());

        assert!(dispatch_request(
            &p,
            HelperRequest::UpgradeWingetPackages {
                package_ids: vec![],
                interactive: false,
            }
        )
        .is_err());

        let res = dispatch_request(
            &p,
            HelperRequest::DeleteLeftoverPaths {
                paths: vec![r"C:\Users\Alice\Documents\Important".into()],
                whitelist: vec![],
            },
        )
        .expect("returns structured CleanExecutionResult");
        assert_eq!(res["deletedFiles"], 0);
        assert_eq!(res["skippedFiles"], 1);
        assert!(!res["errors"].as_array().unwrap().is_empty());

        // Reject broad / traversal whitelist entries at helper boundary
        assert!(dispatch_request(
            &p,
            HelperRequest::DeleteLeftoverPaths {
                paths: vec![r"C:\ProgramData\Vendor\App".into()],
                whitelist: vec![r"C:\Users\Alice\AppData\Local\Temp".into()],
            }
        )
        .is_err());
        assert!(dispatch_request(
            &p,
            HelperRequest::DeleteLeftoverPaths {
                paths: vec![r"C:\ProgramData\Vendor\App".into()],
                whitelist: vec![r"C:\Safe\..\Users".into()],
            }
        )
        .is_err());
    }
}
