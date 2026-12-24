//! Castle, siege, clan-hall, manor and cursed-weapon reads.

use super::super::ClanHallBidRow;
use super::super::ClanHallRow;
use super::super::CursedWeaponRow;
use super::super::ManorProcureRow;
use super::super::ManorProductionRow;
use super::super::ResidenceFunctionRow;
use super::super::SiegeClanRow;
use models::entity;

use models::sea_orm::DatabaseConnection;
use models::sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder};

/// `CursedWeaponsManager.restore`: every `cursed_weapons` state row.
pub(crate) async fn load_cursed_weapons(db: &DatabaseConnection) -> Vec<CursedWeaponRow> {
    entity::cursed_weapons::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| CursedWeaponRow {
            item_id: r.item_id,
            char_id: r.char_id,
            player_reputation: r.player_reputation.unwrap_or(0),
            player_pk_kills: r.player_pk_kills.unwrap_or(0),
            nb_kills: r.nb_kills.unwrap_or(0),
            end_time: r.end_time,
        })
        .collect()
}
/// The **hired** mercenaries (`castle_siege_guards WHERE isHired=1`) — the
/// postings the owning clan paid for between sieges.
pub(crate) async fn load_hired_siege_guards(
    db: &DatabaseConnection,
) -> Vec<(i32, crate::model::siege::SiegeSpawn)> {
    load_guards_where(db, 1)
        .await
        .into_iter()
        .map(|(castle_id, g)| (castle_id, g.spawn))
        .collect()
}
/// The stationed siege guards (`castle_siege_guards WHERE isHired=0`) — the
/// non-mercenary garrison spawned at siege start, with each row's
/// `respawnDelay`.
pub(crate) async fn load_siege_guards(
    db: &DatabaseConnection,
) -> Vec<(i32, crate::model::siege::StationedGuard)> {
    load_guards_where(db, 0).await
}
async fn load_guards_where(
    db: &DatabaseConnection,
    is_hired: i32,
) -> Vec<(i32, crate::model::siege::StationedGuard)> {
    entity::castle_siege_guards::Entity::find()
        .filter(entity::castle_siege_guards::Column::IsHired.eq(is_hired))
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| {
            (
                r.castle_id,
                crate::model::siege::StationedGuard {
                    spawn: crate::model::siege::SiegeSpawn {
                        npc_id: r.npc_id,
                        x: r.x,
                        y: r.y,
                        z: r.z,
                        heading: r.heading,
                    },
                    respawn_delay: r.respawn_delay,
                },
            )
        })
        .collect()
}
/// `Siege.loadSiegeClan`: every `siege_clans` row.
pub(crate) async fn load_siege_clans(db: &DatabaseConnection) -> Vec<SiegeClanRow> {
    entity::siege_clans::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| SiegeClanRow {
            castle_id: r.castle_id,
            clan_id: r.clan_id,
            kind: r.r#type.unwrap_or(0),
        })
        .collect()
}
/// `CastleManorManager.loadDb`: the `castle_manor_production` rows (seeds the
/// manor sells). Missing table → empty (the manor is simply unset).
pub(crate) async fn load_manor_production(db: &DatabaseConnection) -> Vec<ManorProductionRow> {
    entity::castle_manor_production::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| ManorProductionRow {
            castle_id: r.castle_id,
            seed_id: r.seed_id,
            amount: r.amount.into(),
            start_amount: r.start_amount.into(),
            price: r.price.into(),
            next_period: r.next_period != 0,
        })
        .collect()
}
/// `CastleManorManager.loadDb`: the `castle_manor_procure` rows (crops the manor
/// buys). Missing table → empty.
pub(crate) async fn load_manor_procure(db: &DatabaseConnection) -> Vec<ManorProcureRow> {
    entity::castle_manor_procure::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| ManorProcureRow {
            castle_id: r.castle_id,
            crop_id: r.crop_id,
            amount: r.amount.into(),
            start_amount: r.start_amount.into(),
            price: r.price.into(),
            reward_type: r.reward_type,
            next_period: r.next_period != 0,
        })
        .collect()
}
/// The `clanhall` table — persisted hall ownership (id → owner/paidUntil).
pub(crate) async fn load_clan_hall_owners(db: &DatabaseConnection) -> Vec<ClanHallRow> {
    entity::clanhall::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| ClanHallRow {
            id: r.id,
            owner_id: r.owner_id,
            paid_until: r.paid_until,
        })
        .collect()
}
/// The `clanhall_auctions_bidders` table — the live auction bids.
pub(crate) async fn load_clan_hall_bidders(db: &DatabaseConnection) -> Vec<ClanHallBidRow> {
    entity::clanhall_auctions_bidders::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| ClanHallBidRow {
            hall_id: r.clan_hall_id,
            clan_id: r.clan_id,
            bid: r.bid,
            bid_time: r.bid_time,
        })
        .collect()
}
/// The `residence_functions` table — active hall function upgrades.
pub(crate) async fn load_residence_functions(db: &DatabaseConnection) -> Vec<ResidenceFunctionRow> {
    entity::residence_functions::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| ResidenceFunctionRow {
            residence_id: r.residence_id,
            func_id: r.id,
            level: r.level,
            expiration: r.expiration,
        })
        .collect()
}
/// `Fort.load` and its siblings: every fortress with its functions, door
/// upgrades and spawns, and the clans registered against each.
pub(crate) async fn load_forts(
    db: &DatabaseConnection,
) -> (Vec<crate::model::fort::Fort>, Vec<(i32, i32)>) {
    use crate::model::castle::CastleFunc;
    use crate::model::fort::{Fort, FortGuard};
    use crate::model::siege::SiegeSpawn;

    let mut forts: Vec<Fort> = entity::fort::Entity::find()
        .order_by_asc(entity::fort::Column::Id)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| Fort {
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
        })
        .collect();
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
    let clans = entity::fortsiege_clans::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.fort_id, r.clan_id))
        .collect();
    (forts, clans)
}
/// `Castle.loadFunctions`: every rented castle function.
pub(crate) async fn load_castle_functions(
    db: &DatabaseConnection,
) -> Vec<(i32, i32, crate::model::castle::CastleFunc)> {
    entity::castle_functions::Entity::find()
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| {
            (
                r.castle_id,
                r.r#type,
                crate::model::castle::CastleFunc {
                    level: r.lvl,
                    lease: r.lease.into(),
                    rate_ms: r.rate,
                    end_time: r.end_time,
                },
            )
        })
        .collect()
}

pub(crate) async fn load_castles(db: &DatabaseConnection) -> Vec<crate::model::castle::Castle> {
    entity::castle::Entity::find()
        .order_by_asc(entity::castle::Column::Id)
        .all(db)
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|r| crate::model::castle::Castle {
            id: r.id,
            name: r.name,
            side: crate::model::castle::CastleSide::from_string(&r.side).unwrap_or_default(),
            ticket_buy_count: r.ticket_buy_count,
            show_npc_crest: r.show_npc_crest == "true",
            // Runtime-only in Java too — a restart clears it.
            first_mid_victory: false,
            // `regTimeOver` is an enum('true','false'); default (missing) is true.
            time_registration_over: r.reg_time_over != "false",
            siege_time_registration_end: r.reg_time_end,
            siege_date: r.siege_date,
            treasury: r.treasury,
        })
        .collect()
}
