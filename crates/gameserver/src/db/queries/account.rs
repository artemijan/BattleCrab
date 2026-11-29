//! Per-account and per-player settings: account variables, premium, buffer
//! schemes and community-board favorites.

use models::entity;

use models::sea_orm::DatabaseConnection;
use models::sea_orm::{EntityTrait, QueryOrder};

/// Best-effort read of one `account_gsdata` variable (Java
/// `AccountVariables.restoreMe`). Returns `None` on a missing row or any error
/// (e.g. the table absent in a minimal test schema), mirroring Java's
/// catch-and-default-empty behaviour.
pub(super) async fn load_account_var(
    db: &DatabaseConnection,
    account: &str,
    var: &str,
) -> Option<String> {
    entity::account_gsdata::Entity::find_by_id((account.to_string(), var.to_string()))
        .one(db)
        .await
        .ok()
        .flatten()
        .map(|row| row.value)
}
/// Every `account_gsdata` row of `account` (Java `AccountVariables.restoreMe`),
/// best-effort like [`load_account_var`].
pub(super) async fn load_account_vars(
    db: &DatabaseConnection,
    account: &str,
) -> Vec<(String, String)> {
    use models::sea_orm::{ColumnTrait, QueryFilter};
    entity::account_gsdata::Entity::find()
        .filter(entity::account_gsdata::Column::AccountName.eq(account))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| (row.var, row.value))
        .collect()
}

/// The account's `collections` rows as `(collectionId, itemId, index)`,
/// ordered by index (Java `restoreCollections`).
pub(super) async fn load_collections(
    db: &DatabaseConnection,
    account: &str,
) -> Vec<(i32, i32, i32)> {
    use models::sea_orm::{ColumnTrait, QueryFilter, QueryOrder};
    entity::collections::Entity::find()
        .filter(entity::collections::Column::AccountName.eq(account))
        .order_by_asc(entity::collections::Column::Index)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| (row.collection_id, row.item_id, row.index))
        .collect()
}

/// The account's `relics` rows, by relic id (Java `restoreRelics`).
pub(super) async fn load_relics(
    db: &DatabaseConnection,
    account: &str,
) -> Vec<crate::db::RelicRow> {
    use models::sea_orm::{ColumnTrait, QueryFilter};
    entity::relics::Entity::find()
        .filter(entity::relics::Column::AccountName.eq(account))
        .order_by_asc(entity::relics::Column::RelicId)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| crate::db::RelicRow {
            relic_id: row.relic_id,
            level: row.relic_level,
            count: row.relic_count,
            index: row.relic_index,
            summon_time: row.relic_summon_time,
        })
        .collect()
}

/// The account's `relic_collections` rows, by collection id (Java
/// `restoreRelicCollections`).
pub(super) async fn load_relic_collections(
    db: &DatabaseConnection,
    account: &str,
) -> Vec<crate::db::RelicCollectionRow> {
    use models::sea_orm::{ColumnTrait, QueryFilter};
    entity::relic_collections::Entity::find()
        .filter(entity::relic_collections::Column::AccountName.eq(account))
        .order_by_asc(entity::relic_collections::Column::RelicCollectionId)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| crate::db::RelicCollectionRow {
            collection_id: row.relic_collection_id,
            relic_id: row.relic_id,
            level: row.relic_level,
            index: row.index,
        })
        .collect()
}

/// The account's `collection_favorites` ids (Java `restoreCollectionFavorites`).
pub(super) async fn load_collection_favorites(db: &DatabaseConnection, account: &str) -> Vec<i32> {
    use models::sea_orm::{ColumnTrait, QueryFilter};
    entity::collection_favorites::Entity::find()
        .filter(entity::collection_favorites::Column::AccountName.eq(account))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| row.collection_id)
        .collect()
}

/// Best-effort boot load of the whole `account_premium` table (Java
/// `PremiumManager` has no table-wide load; this port caches all rows so the
/// admin `//premium_*` commands work for offline accounts). Missing table → empty.
pub(crate) async fn load_premium(db: &DatabaseConnection) -> Vec<(String, i64)> {
    entity::account_premium::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| (row.account_name.to_lowercase(), row.enddate))
        .collect()
}
/// Boot load of the whole `rebirth_system` table: `(charId, rebirthCount,
/// selectedSkills)`. Java's `RebirthManager` reads it row by row on demand;
/// the port keeps it in memory. Missing table → empty.
pub(crate) async fn load_rebirths(db: &DatabaseConnection) -> Vec<(i32, i32, String)> {
    entity::rebirth_system::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| (row.char_id, row.rebirth_count, row.selected_skills))
        .collect()
}

/// Boot load of the whole `buffer_schemes` table (Java `SchemeBufferTable.load`).
/// `skills` is stored comma-joined; parse it here, drop empties. Availability
/// filtering (skills still in the buffer table) happens on the game thread,
/// where the datapack lives. Missing table → empty.
pub(crate) async fn load_buffer_schemes(db: &DatabaseConnection) -> Vec<(i32, String, Vec<i32>)> {
    entity::buffer_schemes::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| {
            let skills = row
                .skills
                .split(',')
                .filter_map(|s| s.trim().parse::<i32>().ok())
                .collect();
            (row.object_id, row.scheme_name, skills)
        })
        .collect()
}
/// Boot load of the whole `bbs_favorites` table (Java `FavoriteBoard` loads it
/// per-player on `_bbsgetfav`; this port caches all rows at boot like the
/// buffer schemes). `ORDER BY favAddDate DESC` matches Java's list order.
/// Missing table → empty.
pub(crate) async fn load_favorites(
    db: &DatabaseConnection,
) -> Vec<(i32, i32, String, String, String)> {
    entity::bbs_favorites::Entity::find()
        .order_by_desc(entity::bbs_favorites::Column::FavAddDate)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|row| {
            (
                row.player_id,
                row.fav_id,
                row.fav_title,
                row.fav_bypass,
                row.fav_add_date,
            )
        })
        .collect()
}
