# laravel11-blog fixture

A deliberately small Laravel 11 project used for manual checks of the analyzer, planner and conversion spike.

It is **not** a runnable application out of the box: there is no `vendor/` directory, no `artisan` entrypoint and no `phpunit.xml`. Install Laravel dependencies if you want to run the PHP tests:

```bash
composer install
cp .env.example .env
php artisan key:generate
php artisan migrate
php artisan test
```

The analyzer only needs these files:

- `composer.json` (Laravel constraint and PHP constraint)
- `routes/api.php` (three routes, one with `auth` middleware)
- `app/Models/Post.php` and `app/Models/User.php` (a `belongsTo` relation and casts)
- `app/Http/Controllers/PostController.php` (show, store, index)
- `app/Http/Requests/StorePostRequest.php` (validation rules, including one `exists` rule)
- `database/migrations/2024_01_01_000000_create_blog_posts_table.php` (typed columns)

Expected conversion spike output:

- `src/models/post.rs` with `id`, `user_id`, `title`, `body: Option<String>`, `published_at: Option<Timestamp>` and `#[belongs_to] user: BelongsTo<User>`.
- `src/models/user.rs` from the migration-less model only if you add a users migration; otherwise the model is reported for review.
- `src/http/requests/store_post_request.rs` with `required`, `max_length(255)` and a review note for `exists:users,id`.
- `src/http/handlers/post.rs` with `show` and `store` (the `index` action is reported as unsupported until pagination is implemented).
- `src/routes/api.rs` with `/posts`, `/posts/{post}` and `/posts` (POST), with `Authenticate` for the `auth` middleware.

Editor IntelliSense will report unresolved `Illuminate\...` classes until `composer install` runs; the analyzer does not need them.
