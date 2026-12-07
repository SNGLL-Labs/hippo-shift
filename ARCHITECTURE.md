# Architecture

## Shape

Hippo Shift is one Tauri 2 process. The React UI talks to Rust through typed IPC commands; long work writes durable state to SQLite and never relies on a process exit as proof of success.

```
React 19 â”€â”€invoke/typed bridgeâ”€â”€â–º src-tauri commands â”€â”€â–º crates/*
   â–²                                    â”‚                    â”œâ”€ SQLite (sqlx, WAL)
   â””â”€â”€â”€â”€â”€â”€â”€â”€ events / query â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”˜                    â”œâ”€ git / php / cargo / composer (argv)
                                                             â”œâ”€ OS keychain (secrets only)
                                                             â””â”€ provider HTTPS APIs
```

The original Laravel directory is only read. Writes happen in:

1. a git worktree created for a PHP upgrade,
2. a new target directory for generated Rust.

## Crates

| Crate | Responsibility |
|---|---|
| `forge-core` | identifiers, error type, task state machine, secret redaction, timestamps, defaults |
| `forge-storage` | SQLite schema/migrations and repositories |
| `forge-platform` | argv process runner, path containment, git, tree hashing, sandbox |
| `forge-toolchain` | tool registry, version parsing, detection, install plans |
| `forge-ai` | `Executor` contract, OpenAI-compatible, Anthropic and Gemini clients, SSE, cost |
| `forge-agents` | ACP JSON-RPC client, OpenCode/Kilo adapters |
| `forge-laravel` | Composer metadata, scanner, PHP extractor, graph, risks, upgrade plan |
| `forge-migration` | pinned target profile, converters, allowlist, 16-phase planner, plan chat |
| `forge-validation` | `cargo` runner, normalization-aware HTTP comparison |
| `forge-reporting` | Markdown/JSON/HTML reports |
| `laravel-forge-ai` (src-tauri) | IPC commands, approval gates, keychain access, orchestration |

## Core contracts

```rust
#[async_trait]
trait Executor {
    async fn complete(&self, request: CompletionRequest, deltas: Option<DeltaSender>)
        -> Result<CompletionResponse>;
    fn caps(&self) -> ExecutorCaps;
}

#[async_trait]
trait AgentAdapter {
    fn kind(&self) -> &'static str;
    async fn run_task(&self, task: &AgentTask, deltas: Option<DeltaSender>)
        -> Result<AgentOutcome>;
}

trait Sandbox { async fn provision(&self, run_id: &str) -> Result<SandboxHandle>; /* ... */ }
```

The provider client is the default executor. Agents are adapters behind the same supervision boundary: they receive a prompt and a working directory, and every `session/request_permission` is answered with `cancelled`.

## Target profile and anti-hallucination

`target-profiles/laravel-rust/0.2.0.toml` is the only source of truth for what generated code may use. It contains imports, column type mapping, the API allowlist and known unsupported capabilities.

Every generated file is parsed with `syn`, all `laravel::*` paths are collected and compared with the allowlist. A path outside the profile fails the draft with `UnknownTargetApi` and the task goes to `needs_review`. Generated code is never "fixed" by guessing.

## Task lifecycle

`Pending â†’ Analyzing â†’ InProgress â†’ Generated â†’ Compiling â†’ Testing â†’ Passed | Failed | NeedsReview â†’ Approved | Skipped`

Transitions are enforced in `forge-core::state`; a task cannot jump from `Generated` to `Passed`.

## Durable runs

`runs` and `jobs` are persisted. On startup the app marks `running` runs as `interrupted` and requeues jobs with expired leases. Artifacts are recorded with SHA-256 so a task is only considered complete when its files exist unchanged and its validation evidence exists.

## Approvals

A privileged action has a canonical JSON scope (program, argv, working directory, file, target version). The UI shows it verbatim, the user accepts it, and `approval_create` stores the SHA-256 of that scope. The command recomputes the hash and refuses to run without a matching approved row. Installers, `composer update`, `cargo check` and upgrade steps all use this path.

## Deliberate deviations from the original plan

| Plan | Implemented | Why |
|---|---|---|
| `tree-sitter-php` | deterministic structural extractor (`forge-laravel::extract`) behind a module boundary | No compiler available in the authoring environment; a hand-rolled extractor is auditable and testable now. Tree-sitter is the next step and only touches one module. |
| `tauri-specta` bindings | hand-written `src/lib/ipc.ts` mirroring the command contract | Codegen could not be compiled or verified; the mirrored types keep the same guarantee and can be replaced later. |
| Askama templates | direct HTML builder with escaping | Removes a compile-time template dependency; output is covered by tests. |
| Docker sandbox in v1 | native per-run directories + scratch database plan | Docker is not installed on every target machine; the `Sandbox` trait leaves room for it. |
| SQLite-only scratch | same engine as the project, scratch name per run | Required for credible behaviour comparison. |

## Frontend

React 19, strict TypeScript, Tailwind 4, Zustand for the selected project/theme, TanStack Query for server state, Monaco for the PHP/Rust editors, sonner for notifications. Pages never invent data: empty states describe what to do, and every button calls a real command.

## Verification status

`DEVELOPMENT_STATUS.md` records exactly what was executed. This snapshot did not run `cargo` or `pnpm` inside the authoring sandbox, so the build is code-complete but **unverified** until CI or a local run succeeds.

## Git, GitHub and updates

Three libraries keep the new modules independent from Tauri:

- `forge-git` — argv-only Git CLI wrapper. Parses porcelain v2 status (staged/worktree/rename/conflict), diffs, logs, branches, remotes, fetch/pull/push/merge/stash and clone streaming. It never uses a shell or passes a token in argv.
- `forge-github` — OAuth device flow, REST client (`user`, repositories, releases, pull requests, reviews, comments), ETag-aware release reads and typed errors.
- `forge-updates` — semver normalization and stable/prerelease update decisions.

Tauri commands in `commands/{git,github,updates,git_ai}.rs` apply approvals, audit entries, SQLite caching and event streaming. `tauri-plugin-updater` performs signature verification, download and installation; `tauri-plugin-process` relaunches after install.

SQLite migration `0002_git_github_updates.sql` adds `project_locations`, update history, release notes cache, GitHub accounts/repositories, Git caches, Pull Request cache and sync history, plus project metadata columns. Secrets stay in the keychain (`hipposhift` service); SQLite stores references only.

The UI adds Updates, GitHub, Source Control, Branches and Pull Requests, extends Projects into the Project Library, and renders release notes with `react-markdown` + `rehype-sanitize`.
