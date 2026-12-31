//! Monster Derby Track reads.

use super::load_or_empty;
use entities::entity;

use entities::sea_orm::DatabaseConnection;
use entities::sea_orm::{EntityTrait, QueryOrder};

/// Every Monster Race history record, oldest first (Java `MonsterRace
/// .loadHistory` — also fixes the current race number by the row count).
pub(crate) async fn load_mdt_history(
    db: &DatabaseConnection,
) -> Vec<data::model::monster_race::HistoryInfo> {
    load_or_empty(
        db,
        entity::mdt_history::Entity::find().order_by_asc(entity::mdt_history::Column::RaceId),
        |row| data::model::monster_race::HistoryInfo {
            race_id: row.race_id,
            first: row.first.unwrap_or(0),
            second: row.second.unwrap_or(0),
            odd_rate: row.odd_rate.unwrap_or(0.0),
        },
    )
    .await
}
