# Embedding and serving a frontend

Saps embeds your frontend build folder into the binary at compile time and mounts it onto your axum router with a single macro call. The folder is walked at compile time via `rust-embed`, so the resulting binary serves the frontend without ever touching the filesystem at runtime — one self-contained executable that hosts both your API and your SPA.

```rust
use saps::axum::{Router, response::IntoResponse, routing::get};
use saps::config::EnvConfig;
use saps::mount_frontend;

async fn ping() -> impl IntoResponse { "pong" }

#[tokio::main]
async fn main() {
    // Mount API routes BEFORE mount_frontend! — they win against the SPA fallback.
    let app = Router::new().route("/api/v1/ping", get(ping));
    let app = api::networking::users::users_factory::<EnvConfig>(app);

    // Args: (folder relative to your crate's Cargo.toml, the Router binding to
    // extend in place, max-age in seconds for cached static assets).
    mount_frontend!("frontend/web/public", app, 604800);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    saps::axum::serve(listener, app).await.unwrap();
}
```

> [!IMPORTANT]
> Prefix every backend endpoint with `/api/`. The macro registers an axum fallback that catches every unmatched `GET` and serves it as either an embedded asset or the SPA shell — without the prefix convention, a typo in an API URL would silently return `index.html` with `200 OK` and `Content-Type: text/html`, and your client would parse HTML where it expected JSON. The fallback hard-rejects `/api/...` with a `404` so the mistake surfaces immediately, but it can only do that if your real API routes follow that prefix.

The third macro argument is a `max-age` in seconds. The caching rules the macro applies are:

- `index.html` is always `Cache-Control: no-cache` (it references hashed asset filenames that change every build, so caching it would freeze users on the previous deploy).
- Every other asset is `Cache-Control: public, max-age=<cache_seconds>`.

So the `604800` (7 days) above caches the hashed bundle assets aggressively while always fetching fresh `index.html`, meaning deploys take effect for users on their next pageload.

For the full routing decision tree (SPA fallback rules, `.wasm` MIME handling, file-shaped 404s for stale hashed assets), see the [`saps-frontend-macro` crate README](https://github.com/kiokoio/sap/blob/main/macros/frontend/README.md).
