# ADR 0002: hand-written typed IPC bridge instead of code generation

## Context

The plan proposed `tauri-specta` to generate TypeScript bindings from Rust commands. The authoring environment could not run `cargo` or `pnpm`, so a codegen dependency could not be compiled or its generated output inspected.

## Decision

`apps/desktop/src/lib/ipc.ts` declares every command argument and response type by hand and wraps `invoke` in a single `call` function. The Rust side keeps command names and argument names stable (Tauri maps camelCase JS arguments to snake_case Rust parameters).

## Consequences

- No build-time coupling to a codegen crate; the app compiles with a smaller surface.
- The contract can drift. Mitigation: one file owns the types, every page imports `api`, and the Rust command signatures are short enough to review side by side.
- When the build is verified, `tauri-specta` can replace the hand-written file without touching pages, because pages only use `api`.
