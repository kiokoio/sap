# Session meta

## Reading session meta

The `meta` column on `saps.auth_sessions` is a JSONB blob you control. Anything you put in there during login is available on the token without going back to the DB. Each accessor comes in two flavours:

- **`_local`** — synchronous, reads the cached session attached to the token (what the extractor loaded). Fast, no DB round-trip.
- **plain** — async, calls `refresh_auth_session` first so the read is up-to-the-instant. Use these when another task may have written to the session since the extractor ran.

```rust
use saps::auth::token::header_token::HeaderToken;

// Cached read — no DB call.
let user_id: i32 = token.meta_get_typed_strict_local("user_id")?;

// Fresh read — refreshes the session row from the DB first.
let user_id: i32 = token.meta_get_typed_strict("user_id").await?;

// Optional value — returns Ok(None) if the key isn't there (no error).
let project_id: Option<i32> = token.meta_get_typed_owned_local("project_id")?;

// Borrowed deserialization — &str borrows from the cached Value, no allocation.
let team: &str = token.meta_get_typed_strict_local("team")?;
```

The `_strict` variants return `SapsError` with status `NotFound` when the key is absent (or `BadRequest` when the value can't be decoded as `T`). The non-strict variants return `Result<Option<T>, SapsError>` — missing key is `Ok(None)`, decode failures are still errors. The `_owned` variants always allocate; the borrowed variants let `&str` and other zero-copy types share storage with the cached `Value`.

## Updating session meta

Every meta-mutation transaction in `tx_definitions.rs` has a wrapper on the token. Each one goes through `AuthPostGresDescriptor::<Z>` under the hood and refreshes the cached session on success, so a subsequent `_local` read sees the new value.

```rust
// Replace the whole meta blob.
token.update_auth_session_meta(serde_json::json!({"user_id": 7})).await?;

// Insert or overwrite a single key, leaving others intact.
token.upsert_auth_session_meta_key("project_id", serde_json::json!(42)).await?;

// Remove a key.
token.delete_auth_session_meta_key("project_id").await?;

// Atomic compare-and-swap. Returns true only if the swap actually happened.
let won = token.compare_and_swap_auth_session_meta(
    "nonce",
    serde_json::json!("old"),
    serde_json::json!("new"),
).await?;
```

## Enforcing uniqueness on a meta key

If you want at most one active session per user, install a partial unique index on `meta->>key` during migration:

```rust
use saps::auth::dal::model::AuthSession;
use saps::dal::connections::LivePostGresPool;

// Run after the base schema migration. Each entry in the slice creates one
// partial unique index — sessions whose meta doesn't have the key are
// excluded from the index, so unbound sessions never collide.
AuthSession::<MyRole>::run_migration::<LivePostGresPool>(&["user_id"]).await?;
```

A duplicate insert against a covered key fails with `sqlx::Error::Database` whose `is_unique_violation()` is `true`.

## Enforcing uniqueness on a meta key pair

A single-key index forces one session per `user_id` *globally*. If the same user needs an active session on more than one server (e.g. an app server and a metrics server), scope uniqueness to a pair of meta keys — typically `user_id` plus a `server_tag`:

```rust
use saps::auth::dal::model::AuthSession;
use saps::dal::connections::{LivePostGresPool, YieldPostGresPool};

// Base schema first — pass &[] if you don't also want a single-key index.
AuthSession::<MyRole>::run_migration::<LivePostGresPool>(&[]).await?;

// Composite partial unique index over (meta->>'user_id', meta->>'server_tag').
// Sessions missing either key are excluded from the index, so they never
// collide with one another.
let sql = AuthSession::<MyRole>::generate_unique_meta_key_pair_sql(
    "user_id",
    "server_tag",
);
sqlx::raw_sql(&sql)
    .execute(LivePostGresPool::yield_pool())
    .await?;
```

With this index in place, `(user_id=1, server_tag="app")` and `(user_id=1, server_tag="metrics")` can coexist, but a second `(user_id=1, server_tag="app")` insert fails with a unique violation in the same way as the single-key case.

## Looking up sessions by meta

The session UUID is the primary lookup key, but you often have a domain identifier (`user_id`, an external service id, etc.) in `meta` and want to find the session that way. Every meta-key query uses the JSONB containment operator `@>`, so a single GIN index on `meta` accelerates all of them.

```rust
use saps::auth::dal::tx_definitions::{
    GetAuthSessionByMetaKey, GetAuthSessionByMetaKeyStrict, GetAuthSessionsByMetaKey,
    GetAuthSessionsByMetaKeyPair,
};
use saps::dal::connections::{AuthPostGresDescriptor, LivePostGresPool};

// All sessions matching one meta key/value — no uniqueness assumed.
let sessions = AuthPostGresDescriptor::<LivePostGresPool>
    ::get_auth_sessions_by_meta_key::<MyRole>("user_id", serde_json::json!(42))
    .await?;

// At most one session — pair with the single-key partial unique index from
// generate_unique_meta_key_sql so this is guaranteed to be the unique row.
let session = AuthPostGresDescriptor::<LivePostGresPool>
    ::get_auth_session_by_meta_key::<MyRole>("user_id", serde_json::json!(42))
    .await?;

// Strict variant — returns sqlx::Error::RowNotFound instead of Ok(None) when
// no session matches. Useful when the caller knows the session must exist.
let session = AuthPostGresDescriptor::<LivePostGresPool>
    ::get_auth_session_by_meta_key_strict::<MyRole>("user_id", serde_json::json!(42))
    .await?;

// Composite lookup — typically used with the generate_unique_meta_key_pair_sql
// index so this returns one row, but the API is Vec because the query stays
// correct without the index.
let sessions = AuthPostGresDescriptor::<LivePostGresPool>
    ::get_auth_sessions_by_meta_key_pair::<MyRole>(
        "user_id", serde_json::json!(42),
        "server_tag", serde_json::json!("app"),
    )
    .await?;
```

Sessions whose `meta` is `NULL` or whose `meta` is missing any of the queried keys never match — `@>` is strict containment, so a row with `{"user_id": 42}` does not match a lookup for `("user_id", 42, "server_tag", "app")`.

## Upserting meta across sessions

The token-scoped wrappers in [Updating session meta](#updating-session-meta) target one row — the session the JWT is bound to. The DAL also exposes two cross-session upserts that match by `meta` content rather than by session UUID. They're useful when you want to set the same flag on every session belonging to a user, or to one specific `(user, server)` slot, without first looking each row up.

Both are a single `UPDATE` that combines a `meta @> jsonb_build_object(...)` filter with `jsonb_set(COALESCE(meta, '{}'::jsonb), ARRAY[upsert_key], upsert_value, true)` — so the match and the write are atomic, and a row with `NULL` meta is treated as `'{}'` when the upsert applies (though `NULL` rows can't pass the `@>` filter, so they're never touched in practice).

```rust
use saps::auth::dal::tx_definitions::{
    UpsertAuthSessionsMetaKeyByMeta, UpsertAuthSessionsMetaKeyByMetaKeyPair,
};
use saps::dal::connections::{AuthPostGresDescriptor, LivePostGresPool};

// Force every session for user 42 to take the "premium" flag.
let count = AuthPostGresDescriptor::<LivePostGresPool>
    ::upsert_auth_sessions_meta_key_by_meta(
        "user_id", serde_json::json!(42),
        "plan", serde_json::json!("premium"),
    )
    .await?;

// Set "level"=3 only on user 42's app-server session, leaving any
// metrics-server session for the same user untouched.
let count = AuthPostGresDescriptor::<LivePostGresPool>
    ::upsert_auth_sessions_meta_key_by_meta_key_pair(
        "user_id", serde_json::json!(42),
        "server_tag", serde_json::json!("app"),
        "level", serde_json::json!(3),
    )
    .await?;
```

If `upsert_key` is already present on a matching row the existing value is overwritten; otherwise the key is inserted. Pair these with the partial unique indexes from [Enforcing uniqueness on a meta key](#enforcing-uniqueness-on-a-meta-key) / [pair](#enforcing-uniqueness-on-a-meta-key-pair) to guarantee the return value is `0` or `1`; without an index, every session matching the filter is updated.

The upsert key may also be one of the match keys — useful for renaming a value in place. Matching `(user_id=1, server_tag="app")` and upserting `server_tag` → `"stage"` rewrites that row's `server_tag` from `"app"` to `"stage"`; Postgres evaluates the `WHERE` on the pre-update snapshot, so sibling rows that happen to share the old `server_tag` value aren't dragged along. Note that if a composite unique index is installed, an in-place rename that collides with an existing pair fails with a unique violation just like an insert would.

The same pair-scoped upsert is also exposed on the token as `upsert_auth_sessions_meta_key_by_meta_key_pair(match_key1, match_value1, match_key2, match_value2, upsert_key, upsert_value)`. Unlike the other `*_meta_*` token wrappers, it takes `&self` (not `&mut self`) and does **not** refresh the cached session — the DAL returns a row count, not the post-update rows. If the call may have touched this token's own session and you need the new value locally, follow it with `token.refresh_auth_session().await?` or read through one of the non-`_local` `meta_get*` methods.

## Deleting sessions by meta

Useful for logging a user out everywhere (single key) or out of one specific server (pair). Both return the number of rows removed.

```rust
use saps::auth::dal::tx_definitions::{
    DeleteAuthSessionsByMetaKey, DeleteAuthSessionsByMetaKeyPair,
};
use saps::dal::connections::{AuthPostGresDescriptor, LivePostGresPool};

// Force-logout: drop every session for this user, regardless of server.
let removed = AuthPostGresDescriptor::<LivePostGresPool>
    ::delete_auth_sessions_by_meta_key("user_id", serde_json::json!(42))
    .await?;

// Logout from one server only — leaves the user's other server sessions in place.
let removed = AuthPostGresDescriptor::<LivePostGresPool>
    ::delete_auth_sessions_by_meta_key_pair(
        "user_id", serde_json::json!(42),
        "server_tag", serde_json::json!("app"),
    )
    .await?;
```

Same containment semantics as the lookups — a row matches only when `meta` contains every key/value pair you pass, so rows missing one of the keys (or with a different value for one of them) are left untouched.
