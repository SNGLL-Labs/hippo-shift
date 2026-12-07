# ADR 0001: pin the target framework and validate every symbol

## Context

Laravel for Rust is real and official, but `laravel-rust` is 0.2.0 and pre-1.0. Its documentation states that releases before 1.0 may include breaking changes. An AI-generated migration that targets "Laravel for Rust" in general will eventually emit APIs that do not exist.

## Decision

- The generator targets exactly `laravel-rust =0.2.0`.
- Every capability lives in `target-profiles/laravel-rust/0.2.0.toml`: imports, column type mapping, API allowlist, unsupported capabilities, notes.
- Generated files are parsed with `syn`; every `laravel::*` path is checked against the allowlist. Unknown paths fail the draft and the task becomes `needs_review`.
- Supporting another version means adding a new profile file, not editing generated code in place.

## Consequences

- Upgrading the target is an explicit, reviewable change with its own diff and tests.
- Some constructs are refused instead of generated. That is intentional: a refused task is recoverable, a hallucinated API is not.
- The profile is the product's contract with the target framework and must be updated when the framework publishes a new version.
