# Git Manager

Hippo Shift uses the local `git` binary with argv-only commands. No shell, no libgit2, no automatic remote writes.

## Source Control

- File groups: modified, added, deleted, renamed, untracked, conflicts.
- Per-file stage/unstage and diff (`git diff`, `git diff --cached`).
- Commit message editor plus AI assistance.
- Commit, Fetch, Pull (`--ff-only`), Push, discarding changes.
- Commit history with hash, author, date, message and files.

Status comes from `git status --porcelain=v2 --branch -z`; renames and conflicts are parsed explicitly.

## Branches

- Local and remote branches with current marker, upstream and last commit.
- Create and switch, rename, publish (`push -u`), merge (`--no-ff` optional) and delete.
- Switching with a dirty tree is refused. The UI can stash first; the stash is restored if the switch fails.

## Confirmations and approvals

Push, pull, merge, discard, branch deletion and file deletion create an approval whose scope is a canonical JSON object hashed by the backend. The command only runs when the approval is `approved` and the hash matches exactly. Every sensitive action is written to `audit_log`.

## Conflicts

Conflicts are listed as their own group. The app shows both diffs and can ask the configured AI model to explain the conflict; it never resolves or merges automatically.

## AI Git Assistant

Requires a provider/model assigned to the `git` purpose in AI Providers.

- Commit message (Conventional Commits).
- Explain diff, review staged changes, draft PR description, explain conflicts.
- Prompts receive a size-limited diff; output is text the user must apply. The assistant never runs Git commands.
