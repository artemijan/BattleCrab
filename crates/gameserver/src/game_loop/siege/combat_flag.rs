//! The Orc Fortress's Combat Flag: Java `FortSiegeManager`'s flag half, the
//! `GregSentry` script that drops it, and the `Player` sites that pick it up
//! and lose it. A Flag Sentry Greg drops a flag while fewer than three are
//! out; whoever picks one up wears it, gets the flag skills, and loses it on
//! death, at logout, at the next login and when the battle ends. A flag lost
//! inside the battlefield brings back the Greg group it came from.
//!
//! Java quirks kept:
//! - The pickup asks for no clan: a clanless player can carry a flag, only
//!   without the skills (`SiegeClanMinLevel` 4 and a running battle).
//! - A mounted player still takes the flag, unworn, and the clan is still
//!   told it was acquired.
//! - Death outside the battlefield, at logout and at the next login: the
//!   flag is destroyed, and when the holder stands outside the battlefield
//!   nothing else happens: no Greg comes back, the count stays up, and the
//!   skills and the flag state stay with a dead holder until they log out.
//! - The count of flags out drops only when a holder loses one; a flag
//!   decaying on the ground never gives its place back.
//! - Leaving the battlefield keeps the flag: `SiegeZone.onExit` returns for
//!   anyone without the old ward, 9819, before it reaches the Orc flag.
//! - The end of the battle stops at the first flag holder without a clan:
//!   the clan buff's loop dereferences the clan, the exception ends
//!   `endSiege`, and the battle stays in progress until a restart.
//! - A Greg group comes back whole, beside any of its sentries still alive,
//!   and never respawns.
//!
//! Not kept:
//! - The flag's own `<skills>` list (every class's flag power, 52030 and
//!   52031): the port grants no equipped item's skills
//!   (`ItemSkillsListener`).
//! - The `GREG_SPAWN` item variable lives in memory, keyed by the flag's
//!   object id; a flag outliving a restart falls back to the bottom-right
//!   group, Java's default.
//! - A flag skill row that reached `character_skills` (the port stores the
//!   whole skill book; Java's `addSkill(…, false)` stores nothing) is scrubbed
//!   at the next login.

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{self, send_to_player};
use crate::game_loop::siege::orc_fortress::{self, ORC_FORTRESS};
use crate::model::Player;
use crate::model::components::skills::SkillBook;
use crate::model::components::space::Position;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::world::World;

/// `FortManager.ORC_FORTRESS_FLAG`.
pub(crate) const ORC_FORTRESS_FLAG: i32 = 93331;
/// `GregSentry.GREG_SENTRY`.
pub(crate) const GREG_SENTRY: i32 = 22156;
/// `GregSentry.FLAG_MAX_COUNT`.
const FLAG_MAX_COUNT: i32 = 3;
/// `FortSiege.ini` `SiegeClanMinLevel`.
const SIEGE_CLAN_MIN_LEVEL: i32 = 4;
/// `Npc.RANDOM_ITEM_DROP_LIMIT`.
const RANDOM_ITEM_DROP_LIMIT: i32 = 70;
/// `FortSiege.ORC_FORTRESS_GREG_BOTTOM_RIGHT_SPAWN`, `GREG_SPAWN`'s default.
const DEFAULT_GREG_GROUP: &str = "orc_fortress_greg_bottom_right";
/// `FortSiege.BUFF`: Orc Fortress Owner.
const OWNER_BUFF: (i32, i32) = (52016, 1);
/// `FLAG_DISPLAY`, `REMOTE_FLAG_DISPLAY`, `FLAG_POWER_FAST_RUN`, `FLAG_EQUIP`:
/// what every qualifying holder gets.
const FLAG_SKILLS: [i32; 4] = [52001, 52017, 52012, 52013];
/// `removeCombatFlagSkills`: the four, then every class's flag power
/// (Warrior 52002 to Shaman 52011).
const REMOVED_SKILLS: [i32; 14] = [
    52001, 52017, 52012, 52013, 52002, 52003, 52004, 52005, 52006, 52007, 52008, 52009, 52010,
    52011,
];

/// `addCombatFlaglagSkills`' class switch: the flag power for a third class.
fn flag_power(class_id: i32) -> Option<i32> {
    Some(match class_id {
        // Warrior: Duelist, Dreadnought, Titan, Grand Khavatari, Fortune
        // Seeker, Maestro, Doombringer, Soul Hound, the Death Knights.
        88 | 89 | 113 | 114 | 117 | 118 | 131 | 195 | 199 | 203 | 207 => 52002,
        // Knight: Phoenix Knight, Hell Knight, Eva's Templar, Shillien Templar.
        90 | 91 | 99 | 106 => 52003,
        // Rogue: Adventurer, Wind Rider, Ghost Hunter.
        93 | 101 | 108 => 52004,
        // Archer: Sagittarius, Moonlight Sentinel, Ghost Sentinel, Trickster.
        92 | 102 | 109 | 134 => 52005,
        // Mage: Archmage, Soultaker, Mystic Muse, Storm Screamer.
        94 | 95 | 103 | 110 => 52006,
        // Summoner: Arcana Lord, Elemental Master, Spectral Master.
        96 | 104 | 111 => 52007,
        // Healer: Cardinal, Eva's Saint, Shillien Saint.
        97 | 105 | 112 => 52008,
        // Enchanter: Hierophant.
        98 => 52009,
        // Bard: Sword Muse, Spectral Dancer.
        100 | 107 => 52010,
        // Shaman: Dominator, Doomcryer.
        115 | 116 => 52011,
        _ => return None,
    })
}

/// `FortSiegeManager.isCombat`.
pub(crate) fn is_combat(item_id: i32) -> bool {
    item_id == ORC_FORTRESS_FLAG
}

/// `Player.isCombatFlagEquipped`.
pub(crate) fn is_equipped(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.combat_flag_equipped)
}

fn holds_flag(world: &World, oid: i32) -> bool {
    inventory::count_of(world, oid, ORC_FORTRESS_FLAG) > 0
}

/// `FortManager.getFort(player)`: whether the player stands in the
/// fortress's battlefield, running or not.
fn in_fort(world: &World, oid: i32) -> bool {
    world.orc_fortress.is_some()
        && world
            .objects
            .get_component::<Position>(&oid)
            .is_some_and(|p| {
                world
                    .data
                    .zone_data
                    .in_fort_siege_zone(ORC_FORTRESS, p.x, p.y, p.z)
            })
}

/// `GregSentry.onKill`: a flag at the sentry's feet, reserved for the
/// killer, while fewer than three are out.
pub(crate) fn on_greg_sentry_killed(world: &mut World, npc_oid: i32, killer_oid: i32) {
    if world
        .orc_fortress
        .as_ref()
        .is_none_or(|f| f.flag_count >= FLAG_MAX_COUNT)
    {
        return;
    }
    let Some(pos) = world.objects.get_component::<Position>(&npc_oid).copied() else {
        return;
    };
    let group = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_oid)
        .and_then(|n| {
            let (spawn_idx, group_idx, _) = n.spawn_ref;
            world
                .data
                .spawn_data
                .spawns
                .get(spawn_idx)?
                .groups
                .get(group_idx)?
                .name
                .clone()
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| DEFAULT_GREG_GROUP.to_string());
    let x = pos.x + world.roll(RANDOM_ITEM_DROP_LIMIT * 2 + 1) - RANDOM_ITEM_DROP_LIMIT;
    let y = pos.y + world.roll(RANDOM_ITEM_DROP_LIMIT * 2 + 1) - RANDOM_ITEM_DROP_LIMIT;
    let flag = crate::game_loop::items::ground_items::spawn_ground_item(
        world,
        ORC_FORTRESS_FLAG,
        1,
        0,
        x,
        y,
        pos.z + 20,
        npc_oid,
        crate::game_loop::items::ground_items::DropSource::Npc,
    );
    crate::game_loop::items::ground_items::reserve_for(
        world,
        flag,
        killer_oid,
        crate::game_loop::items::ground_items::LOOT_PROTECTION_TICKS,
    );
    if let Some(f) = world.orc_fortress.as_mut() {
        f.flag_groups.insert(flag, group);
        f.flag_count += 1;
    }
}

/// `checkIfCanPickup`: one flag a player, and only while the battle runs.
pub(crate) fn check_if_can_pickup(world: &World, oid: i32) -> bool {
    if is_equipped(world, oid) || world.orc_fortress.is_none() {
        return false;
    }
    if !orc_fortress::in_progress(world) {
        send_to_player(
            world,
            oid,
            sp::system_message_with(
                sm_ids::THE_FORTRESS_BATTLE_OF_S1_HAS_FINISHED,
                &[SmParam::ItemName(ORC_FORTRESS_FLAG)],
            ),
        );
        return false;
    }
    true
}

/// `Player.addItem`'s flag branch, once the ground flag `ground_oid` is in
/// the bag: `activateCombatFlag`, then the clan is told.
pub(crate) fn on_picked_up(world: &mut World, client_id: u32, oid: i32, ground_oid: i32) {
    let Some(item_oid) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
        .and_then(|inv| inv.first_of_item(ORC_FORTRESS_FLAG))
        .map(|i| i.object_id)
    else {
        return;
    };
    // The port mints a new instance on the give; the variable follows it.
    if let Some(f) = world.orc_fortress.as_mut()
        && let Some(group) = f.flag_groups.remove(&ground_oid)
    {
        f.flag_groups.insert(item_oid, group);
    }
    activate(world, client_id, oid, item_oid);
    // `FortManager.getFort(this)` is null outside the battlefield, and the
    // announcement throws there.
    if !in_fort(world, oid) {
        return;
    }
    let name = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    orc_fortress::announce_to_player(
        world,
        &sp::system_message_with(sm_ids::C1_HAS_ACQUIRED_THE_FLAG, &[SmParam::Text(name)]),
    );
}

/// `activateCombatFlag` past its `checkIfCanPickup`, which the pickup has
/// just passed.
fn activate(world: &mut World, client_id: u32, oid: i32, item_oid: i32) {
    if world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(Player::is_mounted)
    {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_MEET_THE_REQUIRED_CONDITION_TO_EQUIP_THAT_ITEM,
        );
        return;
    }
    let open = crate::game_loop::items::open_slots(world, oid);
    let catalog = &world.data.item_data;
    let changed = world
        .objects
        .get_component_mut::<crate::model::inventory::Inventory>(&oid)
        .map(|inv| inv.equip_item(catalog, item_oid, open))
        .unwrap_or_default();
    crate::game_loop::items::finish_equip_change(world, client_id, oid, &changed);
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.combat_flag_equipped = true;
    }
    add_skills(world, oid);
    helpers::send_sm_to_client(
        world,
        client_id,
        sm_ids::YOU_HAVE_EQUIPPED_YOUR_S1,
        &[SmParam::ItemName(ORC_FORTRESS_FLAG)],
    );
}

/// `addCombatFlaglagSkills`: a holder whose clan is level 4 or more, while
/// the battle runs.
fn add_skills(world: &mut World, oid: i32) {
    let Some(clan_id) = crate::game_loop::clans::clan_of(world, oid) else {
        return;
    };
    let clan_level = world.clans.get(&clan_id).map_or(0, |c| c.level);
    if clan_level < SIEGE_CLAN_MIN_LEVEL || !orc_fortress::in_progress(world) {
        return;
    }
    let class_id = world
        .objects
        .get_component::<Player>(&oid)
        .map_or(0, |p| p.class_id);
    let skills = FLAG_SKILLS.into_iter().chain(flag_power(class_id));
    for skill_id in skills {
        if world.data.skill_data.get(skill_id, 1).is_some()
            && let Some(book) = world.objects.get_component_mut::<SkillBook>(&oid)
        {
            book.0.insert(skill_id, 1);
        }
    }
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, oid);
    crate::game_loop::admin::refresh_skill_list(world, oid);
}

/// `removeCombatFlagSkills`.
fn remove_skills(world: &mut World, oid: i32) {
    let held: Vec<i32> = world
        .objects
        .get_component::<SkillBook>(&oid)
        .map(|b| {
            REMOVED_SKILLS
                .into_iter()
                .filter(|id| b.0.contains_key(id))
                .collect()
        })
        .unwrap_or_default();
    if held.is_empty() {
        return;
    }
    for skill_id in held {
        crate::game_loop::skills::remove_player_skill(world, oid, skill_id);
    }
    crate::game_loop::admin::refresh_skill_list(world, oid);
}

/// `dropCombatFlag(player, ORC_FORTRESS)`: the skills go, the flag is
/// destroyed, and the Greg group it came from comes back.
pub(crate) fn drop_combat_flag(world: &mut World, oid: i32) {
    remove_skills(world, oid);
    let Some(item_oid) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
        .and_then(|inv| inv.first_of_item(ORC_FORTRESS_FLAG))
        .map(|i| i.object_id)
    else {
        // Java's `BodyPart.fromItem(null)` throws here.
        return;
    };
    let client_id = helpers::client_for_player(world, oid).unwrap_or(0);
    inventory::destroy_item_by_item_id(world, client_id, oid, ORC_FORTRESS_FLAG, 1, true);
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.combat_flag_equipped = false;
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, oid);
    let group = world
        .orc_fortress
        .as_mut()
        .and_then(|f| f.flag_groups.remove(&item_oid))
        .unwrap_or_else(|| DEFAULT_GREG_GROUP.to_string());
    orc_fortress::spawn_named(world, &group, Some((0, 0)));
    if let Some(f) = world.orc_fortress.as_mut() {
        f.flag_count = (f.flag_count - 1).max(0);
    }
}

/// The holder's flag going away at death, at logout and at login: dropped
/// inside the battlefield, otherwise only taken off and destroyed.
fn lose_flag(world: &mut World, oid: i32) {
    if in_fort(world, oid) {
        drop_combat_flag(world, oid);
        return;
    }
    let item_oid = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
        .and_then(|inv| inv.first_of_item(ORC_FORTRESS_FLAG))
        .map(|i| i.object_id);
    if let (Some(item_oid), Some(f)) = (item_oid, world.orc_fortress.as_mut()) {
        f.flag_groups.remove(&item_oid);
    }
    let client_id = helpers::client_for_player(world, oid).unwrap_or(0);
    inventory::destroy_item_by_item_id(world, client_id, oid, ORC_FORTRESS_FLAG, 1, true);
}

/// `Player.doDie`'s flag branch, which takes the place of the item drop.
/// Returns whether it ran.
pub(crate) fn on_holder_death(world: &mut World, oid: i32) -> bool {
    if !is_equipped(world, oid) {
        return false;
    }
    lose_flag(world, oid);
    true
}

/// `Player.deleteMe`'s and `EnterWorld`'s "Remove combat flag": any flag in
/// the bag. The login also scrubs flag skills the skill book stored.
pub(crate) fn on_leave_or_enter(world: &mut World, oid: i32, entering: bool) {
    if holds_flag(world, oid) {
        lose_flag(world, oid);
    }
    if entering {
        remove_skills(world, oid);
    }
}

/// `FortSiege.endSiege`'s flag half: every holder wielding a flag drops it
/// and their clan's online members get Orc Fortress Owner, then the flags
/// on the ground decay. `false` when a clanless holder ends it there.
pub(crate) fn on_siege_end(world: &mut World) -> bool {
    let holders: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&oid| {
            world
                .objects
                .get_component::<crate::model::inventory::Inventory>(&oid)
                .is_some_and(|inv| {
                    inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand)
                        == ORC_FORTRESS_FLAG
                })
        })
        .collect();
    for oid in holders {
        drop_combat_flag(world, oid);
        let Some(clan_id) = crate::game_loop::clans::clan_of(world, oid) else {
            tracing::warn!("FortSiege: flag holder {oid} has no clan; the battle cannot end.");
            return false;
        };
        let Some(skill) = crate::game_loop::skills::skill_by_id(world, OWNER_BUFF.0, OWNER_BUFF.1)
        else {
            continue;
        };
        for member in crate::game_loop::clans::online_members(world, clan_id) {
            crate::game_loop::skills::effects::apply_skill_effects(world, member, member, &skill);
        }
    }
    let ground: Vec<(i32, crate::world::Region)> = world
        .ground_item_regions
        .iter()
        .flat_map(|(&region, oids)| oids.iter().map(move |&oid| (oid, region)))
        .filter(|(oid, _)| {
            world
                .objects
                .get_component::<crate::model::components::commerce::GroundItem>(oid)
                .is_some_and(|g| g.item_id == ORC_FORTRESS_FLAG)
        })
        .collect();
    for (item_oid, region) in ground {
        crate::game_loop::items::ground_items::despawn_ground_item(world, item_oid, region);
        if let Some(f) = world.orc_fortress.as_mut() {
            f.flag_groups.remove(&item_oid);
        }
    }
    true
}
