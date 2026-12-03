# Login

Login is the one handler that *creates* the session — every other handler in this section reads it. The flow is the same regardless of how you check the user's identity (password, OAuth, magic link…): once you've decided who they are, build an `AuthSession` with whatever meta your handlers will need, mint a JWT whose `unique_id` matches the session's UUID, persist the session, and return both a `Set-Cookie` and the encoded token in the body.

```rust
use axum::{
    Json,
    body::{self, Body},
    http::{Request, StatusCode},
    response::IntoResponse,
};
use saps::{
    auth::{
        dal::{model::AuthSession, tx_definitions::CreateAuthSession},
        token::{cookies::AuthTokenCookie, header_token::HeaderToken},
        utils::extract_credentials::extract_credentials,
    },
    config::GetConfigVariable,
    dal::connections::{AuthPostGresDescriptor, YieldPostGresPool},
    errors::saps::SapsError,
};
// `UserRoleCheck` and `NoRoleCheck` come from the construct_checks!
// invocation in the Role checks section above.

#[derive(serde::Deserialize)]
pub struct LoginBody {
    pub role: UserRoleCheck,
}

#[derive(serde::Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub role: UserRoleCheck,
}

pub async fn login<X, Z>(mut req: Request<Body>) -> Result<impl IntoResponse, SapsError>
where
    X: GetConfigVariable,
    Z: YieldPostGresPool,
{
    // 1. Pull `email`/`password` from the `Authorization: Basic …` header.
    let credentials = extract_credentials(&req)?;

    // 2. Read the requested role from the JSON body.
    let raw_body = std::mem::take(req.body_mut());
    let bytes = body::to_bytes(raw_body, usize::MAX)
        .await
        .map_err(|e| SapsError::bad_request(e.to_string()))?;
    let parsed: LoginBody =
        serde_json::from_slice(&bytes).map_err(|e| SapsError::bad_request(e.to_string()))?;

    // 3. Do specific app checks here — look up the user by email, verify the
    //    password hash, decide whether the user is allowed to assume the
    //    requested role, etc. Omitted because it's all application-specific.
    let _ = credentials;
    let user_id: i32 = 1;

    // 4. Build the auth_session row with whatever meta your handlers will
    //    read off the token later.
    let user_role = parsed.role;
    let meta = serde_json::json!({
        "user_id": user_id,
        "user_role": user_role,
    });
    let auth_session = AuthSession::new(user_role).with_meta(meta);

    // 5. Mint a JWT whose unique_id matches the auth_session's UUID. The
    //    extractor pings into this row on every subsequent request.
    let token = HeaderToken::<X, NoRoleCheck, UserRoleCheck, Z>::new::<UserRoleCheck>()?
        .set_uuid(&auth_session.id);

    // 6. Persist the session.
    AuthPostGresDescriptor::<Z>::create_auth_session::<UserRoleCheck>(auth_session).await?;

    // 7. Encode the token and turn it into a Set-Cookie header.
    let encoded = token.encode()?;
    let headers = AuthTokenCookie::from(&encoded).generate_header()?;

    Ok((
        StatusCode::OK,
        headers,
        Json(LoginResponse { token: encoded, role: user_role }),
    ))
}
```

Steps 4–7 are the saps-specific bit; everything before is just authentication. Build the session, mint a token bound to its UUID, persist the row, and ship both cookie + token. The token in the body lets non-browser clients (mobile apps, CLIs) read it; the cookie is for browsers.

A `db_test` fires the real route through `oneshot`, decodes the response JWT, and asserts the auth_session row exists in the DB with the right role and meta:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Router,
        body::Body,
        http::{Request, StatusCode, header},
        routing::post,
    };
    use base64::{Engine, engine::general_purpose};
    use saps::{
        auth::dal::tx_definitions::GetAuthSessionStrict,
        auth::token::header_token::HeaderToken,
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

    fn login_request(email: &str, password: &str, role: UserRoleCheck) -> Request<Body> {
        let creds = general_purpose::STANDARD.encode(format!("{email}:{password}"));
        let body = serde_json::to_vec(&LoginBody { role })
            .expect("serialize login body");
        Request::builder()
            .method("POST")
            .uri("/login")
            .header(header::AUTHORIZATION, format!("Basic {creds}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .expect("build request")
    }

    #[db_test]
    async fn test_login_creates_session<TestDbHandle: YieldPostGresPool>(
        _pool: &Pool<Postgres>,
    ) {
        let app = Router::new().route(
            "/login",
            post(login::<TestConfig, TestDbHandle>),
        );

        let response = app
            .oneshot(login_request("alice@example.com", "hunter2", UserRoleCheck::Customer))
            .await
            .expect("send");

        assert_eq!(response.status(), StatusCode::OK);

        // Set-Cookie carries the saps-token for browsers.
        let cookie = response
            .headers()
            .get(header::SET_COOKIE)
            .expect("login should set the auth cookie")
            .to_str()
            .expect("utf-8")
            .to_string();
        assert!(cookie.contains("saps-token="));

        // Body carries the same JWT for non-browser clients.
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("read body");
        let login: LoginResponse = serde_json::from_slice(&bytes).expect("decode response");
        assert_eq!(login.role, UserRoleCheck::Customer);

        // The response JWT decodes back to a token whose unique_id keys into
        // the auth_session row login just wrote.
        let decoded = HeaderToken::<TestConfig, NoRoleCheck, UserRoleCheck, TestDbHandle>
            ::decode(&login.token)
            .expect("decode response token");

        let session = AuthPostGresDescriptor::<TestDbHandle>
            ::get_auth_session_strict::<UserRoleCheck>(&decoded.unique_id)
            .await
            .expect("session should exist");

        assert_eq!(session.role, UserRoleCheck::Customer);
        let meta_user_id: i32 = session
            .meta_get_typed_strict("user_id")
            .expect("user_id present in meta");
        assert_eq!(meta_user_id, 1);
    }
}
```

Hitting `/login` twice for the same user creates two separate `auth_session` rows — saps doesn't dedupe by user, since the session UUID is what the JWT is bound to. If you want at most one active session per user, install a partial unique index on `meta->>'user_id'` (see [Enforcing uniqueness on a meta key](session-meta.md#enforcing-uniqueness-on-a-meta-key)) — the second insert will fail with a unique-violation.
