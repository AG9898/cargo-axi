//! Declared command metadata and strict argument validation.

/// Parsed command that the process boundary can execute.
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Home,
    Packages {
        limit: usize,
        full: bool,
    },
    Package {
        package: String,
        full: bool,
    },
    Features {
        package: String,
        full: bool,
    },
    Validation {
        kind: ValidationKind,
        options: ValidationOptions,
    },
    Session(SessionAction),
    SetupHooks(SetupHooksOptions),
    Help(HelpTopic),
}

/// Explicit hook lifecycle operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupAction {
    Install,
    Inspect,
    Remove,
}

/// Lifecycle actions used only by explicitly installed session integrations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAction {
    Start,
    End,
    Clear,
}

impl SetupAction {
    pub fn name(self) -> &'static str {
        match self {
            Self::Install => "install",
            Self::Inspect => "inspect",
            Self::Remove => "remove",
        }
    }
}

/// Supported agent integrations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HookApp {
    Claude,
    Codex,
    OpenCode,
}

impl HookApp {
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
        }
    }
}

/// Scope of an explicitly installed integration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookScope {
    Project,
    User,
}

impl HookScope {
    pub fn name(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::User => "user",
        }
    }
}

/// Fully validated hook setup arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupHooksOptions {
    pub action: SetupAction,
    pub apps: Vec<HookApp>,
    pub scope: HookScope,
}

/// Validation commands supported in v0.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationKind {
    Check,
    Clippy,
}

impl ValidationKind {
    pub fn command_name(self) -> &'static str {
        match self {
            Self::Check => "check",
            Self::Clippy => "clippy",
        }
    }

    pub fn cargo_subcommand(self) -> &'static str {
        self.command_name()
    }
}

/// The only validation options that may be passed through to Cargo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationOptions {
    pub selection: Selection,
    pub features: Vec<String>,
    pub all_features: bool,
    pub no_default_features: bool,
    pub full: bool,
    pub allow_lock_update: bool,
}

/// Cargo package selection declared by the v0.1 contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    Default,
    Package(String),
    Workspace,
}

impl ValidationOptions {
    pub fn scope(&self) -> String {
        match &self.selection {
            Selection::Default => "Cargo default selection".to_owned(),
            Selection::Package(package) => format!("package `{package}` (including dependencies)"),
            Selection::Workspace => "workspace".to_owned(),
        }
    }

    pub fn invocation(&self, kind: ValidationKind, include_full: bool) -> String {
        let mut arguments = vec![
            "cargo".to_owned(),
            "axi".to_owned(),
            kind.command_name().to_owned(),
        ];
        match &self.selection {
            Selection::Default => {}
            Selection::Package(package) => {
                arguments.push("--package".to_owned());
                arguments.push(shell_word(package));
            }
            Selection::Workspace => arguments.push("--workspace".to_owned()),
        }
        for feature in &self.features {
            arguments.push("--features".to_owned());
            arguments.push(shell_word(feature));
        }
        if self.all_features {
            arguments.push("--all-features".to_owned());
        }
        if self.no_default_features {
            arguments.push("--no-default-features".to_owned());
        }
        if self.allow_lock_update {
            arguments.push("--allow-lock-update".to_owned());
        }
        if include_full {
            arguments.push("--full".to_owned());
        }
        arguments.join(" ")
    }
}

/// The command help page to render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpTopic {
    TopLevel,
    Packages,
    Package,
    Features,
    Check,
    Clippy,
    Session,
    SetupHooks,
}

/// A parse failure that is safe to expose to the agent.
#[derive(Debug, PartialEq, Eq)]
pub struct UsageError {
    pub message: String,
    pub help: String,
}

/// Canonical metadata shared by help output and future skill generation.
#[derive(Debug, Clone, Copy)]
pub struct CommandSpec {
    pub command: &'static str,
    pub description: &'static str,
    pub usage: &'static str,
    pub flags: &'static [&'static str],
    pub examples: &'static [&'static str],
}

const TOP_LEVEL_SPEC: CommandSpec = CommandSpec {
    command: "cargo axi",
    description: "Inspect and validate the Rust workspace in the current directory",
    usage: "cargo axi [command]",
    flags: &["--help"],
    examples: &[
        "cargo axi",
        "cargo axi packages",
        "cargo axi package <package>",
    ],
};

const PACKAGES_SPEC: CommandSpec = CommandSpec {
    command: "cargo axi packages",
    description: "List workspace packages",
    usage: "cargo axi packages [--limit <N>] [--full]",
    flags: &["--limit <N> (default: 100)", "--full", "--help"],
    examples: &[
        "cargo axi packages",
        "cargo axi packages --limit 25",
        "cargo axi packages --full",
    ],
};

const PACKAGE_SPEC: CommandSpec = CommandSpec {
    command: "cargo axi package",
    description: "Inspect one workspace package",
    usage: "cargo axi package <package> [--full]",
    flags: &["--full", "--help"],
    examples: &["cargo axi package api", "cargo axi package api --full"],
};

const FEATURES_SPEC: CommandSpec = CommandSpec {
    command: "cargo axi features",
    description: "Inspect feature names and what they enable",
    usage: "cargo axi features <package> [--full]",
    flags: &["--full", "--help"],
    examples: &["cargo axi features api", "cargo axi features api --full"],
};

const CHECK_SPEC: CommandSpec = CommandSpec {
    command: "cargo axi check",
    description: "Run source validation with normalized compiler diagnostics",
    usage: "cargo axi check [--package <name> | --workspace] [features] [--full]",
    flags: &[
        "--package <name>",
        "--workspace",
        "--features <features>",
        "--all-features",
        "--no-default-features",
        "--allow-lock-update",
        "--full",
        "--help",
    ],
    examples: &[
        "cargo axi check",
        "cargo axi check --workspace",
        "cargo axi check --package api --features http",
    ],
};

const CLIPPY_SPEC: CommandSpec = CommandSpec {
    command: "cargo axi clippy",
    description: "Run Clippy with normalized compiler diagnostics",
    usage: "cargo axi clippy [--package <name> | --workspace] [features] [--full]",
    flags: &[
        "--package <name>",
        "--workspace",
        "--features <features>",
        "--all-features",
        "--no-default-features",
        "--allow-lock-update",
        "--full",
        "--help",
    ],
    examples: &[
        "cargo axi clippy",
        "cargo axi clippy --workspace",
        "cargo axi clippy --package api --all-features",
    ],
};

const SESSION_SPEC: CommandSpec = CommandSpec {
    command: "cargo axi session",
    description: "Record or clear the compact summary used by opt-in session hooks",
    usage: "cargo axi session <start|end|clear>",
    flags: &["--help"],
    examples: &[
        "cargo axi session start",
        "cargo axi session end",
        "cargo axi session clear",
    ],
};

const SETUP_HOOKS_SPEC: CommandSpec = CommandSpec {
    command: "cargo axi setup hooks",
    description: "Install, repair, inspect, or remove opt-in agent session integrations",
    usage: "cargo axi setup hooks <install|inspect|remove> --app <claude|codex|opencode|all> [--scope <project|user>]",
    flags: &[
        "--app <name> (required; repeatable)",
        "--scope <project|user> (default: project)",
        "--help",
    ],
    examples: &[
        "cargo axi setup hooks install --app all --scope project",
        "cargo axi setup hooks inspect --app codex",
        "cargo axi setup hooks remove --app claude --scope user",
    ],
};

/// Returns the canonical metadata for a help page.
pub fn spec(topic: HelpTopic) -> &'static CommandSpec {
    match topic {
        HelpTopic::TopLevel => &TOP_LEVEL_SPEC,
        HelpTopic::Packages => &PACKAGES_SPEC,
        HelpTopic::Package => &PACKAGE_SPEC,
        HelpTopic::Features => &FEATURES_SPEC,
        HelpTopic::Check => &CHECK_SPEC,
        HelpTopic::Clippy => &CLIPPY_SPEC,
        HelpTopic::Session => &SESSION_SPEC,
        HelpTopic::SetupHooks => &SETUP_HOOKS_SPEC,
    }
}

/// Returns the implemented command pages in presentation order.
pub fn implemented_specs() -> &'static [CommandSpec] {
    &[
        PACKAGES_SPEC,
        PACKAGE_SPEC,
        FEATURES_SPEC,
        CHECK_SPEC,
        CLIPPY_SPEC,
        SESSION_SPEC,
        SETUP_HOOKS_SPEC,
    ]
}

/// Static command reference embedded in the installable Agent Skill.
#[cfg(test)]
pub fn skill_command_reference() -> String {
    let mut reference = String::from("## Command reference\n");
    for spec in implemented_specs() {
        reference.push_str(&format!(
            "\n### `{}`\n\n{}\n\n",
            spec.command, spec.description
        ));
        reference.push_str(&format!("Usage: `{}`\n\n", spec.usage));
        reference.push_str("Flags:\n\n");
        for flag in spec.flags {
            reference.push_str(&format!("- `{flag}`\n"));
        }
        reference.push_str("\nExamples:\n\n");
        for example in spec.examples {
            reference.push_str(&format!("- `{example}`\n"));
        }
    }
    reference
}

/// Parses only the arguments owned by `cargo axi`.
pub fn parse(args: &[String]) -> Result<Command, UsageError> {
    let Some(command) = args.first().map(String::as_str) else {
        return Ok(Command::Home);
    };

    match command {
        "--help" | "-h" => {
            if args.len() == 1 {
                Ok(Command::Help(HelpTopic::TopLevel))
            } else {
                Err(unexpected_argument("cargo axi", &args[1]))
            }
        }
        "packages" => parse_packages(&args[1..]),
        "package" => parse_named_package(&args[1..], HelpTopic::Package, "cargo axi package"),
        "features" => parse_named_package(&args[1..], HelpTopic::Features, "cargo axi features"),
        "check" => parse_validation(&args[1..], ValidationKind::Check),
        "clippy" => parse_validation(&args[1..], ValidationKind::Clippy),
        "session" => parse_session(&args[1..]),
        "setup" => parse_setup(&args[1..]),
        unknown => Err(UsageError {
            message: format!("unknown command `{unknown}` for `cargo axi`"),
            help: "Run `cargo axi --help` to see available commands.".to_owned(),
        }),
    }
}

fn parse_session(args: &[String]) -> Result<Command, UsageError> {
    if requests_help(args) {
        return Ok(Command::Help(HelpTopic::Session));
    }
    let Some(action) = args.first().map(String::as_str) else {
        return Err(UsageError {
            message: "missing session action".to_owned(),
            help: usage_help(HelpTopic::Session),
        });
    };
    if args.len() > 1 {
        return Err(unexpected_argument("cargo axi session", &args[1]));
    }
    let action = match action {
        "start" => SessionAction::Start,
        "end" => SessionAction::End,
        "clear" => SessionAction::Clear,
        unknown => {
            return Err(UsageError {
                message: format!("unknown session action `{unknown}`"),
                help: usage_help(HelpTopic::Session),
            });
        }
    };
    Ok(Command::Session(action))
}

fn parse_setup(args: &[String]) -> Result<Command, UsageError> {
    if requests_help(args) {
        return Ok(Command::Help(HelpTopic::SetupHooks));
    }
    let Some(area) = args.first() else {
        return Err(UsageError {
            message: "missing required setup area `hooks`".to_owned(),
            help: "Run `cargo axi setup hooks --help` for valid arguments.".to_owned(),
        });
    };
    if area != "hooks" {
        return Err(UsageError {
            message: format!("unknown setup area `{area}`"),
            help: "Run `cargo axi setup hooks --help` for valid arguments.".to_owned(),
        });
    }
    parse_setup_hooks(&args[1..])
}

fn parse_setup_hooks(args: &[String]) -> Result<Command, UsageError> {
    if requests_help(args) {
        return Ok(Command::Help(HelpTopic::SetupHooks));
    }
    let Some(action) = args.first().map(String::as_str) else {
        return Err(UsageError {
            message: "missing hook setup action".to_owned(),
            help: usage_help(HelpTopic::SetupHooks),
        });
    };
    let action = match action {
        "install" => SetupAction::Install,
        "inspect" => SetupAction::Inspect,
        "remove" => SetupAction::Remove,
        unknown => {
            return Err(UsageError {
                message: format!("unknown hook setup action `{unknown}`"),
                help: usage_help(HelpTopic::SetupHooks),
            });
        }
    };

    let mut apps = Vec::new();
    let mut scope = HookScope::Project;
    let mut scope_seen = false;
    let mut index = 1;
    while let Some(argument) = args.get(index) {
        match argument.as_str() {
            "--app" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(value_required("--app", HelpTopic::SetupHooks));
                };
                add_hook_app(&mut apps, value)?;
                index += 1;
            }
            value if value.starts_with("--app=") => add_hook_app(&mut apps, &value[6..])?,
            "--scope" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(value_required("--scope", HelpTopic::SetupHooks));
                };
                scope = parse_scope(value)?;
                if scope_seen {
                    return Err(duplicate_flag("--scope", HelpTopic::SetupHooks));
                }
                scope_seen = true;
                index += 1;
            }
            value if value.starts_with("--scope=") => {
                scope = parse_scope(&value[8..])?;
                if scope_seen {
                    return Err(duplicate_flag("--scope", HelpTopic::SetupHooks));
                }
                scope_seen = true;
            }
            value if value.starts_with('-') => {
                return Err(unknown_flag(HelpTopic::SetupHooks, value));
            }
            value => return Err(unexpected_argument("cargo axi setup hooks", value)),
        }
        index += 1;
    }
    if apps.is_empty() {
        return Err(UsageError {
            message: "`--app` is required for hook setup".to_owned(),
            help: usage_help(HelpTopic::SetupHooks),
        });
    }
    apps.sort();
    apps.dedup();

    Ok(Command::SetupHooks(SetupHooksOptions {
        action,
        apps,
        scope,
    }))
}

fn parse_validation(args: &[String], kind: ValidationKind) -> Result<Command, UsageError> {
    let topic = validation_topic(kind);
    if requests_help(args) {
        return Ok(Command::Help(topic));
    }

    let mut package = None;
    let mut workspace = false;
    let mut features = Vec::new();
    let mut all_features = false;
    let mut no_default_features = false;
    let mut full = false;
    let mut allow_lock_update = false;
    let mut index = 0;

    while let Some(argument) = args.get(index) {
        match argument.as_str() {
            "--package" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(value_required("--package", topic));
                };
                set_package(&mut package, workspace, value, topic)?;
                index += 1;
            }
            value if value.starts_with("--package=") => {
                set_package(&mut package, workspace, &value[10..], topic)?;
            }
            "--workspace" => {
                if workspace {
                    return Err(duplicate_flag("--workspace", topic));
                }
                if package.is_some() {
                    return Err(selection_conflict(topic));
                }
                workspace = true;
            }
            "--features" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(value_required("--features", topic));
                };
                push_feature(&mut features, value, topic)?;
                index += 1;
            }
            value if value.starts_with("--features=") => {
                push_feature(&mut features, &value[11..], topic)?;
            }
            "--all-features" => {
                if all_features {
                    return Err(duplicate_flag("--all-features", topic));
                }
                all_features = true;
            }
            "--no-default-features" => {
                if no_default_features {
                    return Err(duplicate_flag("--no-default-features", topic));
                }
                no_default_features = true;
            }
            "--full" => {
                if full {
                    return Err(duplicate_flag("--full", topic));
                }
                full = true;
            }
            "--allow-lock-update" => {
                if allow_lock_update {
                    return Err(duplicate_flag("--allow-lock-update", topic));
                }
                allow_lock_update = true;
            }
            value if value.starts_with('-') => return Err(unknown_flag(topic, value)),
            value => {
                return Err(unexpected_argument(
                    &format!("cargo axi {}", kind.command_name()),
                    value,
                ));
            }
        }
        index += 1;
    }

    let selection = match (package, workspace) {
        (Some(package), false) => Selection::Package(package),
        (None, true) => Selection::Workspace,
        (None, false) => Selection::Default,
        (Some(_), true) => unreachable!("selection conflict is validated while parsing"),
    };

    Ok(Command::Validation {
        kind,
        options: ValidationOptions {
            selection,
            features,
            all_features,
            no_default_features,
            full,
            allow_lock_update,
        },
    })
}

fn parse_packages(args: &[String]) -> Result<Command, UsageError> {
    if requests_help(args) {
        return Ok(Command::Help(HelpTopic::Packages));
    }

    let mut limit = 100;
    let mut full = false;
    let mut index = 0;

    while let Some(argument) = args.get(index) {
        match argument.as_str() {
            "--full" => {
                if full {
                    return Err(UsageError {
                        message: "`--full` may only be provided once".to_owned(),
                        help: usage_help(HelpTopic::Packages),
                    });
                }
                full = true;
            }
            "--limit" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(UsageError {
                        message: "`--limit` requires a positive integer".to_owned(),
                        help: usage_help(HelpTopic::Packages),
                    });
                };
                limit = parse_limit(value)?;
                index += 1;
            }
            value if value.starts_with("--limit=") => {
                limit = parse_limit(&value[8..])?;
            }
            value if value.starts_with('-') => {
                return Err(unknown_flag(HelpTopic::Packages, value));
            }
            value => return Err(unexpected_argument("cargo axi packages", value)),
        }
        index += 1;
    }

    Ok(Command::Packages { limit, full })
}

fn parse_named_package(
    args: &[String],
    topic: HelpTopic,
    command: &'static str,
) -> Result<Command, UsageError> {
    if requests_help(args) {
        return Ok(Command::Help(topic));
    }

    let mut package = None;
    let mut full = false;

    for argument in args {
        match argument.as_str() {
            "--full" => {
                if full {
                    return Err(UsageError {
                        message: "`--full` may only be provided once".to_owned(),
                        help: usage_help(topic),
                    });
                }
                full = true;
            }
            value if value.starts_with('-') => return Err(unknown_flag(topic, value)),
            value if package.is_none() => package = Some(value.to_owned()),
            value => return Err(unexpected_argument(command, value)),
        }
    }

    let Some(package) = package else {
        return Err(UsageError {
            message: "missing required argument `<package>`".to_owned(),
            help: usage_help(topic),
        });
    };

    match topic {
        HelpTopic::Package => Ok(Command::Package { package, full }),
        HelpTopic::Features => Ok(Command::Features { package, full }),
        HelpTopic::TopLevel
        | HelpTopic::Packages
        | HelpTopic::Check
        | HelpTopic::Clippy
        | HelpTopic::Session
        | HelpTopic::SetupHooks => {
            unreachable!("named package parser has a package topic")
        }
    }
}

fn parse_limit(value: &str) -> Result<usize, UsageError> {
    match value.parse::<usize>() {
        Ok(limit) if limit > 0 => Ok(limit),
        _ => Err(UsageError {
            message: format!("`--limit` must be a positive integer; received `{value}`"),
            help: usage_help(HelpTopic::Packages),
        }),
    }
}

fn requests_help(args: &[String]) -> bool {
    args.iter()
        .any(|argument| matches!(argument.as_str(), "--help" | "-h"))
}

fn unexpected_argument(command: &str, argument: &str) -> UsageError {
    UsageError {
        message: format!("unexpected argument `{argument}` for `{command}`"),
        help: format!("Run `{command} --help` for valid arguments."),
    }
}

fn unknown_flag(topic: HelpTopic, flag: &str) -> UsageError {
    let spec = spec(topic);
    UsageError {
        message: format!("unknown flag `{flag}` for `{}`", spec.command),
        help: format!(
            "valid flags for `{}`: {}",
            spec.command,
            spec.flags.join(", ")
        ),
    }
}

fn validation_topic(kind: ValidationKind) -> HelpTopic {
    match kind {
        ValidationKind::Check => HelpTopic::Check,
        ValidationKind::Clippy => HelpTopic::Clippy,
    }
}

fn set_package(
    package: &mut Option<String>,
    workspace: bool,
    value: &str,
    topic: HelpTopic,
) -> Result<(), UsageError> {
    if value.is_empty() || value.starts_with('-') {
        return Err(value_required("--package", topic));
    }
    if workspace {
        return Err(selection_conflict(topic));
    }
    if package.is_some() {
        return Err(duplicate_flag("--package", topic));
    }
    *package = Some(value.to_owned());
    Ok(())
}

fn push_feature(
    features: &mut Vec<String>,
    value: &str,
    topic: HelpTopic,
) -> Result<(), UsageError> {
    if value.is_empty() || value.starts_with('-') {
        return Err(value_required("--features", topic));
    }
    features.push(value.to_owned());
    Ok(())
}

fn value_required(flag: &str, topic: HelpTopic) -> UsageError {
    UsageError {
        message: format!("`{flag}` requires a value"),
        help: usage_help(topic),
    }
}

fn duplicate_flag(flag: &str, topic: HelpTopic) -> UsageError {
    UsageError {
        message: format!("`{flag}` may only be provided once"),
        help: usage_help(topic),
    }
}

fn selection_conflict(topic: HelpTopic) -> UsageError {
    UsageError {
        message: "`--package` cannot be combined with `--workspace`".to_owned(),
        help: usage_help(topic),
    }
}

fn add_hook_app(apps: &mut Vec<HookApp>, value: &str) -> Result<(), UsageError> {
    match value {
        "claude" => apps.push(HookApp::Claude),
        "codex" => apps.push(HookApp::Codex),
        "opencode" => apps.push(HookApp::OpenCode),
        "all" => apps.extend([HookApp::Claude, HookApp::Codex, HookApp::OpenCode]),
        _ => {
            return Err(UsageError {
                message: format!("unknown hook app `{value}`"),
                help: "valid hook apps: claude, codex, opencode, all".to_owned(),
            });
        }
    }
    Ok(())
}

fn parse_scope(value: &str) -> Result<HookScope, UsageError> {
    match value {
        "project" => Ok(HookScope::Project),
        "user" => Ok(HookScope::User),
        _ => Err(UsageError {
            message: format!("unknown hook scope `{value}`"),
            help: "valid hook scopes: project, user".to_owned(),
        }),
    }
}

fn usage_help(topic: HelpTopic) -> String {
    let spec = spec(topic);
    format!("Run `{} --help`; usage: {}", spec.command, spec.usage)
}

fn shell_word(value: &str) -> String {
    if !value.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "_+-.,/=:@".contains(character))
    {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Command, HelpTopic, HookApp, HookScope, SessionAction, SetupAction, SetupHooksOptions,
        parse,
    };

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn no_arguments_selects_home() {
        assert_eq!(parse(&[]), Ok(Command::Home));
    }

    #[test]
    fn packages_rejects_unknown_flags_before_workspace_loading() {
        let error = parse(&args(&["packages", "--limti", "10"])).unwrap_err();
        assert!(error.message.contains("unknown flag `--limti`"));
        assert!(error.help.contains("--limit <N>"));
    }

    #[test]
    fn command_help_is_always_available() {
        assert_eq!(
            parse(&args(&["features", "--help"])),
            Ok(Command::Help(HelpTopic::Features))
        );
    }

    #[test]
    fn package_requires_exactly_one_name() {
        let error = parse(&args(&["package", "api", "worker"])).unwrap_err();
        assert!(error.message.contains("unexpected argument `worker`"));
    }

    #[test]
    fn validation_rejects_conflicting_selection_without_running_cargo() {
        let error = parse(&args(&["check", "--workspace", "--package", "api"])).unwrap_err();
        assert!(error.message.contains("cannot be combined"));
    }

    #[test]
    fn validation_preserves_the_declared_feature_flags() {
        let command = parse(&args(&[
            "clippy",
            "--package",
            "api",
            "--features",
            "http,serde",
            "--no-default-features",
        ]))
        .unwrap();
        let Command::Validation { options, .. } = &command else {
            panic!("validation parser must return a validation command");
        };
        assert_eq!(options.scope(), "package `api` (including dependencies)");
        assert_eq!(
            command,
            Command::Validation {
                kind: super::ValidationKind::Clippy,
                options: super::ValidationOptions {
                    selection: super::Selection::Package("api".to_owned()),
                    features: vec!["http,serde".to_owned()],
                    all_features: false,
                    no_default_features: true,
                    full: false,
                    allow_lock_update: false,
                },
            }
        );
    }

    #[test]
    fn hook_setup_requires_an_explicit_app_and_normalizes_all() {
        let missing = parse(&args(&["setup", "hooks", "install"])).unwrap_err();
        assert!(missing.message.contains("`--app` is required"));

        let command = parse(&args(&[
            "setup", "hooks", "install", "--app", "all", "--scope", "user",
        ]))
        .unwrap();
        assert_eq!(
            command,
            Command::SetupHooks(SetupHooksOptions {
                action: SetupAction::Install,
                apps: vec![HookApp::Claude, HookApp::Codex, HookApp::OpenCode],
                scope: HookScope::User,
            })
        );
    }

    #[test]
    fn session_actions_are_exact_and_non_interactive() {
        assert_eq!(
            parse(&args(&["session", "end"])),
            Ok(Command::Session(SessionAction::End))
        );
        let error = parse(&args(&["session", "end", "later"])).unwrap_err();
        assert!(error.message.contains("unexpected argument `later`"));
    }
}
