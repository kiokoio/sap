# Auth

Saps ships with cookie-based auth sessions backed by a row in `saps.auth_sessions` and a JWT that lives in an HttpOnly `saps-token` cookie. The cycle is:

1. After a user logs in, you create an `AuthSession` row with whatever you want to remember about that session in its `meta` JSONB column (e.g. `user_id`, `user_role`, the department they're scoped to).
2. You hand the user back a JWT whose `unique_id` is the session row's UUID, set as the `saps-token` cookie.
3. On every subsequent request the `HeaderToken` extractor pulls the JWT and, depending on its [refresh policy](refresh-policies.md), either pings the session row (which extends `last_interacted` and rotates the UUID after 5 minutes) or does a read-only lookup, then attaches the full `AuthSession` to the token before your handler runs.
4. Your handler reads typed meta values directly off the token — no extra DB round-trip — and can update meta atomically via the same token.

Login and logout get their own examples later in the docs. This section assumes a session has already been created and focuses on what your handlers do with it.

## Auth lifecycle

Every request that uses a `HeaderToken` extractor goes through the following inside `from_request_parts`:

1. Extract the JWT from the `saps-token` cookie, the `token` header, or `Authorization: Bearer …` (in that order).
2. Decode and verify the HS256 signature using `SECRET_KEY`.
3. Load the session. What happens here depends on the token's [refresh policy](refresh-policies.md):
   - **`RefreshToken` / plain `HeaderToken` (default)** — call `saps.ping(10, session_id)`. This either bumps `last_interacted`, regenerates the session UUID once `date_created` is older than 5 minutes, or returns `NULL` for a session that's been idle for 10 minutes.
   - **`NonRefreshToken`** — reject with `403 Forbidden` if the JWT's `time_expire` has passed, otherwise do a read-only `get_auth_session` lookup. Nothing is written.
4. Run the role check (e.g. `AdminRoleCheck`, `NoRoleCheck`) against the session's role.
5. Stash the loaded `AuthSession` on the token and hand it to your handler.

If step 3 rotated the UUID, the [middleware](middleware.md#middleware) attaches a fresh `Set-Cookie` to the response automatically — your handler doesn't have to do anything special.
