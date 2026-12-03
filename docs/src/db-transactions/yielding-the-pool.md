# Yielding the DB Pool

The simplest way of handling a DB connection is just yielding the postgres pool. This is a trait that can be utilised as a stateless generic parameter as seen below:

> [!WARNING]
> For the `#[db_test]` to run you need a postgres DB running separately with the following connection params:
>
> ```
> postgres://username:password@localhost:5434/main_db
> ```
>
> Each test will create a unique DB within that postgres instance so each test is isolated and threadsafe but for now it's just the easiest and quickest way. It works well for CI too. I will work on a nicer, smoother way of handling the postgres instance in the background in the future.

```rust
use saps::dal::connections::{SqlxPostGresDescriptor, YieldPostGresPool, LivePostGresPool};
use saps::auth::dal::run_script::run_sql_script;
use saps::errors::saps::SapsError;
use saps::sqlx::{Pool, Postgres};

// Declare the function with generics
pub async fn prep<X: YieldPostGresPool>() -> Result<(), SapsError> {
    run_sql_script(X::yield_pool(), "./path/to/setup.sql")
            .await 
}

// Declare the function accepting a direct pool
pub async fn prep_with_pool(pool: &Pool<Postgres>) -> Result<(), SapsError> {
    run_sql_script(pool, "./path/to/setup.sql")
            .await 
}

#[cfg(test)]
mod tests {

    use super::*;
    use saps::db_test;

    #[db_test]
    async fn test_prep<TestDbHandle: YieldPostGresPool>(pool: &Pool<Postgres>) {
        // The TestDbHandle yields the pool specifically for an isolated postgres DB
        let outcome = prep::<TestDbHandle>().await;
    }

    #[db_test]
    async fn test_prep_with_pool<TestDbHandle: YieldPostGresPool>(pool: &Pool<Postgres>) {
        // A reference to the DB pool for the isolated DB for the test is also provided as pool
        let outcome = prep_with_pool(pool).await;
    }

}
```
