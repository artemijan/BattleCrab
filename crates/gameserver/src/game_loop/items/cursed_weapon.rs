//! Cursed weapons — the autonomous gameplay loop (G28, `PLAN_G28_CURSED_WEAPONS.md`).
//!
//! The activation engine (`activate` / `end_of_life`) lives in
//! [`crate::game_loop::admin::cursed_weapons`], where the `//cw_*` GM commands drove it
//! first; this module wires the parts that make a cursed weapon enter and leave
//! the world through *play*: a slain monster has a tiny chance to **drop** one
//! (`CursedWeaponsManager.checkDrop` → `CursedWeapon.checkDrop`), a player who
//! **picks it up** becomes cursed (reusing `activate`), and the weapon
//! **expires** when its life runs out — the `RemoveTask` deadline for both the
//! un-grabbed drop and the wielder — and a wielder who relogs comes back
//! **still cursed** ([`on_enter_world`]). The kill-count stage-up
//! ([`increase_kills`]), the per-kill time decay in its tail, and
//! drop-on-PK-death ([`on_wielder_death`]) all landed with that follow-up
//! slice. There is no HP decay to port: Java's only HP touch is the full heal
//! `activate` gives the new wielder.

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

/// `CursedWeaponsManager.load()`'s first half: the `CursedWeapons.xml` config
/// as runtime weapons, each with `skill_max_level` resolved off the loaded
/// skills. The persisted wielder state is overlaid on top by the caller
/// (Java `restore` → `reActivate`), so a fresh list is entirely inactive.
pub(crate) fn from_config(data: &GameData) -> Vec<data::model::cursed_weapon::CursedWeapon> {
    data.cursed_weapons
        .weapons
        .iter()
        .cloned()
        .map(|mut cw| {
            // `.max(1)`: an unloaded skill table must not store a 0 here, or
            // `level()` would clamp every stage away.
            cw.skill_max_level = data.skill_data.max_level(cw.skill_id).max(1);
            cw
        })
        .collect()
}

/// Java `CursedWeapon.dropRate` is out of 100000 (config comment "100000 for
/// 100%"), so a value of 50 is 0.05%.
const DROP_RATE_SCALE: i32 = 100_000;

/// `CursedWeaponsManager.checkDrop(attackable, player)`, from
/// `Attackable.doItemDrop`: a slain attackable may drop a not-yet-in-world
/// cursed weapon for `looter`, the player the death drops are rolled for (the
/// main damage dealer or the top party's leader). Java excludes only
/// `Defender`, `Guard`, `GrandBoss`, `FeedableBeast` and `FortCommander`:
/// raid bosses roll, and so does a looter who already wields a cursed weapon
/// (picking the second one up then feeds the first, `activate`'s
/// two-swords branch).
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
    // Every not-in-world weapon rolls; the first to hit drops (Java breaks).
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

/// `CursedWeapon.dropIt(attackable, player)` + the `checkDrop` tail: the
/// weapon falls like any monster drop (`attackable.dropItem(player, id, 1)`:
/// scattered around the corpse, in its instance, reserved for the looter for
/// 15 s) but exempt from auto-destroy (`setDropTime(0)`); red sky and an
/// earthquake at the looter to everyone; the full-`duration` life task; and
/// the drop announced in the looter's region.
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

    // Java's `checkDrop` arms the life task for the FULL duration (not
    // durationLost) — the ground weapon lives just as long as a wielded one.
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
    // "$s2 was dropped in the $s1 region." Java `addZoneName(player.getX(),
    // …)`: the looter's coordinates, which the client resolves to a region.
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

/// Whether `item_id` is a cursed weapon currently lying on the ground — the
/// gate `pickup_ground_item` uses to route into [`try_pickup`].
pub(crate) fn is_dropped_cursed(world: &World, item_id: i32) -> bool {
    idx_by_item(world, item_id).is_some_and(|i| world.cursed_weapons[i].is_dropped)
}

/// `CursedWeaponsManager.activate(player, item)` for a picked-up drop: the
/// pickup animation, despawn, then either curse an un-cursed picker (the common
/// case) or silently consume the weapon if the picker already wields one.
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

    // Pickup animation to nearby, then remove the ground item.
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
    // `addItem(PICKUP, target, null, true)` says "You have obtained $s1."
    // before `CursedWeaponsManager.activate` runs, whatever it then does.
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

    // `CursedWeapon.activate`: a mounted picker is set down first; when the
    // dismount is refused (a wyvern in mid-air) the pickup fails and the
    // weapon falls back to the ground where they are.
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

    // Curse the picker (equip + transform + skill + full heal + announce).
    // `activate` leaves `end_time` alone, so the picker inherits what is left of
    // the deadline the drop armed — on-ground plus wielded time is one
    // `duration`, as in Java.
    activate(world, idx, player_oid);
    arm_expiry(world, idx);
}

/// Put the weapon on the ground by the player and mark it dropped. `false` when
/// there was no object id for it.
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
    // `player_id`/`nb_kills`/`end_time` deliberately survive: Java only
    // clears them in `endOfLife`, so the next taker inherits the tally.
    true
}

/// `Player.dropItem(DROP, item, null, true)` of a cursed weapon a rider could
/// not take up (`CursedWeapon.activate`'s refused dismount, reached from
/// `//cw_add`): it lands within 25 of the player and "You have dropped $s1."
/// follows. The weapon is a dropped one from here (its ground item never
/// auto-destroys), taken up by the next pick-up.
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

/// `CursedWeapon.activate`'s `isMounted() && !dismount()`: set a mounted
/// player down; whether they now stand on foot (a wyvern in mid-air refuses).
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

/// `CursedWeaponsManager.activate`'s "cannot own 2 cursed swords" branch, for
/// a pickup and for `//cw_add`: the weapon already held gets a **full stage
/// bonus** — Java sets its count to `stageKills - 1` and then calls
/// `increaseKills`, so the very next increment trips the stage boundary and
/// levels the skill — and the new one (`idx`) is erased (`setPlayer` +
/// `endOfLife`, which for a weapon that never activated is the row removed,
/// `S1_HAS_DISAPPEARED` to everyone and the reset; the item never reaches the
/// bag here).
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

// ---------------------------------------------------------------------------
// The wielder's own life: kills, and losing the weapon on death
// ---------------------------------------------------------------------------

/// `CursedWeaponsManager.increaseKills` → `CursedWeapon.increaseKills`: the
/// wielder killed a player. Java bumps the kill count (which the client shows
/// in the *PK counter* — `setPkKills(_nbKills)`, deliberately overwriting it),
/// levels the weapon's skill on every `stageKills`-th kill up to the skill max,
/// burns `durationLost` minutes off the remaining life, and persists.
///
/// The time penalty is the reason a cursed weapon punishes an active killer:
/// each kill brings the expiry closer. Because this port arms a **one-shot**
/// task at `end_time` (Java re-polls at a fixed rate), moving `end_time`
/// earlier has to re-arm it — otherwise the shortened life is decorative and
/// the weapon still runs to its original deadline.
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
        // Java `setPkKills(_nbKills)`: the cursed kill tally *replaces* the PK
        // count while the weapon is held (the pre-curse value was saved at
        // `activate` and is put back at end-of-life).
        if let Some(p) = world.objects.get_component_mut::<Player>(&player_id) {
            p.pk_kills = nb_kills;
        }
        // `updateUserInfo()`: a `UserInfo` to the wielder alone, before the
        // stage-up.
        crate::game_loop::character::player_info::send_user_info(world, player_id);
        // Stage up: every `stageKills`-th kill, while a higher skill level
        // exists. Java's `_nbKills <= _stageKills * (_skillMaxLevel - 1)` is the
        // clamp — past it `giveSkill` would just re-grant the max level.
        if nb_kills % stage_kills == 0 && nb_kills <= stage_kills * (skill_max_level - 1) {
            give_skill(world, idx, player_id);
        }
    }

    world.cursed_weapons[idx].end_time -= i64::from(duration_lost) * MILLIS_PER_MINUTE;
    crate::game_loop::admin::cursed_weapons::save_data(world, idx);
    // `end_time` moved earlier — re-arm so the shortened life is real.
    arm_expiry(world, idx);
}

/// The PvP-kill hook (Java `Player.onPlayerKill`, first branch): a wielder who
/// kills a player scores the weapon and **skips normal PvP/PK reputation
/// entirely** — Java `return`s before the olympiad, duel, siege and PVP-zone
/// legs, so a cursed kill never awards pvp kills or karma and never counts as
/// a PK. Returns `true` when it handled the kill, telling the caller to stop.
pub(crate) fn on_player_kill(world: &mut World, killer_oid: i32, victim_oid: i32) -> bool {
    let equipped = world
        .objects
        .get_component::<Player>(&killer_oid)
        .map_or(0, |p| p.cursed_weapon_equipped_id);
    // Java's `target.isPlayer()` — a slain *summon* does not score.
    if equipped == 0 || !world.objects.has_component::<Player>(&victim_oid) {
        return false;
    }
    let Some(idx) = idx_by_item(world, equipped) else {
        return false;
    };
    increase_kills(world, idx);
    true
}

/// `CursedWeaponsManager.drop` → `CursedWeapon.dropIt(killer)`: the wielder
/// died. Java rolls `Rnd.get(100) <= disapearChance` — note the `<=`, so the
/// configured 50 is really 51-in-100 — and on a hit the weapon leaves the world
/// outright; otherwise it drops at the corpse for the next taker, keeping its
/// remaining life and kill count (only `endOfLife` resets those).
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

/// Frees the player of the weapon: the saved reputation and pk-kills come back,
/// the cursed flag, the weapon's skill and its transform go.
///
/// The skill is a passive, so Java's `removeSkill` unmerges its stat pumps
/// through `EffectList.stopSkillEffects`: taking the book entry alone leaves
/// the freed player with the curse's `MaxCp`/`PAtk`/defence bonuses.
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

/// `CursedWeapon.dropIt(null, null, killer, false)` plus the restore tail of
/// `dropIt(Creature)`: unequip and drop the weapon where the wielder fell, put
/// their saved reputation/pk-kills back, lift the curse, and announce.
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
    // Take the weapon off the corpse. The cursed weapon is worn, so this goes
    // through the destroy protocol rather than a bare `remove_item`.
    crate::game_loop::items::destroy_item_by_id(world, victim_oid, item_id, 1);
    // Reset the wielder (Java does this in both `dropIt` and its caller).
    lift_curse(world, victim_oid, skill_id, (saved_rep, saved_pk));
    if let Some(cid) = crate::game_loop::helpers::client_for_player(world, victim_oid) {
        inventory::send_inventory_item_list(world, victim_oid);
        // The bag list alone leaves the *model* holding the sword: the client
        // reads its own paperdoll from `ExUserInfoEquipSlot`, which Java emits
        // from `setPaperdollItem` inside the `dropItem` → `removeItem` →
        // unequip chain. See `items::refresh_equip_state`.
        crate::game_loop::items::refresh_equip_state(world, cid, victim_oid);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, victim_oid);

    // `_player.dropItem(DEATH, item, killer, true)`: on the ground it goes,
    // within 25 of the corpse (Java's death-drop scatter, round 17; the port
    // put it on the exact spot), exempt from auto-destroy.
    if !lay_on_ground(world, idx, victim_oid) {
        return;
    }
    // Java's `dropIt` announces the region the *wielder* fell in.
    let dropped = sm_ids::S2_WAS_DROPPED_IN_THE_S1_REGION;
    crate::game_loop::admin::cursed_weapons::save_and_announce_region(
        world, idx, victim_oid, dropped,
    );
}

// ---------------------------------------------------------------------------
// Login restore — `CursedWeaponsManager.checkPlayer` + `CursedWeapon.cursedOnLogin`
// ---------------------------------------------------------------------------

/// The curse survives a relog. Java splits this across two call sites:
/// `Player.restore` → `CursedWeaponsManager.checkPlayer` re-binds the weapon to
/// the freshly loaded character (`cursedWeaponEquippedId` + `giveSkill` + the
/// time-left notice), and `EnterWorld.runImpl` → `CursedWeapon.cursedOnLogin`
/// then re-applies the transform, re-grants the skill and announces the login.
/// Both halves land here, at Java's `EnterWorld` position — right after
/// `spawnMe`.
///
/// Without it a relog quietly *lifted* the curse: the character came back
/// holding an ordinary-looking sword, un-transformed and without the cursed
/// skill, and every `isCursedWeaponEquipped()` gate downstream (weapon swap,
/// party join, Olympiad, mounts, support magic) read `false`.
///
/// The `None` tail is `EnterWorld`'s "Remove demonic weapon if character is not
/// cursed weapon equipped" sweep — the safety net for a weapon whose life ran
/// out while its owner was offline, which leaves the item behind in their bag.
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

    // `checkPlayer`: re-bind the weapon to this character. Everything that
    // gates on the curse reads this field, so it goes first.
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.cursed_weapon_equipped_id = item_id;
    }
    // `cursedOnLogin`: doTransform + giveSkill.
    do_transform(world, object_id, item_id);
    give_skill(world, idx, object_id);

    // "$s2's owner has logged into the $s1 region." to everyone — the region
    // the owner logged in at (Java `cursedOnLogin`'s `addZoneName`).
    let (x, y, z) = world
        .objects
        .get_component::<Position>(&object_id)
        .map_or((0, 0, 0), |p| (p.x, p.y, p.z));
    let announce = server_packets::system_message_with(
        sm_ids::S2_S_OWNER_HAS_LOGGED_INTO_THE_S1_REGION,
        &[SmParam::ZoneName { x, y, z }, SmParam::ItemName(item_id)],
    );
    world.broadcast_to_all_online(&announce);

    // "$s1 has $s2 minute(s) of usage time remaining." to the wielder alone.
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

/// `CursedWeapon.doTransform` — Zariche (8190) becomes transform 301, Akamanah
/// (8689) transform 302. Java stops an existing transform and re-transforms
/// 500 ms later (the client needs the two model swaps separated); the state
/// swap here is synchronous, so the revert runs inline and the apply's own
/// delayed visual refresh carries the new model.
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

/// `CursedWeapon.giveSkill` — the weapon's own skill at Java's
/// `1 + kills/stageKills` (clamped to the skill's max level), then a refreshed
/// skill list. Java additionally adds Void Burst / Void Flow as *transform*
/// skills; on this dist the 301/302 transform templates already list both
/// (3630/3631), so [`do_transform`] grants them.
///
/// Written against `nb_kills` rather than `CursedWeapon::level()` on purpose:
/// `level()` returns 0 until `is_activated` is set, and `activate` grants the
/// skill before flipping that flag.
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
    // Java's `addSkill` runs the skill's effects through the `EffectList` as it
    // is learned. Both cursed skills are passives whose pumps are most of what
    // wearing the curse *is* (Akamanah 3629 L1: `MaxCp` ×11.5 +1300, ±PAtk/
    // MAtk/defence), so without this the wielder gets the model and the sword
    // and none of the power. `activate`'s full heal runs after this call, so
    // the grown CP bar is the one that gets filled.
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, target);
    crate::game_loop::admin::refresh_skill_list(world, target);
}

/// `EnterWorld`'s "Remove demonic weapon if character is not cursed weapon
/// equipped": a Zariche/Akamanah sitting in the bag of someone the manager does
/// *not* consider cursed is a leftover (its life ended while they were offline)
/// and is destroyed on sight. Java names the two ids inline; iterating the
/// config is the same set on this dist and stays right if it ever changes.
///
/// The **skill** half has no Java counterpart, for the same reason
/// `RestoreOfflineCursedOwner` carries a skill list: Java grants the cursed and
/// transform skills with `addSkill(…, false)` / `addTransformSkill`, which never
/// touch the DB, whereas this port persists the whole `SkillBook`. Any row that
/// escaped into `character_skills` — from an older build, or a crash between the
/// removal and the next flush — would otherwise re-arm the curse's passive pumps
/// (Akamanah 3629 is `MaxCp` ×11.5 +1300) on every single login, with no weapon
/// in sight to explain it. Scrub them here, where the manager has just said this
/// character is not cursed.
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
    // Java's `destroyItem(…, sendMessage = true)` refreshes the client's bag
    // with `sendItemList()`, adena and weight included.
    crate::game_loop::character::inventory::send_inventory_item_list(world, object_id);
    // A stray weapon can still be *worn* — and `EnterWorld` already sent its
    // `ExUserInfoEquipSlot` before this sweep runs, so the client would render
    // the sword the sweep just deleted until the next equip change.
    crate::game_loop::items::refresh_equip_state(world, client_id, object_id);
    crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
}

/// Java `isCursedWeaponEquipped()` — the curse bars trading, augmenting and
/// anything else that would let the wielder launder the weapon or its profits.
pub(crate) fn is_cursed(world: &World, object_id: i32) -> bool {
    world.comp_is::<Player>(object_id, |p| p.cursed_weapon_equipped_id != 0)
}

/// `CursedWeaponsManager.isCursed(itemId)` — is this item id a cursed weapon
/// at all (live or not)? Java gates item destruction on it.
pub(crate) fn is_cursed_item(world: &World, item_id: i32) -> bool {
    world.cursed_weapons.iter().any(|cw| cw.item_id == item_id)
}

/// `CursedWeaponsManager.saveData()` — re-save every weapon: the wielded ones
/// are written, the rest deleted. Java's shutdown hook; the per-weapon row is
/// otherwise only written when it changes hands or scores a kill.
pub(crate) fn save_all(world: &World) {
    // Java `CursedWeaponsManager.saveData`: every weapon, so an inactive or
    // dropped one has its row deleted.
    for idx in 0..world.cursed_weapons.len() {
        crate::game_loop::admin::cursed_weapons::save_data(world, idx);
    }
}

/// Arm the expiry timer at the weapon's current `end_time` (the wielder's
/// duration, or an un-grabbed drop's deadline). A later re-arm (a drop that's
/// then picked up) supersedes the earlier one via the `end_time` guard in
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

/// `CursedWeapon.RemoveTask.run`: the expiry timer fired — end-of-life the
/// weapon if its `end_time` really has passed. A stale timer (a drop that was
/// picked up and re-armed, or an already-gone weapon) no-ops. A dropped weapon
/// vanishes from the ground; an activated one is stripped from its wielder.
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
        return; // already gone, or a superseded (re-armed) timer
    }
    if dropped {
        // Despawn the un-grabbed ground item; `end_of_life` then announces +
        // clears the DB row + resets state (its non-activated branch).
        if let Some(region) = region_cell_of(world, ground_oid) {
            despawn_ground_item(world, ground_oid, region);
        }
    }
    end_of_life(world, idx);
}

// ---------------------------------------------------------------------------
// The client's cursed-weapon window (`RequestCursedWeaponList` /
// `RequestCursedWeaponLocation`, ex 0x2A / 0x2B — row 10)
// ---------------------------------------------------------------------------

/// `RequestCursedWeaponList` → `ExCursedWeaponList`: every cursed-weapon item
/// id the server knows, live or not (Java sends `getCursedWeaponsIds()`).
pub(crate) fn handle_request_list(world: &World, client_id: u32) {
    let ids: Vec<i32> = world.cursed_weapons.iter().map(|cw| cw.item_id).collect();
    send_to_client(
        world,
        client_id,
        server_packets::ex_cursed_weapon_list(&ids),
    );
}

/// `RequestCursedWeaponLocation` → `ExCursedWeaponLocation`: where each *live*
/// weapon is — the wielder's position when it is being carried, the ground
/// item's when it has been dropped. Java skips inactive ones and **sends
/// nothing at all** when none are live; kept.
pub(crate) fn handle_request_location(world: &World, client_id: u32) {
    let entries: Vec<(i32, i32, i32, i32, i32)> = world
        .cursed_weapons
        .iter()
        // Java's explicit `if (!cw.isActive()) continue`. Mirrored for clarity;
        // the position lookup below already excludes a retired weapon, whose
        // holder ids are cleared when it leaves the world.
        .filter(|cw| cw.is_active())
        .filter_map(|cw| {
            // Java `CursedWeapon.getWorldPosition()`: the player's position
            // while wielded, the dropped item's while on the ground.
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
