# Flutter / Dart API compatibility

The Compatibility page reads Flutter client code and maps HTTP call sites to the Laravel routes stored by the project analysis. If a generated Rust target is supplied, it also shows whether the generated `src/routes` contract contains the matching method/path.

## How to use it

1. Select the Laravel project in the top bar and run its analysis.
2. Open **API Compatibility**.
3. Choose the Flutter project folder that contains `pubspec.yaml` and `lib/`.
4. Optionally choose the generated Laravel for Rust target; its `src/routes` files are read for the Rust column.
5. Select **Scan calls**.

Nothing in the Flutter project is modified.

## What is detected

- `http.get`, `http.post`, `http.put`, `http.patch`, `http.delete`.
- Dio-style `dio.get`, `client.post`, and similar receivers.
- `http.Request('METHOD', Uri.parse(...))`.
- String literals, full URLs and base URL constants such as `baseUrl`, `apiBaseUrl` and `API_URL`.
- Dart interpolation (`$id`, `${post.id}`) becomes a path parameter.
- Class names are reported as the service.
- `Authorization` / bearer / access-token markers and refresh-token flows are reported as review evidence.

## Mapping rules

- `GET /api/posts` maps to Laravel `GET /posts` and Rust `GET /posts`; `/api` is normalized.
- Concrete segments and `{param}` segments match by position, so `/posts/42` maps to `/posts/{post}`.
- Laravel and Rust matches are shown separately. A call can be mapped to Laravel but missing in Rust.
- Duplicate calls are kept; unmatched calls are listed, never silently dropped.

## Generated contract test

The page produces a copyable Dart smoke test:

- One test per distinct mapped method/path.
- `API_BASE_URL` defaults to `http://127.0.0.1:8000`.
- A response other than 404 proves the route exists.
- Parameterized paths are marked `skip` until a fixture supplies a value.

Payload assertions, authentication fixtures and mutation cleanup are not generated automatically.

## Limits

- The scanner is structural, not a Dart type checker.
- Bodies and headers are not interpreted; they are evidence for review.
- It does not rewrite Flutter repositories or refresh logic.
- A future `tree-sitter-dart` parser can replace the regular-expression extractor without changing the mapping and UI contract.
