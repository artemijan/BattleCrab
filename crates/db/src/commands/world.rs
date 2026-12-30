//! World-state rows: grand bosses, NPC respawns, ground items and the
//! global variable table.

use super::super::DbCommand;
use super::super::clear_ground_items;
use super::super::store_ground_items;
use super::super::warn_err;
use entities::entity;
use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::DatabaseConnection;
use entities::sea_orm::sea_query::OnConflict;
use entities::sea_orm::{ColumnTrait, EntityTrait, QueryFilter};

/// Run one of this module's `DbCommand`s; [`super::handle`] routes only
/// those here.
pub(super) async fn handle(db: &DatabaseConnection, cmd: DbCommand) {
    match cmd {
        DbCommand::StoreGrandBoss { boss } => store_grand_boss(db, boss).await,
        DbCommand::DeletePetRow { collar_object_id } => delete_pet_row(db, collar_object_id).await,
        DbCommand::StoreGroundItems { items } => store_ground_items(db, &items).await,
        DbCommand::ClearGroundItems => clear_ground_items(db).await,
        DbCommand::DeleteGroundItem { object_id } => delete_ground_item(db, object_id).await,
        DbCommand::StoreNpcRespawn {
            npc_id,
            x,
            y,
            z,
            heading,
            respawn_time,
            cur_hp,
            cur_mp,
        } => store_npc_respawn(db, npc_id, x, y, z, heading, respawn_time, cur_hp, cur_mp).await,
        DbCommand::DeleteNpcRespawn { npc_id } => delete_npc_respawn(db, npc_id).await,
        DbCommand::InsertInstanceTime {
            char_id,
            instance_id,
            time,
        } => insert_instance_time(db, char_id, instance_id, time).await,
        DbCommand::DeleteInstanceTime {
            char_id,
            instance_id,
        } => delete_instance_time(db, char_id, instance_id).await,
        DbCommand::SaveAirShip { owner_id, fuel } => save_air_ship(db, owner_id, fuel).await,
        DbCommand::SaveGlobalVariable { var, value } => save_global_variable(db, var, value).await,
        DbCommand::SaveUndergroundColiseum {
            arena_id,
            leader,
            wins,
        } => save_underground_coliseum(db, arena_id, leader, wins).await,
        DbCommand::SaveAnnouncement {
            id,
            kind,
            initial,
            delay,
            repeat,
            author,
            content,
        } => save_announcement(db, id, kind, initial, delay, repeat, author, content).await,
        DbCommand::DeleteAnnouncement { id } => delete_announcement(db, id).await,
        DbCommand::DeleteGlobalVariable { var } => delete_global_variable(db, var).await,
        DbCommand::StorePet { owner_id, row } => {
            if let Err(e) = crate::queries::character_store::upsert_pet(db, owner_id, &row).await {
                crate::health::writes_failed().incr();
                tracing::warn!("DB thread: store pet {} failed: {e}", row.collar_object_id);
            }
        }
        _ => unreachable!("`db::commands::handle` routed a non-world command here"),
    }
}

pub(super) async fn delete_ground_item(db: &DatabaseConnection, object_id: i32) {
    warn_err(
        entity::itemsonground::Entity::delete_by_id(object_id)
            .exec(db)
            .await,
    );
}

pub(super) async fn store_grand_boss(
    db: &DatabaseConnection,
    boss: data::model::grand_boss::GrandBoss,
) {
    warn_err(
        entity::grandboss_data::Entity::update_many()
            .col_expr(entity::grandboss_data::Column::LocX, boss.loc_x.into())
            .col_expr(entity::grandboss_data::Column::LocY, boss.loc_y.into())
            .col_expr(entity::grandboss_data::Column::LocZ, boss.loc_z.into())
            .col_expr(entity::grandboss_data::Column::Heading, boss.heading.into())
            .col_expr(
                entity::grandboss_data::Column::RespawnTime,
                boss.respawn_time.into(),
            )
            .col_expr(
                entity::grandboss_data::Column::CurrentHp,
                boss.current_hp.into(),
            )
            .col_expr(
                entity::grandboss_data::Column::CurrentMp,
                boss.current_mp.into(),
            )
            .col_expr(entity::grandboss_data::Column::Status, boss.status.into())
            .filter(entity::grandboss_data::Column::BossId.eq(boss.boss_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn delete_pet_row(db: &DatabaseConnection, collar_object_id: i32) {
    warn_err(
        entity::pets::Entity::delete_by_id(collar_object_id)
            .exec(db)
            .await,
    );
}

pub(super) async fn store_npc_respawn(
    db: &DatabaseConnection,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
    respawn_time: i64,
    cur_hp: f64,
    cur_mp: f64,
) {
    warn_err(
        entity::npc_respawns::Entity::insert(entity::npc_respawns::ActiveModel {
            id: Set(npc_id),
            x: Set(x),
            y: Set(y),
            z: Set(z),
            heading: Set(heading),
            respawn_time: Set(respawn_time),
            current_hp: Set(cur_hp),
            current_mp: Set(cur_mp),
        })
        .on_conflict(
            OnConflict::column(entity::npc_respawns::Column::Id)
                .update_columns([
                    entity::npc_respawns::Column::X,
                    entity::npc_respawns::Column::Y,
                    entity::npc_respawns::Column::Z,
                    entity::npc_respawns::Column::Heading,
                    entity::npc_respawns::Column::RespawnTime,
                    entity::npc_respawns::Column::CurrentHp,
                    entity::npc_respawns::Column::CurrentMp,
                ])
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn delete_npc_respawn(db: &DatabaseConnection, npc_id: i32) {
    warn_err(
        entity::npc_respawns::Entity::delete_by_id(npc_id)
            .exec(db)
            .await,
    );
}

pub(super) async fn insert_instance_time(
    db: &DatabaseConnection,
    char_id: i32,
    instance_id: i32,
    time: i64,
) {
    use entity::character_instance_time as cit;
    warn_err(
        cit::Entity::insert(cit::ActiveModel {
            char_id: Set(char_id),
            instance_id: Set(instance_id),
            time: Set(time),
        })
        .on_conflict(
            OnConflict::columns([cit::Column::CharId, cit::Column::InstanceId])
                .do_nothing()
                .to_owned(),
        )
        .exec_without_returning(db)
        .await,
    );
}

pub(super) async fn delete_instance_time(db: &DatabaseConnection, char_id: i32, instance_id: i32) {
    use entity::character_instance_time as cit;
    warn_err(
        cit::Entity::delete_many()
            .filter(cit::Column::CharId.eq(char_id))
            .filter(cit::Column::InstanceId.eq(instance_id))
            .exec(db)
            .await,
    );
}

pub(super) async fn save_air_ship(db: &DatabaseConnection, owner_id: i32, fuel: i32) {
    warn_err(
        entity::airships::Entity::insert(entity::airships::ActiveModel {
            owner_id: Set(owner_id),
            fuel: Set(fuel),
        })
        .on_conflict(
            OnConflict::column(entity::airships::Column::OwnerId)
                .update_column(entity::airships::Column::Fuel)
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn delete_global_variable(db: &DatabaseConnection, var: String) {
    warn_err(
        entity::global_variables::Entity::delete_by_id(var)
            .exec(db)
            .await,
    );
}

pub(super) async fn save_underground_coliseum(
    db: &DatabaseConnection,
    arena_id: i32,
    leader: String,
    wins: i32,
) {
    use entity::underground_coliseum::{ActiveModel, Column, Entity};
    warn_err(
        Entity::insert(ActiveModel {
            arena_id: Set(arena_id),
            leader: Set(leader),
            wins: Set(wins),
        })
        .on_conflict(
            OnConflict::column(Column::ArenaId)
                .update_columns([Column::Leader, Column::Wins])
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn save_announcement(
    db: &DatabaseConnection,
    id: i32,
    kind: i32,
    initial: i64,
    delay: i64,
    repeat: i32,
    author: String,
    content: String,
) {
    use entity::announcements::{ActiveModel, Column, Entity};
    warn_err(
        Entity::insert(ActiveModel {
            id: Set(id),
            r#type: Set(kind),
            initial: Set(initial),
            delay: Set(delay),
            repeat: Set(repeat),
            author: Set(author),
            content: Set(content),
        })
        .on_conflict(
            OnConflict::column(Column::Id)
                .update_columns([
                    Column::Type,
                    Column::Initial,
                    Column::Delay,
                    Column::Repeat,
                    Column::Author,
                    Column::Content,
                ])
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}

pub(super) async fn delete_announcement(db: &DatabaseConnection, id: i32) {
    warn_err(
        entity::announcements::Entity::delete_by_id(id)
            .exec(db)
            .await,
    );
}

pub(super) async fn save_global_variable(db: &DatabaseConnection, var: String, value: String) {
    warn_err(
        entity::global_variables::Entity::insert(entity::global_variables::ActiveModel {
            var: Set(var),
            value: Set(Some(value)),
        })
        .on_conflict(
            OnConflict::column(entity::global_variables::Column::Var)
                .update_column(entity::global_variables::Column::Value)
                .to_owned(),
        )
        .exec(db)
        .await,
    );
}
