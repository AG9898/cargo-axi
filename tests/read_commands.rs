use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
};

use assert_cmd::cargo::cargo_bin;
use serde_json::Value;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn invoke(fixture_name: &str, arguments: &[&str]) -> Output {
    invoke_at(&fixture(fixture_name), arguments)
}

fn invoke_at(current_dir: &std::path::Path, arguments: &[&str]) -> Output {
    Command::new(cargo_bin("cargo-axi"))
        .current_dir(current_dir)
        .args(arguments)
        .output()
        .expect("cargo-axi should execute")
}

fn invoke_at_with_state(
    current_dir: &std::path::Path,
    arguments: &[&str],
    state_root: &std::path::Path,
) -> Output {
    Command::new(cargo_bin("cargo-axi"))
        .current_dir(current_dir)
        .env("XDG_STATE_HOME", state_root)
        .args(arguments)
        .output()
        .expect("cargo-axi should execute")
}

fn decode_stdout(output: &Output) -> Value {
    assert!(
        output.stderr.is_empty(),
        "agent-facing invocations must not write to stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = std::str::from_utf8(&output.stdout).expect("stdout must be UTF-8 TOON");
    toon_format::decode_strict(stdout).expect("stdout must decode as strict TOON")
}

#[test]
fn home_is_content_first_and_reports_default_members() {
    let output = invoke("virtual-workspace", &[]);
    assert!(output.status.success());

    let response = decode_stdout(&output);
    assert_eq!(
        response["description"],
        "Inspect and validate the Rust workspace in the current directory"
    );
    assert_eq!(response["workspace"]["packages"], 2);
    assert_eq!(response["workspace"]["default_members"], 1);
    assert_eq!(response["packages"][0]["name"], "fixture-api");
    assert_eq!(response["packages"][0]["targets"], "lib+bin");
    assert_eq!(response["help"].as_array().unwrap().len(), 3);
}

#[test]
fn package_lists_are_compact_by_default_and_expand_explicitly() {
    let compact = invoke("virtual-workspace", &["packages"]);
    assert!(compact.status.success());
    let compact = decode_stdout(&compact);
    assert_eq!(compact["total"], 2);
    assert!(compact["packages"][0].get("manifest_path").is_none());

    let full = invoke("virtual-workspace", &["packages", "--full"]);
    assert!(full.status.success());
    let full = decode_stdout(&full);
    assert_eq!(full["packages"][0]["manifest_path"], "api/Cargo.toml");
    assert_eq!(full["packages"][0]["edition"], "2021");
}

#[test]
fn target_summaries_do_not_include_test_harnesses_when_build_targets_exist() {
    let output = invoke("single-crate", &["packages"]);
    assert!(output.status.success());

    let response = decode_stdout(&output);
    assert_eq!(response["packages"][0]["targets"], "lib");
}

#[test]
fn package_details_are_metadata_backed_and_relative_to_the_workspace() {
    let output = invoke("virtual-workspace", &["package", "fixture-api", "--full"]);
    assert!(output.status.success());

    let response = decode_stdout(&output);
    assert_eq!(response["package"]["name"], "fixture-api");
    assert_eq!(response["package"]["manifest_path"], "api/Cargo.toml");
    assert_eq!(response["package"]["targets"], "lib+bin");
    assert!(response["package"].get("feature_definitions").is_some());
}

#[test]
fn feature_definitions_are_truncated_only_until_full_is_requested() {
    let compact = invoke("feature-rich", &["features", "fixture-feature-rich"]);
    assert!(compact.status.success());
    let compact = decode_stdout(&compact);
    let compact_bundle = feature(&compact, "bundle");
    assert!(
        compact_bundle["enables"]
            .as_str()
            .unwrap()
            .contains("truncated")
    );
    assert_eq!(compact["help"].as_array().unwrap().len(), 1);

    let full = invoke(
        "feature-rich",
        &["features", "fixture-feature-rich", "--full"],
    );
    assert!(full.status.success());
    let full = decode_stdout(&full);
    let full_bundle = feature(&full, "bundle");
    assert!(
        full_bundle["enables"]
            .as_str()
            .unwrap()
            .contains("feature_juliet_ten")
    );
    assert!(
        !full_bundle["enables"]
            .as_str()
            .unwrap()
            .contains("truncated")
    );
    assert!(full.get("help").is_none());
}

#[test]
fn usage_errors_are_toon_and_do_not_require_a_cargo_workspace() {
    let empty_directory = tempfile::tempdir().expect("temporary directory");
    let output = Command::new(cargo_bin("cargo-axi"))
        .current_dir(empty_directory.path())
        .args(["packages", "--limti", "10"])
        .output()
        .expect("cargo-axi should execute");
    assert_eq!(output.status.code(), Some(2));

    let response = decode_stdout(&output);
    assert!(
        response["error"]
            .as_str()
            .unwrap()
            .contains("unknown flag `--limti`")
    );
    assert!(
        response["help"].as_array().unwrap()[0]
            .as_str()
            .unwrap()
            .contains("--limit <N>")
    );
}

#[test]
fn workspace_errors_are_toon_and_do_not_leak_cargo_output() {
    let empty_directory = tempfile::tempdir().expect("temporary directory");
    let output = Command::new(cargo_bin("cargo-axi"))
        .current_dir(empty_directory.path())
        .output()
        .expect("cargo-axi should execute");
    assert_eq!(output.status.code(), Some(1));

    let response = decode_stdout(&output);
    assert_eq!(response["error"], "could not read Cargo workspace metadata");
    assert!(
        response["help"].as_array().unwrap()[0]
            .as_str()
            .unwrap()
            .contains("valid Rust package or workspace")
    );
}

#[test]
fn command_help_is_concise_and_command_specific() {
    let output = invoke("single-crate", &["packages", "--help"]);
    assert!(output.status.success());

    let response = decode_stdout(&output);
    assert_eq!(response["command"], "cargo axi packages");
    assert_eq!(
        response["usage"],
        "cargo axi packages [--limit <N>] [--full]"
    );
    assert_eq!(response["examples"].as_array().unwrap().len(), 3);
    assert!(response.get("commands").is_none());
}

#[test]
fn check_reports_a_machine_readable_success_summary() {
    let output = invoke("single-crate", &["check"]);
    assert!(output.status.success());

    let response = decode_stdout(&output);
    assert_eq!(response["check"]["scope"], "Cargo default selection");
    assert_eq!(response["check"]["status"], "passed");
    assert_eq!(response["check"]["errors"], 0);
    assert_eq!(response["check"]["warnings"], 0);
    assert_eq!(response["diagnostics"].as_array().unwrap().len(), 0);
}

#[test]
fn check_normalizes_a_compiler_failure_and_full_reveals_rendered_output() {
    let compact = invoke("broken-crate", &["check"]);
    assert_eq!(compact.status.code(), Some(1));
    let compact = decode_stdout(&compact);
    assert_eq!(compact["check"]["status"], "failed");
    assert_eq!(compact["check"]["errors"], 1);
    assert_eq!(compact["diagnostics"][0]["level"], "error");
    assert_eq!(compact["diagnostics"][0]["code"], "E0425");
    assert_eq!(compact["diagnostics"][0]["location"], "src/lib.rs:2:5");
    assert!(compact["help"][0].as_str().unwrap().contains("--full"));

    let full = invoke("broken-crate", &["check", "--full"]);
    assert_eq!(full.status.code(), Some(1));
    let full = decode_stdout(&full);
    assert!(
        full["rendered_diagnostics"][0]["rendered"]
            .as_str()
            .unwrap()
            .contains("E0425")
    );
    assert!(full.get("help").is_none());
}

#[test]
fn clippy_reuses_the_validation_contract() {
    let output = invoke("virtual-workspace", &["clippy", "--workspace"]);
    assert!(output.status.success());

    let response = decode_stdout(&output);
    assert_eq!(response["clippy"]["scope"], "workspace");
    assert_eq!(response["clippy"]["status"], "passed");
    assert_eq!(response["diagnostics"].as_array().unwrap().len(), 0);
    assert!(response.get("check").is_none());
}

#[test]
fn validation_rejects_unknown_flags_before_starting_cargo() {
    let empty_directory = tempfile::tempdir().expect("temporary directory");
    let output = invoke_at(
        empty_directory.path(),
        &["check", "--target", "wasm32-wasip1"],
    );
    assert_eq!(output.status.code(), Some(2));

    let response = decode_stdout(&output);
    assert!(
        response["error"]
            .as_str()
            .unwrap()
            .contains("unknown flag `--target`")
    );
    assert!(
        response["help"][0]
            .as_str()
            .unwrap()
            .contains("--package <name>")
    );
}

#[test]
fn locked_validation_does_not_create_a_lockfile_without_the_explicit_escape_hatch() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    fs::create_dir_all(workspace.path().join("src")).expect("source directory");
    fs::write(
        workspace.path().join("Cargo.toml"),
        "[package]\nname = \"temporary-locked-fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .expect("manifest");
    fs::write(workspace.path().join("src/lib.rs"), "pub fn ready() {}\n").expect("source");

    let locked = invoke_at(workspace.path(), &["check"]);
    assert_eq!(locked.status.code(), Some(1));
    let response = decode_stdout(&locked);
    assert_eq!(response["check"]["status"], "failed");
    assert!(
        response["help"][0]
            .as_str()
            .unwrap()
            .contains("--allow-lock-update")
    );
    assert!(!workspace.path().join("Cargo.lock").exists());

    let allowed = invoke_at(workspace.path(), &["check", "--allow-lock-update"]);
    assert!(allowed.status.success());
    decode_stdout(&allowed);
    assert!(workspace.path().join("Cargo.lock").is_file());
}

fn feature<'a>(response: &'a Value, name: &str) -> &'a Value {
    response["features"]
        .as_array()
        .expect("features must be an array")
        .iter()
        .find(|feature| feature["name"] == name)
        .expect("named feature must be present")
}

#[test]
fn setup_hooks_is_explicit_idempotent_and_directory_scoped() {
    let workspace = tempfile::tempdir().expect("temporary workspace");
    fs::create_dir_all(workspace.path().join("src")).expect("source directory");
    fs::write(
        workspace.path().join("Cargo.toml"),
        "[package]\nname = \"temporary-hook-fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .expect("manifest");
    fs::write(workspace.path().join("src/lib.rs"), "pub fn ready() {}\n").expect("source");

    let installed = invoke_at(
        workspace.path(),
        &["setup", "hooks", "install", "--app", "all"],
    );
    assert!(installed.status.success());
    let installed = decode_stdout(&installed);
    assert_eq!(installed["setup"]["scope"], "project");
    assert_eq!(installed["hooks"].as_array().unwrap().len(), 3);
    assert!(
        installed["hooks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|hook| hook["status"] == "installed")
    );
    assert!(
        workspace
            .path()
            .join(".claude/settings.local.json")
            .is_file()
    );
    assert!(workspace.path().join(".codex/hooks.json").is_file());
    assert!(
        workspace
            .path()
            .join(".opencode/plugins/cargo-axi.js")
            .is_file()
    );

    let inspected = invoke_at(
        workspace.path(),
        &["setup", "hooks", "inspect", "--app", "all"],
    );
    assert!(inspected.status.success());
    let inspected = decode_stdout(&inspected);
    assert!(
        inspected["hooks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|hook| hook["status"] == "already_present")
    );

    let removed = invoke_at(
        workspace.path(),
        &["setup", "hooks", "remove", "--app", "all"],
    );
    assert!(removed.status.success());
    let removed = decode_stdout(&removed);
    assert!(
        removed["hooks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|hook| hook["status"] == "removed")
    );
    assert!(
        !workspace
            .path()
            .join(".opencode/plugins/cargo-axi.js")
            .exists()
    );
}

#[test]
fn opt_in_session_capture_keeps_only_a_compact_validation_summary() {
    let state_root = tempfile::tempdir().expect("temporary state directory");
    let workspace = fixture("single-crate");

    let started = invoke_at_with_state(&workspace, &["session", "start"], state_root.path());
    assert!(started.status.success());
    let started = decode_stdout(&started);
    assert!(started.get("previous_session").is_none());

    let checked = invoke_at_with_state(&workspace, &["check"], state_root.path());
    assert!(checked.status.success());
    decode_stdout(&checked);

    let ended = invoke_at_with_state(&workspace, &["session", "end"], state_root.path());
    assert!(ended.status.success());
    assert_eq!(decode_stdout(&ended)["session"]["status"], "recorded");

    let home = invoke_at_with_state(&workspace, &[], state_root.path());
    assert!(home.status.success());
    let home = decode_stdout(&home);
    assert_eq!(home["previous_session"]["validation"]["command"], "check");
    assert_eq!(home["previous_session"]["validation"]["errors"], 0);

    let state_directory = state_root.path().join("cargo-axi/sessions");
    let state_file = fs::read_dir(&state_directory)
        .expect("state directory")
        .next()
        .expect("one state file")
        .expect("state file entry")
        .path();
    assert!(!state_file.to_string_lossy().contains("single-crate"));
    let stored = fs::read_to_string(&state_file).expect("state file contents");
    assert!(!stored.contains("fixture-single-crate"));
    assert!(!stored.contains("src/lib.rs"));

    let cleared = invoke_at_with_state(&workspace, &["session", "clear"], state_root.path());
    assert!(cleared.status.success());
    assert_eq!(decode_stdout(&cleared)["session"]["status"], "removed");
}
