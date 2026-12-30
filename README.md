<div align="center">

<img src="docs/screenshots/logo.png" width="112" alt="Hippo Shift logo" />

# Hippo Shift

### Laravel manager and migrator to Rust, all in one.

**A local-first desktop studio for understanding, modernizing and migrating Laravel applications � including a verified path to Laravel for Rust.**

[![CI](https://github.com/SNGLL-Labs/hippo-shift/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/SNGLL-Labs/hippo-shift/actions/workflows/ci.yml)
[![Public preview](https://img.shields.io/badge/status-public%20preview-1f6feb?style=flat-square)](#project-status)
[![Rust](https://img.shields.io/badge/Rust-edition%202024-b7410e?style=flat-square&logo=rust)](#tech-stack)
[![Tauri](https://img.shields.io/badge/Tauri-2.x-24C8DB?style=flat-square&logo=tauri)](#tech-stack)
[![Tests](https://img.shields.io/badge/tests-185%20Rust%20%C2%B7%209%20frontend-2ea043?style=flat-square)](#quality-gates)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat-square)](#license)

[Why Hippo Shift](#why-hippo-shift) � [Screenshots](#screenshots) � [Features](#capabilities) � [Architecture](#architecture) � [Getting started](#getting-started) � [Roadmap](#roadmap)

</div>

> [!IMPORTANT]
> Hippo Shift is a **public preview**. The original Laravel project is opened read-only; conversion writes only to a separate Laravel for Rust target or Git worktree. A migration is never marked complete merely because a process exited � the eight-level evidence gate must pass.

> [!TIP]
> **Installers:** [download the latest release](https://github.com/SNGLL-Labs/hippo-shift/releases/latest) for Windows x64 (`.exe`, `.msi`), macOS Intel/Apple Silicon (`.dmg`) and Linux x64 (`.AppImage`, `.deb`). Platform Authenticode signing and macOS notarization are not configured, so SmartScreen or Gatekeeper may show warnings.

---

## Table of contents

- [Why Hippo Shift](#why-hippo-shift)
- [Screenshots](#screenshots)
- [Capabilities](#capabilities)
- [The migration pipeline](#the-migration-pipeline)
- [Validation: eight levels, one evidence gate](#validation-eight-levels-one-evidence-gate)
- [Flutter/Dart compatibility](#flutterdart-compatibility)
- [AI providers and coding agents](#ai-providers-and-coding-agents)
- [Studio Local](#studio-local)
- [Skills and MCP](#skills-and-mcp)
- [Reports and plugins](#reports-and-plugins)
- [Power-safe long migrations](#power-safe-long-migrations)
- [Security model](#security-model)
- [Architecture](#architecture)
- [Tech stack](#tech-stack)
- [Getting started](#getting-started)
- [First migration](#first-migration)
- [Commands](#commands)
- [Release integrity and verification](#release-integrity-and-verification)
- [Quality gates](#quality-gates)
- [Project status](#project-status)
- [Repository layout](#repository-layout)
- [Roadmap](#roadmap)
- [Known limits](#known-limits)
- [Contributing](#contributing)
- [License](#license)

---

## Why Hippo Shift

Laravel teams accumulate years of routes, models, jobs, policies, providers and operational glue. Modernizing that surface is rarely one problem. It is a chain of small, risky questions:

- What is actually in this application?
- Which routes, actions and dependencies are involved?
- What is safe to convert, and what has no documented target equivalent?
- Which Laravel and package versions are current?
- Did the generated Rust code compile, pass tests and behave the same?
- Did we preserve a way back if a conversion is wrong?
- Can we keep the machine awake long enough to finish a long run?
- Can an AI agent help without receiving unlimited control of the repository?

Hippo Shift turns those questions into first-class, inspectable surfaces.

It is **not** a code generator that claims success. It is a control plane that gathers evidence, records approvals and shows the difference between �compiled� and �migrated�.

### Design principles

| Principle | What it means in the product |
|---|---|
| **Read-only source** | Analysis, planning and conversion never write to the original Laravel folder. |
| **Pinned target** | Laravel for Rust defaults to `0.2.0`; the `0.3.0` profile is available but remains synthetic/unverified. Unknown APIs are rejected, not guessed. |
| **Evidence over optimism** | Eight validation levels; the gate opens only when all latest evidence passed. |
| **Reversible conversion** | Every overwritten and created file is recorded in a checkpoint with an approved revert. |
| **Local-first** | Data stays in SQLite on the machine; secrets stay in the OS keychain. |
| **Explicit approvals** | Privileged and destructive actions bind a canonical scope hash to a human decision. |
| **Supervised agents** | Coding CLIs are adapters behind one contract, not unrestricted shell access. |
| **Honest limits** | Structural conversion is labelled structural; static security scanning is not sold as an audit. |

---

## Screenshots

<table>
<tr>
<td width="50%">
<img src="docs/screenshots/dashboard.png" alt="Hippo Shift dashboard" />
<p align="center"><strong>Dashboard</strong><br/><sub>Projects, runs, evidence, providers and agents in one view.</sub></p>
</td>
<td width="50%">
<img src="docs/screenshots/analysis.png" alt="Laravel project analysis" />
<p align="center"><strong>Project Analysis</strong><br/><sub>Read-only structure, metadata, graph, warnings and risks.</sub></p>
</td>
</tr>
<tr>
<td width="50%">
<img src="docs/screenshots/planner.png" alt="Migration planner" />
<p align="center"><strong>Migration Planner</strong><br/><sub>PHP ? Rust plan with weighted phases and a separate Laravel Upgrade tab.</sub></p>
</td>
<td width="50%">
<img src="docs/screenshots/workspace.png" alt="Migration workspace" />
<p align="center"><strong>Migration Workspace</strong><br/><sub>A separate Rust target, checkpointed conversion and validation.</sub></p>
</td>
</tr>
<tr>
<td width="50%">
<img src="docs/screenshots/validation.png" alt="Testing and validation" />
<p align="center"><strong>Testing & Validation</strong><br/><sub>Compile, static analysis, tests, replay, security, behaviour and API contract.</sub></p>
</td>
<td width="50%">
<img src="docs/screenshots/compatibility.png" alt="API compatibility" />
<p align="center"><strong>API Compatibility</strong><br/><sub>Flutter/Dart calls mapped to Laravel and generated Rust routes.</sub></p>
</td>
</tr>
<tr>
<td width="50%">
<img src="docs/screenshots/mcp.png" alt="MCP configuration" />
<p align="center"><strong>MCP</strong><br/><sub>Read tools, approval-gated writes and client snippets.</sub></p>
</td>
<td width="50%">
<img src="docs/screenshots/power.png" alt="Power settings" />
<p align="center"><strong>Power-safe runs</strong><br/><sub>Keep the machine awake; optionally shut down when the last run ends.</sub></p>
</td>
</tr>
</table>

### Screenshots planned next

These sections are reserved for the next capture pass. Place files in `docs/screenshots/` using the names below.

| Planned screenshot | File |
|---|---|
| Chat attachments: images and documents | `docs/screenshots/chat-attachments.png` |
| Chat capture editor with annotations | `docs/screenshots/capture-editor.png` |
| Database studio and backups | `docs/screenshots/databases.png` |
| Reports, including native PDF | `docs/screenshots/reports.png` |
| Git staging, branches and pull requests | `docs/screenshots/git.png` |
| Skills library and activation | `docs/screenshots/skills.png` |
| Release and updater flow | `docs/screenshots/updates.png` |

See [docs/screenshots/README.md](docs/screenshots/README.md) for capture rules.

---

## Capabilities

### Understand first

- Composer metadata and Laravel/PHP constraints.
- Routes, controllers, models, form requests and migrations.
- Events, listeners, jobs, middleware, services, notifications, policies and resources.
- Dependency graph, cycles and unsupported capabilities.
- Tree hash so the source can be compared before and after � it should never change.

### Plan deliberately

- Versioned plans with weighted phases and task dependencies.
- Human approval before conversion.
- Separate **Laravel Upgrade** workflow for PHP/Laravel steps on a Git worktree.
- Build and orchestration briefs that do not pretend work happened.

### Convert reversibly

- Deterministic scaffolds against the pinned `laravel-rust = "=0.2.0"` profile.
- Structural conversion of models, requests, handlers, routes, config, middleware, events, listeners, jobs, services, notifications, policies and resources.
- Reviewer notes where payload or body semantics need manual work.
- Conversion checkpoints that snapshot overwritten files, record created files and support an approved revert.

### Prove the result

- `cargo check`, clippy, unit tests and integration tests.
- HTTP scenario replay against PHP and Rust.
- Static security scan.
- Normalized behaviour comparison.
- Route contract compatibility.
- A persisted evidence gate across all eight levels.

### Connect the client

- Flutter/Dart structural scanner for `http`, Dio and `http.Request` calls.
- Service classes, base URLs, path parameters, auth markers and refresh-token evidence.
- Laravel and Rust route columns, unmatched calls and a copyable Dart smoke test.

### Operate locally

- Caddy and local service supervision with checksummed installs, updates and rollback.
- PostgreSQL, MySQL, MariaDB, MongoDB, Redis and Valkey containers through Docker.
- MySQL 8.0/8.4 to PostgreSQL 18/19 portability: live catalog inspection, 1:1 findings, DDL with indexes/foreign keys, schema diff, approval-gated apply, table copy, canonical hashes, PHP tests, HTTP replay, cutover runbook and a safe code worktree. PostgreSQL 19 is preview.
- Extra databases/users, SQL backups and restore.
- Per-project storage locations, local Git, branches and pull requests.
- Native Markdown, JSON, HTML and PDF reports.

### Work with AI safely

- OpenAI-compatible, OpenRouter, DeepSeek, Ollama, Anthropic and Gemini providers.
- API keys and GitHub tokens in the OS keychain.
- ACP coding agents: OpenCode verified; Kilo, Claude Code and Codex adapters registered.
- Persisted agent sessions with `session/load` / `session/resume` fallback.
- Skills (`SKILL.md`) and MCP tools with explicit write approvals.

---

## The migration pipeline

```mermaid
flowchart LR
    A[Laravel project] -->|read-only| B[Project Analysis]
    B --> C[Migration Planner]
    C -->|human approval| D[Migration Workspace]
    D --> E[Laravel for Rust target]
    D --> F[Conversion checkpoint]
    F -->|approved revert| A
    E --> G[Compile / Clippy / Tests]
    E --> H[HTTP replay / Security / Behaviour]
    E --> I[API contract / Flutter mapping]
    G --> J{Evidence gate}
    H --> J
    I --> J
    J -->|all eight pass| K[Verified migration]
    J -->|missing or failed| L[Reported, never hidden]
```

The source folder is never the output. A checkpoint is the recovery boundary. The evidence gate is the completion boundary.

---

## Validation: eight levels, one evidence gate

| Level | Question | Evidence |
|---:|---|---|
| 1 | Does it compile? | `cargo check` |
| 2 | Is it clean under strict lints? | `cargo clippy --all-targets -- -D warnings` |
| 3 | Do unit tests pass? | `cargo test --lib` |
| 4 | Do integration tests pass? | `cargo test --tests` |
| 5 | Do real HTTP scenarios behave the same? | Approved replay against PHP and Rust base URLs |
| 6 | Does the generated tree contain high-signal security hazards? | Secrets, private keys, `unsafe`, wildcard CORS, disabled TLS, debug mode |
| 7 | Are status, content type and normalized JSON equivalent? | Explicit volatile keys and accepted paths |
| 8 | Is the API route contract present? | Analysed Laravel routes vs generated Rust routes, `/api` normalized |

The gate is **not** an average and **not** a checkbox inherited from an earlier run. It uses the latest record per level; a newer failure overrides an older pass.

### What level 6 is not

Level 6 is a static policy scan. It is useful and deterministic, but it does not replace a security audit, dependency review, fuzzing or a penetration test.

### What level 8 is not

Level 8 checks method and path compatibility, not every payload schema. Flutter payload tests are a future extension.

---

## Flutter/Dart compatibility

The Compatibility screen reads a Flutter project without modifying it.

Detected structurally:

- `http.get/post/put/patch/delete`
- Dio-style receivers such as `dio.get` and `client.post`
- `http.Request('METHOD', Uri.parse(...))`
- Base URL constants (`baseUrl`, `apiBaseUrl`, `API_URL`)
- Full URLs and interpolated path parameters
- Class names as service candidates
- Authorization/bearer markers and refresh-token flows

Mapping rules:

- `/api/posts` maps to Laravel `/posts` and Rust `/posts`.
- Concrete and `{param}` segments match by position.
- Laravel and Rust matches are shown separately.
- Unmatched calls are listed, never dropped.
- The generated Dart test is copyable and marks parameterized paths as skipped until a fixture exists.

---

## AI providers and coding agents

### Providers

Bring an OpenAI-compatible endpoint, OpenRouter, DeepSeek, Ollama, Anthropic or Gemini. Models are assigned per purpose (Planning, Chat, Conversion, Review). Keys live in the OS keychain and can fall back to a protected local file only when a keyring is unavailable.

### Agents

Coding agents are adapters behind the same ACP process contract:

| Agent | Status |
|---|---|
| OpenCode | Verified with a real ACP prompt |
| Kilo | Registered; timed out on the verification machine |
| Claude Code | Registered through `claude-code-acp`; requires bridge and authentication |
| Codex | Native Codex detected; ACP bridge and authentication still required |

Agent turns are read-only: permission requests are denied. Conversations persist the agent session id and try to resume before creating a new session. Switching agent clears the stale reference.

---

## Studio Local

- Checksummed service installs.
- Start/stop, port changes, updates and rollback.
- Caddy supervision.
- Docker-backed engines with version selection.
- Data volumes, logs, extra databases/users, SQL backup and restore.
- No local PHP server is started for this desktop app; Tauri serves the UI.

Docker is required only for local databases. The app reports when Docker itself is unavailable.

---

## Skills and MCP

- Import `SKILL.md` from a folder, ZIP or Git repository.
- Validate and activate skills per project.
- Optionally materialize skills into the target.
- MCP read tools work without writes; write operations require approvals.
- The MCP sidecar is packaged as a Tauri external binary; a debug installer contained both `laravel-forge-ai.exe` and `hipposhift-mcp.exe`.

---

## Reports and plugins

### Reports

Stored runs generate Markdown, JSON, HTML and **native PDF**. The PDF is generated in Rust without an external browser renderer; non-ASCII text is transliterated to the built-in Helvetica-safe form.

### Plugins

Plugins are manifest-only in this preview:

- `id`, `name`, `version`, `description`, `kind`
- capabilities
- allowlisted permissions
- optional relative entry file

The scanner rejects absolute paths, `..` traversal, duplicate ids, unknown permissions and missing entry files. It does **not** load or execute plugin code.

See [docs/PLUGINS.md](docs/PLUGINS.md).

---

## Power-safe long migrations

Long conversions should not be interrupted by sleep.

- **Prevent sleep**: active while at least one run is `running`.
  - Windows: `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)`
  - macOS: `caffeinate -i`
  - Linux: `systemd-inhibit`
- **Shut down when done**: after the last running migration in the session reaches zero, schedule a 60-second shutdown. The UI confirms before enabling, records it in the audit log, and allows cancellation.

The display may still turn off; the system is kept awake. Shutdown is intentionally not fired automatically in test environments.

---

## Security model

| Area | Control |
|---|---|
| Provider/GitHub secrets | OS keychain; SQLite does not hold raw secrets |
| Commands | argv arrays, no shell, timeouts |
| Privileged actions | Canonical scope hash + approval |
| Original repository | Read-only |
| Conversion | Checkpoint + approved revert |
| Target APIs | Allowlist from pinned profile |
| Flutter/plugin scanners | Read-only; no project code execution |
| Agent permissions | ACP permission requests denied |
| Evidence | Persisted per level; failures cannot be hidden by older passes |

See [SECURITY.md](SECURITY.md) and [docs/SECURITY.md](docs/SECURITY.md).

---

## Architecture

```mermaid
flowchart TB
    UI[React UI<br/>Tauri WebView2 / WKWebView / WebKitGTK]
    IPC[Tauri IPC commands]
    UI --> IPC
    IPC --> CORE[forge-core<br/>domain + state machine]
    IPC --> STORE[forge-storage<br/>SQLite + migrations]
    IPC --> LARAVEL[forge-laravel<br/>scan + PHP extract + graph]
    IPC --> MIG[forge-migration<br/>profiles + converters + planner]
    IPC --> VAL[forge-validation<br/>compile + security + replay + contract]
    IPC --> FLUTTER[forge-flutter<br/>Dart scan + mapping]
    IPC --> AI[forge-ai + forge-agents<br/>providers + ACP]
    IPC --> LOCAL[forge-local<br/>services + databases]
    IPC --> REPORT[forge-reporting<br/>MD / JSON / HTML / PDF]
    IPC --> PLUGINS[forge-plugins<br/>manifest contract]
    IPC --> MCP[forge-mcp<br/>stdio bridge]
    STORE --> DB[(Local SQLite)]
    VAL --> CARGO[cargo]
    MIG --> TARGET[Laravel for Rust target]
```

The React UI is a view over local commands. Business rules live in Rust crates and are testable without a browser.

---

## Tech stack

| Layer | Technology |
|---|---|
| Desktop shell | Tauri 2 |
| UI | React 19, TypeScript, Vite, TanStack Query |
| Styling | Tailwind CSS and a token-based UI kit |
| Core | Rust 2024 edition |
| Storage | SQLite via sqlx, versioned migrations |
| Validation | cargo, HTTP replay, static scan, contract comparison |
| Migration target | Laravel for Rust `0.2.0` default; `0.3.0` profile available (unverified) |
| Agents | ACP JSON-RPC over stdio |
| Local databases | Docker |
| Reports | Native Markdown/JSON/HTML/PDF |
| CI | GitHub Actions workflows for Windows, macOS, Linux |

---

## Getting started

### Requirements

- Rust stable with edition 2024 support
- Node.js 20+
- pnpm 9+
- Git
- Platform prerequisites for Tauri 2
- Docker (optional, local databases)
- Flutter (optional, only to run generated contract tests)

### Run from source

```bash
corepack enable
pnpm install
pnpm build
pnpm tauri dev
```

### Build a desktop binary

```bash
pnpm tauri build
```

Production installer signing requires your own platform credentials. A debug NSIS installer containing the desktop app and MCP sidecar was verified locally.

---

## First migration

1. **Add the Laravel project** in Project Library. Analysis reads the folder directly.
2. **Run analysis** and review routes, models, warnings and unsupported capabilities.
3. **Generate and approve** a Migration Planner plan.
4. **Create a Laravel for Rust target** with the pinned scaffold.
5. **Convert** one controller and its related surface into that target.
6. **Validate** levels 1�8 in the Testing & Validation screen.
7. **Review the diff** and use checkpoint revert if the conversion is wrong.
8. **Export** a report and keep the evidence with the release.

The original PHP folder does not change.

---

## Commands

Moving to Laravel Rust: `php artisan` becomes `laravel`.

The commands you type every day keep their names. In a Laravel Rust 0.2 app, the `laravel` CLI runs them; where the CLI is not installed, use `cargo run --` with the same command.

| PHP / Laravel | Laravel Rust 0.2 |
|---|---|
| `php artisan dev` | `laravel dev` |
| `php artisan serve` | `laravel serve` |
| `php artisan migrate` | `laravel migrate` |
| `php artisan migrate:fresh --seed` | `laravel migrate:fresh --seed` |
| `php artisan migrate:status` | `laravel migrate:status` |
| `php artisan make:migration` | `laravel make:migration` |
| `php artisan route:list` | `laravel route:list` |
| `php artisan queue:work` | `laravel queue:work` |
| `php artisan schedule:work` | `laravel schedule:work` |
| `php artisan db:seed` | `laravel db:seed` |
| `php artisan cache:clear` | `laravel cache:clear` |
| `php artisan key:generate` | `laravel key:generate` |
| `php artisan test` | `cargo test` |

The gaps tell you how the framework thinks: there is no `migrate:rollback`, because migrations only run forward.

---

## Release integrity and verification

Hippo Shift releases include a signed integrity manifest so you can check that the files you downloaded are the files produced by the authorized GitHub Actions workflow.

### What is published

New preview and signed releases built by the updated workflow are published with:

- The platform installers (`.exe`, `.msi`, `.dmg`, `.AppImage`, `.deb`, and `.rpm` when generated).
- `SHA256SUMS`: one SHA-256 hash per distributable artifact.
- `SHA256SUMS.sigstore.json`: the Sigstore bundle for the manifest.

`SHA256SUMS` is generated after all platform builds finish and is signed once. The manifest itself is excluded from its own hash list. The signature and bundle are excluded as well.

Releases published before this integrity flow do not have a Sigstore bundle.

### What Sigstore adds

- **Sigstore** is an open standard and public infrastructure for signing software artifacts.
- **Keyless signing** obtains a short-lived certificate from **Fulcio** using the workflow's GitHub OIDC identity. There is no permanent private key in the repository or in GitHub secrets.
- **Rekor** records the signature in a public transparency log.
- **SHA-256** proves that each downloaded installer matches the signed manifest. It detects altered or truncated files.

The signature proves the manifest came from the named repository, workflow, and Git ref. It does not prove the software is free of malware, and it does not replace platform code signing.

### Verify a release

Download all files from the release into one directory, including `SHA256SUMS` and `SHA256SUMS.sigstore.json`. Verify the signature first, then the hashes.

The identity must match the workflow and Git ref that signed the release exactly. For a release built by `release-builds.yml`:

```text
https://github.com/SNGLL-Labs/hippo-shift/.github/workflows/release-builds.yml@refs/tags/v0.1.1
```

For a signed stable release:

```text
https://github.com/SNGLL-Labs/hippo-shift/.github/workflows/release.yml@refs/tags/v0.2.0
```

#### Linux and macOS

```bash
bash scripts/verify-release.sh \
  --identity "https://github.com/SNGLL-Labs/hippo-shift/.github/workflows/release-builds.yml@refs/tags/v0.1.1" \
  --dir ./hippo-shift-download
```

The script checks that Cosign is installed, verifies the Sigstore bundle against the exact identity and `https://token.actions.githubusercontent.com`, then verifies every hash in `SHA256SUMS`.

You can also do it manually:

```bash
cosign verify-blob SHA256SUMS \
  --bundle SHA256SUMS.sigstore.json \
  --certificate-identity "https://github.com/SNGLL-Labs/hippo-shift/.github/workflows/release-builds.yml@refs/tags/v0.1.1" \
  --certificate-oidc-issuer "https://token.actions.githubusercontent.com"

sha256sum -c SHA256SUMS          # Linux
shasum -a 256 -c SHA256SUMS      # macOS
```

#### Windows PowerShell

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\verify-release.ps1 `
  -Identity "https://github.com/SNGLL-Labs/hippo-shift/.github/workflows/release-builds.yml@refs/tags/v0.1.1" `
  -Directory .\hippo-shift-download
```

The PowerShell script performs the same checks using Cosign and `Get-FileHash`.

Install Cosign from the [official Sigstore installation guide](https://docs.sigstore.dev/cosign/system_config/installation/).

### Limitations

- Sigstore verifies the manifest's origin and integrity; it is not an antivirus scan.
- It does not remove Windows SmartScreen warnings.
- It is not a replacement for Windows Authenticode signing.
- It is not a replacement for macOS Developer ID signing and notarization.
- Rekor is public. The signature and certificate are public evidence, not secrets.
- The preview workflow rejects branch refs so release signatures use the tag identity, not a mutable branch. Manual rebuilds must dispatch against the existing tag ref.

---

## Quality gates

```bash
pnpm lint
pnpm typecheck
pnpm test
pnpm build

cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Current local verification:

| Gate | Result |
|---|---|
| Rust tests | **185 passed** |
| Frontend tests | **9 passed** |
| Rust formatting | pass |
| Clippy with `-D warnings` | pass |
| Frontend build | pass |
| ESLint | pass |
| Debug Tauri build | pass |

CI is green on Windows, Ubuntu and macOS through GitHub Actions using Rust stable, Node 24 and the pnpm version pinned by `packageManager`. The local verification above matches the CI jobs.

---

## Project status

| Area | Status |
|---|---|
| Analysis | Delivered |
| Planner + Laravel Upgrade | Delivered |
| Structural converters | Delivered for the implemented modules |
| Checkpoints + revert | Delivered for conversion |
| Validation levels 1�8 | Delivered for the Rust target |
| Flutter/Dart mapping | Delivered structurally |
| Providers + ACP adapters | OpenCode verified; others registered |
| Studio Local + databases | Delivered; Docker required |
| Skills + MCP | Delivered |
| Reports | Delivered, including native PDF |
| Plugins | Manifest contract validated; execution not enabled |
| CI | Passing on Windows, Ubuntu and macOS |
| Signed installers | Pending external signing credentials |
| macOS/Linux release verification | Pending hardware/CI |

This is a public preview, not a claim of production readiness for every platform.

---

## Repository layout

```
apps/desktop              Tauri shell, React UI, IPC, sidecar
apps/desktop/src-tauri    Rust commands, power manager, MCP host
crates/core               domain, state machine, redaction
crates/storage            SQLite schema and repositories
crates/platform           process runner, paths, git, hashing
crates/toolchain          tool detection and install plans
crates/ai                 provider clients and Executor contract
crates/agents             ACP client, OpenCode/Kilo/Claude/Codex
crates/laravel            scanner, PHP extractor, graph, upgrades
crates/migration          profiles, converters, planner
crates/validation         compile, security, replay, contract, evidence
crates/flutter            Dart extraction and API mapping
crates/reporting          Markdown, JSON, HTML, PDF
crates/plugins            manifest contract and validation
crates/skills             SKILL.md parsing and imports
crates/mcp                stdio MCP bridge
target-profiles           versioned capability profiles
examples                  fixture Laravel app and example plugin
docs                      integration, security and screenshot guides
```

---

## Roadmap

### Delivered in the preview

- [x] Project analysis and dependency graph
- [x] Versioned migration planner and Laravel Upgrade workflow
- [x] Real Laravel for Rust 0.2.0 scaffold and structural converters
- [x] Conversion checkpoints and approved revert
- [x] Validation levels 1�8 and persisted evidence gate
- [x] Flutter/Dart route mapping and copyable smoke test
- [x] Provider integration, OS keychain and ACP adapters
- [x] Agent session persistence and resume fallback
- [x] Studio Local services and databases
- [x] Skills, MCP, reports and native PDF
- [x] Plugin manifest contract
- [x] Power-safe long migrations and document attachments
- [x] Open-source repository documentation

### Next

- [ ] Real model keys, Kilo authentication, Claude/Codex ACP bridges
- [ ] Signed Windows/macOS/Linux installers
- [ ] Deeper semantic converter bodies and payloads
- [ ] Flutter payload contract tests
- [ ] Plugin execution host with sandboxing and approvals
- [ ] SQLite restore recreation verification and SQLite backup tests
- [ ] Spanish coverage for remaining long-form technical prose

---

## Known limits

- Laravel for Rust is pre-1.0; the target is pinned and unknown APIs are rejected.
- Structural converters compile where verified, but complex bodies and payloads require review.
- Flutter mapping is structural, not a Dart type checker or payload test.
- Level 6 is a high-signal static scan, not an audit.
- Plugin code is not executed.
- Kilo, Claude Code and Codex still need real authenticated verification.
- Signed installers have not been produced from this workspace; CI is green.
- macOS and Linux release behaviour has not been tested on the Windows development machine.
- Some long-form UI prose and backend error messages may remain English even in Spanish mode.

---

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md). Keep the original project read-only, add behavior tests, and report what you actually verified.

For security issues use [SECURITY.md](SECURITY.md), not a public issue.

---

## License

Dual-licensed under the [MIT License](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option.

<div align="center">
<sub>Built by SNGLL Labs. Laravel manager and migrator to Rust, all in one.</sub>
</div>


