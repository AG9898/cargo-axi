//! Privacy-preserving lifecycle summaries for explicitly installed session hooks.

use std::{
    env, fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{cli::ValidationKind, output::ValidationSummary};

const STATE_VERSION: u8 = 1;

/// The compact result shown in a later session-start context.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviousSession {
    pub ended_at_unix: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validation: Option<ValidationSnapshot>,
}

/// The only validation data retained for an active, explicitly hooked session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationSnapshot {
    pub command: String,
    pub scope: String,
    pub status: String,
    pub duration_ms: u64,
    pub errors: usize,
    pub warnings: usize,
}

impl ValidationSnapshot {
    fn from_summary(kind: ValidationKind, summary: &ValidationSummary) -> Self {
        Self {
            command: kind.command_name().to_owned(),
            scope: summary.scope.clone(),
            status: summary.status.clone(),
            duration_ms: summary.duration_ms,
            errors: summary.errors,
            warnings: summary.warnings,
        }
    }
}

/// Structured acknowledgment for a session-end or clear command.
#[derive(Debug, Serialize)]
pub struct SessionLifecycleResponse {
    pub session: SessionLifecycleSummary,
}

#[derive(Debug, Serialize)]
pub struct SessionLifecycleSummary {
    pub action: String,
    pub status: String,
}

/// Starts an opt-in session and returns the prior completed-session summary.
pub fn start(workspace_root: &Path) -> Result<Option<PreviousSession>, SessionError> {
    let store = SessionStore::for_workspace(workspace_root)?;
    let mut state = store.load()?;
    let previous = state.previous_session.clone();
    state.active = Some(ActiveSession {
        started_at_unix: unix_time()?,
        validation: None,
    });
    store.save(&state)?;
    Ok(previous)
}

/// Completes an opt-in session. Repeated end events are harmless no-ops.
pub fn end(workspace_root: &Path) -> Result<SessionLifecycleResponse, SessionError> {
    let store = SessionStore::for_workspace(workspace_root)?;
    let mut state = store.load()?;
    let Some(active) = state.active.take() else {
        return Ok(lifecycle_response("end", "already_absent"));
    };
    state.previous_session = Some(PreviousSession {
        ended_at_unix: unix_time()?,
        validation: active.validation,
    });
    store.save(&state)?;
    Ok(lifecycle_response("end", "recorded"))
}

/// Removes the current workspace's local session summary from user state.
pub fn clear(workspace_root: &Path) -> Result<SessionLifecycleResponse, SessionError> {
    let store = SessionStore::for_workspace(workspace_root)?;
    if !store.path.exists() {
        return Ok(lifecycle_response("clear", "already_absent"));
    }
    fs::remove_file(&store.path).map_err(|_| SessionError::Write)?;
    Ok(lifecycle_response("clear", "removed"))
}

/// Returns a prior summary if one exists. Read failures do not affect normal workspace commands.
pub fn previous(workspace_root: &Path) -> Option<PreviousSession> {
    let store = SessionStore::for_workspace(workspace_root).ok()?;
    store.load().ok()?.previous_session
}

/// Records a validation only while an explicitly hooked session is active.
///
/// State-write failures deliberately do not alter the requested validation result.
pub fn record_validation(workspace_root: &Path, kind: ValidationKind, summary: &ValidationSummary) {
    let Ok(store) = SessionStore::for_workspace(workspace_root) else {
        return;
    };
    let Ok(mut state) = store.load() else {
        return;
    };
    let Some(active) = state.active.as_mut() else {
        return;
    };
    active.validation = Some(ValidationSnapshot::from_summary(kind, summary));
    let _ = store.save(&state);
}

fn lifecycle_response(action: &str, status: &str) -> SessionLifecycleResponse {
    SessionLifecycleResponse {
        session: SessionLifecycleSummary {
            action: action.to_owned(),
            status: status.to_owned(),
        },
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct SessionState {
    version: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    active: Option<ActiveSession>,
    #[serde(skip_serializing_if = "Option::is_none")]
    previous_session: Option<PreviousSession>,
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            version: STATE_VERSION,
            active: None,
            previous_session: None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ActiveSession {
    #[allow(dead_code)]
    started_at_unix: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    validation: Option<ValidationSnapshot>,
}

struct SessionStore {
    path: PathBuf,
}

impl SessionStore {
    fn for_workspace(workspace_root: &Path) -> Result<Self, SessionError> {
        let state_root = state_root()?;
        Ok(Self::at(&state_root, workspace_root))
    }

    fn at(state_root: &Path, workspace_root: &Path) -> Self {
        Self {
            path: state_root
                .join("cargo-axi")
                .join("sessions")
                .join(format!("{}.json", workspace_key(workspace_root))),
        }
    }

    fn load(&self) -> Result<SessionState, SessionError> {
        if !self.path.exists() {
            return Ok(SessionState::default());
        }
        let content = fs::read_to_string(&self.path).map_err(|_| SessionError::Read)?;
        let state = serde_json::from_str(&content).map_err(|_| SessionError::Read)?;
        Ok(state)
    }

    fn save(&self, state: &SessionState) -> Result<(), SessionError> {
        let parent = self.path.parent().ok_or(SessionError::Write)?;
        fs::create_dir_all(parent).map_err(|_| SessionError::Write)?;
        let content = serde_json::to_string(state).map_err(|_| SessionError::Write)?;
        fs::write(&self.path, content).map_err(|_| SessionError::Write)
    }
}

fn state_root() -> Result<PathBuf, SessionError> {
    if let Some(path) = env::var_os("XDG_STATE_HOME") {
        return Ok(PathBuf::from(path));
    }
    if cfg!(windows) {
        if let Some(path) = env::var_os("LOCALAPPDATA") {
            return Ok(PathBuf::from(path));
        }
    }
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .map(|home| home.join(".local/state"))
        .ok_or(SessionError::StateDirectory)
}

fn workspace_key(workspace_root: &Path) -> String {
    // A stable FNV-1a hash keeps the state filename short and omits the workspace path itself.
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in workspace_root.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn unix_time() -> Result<u64, SessionError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|_| SessionError::Clock)
}

/// Session-state failures are translated at the process boundary.
#[derive(Debug, Error)]
pub enum SessionError {
    #[error("could not determine the user state directory")]
    StateDirectory,
    #[error("could not read cargo-axi session state")]
    Read,
    #[error("could not write cargo-axi session state")]
    Write,
    #[error("could not read the system clock")]
    Clock,
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use crate::{cli::ValidationKind, output::ValidationSummary};

    use super::SessionStore;

    #[test]
    fn lifecycle_keeps_only_the_last_validation_summary() {
        let state_root = tempdir().unwrap();
        let workspace_root = tempdir().unwrap();
        let store = SessionStore::at(state_root.path(), workspace_root.path());
        let mut state = store.load().unwrap();
        state.active = Some(super::ActiveSession {
            started_at_unix: 1,
            validation: Some(super::ValidationSnapshot::from_summary(
                ValidationKind::Check,
                &ValidationSummary {
                    scope: "workspace".to_owned(),
                    status: "passed".to_owned(),
                    duration_ms: 42,
                    errors: 0,
                    warnings: 1,
                },
            )),
        });
        store.save(&state).unwrap();

        let persisted = store.load().unwrap();
        assert_eq!(
            persisted.active.unwrap().validation.unwrap().command,
            "check"
        );
        assert!(store.path.to_string_lossy().ends_with(".json"));
        assert!(
            !store
                .path
                .to_string_lossy()
                .contains(&*workspace_root.path().to_string_lossy())
        );
    }
}
