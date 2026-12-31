//! `characters` is strictly read-only here: live state is memory-first in the
//! game server, so a write would be clobbered or resurrect stale values.
//! Columns are an allowlist, as some must not reach the API.

use commons::number::ToNumber;
use entities::entity::characters::{Column, Entity, Model};
use entities::sea_orm::sea_query::Query;
use entities::sea_orm::{
    ColumnTrait, DatabaseConnection, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder,
};

use crate::error::ApiResult;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterSummary {
    pub account_name: String,
    pub name: String,
    pub level: i32,
    pub class_id: i32,
    pub race: i32,
    pub sex: i32,
    pub online_time: i64,
    pub last_access: i64,
    pub online: bool,
}

/// The allowlist: the full `Model` has columns that must not reach the API.
fn to_summary(row: Model) -> CharacterSummary {
    CharacterSummary {
        account_name: row.account_name.unwrap_or_default(),
        name: row.char_name,
        level: row.level.unwrap_or(1),
        class_id: row.classid.unwrap_or(0),
        race: row.race.unwrap_or(0),
        sex: row.sex.unwrap_or(0),
        online_time: row.onlinetime.map_or(0, i64::from),
        last_access: row.last_access,
        online: row.online.unwrap_or(0) != 0,
    }
}

/// # Errors
///
/// When the database query fails.
pub async fn list_for_account(
    db: &DatabaseConnection,
    login: &str,
) -> ApiResult<Vec<CharacterSummary>> {
    let rows = Entity::find()
        .filter(Column::AccountName.eq(super::accounts::normalize_login(login)))
        .filter(Column::Deletetime.eq(0))
        .order_by_desc(Column::LastAccess)
        .all(db)
        .await?;

    Ok(rows.into_iter().map(to_summary).collect())
}

/// `login IS NOT NULL` keeps the master's own row out of the subquery.
///
/// # Errors
///
/// When the database query fails.
pub async fn list_for_master(
    db: &DatabaseConnection,
    email: &str,
) -> ApiResult<Vec<CharacterSummary>> {
    use entities::entity::accounts;

    let logins = Query::select()
        .column(accounts::Column::Login)
        .from(accounts::Entity)
        .and_where(accounts::Column::Login.is_not_null())
        .and_where(super::accounts::email_eq(
            &super::accounts::normalize_email(email),
        ))
        .to_owned();

    let rows = Entity::find()
        .filter(Column::Deletetime.eq(0))
        .filter(Column::AccountName.in_subquery(logins))
        .order_by_desc(Column::LastAccess)
        .all(db)
        .await?;

    Ok(rows.into_iter().map(to_summary).collect())
}

pub struct CharacterRef {
    pub char_id: i32,
    pub account_name: String,
}

/// # Errors
///
/// When the database query fails.
pub async fn find_by_name(db: &DatabaseConnection, name: &str) -> ApiResult<Option<CharacterRef>> {
    let row = Entity::find()
        .filter(Column::CharName.eq(name))
        .filter(Column::Deletetime.eq(0))
        .one(db)
        .await?;
    Ok(row.map(|r| CharacterRef {
        char_id: r.char_id,
        account_name: r.account_name.unwrap_or_default(),
    }))
}

/// Reads persisted `online` flags, which a crash leaves set: not a liveness
/// check.
///
/// # Errors
///
/// When the database query fails.
pub async fn online_count(db: &DatabaseConnection) -> ApiResult<i64> {
    let count = Entity::find()
        .filter(Column::Online.ne(0))
        .count(db)
        .await?;
    Ok(count.to_i64())
}
