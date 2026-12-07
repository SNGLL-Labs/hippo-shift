# Updater

Hippo Shift updates come from **GitHub Releases** and are installed with the official Tauri 2 updater. The plugin verifies the Tauri signature before replacing anything.

## Release source

- Repository owner/name are configured in Settings → Application Updates (`github.owner`, `github.repository`).
- Release metadata comes from `GET https://api.github.com/repos/{owner}/{repo}/releases/latest`.
- Signed manifests come from `https://github.com/{owner}/{repo}/releases/latest/download/latest.json`.
- The app compares versions with the `semver` crate; tags such as `v1.2.3`, `1.2` and `2.0.0-rc.1` are normalized. Prereleases are ignored unless explicitly enabled.

## Signing keys

Generate once per maintainer machine:

```sh
pnpm tauri signer generate -w ~/.tauri/hipposhift.key
```

- Put the **public** key in `apps/desktop/src-tauri/tauri.conf.json` under `plugins.updater.pubkey`.
- Put `TAURI_SIGNING_PRIVATE_KEY` (the key or its path) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` in GitHub Actions Secrets.
- Never commit the private key. The repository only contains the public key.
- The current public key in `tauri.conf.json` is a **development** key. Replace it with the release key before publishing.

## Behavior

- Checks run in the background after the window opens; the dashboard is never blocked.
- Checks are throttled and the last-notified version is stored in SQLite (`updates.last_notified_version`).
- `UPDATE NOW` asks for confirmation, creates an approved scope, then downloads and installs.
- Progress comes from real Tauri updater events (`updates://progress`), not simulated timers.
- If verification or download fails, the current installation is kept, the error is stored in `update_history` and shown in the UI.

## Environment for local signed builds

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content -Raw "$HOME\.tauri\hipposhift.key"
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "your-password"
pnpm tauri build
```

`bundle.createUpdaterArtifacts` is enabled, so `.sig` files and the platform updater assets are produced.

## Troubleshooting

| Symptom | Check |
|---|---|
| `unconfigured` | Set `github.owner` and `github.repository` in Settings |
| `offline` | Network/DNS; cached notes still work |
| No signed update for this platform | The release lacks an asset for the current target in `latest.json` |
| Signature error | The public key in `tauri.conf.json` does not match the private key used to sign |
| Install keeps old version | Signature/integrity check failed; inspect `update_history.error` |
