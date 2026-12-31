use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{hp_pair, send_message};
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::stats::{PlayerVitals, Vitals};

use crate::game_loop::helpers::client_for_player;

pub(crate) const TICK_PERIOD: u64 = 10;

pub(crate) fn handle_voiced(world: &mut World, client_id: u32, player_oid: i32, command: &str) {
    let cfg = &world.cfg.auto_potions;
    if !cfg.enabled {
        return;
    }
    let level = world
        .objects
        .get_component::<Player>(&player_oid)
        .map_or(0, |p| p.level);
    if level < cfg.minimum_level {
        let text = format!(
            "You need to be at least {} to use auto potions.",
            cfg.minimum_level
        );
        send_message(world, client_id, &text);
        return;
    }
    match command {
        "apon" | "potionon" => {
            world.auto_potion_players.insert(player_oid);
            send_message(world, client_id, "Auto potions is enabled.");
        }
        _ => {
            world.auto_potion_players.remove(&player_oid);
            send_message(world, client_id, "Auto potions is disabled.");
        }
    }
}

pub(crate) fn tick(world: &mut World) {
    if !world.cfg.auto_potions.enabled || world.auto_potion_players.is_empty() {
        return;
    }
    let cfg = world.cfg.auto_potions.clone();
    let players: Vec<i32> = world.auto_potion_players.iter().copied().collect();
    for player_oid in players {
        // A player who is dead (or faking death), offline or barred by the
        // Olympiad is dropped, not skipped, and has to type `.apon` again.
        let alive = world.objects.has_component::<Vitals>(&player_oid)
            && !crate::game_loop::helpers::is_alike_dead(world, player_oid);
        let online = client_for_player(world, player_oid).is_some();
        let in_oly = world.olympiad.in_mode.contains(&player_oid);
        if !alive || !online || (!world.cfg.auto_potions.in_olympiad && in_oly) {
            world.auto_potion_players.remove(&player_oid);
            continue;
        }
        run_for_player(world, player_oid, &cfg);
    }
}

fn run_for_player(world: &mut World, player_oid: i32, cfg: &data::config::AutoPotionsConfig) {
    let hp = hp_pair(world, player_oid);
    let mp = world
        .objects
        .get_component::<Vitals>(&player_oid)
        .map(|v| (v.cur_mp, f64::from(v.max_mp)));
    let cp = world
        .objects
        .get_component::<PlayerVitals>(&player_oid)
        .map(|v| (v.cur_cp, f64::from(v.max_cp)));

    let mut carries_any = false;
    for (pool, label, pools) in [
        (&cfg.hp, "HP", hp),
        (&cfg.cp, "CP", cp),
        (&cfg.mp, "MP", mp),
    ] {
        let (Some((current, max)), true) = (pools, pool.enabled) else {
            continue;
        };
        let below = max > 0.0 && (current / max) * 100.0 < f64::from(pool.percentage);
        // Success means a listed potion is carried, not drunk: a player with
        // none is told "out of potions" every second, one at full health with
        // potions stays quiet.
        for &item_id in &pool.item_ids {
            let Some(item_object_id) = inventory::carried_item(world, player_oid, item_id) else {
                continue;
            };
            carries_any = true;
            if below {
                let _ = crate::game_loop::items::use_item_by_object_id(
                    world,
                    player_oid,
                    item_object_id,
                );
                if let Some(cid) = client_for_player(world, player_oid) {
                    send_message(world, cid, &format!("Auto potion: Restored {label}."));
                }
                break;
            }
        }
    }
    if !carries_any && let Some(cid) = client_for_player(world, player_oid) {
        send_message(world, cid, "Auto potion: You are out of potions!");
    }
}

pub(crate) fn remove(world: &mut World, player_oid: i32) {
    world.auto_potion_players.remove(&player_oid);
}
