# Security model

## Secrets

- Provider API keys and the GitHub OAuth token live in the OS keychain under service `hipposhift`.
- SQLite stores only opaque references (`credential_ref`, `token_ref`), never secret values.
- Clone authentication uses git's `http.extraheader` in the child environment; the token is not in argv, URLs or logs.
- Audit entries record the action and scope hash, not secrets.

## Privileged actions

The following require an `approvals` row whose scope hash matches the exact action:

- Git push, pull, merge, discard, branch deletion.
- Pull request creation.
- Project file deletion.
- Update installation.
- Requirement/upgrade/composer/compile commands (pre-existing gates).

Approval scopes are canonical JSON: the React helper sorts object keys exactly like `serde_json` does.

## Updater

- Only Tauri-signed artifacts from the configured GitHub release endpoint are installed.
- Signature, integrity and platform target are verified by `tauri-plugin-updater`.
- A failed verification keeps the current installation and is recorded in `update_history`.
- Private signing keys never enter the repository or the distributed app.

## Filesystem

- Original Laravel projects are analyzed read-only.
- Upgrades run in git worktrees; conversions write only to the selected target directory.
- Paths are validated against their root; destructive deletion refuses drive roots and requires explicit confirmation.
- The app never executes downloaded GitHub content as code.

## GitHub

- Device flow only; no password collection.
- Minimal scopes by default (`read:user public_repo`), private repositories are opt-in.
- Repository listings are limited to what the token can access.
- Disconnect deletes the keychain secret first.

## Markdown

Release notes and AI output are rendered as Markdown with `react-markdown` + `rehype-sanitize`. Raw HTML and scripts are not executed. External links open in the system browser through the opener plugin.
