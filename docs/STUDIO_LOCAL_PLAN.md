# Studio Local — auditoría, integración y plan técnico

Fecha: 2026-12-05
Estado: Fase 2 implementada y probada (servicios, supervisor, puerto, updates/rollback, logs). Detalle en `docs/STUDIO_LOCAL.md` y `DEVELOPMENT_STATUS.md`; las fases 3-11 siguen pendientes.

## 1. Resumen ejecutivo

Studio Local encaja como un módulo nuevo dentro del Studio existente, no como una aplicación aparte. La base actual ya aporta lo más caro de reconstruir: IPC tipado, SQLite, approvals/auditoría, keyring, runner de procesos sin shell, streaming de salida, proyectos, Git, actualizaciones y una UI coherente.

Lo que falta es una capa de **entornos locales**: supervisión de procesos de larga vida, catálogo/instalación de servicios, puertos, proxy/dominios, motores de base de datos, S3, métricas y terminal. Se propone un crate `forge-local` con adaptadores independientes y comandos Tauri finos, reutilizando todo lo anterior.

Decisión importante: **Flock es AGPL-3.0-only**. Se usa solo como referencia funcional y arquitectónica; no se copia código. Si en el futuro se copiara, el Studio tendría que cumplir AGPL.

Decisión importante: **Silo y RustFS están verificados**. Se soportan ambos detrás de la misma interfaz: RustFS (Apache-2.0, es lo que instala Flock) por defecto donde haya binario, y Silo (AGPL-3.0-or-later, formato MinIO) como alternativa/fallback. Se descargan bajo demanda con checksum; no se empaquetan.

## 2. Auditoría del Studio actual

### Stack real

| Capa | Implementación |
|---|---|
| Shell | Tauri 2.11.6, ventana única, plugins dialog/opener/log/updater/process |
| Backend | Rust 2021, workspace de 13 crates, MSRV declarada 1.85, toolchain local 1.100 |
| Frontend | React 19, TypeScript estricto, Vite, Tailwind 4, Zustand, TanStack Query, Monaco, sonner |
| Persistencia | SQLite + sqlx, migraciones `0001` y `0002` |
| Secretos | Keyring del SO, servicio `hipposhift` |
| Procesos | `forge-platform::CommandSpec` + `run`/`run_streaming`; argv-only, sin shell, timeout, wrapper `.cmd` |
| Git | `forge-git` + `Git` sobre CLI, worktrees |
| Eventos | Tauri `emit` (`github://clone-progress`, `updates://progress`) y consultas TanStack |
| Seguridad | Approvals con hash de scope, audit log, path containment, redaction |
| Distribución | `tauri build`, updater firmado, workflows Windows/macOS/Linux |

### Qué se reutiliza tal cual

- **Procesos y streaming**: `CommandSpec`, `run`, `run_streaming`; se ampliará con registro de PID, cancelación y logs persistentes.
- **Persistencia**: `Db`, migraciones, `settings` clave/valor.
- **Seguridad**: `approvals`, `audit_log`, keyring, `scope_hash`, `ensure_within`.
- **Proyectos**: `projects`, `project_locations`; Studio Local añade perfiles/runtimes sin duplicar el catálogo.
- **Git**: ramas de migración, worktrees, Source Control.
- **UI**: `PageHeader`, `Card`, `Badge`, `Button`, `Table`, `Modal`, `Progress`, `Field`, `Select`, `Markdown`, estados sólidos.
- **Infra**: updater, CI/release, requisitos/toolchain, notificaciones.
- **IA/agentes**: executor y propósitos para futuras ayudas (logs, explicar fallos, comparar endpoints).

### Qué no existe hoy

| Necesidad | Estado |
|---|---|
| Supervisor persistente con restart/backoff y árbol de procesos | No. Solo ejecuciones one-shot |
| Catálogo/manifest de binarios con SHA-256 y jobs de instalación | Parcial: `forge-toolchain` planifica instalaciones, pero no catálogo de servicios ni descarga verificada |
| Puertos y conflictos | No |
| Proxy Caddy/Nginx, TLS local y confianza | No |
| DNS/hosts para `.test` y subdominios | No |
| Motores de BD, instancias, backups, métricas internas | No (solo SQLite de la app) |
| S3 compatible y buckets | No |
| Métricas de sistema y por proceso | No (dashboard solo cuenta filas de SQLite) |
| Terminal PTY y logs centralizados con follow | No |
| Perfiles de ejecución por proyecto | No |

### Restricciones reales

- El Studio es una app Tauri de un solo proceso: si se cierran servicios al salir, se necesita un supervisor in-process con cleanup; si deben sobrevivir, se necesita un sidecar daemon (fase posterior).
- La app no debe asumir privilegios. Puertos 80/443, trust de CA y DNS del sistema requieren elevación en varios SO.
- El runner actual no permite matar un proceso concreto ni capturar su PID; hay que extenderlo.
- El proyecto ya usa argv-only; las â€œcomandos personalizadosâ€ de Studio Local deben guardarse como arrays de argumentos, no como cadenas de shell.
- MSRV 1.85 puede bloquear crates nuevos; cualquier subida debe ser explícita y probada.

## 3. Auditoría de Flock (referencia)

Repositorio: `flock-php/flock`. Licencia **AGPL-3.0-only**. Go 1.27, daemon + CLI, apps nativas SwiftUI/WinUI/GTK.

Patrones verificados en su código y docs:

- **Supervisor** (`internal/supervisor`): procesos nombrados, restart con backoff, stop con señal, árbol de procesos (process group en Unix, Job Object en Windows), logs append, estado/restart count/último error.
- **Catálogo** (`internal/catalog`): â€œkindsâ€ de servicio con `Spec` (binario, args, data dir, stop), líneas de versión con datos separados, instalación en background con fases, progreso, cancelación, SHA-256, manifest firmado, selección de puerto.
- **Servicios**: PostgreSQL/MySQL/MariaDB/MongoDB/Valkey/Redis/Meilisearch/Typesense/RustFS; binarios oficiales o builds propios; nada se compila en la máquina del usuario; se descargan por canal stable/beta.
- **Caddy embebido** (`internal/web`): Caddy en proceso, Caddyfile generado, TLS interno, proxy, WebSocket, wildcard, página 404 propia.
- **DNS**: servidor en 53535; macOS `/etc/resolver/test`; Linux drop-in de systemd-resolved; Windows regla de resolución + fallback hosts.
- **Datos**: `config.json` en el data dir, puertos, sitios, versiones; `.flockrc`, `flock.yml`.
- **UI**: panel, settings, logs, mail, dumps, servicios, sitios, worktrees.
- **Otros**: mail catcher, dump server, Xdebug, MCP server, Cloudflare tunnel.

Lo que **no** se traslada:

- No copiar Go, Caddy embebido, manifiestos ni nombres/estructuras propietarias.
- No replicar su modelo de daemon desde el día uno; Studio Local empieza in-process.
- No prometer servicios que Flock construye artesanalmente (Redis/Valkey para Windows) sin verificar binarios oficiales y licencias.

## 4. Object storage: Silo y RustFS

Flock instala **RustFS** como servicio de object storage. El prompt pedía **Silo**. Ambos están verificados y pueden convivir detrás de la misma interfaz; no son el mismo proyecto.

### Silo (`pgsty/silo`)

- Fork mantenido de MinIO por PGSTY/Pigsty; licencia **AGPL-3.0-or-later**, con copyright y avisos de MinIO preservados.
- Última release verificada: `RELEASE.2026-11-12T00-00-00Z` (SILO 20261112), estable.
- Assets para Linux, macOS y Windows en `amd64` y `arm64`; `.tar.gz`, `.zip`, RPM, DEB y APK.
- `checksums.txt`, SBOM SPDX, firmas Sigstore y procedencia de GitHub.
- Compatibilidad S3, formato de datos, `MINIO_*`, métricas `minio_*`, cabeceras `x-minio-*`, rutas `/minio/*` y `.minio.sys`.
- Consola web propia; API S3 9000 y consola 9001 por defecto.
- Cliente **mcli** (`pgsty/mc`, AGPL-3.0-or-later) con `--json`, buckets, objetos y `mcli admin`.
- Ventaja: conserva el formato MinIO y ofrece la matriz completa de plataformas.

### RustFS (`rustfs/rustfs`)

- Proyecto en Rust, **Apache-2.0**, S3 compatible, consola web e IAM/policies.
- Última release verificada: `1.0.7` (2026-11-26).
- Assets verificados en esa release: **Windows `x86_64`**, **macOS `aarch64`**, **Linux `x86_64`/`aarch64` (gnu y musl)**; `SHA256SUMS`, `SHA512SUMS`, SBOM CycloneDX y procedencia.
- En `1.0.7` **no hay asset de macOS `x86_64` ni de Windows `arm64`**; en esas plataformas se usa Silo o se indica que no hay binario.
- API S3 9000, consola 9001; credenciales por defecto `rustfsadmin/rustfsadmin` deben sustituirse siempre.
- La compatibilidad on-disk con MinIO es **preview** y requiere una feature; objetos cifrados por MinIO no son legibles. Para conservar datos MinIO, Silo es la opción.
- Ventaja: licencia permisiva, binario nativo Rust y paridad con lo que Flock instala.

### Decisión

1. **RustFS por defecto** donde exista asset para la plataforma (Windows x64, macOS Apple Silicon, Linux x64/arm64), por paridad con Flock y licencia Apache.
2. **Silo** se ofrece como adaptador alternativo y es el fallback en macOS Intel / Windows ARM. También es la opción recomendada si se necesita formato MinIO o `mcli`.
3. Descarga **bajo demanda** desde GitHub Releases; nunca se empaqueta en el instalador base. RustFS por tamaño; Silo además por AGPL.
4. Verificación obligatoria: SHA-256 del asset contra `SHA256SUMS`/checksums; Sigstore/procedencia si `cosign` está disponible.
5. Credenciales root generadas por Studio (aleatorias), guardadas en keyring; jamás los defaults del proyecto.
6. Buckets/objetos por S3; administración por consola, API o `mcli admin` cuando exista. Si una operación no está soportada por esa versión, la UI lo dice; no se simula.
7. No se copia ni modifica código de Silo, mcli ni RustFS. Si se modificara Silo/mcli, esas modificaciones serían AGPL-3.0-or-later.

## 5. Arquitectura propuesta

### Principios

- Un solo Studio; módulo aditivo.
- Núcleo de runtime independiente de Tauri; comandos finos.
- Adaptadores por servicio; el núcleo no conoce MySQL, Caddy ni RustFS.
- Nada de shell; argv, cwd y env explícitos.
- Todo dato mostrado como real viene de un proceso, archivo, socket, SQL o API; nunca simulado.
- Operaciones destructivas con approval y auditoría.
- Multiplataforma con matriz de compatibilidad explícita.

### Capas

```text
React Studio Local
   â”‚ invoke + eventos
Tauri commands (local_*.rs)
   â”‚
forge-local
   â”œâ”€â”€ supervisor      procesos de larga vida, restart, árbol, logs
   â”œâ”€â”€ ports           bind test, holders, reservas
   â”œâ”€â”€ catalog         manifest, descarga, SHA-256, jobs
   â”œâ”€â”€ services        ServiceAdapter (db, cache, proxy, storage)
   â”œâ”€â”€ projects        perfiles, detección, comandos
   â”œâ”€â”€ proxy           Caddy/Nginx, TLS, hosts/DNS
   â”œâ”€â”€ databases       instancias, DBs, usuarios, backup, métricas
    â”œâ”€â”€ object           S3 adapter + RustFS/Silo
   â”œâ”€â”€ metrics         sysinfo + métricas internas
   â””â”€â”€ terminal        PTY + ring buffers + logs
```

### Crate y módulos nuevos

```text
crates/local/
  src/
    lib.rs
    supervisor.rs
    ports.rs
    catalog.rs
    manifest.rs
    services/mod.rs
    services/postgres.rs
    services/mysql.rs
    services/mariadb.rs
    services/redis.rs
    services/caddy.rs
    services/rustfs.rs
    projects.rs
    profiles.rs
    proxy.rs
    dns.rs
    databases.rs
    object.rs
    metrics.rs
    terminal.rs
    logs.rs
```

No se crea una aplicación nueva. `apps/desktop/src-tauri/src/commands/local/*.rs` expone IPC.

### Supervisor

- Registro `HashMap<ProcessKey, ChildHandle>`.
- `start`, `stop`, `restart`, `ensure`, `status`, `logs`, `kill`.
- Un proceso por `(scope, id, profile)`.
- Restart con backoff exponencial (1s → 30s), reset tras 1 minuto estable.
- Stop: señal graceful; tras timeout, matar árbol.
- Unix: process group; Windows: Job Object con `KILL_ON_JOB_CLOSE`.
- Logs a archivo por proceso + ring buffer en memoria + evento `local://log`.
- Al iniciar la app: reconciliar estados `running` de SQLite con PIDs vivos; marcar huérfanos.
- Al cerrar: stop graceful de todo lo iniciado por el Studio; si se implementa daemon después, transferir.

### Catálogo y descargas

- Manifest versionado con: servicio, versión, plataforma/arquitectura, URL, SHA-256, tamaño, licencia, prerelease.
- Firma del manifest (minisign/ed25519) o, como mínimo, HTTPS + SHA-256 fijado; la verificación de firma se decide en la fase 2 y se documenta.
- Nunca instalar prerelease por defecto.
- Job por servicio con fases `downloading`/`installing`, progreso real, cancelación, log.
- Instalación en directorio de datos del Studio; nunca modificar binarios del sistema.
- Fuentes por motor: descargas oficiales del vendor o GitHub Releases; no se empaquetan binarios GPL en el instalador sin revisar obligaciones.

### Versiones, actualizaciones y puerto por servicio

Cada servicio se comporta como una instalación real, no como un botón:

- **Versiones instaladas**: se pueden tener varias en paralelo; una es la activa. La UI muestra versión activa, fecha de instalación, estado (active/installed/obsolete) y tamaño.
- **Comprobar actualizaciones**: el adaptador consulta la fuente upstream del servicio (GitHub Releases, catálogo del vendor o manifest propio), con caché y ETag. Estable por defecto; prerelease solo si el usuario lo activa. Nunca se inventa una versión.
- **Actualizar**: descargar → verificar checksum/firma → instalar en carpeta nueva (side-by-side) → backup de configuración (y de datos si el motor lo requiere) → parar servicio → cambiar el puntero de versión activa → arrancar → health check → conservar la versión anterior para rollback. Si falla, se vuelve a la anterior y se restaura la configuración.
- **Rollback**: cambiar el puntero a la versión anterior y reiniciar; para bases de datos con migración de formato se restaura el backup, no se hace downgrade a ciegas.
- **Puerto editable por servicio**: validar rango, que esté libre o reservado por el propio Studio, y que no lo use otro servicio/proyecto. Al guardar: confirmar reinicio, parar, reescribir configuración, actualizar URIs/variables dependientes, arrancar y verificar que escucha. Si falla, revertir el puerto anterior.
- **Datos**: las actualizaciones no borran el data dir. Los upgrades mayores de BD usan dump/restore o un data dir nuevo con migración validada; nunca se sustituyen binarios en caliente.
- **Historial**: cada check/install/update/rollback queda en `local_service_versions` y `sync_history`/audit, con versión, resultado, error y duración.
- **Uninstall**: solo la versión seleccionada; borra binarios y deja datos salvo confirmación explícita. La versión activa no se puede desinstalar sin parar y cambiar de versión.

### Puertos

- `is_free(host, port)` con bind real.
- Detección de holder por SO (lsof/netstat/Get-NetTCPConnection) para explicar el conflicto.
- Reservas por servicio; sugerencia del siguiente puerto libre.
- Edición por servicio con validación, confirmación de reinicio y actualización de URIs/env dependientes.
- Prohibido exponer en `0.0.0.0` por defecto; loopback.

### Proxy y dominios

- Caddy como opción por defecto, binario gestionado por Studio Local, config generada y recargada.
- HTTPS con CA interna de Caddy; â€œtrustâ€ explícito, una vez, con elevación.
- Nginx como adaptador alternativo; certificados con `rcgen` y trust del SO, o reutilizar CA del Studio.
- Dominios: `project.test`, aliases y subdominios.
- DNS:
  - Windows: hosts administrados con elevación; regla/NRPT o DNS local en fase posterior.
  - macOS: `/etc/resolver/<tld>` (elevación).
  - Linux: drop-in de systemd-resolved (elevación).
  - Sin privilegios: modo â€œsolo hostsâ€ con dominios exactos, sin wildcard; la UI lo indica.
- Puertos 80/443: opción A elevar solo el setup para capacidades/port-forward; opción B servir en 8080/8443 y mostrar la URL con puerto. No mentir sobre HTTPS sin privilegios.

### Bases de datos

- Adaptadores por motor con: catálogo de versiones, instalación, init de data dir, spec de arranque, cliente/dump, creación de DB/usuarios, backup/restore, health y métricas.
- Sin drivers SQL nuevos: usar los clientes incluidos en la distribución del motor (`psql`, `mysql`, `redis-cli`, `valkey-cli`) para operaciones administrativas y métricas; evita dependencias pesadas y garantiza compatibilidad de versión.
- Credenciales en keyring; URI y env generados bajo demanda.
- Backups a `project_locations[kind=backups]` o directorio elegido; restaurar exige confirmación y backup previo.
- MySQL/MariaDB: data dir por línea de versión; init con `--initialize-insecure`/`mariadb-install-db`; stop por admin tool en Windows.
- Redis/Valkey: stop con `SHUTDOWN` (guardar snapshot) si no hay señales.
- PostgreSQL: initdb, puerto, socket/loopback; `pg_dump`/`pg_restore`.

### Object storage

- RustFS por defecto: binario por release, data dir, puerto API + consola, access/secret en keyring. Silo como alternativa/fallback con su consola y `mcli`.
- Cliente S3: evaluar `aws-sdk-s3` (oficial, pesado) vs `rust-s3` (ligero) en un spike; la decisión se documenta con tamaño de compilación, MSRV y cobertura.
- Buckets, policies, upload/download, stats; operaciones destructivas con confirmación.
- Endpoint/credenciales/región y snippets Laravel/Rust.

### Métricas

- `sysinfo` para CPU, RAM, disco, procesos por PID (justificación: multiplataforma, mantenido).
- Métricas internas: `pg_stat_activity`/`pg_stat_database`, `SHOW GLOBAL STATUS`, `INFO` de Redis/Valkey, API de RustFS.
- Distinguir siempre â€œprocesoâ€ vs â€œmotorâ€.
- Muestreo configurable (2–5 s), retención en SQLite (agregados) para gráficas; no bloquear el hilo de UI.
- CPU de un proceso = delta de tiempos, no promedio inventado.

### Terminal y logs

- `portable-pty` (MIT) para PTY real en Windows/macOS/Linux; xterm.js en frontend.
- Comandos de proyecto/build no usan PTY; usan `run_streaming` con eventos.
- Logs: archivo por proceso + buffer circular + filtros por proyecto/servicio/nivel/texto; stdout/stderr separados.
- Cancelar proceso desde la UI solo con confirmación cuando sea un servicio compartido.

## 6. Modelo de datos (migración `0003`)

Aditiva, sin tocar tablas existentes:

```sql
CREATE TABLE local_profiles (...);        -- proyecto, nombre, kind, env_json, comandos, puerto
CREATE TABLE local_processes (...);       -- pid, estado, perfil, log, comando, exit
CREATE TABLE local_services (...);        -- adaptador, versión activa, puerto, data, estado, autostart, last_checked, update_state
CREATE TABLE local_service_versions (...);-- instaladas: versión, URL, sha256, plataforma, status(active/installed), installed_at
CREATE TABLE local_service_backups (...); -- backup de config/data antes de update; ruta, versión, created_at
CREATE TABLE local_databases (...);       -- servicio, nombre, usuario, password_ref, puerto
CREATE TABLE local_domains (...);         -- proyecto, dominio, target, https, cert
CREATE TABLE local_proxy_state (...);     -- caddy/nginx, config, puertos, estado
CREATE TABLE local_object_stores (...);   -- rustfs/silo, puerto, claves(ref), data
CREATE TABLE local_object_buckets (...);
CREATE TABLE local_metric_samples (...);  -- subject_type/id, métrica, valor, ts
CREATE TABLE local_log_sources (...);     -- proceso/servicio, ruta, tipo
```

Reglas:

- `password_ref`/`secret_ref` apuntan al keyring, nunca al secreto.
- `local_processes` se reconcilia al arrancar; PIDs huérfanos se marcan `stale`.
- Los logs grandes viven en archivos; SQLite solo metadatos e índices.
- `local_projects` puede referenciar `projects` o ser independiente para runtimes que no son Laravel/Rust.

## 7. IPC y eventos

Grupos de comandos (nombres estables, args camelCase en JS):

- `local_projects_*`: detectar, crear/añadir, actualizar, borrar, abrir, start/stop/restart, status, logs.
- `local_profiles_*`: CRUD, activar, variables, comandos.
- `local_build_*`: build/check/test/clippy/fmt/custom, cancelar, historial.
- `local_services_*`: catálogo, versiones, check-updates, instalar, actualizar, rollback, desinstalar, set-port, start/stop/restart, status, logs.
- `local_databases_*`: instancias, crear/eliminar DB, usuarios, test, backup, restore, env/URI.
- `local_domains_*`: listar, añadir, asignar, HTTPS, trust, reload, estado.
- `local_storage_*`: instancias, buckets, claves, subir/descargar, stats, test.
- `local_metrics_*`: snapshot, serie, por sujeto.
- `local_logs_*`: listar fuentes, leer, follow, limpiar.
- `terminal_*`: abrir, escribir, resize, cerrar.

Eventos: `local://process`, `local://build`, `local://service`, `local://download`, `local://log`, `local://metric`, `local://proxy`.
Approvals: instalar/desinstalar servicio, borrar DB, borrar bucket, trust CA, borrar archivos, restaurar backup.

## 8. UI

Nueva entrada de navegación **Studio Local** con subsecciones:

- Dashboard (resumen real y alertas).
- Projects (runtime + perfiles + start/stop).
- Build & Test (consola, diagnósticos, tests).
- Databases (lista y detalle: conexión, métricas, backups).
- Services: lista agrupada con estado/puerto; detalle con versión activa, **puerto editable**, versiones instaladas, **Check for updates**, instalar/actualizar/rollback, variables de entorno y connection URI copiables, logs y consola. Mismo patrón que la pantalla de Servicios de Flock, con datos reales.
- Domains (sitios, HTTPS, DNS, conflictos).
- Object Storage (instancias, buckets, claves).
- Monitoring (CPU/RAM/disco, por sujeto, series).
- Terminal & Logs (xterm + fuentes, filtros).
- Settings (rutas, puertos base, TLD, proxy, privilegios).

Se reutilizan los componentes actuales. Estados: `running`, `stopped`, `installing`, `starting`, `stopping`, `error`, `updating`, `stale`. Nunca un botón sin comando real.

## 9. Plan por fases

Cada fase: implementación + tests + documentación + build real. No se marca completa por compilar solamente.

### Fase 1 — Auditoría y diseño (esta entrega)
Entregable: este documento. Criterio: revisión del usuario; sin cambios de código.

### Fase 2 — Core, supervisor y catálogo
- `forge-local`: supervisor, puertos, manifest/catálogo, jobs de descarga, logs.
- Migración `0003` (procesos/servicios/versiones).
- `sysinfo` y muestreo base.
- Tests: start/stop/restart, crash loop, kill tree (Windows/Unix), puerto ocupado, puerto editable, SHA-256 inválido, job cancelado, check de actualización y rollback de versión.
- UI: Studio Local → Services con lista, versión activa, puerto editable, â€œCheck for updatesâ€, instalar/actualizar/rollback y logs.
- Aceptación: instalar un binario de prueba firmado/checksum, arrancarlo, editar su puerto con conflicto real, comprobar/actualizar a una versión nueva y volver a la anterior sin perder datos.

### Fase 3 — Project Manager y Build & Test
- Detección Laravel (`composer.json`/`artisan`), Rust (`Cargo.toml`), Node, otros.
- Perfiles development/testing/production-like/custom; env y comandos argv.
- Build/test Rust con streaming y parseo de diagnósticos; historial.
- UI: Projects, perfiles, Build & Test con consola.
- Aceptación: proyecto Laravel y Rust arrancan/paran; `cargo check/test` con salida y cancelación reales.

### Fase 4 — Dominios + Caddy
- Adaptador Caddy (instalar, config, reload, stop), CA y trust explícito.
- Dominios, aliases, subdominios, hosts/DNS por SO, conflictos.
- UI: Domains y estado de resolución.
- Aceptación: `proyecto.test` y HTTPS funcionan en los 3 SO, o la UI explica exactamente qué falta y por qué.

### Fase 5 — PostgreSQL, MySQL y MariaDB
- Catálogo de versiones por plataforma, instalación/init, instancias, DBs/usuarios, backups, métricas internas, cambio de puerto y upgrades con backup.
- UI: Databases lista/detalle, conexión, env, versión activa y check de updates.
- Aceptación: crear instancia y DB, conectar con cliente, backup/restore, métricas reales, actualizar versión menor conservando datos y revertir con backup si falla.

### Fase 6 — Redis y Valkey
- Adaptadores, snapshot/shutdown, puerto editable, métricas INFO, actualización side-by-side con rollback.
- UI: Services/Databases cache con versión y check de updates.
- Aceptación: start/stop seguro, datos persisten, `INFO` real, actualización sin pérdida de datos.

### Fase 7 — Object Storage
- **RustFS** por defecto en plataformas con asset; Silo como adaptador/fallback (macOS Intel, Windows ARM, formato MinIO o `mcli`).
- Descarga verificada, instancia, puertos API/consola editables, credenciales aleatorias en keyring, buckets, objetos, stats y administración cuando exista.
- Check de updates de RustFS/Silo contra sus releases, actualización side-by-side conservando data dir y rollback.
- UI: Object Storage con endpoint, claves, región, URL, versión y snippets Laravel/Rust; mostrar licencia y enlace a fuente de cada adaptador.
- Aceptación: operar S3 real contra RustFS en Windows/Linux/macOS ARM y contra Silo donde corresponda; crear/borrar buckets y subir/descargar objetos; ninguna operación usa datos simulados.

### Fase 8 — Monitoring y estadísticas
- Series históricas, por proyecto/servicio/proceso, disco, puertos.
- UI: gráficas SVG y detalle.
- Aceptación: los números coinciden con `sysinfo`/motor; sin valores simulados.

### Fase 9 — Nginx, terminal avanzada y herramientas
- Adaptador Nginx y certificados; terminal PTY; logs con follow; limpieza y recuperación.
- Aceptación: paridad funcional Caddy/Nginx donde el SO lo permita; terminal real.

### Fase 10 — Integración con Migration Testing
- Arrancar Laravel y Rust con perfiles/DB independientes; comparar endpoints, tiempos y recursos; informes.
- Reutilizar `forge-validation` y `forge-reporting`.
- Aceptación: comparación real con métricas y sin modificar proyectos sin aprobación.

## 10. Compatibilidad

| Capacidad | Windows | macOS | Linux |
|---|---|---|---|
| Supervisor + Job Objects/grupos | sí | sí | sí |
| Caddy binario + config | sí | sí | sí |
| Trust CA | elevación | elevación | elevación |
| DNS wildcard | regla/NRPT (fase posterior) o hosts exactos | `/etc/resolver` | systemd-resolved |
| Puertos 80/443 | sin privilegio | requiere capability/helper | capability/helper |
| PostgreSQL/MySQL/MariaDB | binarios oficiales si existen | ídem | ídem |
| Redis | Valkey (Redis no oficial) | Redis/Valkey | Valkey/Redis según build |
| Silo | sí (release) | sí (amd64/arm64) | sí (amd64/arm64) |
| RustFS | sí (x64; sin arm64 en 1.0.7) | sí (solo Apple Silicon en 1.0.7) | sí (x64/arm64) |
| Si no hay binario compatible | la UI lo dice y no instala | ídem | ídem |

## 11. Riesgos y decisiones abiertas

1. **Silo/RustFS**: ambos verificados. RustFS 1.0.7 no publica macOS Intel ni Windows ARM; Silo cubre esas combinaciones. Silo es AGPL: se descarga bajo demanda y no se empaqueta; si se empaquetara, habría que cumplir AGPL §6. RustFS es Apache-2.0 y también se descarga bajo demanda por tamaño.
2. **Privilegios**: 80/443, trust y DNS requieren elevación; se pedirá una vez y se explicará. Sin privilegios, modo puertos altos.
3. **Daemon vs in-process**: se empieza in-process (stop al cerrar). Si se exige que los servicios sobrevivan al cierre, se añade sidecar en una fase posterior.
4. **Licencias de motores**: MySQL/MariaDB GPL, Redis no OSI, Valkey BSD, Silo y mcli AGPL-3.0-or-later, RustFS Apache-2.0, Caddy Apache-2.0, Nginx BSD-2. Descargar del vendor y mostrar licencia; Silo/mcli no se empaquetan sin cumplir AGPL §6.
5. **MSRV 1.85**: crates como AWS SDK pueden exigir subirla; decisión explícita y CI en 3 SO.
6. **Tamaño de binarios**: PostgreSQL/MySQL son cientos de MB; descarga bajo demanda, nunca en el instalador base.
7. **Falsos positivos de métricas**: CPU de proceso por delta, no estimaciones; métricas internas con permisos.
8. **Conflictos de puertos/procesos huérfanos**: reconciliación al inicio y detección de holders.
9. **Antivirus/Windows Smart App Control**: binarios sin firma pueden bloquearse; la UI debe mostrar el error real y la guía.
10. **AGPL de Flock**: sin copia de código; implementación independiente.
11. **Actualizaciones de servicios**: una actualización no debe ser un `replace` del binario en caliente. Se instala side-by-side, se conserva la versión anterior, se hace backup de config/datos cuando aplica y se hace rollback si el health check falla. Los upgrades mayores de BD se tratan como migración con backup, no como downgrade.

## 12. Decisiones de diseño propuestas

- Caddy primero; Nginx después.
- RustFS por defecto donde haya binario; Silo como alternativa/fallback y para formato MinIO. Descarga bajo demanda, checksum verificado y licencia visible.
- Clientes CLI de cada motor para administración (sin drivers SQL nuevos).
- `sysinfo` para métricas de sistema; `portable-pty` para terminal; `xterm.js` en UI.
- Comandos de proyecto como arrays argv; nunca shell.
- Todo servicio escucha en loopback salvo configuración explícita.
- Datos y logs bajo el data dir del Studio; backups en ubicaciones del usuario.

## 13. Próximo paso

Fase 2: crear `forge-local` con supervisor + puertos + catálogo/jobs + migración `0003`, y una primera pantalla de Services que instale/arranque/paré un binario de prueba con checksum. Antes de implementar Silo o cualquier motor con binarios dudosos se requiere la verificación indicada.
