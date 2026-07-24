//! Read-only projection of `cargo metadata --format-version 1 --no-deps`.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use cargo_metadata::{MetadataCommand, Package as CargoPackage};
use thiserror::Error;

/// Workspace data required by the v0.1 read-only commands.
#[derive(Debug)]
pub struct Workspace {
    root: PathBuf,
    packages: Vec<Package>,
    default_member_names: Vec<String>,
}

/// A compact, stable projection of a Cargo package.
#[derive(Debug)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub manifest_path: String,
    pub edition: String,
    pub rust_version: Option<String>,
    pub targets: String,
    features: BTreeMap<String, Vec<String>>,
}

impl Workspace {
    /// Loads workspace members without requesting a dependency graph.
    pub fn load(current_dir: &Path) -> Result<Self, WorkspaceError> {
        let metadata = MetadataCommand::new()
            .current_dir(current_dir)
            .no_deps()
            .exec()?;
        let root = metadata.workspace_root.as_std_path().to_path_buf();
        let mut packages = metadata
            .packages
            .iter()
            .map(|package| Package::from_metadata(package, &root))
            .collect::<Vec<_>>();
        packages.sort_by(|left, right| left.name.cmp(&right.name));

        let mut default_member_names = metadata
            .workspace_default_members
            .iter()
            .filter_map(|id| {
                metadata
                    .packages
                    .iter()
                    .find(|package| package.id == *id)
                    .map(|package| package.name.to_string())
            })
            .collect::<Vec<_>>();
        default_member_names.sort();

        Ok(Self {
            root,
            packages,
            default_member_names,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn packages(&self) -> &[Package] {
        &self.packages
    }

    pub fn default_members(&self) -> Vec<&Package> {
        self.default_member_names
            .iter()
            .filter_map(|name| self.package(name))
            .collect()
    }

    pub fn package(&self, name: &str) -> Option<&Package> {
        self.packages.iter().find(|package| package.name == name)
    }
}

impl Package {
    fn from_metadata(package: &CargoPackage, workspace_root: &Path) -> Self {
        Self {
            name: package.name.to_string(),
            version: package.version.to_string(),
            manifest_path: relative_path(package.manifest_path.as_std_path(), workspace_root),
            edition: package.edition.to_string(),
            rust_version: package.rust_version.as_ref().map(ToString::to_string),
            targets: target_summary(package),
            features: package.features.clone(),
        }
    }

    pub fn features(&self) -> &BTreeMap<String, Vec<String>> {
        &self.features
    }

    pub fn feature_definitions(&self) -> BTreeMap<String, String> {
        self.features
            .iter()
            .map(|(name, enables)| {
                (
                    name.clone(),
                    if enables.is_empty() {
                        "(none)".to_owned()
                    } else {
                        enables.join(", ")
                    },
                )
            })
            .collect()
    }
}

fn relative_path(path: &Path, workspace_root: &Path) -> String {
    path.strip_prefix(workspace_root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

fn target_summary(package: &CargoPackage) -> String {
    let all_kinds = package
        .targets
        .iter()
        .flat_map(|target| target.kind.iter().map(ToString::to_string))
        .collect::<Vec<_>>();
    let mut kinds = all_kinds
        .iter()
        .filter(|kind| !matches!(kind.as_str(), "test" | "bench"))
        .cloned()
        .collect::<Vec<_>>();
    if kinds.is_empty() {
        kinds = all_kinds;
    }
    kinds.sort_by(|left, right| {
        target_kind_rank(left)
            .cmp(&target_kind_rank(right))
            .then(left.cmp(right))
    });
    kinds.dedup();
    kinds.join("+")
}

fn target_kind_rank(kind: &str) -> usize {
    match kind {
        "lib" => 0,
        "proc-macro" => 1,
        "bin" => 2,
        "example" => 3,
        "test" => 4,
        "bench" => 5,
        "custom-build" => 6,
        _ => 7,
    }
}

/// Errors from Cargo are intentionally translated before reaching stdout.
#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("Cargo metadata failed")]
    Metadata(#[from] cargo_metadata::Error),
}

#[cfg(test)]
mod tests {
    use super::target_kind_rank;

    #[test]
    fn target_kinds_have_a_human_oriented_order() {
        assert!(target_kind_rank("lib") < target_kind_rank("bin"));
        assert!(target_kind_rank("bin") < target_kind_rank("example"));
    }
}
