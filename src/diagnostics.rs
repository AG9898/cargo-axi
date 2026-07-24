//! Cargo JSON diagnostic normalization.

use std::path::Path;

use serde::Deserialize;

/// A compiler diagnostic suitable for compact agent-facing output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedDiagnostic {
    pub level: String,
    pub code: String,
    pub message: String,
    pub location: String,
    pub rendered: Option<String>,
}

/// Extracts error and warning diagnostics from Cargo's JSON message stream.
pub fn normalize(stdout: &[u8], workspace_root: &Path) -> Vec<NormalizedDiagnostic> {
    String::from_utf8_lossy(stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<CargoMessage>(line).ok())
        .filter(|message| message.reason == "compiler-message")
        .filter_map(|message| message.message)
        .filter(|message| matches!(message.level.as_str(), "error" | "warning"))
        .map(|message| NormalizedDiagnostic {
            level: message.level,
            code: message
                .code
                .map(|code| code.code)
                .unwrap_or_else(|| "(none)".to_owned()),
            message: message.message,
            location: diagnostic_location(&message.spans, workspace_root),
            rendered: message.rendered,
        })
        .collect()
}

#[derive(Debug, Deserialize)]
struct CargoMessage {
    reason: String,
    #[serde(default)]
    message: Option<RustcMessage>,
}

#[derive(Debug, Deserialize)]
struct RustcMessage {
    message: String,
    level: String,
    #[serde(default)]
    code: Option<DiagnosticCode>,
    #[serde(default)]
    spans: Vec<DiagnosticSpan>,
    #[serde(default)]
    rendered: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DiagnosticCode {
    code: String,
}

#[derive(Debug, Deserialize)]
struct DiagnosticSpan {
    file_name: String,
    line_start: u64,
    column_start: u64,
    #[serde(default)]
    is_primary: bool,
}

fn diagnostic_location(spans: &[DiagnosticSpan], workspace_root: &Path) -> String {
    let Some(span) = spans
        .iter()
        .find(|span| span.is_primary)
        .or_else(|| spans.first())
    else {
        return "(unknown)".to_owned();
    };
    let path = Path::new(&span.file_name);
    let path = path.strip_prefix(workspace_root).unwrap_or(path);
    format!(
        "{}:{}:{}",
        path.to_string_lossy(),
        span.line_start,
        span.column_start
    )
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::normalize;

    #[test]
    fn normalizes_only_relevant_compiler_messages() {
        let stream = br#"{"reason":"compiler-artifact"}
{"reason":"compiler-message","message":{"message":"cannot find value","level":"error","code":{"code":"E0425"},"spans":[{"file_name":"/work/acme/src/lib.rs","line_start":4,"column_start":7,"is_primary":true}],"rendered":"error[E0425]"}}
{"reason":"compiler-message","message":{"message":"unused import","level":"warning","code":null,"spans":[],"rendered":null}}"#;

        let diagnostics = normalize(stream, Path::new("/work/acme"));
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(diagnostics[0].code, "E0425");
        assert_eq!(diagnostics[0].location, "src/lib.rs:4:7");
        assert_eq!(diagnostics[1].level, "warning");
        assert_eq!(diagnostics[1].location, "(unknown)");
    }
}
