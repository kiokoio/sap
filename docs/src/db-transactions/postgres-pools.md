# Postgres pools

## Defining your own postgres pools

You can have multiple PG pools to different databases. Below is how we can build a pool and handle:

```rust
use saps::define_pg_pool;
use saps::dal::connections::YieldPostGresPool;

define_pg_pool!(SECOND_LIVE_POOL, "DATABASE_URL_TWO", "DB_MAX_CONNECTIONS_TWO");

pub struct SecondLivePool;

impl YieldPostGresPool for SecondLivePool {

    fn yield_pool() -> &'static saps::sqlx::Pool<sqlx::Postgres> {
        &SECOND_LIVE_POOL
    }

}
```

## Pools over TLS, and passwords kept in a file

A connection string is not always enough. A database on another machine should be checked against its certificate authority, and some passwords are kept in a file because they are replaced while the program runs, a Kubernetes service account token for example. For these, `define_pg_pool!` takes a function returning the connection options in place of the env variable of the connection string, and `PgLogin` builds those options:

```rust
use saps::define_pg_pool;
use saps::dal::connect_options::PgLogin;
use saps::dal::connections::YieldPostGresPool;
use saps::sqlx::postgres::PgConnectOptions;

fn login() -> PgLogin {
    PgLogin::from_env("DATABASE_URL", "DATABASE_CA_FILE", "DATABASE_PASSWORD_FILE")
        .expect("read the database settings")
}

fn connect_options() -> PgConnectOptions {
    login().connect_options().expect("build the database connection")
}

define_pg_pool!(SECURE_POOL, connect_options = connect_options, "DB_MAX_CONNECTIONS");

pub struct SecurePool;

impl YieldPostGresPool for SecurePool {

    fn yield_pool() -> &'static saps::sqlx::Pool<sqlx::Postgres> {
        &SECURE_POOL
    }

}
```

The function is called once, when the pool is first used. The three env variables of `PgLogin::from_env` are:

- `"DATABASE_URL"`: The URL connection string to the database, which must be set
- `"DATABASE_CA_FILE"`: The path of the certificate authority's file. When it is set the connection is encrypted and the server is checked against it, name included (`verify-full`), whatever the connection string says
- `"DATABASE_PASSWORD_FILE"`: The path of a file holding the password, used in place of one written in the connection string

The last two may be left unset, and the connection string is then used as it is. A `PgLogin` can also be built by hand, with the certificate given as PEM text (`RootCert::Pem`).

The password file is read when the options are built. If the password is replaced while the program runs, read it again before work that may open a new connection:

```rust
login().refresh_password(SecurePool::yield_pool())?;
```

Connections already open are left as they are, and new ones log in with the password the file holds at that moment.

This gives us another oncelocked pool under the `SECOND_LIVE_POOL` variable that requires the two environment variables below:

- `"DATABASE_URL_TWO"`: The URL connection string to the database
- `"DB_MAX_CONNECTIONS_TWO"`: The maximum number of connections that the connection pool has
