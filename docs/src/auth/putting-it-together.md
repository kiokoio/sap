# Putting it together

A handler that returns the caller's session meta:

```rust
use axum::{Json, http::StatusCode, response::IntoResponse};
use saps::{
    auth::token::{
        checks::{NoRoleCheck, UserRole},
        header_token::HeaderToken,
    },
    config::GetConfigVariable,
    dal::connections::YieldPostGresPool,
    errors::saps::{SapsError, SapsErrorStatus},
};

#[derive(serde::Serialize)]
struct SessionResponse {
    user_id: i32,
    project_id: Option<i32>,
}

pub async fn validate_session<X, Z, R>(
    mut token: HeaderToken<X, NoRoleCheck, R, Z>,
) -> Result<impl IntoResponse, SapsError>
where
    X: GetConfigVariable,
    Z: YieldPostGresPool,
    R: UserRole,
{
    // Required key — falls through as NotFound if missing.
    let user_id: i32 = token.meta_get_typed_strict("user_id").await?;

    // Optional key — convert NotFound into None, propagate everything else.
    let project_id: Option<i32> = match token.meta_get_typed_strict_local("project_id") {
        Ok(id) => Some(id),
        Err(err) if err.status == SapsErrorStatus::NotFound => None,
        Err(err) => return Err(err),
    };

    Ok((StatusCode::OK, Json(SessionResponse { user_id, project_id })))
}
```

Note that the first read is `meta_get_typed_strict` (async, refreshes from the DB) so we have the freshest copy on the token, and the second read is `_local` because we already refreshed for the first call — no need to round-trip again.
