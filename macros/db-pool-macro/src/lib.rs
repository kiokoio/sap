//! Creates a connection pool for the postgres database.
//!
//! The pool is made from one of two things:
//!
//! - a connection string held in an env variable, which is the usual case
//! - a function returning `PgConnectOptions`, for a connection a string does not
//!   describe well, such as one that checks the server against a certificate
//!   authority or reads its password from a file
extern crate proc_macro;
use proc_macro::TokenStream;
use quote::quote;
use syn::{Ident, LitStr, Path, Token, parse::Parse, parse::ParseStream, parse_macro_input};

/// The name the function returning the connection options is given under.
const CONNECT_OPTIONS_ARG: &str = "connect_options";

/// Where the pool gets the connection to the database from.
enum ConnectionSource {
    /// The string URL env variable for the DB connection
    UrlEnv(LitStr),
    /// The path of a function taking no arguments and returning `PgConnectOptions`
    OptionsFn(Path),
}

impl Parse for ConnectionSource {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        if input.peek(LitStr) {
            return Ok(ConnectionSource::UrlEnv(input.parse()?));
        }
        let arg_name: Ident = input.parse()?;
        if arg_name != CONNECT_OPTIONS_ARG {
            return Err(syn::Error::new(
                arg_name.span(),
                format!(
                    "expected the URL env variable as a string or `{CONNECT_OPTIONS_ARG} = <function>`"
                ),
            ));
        }
        input.parse::<Token![=]>()?;
        Ok(ConnectionSource::OptionsFn(input.parse()?))
    }
}

/// The input args into the database.
struct DbPoolArgs {
    /// The name of the connection pool to be referenced throughout the program
    pool_ident: Ident,
    /// Where the connection to the database comes from
    connection: ConnectionSource,
    /// The string env variable for the maximum number of connections
    max_conn_env: LitStr,
}

impl Parse for DbPoolArgs {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let pool_ident: Ident = input.parse()?;
        input.parse::<Token![,]>()?;
        let connection: ConnectionSource = input.parse()?;
        input.parse::<Token![,]>()?;
        let max_conn_env: LitStr = input.parse()?;
        Ok(DbPoolArgs {
            pool_ident,
            connection,
            max_conn_env,
        })
    }
}

/// Defines a lazily connected postgres pool as a static.
///
/// # Usage
/// With the connection string in an env variable:
/// ```ignore
/// define_pg_pool!(POOL, "DATABASE_URL", "DB_MAX_CONNECTIONS");
/// ```
/// With a function returning the connection options, which is called once, when
/// the pool is first used:
/// ```ignore
/// define_pg_pool!(POOL, connect_options = my_connect_options, "DB_MAX_CONNECTIONS");
/// ```
#[proc_macro]
pub fn define_pg_pool(input: TokenStream) -> TokenStream {
    let DbPoolArgs {
        pool_ident,
        connection,
        max_conn_env,
    } = parse_macro_input!(input as DbPoolArgs);

    let connect = match connection {
        ConnectionSource::UrlEnv(url_env) => quote! {
            let connection_string = std::env::var(#url_env).expect("Get env variable for connection string");

            pool.connect_lazy(&connection_string)
                .expect("Failed to create pool")
        },
        ConnectionSource::OptionsFn(options_fn) => quote! {
            let connect_options: saps::sqlx::postgres::PgConnectOptions = #options_fn();

            pool.connect_lazy_with(connect_options)
        },
    };

    quote! {
        pub static #pool_ident: std::sync::LazyLock<saps::sqlx::postgres::PgPool> = std::sync::LazyLock::new(|| {
            let max_connections = match std::env::var(#max_conn_env) {
                Ok(val) => val,
                Err(_) => "5".to_string()
            }.trim().parse::<u32>().map_err(|_e| {
                format!("Could not parse {} as max connections", #max_conn_env)
            }).expect("part connections");

            let pool = saps::sqlx::postgres::PgPoolOptions::new()
                .max_connections(max_connections);

            #connect
        });
    }
    .into()
}
