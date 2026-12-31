//! Player-facing writes only `login`, `password`, `email` and `is_verified`,
//! never `accessLevel` (the one exception, `admin::set_access_level`, only
//! bans). A master account has `login IS NULL`, is keyed by `email` and can
//! never log into the game; a game account copies its master's `email` and has
//! NULL `is_verified`.

use commons::number::ToNumber;
use entities::entity::accounts::{ActiveModel, Column, Entity, Model};
use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::sea_query::{Expr, ExprTrait, Func};
use entities::sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseBackend, DatabaseConnection, DbErr, EntityTrait,
    PaginatorTrait, QueryFilter, QueryOrder, SqlErr, Statement, TransactionTrait,
};

use crate::error::{ApiError, ApiResult};

#[derive(Debug, Clone)]
pub struct Account {
    pub login: Option<String>,
    pub password: String,
    pub email: Option<String>,
    pub is_verified: Option<i64>,
    pub access_level: i32,
}

impl Account {
    #[must_use]
    pub fn subject(&self) -> &str {
        self.email.as_deref().unwrap_or_default()
    }

    #[must_use]
    pub fn is_master(&self) -> bool {
        self.login.is_none()
    }

    #[must_use]
    pub fn is_verified(&self) -> bool {
        self.is_verified.unwrap_or(0) != 0
    }
}

fn to_account(model: Model) -> Account {
    Account {
        login: model.login,
        password: model.password.unwrap_or_default(),
        email: model.email,
        is_verified: model.is_verified.map(i64::from),
        access_level: model.access_level,
    }
}

/// Matched case-insensitively with `lower()`: some rows are not stored
/// lowercase, and PostgreSQL has no `COLLATE NOCASE`.
pub(crate) fn email_eq(email: &str) -> Expr {
    Expr::expr(Func::lower(Expr::col(Column::Email))).eq(email.to_lowercase())
}

#[must_use]
pub fn normalize_login(login: &str) -> String {
    commons::crypt::trim_credential(login).to_lowercase()
}

#[must_use]
pub fn normalize_email(email: &str) -> String {
    commons::crypt::trim_credential(email).to_lowercase()
}

/// # Errors
///
/// When the database query fails.
pub async fn find_by_login(db: &DatabaseConnection, login: &str) -> ApiResult<Option<Account>> {
    Ok(Entity::find()
        .filter(Column::Login.eq(normalize_login(login)))
        .one(db)
        .await?
        .map(to_account))
}

/// `login IS NULL` matters: game accounts carry their master's address and must
/// not be authenticated against.
///
/// # Errors
///
/// When the database query fails.
pub async fn find_master_by_email(
    db: &DatabaseConnection,
    email: &str,
) -> ApiResult<Option<Account>> {
    Ok(Entity::find()
        .filter(Column::Login.is_null())
        .filter(email_eq(&normalize_email(email)))
        .one(db)
        .await?
        .map(to_account))
}

/// Relies on the `accounts_master_email` unique index, so concurrent
/// registrations cannot both succeed.
///
/// # Errors
///
/// `EmailTaken` when the address has an account; else when the database query fails.
pub async fn create_master(
    db: &DatabaseConnection,
    email: &str,
    password_hash: &str,
) -> ApiResult<Account> {
    let email = normalize_email(email);
    let now_millis = crate::auth::now_unix() * 1000;

    let result = Entity::insert(ActiveModel {
        login: Set(None),
        password: Set(Some(password_hash.to_string())),
        email: Set(Some(email.clone())),
        is_verified: Set(Some(0)),
        lastactive: Set(now_millis),
        access_level: Set(0),
        last_ip: Set(None),
        ..Default::default()
    })
    .exec(db)
    .await;

    match result {
        Ok(_) => Ok(Account {
            login: None,
            password: password_hash.to_string(),
            email: Some(email),
            is_verified: Some(0),
            access_level: 0,
        }),
        Err(e) if is_unique_violation(&e) => Err(ApiError::EmailTaken),
        Err(e) => Err(e.into()),
    }
}

/// The count and the insert share one transaction that no other create for the
/// same master can interleave with, or two requests could both pass
/// `max_per_master`.
///
/// # Errors
///
/// `LoginTaken` when the login exists, `TooManyGameAccounts` when the master has
/// `max_per_master`; else when the database query fails.
pub async fn create_game_account(
    db: &DatabaseConnection,
    master_email: &str,
    login: &str,
    password_hash: &str,
    max_per_master: usize,
) -> ApiResult<()> {
    let login = normalize_login(login);
    let email = normalize_email(master_email);
    let now_millis = crate::auth::now_unix() * 1000;
    match db.get_database_backend() {
        DatabaseBackend::Postgres => {
            create_game_account_postgres(
                db,
                login,
                email,
                password_hash,
                now_millis,
                max_per_master,
            )
            .await
        }
        _ => {
            create_game_account_sqlite(db, login, email, password_hash, now_millis, max_per_master)
                .await
        }
    }
}

async fn create_game_account_postgres(
    db: &DatabaseConnection,
    login: String,
    email: String,
    password_hash: &str,
    now_millis: i64,
    max_per_master: usize,
) -> ApiResult<()> {
    let txn = db.begin().await?;
    txn.execute_raw(Statement::from_sql_and_values(
        DatabaseBackend::Postgres,
        "SELECT pg_advisory_xact_lock(hashtext($1))",
        [email.clone().into()],
    ))
    .await?;

    let existing = Entity::find()
        .filter(Column::Login.is_not_null())
        .filter(email_eq(&email))
        .count(&txn)
        .await?;
    if existing.to_usize() >= max_per_master {
        return Err(ApiError::TooManyGameAccounts(max_per_master));
    }

    let row = ActiveModel {
        login: Set(Some(login)),
        password: Set(Some(password_hash.to_string())),
        email: Set(Some(email)),
        is_verified: Set(None),
        lastactive: Set(now_millis),
        access_level: Set(0),
        last_ip: Set(None),
        ..Default::default()
    };
    match Entity::insert(row).exec_without_returning(&txn).await {
        Ok(_) => {}
        Err(e) if is_unique_violation(&e) => return Err(ApiError::LoginTaken),
        Err(e) => return Err(e.into()),
    }
    txn.commit().await?;
    Ok(())
}

async fn create_game_account_sqlite(
    db: &DatabaseConnection,
    login: String,
    email: String,
    password_hash: &str,
    now_millis: i64,
    max_per_master: usize,
) -> ApiResult<()> {
    // `BEGIN IMMEDIATE` takes the write lock before the count; SeaORM's
    // `begin()` is deferred and would fail the loser with a busy error.
    let pool = db.get_sqlite_connection_pool();
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;

    let (existing,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM accounts WHERE login IS NOT NULL AND email = ? COLLATE NOCASE",
    )
    .bind(&email)
    .fetch_one(&mut *tx)
    .await?;

    if existing.to_usize() >= max_per_master {
        return Err(ApiError::TooManyGameAccounts(max_per_master));
    }

    let result = sqlx::query(
        "INSERT INTO accounts (login, password, email, is_verified, lastactive, accessLevel, lastIP) \
         VALUES (?, ?, ?, NULL, ?, 0, NULL)",
    )
    .bind(&login)
    .bind(password_hash)
    .bind(&email)
    .bind(now_millis)
    .execute(&mut *tx)
    .await;

    match result {
        Ok(_) => {}
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            return Err(ApiError::LoginTaken);
        }
        Err(e) => return Err(e.into()),
    }

    tx.commit().await?;
    Ok(())
}

/// # Errors
///
/// When the database query fails.
pub async fn game_accounts_for_master(
    db: &DatabaseConnection,
    email: &str,
) -> ApiResult<Vec<String>> {
    Ok(Entity::find()
        .filter(Column::Login.is_not_null())
        .filter(email_eq(&normalize_email(email)))
        .order_by_asc(Column::Login)
        .all(db)
        .await?
        .into_iter()
        .filter_map(|row| row.login)
        .collect())
}

/// Writes only if the hash is still `old_hash`: hashing takes a while, and a
/// password set meanwhile must not be undone.
///
/// # Errors
///
/// When the database query fails.
pub async fn replace_master_password(
    db: &DatabaseConnection,
    email: &str,
    old_hash: &str,
    new_hash: &str,
) -> ApiResult<bool> {
    let updated = Entity::update_many()
        .col_expr(Column::Password, new_hash.into())
        .filter(Column::Login.is_null())
        .filter(email_eq(&normalize_email(email)))
        .filter(Column::Password.eq(old_hash))
        .exec(db)
        .await?;
    Ok(updated.rows_affected > 0)
}

/// Does not check ownership: callers must first confirm the account belongs to
/// the signed-in master.
///
/// # Errors
///
/// When the database query fails.
pub async fn set_game_account_password(
    db: &DatabaseConnection,
    login: &str,
    password_hash: &str,
) -> ApiResult<()> {
    Entity::update_many()
        .col_expr(Column::Password, password_hash.into())
        .filter(Column::Login.eq(normalize_login(login)))
        .exec(db)
        .await?;
    Ok(())
}

// There is deliberately no way to change a master's email: it alone records
// which game accounts belong to it.

/// Written only by the verification-link handler.
///
/// # Errors
///
/// When the database query fails.
pub async fn mark_verified(db: &DatabaseConnection, email: &str) -> ApiResult<()> {
    Entity::update_many()
        .col_expr(Column::IsVerified, 1.into())
        .filter(Column::Login.is_null())
        .filter(email_eq(&normalize_email(email)))
        .exec(db)
        .await?;
    Ok(())
}

fn is_unique_violation(e: &DbErr) -> bool {
    matches!(e.sql_err(), Some(SqlErr::UniqueConstraintViolation(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logins_normalize_to_lowercase_and_trim() {
        assert_eq!(normalize_login("  Alice  "), "alice");
        assert_eq!(normalize_login("BOB"), "bob");
    }

    #[test]
    fn emails_normalize_to_lowercase_and_trim() {
        assert_eq!(normalize_email(" Alice@Example.COM "), "alice@example.com");
    }

    #[test]
    fn a_master_account_is_identified_by_its_address() {
        let master = Account {
            login: None,
            password: "h".into(),
            email: Some("a@b.c".into()),
            is_verified: Some(1),
            access_level: 0,
        };
        assert!(master.is_master());
        assert!(master.is_verified());
        assert_eq!(master.subject(), "a@b.c");
    }

    #[test]
    fn a_game_account_is_never_a_dashboard_identity() {
        let game = Account {
            login: Some("alice".into()),
            password: "h".into(),
            email: Some("a@b.c".into()),
            is_verified: None,
            access_level: 0,
        };
        assert!(!game.is_master());
        // NULL is_verified means "sub-account", not "verified".
        assert!(!game.is_verified());
    }
}
