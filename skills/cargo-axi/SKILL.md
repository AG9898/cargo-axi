---
name: cargo-axi
description: Inspect a Rust Cargo workspace, its packages and features, then run safe Cargo check or Clippy validation with compact diagnostics.
---

# cargo-axi

Use `cargo axi` to orient in the current Rust workspace before searching manifests or invoking
Cargo manually. Run `cargo axi` with no arguments first; it returns the workspace root, package
summary, and useful next commands.

## Prerequisite

This skill describes the `cargo-axi` binary; installing a skill does not install that binary.
Install it first with `cargo install --locked cargo-axi` after the public release, or with
`cargo install --locked --path .` from a source checkout.

## Safety

- Read commands use `cargo metadata --no-deps` and do not fetch or mutate the workspace.
- `check` and `clippy` use `--locked` by default. Add `--allow-lock-update` only when creating or
  changing the lockfile is intentional.
- Validation accepts only its documented selection and feature flags; it does not forward arbitrary
  Cargo arguments.
- Default diagnostics are compact. Add `--full` only when the rendered compiler detail is needed.
- Opt-in session capture stores only the last validation summary in user state. It never reads or
  stores prompts, transcripts, source text, file lists, or diagnostics.

## Agent session setup

Install an opt-in, project-scoped home-view integration with:

```sh
cargo axi setup hooks install --app all --scope project
```

Use `inspect` to view its state and `remove` to undo it. Setup never runs during an ordinary
`cargo axi` command.

The installed hooks use `cargo axi session start` and `cargo axi session end` internally. Run
`cargo axi session clear` to remove the summary for the current workspace.

<!-- cargo-axi:command-reference:start -->
## Command reference

### `cargo axi packages`

List workspace packages

Usage: `cargo axi packages [--limit <N>] [--full]`

Flags:

- `--limit <N> (default: 100)`
- `--full`
- `--help`

Examples:

- `cargo axi packages`
- `cargo axi packages --limit 25`
- `cargo axi packages --full`

### `cargo axi package`

Inspect one workspace package

Usage: `cargo axi package <package> [--full]`

Flags:

- `--full`
- `--help`

Examples:

- `cargo axi package api`
- `cargo axi package api --full`

### `cargo axi features`

Inspect feature names and what they enable

Usage: `cargo axi features <package> [--full]`

Flags:

- `--full`
- `--help`

Examples:

- `cargo axi features api`
- `cargo axi features api --full`

### `cargo axi check`

Run source validation with normalized compiler diagnostics

Usage: `cargo axi check [--package <name> | --workspace] [features] [--full]`

Flags:

- `--package <name>`
- `--workspace`
- `--features <features>`
- `--all-features`
- `--no-default-features`
- `--allow-lock-update`
- `--full`
- `--help`

Examples:

- `cargo axi check`
- `cargo axi check --workspace`
- `cargo axi check --package api --features http`

### `cargo axi clippy`

Run Clippy with normalized compiler diagnostics

Usage: `cargo axi clippy [--package <name> | --workspace] [features] [--full]`

Flags:

- `--package <name>`
- `--workspace`
- `--features <features>`
- `--all-features`
- `--no-default-features`
- `--allow-lock-update`
- `--full`
- `--help`

Examples:

- `cargo axi clippy`
- `cargo axi clippy --workspace`
- `cargo axi clippy --package api --all-features`

### `cargo axi session`

Record or clear the compact summary used by opt-in session hooks

Usage: `cargo axi session <start|end|clear>`

Flags:

- `--help`

Examples:

- `cargo axi session start`
- `cargo axi session end`
- `cargo axi session clear`

### `cargo axi setup hooks`

Install, repair, inspect, or remove opt-in agent session integrations

Usage: `cargo axi setup hooks <install|inspect|remove> --app <claude|codex|opencode|all> [--scope <project|user>]`

Flags:

- `--app <name> (required; repeatable)`
- `--scope <project|user> (default: project)`
- `--help`

Examples:

- `cargo axi setup hooks install --app all --scope project`
- `cargo axi setup hooks inspect --app codex`
- `cargo axi setup hooks remove --app claude --scope user`
<!-- cargo-axi:command-reference:end -->
