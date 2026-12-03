# Refresh policies

`HeaderToken` has a fifth, defaulted generic — `HeaderToken<X, Y, R, Z, M = AutoRefresh>` — that selects how the extractor treats the session row and the JWT's own expiry. You never need to spell `M`; use one of the two aliases from `saps::auth::token::header_token`:

| | `RefreshToken<X, Y, R, Z>` (= `HeaderToken<X, Y, R, Z>`) | `NonRefreshToken<X, Y, R, Z>` |
|---|---|---|
| Policy marker | `AutoRefresh` (default) | `NoRefresh` |
| DB call per request | `saps.ping` | `get_auth_session` (read-only) |
| Bumps `last_interacted` | yes | no |
| Idle sessions deleted by the extractor | yes, after 10 minutes | no |
| Rotates the session UUID | yes, after 5 minutes | never |
| Emits a refreshed `Set-Cookie` | yes, via the [middleware](middleware.md#middleware) | never |
| Enforces the JWT's `time_expire` | no | yes |
| Expired JWT | still accepted (session ping decides) | `403 Forbidden` |

`RefreshToken` is the classic cookie-session behaviour: the server keeps the session alive for as long as the client keeps talking to it. `NonRefreshToken` is the OAuth-style behaviour: the access token is valid for exactly `TOKEN_EXPIRE_MINS` and then stops working, and it is the client's job to obtain a new one (typically via a refresh-token endpoint you write).

```rust
use saps::auth::token::header_token::{HeaderToken, NonRefreshToken, RefreshToken};
use saps::auth::token::checks::NoRoleCheck;

// Classic behaviour — these two are the same type.
async fn dashboard<X, R, Z>(token: HeaderToken<X, NoRoleCheck, R, Z>) { /* … */ }
async fn dashboard_alias<X, R, Z>(token: RefreshToken<X, NoRoleCheck, R, Z>) { /* … */ }

// OAuth-style: no rotation, expired JWT is a 403.
async fn api_endpoint<X, R, Z>(token: NonRefreshToken<X, NoRoleCheck, R, Z>) { /* … */ }
```

Status codes are the same in both modes except for expiry:

| Failure | `RefreshToken` | `NonRefreshToken` |
|---|---|---|
| No JWT in any supported location | 401 | 401 |
| Bad signature / undecodable JWT | 401 | 401 |
| JWT past `time_expire` | not checked | **403** |
| Session missing (or idle-deleted) | 401 | 401 |
| Role check fails | 401 | 401 |

Two things to keep in mind with `NonRefreshToken`:

- The extractor never calls `saps.ping`, so it never deletes idle sessions. A `NonRefreshToken` session's lifetime is bounded by the JWT's `TOKEN_EXPIRE_MINS`, not by inactivity — clean up rows yourself (e.g. on logout, or a background task) if you need them gone.
- The read-only lookup matches on the current `id` only. `saps.ping` honours a rotated session's `old_id` for a 10-second grace window; `get_auth_session` does not. Don't point a `RefreshToken` and a `NonRefreshToken` at the same session unless the client reliably adopts the refreshed cookie.
