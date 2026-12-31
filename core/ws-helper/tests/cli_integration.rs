use std::fs;
use std::process::Command;
use uuid::Uuid;

fn helper_bin() -> &'static str {
    env!("CARGO_BIN_EXE_ws-helper")
}

#[test]
fn selftest_exits_zero() {
    let out = Command::new(helper_bin())
        .arg("--selftest")
        .output()
        .expect("run ws-helper --selftest");
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("ws-helper ok"));
}

#[test]
fn invalid_args_and_ipc_layout_rejected() {
    let no_args = Command::new(helper_bin())
        .output()
        .expect("run ws-helper without args");
    assert_eq!(no_args.status.code(), Some(2));

    let bad_flag = Command::new(helper_bin())
        .arg("--unknown")
        .output()
        .expect("run ws-helper with invalid flag");
    assert_eq!(bad_flag.status.code(), Some(2));

    let dir = std::env::temp_dir().join(format!("ws_helper_cli_{}", Uuid::new_v4()));
    fs::create_dir_all(&dir).unwrap();
    let bad_req = dir.join("evil.json");
    let resp = dir.join("response.json");
    fs::write(&bad_req, "{}").unwrap();
    let mismatch = Command::new(helper_bin())
        .args([
            "--request",
            bad_req.to_str().unwrap(),
            "--response",
            resp.to_str().unwrap(),
        ])
        .output()
        .expect("run ws-helper with invalid filename");
    assert_eq!(mismatch.status.code(), Some(2));

    let _ = fs::remove_dir_all(dir);
}

#[cfg(not(windows))]
#[test]
fn mock_ipc_round_trip_and_cancel_flag() {
    let dir = std::env::temp_dir().join(format!("ws_helper_rt_{}", Uuid::new_v4()));
    fs::create_dir_all(&dir).unwrap();
    let req = dir.join("request.json");
    let resp = dir.join("response.json");

    // Valid mock request round-trip
    fs::write(&req, r#"{"op":"listRestorePoints"}"#).unwrap();
    let out = Command::new(helper_bin())
        .args([
            "--request",
            req.to_str().unwrap(),
            "--response",
            resp.to_str().unwrap(),
        ])
        .output()
        .expect("run ws-helper listRestorePoints");
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let parsed: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&resp).unwrap()).unwrap();
    assert_eq!(parsed["ok"], true);

    // Unsafe request rejected cleanly with ok=false
    let _ = fs::remove_file(&resp);
    fs::write(
        &req,
        r#"{"op":"uninstallProgram","programId":"hkcu:UserApp","quiet":false}"#,
    )
    .unwrap();
    let bad = Command::new(helper_bin())
        .args([
            "--request",
            req.to_str().unwrap(),
            "--response",
            resp.to_str().unwrap(),
        ])
        .output()
        .expect("run ws-helper rejected op");
    assert_eq!(bad.status.code(), Some(1));
    let parsed_bad: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&resp).unwrap()).unwrap();
    assert_eq!(parsed_bad["ok"], false);

    let _ = fs::remove_dir_all(dir);
}
