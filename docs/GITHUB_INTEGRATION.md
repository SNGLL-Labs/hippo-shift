# GitHub integration

Hippo Shift connects to GitHub with the **OAuth Device Flow**. No password or client secret is stored.

## OAuth App

1. GitHub → Settings → Developer settings → OAuth Apps → New OAuth App.
2. Enable **Device flow** for the app.
3. Copy the **Client ID** (public). There is no client secret to configure.
4. In Hippo Shift open Settings → GitHub Account and paste the Client ID.
5. Optionally set the release `owner` and `repository` used by Updates.

## Scopes

| Setting | Scopes |
|---|---|
| Default | `read:user public_repo` |
| Private repositories enabled | `read:user repo` |

`repo` grants broad private-repository access; keep the option off unless needed. The granted scopes are shown on the GitHub page.

## Flow

1. `GitHub → Connect GitHub` calls `github_connect_start`.
2. The app opens `https://github.com/login/device` and shows the user code.
3. It polls `github_connect_poll` at the interval returned by GitHub.
4. On success the token is written to the OS keychain under service `hipposhift`, account = login; SQLite stores only `token_ref` and public metadata.
5. Disconnect deletes the keychain entry and cached repositories.

## Repositories and cloning

- `github_repositories_sync` paginates `/user/repos` (owner, collaborator, organization member) and caches public/private repositories the token can access.
- Cloning uses `git clone --progress`; for private HTTPS repositories the token is passed to the child process through git's `http.extraheader` environment configuration, never in the URL or argv.
- Cloned projects are registered in the Project Library and an `original` location is recorded.

## API usage

Read-only release and PR calls may use the anonymous client. Account, repository, review and PR-creation calls require the stored token. Errors preserve GitHub's message; 401 means reconnect, 403/429 with a rate-limit message is surfaced to the user.

## Security

- Tokens never appear in SQLite, logs, audit entries or command arguments.
- Scopes are minimal by default.
- Disconnecting removes the secret before deleting the database record.
