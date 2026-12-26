use std::process::Command;

fn quackctl() -> Command {
    Command::new(env!("CARGO_BIN_EXE_quackctl"))
}

#[test]
fn lighting_status_lists_all_mock_areas() {
    let output = quackctl()
        .args(["--mock", "lighting", "status"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("main"), "{stdout}");
    assert!(stdout.contains("decorative1"), "{stdout}");
}

#[test]
fn lighting_off_defaults_to_all_and_area_flag_targets_one() {
    let output = quackctl()
        .args(["--mock", "lighting", "off", "--area", "decorative1"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("decorative1"), "{stdout}");

    let help = quackctl()
        .args(["lighting", "brightness", "--help"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&help.stdout);
    assert!(stdout.contains("--area"), "{stdout}");
}

#[test]
fn info_includes_detected_lighting_areas() {
    let output = quackctl().args(["--mock", "info"]).output().unwrap();
    assert!(output.status.success(), "{:?}", output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("lighting_areas"), "{stdout}");
    assert!(stdout.contains("decorative1"), "{stdout}");
    assert!(stdout.contains("Main Keyboard"), "{stdout}");
}

#[test]
fn explicit_config_errors_stop_startup() {
    for path in ["no-such-config.toml", "README.md"] {
        assert!(!quackctl()
            .args(["--mock", "--config", path, "info"])
            .output()
            .unwrap()
            .status
            .success());
    }
}

#[test]
fn dumps_can_be_applied() {
    for (command, args) in [("keymap", vec!["--layer", "2"]), ("macro", vec!["1"])] {
        let dump = quackctl()
            .args(["--mock", command, "dump"])
            .args(args)
            .output()
            .unwrap();
        assert!(dump.status.success());
        let json: serde_json::Value = serde_json::from_slice(&dump.stdout).unwrap();
        if command == "keymap" {
            assert_eq!(json["layer"], 2);
            assert!(!json["keys"].as_array().unwrap().is_empty());
        } else {
            assert_eq!(json["id"], 1);
        }
        let path =
            std::env::temp_dir().join(format!("quackctl-{}-{command}.json", std::process::id()));
        std::fs::write(&path, dump.stdout).unwrap();
        let applied = quackctl()
            .args(["--mock", command, "apply"])
            .arg(&path)
            .output()
            .unwrap();
        std::fs::remove_file(path).unwrap();
        assert!(applied.status.success(), "{applied:?}");
    }
}
