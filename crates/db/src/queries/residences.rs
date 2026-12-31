use super::super::CursedWeaponRow;
use super::super::ManorRow;
use super::super::ResidenceFunctionRow;
use super::super::SiegeClanRow;
use super::load_or_empty;
use data::model::manor::{CropProcure, SeedProduction};
use entities::entity;

use entities::sea_orm::DatabaseConnection;
use entities::sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder};

pub(crate) async fn load_cursed_weapons(db: &DatabaseConnection) -> Vec<CursedWeaponRow> {
    load_or_empty(db, entity::cursed_weapons::Entity::find(), |r| {
        CursedWeaponRow {
            item_id: r.item_id,
            char_id: r.char_id,
            player_reputation: r.player_reputation.unwrap_or(0),
            player_pk_kills: r.player_pk_kills.unwrap_or(0),
            nb_kills: r.nb_kills.unwrap_or(0),
            end_time: r.end_time,
        }
    })
    .await
}
pub(crate) async fn load_hired_siege_guards(
    db: &DatabaseConnection,
) -> Vec<(i32, data::model::siege::SiegeSpawn)> {
    load_guards_where(db, 1)
        .await
        .into_iter()
        .map(|(castle_id, g)| (castle_id, g.spawn))
        .collect()
}
pub(crate) async fn load_siege_guards(
    db: &DatabaseConnection,
) -> Vec<(i32, data::model::siege::StationedGuard)> {
    load_guards_where(db, 0).await
}
async fn load_guards_where(
    db: &DatabaseConnection,
    is_hired: i32,
) -> Vec<(i32, data::model::siege::StationedGuard)> {
    load_or_empty(
        db,
        entity::castle_siege_guards::Entity::find()
            .filter(entity::castle_siege_guards::Column::IsHired.eq(is_hired)),
        |r| {
            (
                r.castle_id,
                data::model::siege::StationedGuard {
                    spawn: data::model::siege::SiegeSpawn {
                        npc_id: r.npc_id,
                        x: r.x,
                        y: r.y,
                        z: r.z,
                        heading: r.heading,
                    },
                    respawn_delay: r.respawn_delay,
                },
            )
        },
    )
    .await
}
pub(crate) async fn load_siege_clans(db: &DatabaseConnection) -> Vec<SiegeClanRow> {
    load_or_empty(db, entity::siege_clans::Entity::find(), |r| SiegeClanRow {
        castle_id: r.castle_id,
        clan_id: r.clan_id,
        kind: r.r#type.unwrap_or(0),
    })
    .await
}
pub(crate) async fn load_manor(
    db: &DatabaseConnection,
) -> (Vec<ManorRow<SeedProduction>>, Vec<ManorRow<CropProcure>>) {
    let mut production = Vec::new();
    let rows = entity::castle_manor_production::Entity::find().all(db);
    for r in rows.await.unwrap_or_default() {
        production.push(ManorRow {
            castle_id: r.castle_id,
            next_period: r.next_period != 0,
            line: SeedProduction {
                seed_id: r.seed_id,
                amount: r.amount.into(),
                price: r.price.into(),
                start_amount: r.start_amount.into(),
            },
        });
    }
    let mut procure = Vec::new();
    let rows = entity::castle_manor_procure::Entity::find().all(db);
    for r in rows.await.unwrap_or_default() {
        procure.push(ManorRow {
            castle_id: r.castle_id,
            next_period: r.next_period != 0,
            line: CropProcure {
                crop_id: r.crop_id,
                amount: r.amount.into(),
                price: r.price.into(),
                start_amount: r.start_amount.into(),
                reward_type: r.reward_type,
            },
        });
    }
    (production, procure)
}
pub(crate) async fn load_residence_functions(db: &DatabaseConnection) -> Vec<ResidenceFunctionRow> {
    load_or_empty(db, entity::residence_functions::Entity::find(), |r| {
        ResidenceFunctionRow {
            residence_id: r.residence_id,
            func_id: r.id,
            level: r.level,
            expiration: r.expiration,
        }
    })
    .await
}
pub(crate) async fn load_forts(
    db: &DatabaseConnection,
) -> (Vec<data::model::fort::Fort>, Vec<(i32, i32)>) {
    use data::model::castle::CastleFunc;
    use data::model::fort::{Fort, FortGuard};
    use data::model::siege::SiegeSpawn;

    let mut forts: Vec<Fort> = load_or_empty(
        db,
        entity::fort::Entity::find().order_by_asc(entity::fort::Column::Id),
        |r| Fort {
            id: r.id,
            name: r.name,
            siege_date: r.siege_date,
            last_owned_time: r.last_owned_time,
            owner_id: r.owner,
            fort_type: r.fort_type,
            state: r.state,
            castle_id: r.castle_id,
            supply_level: r.supply_lv_l,
            ..Default::default()
        },
    )
    .await;
    let mut with_fort = |id: i32, f: &mut dyn FnMut(&mut Fort)| {
        if let Some(fort) = forts.iter_mut().find(|fort| fort.id == id) {
            f(fort);
        }
    };
    for r in entity::fort_functions::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
    {
        with_fort(r.fort_id, &mut |fort| {
            fort.functions.insert(
                r.r#type,
                CastleFunc {
                    level: r.lvl,
                    lease: r.lease.into(),
                    rate_ms: r.rate,
                    end_time: r.end_time,
                },
            );
        });
    }
    for r in entity::fort_doorupgrade::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
    {
        with_fort(r.fort_id, &mut |fort| {
            fort.door_hp.insert(r.door_id, r.hp);
        });
    }
    for r in entity::fort_spawnlist::Entity::find()
        .order_by_asc(entity::fort_spawnlist::Column::Id)
        .all(db)
        .await
        .unwrap_or_default()
    {
        let spawn = SiegeSpawn {
            npc_id: r.npc_id,
            x: r.x,
            y: r.y,
            z: r.z,
            heading: r.heading,
        };
        with_fort(r.fort_id, &mut |fort| match r.spawn_type {
            0 => fort.spawns.residents.push(spawn),
            1 => fort.spawns.commanders.push(spawn),
            2 => fort.spawns.merchants.push(spawn),
            3 => fort.spawns.envoys.push((spawn, r.castle_id)),
            _ => {}
        });
    }
    for r in entity::fort_siege_guards::Entity::find()
        .order_by_asc(entity::fort_siege_guards::Column::Id)
        .all(db)
        .await
        .unwrap_or_default()
    {
        with_fort(r.fort_id, &mut |fort| {
            fort.spawns.guards.push(FortGuard {
                spawn: SiegeSpawn {
                    npc_id: r.npc_id,
                    x: r.x,
                    y: r.y,
                    z: r.z,
                    heading: r.heading,
                },
                respawn_delay: r.respawn_delay,
            });
        });
    }
    let clans = load_or_empty(db, entity::fortsiege_clans::Entity::find(), |r| {
        (r.fort_id, r.clan_id)
    })
    .await;
    (forts, clans)
}
pub(crate) async fn load_castle_functions(
    db: &DatabaseConnection,
) -> Vec<(i32, i32, data::model::castle::CastleFunc)> {
    load_or_empty(db, entity::castle_functions::Entity::find(), |r| {
        (
            r.castle_id,
            r.r#type,
            data::model::castle::CastleFunc {
                level: r.lvl,
                lease: r.lease.into(),
                rate_ms: r.rate,
                end_time: r.end_time,
            },
        )
    })
    .await
}

pub(crate) async fn load_castles(db: &DatabaseConnection) -> Vec<data::model::castle::Castle> {
    load_or_empty(
        db,
        entity::castle::Entity::find().order_by_asc(entity::castle::Column::Id),
        |r| data::model::castle::Castle {
            id: r.id,
            name: r.name,
            side: r.side.parse().unwrap_or_default(),
            ticket_buy_count: r.ticket_buy_count,
            show_npc_crest: r.show_npc_crest == "true",
            // Not stored: a restart clears it.
            first_mid_victory: false,
            // A missing value counts as true.
            time_registration_over: r.reg_time_over != "false",
            siege_time_registration_end: r.reg_time_end,
            siege_date: r.siege_date,
            treasury: r.treasury,
        },
    )
    .await
}
