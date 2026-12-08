# Changelog

## Unreleased

### Changed

- Relicensed future versions under MIT OR Apache-2.0. The v0.1.0 tag remains MIT.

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

