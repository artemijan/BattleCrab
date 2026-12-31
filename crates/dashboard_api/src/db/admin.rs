//! Every query the `/admin` API is allowed to run, in one auditable place.
//!
//! Reads here are wider than the player-facing modules — an admin sees
//! `accessLevel`, `lastactive`, `created_time` and `lastIP` — but the write
//! surface stays deliberately tiny:
//!
//! * `accounts.accessLevel`, **and only to values ≤ 0** (ban / unban). The
//!   dashboard can never *grant* privileges: `set_access_level` rejects a
//!   positive level outright, so even a compromised admin session cannot mint
//!   a GM. Promotion stays a manual SQL statement by someone with DB access.
//!   The one nuance is [`create_gm_game_account`], which writes a *new* row at
//!   exactly the actor's own level — copying, never exceeding, what the actor
//!   already holds, so the no-elevation property is preserved.
//! * `accounts.is_verified` and `accounts.password` reuse the existing helpers
//!   in [`super::accounts`].
//!
//! `characters` remains strictly read-only (DASHBOARD.md §3.2) — live
//! character state is memory-first in the game server, so there is no such
//! thing as a safe character write from here, admin or not.

use entities::entity::accounts::{ActiveModel, Column, Entity};
use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, QueryFilter, QueryResult, SqlErr,
};

use super::portable;
use crate::error::{ApiError, ApiResult};

// The three list queries below stay raw SQL on purpose. Each one carries two
// correlated `COUNT(*)` subqueries, a `LIKE … ESCAPE` and a whitelisted dynamic
// `ORDER BY`; expressing that through the query builder would be a rewrite of
// working, audited SQL rather than a port of it. The SQL is written once for
// SQLite and PostgreSQL ([`portable`]): identifiers double-quoted, and
// case-insensitive matching spelled `lower(x)`, which both backends read alike
// — SQLite's `LIKE` ignores ASCII case and PostgreSQL's does not, so neither
// side's default is relied on. Everything that writes is entity-based.

/// One master account row in the admin list, with ownership counts.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MasterSummary {
    pub email: String,
    pub is_verified: bool,
    pub access_level: i32,
    /// `CURRENT_TIMESTAMP` text, as SQLite stored it.
    pub created_time: String,
    /// Millis since epoch; 0 when the account never logged in anywhere.
    pub last_active: i64,
    pub game_accounts: i64,
    pub characters: i64,
}

/// A game account as the admin sees it — includes the columns the player API
/// must never return (`accessLevel`, `lastIP`).
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameAccountInfo {
    pub login: String,
    /// The owning master's address; `None` for a row the login server
    /// auto-created that no master has claimed.
    pub email: Option<String>,
    pub access_level: i32,
    pub last_active: i64,
    pub last_ip: Option<String>,
    pub characters: i64,
}

/// The columns of a [`MasterSummary`], for a query on `accounts a`.
const MASTER_COLUMNS: &str = "a.email, a.is_verified, a.\"accessLevel\" AS access_level, \
     a.created_time, a.lastactive, \
     (SELECT COUNT(*) FROM accounts g \
        WHERE g.login IS NOT NULL AND lower(g.email) = lower(a.email)) AS game_accounts, \
     (SELECT COUNT(*) FROM characters c WHERE c.deletetime = 0 AND c.account_name IN \
        (SELECT g.login FROM accounts g \
           WHERE g.login IS NOT NULL AND lower(g.email) = lower(a.email))) AS characters";

fn to_master(row: &QueryResult) -> Result<MasterSummary, entities::sea_orm::DbErr> {
    Ok(MasterSummary {
        email: row.try_get("", "email")?,
        is_verified: row.try_get::<Option<i32>>("", "is_verified")?.unwrap_or(0) != 0,
        access_level: row.try_get("", "access_level")?,
        created_time: row.try_get("", "created_time")?,
        last_active: row.try_get("", "lastactive")?,
        game_accounts: row.try_get("", "game_accounts")?,
        characters: row.try_get("", "characters")?,
    })
}

/// Turns user input into a `LIKE` pattern that matches it literally.
///
/// Without the escaping, a search for `%` would match every row — harmless for
/// an admin, but it makes "search for this text" quietly mean something else.
fn like_contains(query: &str) -> String {
    let escaped = query
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

/// A sortable column of the master list.
///
/// This enum is the whitelist that keeps caller-supplied sort input away from
/// the SQL: an unknown name never reaches the query, it fails parsing here.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum MasterSort {
    /// Insertion order — `rowid` (SQLite's implicit one, PostgreSQL's
    /// `SERIAL`), not the text timestamp, so two accounts created in the same
    /// second still sort deterministically.
    #[default]
    Created,
    Email,
    AccessLevel,
    Verified,
    LastActive,
    GameAccounts,
    Characters,
}

impl MasterSort {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        Some(match raw {
            "" | "created" => Self::Created,
            "email" => Self::Email,
            "accessLevel" => Self::AccessLevel,
            "verified" => Self::Verified,
            "lastActive" => Self::LastActive,
            "gameAccounts" => Self::GameAccounts,
            "characters" => Self::Characters,
            _ => return None,
        })
    }

    /// The ORDER BY expression. Count columns sort by their SELECT alias.
    fn sql(self) -> &'static str {
        match self {
            Self::Created => "a.rowid",
            Self::Email => "lower(a.email)",
            Self::AccessLevel => "a.\"accessLevel\"",
            Self::Verified => "COALESCE(a.is_verified, 0)",
            Self::LastActive => "a.lastactive",
            Self::GameAccounts => "game_accounts",
            Self::Characters => "characters",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SortDir {
    Asc,
    Desc,
}

impl SortDir {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        Some(match raw {
            "asc" => Self::Asc,
            "" | "desc" => Self::Desc,
            _ => return None,
        })
    }

    fn sql(self) -> &'static str {
        match self {
            Self::Asc => "ASC",
            Self::Desc => "DESC",
        }
    }
}

/// The list behind `/admin/accounts`: master accounts, newest first by default.
///
/// `query` matches the master's address *or* the login of any game account
/// under it — "which master owns login X" is the single most common admin
/// lookup, and making the one search box answer it beats a second endpoint.
///
/// # Errors
///
/// When the database query fails.
pub async fn list_masters(
    db: &DatabaseConnection,
    query: &str,
    sort: MasterSort,
    dir: SortDir,
    limit: i64,
    offset: i64,
) -> ApiResult<(Vec<MasterSummary>, i64)> {
    // Shared by the page query and the count query so they cannot disagree.
    const WHERE: &str = "a.login IS NULL AND (? = '' \
         OR lower(a.email) LIKE ? ESCAPE '\\' \
         OR lower(a.email) IN (SELECT lower(g.email) FROM accounts g \
                        WHERE g.login IS NOT NULL AND lower(g.login) LIKE ? ESCAPE '\\'))";

    let pattern = like_contains(&query.to_lowercase());
    let filter = || vec![query.into(), pattern.clone().into(), pattern.clone().into()];

    let total: i64 = db
        .query_one_raw(portable(
            db,
            &format!("SELECT COUNT(*) AS total FROM accounts a WHERE {WHERE}"),
            filter(),
        ))
        .await?
        .map(|row| row.try_get("", "total"))
        .transpose()?
        .unwrap_or(0);

    // `sort`/`dir` are interpolated, but only through the enums' fixed sql()
    // strings — nothing caller-supplied can reach the statement text.
    let order = format!("{} {}, a.rowid DESC", sort.sql(), dir.sql());
    let mut values = filter();
    values.extend([limit.into(), offset.into()]);
    let rows = db
        .query_all_raw(portable(
            db,
            &format!(
                "SELECT {MASTER_COLUMNS} FROM accounts a WHERE {WHERE} \
                 ORDER BY {order} LIMIT ? OFFSET ?"
            ),
            values,
        ))
        .await?;

    let masters = rows.iter().map(to_master).collect::<Result<Vec<_>, _>>()?;

    Ok((masters, total))
}

/// The one master account at `email`, with the fields and counts of its row in
/// [`list_masters`]. Not a search: that also matches longer addresses and game
/// logins that contain this one.
///
/// # Errors
///
/// When the database query fails.
pub async fn master_summary(
    db: &DatabaseConnection,
    email: &str,
) -> ApiResult<Option<MasterSummary>> {
    let row = db
        .query_one_raw(portable(
            db,
            &format!(
                "SELECT {MASTER_COLUMNS} FROM accounts a \
                 WHERE a.login IS NULL AND lower(a.email) = lower(?)"
            ),
            vec![super::accounts::normalize_email(email).into()],
        ))
        .await?;
    Ok(row.as_ref().map(to_master).transpose()?)
}

fn to_game_account(row: &QueryResult) -> Result<GameAccountInfo, entities::sea_orm::DbErr> {
    Ok(GameAccountInfo {
        login: row.try_get("", "login")?,
        email: row.try_get("", "email")?,
        access_level: row.try_get("", "access_level")?,
        last_active: row.try_get("", "lastactive")?,
        last_ip: row.try_get("", "last_ip")?,
        characters: row.try_get("", "characters")?,
    })
}

const GAME_ACCOUNT_COLUMNS: &str = "a.login, a.email, a.\"accessLevel\" AS access_level, \
     a.lastactive, a.\"lastIP\" AS last_ip, \
     (SELECT COUNT(*) FROM characters c WHERE c.deletetime = 0 AND c.account_name = a.login) \
       AS characters";

async fn game_accounts(
    db: &DatabaseConnection,
    sql: &str,
    values: Vec<entities::sea_orm::Value>,
) -> ApiResult<Vec<GameAccountInfo>> {
    let rows = db.query_all_raw(portable(db, sql, values)).await?;
    Ok(rows
        .iter()
        .map(to_game_account)
        .collect::<Result<Vec<_>, _>>()?)
}

/// Every game account under a master address, with the admin-only columns.
///
/// # Errors
///
/// When the database query fails.
pub async fn game_accounts_for_master(
    db: &DatabaseConnection,
    email: &str,
) -> ApiResult<Vec<GameAccountInfo>> {
    game_accounts(
        db,
        &format!(
            "SELECT {GAME_ACCOUNT_COLUMNS} FROM accounts a \
             WHERE a.login IS NOT NULL AND lower(a.email) = lower(?) ORDER BY a.login"
        ),
        vec![super::accounts::normalize_email(email).into()],
    )
    .await
}

/// Search over *all* game accounts by login, masterless ones included.
///
/// The master list cannot reach a row the login server auto-created with no
/// email — this is the only way an admin finds those.
///
/// # Errors
///
/// When the database query fails.
pub async fn search_game_accounts(
    db: &DatabaseConnection,
    query: &str,
    limit: i64,
) -> ApiResult<Vec<GameAccountInfo>> {
    game_accounts(
        db,
        &format!(
            "SELECT {GAME_ACCOUNT_COLUMNS} FROM accounts a \
             WHERE a.login IS NOT NULL AND (? = '' OR lower(a.login) LIKE ? ESCAPE '\\') \
             ORDER BY a.login LIMIT ?"
        ),
        vec![
            query.into(),
            like_contains(&query.to_lowercase()).into(),
            limit.into(),
        ],
    )
    .await
}

/// Creates a game account under the acting admin's own master address, with
/// the actor's `accessLevel` copied onto it — a GM game account.
///
/// This is the crate's second `accessLevel` write, and it keeps the "never
/// upward" property structurally: the level written is read from `actor`
/// inside this function, not taken as a parameter, so no caller can mint an
/// account above (or below a different admin than) itself. The player-facing
/// `create_game_account` cap (`MaxGameAccounts`) deliberately does not apply —
/// this is a privileged, logged path, not a farmable one.
///
/// # Errors
///
/// `LoginTaken` when the login exists; else when the database query fails.
pub async fn create_gm_game_account(
    db: &DatabaseConnection,
    actor: &super::accounts::Account,
    login: &str,
    password_hash: &str,
) -> ApiResult<()> {
    let now_millis = crate::auth::now_unix() * 1000;

    let result = Entity::insert(ActiveModel {
        login: Set(Some(super::accounts::normalize_login(login))),
        password: Set(Some(password_hash.to_string())),
        email: Set(Some(super::accounts::normalize_email(actor.subject()))),
        is_verified: Set(None),
        lastactive: Set(now_millis),
        // Read from the actor, never from a parameter — see the module docs.
        access_level: Set(actor.access_level),
        last_ip: Set(None),
        ..Default::default()
    })
    .exec(db)
    .await;

    match result {
        Ok(_) => Ok(()),
        Err(e) if matches!(e.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) => {
            Err(ApiError::LoginTaken)
        }
        Err(e) => Err(e.into()),
    }
}

/// Which row a ban/unban targets.
pub enum AccessLevelTarget<'a> {
    /// A master account, by address — bans it out of the *dashboard*.
    Master(&'a str),
    /// A game account, by login — bans it out of the *game* (the login server
    /// refuses `accessLevel < 0`).
    GameAccount(&'a str),
}

/// The only `accessLevel` write in the crate, and it refuses to elevate.
///
/// The `level <= 0` check lives here rather than only in the handler so that no
/// future caller — however convinced it has validated — can turn this into a
/// promotion primitive. See the module docs.
///
/// # Errors
///
/// `BadRequest` when `level` is above 0, `NotFound` when there is no such
/// account; else when the database query fails.
pub async fn set_access_level(
    db: &DatabaseConnection,
    target: AccessLevelTarget<'_>,
    level: i32,
) -> ApiResult<()> {
    if level > 0 {
        return Err(ApiError::BadRequest(
            "access level can only be lowered to 0 or a ban value from here".into(),
        ));
    }

    let update = Entity::update_many().col_expr(Column::AccessLevel, level.into());
    let result = match target {
        AccessLevelTarget::Master(email) => {
            update
                .filter(Column::Login.is_null())
                .filter(super::accounts::email_eq(
                    &super::accounts::normalize_email(email),
                ))
                .exec(db)
                .await?
        }
        AccessLevelTarget::GameAccount(login) => {
            update
                .filter(Column::Login.eq(super::accounts::normalize_login(login)))
                .exec(db)
                .await?
        }
    };

    if result.rows_affected == 0 {
        return Err(ApiError::NotFound);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_input_is_matched_literally() {
        assert_eq!(like_contains("alice"), "%alice%");
        // A wildcard in the input must not stay a wildcard.
        assert_eq!(like_contains("100%"), "%100\\%%");
        assert_eq!(like_contains("a_b"), "%a\\_b%");
        assert_eq!(like_contains("a\\b"), "%a\\\\b%");
    }
}
