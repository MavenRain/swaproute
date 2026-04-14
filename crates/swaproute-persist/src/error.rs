//! Persistence error type.

/// Errors returned by the persistence layer.
#[derive(Debug)]
pub enum PersistError {
    /// Low-level sqlx failure (connection, query, decode, etc.).
    Sqlx(sqlx::Error),
    /// Migration runner failure.
    Migrate(String),
    /// A domain value could not fit in its database column type.
    ValueTooLarge { field: &'static str },
}

impl From<sqlx::Error> for PersistError {
    fn from(err: sqlx::Error) -> Self {
        Self::Sqlx(err)
    }
}

impl From<sqlx::migrate::MigrateError> for PersistError {
    fn from(err: sqlx::migrate::MigrateError) -> Self {
        Self::Migrate(err.to_string())
    }
}

impl core::fmt::Display for PersistError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Sqlx(err) => write!(f, "database error: {err}"),
            Self::Migrate(msg) => write!(f, "migration error: {msg}"),
            Self::ValueTooLarge { field } =>
                write!(f, "value for field {field} exceeds database column range"),
        }
    }
}

impl std::error::Error for PersistError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlx(err) => Some(err),
            Self::Migrate(_) | Self::ValueTooLarge { .. } => None,
        }
    }
}
