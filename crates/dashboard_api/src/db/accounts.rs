//! Player-facing writes. Confined to `accounts.login`, `accounts.password`,
//! `accounts.email` and `accounts.is_verified` (DASHBOARD.md §5.5).
//!
//! Never touch `accessLevel` from a player-facing path (privilege escalation) —
//! the single, ban-only exception is `admin::set_access_level`, which refuses
//! any value above 0. `lastIP`/`pcIp`/`hop*` and `lastServer` stay the login
//! server's alone.
//!
//! # Master accounts vs game accounts
//!
//! One table serves two kinds of row, told apart by `login`:
//!
//! * **master account** — `login IS NULL`. This is the dashboard identity: it
//!   is keyed by `email`, carries `is_verified` 0 or 1, and can never log into
//!   the game, because every login-server query is `WHERE login = ?` and no
//!   NULL row matches that.
//! * **game account** — `login` is the name typed into the game client. Its
//!   `email` is a copy of its master's, which is what links the two, and its
//!   `is_verified` is NULL.

use commons::unsigned::ToUnsigned;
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
    /// `None` for a master account — see the module docs.
    pub login: Option<String>,
    pub password: String,
    pub email: Option<String>,
    pub is_verified: Option<i64>,
    pub access_level: i32,
}

impl Account {
    /// The subject a session cookie or one-time token is issued for. A master
    /// account has no login, so its address is the only stable handle it has.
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

/// `lower(email) = lower(?)` — the address, case-insensitively.
///
/// Addresses are normalised to lowercase on the way in, but rows written before
/// that rule existed — and rows the game server wrote — are not, so the match
/// ignores case. Spelled with `lower()` rather than SQLite's `COLLATE NOCASE`,
/// which PostgreSQL does not have; for ASCII the two agree.
pub(crate) fn email_eq(email: &str) -> Expr {
    Expr::expr(Func::lower(Expr::col(Column::Email))).eq(email.to_lowercase())
}

/// Logins are matched case-insensitively and stored lowercase, matching
/// `loginserver::dao` (`AccountInfo` lowercases, and the game keys its authed
/// clients on the lowercase form).
#[must_use]
pub fn normalize_login(login: &str) -> String {
    commons::crypt::trim_credential(login).to_lowercase()
}

/// Addresses are stored lowercased and compared case-insensitively. The local
/// part is technically case-sensitive per RFC 5321, but no mail provider in
/// practice treats it that way, and users do not recall how they capitalised it.
#[must_use]
pub fn normalize_email(email: &str) -> String {
    commons::crypt::trim_credential(email).to_lowercase()
}

/// Looks up a game account by login name. Cannot return a master account:
/// `login = ?` never matches a NULL login.
///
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

/// Looks up the master account for an address — the dashboard's login path.
///
/// The `login IS NULL` predicate is what makes this the *master* lookup. Game
/// accounts carry their master's address, so without it a sub-account row could
/// be returned here and authenticated against.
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

/// Creates a master account: NULL login, address as identity, unverified.
///
/// Leans on the `accounts_master_email` partial unique index rather than a
/// check-then-insert, so two concurrent registrations for one address cannot
/// both succeed. (MariaDB cannot express that index — see the note in its
/// `accounts.sql`; the dashboard only runs on SQLite today.)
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

/// Creates a game account under a master's address. `is_verified` stays NULL,
/// which is what marks the row as a sub-account rather than an identity.
///
/// The column set matches `loginserver::dao`'s auto-create so a
/// dashboard-created row is indistinguishable from one the game made.
///
/// `max_per_master` caps how many a single master may own. The count and the
/// insert share one transaction that no other create for the same master can
/// interleave with — otherwise two concurrent requests could both read
/// `max - 1` and both insert.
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

/// PostgreSQL: a transaction-scoped advisory lock on the address serialises
/// creates for one master, without blocking anyone else's.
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
    if existing as usize >= max_per_master {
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
        // A login taken by *anyone*, including another master's game account
        // — the column is globally unique, as the login server needs.
        Err(e) if is_unique_violation(&e) => return Err(ApiError::LoginTaken),
        Err(e) => return Err(e.into()),
    }
    txn.commit().await?;
    Ok(())
}

/// SQLite: `BEGIN IMMEDIATE` takes the write lock up front.
async fn create_game_account_sqlite(
    db: &DatabaseConnection,
    login: String,
    email: String,
    password_hash: &str,
    now_millis: i64,
    max_per_master: usize,
) -> ApiResult<()> {
    // `BEGIN IMMEDIATE` takes the write lock up front, so the count cannot be
    // read against a snapshot another writer is already invalidating. SeaORM's
    // `begin()` is always DEFERRED — under which the losing request fails with
    // a busy error instead of a clean "too many game accounts" — so this one
    // transaction is driven through the pool underneath the connection.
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
        // Covers a login taken by *anyone*, including another master's game
        // account — the column is globally unique, as the login server needs.
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            return Err(ApiError::LoginTaken);
        }
        Err(e) => return Err(e.into()),
    }

    tx.commit().await?;
    Ok(())
}

/// Every game account belonging to a master address.
///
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

/// Stores a master's new password in place of `old_hash`, the one the caller
/// checked the password or the reset link against. Returns whether it did:
/// hashing takes a while, and a password set in the meantime must not be undone.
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

/// Changes a game account's password. Callers must first confirm the account
/// belongs to the authenticated master — this helper does not check.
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

// There is deliberately no `change_master_email`. A master's address is the
// only record of which game accounts belong to it, so moving one would have to
// rewrite every game account row in the same transaction — and the address is
// simultaneously the account's login. That makes it an account migration
// rather than a settable field, and the dashboard does not offer it.

/// Written *only* by the verification-link handler. Registration now stores the
/// address up front, so `is_verified` — not the mere presence of `email` — is
/// what records that the address was proven (superseding DASHBOARD.md §5.4).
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

/// Whether a failed write was a unique-index collision — the signal that an
/// address or login is already taken, as opposed to a real database fault.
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
