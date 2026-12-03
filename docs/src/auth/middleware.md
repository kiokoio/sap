# Middleware and debug tracing

## Middleware

When `saps.ping` rotates the session UUID, the extractor needs to send the new `saps-token` cookie back to the client. Apply [`attach_refreshed_cookie`](https://github.com/kiokoio/sap/blob/main/saps/src/auth/middleware/mod.rs) at the router level so this happens transparently:

```rust
use axum::{Router, middleware::from_fn, routing::post};
use saps::auth::middleware::attach_refreshed_cookie;

let app = Router::new()
    .route("/api/v1/auth/validate-session", post(validate_session::<…>))
    .layer(from_fn(attach_refreshed_cookie));
```

The layer installs a slot in the request extensions, the extractor writes the new cookie into that slot when a rotation happens, and the layer attaches the `Set-Cookie` to the response after the handler returns. It's a no-op when no rotation occurred, so it's safe to apply broadly — even on routes that don't use `HeaderToken`. It is always a no-op for `NonRefreshToken`, which never rotates (see [Refresh policies](refresh-policies.md)).

## Debug tracing

The auth flow is silent by default. When something is misbehaving — users being kicked out unexpectedly, cookie rotations not reaching the client, role checks failing for the wrong reason — turn on the `auth-tracing` Cargo feature to get a `trace!`-level event at every meaningful step of `HeaderToken::from_request_parts` and `attach_refreshed_cookie`.

> [!WARNING]
> `auth-tracing` is expensive. Every authenticated request emits ~6–10 trace events, each carrying request and session fields, and the rotation/meta paths include the full session row (including the `meta` JSONB). Only enable it for debugging — never leave it on in production.

Enable it in your application's `Cargo.toml`:

```toml
[dependencies]
saps = { version = "0.3", features = ["auth-tracing"] }
```

Install a `tracing` subscriber in `main` and filter to the `saps::auth` target so you don't have to wade through unrelated logs:

```rust
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("saps::auth=trace")),
        )
        .init();

    // … axum app setup …
}
```

Or set it via the environment without code changes:

```bash
RUST_LOG="saps::auth=trace" cargo run
```

Every event from the auth flow carries `system="saps-auth"` (a constant tag for `grep` / log-aggregator filtering), `method`, and `uri`; everything past the JWT decode also carries `session_id`; rotations additionally carry `new_session_id`. A typical request that triggers a rotation looks like this:

```text
TRACE saps::auth: attach_refreshed_cookie — installing CookieSlot system="saps-auth" method=POST uri=/api/v1/me
TRACE saps::auth: from_request_parts — auth flow start system="saps-auth" method=POST uri=/api/v1/me
TRACE saps::auth: from_request_parts — JWT located system="saps-auth" method=POST uri=/api/v1/me source=cookie
TRACE saps::auth: decoded JWT system="saps-auth" session_id=8b1e… time_expire=2026-05-13T12:54:56Z
TRACE saps::auth: from_request_parts — JWT decoded, pinging session system="saps-auth" method=POST uri=/api/v1/me session_id=8b1e… time_expire=2026-05-13T12:54:56Z
TRACE saps::auth: from_request_parts — ping returned session system="saps-auth" method=POST uri=/api/v1/me session_id=8b1e… returned_session_id=4f2a… role=admin date_created=2026-05-13T12:29:11Z last_interacted=2026-05-13T12:34:55Z meta=Some(Object {"user_id": Number(42)})
TRACE saps::auth: from_request_parts — role check passed system="saps-auth" method=POST uri=/api/v1/me session_id=8b1e… role=admin
TRACE saps::auth: from_request_parts — ROTATION detected, refreshing JWT and cookie system="saps-auth" method=POST uri=/api/v1/me session_id=8b1e… new_session_id=4f2a…
TRACE saps::auth: encoding JWT system="saps-auth" session_id=4f2a… time_expire=2026-05-13T12:54:56Z
TRACE saps::auth: from_request_parts — handing refreshed cookie to CookieSlot system="saps-auth" method=POST uri=/api/v1/me session_id=4f2a…
TRACE saps::auth: from_request_parts — auth flow complete system="saps-auth" method=POST uri=/api/v1/me session_id=4f2a… rotated=true
TRACE saps::auth: attach_refreshed_cookie — attaching Set-Cookie (rotation occurred) system="saps-auth" method=POST uri=/api/v1/me cookie=saps-token=…; HttpOnly; Path=/; Max-Age=… status=200 OK
```

To pull just the auth lines out of a mixed log stream:

```bash
grep 'system="saps-auth"' app.log
```

Failure paths emit the same shape with an `error` field — `JWT decode failed`, `session not present in DB`, `role check FAILED`, `ping_auth_session DB call failed`. The rotation path also emits a loud warning when no `CookieSlot` is installed in the request extensions (`client will NOT receive new cookie`) — that's the giveaway that the [`attach_refreshed_cookie`](#middleware) layer isn't mounted on a route that needs it.
