# Development status

Last updated: 2026-12-10

## Dependency refresh (2026-12-10)

- PC toolchain is current: Rust/Cargo `1.100.1`, rustup `1.29.3`, pnpm `12.28.0`; `rustup check` reports no update.
- `cargo outdated --workspace --depth 1` reports no outdated direct Rust dependencies.
- Workspace MSRV is now `1.99`, matching the published `laravel-rust` 0.3.0 minimum.
- Updated Rust majors: Tauri `2.13`, sqlx `0.9`, reqwest `0.13`, tree-sitter `0.27`, keyring `4`, zip `9`, rand `0.10`, syn `3`, toml `1`, ulid `3`, base64 `0.23`, sha2 `0.11`, windows-sys `0.101`.
- Updated frontend majors: Vite `8`, Vitest `5`, ESLint `10`, Monaco `0.58`, lucide-react `1`, sonner `2`, tailwind-merge `3`, jsdom `31`, `@types/node` `26`.
- TypeScript remains `5.9.3` because typescript-eslint 8 requires `<6.1.0`; TypeScript `7.0.2` is available but not peer-compatible.
- `laravel-rust` `0.3.0` was published on 2026-12-08 and is the latest; the 0.3.0 profile remains synthetic/unverified and 0.2.0 remains the default conversion target.

Verified after refresh:
- `cargo test --workspace --locked`, clippy with `-D warnings`, and `cargo fmt --all --check` passed.
- `pnpm build`, `pnpm lint` and 9 Vitest tests passed.
- Vite build now uses Vite 8; Monaco workers import through the new `monaco-editor/editor/...` exports.

## Roadmap completion pass (2026-12-09)

Delivered in the working tree:
- PHP route extraction now uses `tree-sitter-php`; grouped `prefix()`/`middleware()` scopes are resolved, with the structural regex kept only as a parse-error fallback.
- Flutter/Dart extraction now uses `tree-sitter-dart`; request body field names from `data`/`body` maps are reported.
- Synthetic `laravel-rust` `0.3.0` profile added and loaded explicitly as synthetic/unverified.
- Conversion creates one checkpoint per generated draft; Workspace lists task checkpoints and can revert a selected task.
- Conversion requires an approved plan, generates direct `belongsTo` dependency models, and infers request field types from the migration.
- Chat mode policy is enforced: Ask uses `chat_send`, Plan/Orchestrate/Build require their matching conversation mode.
- Navigation is grouped into Overview, Analyze, Convert, Git & GitHub, AI & automation, and Local environment, with a short explanation per section and a five-step workflow guide on the Dashboard.

Verified:
- `cargo test --workspace --locked` passed.
- `cargo fmt --all --check` and clippy with `-D warnings` passed.
- `pnpm build`, `pnpm lint` and 9 Vitest tests passed.

Still external or partial:
- Authenticode and macOS notarization need credentials.
- Full per-file history, semantic converter bodies, scratch-database replay, Flutter payload-schema assertions, full i18n prose/E2E and Studio Local role-grant editing remain.

## Verification statement

Verified on Windows (2026-12-07) after the session's bash permissions were extended and pnpm was installed:

| Command | Result |
|---|---|
| `pnpm install` | ok (321 packages) |
| `pnpm build` (strict `tsc --noEmit` + Vite) | ok |
| `pnpm lint` | ok |
| `pnpm test` | 9 tests passed |
| `cargo check --workspace --all-targets` | ok |
| `cargo test --workspace` | **185 tests passed, 0 failed** |
| `cargo fmt --all --check` | ok |
| `cargo clippy --workspace --all-targets -- -D warnings -A too_many_arguments -A uninlined_format_args -A redundant_closure -A should_implement_trait` | ok |

Numbers: 185 Rust tests across 17 crates and 9 Vitest cases. CI runs the same gates on Windows, macOS and Ubuntu, but the CI workflow itself has not run yet.

## Validation levels and evidence gate (2026-12-07)

Delivered:
- Migration `0009_validation_evidence` stores level evidence by project and target path. The gate uses the latest record per level, so a newer failure cannot be hidden by an older pass.
- Level 5 functional replay sends approved HTTP scenarios to a PHP base URL and a Rust base URL, then compares status, content type and JSON body using the existing normalization rules.
- Level 6 security scans the generated target for literal credentials, private keys, unsafe Rust, wildcard CORS, disabled TLS verification and debug mode. It is a static policy scan, not a penetration test.
- Level 8 API compatibility extracts routes from the analysed Laravel project and compares method/path with generated Rust route calls, normalizing the `/api` mount prefix.
- Level 1 compilation and levels 2–4 cargo runs now record evidence. Level 7 comparison records evidence when a project and target are supplied.
- UI: Testing & Validation now has Compilation, Functional replay, Security scan, API compatibility and Evidence gate sections. The gate lists all eight levels and shows ready only when all latest records passed.
- UI: Project Analysis has an Add folder action and a registered-project selector showing the readable source path. Migration Planner uses two tabs, **Planner to Migration Rust** and **Laravel Upgrade**. Migration Workspace explains the PHP-to-Rust flow. MCP configuration snippets are full-width and stacked vertically.

Verified on Windows:
- A temporary Rust target with three routes passed compilation, clippy, unit tests, integration tests, security scan and API compatibility.
- Two HTTP replay scenarios against local PHP-shaped and Rust-shaped servers matched (2/2).
- Behaviour comparison returned `equivalent`.
- With all eight evidence records present, `validation_gate` returned `ready: true` and â€œall eight validation levels have passing evidenceâ€.
- Gates: 174 Rust tests, 9 frontend tests, `cargo fmt --check`, clippy with `-D warnings`, frontend build, ESLint and debug Tauri build.

Limits:
- Scenario replay is HTTP-level; scratch databases and mutation-heavy scenarios are not automated yet.
- Level 8 checks method/path contracts, not full payload schemas or Flutter/Dart mappings.
- Security is a high-signal static scan; it does not replace an audit.

## Flutter/Dart compatibility (2026-12-07)

Delivered:
- New `forge-flutter` crate scans `.dart` files without modifying the Flutter project.
- Detects `http.get/post/put/patch/delete`, Dio-style receivers, and `http.Request('METHOD', ...)`.
- Extracts service class names, base URL constants, full URLs, interpolated path parameters, auth markers and refresh-token flows.
- Maps calls to the stored Laravel routes and optionally to generated Rust routes from `src/routes`; both `/api` normalization and parameter segments are matched.
- API Compatibility UI lets the user choose the Flutter folder and optional Rust target, then shows mapped/unmatched calls, Laravel and Rust columns, refresh flows and a copyable Dart smoke contract test.
- Generated tests skip parameterized paths until a fixture supplies values; bodies and headers are not interpreted.

Verified:
- Temporary Flutter project with `http` and `dio` calls: 3/3 calls mapped to Laravel and 3/3 to generated Rust routes; one refresh-token flow detected.
- Raw `http.Request` and full-URL extraction covered by unit tests.
- UI scan executed through WebView2 and displayed the mapping table and generated contract output.
- At that checkpoint: 178 tests, fmt, clippy `-D warnings`; frontend build and ESLint passed.

Limits:
- Structural regex extraction, not a Dart type checker or `tree-sitter-dart`.
- Contract tests are route smoke tests, not payload-schema tests.
- Refresh flows are found as evidence; refresh behavior is not rewritten.
- No Flutter repository is modified automatically.

## Agents, i18n, PDF and plugins (2026-12-07)

Delivered:
- ACP conversation session ids are persisted in `chat_conversations.agent_session_ref`. A turn tries `session/load` then `session/resume`, falling back to a new session and saving its id. Switching agent clears the stale session reference.
- Claude Code and Codex adapters are registered with `claude-code-acp`/`claude` and `codex-acp`/`codex` candidates, path settings, environment overrides and probes. OpenCode 2.4.5 remains the verified ACP agent; Codex 0.174.0 was detected natively, but its ACP bridge was not verified.
- Shared UI i18n phrase layer translates navigation, page headers, cards, buttons, fields, placeholders, table headers and common statuses in Spanish, with English fallback. Long technical prose can remain English until translated.
- Native PDF report output (no external renderer); a real run produced a 1,621-byte `%PDF-1.4` file.
- `forge-plugins` manifest contract with id/version/kind/capability/permission validation, traversal rejection and duplicate detection. Settings scans a plugin directory; code is never loaded or executed.
- Open-source repository prep: README, CONTRIBUTING, SECURITY, plugin guide, issue templates and a valid example manifest.

Verified:
- PDF header and xref generation unit tested and generated from a stored run.
- Plugin example scanned as `1 valid of 1 manifests; 0 parse errors`.
- Agent probe returned Claude, Codex, Kilo and OpenCode adapters; OpenCode 2.4.5 and Codex 0.174.0 were detected.
- Spanish UI switch exercised in the live WebView; dashboard and shared controls render in Spanish.
- Gates: 184 Rust tests, 9 frontend tests, fmt, clippy `-D warnings`, frontend build, ESLint and debug Tauri build.

Limits:
- Claude/Codex ACP bridges require their own installation and authentication; Kilo still times out on this machine.
- Agent session resume is implemented but a live resumed turn was not verified with an authenticated agent.
- Some long-form technical prose and backend error strings remain English.
- Plugin execution, sandboxing and resource limits are future work.
- Signed installers and real CI runs require external credentials.

## Power management and file attachments (2026-12-07)

Delivered:
- Settings exposes two power controls: prevent sleep while at least one run is `running`, and shut down about 60 seconds after the last running migration finishes. Enabling shutdown requires confirmation.
- Windows uses a dedicated thread calling `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)`; the display may still turn off. macOS uses `caffeinate -i`; Linux uses `systemd-inhibit`.
- The watchdog polls running runs every second, records the shutdown request in the audit log, and cancels a pending shutdown when the setting is disabled or the app exits.
- Chat accepts local images and documents besides screenshots. Allowed types include PNG/JPEG/WebP/GIF, PDF, text, Markdown, CSV, JSON, YAML, ZIP, DOC/DOCX, XLS/XLSX, PPT/PPTX and LOG; limit 8 MiB and five pending files.
- Documents are copied to the app data directory and linked to the message. Image attachments preview in chat; documents show their filename and reveal in the file manager. The provider is told it receives text only; agents receive the saved path.

Verified:
- A real run was switched to `running`: `power_status` reported `inhibiting: true`. After restoring it to `paused`, it reported `running: 0, inhibiting: false`.
- A real text document was imported: kind `document`, SHA-256 stored, MIME returned as `text/plain`, then removed with its conversation.
- The chat UI previewed a pending text file and image and kept Send enabled without text.
- Shutdown execution was intentionally not triggered on this machine; only the transition predicate and scheduling path are covered by tests.
- Gates: 185 Rust tests, 9 frontend tests, fmt, clippy, frontend build and ESLint.

## Runtime smoke test (2026-12-05)

The debug desktop binary (`pnpm tauri build --debug --no-bundle`) was launched and driven through WebView2 DevTools against `examples/fixtures/laravel11-blog`:

- Project add, analysis (9 files, 3 routes, 2 models), 16-phase plan (17 tasks), plan approval, upgrade plan (11 → 12 → 13), requirement detection, agent probe, report generation and gated `cargo check` all executed.
- Conversion wrote `src/models/post.rs`, `src/http/requests/store_post_request.rs`, `src/routes/api.rs` and `src/http/handlers/post.rs` to a scratch target; each conversion row stored its PHP source.
- Fixed during the test: Tauri JS/Rust version mismatch, `.cmd` shim quoting (pnpm/npm are now detected), upgrade constraint chaining, conversion parent-directory creation order, controller source path, `timestamps`/`softDeletes` type mapping, and Laravel constraint display when no lock file exists.
- `cargo test --workspace` (130) and clippy remain green.

The spike still does not wire generated modules into `src/lib.rs`/`app.rs`, so `cargo check` on the target succeeds vacuously; converting `Post` also references `crate::models::User` without generating it.

## Git, GitHub and updates (2026-12-05)

Delivered:

- SQLite migration `0002` (project metadata/locations, update history, release cache, GitHub account/repositories, Git caches, Pull Request cache, sync history) applied successfully to the existing database.
- Project Library with locations, refresh, safe record deletion and approval-gated file deletion.
- `forge-git` with porcelain v2 parsing, diff/stage/unstage/commit/log/branches/remotes/fetch/pull/push/merge/stash and streaming clone.
- Source Control and Branches pages; the full flow (modify, stage, diff, commit, create branch, switch) was exercised against a temporary repository.
- Approval scope matching was exercised end to end (discard with a canonical hashed scope).
- GitHub device flow, repository sync, clone, Pull Requests and release notes implemented in `forge-github` and the GitHub/PR pages.
- AI Git commands for commit message, diff explanation, staged review, PR description and conflict help.
- Updates detection (semver, stable/prerelease), SQLite settings/history, Tauri updater plugin with signature verification, progress events and restart command.
- Release workflows for Windows/macOS/Linux that only publish after `ci.yml` passes.

Live-service limits at this snapshot:

- The GitHub device flow was not exercised against GitHub (no OAuth Client ID configured); API parsing and the UI state machine are implemented but need a real client id.
- No signed release was installed end to end; a development signer key was generated outside the repository and the public key is configured, but CI signing requires the real secrets.
- A project inside a parent repository operates on that parent repository root; the UI now displays the repository root explicitly. Destructive commands still require approval.

## Studio Local — Phase 2 (2026-12-05)

Delivered and exercised on Windows against the real Caddy release:

- New `forge-local` crate: supervisor (PID/state/logs/restart/backoff/process-tree stop), real port checks, GitHub release catalog, verified extraction (SHA-256 and SHA-512), Caddy adapter.
- Migration `0003` + `0004` for services, versions, backups and `latest_version`; existing data preserved.
- Commands for adapters, catalog, install, start/stop/restart, edit port, check updates, update, rollback, uninstall version, logs and remove service.
- Studio Local page in the sidebar with install dialog, service state, port, update check/install/rollback, versions and logs.
- Caddy 2.11.9 installed from the verified Windows zip (SHA-512), started on 8090 and returned HTTP 200; port changed to 8092 (old port closed), downgraded to 2.11.8, updated to 2.11.9 and rolled back to 2.11.8; service stopped and tree cleanup verified on app exit.
- Caddyâ€™s config/autosave is redirected into the service directory instead of the userâ€™s global Caddy state.

Studio Local now includes Docker-backed PostgreSQL, MySQL, MariaDB, MongoDB, Redis and Valkey: Docker Hub version selection, create, connection URL copy, start/stop, logs, delete with volume removal, database listing/creation, SQL backups with the last 10 kept and restore into the current database. Database users can now be listed and created (PostgreSQL/MySQL/MariaDB/MongoDB) with grants on the instance database. Remaining: role/grant editing, full dump-with-create, RustFS/Silo runtime specs and S3, domains/TLS/DNS, project profiles, Build & Test, monitoring history and PTY terminal.

## Phase 6 slice and branding polish (2026-12-06)

Delivered:

- Plan mode creates a planner revision, persists the chat messages, adds a phase/task summary and refreshes the plan.
- Orchestrate mode returns a read-only execution brief from the plan and task states; it does not start or change tasks.
- Build mode runs `cargo check` in the latest generated target after an explicit confirmation, records the approval and appends the result to the conversation.
- Mode selector offers Ask, Plan, Orchestrate and Build; non-Ask modes refuse screenshots.
- Left navigation and Roadmap are semibold.
- Header, chat rail, window and document titles use â€œLaravel Rust Studioâ€; the rail shows the hippo logo and â€œHippo Shiftâ€.
- The MCP sidecar is prepared by `scripts/prepare-sidecar.mjs`, declared as a Tauri external binary and included in MSI/NSIS bundles.
- Validation page can now run `cargo clippy`, `cargo test --lib` and `cargo test --tests` in a chosen target, with an approved scope and audit entry.
- Studio Local Databases uses Docker for PostgreSQL, MySQL, MariaDB, MongoDB, Redis and Valkey: Docker Hub version list, create, data volume, connection URL copy, start/stop, logs and delete with volume removal.
- Provider secrets use the OS keyring with a user-only file fallback when the keyring is not readable; the mock-provider integration test exercised real chat streaming and a planner revision.
- Roadmap rewritten with Delivered/Partial/Not started/Not verified status and evidence.
- Conversion creates a minimal laravel-rust 0.2.0 scaffold when the target is empty. The generated project compiled with `cargo check` against the published 0.2.0 crate.
- Config converter extracts top-level `env()` fields from Laravel `config/*.php` into a generated `laravel::config::Section`; the generated config compiled against 0.2.0. Scaffold now includes `src/config/generated.rs`.
- Middleware extraction generates `#[middleware]` pass-through functions with a manual-review reason for each Laravel `handle()` body. Scaffold includes `src/http/middleware/generated.rs`; the generated middleware compiled against 0.2.0.
- Event and listener extraction generates `#[derive(Event)]` structs and `#[listener]` functions; payload fields and listener bodies require review. Scaffold includes `src/events` and `src/listeners`; generated files compiled against 0.2.0.
- Job extraction generates structs with an async `handle`; bodies require review. Scaffold includes `src/jobs`; generated jobs compiled against 0.2.0.
- Service extraction covers `app/Services` and `*Service.php`, generating structs with the Laravel method list for manual porting. Scaffold includes `src/services/generated.rs`.
- Notification extraction generates notification structs; channel methods and bodies require review. Scaffold includes `src/notifications/generated.rs`.
- Policy extraction generates unit structs with an empty `#[policy]` impl; abilities require review. Scaffold includes `src/policies/generated.rs`; generated policy compiled against 0.2.0.
- Resource extraction generates unit structs; fields/serialization require review. Scaffold includes `src/resources/generated.rs`. Structural G coverage is now complete; bodies and payloads remain manual-review work.
- Conversion runs snapshot every overwritten file and record created files. A `checkpoint_revert` approval restores previous files and removes files the conversion created. Real test: 32 files converted, one checkpoint listed and revert completed without error; scaffold files are intentionally outside the revert set.
- Agent probe resolves explicit Windows installs: opencode.exe under the npm package and the kilo npm shim (environment overrides HIPPO_OPENCODE_BIN/HIPPO_KILO_BIN). OpenCode 2.4.5 answered a real ACP message (FINAL_OK); Kilo did not answer within 180 seconds and is now failed by timeout instead of hanging.
- Agents page stores a per-user executable path in local SQLite (agent_paths), with PATH and standard install locations as fallbacks and HIPPO_OPENCODE_BIN/HIPPO_KILO_BIN overrides. Windows and macOS/Linux candidates are included. Left navigation is grouped (Overview, Migration, Code & AI, Local & ops) with Roadmap, Updates and Settings in a fixed footer.

Verified: title, menu weight 600, logo, all four modes enabled, Plan failure persistence, Orchestrate brief with 17 tasks, Build mode returning `cargo check` **passed** for the generated target with approved scope, and a debug NSIS installer installed silently into a temp directory containing both `laravel-forge-ai.exe` and `hipposhift-mcp.exe`.

Limits:

- A successful AI plan revision was not exercised because no Planning provider/model is configured.
- Orchestrate is advisory by design; Build checks the latest target and does not generate code.
- Installer signing failed locally because no `TAURI_SIGNING_PRIVATE_KEY` is configured; CI has not run on GitHub.
- Full UI i18n and automated Tauri E2E remain open.

## Screenshots and attachments (2026-12-06)

Delivered:

- `xcap` capture commands for monitors, windows and monitor regions, with monitor/window discovery and 1920 px preview downscaling.
- Screenshot editor in the chat rail: region drag/crop, window picker, full screen, arrow/box/text/blur annotations, colour, undo and clear.
- Draft screenshots stay in memory until send. On send the PNG is written under `data/chat-attachments/<conversation>`, SHA-256 recorded, linked to the user message and displayed from the message transcript.
- Deleting a conversation removes its attachment files and rows.
- Bilingual screenshot guide in `docs/SCREENSHOTS.md`.

Verified manually: primary monitor 4096Ã—2160 captured and downscaled to 1920Ã—1013, four windows listed, capture modal opened and rendered, 1Ã—1 PNG saved and linked to a user message, attachment data returned as a PNG data URL, and deleting the conversation removed both the row and the file. Provider send still failed with the expected missing Chat model and produced `assistant:failed`.

Limits:

- Provider adapters are text-only; the UI warns that the model cannot see the image. Agents receive the saved path. No OCR.
- macOS Screen Recording permission and Wayland portal paths were not tested on this Windows machine.

## Skills, MCP and agent chat (2026-12-06)

Delivered:

- `forge-skills`: `SKILL.md` parser (BOM-safe), slug normalisation, symlink/traversal rejection, file/count/size limits, per-file and aggregate SHA-256, folder/ZIP/Git discovery and secure ZIP extraction.
- Skill library commands and UI: folder/ZIP/Git import, detail view, delete, per-project activation, optional materialization to `.hipposhift/skills/<slug>` with approval and timestamped backup, and active-skill injection into provider/agent chat context.
- `forge-mcp`: stdio MCP server implementing `initialize`, `tools/list` and `tools/call`; tools `list_projects`, `list_files`, `read_file`, `write_file`, `list_skills`, `read_skill`.
- Loopback MCP host in the app with a per-run bearer token, endpoint file, keyring storage plus a user-only fallback file, root containment, 256 KiB reads, 512 KiB writes, and `write_file` approval with a five-minute wait. Writes are revalidated and atomic after approval.
- MCP UI with live status, sidecar command and copyable Claude Code, Codex and OpenCode/Kilo snippets. Settings approvals poll for pending writes.
- Agent chat: OpenCode and Kilo through ACP, engine/agent selector per conversation, history replay in the prompt, read-only permission policy, auth/missing-binary failures persisted as failed assistant messages.
- Bilingual Skills/MCP guide in `docs/SKILLS_AND_MCP.md`.

Verified manually:

- Imported a real skill folder, parsed name/description/checksum, activated it, materialized it twice (second copy produced a backup), verified the project copy, deleted the library entry and confirmed the project copy survived.
- MCP stdio `initialize`/`tools/list`, `list_files`, `read_file` and `list_projects` against the live app.
- `project.write` through the loopback API: request waited, approval was granted, the file was written with the reported SHA-256, and the response came back as `written`.
- Agent chat with no project and with an unauthenticated OpenCode: both persisted `user:complete` + `assistant:failed` with the real reason. OpenCode and Kilo probe as ACP-supported and `auth_state: required` on this machine.

Automated gates: `cargo test --workspace` (164), `pnpm test` (9), `pnpm build`, `pnpm lint`, `cargo fmt --all --check` and clippy with `-D warnings` are green.

Limits:

- Agent sessions are still one process per message; resume/persist, Claude Code, Codex CLI and custom CLI profiles are not implemented. Agent MCP tool access is not wired into ACP sessions.
- Plan/Orchestrate/Build remain disabled; only Ask is enabled.
- The standalone `hipposhift-mcp` binary is built in `target/debug` and used by the UI, but is not yet bundled as a Tauri external binary for installers.
- MCP token persistence includes a protected fallback file because the current Windows keyring read was not visible to the sidecar process.
- Screenshots/annotation, Planner-in-rail unification, full UI i18n and E2E/CI coverage remain.

## Chat rail and i18n foundation (2026-12-06)

Delivered:

- Migration `0005` with `chat_conversations`, `chat_messages`, `chat_attachments`, `chat_tool_calls`, `skills`, `skill_files`, `project_skills` and `agent_configs`. Chat tables are wired; skills/MCP tables are prepared for the next phases.
- Chat commands: list/create/detail/update/delete conversations and send a provider message with streaming `chat://delta` events and persisted message status.
- Global resizable/collapsible right chat rail with project/General scopes, conversation history, new/rename/delete, Markdown, streaming and failed-message state.
- New `ModelPurpose::Chat` and â€œChat assistantâ€ in AI Providers.
- i18next/react-i18next with English/Spanish dictionaries, system detection, persistence and a language selector; navigation, header and chat rail are translated.

Verified: conversation create/list/rename/delete, failed send path leaves `user:complete` + `assistant:failed` (no provider configured), language switch changes nav between English and Spanish, rail renders. `cargo test --workspace` (150), `pnpm test` (9), build, lint, fmt and clippy are green.

Limits: a live provider chat was not exercised because no AI provider/key is configured; only Ask mode is enabled (Plan/Orchestrate/Build are clearly disabled until agents/MCP). Skills UI, MCP sidecar, agent engines, screenshots and bilingual user guide remain phases 2–6 of the compact plan.

## Branding and default appearance (2026-12-05)

- Product renamed to **Hippo Shift** across the window title, sidebar, HTML title, Tauri `productName`/identifier, package name and docs.
- Default theme is **light**; the persisted preference key is now `hippo-shift-preferences`, so old dark defaults do not override it.
- Primary, subtle and theme-toggle buttons use `#031b6b` with white text (hover `#062a94`).
- The menu accent is violet (`#6d28d9` light, `#8b5cf6` dark): active nav marker, focus rings and progress use it.
- Status badges are fully filled with vivid solid colors and white text (green, orange, red, blue, slate).
- Icons were generated from `apps/desktop/app-icon.png` (neon hippo) with `tauri icon`; the sidebar uses a 128px copy. `bundle.icon` lists the generated files.
- App data migrates from `%APPDATA%\LaravelForgeAI` to `%APPDATA%\HippoShift` on first start (`crates/platform/src/paths.rs`); the existing project and runs were preserved.

## Delivered

| Area | Status | Evidence |
|---|---|---|
| Tauri 2 + React 19 + strict TS + Tailwind 4 shell | implemented | `apps/desktop`, `src-tauri/tauri.conf.json` |
| SQLite schema, migrations, repositories | implemented | `crates/storage/migrations/0001_init.sql`, `crates/storage/src/db.rs` |
| Startup recovery of interrupted runs/jobs | implemented | `Db::requeue_interrupted_runs`, `Db::job_requeue_expired` |
| Task state machine | implemented + unit tests | `crates/core/src/state.rs` |
| Secret redaction | implemented + unit tests | `crates/core/src/redact.rs` |
| Path containment | implemented + unit tests | `crates/platform/src/paths.rs` |
| argv process runner, ANSI stripping, PATH resolution | implemented + unit tests | `crates/platform/src/process.rs` |
| Git worktrees | implemented + integration test (skips without git) | `crates/platform/src/git.rs` |
| Tree hashing | implemented + unit tests | `crates/platform/src/fsx.rs` |
| Requirements detection + install plans | implemented + unit tests | `crates/toolchain` |
| Providers: OpenAI, OpenRouter, DeepSeek, Ollama, Anthropic, Gemini, custom | implemented; request/response builders unit tested | `crates/ai` |
| SSE parsing | implemented + unit tests | `crates/ai/src/sse.rs` |
| ACP client + OpenCode/Kilo probes | implemented; message parsing unit tested; live handshake not executed | `crates/agents` |
| Composer metadata | implemented + unit tests | `crates/laravel/src/composer.rs` |
| Structural scan | implemented + unit tests | `crates/laravel/src/scanner.rs` |
| PHP extraction (routes, models, requests, migrations) | implemented + unit tests | `crates/laravel/src/extract.rs` |
| Dependency graph + cycles | implemented + unit tests | `crates/laravel/src/graph.rs` |
| Risks/unsupported detection | implemented + unit test proves read-only analysis | `crates/laravel/src/analyze.rs` |
| Laravel 10→11→12→13 planning + composer.json edits | implemented + unit tests | `crates/laravel/src/upgrade.rs` |
| Target profile 0.2.0 + API allowlist | implemented + unit tests | `target-profiles/...`, `crates/migration/src/allowlist.rs` |
| Model converter | implemented + unit tests | `crates/migration/src/convert/model.rs` |
| FormRequest converter | implemented + unit tests | `crates/migration/src/convert/request.rs` |
| Route converter | implemented + unit tests | `crates/migration/src/convert/routes.rs` |
| Controller converter (show/store) | implemented + unit tests | `crates/migration/src/convert/handler.rs` |
| 16-phase weighted planner | implemented + unit tests | `crates/migration/src/planner.rs` |
| Plan chat with schema validation and new versions | implemented + unit tests (fake executor) | `crates/migration/src/chat.rs` |
| HTTP response normalization/comparison | implemented + unit tests | `crates/validation/src/compare.rs` |
| Reports (MD/JSON/HTML) | implemented + unit tests | `crates/reporting` |
| Approval-gated install / upgrade / compile | implemented | `apps/desktop/src-tauri/src/commands` |
| IPC surface | 45 commands wired | `apps/desktop/src-tauri/src/lib.rs` |
| UI: all 13 sections + roadmap | implemented | `apps/desktop/src/pages` |
| Frontend tests | 9 cases, executed and passing | `format.test.ts`, `ui.test.tsx` |
| CI matrix | configured; local equivalents pass, workflow not yet run | `.github/workflows/ci.yml` |

## Known gaps / deviations

1. **PHP parsing is structural, not AST-based.** It handles common Laravel idioms and reports confidence; dynamic routes, grouped prefixes and computed middleware need review. tree-sitter-php is the planned replacement and is isolated to `forge-laravel::extract`.
2. **The conversion spike is deliberately narrow**: `belongsTo`, typed columns, `GET show`, `POST store`, and a subset of validation rules. Everything else becomes `needs_review`.
3. **No Flutter or i18n implementation** in this delivery; both are roadmap items.
4. **Reports do not yet include validation evidence** beyond conversions because the full validation runner is phase J.
5. **The target must already be a Laravel for Rust project.** The converter refuses a directory without `Cargo.toml`; it does not scaffold `src/app.rs`, `src/models/mod.rs`, `src/http/handlers/mod.rs` or route registration, so generated modules must be wired before `cargo check` can pass.
6. **Icons are generated locally** from `apps/desktop/app-icon.png` with `scripts/make-icon.ps1` and `tauri icon`; regenerate them if the branding changes. The workspace `bundle.icon` list is still empty because Tauri picks the generated defaults.
7. **Approval confirmation is a UI checkbox**, not an OS-level elevation prompt. The backend enforces scope matching, but a compromised frontend could self-approve. A native confirmation channel is tracked for phase L.
8. **Long commands run inside the invoke**, not through the durable job worker. The `jobs` table and lease recovery exist, but analysis, upgrades and compiles are awaited directly, so closing the app cancels them (state is still recorded as `interrupted` on next start).
9. **Uncommitted changes are not blocked before an upgrade.** A worktree is created from HEAD, so local edits are not lost, but they are not part of the upgrade branch either. A dirty-tree check is the next hardening task.
10. **The PHP fixture has no `vendor/`.** Editors will report unresolved `Illuminate\*` classes in `examples/fixtures/laravel11-blog`; that is expected and does not affect the analyzer.
11. **Conversion does not check plan approval.** The planner says conversion stays blocked until approval, but `conversion_run` only needs a completed analysis. The backend must verify the approved plan version before writing.
12. **A conversion failure can leave its run `running`** until the next startup recovery marks it `interrupted`. The write loop should mark the run `failed` immediately.
13. **Request field types are inferred from rules only.** `user_id` becomes `String` even when the model and migration type it as `i64`; the converter should consult the model/migration.
14. **Only the controller's model is converted.** `Post` references `crate::models::User` (belongsTo) but `User` is not generated, so the target needs dependent models or a scaffold.

## Known risks

- `laravel-rust` 0.2.0 is pre-1.0; a profile update is required for any version change.
- Tauri 2 bundling needs to be validated per OS (installer formats, webview availability).
- The Windows `.cmd` shim wrapper in `forge-platform::run` is covered by a dedicated test and exercised by requirement detection (pnpm/npm); other shims still need spot checks.
- `cargo check` of generated projects requires the target project to depend on `laravel-rust =0.2.0` and the generated module tree to be wired into `src/app.rs`; the spike writes files but does not scaffold the full project.

## Next tasks

1. Run the GitHub Actions workflow on the three operating systems.
2. Scaffold the target project (Cargo.toml, `app.rs`, `lib.rs`, module files) and wire generated routes/handlers so `cargo check` compiles the generated code.
3. Convert dependent models (belongsTo targets) together with the controller's model.
4. Enforce plan approval inside `conversion_run` and mark failed runs immediately.
5. Infer request field types from the model/migration instead of rules alone.
6. Add `tree-sitter-php` behind the existing extractor boundary and raise confidence on grouped routes.
7. Implement phase G conversion ordering from the dependency graph.
8. Implement phase J functional scenarios with scratch databases.
9. Add Flutter parsing and contract tests (K).



