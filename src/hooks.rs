//! Explicit, idempotent agent integration setup.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use serde::Serialize;
use serde_json::{Map, Value, json};
use toml_edit::{DocumentMut, Item, Table, value};

use crate::{
    cli::{HookApp, HookScope, SetupAction, SetupHooksOptions},
    workspace::Workspace,
};

const STATUS_MESSAGE: &str = "Loading cargo-axi workspace context";
const END_STATUS_MESSAGE: &str = "Saving cargo-axi session summary";
const PLUGIN_MARKER: &str = "cargo-axi managed OpenCode plugin";

/// The structured confirmation for one explicit hook operation.
#[derive(Debug, Serialize)]
pub struct HookSetupResponse {
    pub setup: SetupSummary,
    pub hooks: Vec<HookStatus>,
}

#[derive(Debug, Serialize)]
pub struct SetupSummary {
    pub action: String,
    pub scope: String,
    pub directory: String,
    pub executable: String,
}

#[derive(Debug, Serialize)]
pub struct HookStatus {
    pub app: String,
    pub status: String,
    pub path: String,
}

/// An expected setup failure that is safe to return through AXI stdout.
#[derive(Debug)]
pub struct HookError {
    pub message: String,
    pub help: String,
}

/// Executes an explicit install, repair, inspect, or remove request.
pub fn execute(
    options: &SetupHooksOptions,
    current_dir: &Path,
    executable: &Path,
) -> Result<HookSetupResponse, HookError> {
    let directory = match options.scope {
        HookScope::Project => Workspace::load(current_dir)
            .map(|workspace| workspace.root().to_path_buf())
            .map_err(|_| HookError {
                message: "could not determine the Cargo workspace for project-scoped hooks".to_owned(),
                help: "Run this command from a valid Rust package or workspace, or use `--scope user`."
                    .to_owned(),
            })?,
        HookScope::User => current_dir.to_path_buf(),
    };
    let home = matches!(options.scope, HookScope::User)
        .then(home_dir)
        .transpose()?;
    let executable = HookExecutable::resolve(executable);
    let mut hooks = Vec::with_capacity(options.apps.len());

    for app in &options.apps {
        let status = match app {
            HookApp::Claude => manage_claude(
                options.action,
                options.scope,
                &directory,
                home.as_deref(),
                &executable,
            )?,
            HookApp::Codex => manage_codex(
                options.action,
                options.scope,
                &directory,
                home.as_deref(),
                &executable,
            )?,
            HookApp::OpenCode => manage_opencode(
                options.action,
                options.scope,
                &directory,
                home.as_deref(),
                &executable,
            )?,
        };
        hooks.push(HookStatus {
            app: app.name().to_owned(),
            status: status.0,
            path: display_path(&status.1),
        });
    }

    Ok(HookSetupResponse {
        setup: SetupSummary {
            action: options.action.name().to_owned(),
            scope: options.scope.name().to_owned(),
            directory: display_path(&directory),
            executable: executable.display,
        },
        hooks,
    })
}

fn manage_claude(
    action: SetupAction,
    scope: HookScope,
    directory: &Path,
    home: Option<&Path>,
    executable: &HookExecutable,
) -> Result<(String, PathBuf), HookError> {
    let path = match scope {
        HookScope::Project => directory.join(".claude/settings.local.json"),
        HookScope::User => home_path(home, ".claude/settings.json")?,
    };
    let change = manage_json_hook(
        &path,
        action,
        &executable.session_start_command(),
        &executable.session_end_command(),
    )?;
    Ok((change.name().to_owned(), path))
}

fn manage_codex(
    action: SetupAction,
    scope: HookScope,
    directory: &Path,
    home: Option<&Path>,
    executable: &HookExecutable,
) -> Result<(String, PathBuf), HookError> {
    let (hooks_path, config_path) = match scope {
        HookScope::Project => (
            directory.join(".codex/hooks.json"),
            directory.join(".codex/config.toml"),
        ),
        HookScope::User => (
            home_path(home, ".codex/hooks.json")?,
            home_path(home, ".codex/config.toml")?,
        ),
    };
    let hook_change = manage_json_hook(
        &hooks_path,
        action,
        &executable.session_start_command(),
        &executable.session_end_command(),
    )?;
    let feature_changed = matches!(action, SetupAction::Install)
        .then(|| ensure_codex_hooks_feature(&config_path))
        .transpose()?
        .unwrap_or(false);
    let status = match (hook_change, feature_changed) {
        (HookChange::Installed, _) => HookChange::Installed,
        (HookChange::Repaired, _) | (_, true) => HookChange::Repaired,
        (change, false) => change,
    };
    Ok((status.name().to_owned(), hooks_path))
}

fn manage_opencode(
    action: SetupAction,
    scope: HookScope,
    directory: &Path,
    home: Option<&Path>,
    executable: &HookExecutable,
) -> Result<(String, PathBuf), HookError> {
    let path = match scope {
        HookScope::Project => directory.join(".opencode/plugins/cargo-axi.js"),
        HookScope::User => opencode_config_dir(home)?.join("plugins/cargo-axi.js"),
    };
    let change = manage_plugin(&path, action, executable)?;
    Ok((change.name().to_owned(), path))
}

fn manage_json_hook(
    path: &Path,
    action: SetupAction,
    start_command: &str,
    end_command: &str,
) -> Result<HookChange, HookError> {
    let mut document = read_json_document(path)?;
    let change = match action {
        SetupAction::Install => combine_changes(
            install_json_event(
                &mut document,
                "SessionStart",
                Some("startup|resume|clear|compact"),
                STATUS_MESSAGE,
                start_command,
                10,
            )?,
            install_json_event(
                &mut document,
                "SessionEnd",
                None,
                END_STATUS_MESSAGE,
                end_command,
                3,
            )?,
        ),
        SetupAction::Inspect => combine_inspection(
            inspect_json_event(&document, "SessionStart", STATUS_MESSAGE)?,
            inspect_json_event(&document, "SessionEnd", END_STATUS_MESSAGE)?,
        ),
        SetupAction::Remove => combine_changes(
            remove_json_event(&mut document, "SessionStart", STATUS_MESSAGE)?,
            remove_json_event(&mut document, "SessionEnd", END_STATUS_MESSAGE)?,
        ),
    };
    if !matches!(action, SetupAction::Inspect) && !matches!(change, HookChange::AlreadyAbsent) {
        let content = serde_json::to_string_pretty(&document).map_err(|_| HookError {
            message: format!(
                "could not serialize hook configuration at {}",
                display_path(path)
            ),
            help: "Inspect the configuration and rerun hook setup.".to_owned(),
        })? + "\n";
        write_if_changed(path, &content)?;
    }
    Ok(change)
}

fn read_json_document(path: &Path) -> Result<Value, HookError> {
    if !path.exists() {
        return Ok(Value::Object(Map::new()));
    }
    let content = fs::read_to_string(path).map_err(|_| read_error(path))?;
    let document: Value = serde_json::from_str(&content).map_err(|_| invalid_json(path))?;
    if !document.is_object() {
        return Err(invalid_json(path));
    }
    Ok(document)
}

fn install_json_event(
    document: &mut Value,
    event: &str,
    matcher: Option<&str>,
    status_message: &str,
    command: &str,
    timeout: u64,
) -> Result<HookChange, HookError> {
    let groups = event_groups(document, event)?;
    for group in groups.iter_mut() {
        let Some(group) = group.as_object_mut() else {
            continue;
        };
        let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
            continue;
        };
        for handler in handlers.iter_mut() {
            let Some(handler) = handler.as_object_mut() else {
                continue;
            };
            if handler
                .get("statusMessage")
                .and_then(Value::as_str)
                .is_some_and(|message| message == status_message)
            {
                let unchanged = handler.get("type") == Some(&Value::String("command".to_owned()))
                    && handler.get("command") == Some(&Value::String(command.to_owned()))
                    && handler.get("timeout") == Some(&Value::Number(timeout.into()));
                *handler = managed_handler(command, status_message, timeout)
                    .as_object()
                    .cloned()
                    .unwrap_or_default();
                return Ok(if unchanged {
                    HookChange::AlreadyPresent
                } else {
                    HookChange::Repaired
                });
            }
        }
    }
    let mut group = Map::new();
    if let Some(matcher) = matcher {
        group.insert("matcher".to_owned(), Value::String(matcher.to_owned()));
    }
    group.insert(
        "hooks".to_owned(),
        Value::Array(vec![managed_handler(command, status_message, timeout)]),
    );
    groups.push(Value::Object(group));
    Ok(HookChange::Installed)
}

fn inspect_json_event(
    document: &Value,
    event: &str,
    status_message: &str,
) -> Result<HookChange, HookError> {
    let groups = document
        .get("hooks")
        .and_then(Value::as_object)
        .and_then(|hooks| hooks.get(event));
    let Some(groups) = groups else {
        return Ok(HookChange::AlreadyAbsent);
    };
    let Some(groups) = groups.as_array() else {
        return Err(HookError {
            message: format!("{event} hooks must be an array"),
            help: "Repair the hook configuration before inspecting it again.".to_owned(),
        });
    };
    let found = groups.iter().any(|group| {
        group
            .get("hooks")
            .and_then(Value::as_array)
            .is_some_and(|handlers| {
                handlers.iter().any(|handler| {
                    handler
                        .get("statusMessage")
                        .and_then(Value::as_str)
                        .is_some_and(|message| message == status_message)
                })
            })
    });
    Ok(if found {
        HookChange::AlreadyPresent
    } else {
        HookChange::AlreadyAbsent
    })
}

fn remove_json_event(
    document: &mut Value,
    event: &str,
    status_message: &str,
) -> Result<HookChange, HookError> {
    let groups = event_groups(document, event)?;
    let mut removed = false;
    for group in groups.iter_mut() {
        let Some(group) = group.as_object_mut() else {
            continue;
        };
        let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
            continue;
        };
        let before = handlers.len();
        handlers.retain(|handler| {
            handler
                .get("statusMessage")
                .and_then(Value::as_str)
                .is_none_or(|message| message != status_message)
        });
        removed |= handlers.len() != before;
    }
    groups.retain(|group| {
        group
            .get("hooks")
            .and_then(Value::as_array)
            .is_none_or(|handlers| !handlers.is_empty())
    });
    Ok(if removed {
        HookChange::Removed
    } else {
        HookChange::AlreadyAbsent
    })
}

fn event_groups<'a>(document: &'a mut Value, event: &str) -> Result<&'a mut Vec<Value>, HookError> {
    let root = document.as_object_mut().ok_or_else(|| HookError {
        message: "hook configuration must be a JSON object".to_owned(),
        help: "Repair the hook configuration before running setup.".to_owned(),
    })?;
    let hooks = root
        .entry("hooks".to_owned())
        .or_insert_with(|| Value::Object(Map::new()));
    let hooks = hooks.as_object_mut().ok_or_else(|| HookError {
        message: "hook configuration field `hooks` must be an object".to_owned(),
        help: "Repair the hook configuration before running setup.".to_owned(),
    })?;
    let event_groups = hooks
        .entry(event.to_owned())
        .or_insert_with(|| Value::Array(Vec::new()));
    event_groups.as_array_mut().ok_or_else(|| HookError {
        message: format!("{event} hooks must be an array"),
        help: "Repair the hook configuration before running setup.".to_owned(),
    })
}

fn managed_handler(command: &str, status_message: &str, timeout: u64) -> Value {
    json!({
        "type": "command",
        "command": command,
        "timeout": timeout,
        "statusMessage": status_message,
    })
}

fn combine_changes(first: HookChange, second: HookChange) -> HookChange {
    if matches!(first, HookChange::Installed) || matches!(second, HookChange::Installed) {
        HookChange::Installed
    } else if matches!(first, HookChange::Repaired) || matches!(second, HookChange::Repaired) {
        HookChange::Repaired
    } else if matches!(first, HookChange::Removed) || matches!(second, HookChange::Removed) {
        HookChange::Removed
    } else if matches!(first, HookChange::AlreadyPresent)
        || matches!(second, HookChange::AlreadyPresent)
    {
        HookChange::AlreadyPresent
    } else {
        HookChange::AlreadyAbsent
    }
}

fn combine_inspection(first: HookChange, second: HookChange) -> HookChange {
    if matches!(first, HookChange::AlreadyPresent) && matches!(second, HookChange::AlreadyPresent) {
        HookChange::AlreadyPresent
    } else if matches!(first, HookChange::AlreadyAbsent)
        && matches!(second, HookChange::AlreadyAbsent)
    {
        HookChange::AlreadyAbsent
    } else {
        HookChange::Repaired
    }
}

fn ensure_codex_hooks_feature(path: &Path) -> Result<bool, HookError> {
    let content = if path.exists() {
        fs::read_to_string(path).map_err(|_| read_error(path))?
    } else {
        String::new()
    };
    let mut document = content.parse::<DocumentMut>().map_err(|_| HookError {
        message: format!(
            "could not parse Codex configuration at {}",
            display_path(path)
        ),
        help: "Repair config.toml before running hook setup again.".to_owned(),
    })?;
    if !document.as_table().contains_key("features") {
        document
            .as_table_mut()
            .insert("features", Item::Table(Table::new()));
    }
    let Some(features) = document
        .as_table_mut()
        .get_mut("features")
        .and_then(Item::as_table_mut)
    else {
        return Err(HookError {
            message: "Codex configuration field `features` must be a table".to_owned(),
            help: "Repair config.toml before running hook setup again.".to_owned(),
        });
    };
    if features.get("hooks").and_then(Item::as_bool) == Some(true) {
        return Ok(false);
    }
    features["hooks"] = value(true);
    write_if_changed(path, &document.to_string())
}

fn manage_plugin(
    path: &Path,
    action: SetupAction,
    executable: &HookExecutable,
) -> Result<HookChange, HookError> {
    match action {
        SetupAction::Inspect => {
            if !path.exists() {
                return Ok(HookChange::AlreadyAbsent);
            }
            let content = fs::read_to_string(path).map_err(|_| read_error(path))?;
            if content.contains(PLUGIN_MARKER) {
                Ok(HookChange::AlreadyPresent)
            } else {
                Err(unmanaged_plugin_error(path))
            }
        }
        SetupAction::Install => {
            let content = opencode_plugin(executable)?;
            if path.exists() {
                let existing = fs::read_to_string(path).map_err(|_| read_error(path))?;
                if !existing.contains(PLUGIN_MARKER) {
                    return Err(unmanaged_plugin_error(path));
                }
                return Ok(if write_if_changed(path, &content)? {
                    HookChange::Repaired
                } else {
                    HookChange::AlreadyPresent
                });
            }
            write_if_changed(path, &content)?;
            Ok(HookChange::Installed)
        }
        SetupAction::Remove => {
            if !path.exists() {
                return Ok(HookChange::AlreadyAbsent);
            }
            let content = fs::read_to_string(path).map_err(|_| read_error(path))?;
            if !content.contains(PLUGIN_MARKER) {
                return Err(unmanaged_plugin_error(path));
            }
            fs::remove_file(path).map_err(|_| HookError {
                message: format!("could not remove OpenCode plugin at {}", display_path(path)),
                help: "Check the file permissions and rerun hook setup.".to_owned(),
            })?;
            Ok(HookChange::Removed)
        }
    }
}

fn opencode_plugin(executable: &HookExecutable) -> Result<String, HookError> {
    let command = serde_json::to_string(&executable.command).map_err(|_| HookError {
        message: "could not encode the cargo-axi executable path".to_owned(),
        help: "Rerun hook setup with a valid cargo-axi executable.".to_owned(),
    })?;
    Ok(format!(
        r#"// {PLUGIN_MARKER}
import {{ spawnSync }} from "node:child_process";

const CARGO_AXI = {command};
const cache = new Map();
const completedSessions = new Set();

function workspaceContext(directory) {{
  if (cache.has(directory)) return cache.get(directory);
  const result = spawnSync(CARGO_AXI, ["session", "start"], {{
    cwd: directory,
    encoding: "utf8",
    timeout: 10000,
    windowsHide: true,
  }});
  if (result.status !== 0 || !result.stdout.trim()) return "";
  const context = `cargo-axi workspace context:\n${{result.stdout.trim()}}`;
  cache.set(directory, context);
  return context;
}}

function recordSessionEnd(directory) {{
  spawnSync(CARGO_AXI, ["session", "end"], {{
    cwd: directory,
    encoding: "utf8",
    timeout: 3000,
    windowsHide: true,
  }});
}}

export const CargoAxiWorkspaceContext = async ({{ directory }}) => ({{
  "experimental.chat.system.transform": async (_input, output) => {{
    const context = workspaceContext(directory);
    if (context) output.system.push(context);
  }},
  event: async ({{ event }}) => {{
    if (event.type !== "session.idle") return;
    const sessionId = event.properties?.sessionID ?? "unknown";
    const key = `${{directory}}:${{sessionId}}`;
    if (completedSessions.has(key)) return;
    completedSessions.add(key);
    recordSessionEnd(directory);
    cache.delete(directory);
  }},
}});
"#
    ))
}

fn write_if_changed(path: &Path, content: &str) -> Result<bool, HookError> {
    if fs::read_to_string(path).ok().as_deref() == Some(content) {
        return Ok(false);
    }
    let parent = path.parent().ok_or_else(|| HookError {
        message: format!(
            "could not determine parent directory for {}",
            display_path(path)
        ),
        help: "Rerun hook setup from a normal filesystem path.".to_owned(),
    })?;
    fs::create_dir_all(parent).map_err(|_| HookError {
        message: format!("could not create hook directory {}", display_path(parent)),
        help: "Check filesystem permissions and rerun hook setup.".to_owned(),
    })?;
    fs::write(path, content).map_err(|_| HookError {
        message: format!(
            "could not write hook configuration at {}",
            display_path(path)
        ),
        help: "Check filesystem permissions and rerun hook setup.".to_owned(),
    })?;
    Ok(true)
}

fn home_dir() -> Result<PathBuf, HookError> {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or_else(|| HookError {
            message: "could not determine the user home directory".to_owned(),
            help: "Use `--scope project` or set HOME/USERPROFILE before running setup.".to_owned(),
        })
}

fn home_path(home: Option<&Path>, suffix: &str) -> Result<PathBuf, HookError> {
    home.map(|home| home.join(suffix)).ok_or_else(|| HookError {
        message: "could not determine the user home directory".to_owned(),
        help: "Use `--scope project` or set HOME/USERPROFILE before running setup.".to_owned(),
    })
}

fn opencode_config_dir(home: Option<&Path>) -> Result<PathBuf, HookError> {
    if let Some(config) = env::var_os("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(config).join("opencode"));
    }
    home.map(|home| home.join(".config/opencode"))
        .ok_or_else(|| HookError {
            message: "could not determine the OpenCode configuration directory".to_owned(),
            help: "Use `--scope project` or set HOME/USERPROFILE before running setup.".to_owned(),
        })
}

fn read_error(path: &Path) -> HookError {
    HookError {
        message: format!(
            "could not read hook configuration at {}",
            display_path(path)
        ),
        help: "Check the file permissions and rerun hook setup.".to_owned(),
    }
}

fn invalid_json(path: &Path) -> HookError {
    HookError {
        message: format!("could not parse hook JSON at {}", display_path(path)),
        help: "Repair the JSON file before running hook setup again.".to_owned(),
    }
}

fn unmanaged_plugin_error(path: &Path) -> HookError {
    HookError {
        message: format!(
            "refusing to overwrite unmanaged OpenCode plugin at {}",
            display_path(path)
        ),
        help: "Move or remove that file, then rerun hook setup.".to_owned(),
    }
}

fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HookChange {
    Installed,
    Repaired,
    AlreadyPresent,
    Removed,
    AlreadyAbsent,
}

impl HookChange {
    fn name(self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Repaired => "repaired",
            Self::AlreadyPresent => "already_present",
            Self::Removed => "removed",
            Self::AlreadyAbsent => "already_absent",
        }
    }
}

struct HookExecutable {
    command: String,
    shell_command: String,
    display: String,
}

impl HookExecutable {
    fn resolve(executable: &Path) -> Self {
        let absolute = executable
            .canonicalize()
            .unwrap_or_else(|_| executable.to_path_buf());
        let use_path = find_path_binary("cargo-axi")
            .and_then(|candidate| candidate.canonicalize().ok())
            .is_some_and(|candidate| candidate == absolute);
        let command = if use_path {
            "cargo-axi".to_owned()
        } else {
            absolute.to_string_lossy().into_owned()
        };
        Self {
            shell_command: shell_quote(&command),
            display: command.clone(),
            command,
        }
    }

    fn session_start_command(&self) -> String {
        format!("{} session start", self.shell_command)
    }

    fn session_end_command(&self) -> String {
        format!("{} session end", self.shell_command)
    }
}

fn find_path_binary(name: &str) -> Option<PathBuf> {
    let names: Vec<String> = if cfg!(windows) {
        vec![format!("{name}.exe"), name.to_owned()]
    } else {
        vec![name.to_owned()]
    };
    env::var_os("PATH").and_then(|path| {
        env::split_paths(&path).find_map(|directory| {
            names
                .iter()
                .map(|name| directory.join(name))
                .find(|candidate| candidate.is_file())
        })
    })
}

fn shell_quote(value: &str) -> String {
    if cfg!(windows) {
        format!("\"{}\"", value.replace('"', "\\\""))
    } else if value
        .chars()
        .all(|character| character.is_ascii_alphanumeric() || "_+-./".contains(character))
    {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use serde_json::Value;
    use tempfile::tempdir;

    use crate::cli::{HookApp, HookScope, SetupAction, SetupHooksOptions};

    use super::execute;

    fn temporary_workspace() -> tempfile::TempDir {
        let workspace = tempdir().unwrap();
        fs::create_dir_all(workspace.path().join("src")).unwrap();
        fs::write(
            workspace.path().join("Cargo.toml"),
            "[package]\nname = \"hook-fixture\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        )
        .unwrap();
        fs::write(workspace.path().join("src/lib.rs"), "pub fn ready() {}\n").unwrap();
        workspace
    }

    fn options(action: SetupAction) -> SetupHooksOptions {
        SetupHooksOptions {
            action,
            apps: vec![HookApp::Claude, HookApp::Codex, HookApp::OpenCode],
            scope: HookScope::Project,
        }
    }

    #[test]
    fn project_hooks_are_idempotent_repairable_and_removable() {
        let workspace = temporary_workspace();
        let first = execute(
            &options(SetupAction::Install),
            workspace.path(),
            Path::new("/opt/axi-one"),
        )
        .unwrap();
        assert!(first.hooks.iter().all(|hook| hook.status == "installed"));

        let claude: Value = serde_json::from_str(
            &fs::read_to_string(workspace.path().join(".claude/settings.local.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            claude["hooks"]["SessionStart"][0]["hooks"][0]["timeout"],
            10
        );
        assert_eq!(claude["hooks"]["SessionEnd"][0]["hooks"][0]["timeout"], 3);
        assert!(
            claude["hooks"]["SessionEnd"][0]["hooks"][0]["command"]
                .as_str()
                .unwrap()
                .contains("session end")
        );
        assert!(
            fs::read_to_string(workspace.path().join(".codex/config.toml"))
                .unwrap()
                .contains("hooks = true")
        );
        assert!(
            fs::read_to_string(workspace.path().join(".opencode/plugins/cargo-axi.js"))
                .unwrap()
                .contains("session.idle")
        );

        let repaired = execute(
            &options(SetupAction::Install),
            workspace.path(),
            Path::new("/opt/axi-two"),
        )
        .unwrap();
        assert!(repaired.hooks.iter().all(|hook| hook.status == "repaired"));

        let inspected = execute(
            &options(SetupAction::Inspect),
            workspace.path(),
            Path::new("/opt/axi-two"),
        )
        .unwrap();
        assert!(
            inspected
                .hooks
                .iter()
                .all(|hook| hook.status == "already_present")
        );

        let removed = execute(
            &options(SetupAction::Remove),
            workspace.path(),
            Path::new("/opt/axi-two"),
        )
        .unwrap();
        assert!(removed.hooks.iter().all(|hook| hook.status == "removed"));
        assert!(
            !workspace
                .path()
                .join(".opencode/plugins/cargo-axi.js")
                .exists()
        );
    }
}
