# Testing

`#[db_test]` gives you an isolated postgres DB per test. Insert an `AuthSession` directly, build a JWT for it, and fire a request. The extractor will load the session row, populate the token's meta, and your handler runs against real data:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Router,
        body::Body,
        http::{HeaderValue, Request, StatusCode},
        routing::post,
    };
    use saps::{
        auth::dal::model::AuthSession,
        auth::dal::tx_definitions::CreateAuthSession,
        auth::token::{
            checks::{NoRoleCheck, construct_checks},
            header_token::HeaderToken,
        },
        dal::connections::{AuthPostGresDescriptor, YieldPostGresPool},
        db_test, define_static_config,
    };
    use saps::sqlx::{Pool, Postgres};
    use tower::ServiceExt;

    construct_checks!(
        enum TestRole {
            Customer,
        }
    );

    define_static_config!(
        TestConfig,
        "TOKEN_EXPIRE_MINS" => "20",
        "SECRET_KEY" => "test-secret"
    );

    #[db_test]
    async fn test_validate_session_ok<TestDbHandle: YieldPostGresPool>(pool: &Pool<Postgres>) {
        // 1. Insert a session with the meta our handler will read.
        let session = AuthSession::new(TestRole::Customer)
            .with_meta(serde_json::json!({"user_id": 1, "project_id": 42}));
        let created = AuthPostGresDescriptor::<TestDbHandle>::create_auth_session(session)
            .await
            .expect("create session");

        // 2. Build a JWT whose unique_id matches the session row.
        let token = HeaderToken::<TestConfig, NoRoleCheck, TestRole, TestDbHandle>
            ::new::<TestRole>()
            .expect("new token")
            .set_uuid(&created.id);
        let jwt = token.encode().expect("encode jwt");

        // 3. Mount the handler and fire a request with the JWT in the cookie.
        let app = Router::new().route(
            "/validate",
            post(validate_session::<TestConfig, TestDbHandle, TestRole>),
        );

        let request = Request::builder()
            .method("POST")
            .uri("/validate")
            .header(
                "Cookie",
                HeaderValue::from_str(&format!("saps-token={jwt}"))
                    .expect("cookie header"),
            )
            .body(Body::empty())
            .expect("build request");

        let response = app.oneshot(request).await.expect("send");
        assert_eq!(response.status(), StatusCode::OK);
    }
}
```

`define_static_config!` is enough for testing because the extractor only needs `TOKEN_EXPIRE_MINS` and `SECRET_KEY`. Use `define_env_config!` (see [Config Variables](../config-variables.md)) in production.
