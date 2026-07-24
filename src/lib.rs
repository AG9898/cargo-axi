//! Process boundary for the `cargo axi` Cargo subcommand.

pub mod cargo;
mod cli;
pub mod diagnostics;
pub mod hooks;
mod output;
pub mod session;
mod workspace;

use std::path::Path;

use serde::Serialize;

use crate::{
    cli::{Command, SessionAction},
    output::{
        ErrorResponse, FeaturesResponse, HelpResponse, HomeResponse, PackageResponse,
        PackagesResponse, ValidationResponse,
    },
    workspace::Workspace,
};

/// A fully rendered response for the process boundary.
#[derive(Debug)]
pub struct RunResult {
    /// The only data written to stdout.
    pub stdout: String,
    /// AXI's process status: 0 success, 1 application error, 2 usage error.
    pub exit_code: i32,
}

/// Runs one `cargo axi` invocation from a caller-provided current directory.
pub fn run(args: Vec<String>, current_dir: &Path, executable: &Path) -> RunResult {
    let command = match cli::parse(&args) {
        Ok(command) => command,
        Err(error) => return render_error(error.message, error.help, 2),
    };

    match command {
        Command::Help(topic) => render_success(HelpResponse::for_topic(topic)),
        Command::SetupHooks(options) => {
            match crate::hooks::execute(&options, current_dir, executable) {
                Ok(response) => render_success(response),
                Err(error) => render_error(error.message, error.help, 1),
            }
        }
        Command::Session(action) => match Workspace::load(current_dir) {
            Ok(workspace) => match action {
                SessionAction::Start => match crate::session::start(workspace.root()) {
                    Ok(previous) => {
                        render_success(HomeResponse::new(&workspace, executable, previous))
                    }
                    Err(_) => render_error(
                        "could not start cargo-axi session capture",
                        "Check the user state directory and rerun `cargo axi session start`.",
                        1,
                    ),
                },
                SessionAction::End => match crate::session::end(workspace.root()) {
                    Ok(response) => render_success(response),
                    Err(_) => render_error(
                        "could not finish cargo-axi session capture",
                        "Check the user state directory and rerun `cargo axi session end`.",
                        1,
                    ),
                },
                SessionAction::Clear => match crate::session::clear(workspace.root()) {
                    Ok(response) => render_success(response),
                    Err(_) => render_error(
                        "could not clear cargo-axi session capture",
                        "Check the user state directory and rerun `cargo axi session clear`.",
                        1,
                    ),
                },
            },
            Err(_) => render_error(
                "could not read Cargo workspace metadata",
                "Run `cargo axi session` from a valid Rust package or workspace.",
                1,
            ),
        },
        command => match Workspace::load(current_dir) {
            Ok(workspace) => run_workspace_command(command, &workspace, executable, current_dir),
            Err(_) => render_error(
                "could not read Cargo workspace metadata",
                "Run `cargo axi` from a valid Rust package or workspace.",
                1,
            ),
        },
    }
}

fn run_workspace_command(
    command: Command,
    workspace: &Workspace,
    executable: &Path,
    current_dir: &Path,
) -> RunResult {
    match command {
        Command::Home => render_success(HomeResponse::new(
            workspace,
            executable,
            crate::session::previous(workspace.root()),
        )),
        Command::Packages { limit, full } => {
            render_success(PackagesResponse::new(workspace, limit, full))
        }
        Command::Package { package, full } => match workspace.package(&package) {
            Some(package) => render_success(PackageResponse::new(package, full)),
            None => render_error(
                format!("package `{package}` is not a workspace member"),
                "Run `cargo axi packages` to list workspace packages.",
                1,
            ),
        },
        Command::Features { package, full } => match workspace.package(&package) {
            Some(package) => render_success(FeaturesResponse::new(package, full)),
            None => render_error(
                format!("package `{package}` is not a workspace member"),
                "Run `cargo axi packages` to list workspace packages.",
                1,
            ),
        },
        Command::Validation { kind, options } => {
            if let crate::cli::Selection::Package(package) = &options.selection {
                if workspace.package(package).is_none() {
                    return render_error(
                        format!("package `{package}` is not a workspace member"),
                        "Run `cargo axi packages` to list workspace packages.",
                        1,
                    );
                }
            }

            match crate::cargo::run(kind, &options, current_dir) {
                Ok(run) => {
                    let successful = run.successful;
                    let diagnostics = crate::diagnostics::normalize(&run.stdout, workspace.root());
                    let response = ValidationResponse::new(
                        kind,
                        &options,
                        successful,
                        run.duration,
                        diagnostics,
                        workspace.root().join("Cargo.lock").is_file(),
                    );
                    if let Some(summary) = response.check.as_ref().or(response.clippy.as_ref()) {
                        crate::session::record_validation(workspace.root(), kind, summary);
                    }
                    render(&response, if successful { 0 } else { 1 })
                }
                Err(_) => render_error(
                    "could not start Cargo validation",
                    "Ensure `cargo` is installed and available on PATH, then rerun the command.",
                    1,
                ),
            }
        }
        Command::SetupHooks(_) => unreachable!("hook setup is handled before workspace loading"),
        Command::Session(_) => unreachable!("session capture is handled before workspace loading"),
        Command::Help(_) => unreachable!("help is handled before workspace loading"),
    }
}

fn render_success(response: impl Serialize) -> RunResult {
    render(&response, 0)
}

fn render_error(error: impl Into<String>, help: impl Into<String>, exit_code: i32) -> RunResult {
    render(
        &ErrorResponse {
            error: error.into(),
            help: vec![help.into()],
        },
        exit_code,
    )
}

fn render(response: &impl Serialize, exit_code: i32) -> RunResult {
    match output::encode(response) {
        Ok(stdout) => RunResult {
            stdout,
            exit_code,
        },
        Err(_) => RunResult {
            stdout: "error: internal output encoding failure\nhelp[1]: Run `cargo axi --help` for available commands".to_owned(),
            exit_code: 1,
        },
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_skill_command_reference_matches_cli_metadata() {
        const START: &str = "<!-- cargo-axi:command-reference:start -->";
        const END: &str = "<!-- cargo-axi:command-reference:end -->";
        let skill = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/skills/cargo-axi/SKILL.md"
        ));
        let (_, generated) = skill
            .split_once(START)
            .expect("skill must start its generated command reference");
        let (generated, _) = generated
            .split_once(END)
            .expect("skill must end its generated command reference");

        assert_eq!(
            generated.trim(),
            crate::cli::skill_command_reference().trim()
        );
    }
}
