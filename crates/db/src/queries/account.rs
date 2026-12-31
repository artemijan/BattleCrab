use super::load_or_empty;
use entities::entity;

use entities::sea_orm::DatabaseConnection;
use entities::sea_orm::{EntityTrait, QueryOrder};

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

pub(super) async fn load_account_vars(
    db: &DatabaseConnection,
    account: &str,
) -> Vec<(String, String)> {
    use entities::sea_orm::{ColumnTrait, QueryFilter};
    load_or_empty(
        db,
        entity::account_gsdata::Entity::find()
            .filter(entity::account_gsdata::Column::AccountName.eq(account)),
        |row| (row.var, row.value),
    )
    .await
}
pub(crate) async fn load_premium(db: &DatabaseConnection) -> Vec<(String, i64)> {
    load_or_empty(db, entity::account_premium::Entity::find(), |row| {
        (row.account_name.to_lowercase(), row.enddate)
    })
    .await
}
pub(crate) async fn load_buffer_schemes(db: &DatabaseConnection) -> Vec<(i32, String, Vec<i32>)> {
    load_or_empty(db, entity::buffer_schemes::Entity::find(), |row| {
        let skills = row
            .skills
            .split(',')
            .filter_map(|s| s.trim().parse::<i32>().ok())
            .collect();
        (row.object_id, row.scheme_name, skills)
    })
    .await
}
pub(crate) async fn load_favorites(
    db: &DatabaseConnection,
) -> Vec<(i32, i32, String, String, String)> {
    load_or_empty(
        db,
        entity::bbs_favorites::Entity::find()
            .order_by_desc(entity::bbs_favorites::Column::FavAddDate),
        |row| {
            (
                row.player_id,
                row.fav_id,
                row.fav_title,
                row.fav_bypass,
                row.fav_add_date,
            )
        },
    )
    .await
}
