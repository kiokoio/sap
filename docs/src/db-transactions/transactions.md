# DB Transactions

Saps also supports individual DB transactions if you want to mock them in unit tests. However, this is done by the db transaction macro defining an individual trait per transaction. This will slow down your compilation times but you will get more fine grained control over individual db transactions and mocking them. I personally use db transactions in production and I'm happy with my compilation times.

We can define DB transactions with the following code:

```rust
use saps::define_dal_transactions;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct User {
    pub id: uuid::Uuid,
    pub username: String,
    pub email: String,
    pub password_hash: String,
}

define_dal_transactions!(
    CreateUser => create_user(username: String, email: String, password_hash: String) -> User,
    GetUserByEmail => get_user_by_email(email: String) -> Option<User>,
    GetUserById => get_user_by_id(user_id: uuid::Uuid) -> Option<User>,
    DeleteUser => delete_user(user_id: uuid::Uuid) -> bool
);
```

We can then implement these transactions to a db descriptor with the code below:

```rust
use saps::dal::connections::SqlxPostGresDescriptor;
use saps::db_transaction;
use super::tx_definitions::CreateUser;

#[db_transaction(SqlxPostGresDescriptor, CreateUser)]
async fn create_user(username: String, email: String, password_hash: String) -> User {
    // The T is an internal yield postgres pool inside the SqlxPostGresDescriptor struct.
    let pool = T::yield_pool();
    let row = saps::sqlx::query_as::<_, (uuid::Uuid, String, String, String)>(
        r#"
        INSERT INTO users (username, email, password_hash)
        VALUES ($1, $2, $3)
        RETURNING id, username, email, password_hash
        "#,
    )
        .bind(&username)
        .bind(&email)
        .bind(&password_hash)
        .fetch_one(pool)
        .await?;
    Ok(User {
        id: row.0,
        username: row.1,
        email: row.2,
        password_hash: row.3,
    })
}
```

This binds the `SqlxPostGresDescriptor` to the `create_user` transaction. We can use this descriptor with the code below:

```rust
use super::tx_definitions::{CreateUser, User};


async fn create_user<X: CreateUser>(username: String, email: String, password_hash: String) -> Result<(), saps::sqlx::Error> {
    X::create_user(username, email, password_hash).await
}


#[cfg(test)]
mod tests {

    use super::*;
    use saps::db_test;
    use saps::dal::connections::SqlxPostGresDescriptor;
    use saps::dal::connections::YieldPostGresPool;

    #[db_test]
    async fn test_create_user<TestDbHandle: YieldPostGresPool>(pool: &Pool<Postgres>) {
        // Here we can see that the `SqlxPostGresDescriptor` accepts the `TestDbHandle` so connects to the
        // test db
        let outcome = create_user::<SqlxPostGresDescriptor<TestDbHandle>>(
            "maxwell".to_string(),
            "max@gmail.com".to_string(),
            "hashed-password".to_string()
        ).await;
    }

    // mock the DB
    struct MockDbHandle<T: YieldPostGresPool> {
        db_handle: PhantomData<T>,
    }

    #[db_transaction(MockDbHandle, CreateUser)]
    async fn create_user(username: String, email: String, password_hash: String) -> User {
        // check the input of the mock
        if username != "maxwell".to_string() {
            panic!("username should be 'maxwell'");
        }
        Ok(User{
            id: uuid::Uuid::new_v4(),
            username: "maxwell".to_string(),
            email: "max@gmail.com".to_string(),
            password_hash: "hashed-password".to_string()
        })
    }

    #[db_test]
    async fn test_create_user_with_mock<TestDbHandle: YieldPostGresPool>(pool: &Pool<Postgres>) {
        // Here we can see that the `MockDbHandle` is now passed into the function we're testing
        let outcome = create_user::<MockDbHandle<TestDbHandle>>(
            "maxwell".to_string(),
            "max@gmail.com".to_string(),
            "hashed-password".to_string()
        ).await;
    }

}
```
