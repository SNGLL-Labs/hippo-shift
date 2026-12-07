# Architecture

Hippo Shift is a Tauri 2 desktop application with a React view layer and Rust domain crates. The browser never owns business rules; it calls Tauri commands.

## Runtime shape

```text
React UI (apps/desktop/src)
        |
        | Tauri IPC (commands/*.rs)
        v
AppState { db, paths, supervisor, mcp, power }
        |
        +--> forge-storage      SQLite repositories and migrations
        +--> forge-laravel      project scanner, PHP extractor, graph, upgrades
        +--> forge-migration    target profiles, converters, planner
        +--> forge-validation   cargo, security, replay, contracts, evidence
        +--> forge-flutter      Dart extraction and mapping
        +--> forge-ai/agents    provider clients and ACP process adapters
        +--> forge-local        service supervisor and Docker databases
        +--> forge-reporting    Markdown/JSON/HTML/PDF
        +--> forge-plugins      manifest validation
        +--> forge-mcp          stdio MCP bridge
```

## Source of truth

- **SQLite** stores projects, analyses, plans, runs, messages, attachments, approvals, audit entries, validation evidence, databases, services and settings.
- **OS keychain** stores provider keys and GitHub tokens. A protected local file is used only if no keychain is available.
- **Project folders** are read-only inputs.
- **Generated targets and worktrees** are the only conversion outputs.

## Migration flow

1. `project_add` resolves and hashes the source folder.
2. `project_open` scans and stores analysis.
3. Planning creates versioned phases/tasks; approval is required before conversion.
4. `conversion_run`:
   - loads the profile and analysis,
   - snapshots every file it will overwrite,
   - creates a checkpoint,
   - writes converted modules,
   - records files it created.
5. `conversion_revert` restores snapshots and removes conversion-created files under an approved scope.
6. Validation commands record evidence by project and target path.
7. The evidence gate requires the latest pass for all eight levels.

## Safety boundaries

- Commands are executed with argv arrays, no shell and timeouts.
- Approval scopes are canonical JSON and hashed; a mismatched scope is rejected.
- Generated Rust symbols are checked against the pinned target profile.
- Agent permission requests are denied for interactive turns.
- Flutter and plugin scanners do not execute project code.
- The plugin host is validation-only in this release.

## Power manager

A background task polls active runs once per second.

- While at least one run is `running`, the platform inhibitor is enabled:
  - Windows: `SetThreadExecutionState` on a dedicated thread.
  - macOS: `caffeinate -i`.
  - Linux: `systemd-inhibit`.
- On a running-to-idle transition, a configured shutdown is scheduled with a 60-second warning and an audit entry.
- Disabling the setting or exiting the app cancels a pending platform shutdown.

## Frontend

- React 19, TypeScript, TanStack Query, Zustand, Vite.
- Shared UI primitives translate Spanish labels through an exact-match phrase layer with English fallback.
- The chat rail is global and uses Tauri events for streaming deltas.

## Testing strategy

- Rust domain crates own unit and integration tests.
- Frontend tests cover formatting and core primitives.
- Validation evidence is persisted, not inferred.
- Platform-specific release behavior is called out explicitly when not tested.
