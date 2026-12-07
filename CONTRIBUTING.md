# Contributing

1. Fork or create a branch; do not commit generated `target/`, `node_modules/` or local databases.
2. Keep the original Laravel project read-only. Use a worktree or separate target.
3. Add tests for behavior, not just compilation. Validation levels must report real evidence.
4. Run the full gates before opening a pull request:

```bash
pnpm lint && pnpm typecheck && pnpm test && pnpm build
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

5. Do not add credentials, tokens, private project paths or machine-specific agent paths to tracked files. Agent paths belong in local settings.
6. New target APIs must be added to the pinned profile with evidence from the actual crate, not guessed.
7. Plugin changes must update the manifest contract and tests; plugins are validated, not executed.

Use focused commits and describe the verification that was actually run. State clearly when a platform or credential-dependent path was not tested.
