# Mounting views to server

When mounting to a server it's advised to use a factory pattern like the following code:

```rust
pub mod create;

use saps::axum::{Router, routing::{get, post, delete as delete_method}};
use saps::config::GetConfigVariable;
use saps::dal::connections::{
    LivePostGresPool, SqlxPostGresDescriptor,
};

/// Attaches all user-related views to the router.
pub fn users_factory(app: Router) -> Router {
    app.route(
        "/api/v1/users",
        post(
            create::create_user_handler::<SqlxPostGresDescriptor<LivePostGresPool>>,
        ),
    )
}
```

Here we can see that the `SqlxPostGresDescriptor` takes in the `LivePostGresPool`. This is a oncelocked live postgres connection pool that requires the two environment variables below:

- `"DATABASE_URL"`: The URL connection string to the database
- `"DB_MAX_CONNECTIONS"`: The maximum number of connections that the connection pool has
