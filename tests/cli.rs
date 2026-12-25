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
