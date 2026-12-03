# Role checks

The second generic on `HeaderToken<X, Y, R, Z>` is the role-check strategy (a fifth, defaulted generic selects the [refresh policy](refresh-policies.md) and can be ignored here). Saps doesn't ship a fixed set of checks — you generate your own role enum and any number of check structs in one go with `construct_checks!`:

```rust
use saps::construct_checks;

construct_checks!(
    enum UserRoleCheck {
        SuperAdmin,
        Admin,
        Customer,
        Unreachable,
    }
    SuperAdminRoleCheck      => SuperAdmin,
    AdminRoleCheck           => SuperAdmin | Admin,
    CustomerRoleCheck        => SuperAdmin | Admin | Customer,
    NoRoleCheck              => SuperAdmin | Admin | Customer,
    ExactSuperAdminRoleCheck => SuperAdmin,
    ExactAdminRoleCheck      => Admin,
    ExactCustomerRoleCheck   => Customer
);
```

The macro emits the `UserRoleCheck` enum (with `Display`, `TryFrom<String>`, and the `UserRole` impls saps needs) plus one unit struct per `Foo => …` line. Each check struct implements `CheckUserRole` and accepts only the listed variants — so `SuperAdminRoleCheck` accepts just `SuperAdmin`, `AdminRoleCheck` accepts `SuperAdmin` or `Admin`, the `Exact*` checks each accept exactly one variant, and `NoRoleCheck` accepts everything.

The check fires in step 4 of the auth lifecycle, after the JWT decodes and the session row is loaded. A failed check rejects the request with `401 Unauthorized` before your handler body ever runs, so handlers that pin a specific role can safely ignore the token entirely:

```rust
use axum::{Json, http::StatusCode, response::IntoResponse};
use saps::{
    auth::token::header_token::HeaderToken,
    config::GetConfigVariable,
    dal::connections::YieldPostGresPool,
    errors::saps::SapsError,
};
// `UserRoleCheck` and `SuperAdminRoleCheck` come from the construct_checks!
// invocation above (typically re-exported from a kernel module in your crate).

#[derive(serde::Deserialize)]
pub struct DepartmentEmailLinkRequest {
    pub email_id: i32,
    pub department_id: i32,
}

pub async fn link_department_to_email<X, Z>(
    _token: HeaderToken<X, SuperAdminRoleCheck, UserRoleCheck, Z>,
    Json(payload): Json<DepartmentEmailLinkRequest>,
) -> Result<impl IntoResponse, SapsError>
where
    X: GetConfigVariable + Send + Sync,
    Z: YieldPostGresPool + Send + Sync,
{
    // Call your own DAL traits to actually create the link. Omitted here
    // because they're application-specific.
    let _ = (payload.email_id, payload.department_id);
    Ok(StatusCode::CREATED)
}
```

The handler ignores `_token` — its only job is to gate access. A non-`SuperAdmin` request never reaches this body.

For a `db_test`, seed an `AuthSession` whose role matches the check, mint a `HeaderToken`, and `set_uuid` it to the seeded session's id. A small helper keeps the success and forbidden paths symmetric:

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
        auth::dal::{model::AuthSession, tx_definitions::CreateAuthSession},
        auth::token::header_token::HeaderToken,
        dal::connections::{AuthPostGresDescriptor, YieldPostGresPool},
        db_test, define_static_config,
    };
    use saps::sqlx::{Pool, Postgres, types::Uuid};
    use tower::ServiceExt;

    define_static_config!(
        TestConfig,
        "TOKEN_EXPIRE_MINS" => "20",
        "SECRET_KEY" => "test-secret"
    );

    /// Persist an `AuthSession` with the supplied role and return its UUID.
    /// Tests mint a `HeaderToken`, `set_uuid` it to this id, encode it, and
    /// the extractor's `saps.ping` lands on this row — so the role check
    /// runs against the role we seeded.
    async fn seed_session_with_role<Y: YieldPostGresPool>(role: UserRoleCheck) -> Uuid {
        let session = AuthSession::new(role);
        let id = session.id;
        AuthPostGresDescriptor::<Y>::create_auth_session::<UserRoleCheck>(session)
            .await
            .expect("create auth session");
        id
    }

    /// Fire a request through the router using a JWT minted for `role`.
    async fn fire_request<TestDbHandle: YieldPostGresPool>(role: UserRoleCheck) -> StatusCode {
        let session_id = seed_session_with_role::<TestDbHandle>(role).await;

        let jwt = HeaderToken::<TestConfig, SuperAdminRoleCheck, UserRoleCheck, TestDbHandle>
            ::new::<UserRoleCheck>()
            .expect("construct token")
            .set_uuid(&session_id)
            .encode()
            .expect("encode jwt");

        let app = Router::new().route(
            "/link",
            post(link_department_to_email::<TestConfig, TestDbHandle>),
        );

        let request = Request::builder()
            .method("POST")
            .uri("/link")
            .header(
                "Cookie",
                HeaderValue::from_str(&format!("saps-token={jwt}"))
                    .expect("cookie header"),
            )
            .header("Content-Type", "application/json")
            .body(Body::from(r#"{"email_id":1,"department_id":1}"#))
            .expect("build request");

        app.oneshot(request).await.expect("send").status()
    }

    #[db_test]
    async fn test_link_department_to_email_ok<TestDbHandle: YieldPostGresPool>(
        _pool: &Pool<Postgres>,
    ) {
        // SuperAdmin satisfies SuperAdminRoleCheck — handler runs, returns 201.
        assert_eq!(
            fire_request::<TestDbHandle>(UserRoleCheck::SuperAdmin).await,
            StatusCode::CREATED,
        );
    }

    #[db_test]
    async fn test_link_department_to_email_forbidden_for_customer<TestDbHandle: YieldPostGresPool>(
        _pool: &Pool<Postgres>,
    ) {
        // Customer does not satisfy SuperAdminRoleCheck — the extractor rejects
        // with 401 before the handler body runs.
        assert_eq!(
            fire_request::<TestDbHandle>(UserRoleCheck::Customer).await,
            StatusCode::UNAUTHORIZED,
        );
    }
}
```

Note that calling the handler function directly (without going through the router) bypasses the extractor and therefore the role check — direct calls only test the body. Going through `oneshot` exercises the same path a real request takes, including the role check.
