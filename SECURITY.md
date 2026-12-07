# Security policy

Do not open a public issue for a vulnerability. Report it privately to the maintainers with:

- affected version or commit,
- a minimal reproduction,
- impact and required preconditions,
- whether credentials or user data were exposed.

Do not include real tokens, API keys, private keys or customer data in a report.

## Security boundaries

- Provider and GitHub secrets are stored in the OS keychain.
- Approvals bind an action to a canonical scope hash.
- Commands run as argv arrays without a shell.
- Project analysis and Flutter/plugin scans are read-only.
- Plugin manifests are validated; plugin code is not loaded by this delivery.
- Generated Rust is checked against the pinned target profile.

The static security scan in validation level 6 is high-signal policy checking, not a substitute for a security audit or penetration test.
