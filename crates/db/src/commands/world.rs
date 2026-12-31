//! World-state rows: grand bosses, NPC respawns, ground items and the
//! global variable table.

use crate::{
    DbCommand, clear_ground_items, delete, insert_new, store_ground_items, update_by_id, upsert,
    warn_err,
};
use entities::entity::{
    airships, announcements, character_instance_time, global_variables, grandboss_data,
    itemsonground, npc_respawns, pets, underground_coliseum,
};
use entities::sea_orm::ActiveValue::Set;
use entities::sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait};

/// Run one of this module's `DbCommand`s; [`super::handle`] routes only
/// those here.
pub(super) async fn handle(db: &DatabaseConnection, cmd: DbCommand) {
    let written = match cmd {
        DbCommand::StoreGrandBoss { boss } => {
            use grandboss_data::Column;
            let cols = [
                (Column::LocX, boss.loc_x.into()),
                (Column::LocY, boss.loc_y.into()),
                (Column::LocZ, boss.loc_z.into()),
                (Column::Heading, boss.heading.into()),
                (Column::RespawnTime, boss.respawn_time.into()),
                (Column::CurrentHp, boss.current_hp.into()),
                (Column::CurrentMp, boss.current_mp.into()),
                (Column::Status, boss.status.into()),
            ];
            update_by_id::<grandboss_data::Entity>(db, boss.boss_id, cols).await
        }
        DbCommand::DeletePetRow { collar_object_id } => {
            let row = pets::Entity::delete_by_id(collar_object_id);
            row.exec(db).await.map(drop)
        }
        DbCommand::StoreGroundItems { items } => return store_ground_items(db, &items).await,
        DbCommand::ClearGroundItems => return clear_ground_items(db).await,
        DbCommand::DeleteGroundItem { object_id } => {
            let row = itemsonground::Entity::delete_by_id(object_id);
            row.exec(db).await.map(drop)
        }
        DbCommand::StoreNpcRespawn {
            npc_id,
            x,
            y,
            z,
            heading,
            respawn_time,
            cur_hp,
            cur_mp,
        } => {
            let row = npc_respawns::Model {
                id: npc_id,
                x,
                y,
                z,
                heading,
                respawn_time,
                current_hp: cur_hp,
                current_mp: cur_mp,
            };
            upsert(db, row).await
        }
        DbCommand::DeleteNpcRespawn { npc_id } => {
            let row = npc_respawns::Entity::delete_by_id(npc_id);
            row.exec(db).await.map(drop)
        }
        DbCommand::InsertInstanceTime {
            char_id,
            instance_id,
            time,
        } => {
            let row = character_instance_time::ActiveModel {
                char_id: Set(char_id),
                instance_id: Set(instance_id),
                time: Set(time),
            };
            insert_new(db, [row]).await
        }
        DbCommand::DeleteInstanceTime {
            char_id,
            instance_id,
        } => {
            use character_instance_time::Column;
            let row = [
                Column::CharId.eq(char_id),
                Column::InstanceId.eq(instance_id),
            ];
            delete::<character_instance_time::Entity>(db, row).await
        }
        DbCommand::SaveAirShip { owner_id, fuel } => {
            upsert(db, airships::Model { owner_id, fuel }).await
        }
        DbCommand::SaveGlobalVariable { var, value } => {
            let row = global_variables::Model {
                var,
                value: Some(value),
            };
            upsert(db, row).await
        }
        DbCommand::SaveUndergroundColiseum {
            arena_id,
            leader,
            wins,
        } => {
            let row = underground_coliseum::Model {
                arena_id,
                leader,
                wins,
            };
            upsert(db, row).await
        }
        DbCommand::SaveAnnouncement {
            id,
            kind,
            initial,
            delay,
            repeat,
            author,
            content,
        } => {
            let row = announcements::Model {
                id,
                r#type: kind,
                initial,
                delay,
                repeat,
                author,
                content,
            };
            upsert(db, row).await
        }
        DbCommand::DeleteAnnouncement { id } => {
            let row = announcements::Entity::delete_by_id(id);
            row.exec(db).await.map(drop)
        }
        DbCommand::DeleteGlobalVariable { var } => {
            let row = global_variables::Entity::delete_by_id(var);
            row.exec(db).await.map(drop)
        }
        DbCommand::StorePet { owner_id, row } => {
            if let Err(e) = crate::queries::character_store::upsert_pet(db, owner_id, &row).await {
                let what = format!("store pet {}", row.collar_object_id);
                crate::health::write_failed(&what, &e);
            }
            return;
        }
        _ => unreachable!("`db::commands::handle` routed a non-world command here"),
    };
    warn_err(written);
}
