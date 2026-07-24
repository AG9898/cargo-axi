//! Typed AXI responses and the sole TOON serialization boundary.

use std::{collections::BTreeMap, path::Path};

use serde::Serialize;
use thiserror::Error;

use crate::cli::{ValidationKind, ValidationOptions};
use crate::{
    cli::{self, HelpTopic},
    diagnostics::NormalizedDiagnostic,
    session::PreviousSession,
    workspace::{Package, Workspace},
};

const HOME_PACKAGE_LIMIT: usize = 5;
const FEATURE_PREVIEW_LIMIT: usize = 120;

/// Serializes a typed response with the official TOON implementation.
pub fn encode(response: &impl Serialize) -> Result<String, OutputError> {
    toon_format::encode_default(response).map_err(OutputError::Toon)
}

/// Serialization errors are never emitted raw to an agent.
#[derive(Debug, Error)]
pub enum OutputError {
    #[error("TOON serialization failed")]
    Toon(#[source] toon_format::ToonError),
}

/// Structured failures share the same stdout format as successful responses.
#[derive(Debug, Serialize)]
pub struct ErrorResponse {
    pub error: String,
    pub help: Vec<String>,
}

/// The content-first response for `cargo axi`.
#[derive(Debug, Serialize)]
pub struct HomeResponse {
    pub bin: String,
    pub description: &'static str,
    pub workspace: WorkspaceSummary,
    pub packages: Vec<PackageListRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_session: Option<PreviousSession>,
    pub help: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct WorkspaceSummary {
    pub root: String,
    pub packages: usize,
    pub default_members: usize,
}

impl HomeResponse {
    pub fn new(
        workspace: &Workspace,
        executable: &Path,
        previous_session: Option<PreviousSession>,
    ) -> Self {
        let total = workspace.packages().len();
        let default_members = workspace.default_members();
        let packages = default_members
            .iter()
            .take(HOME_PACKAGE_LIMIT)
            .map(|package| PackageListRow::new(package, false))
            .collect();

        Self {
            bin: display_path(executable),
            description: "Inspect and validate the Rust workspace in the current directory",
            workspace: WorkspaceSummary {
                root: display_path(workspace.root()),
                packages: total,
                default_members: default_members.len(),
            },
            packages,
            previous_session,
            help: vec![
                format!("Run `cargo axi packages` to list all {total} workspace packages"),
                "Run `cargo axi package <package>` to inspect one package".to_owned(),
                "Run `cargo axi features <package>` to inspect package features".to_owned(),
            ],
        }
    }
}

/// The compact list response for `cargo axi packages`.
#[derive(Debug, Serialize)]
pub struct PackagesResponse {
    pub total: usize,
    pub packages: Vec<PackageListRow>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub help: Vec<String>,
}

impl PackagesResponse {
    pub fn new(workspace: &Workspace, limit: usize, full: bool) -> Self {
        let total = workspace.packages().len();
        let packages = workspace
            .packages()
            .iter()
            .take(limit)
            .map(|package| PackageListRow::new(package, full))
            .collect();
        let help = (total > limit)
            .then(|| {
                format!("Run `cargo axi packages --limit {total}` to list all {total} packages")
            })
            .into_iter()
            .collect();

        Self {
            total,
            packages,
            help,
        }
    }
}

/// A minimal default table row; `--full` adds compact package identity fields.
#[derive(Debug, Serialize)]
pub struct PackageListRow {
    pub name: String,
    pub version: String,
    pub targets: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manifest_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edition: Option<String>,
}

impl PackageListRow {
    fn new(package: &Package, full: bool) -> Self {
        Self {
            name: package.name.clone(),
            version: package.version.clone(),
            targets: package.targets.clone(),
            manifest_path: full.then(|| package.manifest_path.clone()),
            edition: full.then(|| package.edition.clone()),
        }
    }
}

/// The detail response for `cargo axi package <package>`.
#[derive(Debug, Serialize)]
pub struct PackageResponse {
    pub package: PackageDetails,
}

#[derive(Debug, Serialize)]
pub struct PackageDetails {
    pub name: String,
    pub version: String,
    pub manifest_path: String,
    pub edition: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rust_version: Option<String>,
    pub targets: String,
    pub feature_summary: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub feature_definitions: Option<BTreeMap<String, String>>,
}

impl PackageResponse {
    pub fn new(package: &Package, full: bool) -> Self {
        let feature_names = package.features().keys().cloned().collect::<Vec<_>>();
        let feature_summary = summarize_feature_names(&feature_names);
        let feature_definitions = full.then(|| package.feature_definitions());

        Self {
            package: PackageDetails {
                name: package.name.clone(),
                version: package.version.clone(),
                manifest_path: package.manifest_path.clone(),
                edition: package.edition.clone(),
                rust_version: package.rust_version.clone(),
                targets: package.targets.clone(),
                feature_summary,
                feature_definitions,
            },
        }
    }
}

/// The feature inspection response for `cargo axi features <package>`.
#[derive(Debug, Serialize)]
pub struct FeaturesResponse {
    pub package: String,
    pub total: usize,
    pub features: Vec<FeatureRow>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub help: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct FeatureRow {
    pub name: String,
    pub enables: String,
}

/// The normalized result for `cargo axi check` and `cargo axi clippy`.
#[derive(Debug, Serialize)]
pub struct ValidationResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<ValidationSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clippy: Option<ValidationSummary>,
    pub diagnostics: Vec<DiagnosticRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rendered_diagnostics: Option<Vec<RenderedDiagnostic>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub help: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ValidationSummary {
    pub scope: String,
    pub status: String,
    pub duration_ms: u64,
    pub errors: usize,
    pub warnings: usize,
}

#[derive(Debug, Serialize)]
pub struct DiagnosticRow {
    pub level: String,
    pub code: String,
    pub message: String,
    pub location: String,
}

#[derive(Debug, Serialize)]
pub struct RenderedDiagnostic {
    pub level: String,
    pub rendered: String,
}

impl ValidationResponse {
    pub fn new(
        kind: ValidationKind,
        options: &ValidationOptions,
        successful: bool,
        duration: std::time::Duration,
        diagnostics: Vec<NormalizedDiagnostic>,
        lockfile_exists: bool,
    ) -> Self {
        let errors = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.level == "error")
            .count();
        let warnings = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.level == "warning")
            .count();
        let summary = ValidationSummary {
            scope: options.scope(),
            status: if successful { "passed" } else { "failed" }.to_owned(),
            duration_ms: duration.as_millis().try_into().unwrap_or(u64::MAX),
            errors,
            warnings,
        };
        let rendered_diagnostics = options.full.then(|| {
            diagnostics
                .iter()
                .filter_map(|diagnostic| {
                    diagnostic
                        .rendered
                        .as_ref()
                        .map(|rendered| RenderedDiagnostic {
                            level: diagnostic.level.clone(),
                            rendered: rendered.clone(),
                        })
                })
                .collect()
        });
        let help = validation_help(kind, options, successful, &diagnostics, lockfile_exists);
        let diagnostics = diagnostics
            .into_iter()
            .map(|diagnostic| DiagnosticRow {
                level: diagnostic.level,
                code: diagnostic.code,
                message: diagnostic.message,
                location: diagnostic.location,
            })
            .collect();

        Self {
            check: matches!(kind, ValidationKind::Check).then_some(summary.clone()),
            clippy: matches!(kind, ValidationKind::Clippy).then_some(summary),
            diagnostics,
            rendered_diagnostics,
            help,
        }
    }
}

fn validation_help(
    kind: ValidationKind,
    options: &ValidationOptions,
    successful: bool,
    diagnostics: &[NormalizedDiagnostic],
    lockfile_exists: bool,
) -> Vec<String> {
    if successful || options.full {
        return Vec::new();
    }
    if !diagnostics.is_empty() {
        return vec![format!(
            "Run `{}` to include complete rendered diagnostics",
            options.invocation(kind, true)
        )];
    }
    if !options.allow_lock_update && !lockfile_exists {
        return vec![format!(
            "If a lockfile must be created or changed, rerun `{}`",
            options.invocation(kind, false).replace(
                &format!("cargo axi {}", kind.command_name()),
                &format!("cargo axi {} --allow-lock-update", kind.command_name())
            )
        )];
    }
    vec![format!(
        "Cargo did not emit compiler diagnostics; resolve the workspace setup, then rerun `{}`",
        options.invocation(kind, false)
    )]
}

impl FeaturesResponse {
    pub fn new(package: &Package, full: bool) -> Self {
        let mut was_truncated = false;
        let features = package
            .features()
            .iter()
            .map(|(name, enables)| {
                let definition = if enables.is_empty() {
                    "(none)".to_owned()
                } else {
                    enables.join(", ")
                };
                let (enables, truncated) = preview(&definition, full);
                was_truncated |= truncated;
                FeatureRow {
                    name: name.clone(),
                    enables,
                }
            })
            .collect::<Vec<_>>();

        let help = was_truncated
            .then(|| {
                format!(
                    "Run `cargo axi features {} --full` to see complete feature definitions",
                    package.name
                )
            })
            .into_iter()
            .collect();

        Self {
            package: package.name.clone(),
            total: features.len(),
            features,
            help,
        }
    }
}

/// A concise, command-specific AXI help page.
#[derive(Debug, Serialize)]
pub struct HelpResponse {
    pub command: String,
    pub description: String,
    pub usage: String,
    pub flags: Vec<String>,
    pub examples: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<CommandSummary>,
}

#[derive(Debug, Serialize)]
pub struct CommandSummary {
    pub command: String,
    pub description: String,
}

impl HelpResponse {
    pub fn for_topic(topic: HelpTopic) -> Self {
        let spec = cli::spec(topic);
        let commands = matches!(topic, HelpTopic::TopLevel)
            .then(|| {
                cli::implemented_specs()
                    .iter()
                    .map(|command| CommandSummary {
                        command: command.command.to_owned(),
                        description: command.description.to_owned(),
                    })
                    .collect()
            })
            .unwrap_or_default();

        Self {
            command: spec.command.to_owned(),
            description: spec.description.to_owned(),
            usage: spec.usage.to_owned(),
            flags: spec.flags.iter().map(|flag| (*flag).to_owned()).collect(),
            examples: spec
                .examples
                .iter()
                .map(|example| (*example).to_owned())
                .collect(),
            commands,
        }
    }
}

fn summarize_feature_names(names: &[String]) -> String {
    if names.is_empty() {
        return "0 features defined".to_owned();
    }

    const SUMMARY_LIMIT: usize = 6;
    let shown = names
        .iter()
        .take(SUMMARY_LIMIT)
        .cloned()
        .collect::<Vec<_>>();
    let suffix = if names.len() > SUMMARY_LIMIT {
        format!(", … ({} total)", names.len())
    } else {
        String::new()
    };
    format!("{} defined: {}{suffix}", names.len(), shown.join(", "))
}

fn preview(value: &str, full: bool) -> (String, bool) {
    if full || value.chars().count() <= FEATURE_PREVIEW_LIMIT {
        return (value.to_owned(), false);
    }

    let preview = value
        .chars()
        .take(FEATURE_PREVIEW_LIMIT)
        .collect::<String>();
    (
        format!(
            "{preview}… (truncated, {} chars total)",
            value.chars().count()
        ),
        true,
    )
}

fn display_path(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    match home.and_then(|home| path.strip_prefix(home).ok().map(ToOwned::to_owned)) {
        Some(relative) if relative.as_os_str().is_empty() => "~".to_owned(),
        Some(relative) => Path::new("~").join(relative).to_string_lossy().into_owned(),
        None => path.to_string_lossy().into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::preview;

    #[test]
    fn preview_reports_the_total_size() {
        let value = "x".repeat(121);
        let (result, truncated) = preview(&value, false);
        assert!(truncated);
        assert!(result.contains("truncated, 121 chars total"));
    }
}
