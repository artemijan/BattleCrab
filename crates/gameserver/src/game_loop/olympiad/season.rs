use super::LEADER_BOARD_LIMIT;
use super::UNCLAIMED_POINTS_VAR;
use super::arm_comp_schedule;
use super::compute_heroes;
use super::fire_at;
use super::is_online;
use super::save_all;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::rows::OlympiadEomRow;
use db::DbCommand;
use db::HeroRow;
use network::server_packets as sp;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

const HERO_ITEM_IDS: [i32; 31] = [
    30392, 30393, 30394, 30395, 30396, 30397, 30398, 30399, 30400, 30401, 30402, 30403, 30404,
    30405, 30372, 30373, 6842, 6611, 6612, 6613, 6614, 6615, 6616, 6617, 6618, 6619, 6620, 6621,
    9388, 9389, 9390,
];

fn strip_hero_items(world: &mut World, hero: i32) {
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, hero) else {
        return;
    };
    let hero_items: Vec<(i32, i64)> = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&hero)
        .map_or_default(|inv| {
            inv.items()
                .iter()
                .filter(|it| {
                    world.item_is(
                        it.item_id,
                        data::item_data::template::ItemTemplate::is_hero_item,
                    )
                })
                .map(|it| (it.object_id, it.count))
                .collect()
        });
    for &(object_id, _) in &hero_items {
        crate::game_loop::items::unequip_if_worn(world, client_id, hero, object_id);
    }
    let spared = world
        .objects
        .get_component::<data::model::Player>(&hero)
        .is_some_and(|p| p.access_level > 0);
    if !spared {
        let changes: Vec<_> = hero_items
            .iter()
            .filter_map(|&(object_id, count)| {
                crate::game_loop::character::inventory::remove_inventory_item_change(
                    world, hero, object_id, count,
                )
            })
            .collect();
        if !changes.is_empty() {
            crate::game_loop::character::inventory::send_inventory_update(world, hero, &changes);
        }
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, hero);
}
fn compute_noble_ranks(world: &World) -> rustc_hash::FxHashMap<i32, u8> {
    let mut classified: Vec<(i32, (i32, i32, i32))> = world
        .olympiad
        .nobles
        .iter()
        .filter(|(_, n)| n.comp_done >= world.cfg.olympiad.min_matches_for_points)
        .map(|(&id, n)| (id, (n.points, n.comp_done, n.comp_won)))
        .collect();
    // Ties fall back to the character id, so ranks do not depend on map
    // iteration order.
    classified.sort_by_key(|&(id, key)| (std::cmp::Reverse(key), id));

    let total = classified.len().to_f64();
    let first = |part: f64| (total * part).round().to_usize();
    let mut r1 = first(0.01);
    let mut r2 = first(0.10);
    let mut r3 = first(0.25);
    let mut r4 = first(0.50);
    if r1 == 0 {
        r1 = 1;
        r2 += 1;
        r3 += 1;
        r4 += 1;
    }

    let mut ranks = rustc_hash::FxHashMap::default();
    for (i, (id, _)) in classified.iter().enumerate() {
        let place = i + 1;
        let rank = if place <= r1 {
            1
        } else if place <= r2 {
            2
        } else if place <= r3 {
            3
        } else if place <= r4 {
            4
        } else {
            5
        };
        ranks.insert(*id, rank);
    }
    ranks
}

fn olympiad_trade_point(
    world: &World,
    ranks: &rustc_hash::FxHashMap<i32, u8>,
    object_id: i32,
) -> i32 {
    let Some(&rank) = ranks.get(&object_id) else {
        return 0;
    };
    if world
        .olympiad
        .nobles
        .get(&object_id)
        .map_or(0, |n| n.points)
        == 0
    {
        return 0;
    }
    // The hero trade bonus goes with the crown, claimed or not.
    let hero = if world.olympiad.is_crowned(object_id) {
        world.cfg.olympiad.hero_points
    } else {
        0
    };
    let won = world
        .olympiad
        .nobles
        .get(&object_id)
        .is_some_and(|n| n.comp_won > 0);
    hero + world.cfg.olympiad.rank_points[rank.to_usize() - 1] + if won { 10 } else { 0 }
}

fn store_trade_points(world: &mut World) {
    let ranks = compute_noble_ranks(world);
    let ids: Vec<i32> = world.olympiad.nobles.keys().copied().collect();
    for oid in ids {
        let points = olympiad_trade_point(world, &ranks, oid);
        if points <= 0 {
            continue;
        }
        if let Some(n) = world.olympiad.nobles.get_mut(&oid) {
            n.points = 0;
        }
        if !crate::game_loop::helpers::set_player_var_int(world, oid, UNCLAIMED_POINTS_VAR, points)
        {
            let _ = world.db.send(DbCommand::StoreCharVar {
                char_id: oid,
                var: UNCLAIMED_POINTS_VAR.to_string(),
                value: points.to_string(),
            });
        }
    }
}

pub(crate) fn handle_olympiad_end(world: &mut World) {
    if world.olympiad.period != 0 {
        return;
    }
    world.olympiad.period = 1;

    let old: Vec<i32> = world.olympiad.heroes.iter().map(|(id, _)| *id).collect();
    for id in old {
        if is_online(world, id) {
            crate::game_loop::admin::hero::set_hero(world, id, false);
            strip_hero_items(world, id);
        }
    }
    let _ = world.db.send(DbCommand::DeleteHeroItems {
        item_ids: HERO_ITEM_IDS.to_vec(),
    });
    // The new crown grants no status yet: each hero must claim it at the
    // Monument of Heroes.
    for (&char_id, n) in &world.olympiad.nobles {
        commons::audit::record(
            commons::audit::Category::Olympiad,
            serde_json::json!({
                "event": "noble",
                "name": n.name,
                "oid": char_id,
                "class_id": n.class_id,
                "comp_done": n.comp_done,
                "points": n.points,
            }),
        );
    }
    let heroes = compute_heroes(world);
    for &(char_id, class_id) in &heroes {
        commons::audit::record(
            commons::audit::Category::Olympiad,
            serde_json::json!({
                "event": "hero",
                "name": world.olympiad.nobles.get(&char_id).map(|n| n.name.clone()),
                "oid": char_id,
                "class_id": class_id,
            }),
        );
    }
    world.olympiad.heroes = heroes;
    world.olympiad.hero_info.clear();
    let crowned: Vec<i32> = world.olympiad.heroes.iter().map(|(id, _)| *id).collect();
    for id in crowned {
        let name = world
            .olympiad
            .nobles
            .get(&id)
            .map_or_default(|n| n.name.clone());
        let clan_id = clan_of_or_zero(world, id);
        world.olympiad.hero_info.insert(
            id,
            data::model::olympiad::HeroInfo {
                name,
                clan_id,
                message: String::new(),
            },
        );
    }
    tracing::info!(
        "Olympiad: round {} ended; {} heroes crowned.",
        world.olympiad.current_cycle,
        world.olympiad.heroes.len()
    );
    let hero_rows: Vec<HeroRow> = world
        .olympiad
        .heroes
        .iter()
        .map(|&(char_id, class_id)| {
            let count = world
                .olympiad
                .hero_counts
                .get(&char_id)
                .copied()
                .unwrap_or(0)
                + 1;
            world.olympiad.hero_counts.insert(char_id, count);
            let info = world.olympiad.hero_info.get(&char_id);
            HeroRow {
                char_id,
                class_id,
                count,
                name: info.map_or_default(|i| i.name.clone()),
                clan_id: info.map_or(0, |i| i.clan_id),
                message: info.map_or_default(|i| i.message.clone()),
                claimed: false,
            }
        })
        .collect();
    world.olympiad.claimed_heroes.clear();
    let _ = world.db.send(DbCommand::SaveHeroes { heroes: hero_rows });

    load_hero_fights(world);

    let announce = sp::system_message_with(
        sm_ids::ROUND_S1_OF_THE_OLYMPIAD_GAMES_HAS_NOW_ENDED,
        &[SmParam::Int(world.olympiad.current_cycle)],
    );
    world.broadcast_to_all_online(&announce);

    let now = commons::util::now_millis();
    let validation_period = world.cfg.olympiad.validation_period_ms;
    world.olympiad.validation_end = now + validation_period;
    save_all(world);
    // Must be queued after the olympiad save: the DB side copies the rows
    // already written.
    snapshot_eom(world);
    // Must run after the monthly snapshot: this spends the points the
    // leaderboard is frozen from.
    store_trade_points(world);
    save_all(world);
    world.scheduler.schedule(
        fire_at(world, validation_period),
        ScheduledTask::OlympiadValidationEnd,
    );
}

fn load_hero_fights(world: &mut World) {
    world.olympiad.hero_fights.clear();
    let _ = world.db.send(DbCommand::LoadHeroFights {
        char_ids: world.olympiad.heroes.iter().map(|&(id, _)| id).collect(),
    });
}

fn current_rows(world: &World) -> Vec<OlympiadEomRow> {
    world
        .olympiad
        .nobles
        .values()
        .map(|n| OlympiadEomRow {
            class_id: n.class_id,
            name: n.name.clone(),
            points: n.points,
            comp_done: n.comp_done,
            comp_won: n.comp_won,
        })
        .collect()
}

fn snapshot_eom(world: &mut World) {
    world.olympiad.eom_nobles = current_rows(world);
    let _ = world.db.send(DbCommand::SnapshotOlympiadEom);
}

pub(crate) fn class_leader_board(world: &World, class_id: i32) -> Vec<String> {
    let current;
    let nobles = if world.cfg.olympiad.show_monthly_winners {
        &world.olympiad.eom_nobles
    } else {
        current = current_rows(world);
        &current
    };
    let mut rows: Vec<&OlympiadEomRow> = nobles
        .iter()
        .filter(|n| {
            n.class_id == class_id && n.comp_done >= world.cfg.olympiad.min_matches_for_points
        })
        .collect();
    rows.sort_by(|a, b| {
        b.points
            .cmp(&a.points)
            .then(b.comp_done.cmp(&a.comp_done))
            .then(b.comp_won.cmp(&a.comp_won))
    });
    rows.into_iter()
        .take(LEADER_BOARD_LIMIT)
        .map(|n| n.name.clone())
        .collect()
}

pub(crate) fn handle_validation_end(world: &mut World) {
    world.olympiad.period = 0;
    world.olympiad.current_cycle += 1;
    world.olympiad.nobles.clear();
    let _ = world.db.send(DbCommand::DeleteOlympiadNobles);
    crate::game_loop::helpers::announce_to_all_online(
        world,
        "Olympiad Validation Period has ended",
    );
    let now = commons::util::now_millis();
    super::begin_round(world, now);
    save_all(world);
    tracing::info!(
        "Olympiad: validation ended; cycle {} begins.",
        world.olympiad.current_cycle
    );
    arm_comp_schedule(world, now);
    world.scheduler.schedule(
        fire_at(world, world.olympiad.olympiad_end - now),
        ScheduledTask::OlympiadEnd,
    );
}
