# Studio Local (Phase 2)

Studio Local manages real local services from the same Tauri app. This phase ships the core: verified service installation, process supervision, ports, update checks, updates with rollback, logs and clean shutdown.

## What works now

- **Service catalog from GitHub Releases**: Caddy is fully wired (Linux/macOS/Windows, amd64/arm64). RustFS and Silo are listed as adapters; their runtime specs and asset mapping are the next phase.
- **Verified installation**: platform asset + SHA-256/SHA-512 checksum from the release; archives are extracted into a versioned folder under the app data dir.
- **Supervisor**: starts a service, tracks PID/state/exit code, captures stdout/stderr into a ring buffer and a log file, auto-restarts crashes with backoff (max 5), and kills the process tree on stop.
- **Port per service**: editable; checks a real bind, requires the admin port for Caddy, restarts the service, and reverts if it cannot start.
- **Update check**: compares the active version with the newest stable release for the platform; stores `latest_version`, `update_state` and `last_checked`.
- **Update**: installs the new version side-by-side, backs up config, stops, switches the active pointer, starts, and rolls back to the previous version if start fails. Existing installed versions are reused instead of downloaded twice.
- **Rollback**: switches to another installed version and restarts if it was running.
- **Logs**: per-service ring buffer and file; UI refreshes while the detail dialog is open.
- **Shutdown**: on app exit, every process started by Studio Local is stopped (process tree).

## How to use it

1. Open **Studio Local** in the sidebar.
2. **Install service** → Caddy → choose version → port (e.g. 8080). Caddy uses the next port (8081) for its admin API.
3. The service appears with state, version and port.
4. Open the service to edit the port, check updates, install an update, roll back, view versions/logs, or open `http://127.0.0.1:<port>`.

## Paths

```text
%APPDATA%\HippoShift\services\<adapter>\<version>\bin\...   binaries
%APPDATA%\HippoShift\services\<adapter>\Caddyfile           config
%APPDATA%\HippoShift\services\<adapter>\backups\             config backups
%APPDATA%\HippoShift\logs\services\<service-id>.log         logs
```

Caddy runs with `XDG_*`/`APPDATA` redirected to its service directory so its autosave and certificates do not leak into the user's global Caddy state.

## Security

- Downloads are HTTPS + checksum verified before extraction.
- Binaries are executed with argv only; no shell.
- Services listen on loopback by default.
- Every process started by Studio Local is stopped when the app exits.
- No fake status or metrics: UI state comes from the supervisor/process and the catalog comes from GitHub Releases.

## Current limits (next phases)

- RustFS/Silo runtime specs, buckets and S3 client.
- Backup/restore and additional database/user creation for the Docker-backed engines. Engine/version selection, create, credential URL copy, start/stop, logs and delete-with-volume are implemented for PostgreSQL, MySQL, MariaDB, MongoDB, Redis and Valkey; Docker must be running. RustFS/Silo runtime specs also remain.
- Caddy domains/TLS/DNS beyond the loopback responder.
- Project run profiles and Build & Test.
- System monitoring history and PTY terminal.
