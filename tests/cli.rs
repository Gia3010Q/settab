mod support;

use std::{fs, process::{Command, Output}};
use support::TempDir;

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_settab")).args(args).output().unwrap()
}

#[test]
fn help_is_available_without_opening_configuration_or_gui() {
    let output = run(&["--help"]);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("--config PATH"));
    assert!(text.contains("--demo"));
    assert!(text.contains("--check-config"));
}

#[test]
fn demo_only_prints_layout_and_does_not_create_configuration() {
    let dir = TempDir::new();
    let path = dir.path().join("missing.conf");
    let output = run(&["--demo", "--config", path.to_str().unwrap()]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Cascade:"));
    assert!(text.contains("Grid:"));
    assert_eq!(text.matches("Rect {").count(), 8);
    assert!(!path.exists());
}

#[test]
fn explicit_config_is_validated_and_errors_have_nonzero_exit_status() {
    let dir = TempDir::new();
    let path = dir.path().join("settab.conf");
    fs::write(&path, "width=800\nheight=450\n").unwrap();
    let output = run(&["--check-config", "--config", path.to_str().unwrap()]);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("Configuration valid:"));
    assert!(text.contains("800"));
    fs::write(&path, "width=0\n").unwrap();
    let output = run(&["--check-config", "--config", path.to_str().unwrap()]);
    assert!(!output.status.success());
    assert!(String::from_utf8(output.stderr).unwrap().contains("Invalid config"));
}

#[test]
fn malformed_cli_arguments_are_rejected() {
    for (args, expected) in [
        (vec!["--typo"], "Unknown argument"),
        (vec!["--config"], "--config requires a path"),
        (vec!["--demo", "--check-config"], "Choose one mode"),
        (vec!["--demo", "--demo"], "Choose one mode"),
    ] {
        let output = run(&args);
        assert!(!output.status.success(), "accepted {args:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected));
    }
}

#[cfg(not(target_os = "windows"))]
#[test]
fn unsupported_platform_explains_portable_modes_without_attempting_window_operations() {
    let dir = TempDir::new();
    let path = dir.path().join("missing.conf");
    let output = run(&["--config", path.to_str().unwrap()]);
    assert!(!output.status.success());
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains("requires Windows"));
    assert!(text.contains("--demo"));
    assert!(!path.exists());
}
