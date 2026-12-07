# HippoShift — Plan de integración: Updater, GitHub y gestión local

Fecha: 2026-12-05
Estado: ejecutado en la entrega Prompt 02. El detalle verificado y las limitaciones vivas están en `DEVELOPMENT_STATUS.md`.

## 1. Auditoría del estado actual

| Área | Ya existe | Reutilizar | Falta |
|---|---|---|---|
| Shell | Tauri 2.11.6, React 19, TS estricto, Tailwind 4, navegación lateral, tema claro/oscuro, badges sólidos | `apps/desktop/src/components`, `pages`, `stores/app.ts` | Secciones Updates, GitHub, Source Control, Branches, Pull Requests |
| IPC | 45 comandos en `lib.rs`, bridge manual en `lib/ipc.ts` | Mismo patrón `#[tauri::command]` + `api.*` | ~45 comandos nuevos |
| Persistencia | SQLite con `0001_init.sql`, `Db` con repositorios, `settings` clave/valor | `Db`, migraciones SQLx, `settings_get/set` | Migración `0002`, tablas nuevas y columnas en `projects` |
| Seguridad | Keyring para claves de IA, approvals con `scope_hash`, audit log, path containment | `keyring_entry`, `approval_create/decide`, `require_approval`, `audit_record` | Keyring para GitHub, scopes de Git/updater |
| Procesos | `CommandSpec` argv-only, runner con timeout, wrapper `.cmd` | `forge_platform::process::run` | Env por comando, streaming de progreso (clone/install) |
| Git | `forge_platform::git::Git` con repo, worktree, status, branch, add, commit, diff, restore | Extender el wrapper; no introducir libgit2 | Stage/unstage por archivo, log, ramas, remotes, fetch/pull/push, conflictos |
| Proyectos | Alta por ruta, scan, apertura, borrado de registro, ejecución/migración | `projects.rs`, `ProjectRow`, página Projects | Metadatos (tipo, framework, remoto, rama, estado), ubicaciones múltiples, library |
| IA | Proveedores, executor HTTP, `ModelPurpose`, plan chat | `resolve_executor`, `ProviderClient` | `ModelPurpose::Git` y prompts de asistencia Git |
| Releases | Ninguno | — | Cliente GitHub Releases, caché, Markdown sanitizado, comparación semver |
| Updater | Ninguno | — | `tauri-plugin-updater`, firma, instalación, estado, notificación |
| CI | `ci.yml` (frontend + Rust en 3 OS) | Reutilizar jobs de verificación | Workflows de release/firma/publicación |
| Docs | README, ARCHITECTURE, ROADMAP, SECURITY, ADRs | Mismo estilo | 6 documentos nuevos y actualizaciones |

Decisiones clave de reutilización:

- No se crea otra app ni otro frontend. Los módulos son librerías dentro del workspace y comandos del mismo `src-tauri`.
- `settings` sigue siendo la tabla de preferencias; no se duplica como `application_settings`. Las claves usan prefijos `updates.`, `github.`, `git.`, `storage.`.
- `approvals` y `audit_log` son el mecanismo único para operaciones destructivas (push, merge, descartar cambios, borrar ramas/archivos, instalar update).
- `keyring` es el único almacén de secretos. SQLite guarda solo referencias (`token_ref`), nunca tokens.
- Git se ejecuta con argv, sin shell; los tokens nunca van en argv ni en URLs.
- Las operaciones de escritura remota siempre requieren confirmación explícita y quedan auditadas.

## 2. Arquitectura propuesta

### Crates nuevos (librerías, no aplicaciones)

```text
crates/
  git/        forge-git       operaciones Git locales + parsing + streaming
  github/     forge-github    OAuth device flow, REST API, releases, PRs
  updates/    forge-updates   semver, release notes, estado de actualización
```

- `forge-git` no conoce Tauri: recibe rutas y devuelve modelos serializables.
- `forge-github` no conoce Tauri: recibe token y cliente HTTP; abstrae la API tras un trait para poder mockear.
- `forge-updates` no descarga artefactos: compara versiones, parsea releases y decide estado. La descarga/instalación la hace el plugin oficial de Tauri.
- `apps/desktop/src-tauri/src/commands/{git,github,updates,projects}.rs` exponen IPC y aplican approvals/auditoría.
- El frontend consume todo vía `lib/ipc.ts` y eventos Tauri (`git://progress`, `clone://progress`, `updates://progress`, `updates://available`).

### Flujo de datos

```text
React page -> api.* (invoke) -> comando Tauri -> crate (git/github/updates) -> SQLite/Keyring/CLI/HTTP
                                   |-> approval + audit
                                   |-> evento de progreso -> React
```

### Dependencias nuevas

Rust:

- `tauri-plugin-updater = "2"` (versión 2.x compatible con Tauri 2.11.6; validar con `cargo add --dry-run`).
- `tauri-plugin-process = "2"` para reinicio tras instalar.
- `semver = "1"` para comparación correcta.
- `base64 = "0.22"` solo si se usa `http.extraheader` para clones privados.
- `wiremock = "0.6"` (dev) o servidor HTTP mínimo para probar GitHub.

Frontend:

- `@tauri-apps/plugin-updater` y `@tauri-apps/plugin-process` con la misma minor que los crates.
- `react-markdown`, `remark-gfm`, `rehype-sanitize` para notas de versión sin HTML arbitrario.

### Configuración del updater

```json
{
  "bundle": { "createUpdaterArtifacts": true },
  "plugins": {
    "updater": {
      "pubkey": "<clave pública generada>",
      "endpoints": [
        "https://github.com/OWNER/REPO/releases/latest/download/latest.json"
      ]
    }
  }
}
```

- `OWNER`/`REPO` se inyectan por build (`HIPPOSHIFT_GITHUB_OWNER`, `HIPPOSHIFT_GITHUB_REPOSITORY`) con defaults del repo oficial; visibles en Settings.
- La clave privada (`TAURI_SIGNING_PRIVATE_KEY`) y su password solo viven en GitHub Secrets y en el almacén local del mantenedor.
- La descarga e instalación usan exclusivamente el plugin; nunca se sustituyen ejecutables a mano.

## 3. Base de datos — migración `0002`

Forward-only, compatible con bases existentes. `ALTER TABLE` para `projects` y tablas nuevas:

```sql
ALTER TABLE projects ADD COLUMN project_type TEXT NOT NULL DEFAULT 'laravel-php';
ALTER TABLE projects ADD COLUMN framework TEXT;
ALTER TABLE projects ADD COLUMN remote_url TEXT;
ALTER TABLE projects ADD COLUMN branch TEXT;
ALTER TABLE projects ADD COLUMN last_activity_at TEXT;
ALTER TABLE projects ADD COLUMN migration_status TEXT;

CREATE TABLE project_locations (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  kind TEXT NOT NULL,              -- original | work | target | backups | logs | export
  path TEXT NOT NULL,
  is_default INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL
);
CREATE UNIQUE INDEX idx_project_locations_unique ON project_locations(project_id, kind, path);

CREATE TABLE update_history (...);        -- from_version, to_version, state, error, started_at, finished_at
CREATE TABLE release_notes_cache (...);   -- version, name, body, published_at, prerelease, html_url, etag, fetched_at
CREATE TABLE github_accounts (...);       -- login, avatar_url, scopes, token_ref, connected_at, last_checked
CREATE TABLE github_repositories (...);   -- account_id, github_id, full_name, private, default_branch, clone_url, permissions, cached_at
CREATE TABLE project_git_status (...);    -- project_id PK, branch, upstream, ahead, behind, dirty, conflicts, last_checked
CREATE TABLE git_commit_history (...);    -- project_id, hash, author, date, message, files_json
CREATE TABLE git_branches (...);          -- project_id, name, is_remote, is_current, upstream, last_commit
CREATE TABLE pull_request_cache (...);    -- repo_full_name, number, title, state, head, base, author, draft, payload_json, cached_at
CREATE TABLE sync_history (...);          -- project_id, operation, state, detail, created_at
```

Reglas:

- `token_ref` es la cuenta del keyring (`hipposhift.github`), no el token.
- `release_notes_cache` usa `etag` para `If-None-Match`.
- `project_git_status`, `git_commit_history`, `git_branches` y `pull_request_cache` son cachés; siempre se puede refrescar desde Git/API.
- Migración probada sobre una copia de una BD `0001` real y sobre BD nueva.

## 4. Fases de implementación

Cada fase termina con: `pnpm build`, `pnpm lint`, `pnpm test`, `cargo fmt --all --check`, `cargo clippy` y `cargo test --workspace` en verde, más su documentación.

### Fase 1 — Project Library y directorios locales

Objetivo: que el usuario decida dónde vive cada cosa, sin rutas fijas.

- Migración `0002` (parte de proyectos/ubicaciones).
- `forge-storage`: repositorios de `project_locations`, actualización de metadatos y `last_activity_at`.
- Comandos: `project_update`, `project_location_list/set/remove`, `project_set_remote`, `project_refresh_metadata`, `project_delete_files` (doble confirmación + approval).
- UI: renombrar "Projects" a **Project Library**; columnas tipo/framework/remoto/rama/estado; editor de ubicaciones con `pick_directory`; abrir/renombrar/cambiar ruta.
- Settings → **Project Storage**: directorio base opcional, backups, logs, export; siempre seleccionables por el usuario.
- Eliminar registro ≠ borrar archivos; borrar archivos exige confirmación tipada y approval con hash de la lista exacta.

Aceptación: alta de proyecto con ubicaciones personalizadas, reapertura tras reinicio, migración de BD existente, tests de rutas inválidas/permisos.

### Fase 2 — Motor Git local y Source Control

Objetivo: control de versiones tipo VS Code sin salir de HippoShift.

- `forge-git`: `status --porcelain=v2 -z`, `diff --no-color` y `--cached`, stage/unstage por archivo, commit, log, branches, remotes, upstream, conflictos.
- `CommandSpec`: añadir `env` y un runner con streaming de líneas para progreso; nunca shell.
- Comandos: `git_status`, `git_diff`, `git_stage`, `git_unstage`, `git_discard` (approval), `git_commit`, `git_log`, `git_branches`, `git_switch`, `git_create_branch`, `git_rename_branch`, `git_delete_branch` (approval).
- UI: página **Source Control** con panel lateral (Modified/Added/Deleted/Renamed/Untracked/Conflicts), selector por archivo, editor de diff con Monaco, mensaje de commit y acciones reales. Página **Branches** con rama actual, locales/remotas, crear/cambiar/renombrar/publicar/eliminar.
- Cambio de rama con árbol sucio: bloquear y ofrecer cancelar o stash (approval), nunca perder cambios.

Aceptación: tests con repos temporales (incluye conflicto y rename), diff por archivo, stage parcial por archivo, switch seguro.

### Fase 3 — Conexión GitHub y autenticación

Objetivo: cuenta conectada sin contraseñas ni tokens en SQLite.

- `forge-github`: OAuth **Device Flow** (client_id público, sin client secret), polling con `interval`/`slow_down`, validación con `GET /user` y lectura de `x-oauth-scopes`.
- Scopes mínimos: `read:user public_repo` por defecto; `repo` solo si el usuario activa repositorios privados.
- Token en keyring `hipposhift.github` (account = login); `github_accounts.token_ref` solo apunta a esa cuenta.
- Comandos: `github_connect_start`, `github_connect_poll`, `github_disconnect`, `github_account`, `github_repositories_sync`, `github_repositories_list`, `github_test_connection`.
- UI: página **GitHub** con usuario, avatar, scopes, estado, lista de repos accesibles (propios/org/privados autorizados), filtro y caché.
- Fallback documentado: `gh auth token` con consentimiento explícito, sin guardar el token fuera del keyring.

Aceptación: device flow con servidor mock, token nunca en logs/SQLite, desconexión borra keyring y metadatos.

### Fase 4 — Clonar, importar y sincronizar

Objetivo: traer repos y mantenerlos sincronizados.

- Clone con `git clone --progress --branch ... -- <url> <destino>` y eventos de progreso; autenticación privada por `GIT_CONFIG_*` en entorno del hijo (`http.extraheader`), nunca en argv/URL.
- Comandos: `github_clone` (streaming), `github_import_local`, `git_fetch`, `git_pull` (`--ff-only` por defecto), `git_push`, `git_sync`, `git_remote_info`, `git_sync_status`.
- UI: flujo seleccionar repo → rama → directorio nativo → progreso → detección de framework → registrar en Library. Importar carpeta local existente y detectar Git automáticamente.
- Push/Pull/Fetch/Sync requieren approval con scope de repo/rama/commits; Pull con cambios locales pide decisión (stash/cancelar), nunca sobrescribe.
- Conflictos: listar archivos, diff y resolución manual; IA puede explicar (Fase 6), nunca resolver sola.

Aceptación: clonar repo público y privado (mock/entorno), push a repo bare local, pull con y sin conflictos.

### Fase 5 — Pull Requests

Objetivo: gestionar PRs sin merges automáticos.

- `forge-github`: listar/crear/ver PR, reviews y comentarios; paginación y caché con ETag.
- Comandos: `github_pr_list`, `github_pr_get`, `github_pr_create`, `github_pr_reviews`, `github_pr_comments`, `github_pr_open_in_browser`.
- UI: página **Pull Requests** con origen/destino, estado, autor, draft, reviews y comentarios; botón "abrir en GitHub". Merge solo en una fase posterior y con approval explícito; en esta entrega no se hace merge.

Aceptación: crear PR contra API mock, cachear listado, abrir URL con `opener`.

### Fase 6 — AI Git Assistant

Objetivo: asistencia con confirmación humana.

- Añadir `ModelPurpose::Git` (sin cambio de esquema; `provider_models.purpose` es texto).
- Comandos: `git_ai_commit_message`, `git_ai_summarize`, `git_ai_explain_diff`, `git_ai_review_staged`, `git_ai_pr_description`, `git_ai_explain_conflict`.
- Prompts con Conventional Commits, límite de tokens y truncado explícito del diff; el resultado es texto editable, nunca se commitea/pushea solo.
- UI: botones "Generate commit message", "Explain diff", "Review staged", "Draft PR description"; siempre con confirmación antes de usar el texto.
- Auditoría de cada llamada y coste.

Aceptación: tests con executor falso, prompts validados, ninguna operación Git ejecutada por la IA.

### Fase 7 — GitHub Releases y notas

Objetivo: releases oficiales como fuente de verdad.

- `forge-github`: `GET /repos/{owner}/{repo}/releases?per_page=...` y `/releases/latest`, con ETag y rate-limit handling.
- `release_notes_cache` + vista **Release Notes**: versión, fecha, título, body, prerelease, enlace original; historial paginado.
- Render con `react-markdown` + `rehype-sanitize`; sin `dangerouslySetInnerHTML`; enlaces externos por `opener`; CSP sin cambios permisivos.
- UI dentro de **Updates**: "View release notes".

Aceptación: parseo de releases reales/mock, caché 304, HTML/script en body neutralizado, notas históricas.

### Fase 8 — Detección de actualizaciones

Objetivo: saber si hay versión nueva sin bloquear la app.

- `forge-updates`: `semver` con prefijo `v`, prerelease, comparación correcta; política stable/prerelease.
- Comandos: `updates_check`, `updates_status`, `updates_settings_get/set`, `updates_dismiss`.
- Al iniciar: chequeo en background tras la ventana (5 s), sin bloquear dashboard; si falla por red, estado offline y la app sigue.
- Persistencia: `updates.last_check_at`, `updates.last_notified_version`, `updates.state`; notificar una sola vez por versión.
- UI **Updates**: versión actual, última, estado real (`up_to_date`, `available`, `downloading`, `installing`, `restart_required`, `failed`), fecha, notas, `UPDATE NOW`, `Check for updates`.
- Settings → **Application Updates**: auto-check, auto-download, stable only, prereleases, notify, last check, current version, check now.

Aceptación: tabla de comparación semver, sin repetición de notificación, offline, prerelease filtrada.

### Fase 9 — Instalación segura con Tauri Updater

Objetivo: descargar e instalar solo artefactos firmados.

- Plugin `tauri-plugin-updater` + `tauri-plugin-process`; config de `pubkey`/`endpoints` y `createUpdaterArtifacts`.
- Comandos: `updates_download_install` (delegado al plugin), `updates_relaunch`, `updates_retry`; eventos de progreso reales (inicio/progreso/fin) al frontend.
- Verificación obligatoria de firma/integridad por el plugin; si falla, no se instala y se conserva la versión actual. Registrar en `update_history` y audit log.
- `UPDATE NOW` solo tras confirmación; `Restart required` cuando el plugin lo indique; reintento disponible.
- Nunca se descargan binarios fuera del endpoint firmado.

Aceptación: pruebas de versión/estado y de error de firma; build firmado local (dev key) instala en una máquina de prueba; sin claves privadas en repo.

### Fase 10 — GitHub Actions y publicación

Objetivo: releases reproducibles y firmadas en 3 OS.

- `.github/workflows/release.yml`: tag `v*` → verificación (tests) → prepara release draft → invoca builds → publica solo si todos los assets y firmas existen.
- `build-{windows,macos,linux}.yml` reutilizables (`workflow_call`) con `tauri-action` (`releaseId`, `includeUpdaterJson: true`) y `TAURI_SIGNING_PRIVATE_KEY(_PASSWORD)`; `fail-fast` y sin publicar si falla un test crítico.
- Assets: instaladores (`.msi`/`.exe`, `.dmg`, `.AppImage`/`.deb`) y `latest.json` con firmas.
- Secrets documentados: `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`; `GITHUB_TOKEN` automático. Client ID de OAuth es público.
- Matriz de targets explícita (Windows x64, macOS universal/arm64+x64, Linux x64) y smoke test de binario.

Aceptación: release draft generada por tag de prueba, `latest.json` válido, instalación desde esa release en cada OS.

### Fase 11 — Pruebas multiplataforma, hardening y documentación

- Matriz CI completa; tests de migración desde BD `0001`; tests de approvals; tests de red/offline; tests de rutas y permisos por OS.
- Revisión de seguridad: tokens, logs, CSP, path traversal, URLs de descarga, comandos destructivos, rate limits.
- Documentación final y actualización de ROADMAP/DEVELOPMENT_STATUS.

## 5. Superficie IPC nueva (agrupada)

- Proyectos/ubicaciones: ~10 comandos.
- Git local: ~15.
- GitHub auth/repos/PR: ~12.
- Clone/sync: ~6.
- Updates: ~8.
- AI Git: ~6.

Todos con args camelCase en JS y snake_case en Rust, siguiendo el bridge actual.

## 6. Seguridad y autorización

- Tokens GitHub solo en keyring; `token_ref` en SQLite; limpieza al desconectar.
- Token de clone solo en entorno del proceso hijo; nunca argv, URL, logs ni audit.
- Push, pull con posible pérdida, merge, discard, delete branch, delete files y update install requieren approval con hash de scope y confirmación en UI.
- Updater: firma obligatoria; fallo = no instalar; se conserva la versión actual; error visible y auditado.
- Markdown de GitHub sanitizado; sin HTML/JS; enlaces externos con `opener`.
- Paths de proyecto y ubicaciones validados con `ensure_within` cuando aplique; nunca borrar fuera de la raíz autorizada.
- Rate limit y errores de red mapeados a mensajes claros; la app sigue usable offline.
- Sin secretos en el repositorio: claves de firma en Secrets, `.gitignore` verificado.

## 7. Testing por módulo

| Módulo | Casos mínimos |
|---|---|
| Updater | semver (v, prerelease, malformed), latest sin update, red caída, firma inválida, descarga incompleta, reintento, estados |
| GitHub | device flow, scopes, 401/403/404/429, paginación, ETag 304, repos privados, desconexión |
| Git | status v2, rename, stage/unstage por archivo, commit, log, switch con dirty, merge con conflicto, push/pull/fetch |
| Proyectos | ruta inválida, permisos, ubicaciones múltiples, mover, reabrir, borrar registro vs archivos |
| UI | estados reales de update, confirmaciones, diff, formularios PR, sanitización de markdown |

Los tests de Git usan repos temporales; los de GitHub, un trait mock + wiremock; los de updater, la lógica de estado (la instalación real se valida en CI/equipo de prueba).

## 8. Documentación a crear

- `docs/UPDATER.md`: configuración de claves, endpoints, instalación, solución de problemas.
- `docs/GITHUB_INTEGRATION.md`: OAuth App, device flow, scopes, repos privados, desconexión.
- `docs/GIT_MANAGER.md`: Source Control, ramas, conflictos, approvals.
- `docs/LOCAL_PROJECTS.md`: ubicaciones, library, backups, borrado.
- `docs/RELEASE_PROCESS.md`: tag, workflows, secretos, firma, publicación, rollback.
- `docs/SECURITY.md`: modelo de amenazas, keyring, approvals, updater, tokens.
- Actualizar README, ARCHITECTURE, ROADMAP, DEVELOPMENT_STATUS.

## 9. Riesgos y mitigaciones

| Riesgo | Mitigación |
|---|---|
| Compatibilidad Tauri 2.11.6 / plugin updater | Fijar versiones con `cargo add --dry-run` y lockfile; probar build firmado antes de publicar |
| Firma macOS/Windows en CI | Documentar certificados; builds de prueba; no publicar si falta firma |
| OAuth sin backend | Device flow (público, sin secret); scopes mínimos; fallback `gh` explícito |
| Token en procesos | Env del hijo, no argv; limpiar; nunca loggear |
| Conflictos/ pérdida de cambios | `--ff-only`, dirty check, stash solo con approval, nunca sobrescribir |
| Repos grandes / timeout | Streaming, límites de salida, timeouts por operación, cancelación |
| SQLite existente | Migración forward-only probada sobre fixture `0001`; sin recrear tablas |
| MSRV 1.85 vs dependencias nuevas | Validar `cargo check` con toolchain actual; subir MSRV solo con nota explícita |
| Offline | Cachés, estados de error, la app sigue operativa |

## 10. Orden de ejecución y entregables

1. Fase 1 → migración + Library + ubicaciones + Settings Storage.
2. Fase 2 → `forge-git` + Source Control + Branches.
3. Fase 3 → `forge-github` auth + página GitHub.
4. Fase 4 → clone/sync + importación.
5. Fase 5 → PRs.
6. Fase 6 → AI Git.
7. Fase 7 → releases/notas.
8. Fase 8 → detección de updates.
9. Fase 9 → instalación firmada.
10. Fase 10 → workflows de release.
11. Fase 11 → matriz, hardening y docs.

Cada fase se entrega con su migración (si aplica), comandos, página, tests, documentación y verificación local. Ninguna fase se marca completa sin build/test reales y sin confirmación de las operaciones que toquen red o disco.
