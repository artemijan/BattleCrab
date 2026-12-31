use crate::game_loop::helpers::send_to_client;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::time::MILLIS_PER_MINUTE;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::GameData;
use data::model::Player;
use data::model::components::skills::SkillBook;
use data::model::components::space::Position;
use data::model::inventory::Inventory;
use network::server_packets::{self, SmParam, sm_ids};

use crate::game_loop::admin::cursed_weapons::{activate, end_of_life, idx_by_item, now_millis};
use crate::game_loop::character::inventory;
use crate::game_loop::items::ground_items::{DropSource, despawn_ground_item, spawn_ground_item};
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::npc_template;
use crate::game_loop::space::position::region_cell_of;

pub(crate) fn from_config(data: &GameData) -> Vec<data::model::cursed_weapon::CursedWeapon> {
    data.cursed_weapons
        .weapons
        .iter()
        .cloned()
        .map(|mut cw| {
            // At least 1: a 0 from an unloaded skill table would clamp every
            // stage away.
            cw.skill_max_level = data.skill_data.max_level(cw.skill_id).max(1);
            cw
        })
        .collect()
}

/// Drop rates are out of 100000, so 50 is 0.05%.
const DROP_RATE_SCALE: i32 = 100_000;

/// Raid bosses roll for a cursed weapon too, and so does a looter who already
/// wields one.
pub(crate) fn on_monster_killed(world: &mut World, monster_oid: i32, looter: i32) {
    if world.cursed_weapons.is_empty() || !world.objects.has_component::<Player>(&looter) {
        return;
    }
    let excluded = npc_template(world, monster_oid).is_none_or(|t| {
        !t.is_attackable_class()
            || matches!(
                t.type_name.as_str(),
                "Defender" | "Guard" | "GrandBoss" | "FeedableBeast" | "FortCommander"
            )
    });
    if excluded {
        return;
    }
    for idx in 0..world.cursed_weapons.len() {
        if world.cursed_weapons[idx].is_active() {
            continue;
        }
        let drop_rate = world.cursed_weapons[idx].drop_rate;
        if world.roll(DROP_RATE_SCALE) < drop_rate {
            drop_weapon(world, idx, monster_oid, looter);
            break;
        }
    }
}

fn drop_weapon(world: &mut World, idx: usize, monster_oid: i32, looter: i32) {
    let (item_id, duration) = {
        let cw = &world.cursed_weapons[idx];
        (cw.item_id, cw.duration)
    };
    let Some(npc_pos) = maybe_position(world, monster_oid) else {
        return;
    };
    let (x, y, z) = crate::game_loop::items::ground_items::npc_drop_spot(world, &npc_pos);
    let oid = spawn_ground_item(
        world,
        item_id,
        1,
        0,
        x,
        y,
        z,
        monster_oid,
        DropSource::CursedWeapon,
    );
    crate::game_loop::items::ground_items::reserve_for(
        world,
        oid,
        looter,
        crate::game_loop::items::ground_items::LOOT_PROTECTION_TICKS,
    );

    let at = maybe_position(world, looter).unwrap_or(npc_pos);
    world.broadcast_to_all_online(&server_packets::ex_red_sky(10));
    world.broadcast_to_all_online(&server_packets::earthquake(at.x, at.y, at.z, 14, 3));

    let deadline = now_millis() + i64::from(duration) * MILLIS_PER_MINUTE;
    {
        let cw = &mut world.cursed_weapons[idx];
        cw.is_activated = false;
        cw.is_dropped = true;
        cw.dropped_item_oid = oid;
        cw.player_id = 0;
        cw.nb_kills = 0;
        cw.end_time = deadline;
    }
    let announce = server_packets::system_message_with(
        sm_ids::S2_WAS_DROPPED_IN_THE_S1_REGION,
        &[
            SmParam::ZoneName {
                x: at.x,
                y: at.y,
                z: at.z,
            },
            SmParam::ItemName(item_id),
        ],
    );
    world.broadcast_to_all_online(&announce);
    arm_expiry(world, idx);
}

pub(crate) fn is_dropped_cursed(world: &World, item_id: i32) -> bool {
    idx_by_item(world, item_id).is_some_and(|i| world.cursed_weapons[i].is_dropped)
}

pub(crate) fn try_pickup(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    item_oid: i32,
    region: data::model::region::RegionKey,
    item_id: i32,
    pos: Position,
) {
    let Some(idx) = idx_by_item(world, item_id) else {
        return;
    };

    broadcast::broadcast_near_region(
        world,
        region,
        &server_packets::get_item(player_oid, item_oid, pos.x, pos.y, pos.z),
    );
    despawn_ground_item(world, item_oid, region);
    {
        let cw = &mut world.cursed_weapons[idx];
        cw.is_dropped = false;
        cw.dropped_item_oid = 0;
    }
    crate::game_loop::helpers::send_sm_to_player(
        world,
        player_oid,
        sm_ids::YOU_HAVE_OBTAINED_S1,
        &[SmParam::ItemName(item_id)],
    );

    let already_cursed = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.cursed_weapon_equipped_id != 0);
    if already_cursed {
        absorb_second_weapon(world, idx, player_oid);
        let _ = client_id;
        return;
    }

    if !set_down(world, player_oid) {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            player_oid,
            sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
            &[SmParam::ItemName(item_id)],
        );
        let at = maybe_position(world, player_oid).unwrap_or(pos);
        let oid = spawn_ground_item(
            world,
            item_id,
            1,
            0,
            at.x,
            at.y,
            at.z,
            player_oid,
            DropSource::CursedWeapon,
        );
        let cw = &mut world.cursed_weapons[idx];
        cw.is_dropped = true;
        cw.dropped_item_oid = oid;
        return;
    }

    // `activate` leaves `end_time` alone: time on the ground and time wielded
    // share one `duration`.
    activate(world, idx, player_oid);
    arm_expiry(world, idx);
}

fn lay_on_ground(world: &mut World, idx: usize, player_oid: i32) -> bool {
    let item_id = world.cursed_weapons[idx].item_id;
    let Some(oid) = crate::game_loop::items::ground_items::drop_item_from_player(
        world,
        player_oid,
        item_id,
        1,
        0,
        DropSource::CursedWeapon,
        None,
    ) else {
        return false;
    };
    let cw = &mut world.cursed_weapons[idx];
    cw.is_activated = false;
    cw.is_dropped = true;
    cw.dropped_item_oid = oid;
    // `player_id`, `nb_kills` and `end_time` survive on purpose: only
    // end-of-life clears them.
    true
}

pub(crate) fn drop_at_feet(world: &mut World, idx: usize, player_oid: i32) {
    let item_id = world.cursed_weapons[idx].item_id;
    if !lay_on_ground(world, idx, player_oid) {
        return;
    }
    crate::game_loop::helpers::send_sm_to_player(
        world,
        player_oid,
        sm_ids::YOU_HAVE_DROPPED_S1,
        &[SmParam::ItemName(item_id)],
    );
}

/// Dismounts the player; `false` when refused (a wyvern in mid-air).
pub(crate) fn set_down(world: &mut World, player_oid: i32) -> bool {
    let mounted = |world: &World| {
        world
            .objects
            .get_component::<Player>(&player_oid)
            .is_some_and(Player::is_mounted)
    };
    if mounted(world) {
        crate::game_loop::admin::mounts::dismount(world, player_oid);
    }
    !mounted(world)
}

/// A second cursed weapon gives the held one a full stage of kills and is
/// erased without reaching the bag.
pub(crate) fn absorb_second_weapon(world: &mut World, idx: usize, player_oid: i32) {
    let held_id = world
        .objects
        .get_component::<Player>(&player_oid)
        .map_or(0, |p| p.cursed_weapon_equipped_id);
    if let Some(held) = idx_by_item(world, held_id) {
        world.cursed_weapons[held].nb_kills = world.cursed_weapons[held].stage_kills - 1;
        increase_kills(world, held);
    }
    crate::game_loop::admin::cursed_weapons::end_of_life(world, idx);
}

pub(crate) fn increase_kills(world: &mut World, idx: usize) {
    let (player_id, stage_kills, skill_max_level, duration_lost) = {
        let cw = &world.cursed_weapons[idx];
        (
            cw.player_id,
            cw.stage_kills.max(1),
            cw.skill_max_level.max(1),
            cw.duration_lost,
        )
    };
    world.cursed_weapons[idx].nb_kills += 1;
    let nb_kills = world.cursed_weapons[idx].nb_kills;

    if world.objects.has_component::<Player>(&player_id) {
        // The cursed kill count replaces the PK count while the weapon is held;
        // the saved value comes back at end of life.
        if let Some(p) = world.objects.get_component_mut::<Player>(&player_id) {
            p.pk_kills = nb_kills;
        }
        crate::game_loop::character::player_info::send_user_info(world, player_id);
        if nb_kills % stage_kills == 0 && nb_kills <= stage_kills * (skill_max_level - 1) {
            give_skill(world, idx, player_id);
        }
    }

    world.cursed_weapons[idx].end_time -= i64::from(duration_lost) * MILLIS_PER_MINUTE;
    crate::game_loop::admin::cursed_weapons::save_data(world, idx);
    // `end_time` moved earlier: re-arm, or the one-shot timer ignores the
    // shortened life.
    arm_expiry(world, idx);
}

/// A cursed kill awards no `PvP`, PK or karma and skips every other kill rule.
/// `true` means handled: the caller must stop.
pub(crate) fn on_player_kill(world: &mut World, killer_oid: i32, victim_oid: i32) -> bool {
    let equipped = world
        .objects
        .get_component::<Player>(&killer_oid)
        .map_or(0, |p| p.cursed_weapon_equipped_id);
    // A slain summon does not score.
    if equipped == 0 || !world.objects.has_component::<Player>(&victim_oid) {
        return false;
    }
    let Some(idx) = idx_by_item(world, equipped) else {
        return false;
    };
    increase_kills(world, idx);
    true
}

/// The wielder died. The `<=` roll is intended: a configured disappear chance
/// of 50 is really 51 in 100.
pub(crate) fn on_wielder_death(world: &mut World, victim_oid: i32, _killer_oid: i32) {
    let equipped = world
        .objects
        .get_component::<Player>(&victim_oid)
        .map_or(0, |p| p.cursed_weapon_equipped_id);
    if equipped == 0 {
        return;
    }
    let Some(idx) = idx_by_item(world, equipped) else {
        return;
    };
    if world.roll(100) <= world.cursed_weapons[idx].disappear_chance {
        end_of_life(world, idx);
        return;
    }
    drop_from_wielder(world, idx, victim_oid);
}

/// The skill's passive stat bonuses must be removed too: dropping the book
/// entry alone leaves them on the player.
pub(crate) fn lift_curse(
    world: &mut World,
    wielder: i32,
    skill_id: i32,
    (saved_rep, saved_pk): (i32, i32),
) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&wielder) {
        p.reputation = saved_rep;
        p.pk_kills = saved_pk;
        p.cursed_weapon_equipped_id = 0;
    }
    crate::game_loop::skills::remove_player_skill(world, wielder, skill_id);
    crate::game_loop::admin::transforms::remove_transform(world, wielder);
    crate::game_loop::admin::refresh_skill_list(world, wielder);
}

fn drop_from_wielder(world: &mut World, idx: usize, victim_oid: i32) {
    let (item_id, skill_id, saved_rep, saved_pk) = {
        let cw = &world.cursed_weapons[idx];
        (
            cw.item_id,
            cw.skill_id,
            cw.player_reputation,
            cw.player_pk_kills,
        )
    };
    // The weapon is worn, so it must go through the destroy path, not a bare
    // `remove_item`.
    crate::game_loop::items::destroy_item_by_id(world, victim_oid, item_id, 1);
    lift_curse(world, victim_oid, skill_id, (saved_rep, saved_pk));
    if let Some(cid) = crate::game_loop::helpers::client_for_player(world, victim_oid) {
        inventory::send_inventory_item_list(world, victim_oid);
        // The item list alone leaves the sword on the model: the client reads
        // its paperdoll from `ExUserInfoEquipSlot`.
        crate::game_loop::items::refresh_equip_state(world, cid, victim_oid);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, victim_oid);

    if !lay_on_ground(world, idx, victim_oid) {
        return;
    }
    let dropped = sm_ids::S2_WAS_DROPPED_IN_THE_S1_REGION;
    crate::game_loop::admin::cursed_weapons::save_and_announce_region(
        world, idx, victim_oid, dropped,
    );
}

pub(crate) fn on_enter_world(world: &mut World, client_id: u32, object_id: i32) {
    let Some(idx) = world
        .cursed_weapons
        .iter()
        .position(|cw| cw.is_activated && cw.player_id == object_id)
    else {
        destroy_stray_cursed_items(world, client_id, object_id);
        return;
    };
    let item_id = world.cursed_weapons[idx].item_id;

    // Bind the weapon first: everything that gates on the curse reads this
    // field.
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.cursed_weapon_equipped_id = item_id;
    }
    do_transform(world, object_id, item_id);
    give_skill(world, idx, object_id);

    let (x, y, z) = world
        .objects
        .get_component::<Position>(&object_id)
        .map_or((0, 0, 0), |p| (p.x, p.y, p.z));
    let announce = server_packets::system_message_with(
        sm_ids::S2_S_OWNER_HAS_LOGGED_INTO_THE_S1_REGION,
        &[SmParam::ZoneName { x, y, z }, SmParam::ItemName(item_id)],
    );
    world.broadcast_to_all_online(&announce);

    let minutes = (world.cursed_weapons[idx].time_left(now_millis()) / MILLIS_PER_MINUTE).to_i32();
    send_to_client(
        world,
        client_id,
        server_packets::system_message_with(
            sm_ids::S1_HAS_S2_MIN_OF_USAGE_TIME_REMAINING,
            &[SmParam::ItemName(item_id), SmParam::Int(minutes)],
        ),
    );
}

pub(crate) fn do_transform(world: &mut World, target: i32, item_id: i32) {
    let transform_id = if item_id == 8689 { 302 } else { 301 };
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.transform_id != 0)
    {
        crate::game_loop::admin::transforms::stop_transformation(world, target);
    }
    crate::game_loop::admin::transforms::apply_transform(world, target, transform_id);
}

/// Uses `nb_kills`, not `level()`: `level()` is 0 until `is_activated`, which
/// is set after this grant. Void Burst and Void Flow come with the transform.
pub(crate) fn give_skill(world: &mut World, idx: usize, target: i32) {
    let (skill_id, level) = {
        let cw = &world.cursed_weapons[idx];
        (
            cw.skill_id,
            (1 + cw.nb_kills / cw.stage_kills.max(1)).min(cw.skill_max_level.max(1)),
        )
    };
    if world.data.skill_data.get(skill_id, level).is_some()
        && let Some(book) = world.objects.get_component_mut::<SkillBook>(&target)
    {
        book.0.insert(skill_id, level);
    }
    // The passive bonuses must apply before `activate`'s full heal, so that the
    // enlarged CP bar gets filled.
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, target);
    crate::game_loop::admin::refresh_skill_list(world, target);
}

/// The curse skills are scrubbed too: any saved in `character_skills` would
/// re-apply their passive bonuses on every login.
fn destroy_stray_cursed_items(world: &mut World, client_id: u32, object_id: i32) {
    let book = world.objects.get_component::<SkillBook>(&object_id);
    let stale_skills: Vec<i32> = (0..world.cursed_weapons.len())
        .flat_map(|idx| {
            let item_id = world.cursed_weapons[idx].item_id;
            crate::game_loop::admin::cursed_weapons::curse_granted_skill_ids(world, idx, item_id)
        })
        .filter(|id| book.is_some_and(|b| b.0.contains_key(id)))
        .collect();
    if !stale_skills.is_empty() {
        for skill_id in stale_skills {
            crate::game_loop::skills::remove_player_skill(world, object_id, skill_id);
        }
        crate::game_loop::admin::refresh_skill_list(world, object_id);
        crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
    }

    let item_ids: Vec<i32> = world.cursed_weapons.iter().map(|cw| cw.item_id).collect();
    let mut removed = false;
    for item_id in item_ids {
        let holds = world
            .objects
            .get_component::<Inventory>(&object_id)
            .is_some_and(|inv| inv.first_of_item(item_id).is_some());
        if !holds {
            continue;
        }
        crate::game_loop::items::destroy_item_by_id(world, object_id, item_id, 1);
        removed = true;
    }
    if !removed {
        return;
    }
    crate::game_loop::character::inventory::send_inventory_item_list(world, object_id);
    // `EnterWorld` has already sent the paperdoll, so a worn stray stays drawn
    // without this refresh.
    crate::game_loop::items::refresh_equip_state(world, client_id, object_id);
    crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
}

pub(crate) fn is_cursed(world: &World, object_id: i32) -> bool {
    world.comp_is::<Player>(object_id, |p| p.cursed_weapon_equipped_id != 0)
}

pub(crate) fn is_cursed_item(world: &World, item_id: i32) -> bool {
    world.cursed_weapons.iter().any(|cw| cw.item_id == item_id)
}

/// Wielded weapons are written; the rows of all others are deleted.
pub(crate) fn save_all(world: &World) {
    for idx in 0..world.cursed_weapons.len() {
        crate::game_loop::admin::cursed_weapons::save_data(world, idx);
    }
}

/// A later re-arm supersedes an earlier timer through the `end_time` check in
/// [`handle_expiry`].
pub(crate) fn arm_expiry(world: &mut World, idx: usize) {
    let (item_id, end_time) = {
        let cw = &world.cursed_weapons[idx];
        (cw.item_id, cw.end_time)
    };
    crate::game_loop::time::schedule_in_ms(
        world,
        end_time - now_millis(),
        ScheduledTask::CursedWeaponExpiry { item_id },
    );
}

pub(crate) fn handle_expiry(world: &mut World, item_id: i32) {
    let Some(idx) = idx_by_item(world, item_id) else {
        return;
    };
    let (active, dropped, end_time, ground_oid) = {
        let cw = &world.cursed_weapons[idx];
        (
            cw.is_active(),
            cw.is_dropped,
            cw.end_time,
            cw.dropped_item_oid,
        )
    };
    if !active || now_millis() < end_time {
        return;
    }
    if dropped && let Some(region) = region_cell_of(world, ground_oid) {
        despawn_ground_item(world, ground_oid, region);
    }
    end_of_life(world, idx);
}

pub(crate) fn handle_request_list(world: &World, client_id: u32) {
    let ids: Vec<i32> = world.cursed_weapons.iter().map(|cw| cw.item_id).collect();
    send_to_client(
        world,
        client_id,
        server_packets::ex_cursed_weapon_list(&ids),
    );
}

/// Nothing at all is sent when no weapon is live.
pub(crate) fn handle_request_location(world: &World, client_id: u32) {
    let entries: Vec<(i32, i32, i32, i32, i32)> = world
        .cursed_weapons
        .iter()
        .filter(|cw| cw.is_active())
        .filter_map(|cw| {
            let holder = if cw.is_activated {
                cw.player_id
            } else {
                cw.dropped_item_oid
            };
            let pos = world.objects.get_component::<Position>(&holder)?;
            Some((cw.item_id, i32::from(cw.is_activated), pos.x, pos.y, pos.z))
        })
        .collect();
    if entries.is_empty() {
        return;
    }
    send_to_client(
        world,
        client_id,
        server_packets::ex_cursed_weapon_location(&entries),
    );
}
