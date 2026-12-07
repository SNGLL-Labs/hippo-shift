# Release process

## Versioning

`apps/desktop/src-tauri/tauri.conf.json`, both `package.json` files and the workspace version must agree. Tags are `vMAJOR.MINOR.PATCH`.

## Automatic release

Pushing a tag runs `.github/workflows/release.yml`:

1. `verify` calls `ci.yml` on all three operating systems. A failing test blocks everything.
2. `prepare` creates a **draft** GitHub Release.
3. `build-windows.yml`, `build-macos.yml` and `build-linux.yml` call `tauri-action` with the same `releaseId`:
   - installers and bundles,
   - signed updater artifacts (`.sig`),
   - `latest.json` merged per platform.
4. `publish` verifies that `latest.json` exists and only then flips the draft to published.

If any build fails, the release stays draft.

## Required secrets

| Secret | Purpose |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | Tauri updater signing key (content or path) |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Key password |
| `GITHUB_TOKEN` | Provided automatically; creates/updates the release |

The OAuth Client ID is public and configured in the app, not in Secrets.

## Verification

- Download each installer from the published release and run it on the target OS.
- Confirm the installed version and that `Update now` sees the new version.
- Check `latest.json` contains the expected platform keys and signatures.
- Run a second release to prove the update path from the previous version.

## Rollback

- Keep the previous signed installers and `latest.json`.
- To roll back the feed, restore the previous release as `latest` or publish a higher patch version that points to the known-good build.
- Never replace a published artifact in place; signatures and caches depend on immutable assets.
