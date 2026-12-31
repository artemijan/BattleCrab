//! `accounts` is writable only in `password` and `email` for players, plus
//! `accessLevel` at or below 0 for admins. `characters` and `items` are
//! read-only; `ip_bans` belongs to the dashboard.

pub mod accounts;
pub mod admin;
pub mod characters;
pub mod ip_bans;
pub mod items;

use std::path::PathBuf;

use entities::sea_orm::{ConnectionTrait, DatabaseBackend, Statement, Value};

pub const REQUIRED_TABLES: [&str; 2] = ["accounts", "characters"];

#[must_use]
pub fn sqlite_path(jdbc_url: &str) -> Option<PathBuf> {
    let rest = jdbc_url
        .strip_prefix("jdbc:sqlite:")
        .or_else(|| jdbc_url.strip_prefix("sqlite://"))
        .or_else(|| jdbc_url.strip_prefix("sqlite:"))?;
    let path = rest.split('?').next().unwrap_or(rest);
    if path.is_empty() || path.starts_with(':') {
        return None;
    }
    Some(PathBuf::from(path))
}

/// The SQL must be portable: double-quoted identifiers, no backend-only syntax,
/// `?` placeholders (rewritten to `$n` on PostgreSQL, not inside a
/// single-quoted literal).
pub fn portable<C: ConnectionTrait>(db: &C, sql: &str, values: Vec<Value>) -> Statement {
    let backend = db.get_database_backend();
    let sql = match backend {
        DatabaseBackend::Postgres => numbered_placeholders(sql),
        _ => sql.to_string(),
    };
    Statement::from_sql_and_values(backend, sql, values)
}

fn numbered_placeholders(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len() + 8);
    let mut n = 0;
    let mut in_literal = false;
    for c in sql.chars() {
        match c {
            '\'' => {
                in_literal = !in_literal;
                out.push(c);
            }
            '?' if !in_literal => {
                n += 1;
                out.push('$');
                out.push_str(&n.to_string());
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_numbered_for_postgres_outside_literals() {
        assert_eq!(
            numbered_placeholders("a = ? AND b LIKE ? ESCAPE '\\' AND c = '?' AND d = ?"),
            "a = $1 AND b LIKE $2 ESCAPE '\\' AND c = '?' AND d = $3"
        );
    }

    #[test]
    fn extracts_the_path_from_a_jdbc_url() {
        assert_eq!(
            sqlite_path("jdbc:sqlite:salvation.db?journal_mode=WAL&busy_timeout=5000"),
            Some(PathBuf::from("salvation.db"))
        );
        assert_eq!(
            sqlite_path("jdbc:sqlite:/abs/path/game.db"),
            Some(PathBuf::from("/abs/path/game.db"))
        );
    }

    #[test]
    fn in_memory_urls_have_no_path() {
        assert_eq!(sqlite_path("sqlite::memory:"), None);
        assert_eq!(sqlite_path("not-a-sqlite-url"), None);
    }

    #[tokio::test]
    async fn reports_missing_required_tables() {
        let db = entities::sea_orm::Database::connect("sqlite::memory:")
            .await
            .unwrap();
        assert_eq!(
            commons::db::missing_tables(&db, &REQUIRED_TABLES)
                .await
                .unwrap(),
            vec!["accounts", "characters"]
        );

        db.execute_unprepared("CREATE TABLE accounts (login TEXT)")
            .await
            .unwrap();
        assert_eq!(
            commons::db::missing_tables(&db, &REQUIRED_TABLES)
                .await
                .unwrap(),
            vec!["characters"]
        );

        db.execute_unprepared("CREATE TABLE characters (char_name TEXT)")
            .await
            .unwrap();
        commons::assert_empty!(
            commons::db::missing_tables(&db, &REQUIRED_TABLES)
                .await
                .unwrap()
        );
    }
}
