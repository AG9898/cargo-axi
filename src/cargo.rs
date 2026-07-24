//! Safe declared Cargo invocation support for validation commands.

use std::{
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

use thiserror::Error;

use crate::cli::{Selection, ValidationKind, ValidationOptions};

/// An exact Cargo invocation constructed only from declared validation flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CargoInvocation {
    pub program: String,
    pub arguments: Vec<String>,
}

impl CargoInvocation {
    /// Constructs the process command without involving a shell.
    pub fn command(&self, current_dir: &Path) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.arguments).current_dir(current_dir);
        command
    }
}

/// Captured process data. Raw Cargo output is only used for normalization.
#[derive(Debug)]
pub struct CargoRun {
    pub successful: bool,
    pub stdout: Vec<u8>,
    pub duration: Duration,
}

/// Runs validation through a safe process boundary.
pub fn run(
    kind: ValidationKind,
    options: &ValidationOptions,
    current_dir: &Path,
) -> Result<CargoRun, CargoRunError> {
    let invocation = invocation(kind, options);
    let started = Instant::now();
    let output = invocation.command(current_dir).output()?;

    Ok(CargoRun {
        successful: output.status.success(),
        stdout: output.stdout,
        duration: started.elapsed(),
    })
}

/// Builds Cargo's argv from the v0.1 selection and feature contract.
pub fn invocation(kind: ValidationKind, options: &ValidationOptions) -> CargoInvocation {
    let mut arguments = vec![
        kind.cargo_subcommand().to_owned(),
        "--message-format=json-diagnostic-rendered-ansi".to_owned(),
    ];

    match &options.selection {
        Selection::Default => {}
        Selection::Package(package) => {
            arguments.push("--package".to_owned());
            arguments.push(package.clone());
        }
        Selection::Workspace => arguments.push("--workspace".to_owned()),
    }

    for features in &options.features {
        arguments.push("--features".to_owned());
        arguments.push(features.clone());
    }
    if options.all_features {
        arguments.push("--all-features".to_owned());
    }
    if options.no_default_features {
        arguments.push("--no-default-features".to_owned());
    }
    if !options.allow_lock_update {
        arguments.push("--locked".to_owned());
    }

    CargoInvocation {
        program: "cargo".to_owned(),
        arguments,
    }
}

/// Cargo process launch failures are translated before reaching stdout.
#[derive(Debug, Error)]
pub enum CargoRunError {
    #[error("could not start Cargo")]
    Process(#[from] std::io::Error),
}

#[cfg(test)]
mod tests {
    use crate::cli::{Selection, ValidationKind, ValidationOptions};

    use super::invocation;

    #[test]
    fn validation_uses_declared_arguments_and_locks_by_default() {
        let options = ValidationOptions {
            selection: Selection::Package("api".to_owned()),
            features: vec!["http,serde".to_owned()],
            all_features: false,
            no_default_features: true,
            full: false,
            allow_lock_update: false,
        };

        let invocation = invocation(ValidationKind::Check, &options);
        assert_eq!(invocation.program, "cargo");
        assert_eq!(
            invocation.arguments,
            vec![
                "check",
                "--message-format=json-diagnostic-rendered-ansi",
                "--package",
                "api",
                "--features",
                "http,serde",
                "--no-default-features",
                "--locked",
            ]
        );
    }

    #[test]
    fn allow_lock_update_is_an_explicit_escape_hatch() {
        let options = ValidationOptions {
            selection: Selection::Workspace,
            features: Vec::new(),
            all_features: true,
            no_default_features: false,
            full: false,
            allow_lock_update: true,
        };

        let invocation = invocation(ValidationKind::Clippy, &options);
        assert!(invocation.arguments.contains(&"--workspace".to_owned()));
        assert!(invocation.arguments.contains(&"--all-features".to_owned()));
        assert!(!invocation.arguments.contains(&"--locked".to_owned()));
    }
}
