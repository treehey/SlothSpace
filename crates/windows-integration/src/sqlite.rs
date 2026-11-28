//! Minimal local SQLite adapter backed by the Windows 10/11 `winsqlite3` system component.
//!
//! It exists so safety audit records remain entirely local without a network-fetched runtime or
//! a separate service. The adapter accepts SQL assembled only from trusted application constants
//! and opaque identifiers; higher-level domain policy stays outside this module.

use std::io;
use std::path::Path;
use std::sync::Mutex;

/// One serialized local SQLite connection.
pub struct LocalSqliteDatabase {
    inner: Mutex<crate::raw::RawSqliteConnection>,
}

impl std::fmt::Debug for LocalSqliteDatabase {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("LocalSqliteDatabase(..)")
    }
}

impl LocalSqliteDatabase {
    /// Open or create a local database at `path` through the Windows system SQLite component.
    #[cfg(windows)]
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            inner: Mutex::new(crate::raw::open_sqlite(path)?),
        })
    }

    /// Return an unsupported-platform error outside Windows.
    #[cfg(not(windows))]
    pub fn open(_path: &Path) -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Windows SQLite is unavailable on this platform",
        ))
    }

    /// Execute a trusted SQL migration or audited state transition.
    pub fn execute_batch(&self, sql: &str) -> io::Result<()> {
        self.inner
            .lock()
            .map_err(|_| io::Error::other("SQLite connection lock is poisoned"))?
            .execute(sql)
    }

    /// Query a single integer from a trusted SQL statement.
    pub fn query_i64(&self, sql: &str) -> io::Result<i64> {
        self.inner
            .lock()
            .map_err(|_| io::Error::other("SQLite connection lock is poisoned"))?
            .query_i64(sql)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::path::Path;

    use super::LocalSqliteDatabase;

    #[test]
    fn system_sqlite_executes_an_in_memory_transaction() {
        let database = LocalSqliteDatabase::open(Path::new(":memory:"))
            .expect("Windows system SQLite should open an isolated in-memory database");
        database
            .execute_batch(
                "CREATE TABLE proof (value INTEGER NOT NULL); INSERT INTO proof VALUES (7);",
            )
            .expect("isolated SQL should execute");
        assert_eq!(
            database
                .query_i64("SELECT value FROM proof;")
                .expect("isolated SQL should query"),
            7
        );
    }

    #[test]
    fn sqlite_execution_errors_preserve_the_stage_and_result_codes() {
        let database = LocalSqliteDatabase::open(Path::new(":memory:"))
            .expect("Windows system SQLite should open an isolated in-memory database");
        let error = database
            .execute_batch("THIS IS NOT VALID SQLITE;")
            .expect_err("invalid trusted SQL must surface an SQLite error");
        let message = error.to_string();

        assert!(
            message.contains("execute"),
            "error must retain its stage: {message}"
        );
        assert!(
            message.contains("code 1"),
            "error must retain SQLite's primary result code: {message}"
        );
        assert!(
            message.contains("extended 1"),
            "error must retain SQLite's extended result code: {message}"
        );
    }
}
