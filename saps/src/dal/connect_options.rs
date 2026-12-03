//! Connections to a PostgreSQL database that a connection string alone does not describe.
//!
//! # Overview
//! - A connection string is enough for most pools, and `define_pg_pool!` takes one from an
//!   env variable.
//! - Some connections need two things a string carries badly: a certificate authority to
//!   check the server against, and a password that is kept in a file because it is replaced
//!   while the program runs (a Kubernetes service account token, for example).
//! - [`PgLogin`] holds those settings and turns them into `PgConnectOptions`, which
//!   `define_pg_pool!` takes through its `connect_options = <function>` form.
//!
//! # Example
//! ```no_run
//! use saps::dal::connect_options::PgLogin;
//! use saps::define_pg_pool;
//! use saps::sqlx::postgres::PgConnectOptions;
//!
//! fn login() -> PgLogin {
//!     PgLogin::from_env("DATABASE_URL", "DATABASE_CA_FILE", "DATABASE_PASSWORD_FILE")
//!         .expect("read the database settings")
//! }
//!
//! fn connect_options() -> PgConnectOptions {
//!     login().connect_options().expect("build the database connection")
//! }
//!
//! define_pg_pool!(SECURE_POOL, connect_options = connect_options, "DB_MAX_CONNECTIONS");
//!
//! // Later, before work that may open a new connection after the password was replaced:
//! login().refresh_password(&SECURE_POOL).expect("read the password again");
//! ```
use crate::errors::saps::{SapsError, SapsResult};
use sqlx::postgres::{PgConnectOptions, PgSslMode};
use sqlx::{Pool, Postgres};
use std::env;
use std::fs;
use std::path::PathBuf;

/// The certificate authority a database server is checked against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RootCert {
    /// The certificate itself, as PEM text
    Pem(String),
    /// The file the certificate is kept in, read when a connection is made
    File(PathBuf),
}

/// How a pool logs in to a database.
///
/// # Notes
/// With a [`RootCert`] the connection is encrypted and the server is checked against it,
/// name included (`verify-full`), whatever the connection string says. A password read
/// from a file is as good as the password to anyone who reads it off the wire, so give a
/// [`RootCert`] with it whenever the database is not on the same machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PgLogin {
    /// The connection string to the database
    pub url: String,
    /// The certificate authority the server is checked against, when there is one
    pub root_cert: Option<RootCert>,
    /// The file the password is read from, in place of one written in the connection string
    pub password_file: Option<PathBuf>,
}

impl PgLogin {
    /// Reads the settings of a login from env variables.
    ///
    /// # Arguments
    /// - `url_env`: The env variable holding the connection string, which must be set
    /// - `root_cert_file_env`: The env variable holding the path of the certificate
    ///   authority's file, which may be unset or empty
    /// - `password_file_env`: The env variable holding the path of the password's file,
    ///   which may be unset or empty
    ///
    /// # Returns
    /// The login, or the error of a connection string that is not set
    pub fn from_env(
        url_env: &str,
        root_cert_file_env: &str,
        password_file_env: &str,
    ) -> SapsResult<PgLogin> {
        let url = env::var(url_env).map_err(|_| {
            SapsError::bad_request(format!("the env variable {url_env} is not set"))
        })?;
        Ok(PgLogin {
            url,
            root_cert: path_from_env(root_cert_file_env).map(RootCert::File),
            password_file: path_from_env(password_file_env),
        })
    }

    /// Builds the options a connection to the database is made with.
    ///
    /// # Notes
    /// The password file is read here, so the options hold the password the file has at
    /// this moment. Call [`PgLogin::refresh_password`] to read it again later.
    ///
    /// # Returns
    /// The connection's options, or the error of a connection string that does not parse
    /// or a file that could not be read
    pub fn connect_options(&self) -> SapsResult<PgConnectOptions> {
        // The parser's error is not passed on: it can repeat a password written in the string
        let mut options: PgConnectOptions = self
            .url
            .parse()
            .map_err(|_| SapsError::bad_request("the database connection string does not parse"))?;

        if let Some(password_file) = &self.password_file {
            let password = fs::read_to_string(password_file).map_err(|error| {
                SapsError::unknown(format!(
                    "reading the password file {}: {error}",
                    password_file.display()
                ))
            })?;
            options = options.password(password.trim_end());
        }

        match &self.root_cert {
            Some(RootCert::Pem(pem)) => {
                options = options
                    .ssl_mode(PgSslMode::VerifyFull)
                    .ssl_root_cert_from_pem(pem.clone().into_bytes());
            }
            Some(RootCert::File(file)) => {
                // sqlx reads the file when a connection is made, so one that is not there
                // is found here and not in the middle of the program's work
                fs::metadata(file).map_err(|error| {
                    SapsError::unknown(format!(
                        "reading the certificate authority {}: {error}",
                        file.display()
                    ))
                })?;
                options = options.ssl_mode(PgSslMode::VerifyFull).ssl_root_cert(file);
            }
            None => {}
        }
        Ok(options)
    }

    /// Reads the password file again, so connections the pool makes from now on log in
    /// with the password the file holds at this moment.
    ///
    /// # Notes
    /// Connections already open are left as they are. A login with no password file has
    /// nothing to read again, and the pool is not touched.
    ///
    /// # Arguments
    /// - `pool`: The pool whose new connections are to use the password
    ///
    /// # Returns
    /// `Ok(())` once new connections use the file's contents, or the error of a file that
    /// could not be read
    pub fn refresh_password(&self, pool: &Pool<Postgres>) -> SapsResult<()> {
        if self.password_file.is_some() {
            pool.set_connect_options(self.connect_options()?);
        }
        Ok(())
    }
}

/// Reads a path from an env variable.
///
/// # Arguments
/// - `name`: The env variable holding the path
///
/// # Returns
/// The path, or `None` when the variable is unset or empty
fn path_from_env(name: &str) -> Option<PathBuf> {
    env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::errors::saps::SapsErrorStatus;
    use std::io::Write;
    use tempfile::NamedTempFile;

    /// A connection string with a password written in it.
    const URL: &str = "postgres://app:in-the-url@db.internal:6543/things";

    /// Writes a file holding the given text.
    fn file_holding(text: &str) -> NamedTempFile {
        let mut file = NamedTempFile::new().expect("create a temp file");
        file.write_all(text.as_bytes())
            .expect("write the temp file");
        file
    }

    /// A login with the connection string alone.
    fn login() -> PgLogin {
        PgLogin {
            url: URL.to_owned(),
            root_cert: None,
            password_file: None,
        }
    }

    /// The options the pool below is defined from.
    fn options_of_a_function() -> PgConnectOptions {
        PgConnectOptions::new()
            .host("from.a.function")
            .username("lazy")
    }

    saps_db_pool_macro::define_pg_pool!(
        FUNCTION_POOL,
        connect_options = options_of_a_function,
        "CONNECT_OPTIONS_TEST_MAX_CONNECTIONS"
    );

    /// The password the options hold, as their debug output shows it.
    fn has_password(options: &PgConnectOptions, password: &str) -> bool {
        format!("{options:?}").contains(&format!("password: Some(\"{password}\")"))
    }

    #[test]
    fn test_a_connection_string_alone_is_used_as_it_is() {
        let options = login().connect_options().expect("build the options");

        assert_eq!(options.get_host(), "db.internal");
        assert_eq!(options.get_port(), 6543);
        assert_eq!(options.get_username(), "app");
        assert_eq!(options.get_database(), Some("things"));
        assert!(has_password(&options, "in-the-url"));
        assert!(matches!(options.get_ssl_mode(), PgSslMode::Prefer));
    }

    #[test]
    fn test_a_password_file_replaces_the_password_of_the_string() {
        let password_file = file_holding("from-the-file\n");
        let login = PgLogin {
            password_file: Some(password_file.path().to_path_buf()),
            ..login()
        };

        let options = login.connect_options().expect("build the options");

        assert!(has_password(&options, "from-the-file"));
        assert_eq!(options.get_username(), "app");
    }

    #[test]
    fn test_a_root_cert_makes_the_connection_check_the_server() {
        let root_cert_file = file_holding("-----BEGIN CERTIFICATE-----\n");
        let from_file = PgLogin {
            root_cert: Some(RootCert::File(root_cert_file.path().to_path_buf())),
            ..login()
        };
        let from_pem = PgLogin {
            root_cert: Some(RootCert::Pem("-----BEGIN CERTIFICATE-----\n".to_owned())),
            ..login()
        };

        let file_options = from_file.connect_options().expect("build the options");
        let pem_options = from_pem.connect_options().expect("build the options");

        assert!(matches!(file_options.get_ssl_mode(), PgSslMode::VerifyFull));
        assert!(matches!(pem_options.get_ssl_mode(), PgSslMode::VerifyFull));
    }

    #[test]
    fn test_a_root_cert_overrules_the_ssl_mode_of_the_string() {
        let login = PgLogin {
            url: format!("{URL}?sslmode=disable"),
            root_cert: Some(RootCert::Pem("-----BEGIN CERTIFICATE-----\n".to_owned())),
            password_file: None,
        };

        let options = login.connect_options().expect("build the options");

        assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));
    }

    #[test]
    fn test_a_file_that_is_not_there_is_an_error_naming_it() {
        let no_password = PgLogin {
            password_file: Some(PathBuf::from("/not/there/password")),
            ..login()
        };
        let no_root_cert = PgLogin {
            root_cert: Some(RootCert::File(PathBuf::from("/not/there/ca.crt"))),
            ..login()
        };

        let password_error = no_password.connect_options().expect_err("no password file");
        let root_cert_error = no_root_cert
            .connect_options()
            .expect_err("no root cert file");

        assert_eq!(password_error.status, SapsErrorStatus::Unknown);
        assert!(password_error.message.contains("/not/there/password"));
        assert_eq!(root_cert_error.status, SapsErrorStatus::Unknown);
        assert!(root_cert_error.message.contains("/not/there/ca.crt"));
    }

    #[test]
    fn test_a_string_that_does_not_parse_is_an_error_that_keeps_its_password() {
        let login = PgLogin {
            url: "postgres://app:a-secret@db.internal:not-a-port/things".to_owned(),
            ..login()
        };

        let error = login
            .connect_options()
            .expect_err("a bad connection string");

        assert_eq!(error.status, SapsErrorStatus::BadRequest);
        assert!(!error.message.contains("a-secret"));
    }

    #[tokio::test]
    async fn test_refreshing_gives_the_pool_the_password_the_file_holds_now() {
        let mut password_file = file_holding("the-first");
        let login = PgLogin {
            password_file: Some(password_file.path().to_path_buf()),
            ..login()
        };
        let pool = Pool::<Postgres>::connect_lazy_with(
            login.connect_options().expect("build the options"),
        );
        assert!(has_password(&pool.connect_options(), "the-first"));

        password_file
            .as_file_mut()
            .set_len(0)
            .expect("empty the password file");
        password_file
            .reopen()
            .expect("reopen the password file")
            .write_all(b"the-second")
            .expect("write the new password");
        login.refresh_password(&pool).expect("refresh the password");

        assert!(has_password(&pool.connect_options(), "the-second"));
    }

    #[tokio::test]
    async fn test_refreshing_leaves_a_pool_with_no_password_file_alone() {
        let pool =
            Pool::<Postgres>::connect_lazy_with(PgConnectOptions::new().host("somewhere.else"));

        login()
            .refresh_password(&pool)
            .expect("refresh the password");

        assert_eq!(pool.connect_options().get_host(), "somewhere.else");
    }

    #[tokio::test]
    async fn test_a_pool_is_defined_from_a_function_returning_its_options() {
        let options = FUNCTION_POOL.connect_options();

        assert_eq!(options.get_host(), "from.a.function");
        assert_eq!(options.get_username(), "lazy");
        assert_eq!(FUNCTION_POOL.options().get_max_connections(), 5);
    }

    #[test]
    fn test_a_login_is_read_from_env_variables() {
        // SAFETY: the variables are named for this test alone and no other test reads them.
        unsafe {
            env::set_var("CONNECT_OPTIONS_TEST_URL", URL);
            env::set_var("CONNECT_OPTIONS_TEST_CA_FILE", "/certs/ca.crt");
            env::set_var("CONNECT_OPTIONS_TEST_PASSWORD_FILE", "  ");
        }

        let login = PgLogin::from_env(
            "CONNECT_OPTIONS_TEST_URL",
            "CONNECT_OPTIONS_TEST_CA_FILE",
            "CONNECT_OPTIONS_TEST_PASSWORD_FILE",
        )
        .expect("read the login");
        let missing = PgLogin::from_env(
            "CONNECT_OPTIONS_TEST_URL_NOT_SET",
            "CONNECT_OPTIONS_TEST_CA_FILE",
            "CONNECT_OPTIONS_TEST_PASSWORD_FILE",
        )
        .expect_err("no connection string");

        assert_eq!(
            login,
            PgLogin {
                url: URL.to_owned(),
                root_cert: Some(RootCert::File(PathBuf::from("/certs/ca.crt"))),
                password_file: None,
            }
        );
        assert_eq!(missing.status, SapsErrorStatus::BadRequest);
        assert!(missing.message.contains("CONNECT_OPTIONS_TEST_URL_NOT_SET"));
    }
}
