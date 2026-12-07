# Skills and MCP

## Skills

A skill is a folder anchored by `SKILL.md`. Hippo Shift imports it into the
global library, validates it and never executes its scripts.

### Format

```markdown
---
name: "Migration Review"
description: "Checks a Laravel to Rust migration."
version: 0.1.0
license: MIT
slug: migration-review
---

# Instructions
```

`name`, `description`, `version`, `license` and `slug` are optional; the folder
name and first paragraph are used as fallbacks. Slugs are lower-case ASCII with
hyphens. Resources next to `SKILL.md` are imported with it.

### Import and limits

- **Folder**: pick a folder. Every `SKILL.md` found up to four levels deep is
  imported as a separate skill.
- **ZIP**: same discovery after secure extraction.
- **Git**: shallow clone of an HTTPS, SSH or local repository, then the same
  discovery. The branch is optional.
- Rejected: symbolic links, `..` traversal, non-UTF-8 paths, more than 1000
  files, a file over 10 MiB, a skill over 50 MiB and duplicate slugs.
- Each import stores per-file SHA-256 values and a combined checksum.

### Activation and materialization

The library is global. In **Skills > Project activation** you can:

- Enable a skill for the selected project. Enabled skills are appended to the
  chat context for that project.
- Copy a skill to `<project>/.hipposhift/skills/<slug>`. This is optional and
  writes to the project, so it requires an approval. An existing copy is moved
  to `<slug>.backup-<timestamp>` before the new copy is made.

Deleting a library skill removes its folder and database rows but leaves
materialized project copies untouched.

No script, hook or command from a skill is executed.

## MCP

Hippo Shift runs a loopback-only MCP host while the app is open. The
`hipposhift-mcp` stdio bridge (or `laravel-forge-ai.exe --mcp-stdio`) forwards
MCP calls to it. `scripts/prepare-sidecar.mjs` copies the sidecar into the Tauri
bundle as an external binary.

### Tools

- `list_projects`, `list_files`, `read_file`, `list_skills`, `read_skill` are
  read-only and stay inside registered project roots.
- `write_file` creates an approval with the project, relative path and content
  SHA-256. The call waits up to five minutes. Approve or reject it in
  **Settings > Approvals**. The path is revalidated after approval and the file
  is written atomically.

Reads are limited to 256 KiB and writes to 512 KiB. Symlinks and traversal are
refused. `.git`, `.hipposhift`, `node_modules`, `vendor`, `target` and `dist`
are skipped when listing.

### Connect a client

Open **MCP** in the app and copy the generated snippet for Claude Code, Codex or
OpenCode/Kilo. The command points at the local sidecar. The bridge requires the
app to be running; closing the app stops the MCP endpoint.

The bearer token is generated per app start. It is written to the OS keyring
and, because keyrings differ by platform, also to a user-only `mcp.token` file
next to `mcp.json`. The token is never stored in SQLite.

---

# Habilidades y MCP

## Habilidades

Una habilidad es una carpeta con un `SKILL.md`. Hippo Shift la importa a la
biblioteca global, la valida y nunca ejecuta sus scripts.

### Formato

El bloque inicial admite `name`, `description`, `version`, `license` y `slug`.
Si faltan, se usan el nombre de la carpeta y el primer párrafo. Los recursos
junto a `SKILL.md` se importan con la habilidad.

### Importación y límites

- **Carpeta**: cada `SKILL.md` encontrado hasta cuatro niveles se importa como
  una habilidad distinta.
- **ZIP**: la misma búsqueda tras una extracción segura.
- **Git**: clon superficial de una URL HTTPS, SSH o ruta local; rama opcional.
- Se rechazan enlaces simbólicos, rutas con `..`, rutas no UTF-8, más de 1000
  archivos, un archivo de más de 10 MiB, una habilidad de más de 50 MiB y slugs
  duplicados.
- Cada archivo y el conjunto guardan su SHA-256.

### Activación y copia

La biblioteca es global. En **Habilidades > Activación por proyecto** puedes:

- Activar una habilidad para el proyecto seleccionado. Las habilidades activas
  se añaden al contexto del chat de ese proyecto.
- Copiar la habilidad a `<proyecto>/.hipposhift/skills/<slug>`. Es opcional,
  escribe en el proyecto y requiere aprobación. Una copia existente se mueve a
  `<slug>.backup-<marca>` antes de copiar.

Borrar una habilidad de la biblioteca no toca las copias ya materializadas en
los proyectos.

Nunca se ejecuta un script, hook o comando de una habilidad.

## MCP

Hippo Shift mantiene un host MCP solo en loopback mientras la app está abierta.
El puente stdio `hipposhift-mcp` se compila y copia al paquete Tauri como binario
externo mediante `scripts/prepare-sidecar.mjs`. El binario de la app también
acepta `--mcp-stdio` como respaldo.

### Herramientas

- `list_projects`, `list_files`, `read_file`, `list_skills` y `read_skill` son
  de solo lectura y quedan dentro de las raíces registradas.
- `write_file` crea una aprobación con proyecto, ruta relativa y SHA-256 del
  contenido. La llamada espera hasta cinco minutos. Aprueba o rechaza en
  **Ajustes > Aprobaciones**. La ruta se revalida después y el archivo se
  escribe de forma atómica.

Las lecturas se limitan a 256 KiB y las escrituras a 512 KiB. Se rechazan
enlaces simbólicos y traversal. Al listar se omiten `.git`, `.hipposhift`,
`node_modules`, `vendor`, `target` y `dist`.

### Conectar un cliente

Abre **MCP** y copia el fragmento de Claude Code, Codex u OpenCode/Kilo. El
comando apunta al sidecar local. La app debe seguir abierta; al cerrarla se
detiene el endpoint.

El token bearer se genera en cada arranque. Se guarda en el llavero del sistema
y, como los llaveros varían por plataforma, también en un archivo `mcp.token`
protegido para el usuario junto a `mcp.json`. El token nunca se guarda en
SQLite.
