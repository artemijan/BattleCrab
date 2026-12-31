//! `items` is strictly read-only here: live inventories are memory-first in the
//! game server.

use entities::entity::items::{Column, Entity, Model};
use entities::sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};

use crate::error::ApiResult;

pub const LOC_EQUIPPED: &str = "PAPERDOLL";
pub const LOC_INVENTORY: &str = "INVENTORY";
pub const LOC_WAREHOUSE: &str = "WAREHOUSE";

pub struct OwnedItem {
    pub object_id: i32,
    pub item_id: i32,
    pub count: i64,
    pub enchant: i32,
    pub loc: String,
    pub loc_data: i32,
}

fn to_owned_item(row: &Model) -> OwnedItem {
    OwnedItem {
        object_id: row.object_id,
        item_id: row.item_id.unwrap_or(0),
        count: row.count,
        enchant: row.enchant_level.unwrap_or(0),
        loc: row.loc.clone().unwrap_or_default(),
        loc_data: row.loc_data.unwrap_or(0),
    }
}

/// # Errors
///
/// When the database query fails.
pub async fn for_character(db: &DatabaseConnection, char_id: i32) -> ApiResult<Vec<OwnedItem>> {
    let rows = Entity::find()
        .filter(Column::OwnerId.eq(char_id))
        .filter(Column::Loc.is_in([LOC_EQUIPPED, LOC_INVENTORY, LOC_WAREHOUSE]))
        .all(db)
        .await?;
    Ok(rows.iter().map(to_owned_item).collect())
}
