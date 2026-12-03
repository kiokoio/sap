# Logout

Logout is a thin handler: delete the session row and clear the auth cookie. Any logged-in role should be able to log out, so the route uses `NoRoleCheck`. `token.delete_auth_session()` wraps the DAL delete, and `AuthTokenCookie::from("").wipe_from_cookies()` produces the `Set-Cookie` headers that tell the browser to drop `saps-token` (the wrapped value is ignored — `wipe_from_cookies` only emits the clearing cookie):

```rust
use axum::{http::StatusCode, response::IntoResponse};
use saps::{
    auth::token::{cookies::AuthTokenCookie, header_token::HeaderToken},
    config::GetConfigVariable,
    dal::connections::YieldPostGresPool,
    errors::saps::SapsError,
};
// `UserRoleCheck` and `NoRoleCheck` come from the construct_checks!
// invocation in the Role checks section above.

pub async fn logout<X, Z>(
    token: HeaderToken<X, NoRoleCheck, UserRoleCheck, Z>,
) -> Result<impl IntoResponse, SapsError>
where
    X: GetConfigVariable,
    Z: YieldPostGresPool,
{
    token.delete_auth_session().await?;
    let headers = AuthTokenCookie::from("").wipe_from_cookies()?;
    Ok((StatusCode::OK, headers))
}
```

The DB row deletion alone doesn't tell the client anything — the clearing cookie is what makes the browser stop sending `saps-token` on subsequent requests. `wipe_from_cookies` emits a `Set-Cookie: saps-token=; Max-Age=0; …` header with the same `HttpOnly`/`Path` attributes saps uses on login, so the browser actually evicts the cookie.

A `db_test` is most realistic if it logs in to get a real cookie and then sends that cookie to `/logout` — this exercises the full round-trip the way a browser would. It also covers the unauthenticated path where no cookie is sent and the extractor rejects with 401 before the handler body runs:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    // The `login` handler from the previous section.
    use crate::login;
    use axum::{
        Router,
        body::Body,
        http::{Request, StatusCode, header},
        routing::post,
    };
    use base64::{Engine, engine::general_purpose};
    use saps::{
        auth::dal::tx_definitions::GetAllAuthSessions,
        constants::AUTH_TOKEN_COOKIE_KEY,
        dal::connections::{AuthPostGresDescriptor, YieldPostGresPool},
        db_test, define_static_config,
    };
    use saps::sqlx::{Pool, Postgres};
    use tower::ServiceExt;

    define_static_config!(
        TestConfig,
        "TOKEN_EXPIRE_MINS" => "30",
        "SECRET_KEY" => "test-secret"
    );

    /// Strip everything after the first `;` so we can put the cookie on a
    /// follow-up request — `Cookie` headers want just `name=value` pairs,
    /// not the attribute soup browsers receive in `Set-Cookie`.
    fn cookie_kv_only(set_cookie: &str) -> String {
        set_cookie.split(';').next().unwrap_or(set_cookie).trim().to_string()
    }

    fn login_request() -> Request<Body> {
        let creds = general_purpose::STANDARD.encode("alice@example.com:hunter2");
        let body = serde_json::to_vec(&LoginBody { role: UserRoleCheck::Customer })
            .expect("serialize login body");
        Request::builder()
            .method("POST")
            .uri("/login")
            .header(header::AUTHORIZATION, format!("Basic {creds}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .expect("build login request")
    }

    #[db_test]
    async fn test_logout_clears_cookie_and_deletes_session<TestDbHandle: YieldPostGresPool>(
        _pool: &Pool<Postgres>,
    ) {
        // Mount login + logout on the same router so we can chain them.
        let app = Router::new()
            .route("/login", post(login::<TestConfig, TestDbHandle>))
            .route("/logout", post(logout::<TestConfig, TestDbHandle>));

        // 1. Log in and capture the cookie that login set.
        let login_resp = app.clone()
            .oneshot(login_request())
            .await
            .expect("login");
        assert_eq!(login_resp.status(), StatusCode::OK);
        let set_cookie = login_resp
            .headers()
            .get(header::SET_COOKIE)
            .expect("login set-cookie")
            .to_str()
            .expect("utf-8")
            .to_string();
        let cookie = cookie_kv_only(&set_cookie);

        // Sanity: login created exactly one auth_session row.
        let sessions =
            AuthPostGresDescriptor::<TestDbHandle>::get_all_auth_sessions::<UserRoleCheck>()
                .await
                .expect("get all sessions");
        assert_eq!(sessions.len(), 1);

        // 2. Send the cookie to /logout.
        let logout_req = Request::builder()
            .method("POST")
            .uri("/logout")
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .expect("build logout request");

        let logout_resp = app.oneshot(logout_req).await.expect("logout");

        // 3. 200, Set-Cookie clears the auth cookie, and the session row is gone.
        assert_eq!(logout_resp.status(), StatusCode::OK);
        let cleared = logout_resp
            .headers()
            .get(header::SET_COOKIE)
            .expect("logout set-cookie")
            .to_str()
            .expect("utf-8");
        assert!(cleared.contains(&format!("{AUTH_TOKEN_COOKIE_KEY}=")));
        assert!(cleared.contains("Max-Age=0"));

        let sessions =
            AuthPostGresDescriptor::<TestDbHandle>::get_all_auth_sessions::<UserRoleCheck>()
                .await
                .expect("get all sessions");
        assert!(sessions.is_empty(), "session should be deleted after logout");
    }

    #[db_test]
    async fn test_logout_without_cookie_is_unauthorized<TestDbHandle: YieldPostGresPool>(
        _pool: &Pool<Postgres>,
    ) {
        let app = Router::new().route("/logout", post(logout::<TestConfig, TestDbHandle>));

        let request = Request::builder()
            .method("POST")
            .uri("/logout")
            .body(Body::empty())
            .expect("build request");

        let response = app.oneshot(request).await.expect("send");
        // The extractor can't find a JWT in cookies/headers and rejects with 401.
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
}
```

Note the `cookie_kv_only` helper: `Set-Cookie` headers in responses include attributes like `HttpOnly; Path=/; Max-Age=…`, but the `Cookie` header on a subsequent request only wants `name=value` pairs. Stripping at the first `;` gives you exactly what the browser would echo back.
