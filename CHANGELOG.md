# Changelog

## v0.3.0 - Database portability, API explorer and security hardening - 2026-12-30

### Added

- MySQL 8.0/8.4 to PostgreSQL 18/19 portability workspace with live catalog inspection,
  DDL generation, schema/data verification, chunked streaming copy, manual reviewed SQL for
  views/triggers/routines/events, cutover runbook and rollback.
- API Explorer: scans Laravel routes into the local SQLite catalog with rescan (tree-hash
  aware), persists endpoints, and tests them in place with FormRequest-derived body
  examples, keyring auth profiles, GET batch smoke and OpenAPI export.
- Studio Local role listing and grant/revoke editing for PostgreSQL, MySQL and MariaDB.
- Requirements: detection outside PATH (known install locations and FVM), per-tool custom
  executable paths, update/install actions and batch updates.
- Signed release automation (`release.yml`) producing updater artifacts (`latest.json` +
  signatures) for Windows, macOS and Linux; the updater signing key was rotated, so
  `0.2.0` installs should update manually from the release page once.

### Changed

- Dependencies refreshed across Rust and npm (Tauri 2.13, Vite 8, Vitest 5, ESLint 10);
  `laravel-rust` target profiles now cover 0.4.0 through 0.7.0 with 0.7.0 as default.

### Security

- OS-keyring-only secrets with legacy plaintext import, bounded/redacted process output,
  streaming data-plane commands, validated external URLs, and a DOMPurify override for the
  patched release.

## Unreleased - Database portability foundation

### Added

- MySQL 8.0/8.4 to PostgreSQL 18/19 portability analysis with a dedicated `/database` workspace.
- Source and target endpoint storage with OS-keyring credentials and read-only connection probes.
- Live MySQL 8.0/8.4 catalog inspection: server settings, tables, columns, generated columns, auto-increment, primary keys, secondary indexes and foreign keys.
- Static migration/raw-SQL findings, required extension/package review and a 1:1 migration plan with a blocker gate.
- PostgreSQL DDL including primary keys, secondary indexes, foreign keys and `CHECK` constraints for unsigned columns.
- Target PostgreSQL preflight for version, available extensions and database CREATE privilege.
- PostgreSQL catalog diff against expected tables, columns, type parameters, nullability, primary keys, indexes and foreign keys, including unexpected objects.
- Approval-gated schema apply to an isolated PostgreSQL target and a Git worktree for the PostgreSQL artifacts.
- Approval-gated table copy from MySQL into the isolated target using one consistent-snapshot session, a base64/hex-safe streaming transport, per-table transaction, row-count validation and identity-sequence synchronization.
- Canonical streaming JSON hash comparison between MySQL and PostgreSQL without materializing whole tables in memory.
- Approval-gated `php artisan test` execution against the PostgreSQL target.
- HTTP replay between the MySQL-backed and PostgreSQL-backed app instances, with the same scenario/normalization contract as the conversion replay.
- Cutover readiness runbook based on the latest validation per table/kind, unchanged source fingerprint and no unresolved blockers, with a documented rollback.
- Security hardening: OS-keyring-only secrets with one-time legacy import, safe generated filenames, bounded/redacted persisted output, validated external URLs, unique PostgreSQL index names and a DOMPurify override for the patched release.
- PostgreSQL 18 stable and PostgreSQL 19 preview profiles; the Studio Local PostgreSQL default is now 18.

### Known limitations

- Views, triggers, routines and events are inventoried as blockers; a manual object workflow can save, approve and apply reviewed PostgreSQL SQL, which marks the blocker fixed. Users/grants still need the next catalog slice.
- Generated columns, collations/`citext`, full-text and spatial indexes still require reviewed mappings; the tool does not invent semantics for them.
- Automatic raw-SQL rewriting and chunked resumable data copy remain roadmap work.
- Raw SQL and query-builder findings are proposed, not automatically rewritten in application code.
- The PostgreSQL 19 integration matrix remains roadmap work; 19 stays preview.
- The cutover runbook keeps the environment switch as an explicit human-approved step; it does not rewrite production secrets.

## v0.2.0 - AI routing and provider resilience - 2026-12-10

### Added

- Direct Meta AI provider support, alongside the existing DeepSeek, OpenRouter and OpenAI routes.
- Ordered provider failover: a failed model call moves to the next provider assigned to the same purpose.
- Configurable sub-agents with their own provider, model, role and system prompt, plus a global multi-agent switch.
- Per-chat and per-migration AI strategy (`single` or `multi`) stored with the conversation and run.
- Multi-agent conversion review and a Workspace review card.
- Provider fallback-order and sub-agent configuration UI.

### Changed

- Relicensed future versions under MIT OR Apache-2.0. The v0.1.0 tag remains MIT.
- Raised the workspace MSRV to Rust 1.99 and refreshed direct Rust dependencies, including Tauri 2.13, sqlx 0.9, reqwest 0.13, tree-sitter 0.27, keyring 4, zip 9 and rand 0.10.
- Upgraded the project package manager to pnpm 12.28.0; the four transitive packages younger than the 24-hour supply-chain window are explicitly exempted in `pnpm-workspace.yaml` until they age out.
- Refreshed the frontend stack (Vite 8, Vitest 5, ESLint 10, Monaco 0.58, lucide-react 1) while keeping TypeScript 5.9 because typescript-eslint 8 does not support TypeScript 7 yet.
- Added the published `laravel-rust` 0.3.0 target profile notes; it remains synthetic/unverified and is not the default target.

## v0.1.1 - Release integrity

### Added

- Sigstore keyless signing of `SHA256SUMS` for release artifacts.
- `SHA256SUMS.sigstore.json` bundles backed by Fulcio and Rekor.
- Linux/macOS and Windows verification scripts.
- Release verification documentation and exact workflow identities.

### Changed

- GitHub Releases now publish installers, `SHA256SUMS`, and the Sigstore bundle.
- Release builds sign the manifest through GitHub OIDC without permanent signing keys.
- Release naming now uses plain version tags.

### Verified

- Cosign v3.1.6 signed and verified the release manifest through GitHub Actions.
- Six installers matched the signed SHA-256 manifest.
- Wrong workflow identity, wrong OIDC issuer, modified manifest and modified installer were rejected.

### Known limitations

- Windows Authenticode signing and macOS notarization are not configured.
- Sigstore verifies the manifest and artifact integrity; it is not a malware scan.

## v0.1.0 — Public Preview

First public preview of Hippo Shift, a Laravel manager and migrator built around evidence instead of optimistic claims.

### Added

- Laravel project analysis with read-only source access, routes, models, requests, controllers, migrations, graph, warnings and risks.
- Versioned migration planner plus a separate Laravel Upgrade workflow.
- Laravel for Rust `0.2.0` scaffold and structural converters for config, middleware, events, listeners, jobs, services, notifications, policies and resources.
- Conversion checkpoints with approved restore of overwritten files and removal of conversion-created files.
- Eight validation levels: compile, clippy, unit tests, integration tests, HTTP replay, security scan, normalized behaviour comparison and API route contract.
- Persisted evidence gate; latest failure overrides an older pass.
- Flutter/Dart HTTP call extraction and Laravel/Rust route mapping with a copyable smoke contract test.
- OpenAI-compatible, OpenRouter, DeepSeek, Ollama, Anthropic and Gemini providers with OS keychain storage.
- OpenCode ACP verification; Kilo, Claude Code and Codex adapters; persisted session resume with fallback.
- Studio Local service supervision and Docker-backed PostgreSQL, MySQL, MariaDB, MongoDB, Redis and Valkey.
- Skills import/activation, MCP read tools and approval-gated writes.
- Markdown, JSON, HTML and native PDF reports.
- Manifest-only plugin contract with allowlisted permissions and traversal checks.
- Screenshot annotation, image/document attachments up to 8 MiB.
- Power-safe migrations: prevent sleep while runs are active and optionally shut down after the last run.
- Initial repository documentation, issue templates and a screenshot gallery.

### Verified locally

- 185 Rust tests and 9 frontend tests.
- Rust formatting, clippy `-D warnings`, frontend build and ESLint.
- Real Windows run-state power inhibition.
- Real document import with MIME/SHA-256.
- 8/8 evidence gate on a controlled Rust target.
- Native PDF generation.
- Debug Tauri build.

### Not yet verified

- Signed installers and real GitHub Actions runs.
- Kilo, Claude Code and Codex authenticated ACP sessions.
- macOS and Linux release installers.
- Plugin execution.

