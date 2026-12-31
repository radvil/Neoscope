use std::process::{Command, Stdio};

use serde_json::Value;

fn neoscope_bin() -> &'static str {
    env!("CARGO_BIN_EXE_neoscope")
}

#[test]
fn help_and_group_help_succeed() {
    for args in [
        vec!["--help"],
        vec!["daemon", "--help"],
        vec!["gui", "--help"],
        vec!["plugin", "--help"],
    ] {
        let out = Command::new(neoscope_bin())
            .args(&args)
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        assert!(out.status.success(), "args={args:?} status={}", out.status);
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains("Usage") && stdout.contains("neoscope"),
            "args={args:?} stdout={stdout}"
        );
    }
}

#[test]
fn unknown_commands_exit_with_usage_code_2() {
    for args in [
        vec!["nope"],
        vec!["daemon", "nope"],
        vec!["gui", "nope"],
        vec!["plugin", "nope"],
        vec!["gui", "suicide-on-idle", "maybe"],
    ] {
        let out = Command::new(neoscope_bin())
            .args(&args)
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "args={args:?}");
        assert!(
            out.stdout.is_empty(),
            "usage error should not write stdout for {args:?}"
        );
        assert!(!out.stderr.is_empty(), "expected stderr for {args:?}");
    }
}

#[test]
fn list_colorschemes_and_plugin_list_support_human_and_json() {
    let cs_json = Command::new(neoscope_bin())
        .args(["--json", "gui", "list-colorschemes"])
        .output()
        .unwrap();
    assert!(cs_json.status.success());
    let val: Value = serde_json::from_slice(&cs_json.stdout).unwrap();
    assert_eq!(val.get("ok"), Some(&Value::Bool(true)));
    assert!(val.get("colorschemes").and_then(Value::as_array).is_some());

    let cs_human = Command::new(neoscope_bin())
        .args(["gui", "list-colorschemes"])
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    assert!(cs_human.status.success());
    let stdout = String::from_utf8_lossy(&cs_human.stdout);
    assert!(stdout.contains("Colorscheme") && stdout.contains("auto"));

    let pl_json = Command::new(neoscope_bin())
        .args(["--json", "plugin", "list"])
        .output()
        .unwrap();
    assert!(pl_json.status.success());
    let pval: Value = serde_json::from_slice(&pl_json.stdout).unwrap();
    assert_eq!(pval.get("ok"), Some(&Value::Bool(true)));
    assert!(pval.get("plugins").and_then(Value::as_array).is_some());
}

#[test]
fn non_tty_confirmation_fails_fast_with_yes_hint() {
    let out = Command::new(neoscope_bin())
        .args(["daemon", "clear-cache"])
        .stdin(Stdio::null())
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--yes"), "stderr={stderr}");
}

#[test]
fn plugin_show_reports_unknown_plugin() {
    let out = Command::new(neoscope_bin())
        .args(["plugin", "show", "definitely-not-a-plugin"])
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("not found") || stderr.contains("unknown"),
        "{stderr}"
    );
}

#[test]
fn plugin_show_json_for_bundled_plugin() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let out = Command::new(neoscope_bin())
        .args(["--json", "plugin", "show", "commandline"])
        .current_dir(repo_root)
        .output()
        .unwrap();
    assert!(out.status.success(), "status={}", out.status);
    let val: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val.get("ok"), Some(&Value::Bool(true)));
    assert!(val.get("plugin").and_then(|p| p.get("id")).is_some());
    assert!(val.get("options").and_then(Value::as_array).is_some());
}

#[test]
fn checkhealth_emits_json_shape() {
    let out = Command::new(neoscope_bin())
        .args(["--json", "checkhealth"])
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let val: Value = serde_json::from_str(stdout.trim()).expect(&stdout);
    assert!(val.get("findings").and_then(Value::as_array).is_some());
    assert!(val.get("errors").is_some());
}
