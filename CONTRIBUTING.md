# Contributing to cargo-axi

Thanks for helping improve `cargo-axi`.

By contributing, you agree that your contribution may be distributed under the
[MIT License](LICENSE-MIT).

## Before changing code

- Use Rust **1.87 or newer**. The supported floor is declared in `Cargo.toml` and is enforced in
  CI.
- Read the [README](README.md) and the bundled
  [agent skill](skills/cargo-axi/SKILL.md) to understand the user-facing contract.
- Keep changes within the v0.1 purpose: compact Cargo-workspace orientation and safe `check` or
  Clippy validation for coding agents.

## Required local checks

Run these from the repository root before proposing a change:

```sh
cargo fmt --check
cargo test --locked
cargo clippy --all-targets -- -D warnings
cargo package --allow-dirty
```

The integration tests exercise the public process boundary, including strict TOON output. The test
suite also fails when the bundled skill's checked command reference drifts from the CLI metadata.

## Contract and safety rules

- Standard output is structured TOON for both success and errors. Keep progress and debug output
  off stdout.
- Reject unknown commands and flags before starting Cargo. Usage errors exit `2`; operational
  failures exit `1`.
- Do not add arbitrary Cargo argument forwarding, source edits, manifest/dependency edits,
  lockfile mutation by default, test execution, or publishing behavior.
- `check` and `clippy` use `--locked` unless the caller explicitly selects
  `--allow-lock-update`.
- Keep `Cargo.lock` committed and run installation with `--locked`; this preserves the tested
  dependency set and the documented Rust-version floor.
- Session integrations must be explicit, idempotent, path-safe, and limited to the requested
  project or user scope. Ordinary commands must never install hooks.
- Lifecycle capture is summary-only and user-state-only. Do not read transcripts, prompts, source
  text, file lists, or diagnostics; preserve only the approved validation totals and timing.
- Keep default output small and content-first. Add detail only behind an explicit flag such as
  `--full`.

Changing the public command surface, TOON schema, exit-code policy, or safety model requires a
maintainer decision and matching process-boundary tests.

## Documentation and release work

Update the README and skill whenever a user-visible behavior changes. Do not edit the marked
command-reference block in `skills/cargo-axi/SKILL.md` without updating the canonical CLI metadata
and its drift test.

Publishing to crates.io, creating a public repository, or making an AXI catalog contribution are
maintainer-owned actions. The eventual AXI contribution is a separate change: it must follow
AXI's `CONTRIBUTING.md`, including `no-mistakes`, and must not begin until `cargo-axi` has a stable
public URL and installable release.
