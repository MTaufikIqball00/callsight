use std::fmt;

#[derive(Debug)]
pub enum Error {
    Usage(String),
    Missing,
    Corrupt(String),
    Incompatible(String),
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn exit_code(&self) -> u8 {
        match self {
            Error::Other(_) => 1,
            Error::Usage(_) => 2,
            Error::Missing => 3,
            Error::Corrupt(_) | Error::Incompatible(_) => 4,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Usage(m) | Error::Other(m) => f.write_str(m),
            Error::Missing => {
                f.write_str("no index here; run `engineering-intelligence index` to create one")
            }
            Error::Corrupt(m) => write!(
                f,
                "index database is unreadable ({m}); run `engineering-intelligence index --rebuild` \
                 (the damaged file is kept and facts are salvaged where possible)"
            ),
            Error::Incompatible(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Other(format!("I/O error: {e}"))
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Other(format!("JSON error: {e}"))
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
        match e.sqlite_error_code() {
            Some(DatabaseCorrupt | NotADatabase) => Error::Corrupt(e.to_string()),
            _ => Error::Other(format!("SQLite error: {e}")),
        }
    }
}
