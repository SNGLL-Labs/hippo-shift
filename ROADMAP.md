# Roadmap and status

Status legend:

- **Delivered**: implemented and exercised in this repository.
- **Partial**: a real slice exists; the listed gaps remain.
- **Not started**: no implementation yet.
- **Not verified**: code exists but the end-to-end result was not proven here.

Last reviewed: 2026-12-07.

## Now — harden what exists

| Item | Status | Evidence / gap |
| --- | --- | --- |
| CI green on Windows, macOS and Linux | Not verified | Workflows exist but have not run on GitHub. Local Windows gates pass. |
| Replace structural PHP extractor with `tree-sitter-php` | Not started | The structural extractor in `forge-laravel` is still the one in use. |
| Scaffold generated Rust project so `cargo check` runs | Delivered | Conversion now creates a minimal 0.2.0 project (`Cargo.toml`, app, routes, handlers) when the target has no Cargo.toml. A generated project was checked with `cargo check` against laravel-rust 0.2.0. |
| Synthetic target profiles for 0.3.0 | Not started | Only the pinned `0.2.0` profile exists. |

## G — Conversation engine

**Partial.** Implemented converters: models, handlers, form requests, routes, env-backed config sections, events/listeners, jobs, service structs, notification structs, policy/resource structs, and middleware pass-throughs with manual body review; generated config, middleware, events, listeners, jobs, policies and resources compiled against 0.2.0. Conversion bodies and payloads still require manual review. Ordering is plan-driven but not a complete dependency-graph execution engine; per-module retries, attempt limits and cost accounting are not complete.

## H — Migration workspace

**Partial.** Draft review, approval of a single conversion, PHP/Rust diff,
compile approval and report generation exist. Per-file version history, diff
between attempts, contextual source/draft chat, and reject/re-run a single file
without resetting the module are not complete.

## I — Progress and recovery

**Partial.** Plan weights, task states, progress, paused/running runs, startup marking of interrupted runs and run resume exist. Conversion checkpoints snapshot every overwritten file, record files the conversion creates, list checkpoints and revert an approved conversion while preserving scaffold files. Automatic checkpoints per task, revert task/phase/run and checkpoint verification beyond the conversion scope are not implemented.

## J — Validation engine

**Delivered for the Rust target.** Levels 1–4 run `cargo check`, `cargo clippy`, `cargo test --lib` and `cargo test --tests` with approved scopes. Level 5 performs approved HTTP scenario replay against PHP and Rust base URLs. Level 6 scans the generated tree for literal secrets, private keys, unsafe code, wildcard CORS, disabled TLS verification and debug mode. Level 7 compares normalized responses. Level 8 compares analysed Laravel routes with generated Rust routes, normalizing `/api`. The evidence gate opens only when the latest record for all eight levels passed. Scratch-database scenarios remain future work; Flutter mapping is K.

## K — Flutter API compatibility

**Delivered for structural Dart clients.** A read-only scanner extracts `http`, Dio and `http.Request` calls from `.dart` files, classes as services, base URLs, interpolated path parameters, auth markers and refresh-token flows. Calls map to stored Laravel endpoints and optionally to generated Rust routes, normalizing `/api` and matching parameter segments. The UI shows services, unmatched calls, refresh flows and a copyable Dart smoke contract test. Remaining: replace the regex extractor with `tree-sitter-dart`, model refresh behavior semantically, assert payload schemas, and write generated tests into a project only after approval. No Flutter project is modified automatically.

## L — Security, reporting, distribution

**Delivered locally, release pending.** SQLite audit trail, scoped approvals, updater signature verification, native PDF reports and manifest-only plugin validation exist. A debug Windows installer contained both binaries. Signed installers, real CI runs and macOS/Linux installers still require external credentials.

## Delivered in Prompt 02

- Project Library with per-project locations and safe deletion semantics.
- Local Git engine with approval-gated destructive actions.
- GitHub device flow, repository cache and clone/PR workflows.
- AI Git assistant and GitHub Releases cache.
- Semver update detection, background checks, history and updater UI.
- Release workflows that publish only after tests pass (not yet run in CI).

## Delivered after Prompt 02

- Hippo Shift branding, language selector, light default and `Laravel Rust Studio` title.
- Studio Local: Caddy supervision, ports, catalog, checksum install, update/rollback and services UI.
- Chat rail: conversations, provider streaming, agent engine selector, screenshots and attachments.
- Skills: `SKILL.md` import/validation, activation, materialization and chat context.
- MCP: authenticated loopback host and stdio bridge with read tools and approval-gated writes.
- Agent chat: OpenCode verified over ACP; Kilo, Claude Code and Codex adapters registered. Session ids persist and resume with fallback. Claude/Codex require their ACP bridges and authentication.
- Bilingual guides for Skills/MCP and Screenshots; shared UI phrase layer for Spanish navigation, headers, controls and statuses.
- Eight validation levels with an evidence gate, Flutter/Dart route mapping, conversion revert, native PDF reports and a manifest-only plugin contract.

## Next

1. Verify Kilo and Claude/Codex ACP sessions with real authenticated CLIs; add custom CLI profiles.
2. Finish Plan/Orchestrate/Build mode policy with per-mode permissions.
3. Extend Spanish phrase coverage to remaining long-form prose and run E2E on a real project.
4. Deepen semantic converter bodies/payloads and generated Flutter payload tests.
5. Verify signed installers in CI; the MCP sidecar is bundled.
6. Verify Studio Local dump-with-create restore and add role grants editing. Engine/version selection, create, connection URL copy, start/stop, logs, delete-with-volume, database/user creation and listing, SQL backups and restore-into-current-database were delivered; role editing and full recreate verification remain.

## Explicitly out of scope

- Automatic MySQL → PostgreSQL migration.
- Automatic modification of Flutter applications.
- Generating code for APIs that the pinned profile does not document.
- Claiming behaviour equivalence from compilation alone.
