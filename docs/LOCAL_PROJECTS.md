# Local projects

Hippo Shift never assumes a fixed folder. Every registered project can point at several user-chosen locations.

## Locations

| Kind | Purpose |
|---|---|
| `original` | Read-only source used for analysis |
| `work` | Git worktree or working copy used for upgrades |
| `target` | Rust target project |
| `backups` | Backups and checkpoints |
| `logs` | Per-project logs |
| `export` | Reports and exports |

- Add or remove any location from **Project Library → folder icon**.
- Directories are chosen with the native picker; absolute paths only.
- Defaults can be set per kind. No structure is imposed.
- The optional `storage.base_dir` in Settings is only a convenience default for new projects.

## Project Library

Shows name, path, framework/version, remote, branch, last activity and migration status. Actions:

- Open (analysis), refresh metadata, manage locations.
- Remove records: deletes runs/plans/reports, **leaves files untouched**.
- Delete files: requires an approval scope and typing `DELETE`; refuses drive roots and paths with fewer than three components.

## Cloning and importing

- `GitHub → Clone` clones into the selected directory, registers the project and records an `original` location.
- `Add Laravel project` imports an existing directory; git status, remote and branch are detected automatically.

## Database

`project_locations` stores `(project_id, kind, path, is_default)`. Deleting a project record cascades locations and cached Git/GitHub data, but never touches the filesystem.
