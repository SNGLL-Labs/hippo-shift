# Plugin contract

Hippo Shift accepts plugin **manifests** only in this delivery. Scanning a plugin directory validates declarations; it does not load or execute plugin code.

## Layout

```
plugins/
  example/
    plugin.json
```

Only immediate child directories with `plugin.json` are considered.

## Manifest

```json
{
  "id": "example.markdown",
  "name": "Example Markdown reporter",
  "version": "1.0.0",
  "description": "Reference manifest for the Hippo Shift plugin contract.",
  "kind": "reporter",
  "capabilities": ["report.markdown"],
  "permissions": ["read_project"]
}
```

Fields:

- `id`: lowercase letters, digits, dots and hyphens; unique within the directory.
- `version`: `MAJOR.MINOR.PATCH`.
- `kind`: `converter`, `validator`, `reporter` or `service`.
- `capabilities`: non-empty list of declared capabilities.
- `permissions`: subset of `read_project`, `write_target`, `run_command`, `network`, `read_skills`.
- `entry` (optional): relative path inside the plugin directory to an existing file. Absolute paths and `..` traversal are rejected.

The Settings page scans a directory and reports valid manifests, parse errors and validation errors. A future execution host must add sandboxing, resource limits and explicit approval before any plugin entry is run.
