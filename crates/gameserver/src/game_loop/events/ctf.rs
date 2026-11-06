//! Capture the Flag: port of Essence's `custom/events/CaptureTheFlag/CtF.java`
//! — Team vs Team copied, with a flag at each headquarters. The lifecycle is
//! TvT's engine ([`super::tvt`]) run under [`CTF`]; this module holds what
//! the copy adds: the flag NPCs (82016 blue, 82017 red), their carriers and
//! the captures that score.
//!
//! Talking to the enemy flag within 70 takes it: the flag item goes into the
//! weapon hands (the old weapons are remembered), the inventory is blocked
//! but for adena, and the flag NPC goes away. Talking to your own flag while
//! carrying the enemy's scores a capture and returns the enemy flag. A dead,
//! logged-out or headquarters-trespassing carrier returns it too.
//!
//! Java quirks kept as written:
//! - A kill adds to the killer's own score and the scoreboard only; team
//!   points come from captures alone. Only a **red** killer whispers "I have
//!   killed X!" to their team: Java's copy put the whisper in the red branch
//!   only.
//! - The logout listener drops the player from the teams before it looks at
//!   carriers, so a carrier who logs out is handled as red: the red carrier
//!   slot and the red hands are the ones cleared, and no flag respawns.
//! - `getTeamCarrier` / `getEnemyCarrier`: if the carrier asked about is
//!   offline or out of the arena, the asker loses their enemy flag item and
//!   no one is reported carrying, but the carrier slot itself stays set.
//! - A flag NPC answers as a flag when `(in an instance && blue) || red`.
//! - Returning the flag at the enemy headquarters sends the enemy team two
//!   delayed screen messages carrying the *recipient's* own name. They are
//!   plain `ThreadPool` tasks, so nothing cancels them.
//! - `TEAM_FORFEIT` is only reset at `TeleportOut`, not at `TeleportToArena`.
//! - Java takes the flag under a per-team `tryLock`. The game loop is one
//!   thread, so "Cannot take the flag at this time." never shows.
//!
//! Deviation: Java equips a flag item that it never puts in the bag, so the
//! client's inventory never lists it, taking it off the hand is the end of
//! it, and the destroy by item id after that finds nothing. The port has to
//! put the flag in the bag to wear it, so the unequip also takes it out of
//! the bag. The destroy by item id still runs as Java's does.

use super::arena::{self, broadcast_screen, send_screen};
use super::tvt::{self, TEAM_BLUE, TeamEvent, TeamSpawn};
use crate::enums::ChatType;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::model::inventory::{Inventory, PaperdollSlot};
use crate::network::server_packets as sp;
use crate::world::World;

/// The script name.
pub(crate) const NAME: &str = "CtF";
/// The Giran event-manager NPC (Java `MANAGER`).
pub(crate) const MANAGER: i32 = 70012;
/// Java `BLUE_TEAM_HEADQUARTERS` / `RED_TEAM_HEADQUARTERS`: the flag NPCs.
pub(crate) const BLUE_FLAG_NPC: i32 = 82016;
pub(crate) const RED_FLAG_NPC: i32 = 82017;
const BLUE_FLAG_LOC: (i32, i32, i32, i32) = (148487, 46703, -3414, 297);
const RED_FLAG_LOC: (i32, i32, i32, i32) = (150452, 46714, -3414, 34490);
/// Java `BLUE_TEAM_FLAG_ITEM_ID` / `RED_TEAM_FLAG_ITEM_ID`.
pub(crate) const BLUE_FLAG_ITEM: i32 = 93331;
pub(crate) const RED_FLAG_ITEM: i32 = 93332;
/// `(WAIT_TIME + FIGHT_TIME) * 60000`, a flag NPC's despawn.
const FLAG_DESPAWN_MS: u64 = (tvt::WAIT_TIME_MIN + tvt::FIGHT_TIME_MIN) * 60_000;
/// The talk range of a flag (`calculateDistance2D > 70` refuses).
const FLAG_RANGE: i64 = 70;
/// The capture flourish (`MagicSkillUse(player, npc, 1034, 1, 1, 1)`).
const CAPTURE_SKILL: i32 = 1034;

/// Capture the Flag (Java `custom/events/CaptureTheFlag/CtF.java`).
pub(crate) static CTF: TeamEvent = TeamEvent {
    name: NAME,
    manager: MANAGER,
    html_dir: "CaptureTheFlag",
    instance_id: 3050,
    blue_spawn: TeamSpawn::Zone("blue_team_spawn"),
    red_spawn: TeamSpawn::Zone("red_team_spawn"),
    fight_text: "Capture The Flag Event Started - Go to flags!",
    hq_bounce_secs: 7,
    flags: true,
};

/// The two timers `onEnterZone` hands to `ThreadPool` for the enemy team.
const FLAG_ENTERED_TIMER: &str = "FlagEntered";
const FLAG_RETURNED_TIMER: &str = "FlagReturned";

fn in_blue(world: &World, player: i32) -> bool {
    world.events.ctf.blue_team.contains(&player)
}

fn in_red(world: &World, player: i32) -> bool {
    world.events.ctf.red_team.contains(&player)
}

/// `getParticipantTeamName`.
fn team_name(world: &World, player: i32) -> &'static str {
    if in_blue(world, player) {
        "Blue"
    } else if in_red(world, player) {
        "Red"
    } else {
        ""
    }
}

/// `getParticipantEnemyTeamName`.
fn enemy_team_name(world: &World, player: i32) -> &'static str {
    if in_blue(world, player) {
        "Red"
    } else if in_red(world, player) {
        "Blue"
    } else {
        ""
    }
}

/// `getParticipantTeam`: by `getTeam()`, red for anyone not blue.
fn team_by_flag(world: &World, player: i32, own: bool) -> Vec<i32> {
    let blue = world
        .objects
        .get_component::<crate::model::Player>(&player)
        .is_some_and(|p| p.team == TEAM_BLUE);
    if blue == own {
        world.events.ctf.blue_team.clone()
    } else {
        world.events.ctf.red_team.clone()
    }
}

/// `getEnemyTeamFlagId`.
fn enemy_flag_item(world: &World, player: i32) -> i32 {
    if in_blue(world, player) {
        RED_FLAG_ITEM
    } else {
        BLUE_FLAG_ITEM
    }
}

/// `playerIsCarrier`.
pub(crate) fn is_carrier(world: &World, player: i32) -> bool {
    let f = &world.events.ctf_flags;
    f.blue_carrier == Some(player) || f.red_carrier == Some(player)
}

/// `!carrier.isOnline() || carrier.getInstanceId() != PVP_WORLD.getId()`.
fn carrier_lost(world: &World, carrier: i32) -> bool {
    helpers::client_for_player(world, carrier).is_none()
        || Some(helpers::instance_of(world, carrier)) != world.events.ctf.world_id
}

/// `getTeamCarrier` (`own`) / `getEnemyCarrier`: who carries the flag the
/// asker's team (or the enemy) took. A lost carrier costs the asker their
/// enemy flag item and answers nobody.
fn carrier(world: &mut World, player: i32, own: bool) -> Option<i32> {
    let f = &world.events.ctf_flags;
    let (blue, red) = (in_blue(world, player), in_red(world, player));
    let (blue_ask, red_ask) = if own {
        (f.blue_carrier, f.red_carrier)
    } else {
        (f.red_carrier, f.blue_carrier)
    };
    let lost = (blue && blue_ask.is_some_and(|c| carrier_lost(world, c)))
        || (red && red_ask.is_some_and(|c| carrier_lost(world, c)));
    if lost {
        let item = enemy_flag_item(world, player);
        let client_id = helpers::client_for_player(world, player).unwrap_or(0);
        inventory::destroy_item_by_item_id(world, client_id, player, item, 1, false);
        return None;
    }
    if blue { blue_ask } else { red_ask }
}

/// `addSpawn(<flag>, <loc>, …, (WAIT_TIME + FIGHT_TIME) * 60000, …, PVP_WORLD)`.
fn spawn_flag(world: &mut World, blue: bool) -> Option<i32> {
    let instance_id = world.events.ctf.world_id.unwrap_or(0);
    let (npc, loc) = if blue {
        (BLUE_FLAG_NPC, BLUE_FLAG_LOC)
    } else {
        (RED_FLAG_NPC, RED_FLAG_LOC)
    };
    crate::game_loop::quests::add_spawn(world, npc, loc, false, FLAG_DESPAWN_MS, instance_id)
}

/// `StartFight`'s "Spawn the flags".
pub(crate) fn spawn_flags(world: &mut World) {
    world.events.ctf_flags.blue_flag = spawn_flag(world, true);
    world.events.ctf_flags.red_flag = spawn_flag(world, false);
}

/// `Npc.deleteMe()` on a flag still standing (its own despawn may have run).
fn delete_flag(world: &mut World, oid: i32, npc_id: i32) {
    if crate::game_loop::npc::npc_template(world, oid).is_some_and(|t| t.id == npc_id) {
        crate::game_loop::npc::despawn_npc_by_oid(world, oid);
    }
}

/// `EndFight` / `eventStop`: "Reset flag carriers", then remove both flags.
pub(crate) fn clear_flags(world: &mut World) {
    if let Some(c) = world.events.ctf_flags.blue_carrier {
        remove_flag_carrier(world, c);
    }
    if let Some(c) = world.events.ctf_flags.red_carrier {
        remove_flag_carrier(world, c);
    }
    if let Some(oid) = world.events.ctf_flags.blue_flag.take() {
        delete_flag(world, oid, BLUE_FLAG_NPC);
    }
    if let Some(oid) = world.events.ctf_flags.red_flag.take() {
        delete_flag(world, oid, RED_FLAG_NPC);
    }
}

/// `enemyTeamFlag`: the flag the player's team took goes back to its base.
/// Java replaces the field whatever stands there.
fn enemy_team_flag(world: &mut World, player: i32) {
    if in_blue(world, player) {
        world.events.ctf_flags.red_flag = spawn_flag(world, false);
    }
    if in_red(world, player) {
        world.events.ctf_flags.blue_flag = spawn_flag(world, true);
    }
}

/// `deleteTeamFlag`: the taken flag leaves its base.
fn delete_team_flag(world: &mut World, player: i32) {
    if in_blue(world, player)
        && let Some(oid) = world.events.ctf_flags.red_flag.take()
    {
        delete_flag(world, oid, RED_FLAG_NPC);
    }
    if in_red(world, player)
        && let Some(oid) = world.events.ctf_flags.blue_flag.take()
    {
        delete_flag(world, oid, BLUE_FLAG_NPC);
    }
}

/// `setTeamCarrier`.
fn set_team_carrier(world: &mut World, player: i32) {
    if in_blue(world, player) {
        if world.events.ctf_flags.blue_carrier.is_none() {
            world.events.ctf_flags.blue_carrier = Some(player);
        } else {
            helpers::send_message_to_player(world, player, "The Blue flag has already been taken");
        }
    }
    if in_red(world, player) {
        if world.events.ctf_flags.red_carrier.is_none() {
            world.events.ctf_flags.red_carrier = Some(player);
        } else {
            helpers::send_message_to_player(world, player, "The Red flag has already been taken");
        }
    }
}

/// `setCarrierUnequippedWeapons`: blue's slot for a blue player, red's for
/// anyone else.
fn set_carrier_hands(world: &mut World, player: i32, hands: [Option<(i32, i32)>; 2]) {
    if in_blue(world, player) {
        world.events.ctf_flags.blue_hands = hands;
    } else {
        world.events.ctf_flags.red_hands = hands;
    }
}

/// The worn `(object id, item id)` of a hand slot.
fn hand(inv: &Inventory, slot: PaperdollSlot) -> Option<(i32, i32)> {
    let oid = inv.paperdoll_object_id(slot);
    (oid != 0).then(|| (oid, inv.paperdoll_item_id(slot)))
}

/// `Inventory.equipItem(item)` with the client refresh.
fn equip(world: &mut World, player: i32, item_oid: i32) {
    let client_id = helpers::client_for_player(world, player).unwrap_or(0);
    let open = crate::game_loop::items::open_slots(world, player);
    let catalog = &world.data.item_data;
    let changed = world
        .objects
        .get_component_mut::<Inventory>(&player)
        .map(|inv| inv.equip_item(catalog, item_oid, open))
        .unwrap_or_default();
    crate::game_loop::items::finish_equip_change(world, client_id, player, &changed);
}

/// `removeFlagCarrier`: off with the flag, unblock the bag, the remembered
/// weapons back on if still held, and the carrier slot cleared — blue's for a
/// blue player, red's for anyone else.
fn remove_flag_carrier(world: &mut World, player: i32) {
    let client_id = helpers::client_for_player(world, player).unwrap_or(0);
    let rhand = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| hand(inv, PaperdollSlot::RHand));
    if let Some((oid, item_id)) = rhand {
        crate::game_loop::items::unequip_if_worn(world, client_id, player, oid);
        if matches!(item_id, BLUE_FLAG_ITEM | RED_FLAG_ITEM)
            && let Some(change) =
                crate::game_loop::items::destroy_item_by_object_id(world, player, oid, 1)
        {
            inventory::send_inventory_update(world, player, vec![change]);
        }
    }
    let flag = enemy_flag_item(world, player);
    inventory::destroy_item_by_item_id(world, client_id, player, flag, 1, false);
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.unblock();
    }
    let blue = in_blue(world, player);
    let hands = if blue {
        world.events.ctf_flags.blue_hands
    } else {
        world.events.ctf_flags.red_hands
    };
    for (oid, item_id) in hands.into_iter().flatten() {
        let held = world
            .objects
            .get_component::<Inventory>(&player)
            .is_some_and(|inv| {
                inv.first_of_item(item_id).is_some() && inv.by_object_id(oid).is_some()
            });
        if held {
            equip(world, player, oid);
        }
    }
    set_carrier_hands(world, player, [None, None]);
    if blue {
        world.events.ctf_flags.blue_carrier = None;
    } else {
        world.events.ctf_flags.red_carrier = None;
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
}

/// `increasePoints`: a capture is the team's point.
fn increase_points(world: &mut World, player: i32) {
    if in_blue(world, player) {
        world.events.ctf.blue_score += 1;
    } else if in_red(world, player) {
        world.events.ctf.red_score += 1;
    } else {
        return;
    }
    if let Some(instance_id) = world.events.ctf.world_id {
        tvt::broadcast_score_message(world, &CTF, instance_id);
    }
}

/// A flag page with Java's `%enemyteam%` / `%team%` / `%player%` filled.
/// `flag_enemy_missing` is built without the `%team%` replace, so that page
/// shows the placeholder as is.
fn flag_page(world: &World, player: i32, file: &str, name: &str, team: bool) -> String {
    let page = arena::manager_html(world, player, CTF.html_dir, file)
        .replace("%enemyteam%", enemy_team_name(world, player));
    let page = if team {
        page.replace("%team%", team_name(world, player))
    } else {
        page
    };
    page.replace("%player%", name)
}

/// The two "not at the correct distance" lines.
fn too_far(world: &World, player: i32, npc_name: &str) {
    helpers::send_message_to_player(
        world,
        player,
        &format!("{npc_name} : Your request cannot be completed."),
    );
    helpers::send_message_to_player(
        world,
        player,
        &format!("{npc_name} : you are not at the correct distance."),
    );
}

/// `ExShowScreenMessage(text, time)` to the arena.
fn broadcast_center(world: &World, text: &str, ms: i32) {
    if let Some(instance_id) = world.events.ctf.world_id {
        let pkt = sp::ex_show_screen_message(text, arena::TOP_CENTER, ms);
        crate::game_loop::space::instances::broadcast_to_instance(world, instance_id, &pkt);
    }
}

/// Whether `onFirstTalk` treats `npc_id` as a flag: `((npc.getInstanceWorld()
/// != null) && (id == BLUE)) || (id == RED)`.
pub(crate) fn is_flag_talk(world: &World, npc: i32, npc_id: i32) -> bool {
    (helpers::instance_of(world, npc) != 0 && npc_id == BLUE_FLAG_NPC) || npc_id == RED_FLAG_NPC
}

/// `onFirstTalk` on a flag, for a registered player. Every page goes out as
/// an `NpcHtmlMessage` and Java answers `null`; the port returns the page for
/// the quest framework to send.
pub(crate) fn on_flag_talk(world: &mut World, player: i32, npc: i32) -> Option<String> {
    let npc_name = crate::game_loop::npc::npc_template(world, npc).map(|t| t.name.clone())?;
    let team = team_name(world, player);
    let enemy = enemy_team_name(world, player);
    let distance = match (maybe_position(world, player), maybe_position(world, npc)) {
        (Some(a), Some(b)) => {
            let (dx, dy) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
            ((dx * dx + dy * dy) as f64).sqrt() as i64
        }
        _ => 0,
    };
    let player_name = helpers::player_name_or_empty(world, player);
    if npc_name == team {
        if carrier(world, player, true) == Some(player) {
            if distance > FLAG_RANGE {
                too_far(world, player, &npc_name);
                return None;
            }
            capture_flourish(world, player, npc);
            remove_flag_carrier(world, player);
            enemy_team_flag(world, player);
            broadcast_center(
                world,
                &format!("{player_name} has captured the {enemy} flag!"),
                5000,
            );
            increase_points(world, player);
            return None;
        }
        let file = if carrier(world, player, false).is_none() {
            "flag_friendly.html"
        } else {
            "flag_friendly_missing.html"
        };
        return Some(flag_page(world, player, file, &player_name, true));
    }
    if carrier(world, player, true).is_some() {
        // Java asks `getTeamCarrier` a second time for the name.
        let name = carrier(world, player, true)
            .map(|c| helpers::player_name_or_empty(world, c))
            .unwrap_or_default();
        return Some(flag_page(
            world,
            player,
            "flag_enemy_missing.html",
            &name,
            false,
        ));
    }
    if distance > FLAG_RANGE {
        too_far(world, player, &npc_name);
        return None;
    }
    let page = flag_page(world, player, "flag_enemy.html", &player_name, true);
    helpers::send_to_player(world, player, sp::npc_html_message(npc, &page));
    take_flag(world, player);
    broadcast_center(
        world,
        &format!("{player_name} has taken the {enemy} flag!"),
        7000,
    );
    None
}

/// `MagicSkillUse(player, npc, 1034, 1, 1, 1)` to everyone around.
fn capture_flourish(world: &World, player: i32, npc: i32) {
    let (Some(p), Some(pos), Some(npos)) = (
        world.objects.get_component::<crate::model::Player>(&player),
        maybe_position(world, player),
        maybe_position(world, npc),
    ) else {
        return;
    };
    let pkt = sp::magic_skill_use(
        p,
        &pos,
        (npc, npos.x, npos.y, npos.z),
        CAPTURE_SKILL,
        1,
        1,
        -1,
        1,
    );
    broadcast::broadcast_including_self(world, player, &pkt);
}

/// The take: remember the hands, put the enemy flag on, block the bag, and
/// the flag leaves its base.
fn take_flag(world: &mut World, player: i32) {
    let hands = world
        .objects
        .get_component::<Inventory>(&player)
        .map_or([None, None], |inv| {
            [
                hand(inv, PaperdollSlot::RHand),
                hand(inv, PaperdollSlot::LHand),
            ]
        });
    set_carrier_hands(world, player, hands);
    let flag = enemy_flag_item(world, player);
    if let Some(added) = inventory::add_inventory_item_tracked(world, player, flag, 1) {
        let changes = inventory::added_changes(world, player, &added);
        inventory::send_inventory_update(world, player, changes);
        if let Some(&(oid, _)) = added.first() {
            equip(world, player, oid);
        }
    }
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.block_all_items();
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    set_team_carrier(world, player);
    delete_team_flag(world, player);
}

/// `onPlayerDeath`'s red-kill whisper: `CreatureSay(killer, WHISPER,
/// killer.getName(), "I have killed X!")` to the killer's team.
pub(crate) fn whisper_kill(world: &World, killer: i32, victim: i32) {
    let Some(level) = world
        .objects
        .get_component::<crate::model::Player>(&killer)
        .map(|p| p.level)
    else {
        return;
    };
    let name = helpers::player_name_or_empty(world, killer);
    let text = format!(
        "I have killed {}!",
        helpers::player_name_or_empty(world, victim)
    );
    let pkt = sp::creature_say(
        killer,
        ChatType::Whisper,
        &name,
        &text,
        Some((0, level)),
        crate::game_loop::social::chat::player_say_tail(world, killer, ChatType::Whisper),
    );
    for member in team_by_flag(world, killer, true) {
        helpers::send_to_player(world, member, pkt.clone());
    }
}

/// `onPlayerDeath`: a dead carrier returns the flag.
pub(crate) fn on_death(world: &mut World, victim: i32, killer: i32) {
    if !is_carrier(world, victim) {
        return;
    }
    remove_flag_carrier(world, victim);
    enemy_team_flag(world, victim);
    let text = format!(
        "{} has killed {} Flag returned to base!",
        helpers::player_name_or_empty(world, killer),
        helpers::player_name_or_empty(world, victim)
    );
    if let Some(instance_id) = world.events.ctf.world_id {
        broadcast_screen(world, instance_id, &text, 7, false);
    }
}

/// `onPlayerLogout`, after the player left the lists: a carrier returns the
/// flag (handled as red, see the module doc).
pub(crate) fn on_logout(world: &mut World, player: i32) {
    if !is_carrier(world, player) {
        return;
    }
    remove_flag_carrier(world, player);
    enemy_team_flag(world, player);
    let text = format!(
        "{} has logout, Flag returned to base",
        helpers::player_name_or_empty(world, player)
    );
    if let Some(instance_id) = world.events.ctf.world_id {
        broadcast_screen(world, instance_id, &text, 7, false);
    }
}

/// `onEnterZone`: a carrier walking into the enemy headquarters returns the
/// flag, and the enemy team hears of it at 1 s and 4 s.
pub(crate) fn on_enemy_hq(world: &mut World, player: i32) {
    if !is_carrier(world, player) {
        return;
    }
    remove_flag_carrier(world, player);
    enemy_team_flag(world, player);
    for member in team_by_flag(world, player, false) {
        super::schedule_player_timer(world, NAME, FLAG_ENTERED_TIMER, member, 1000, 0);
        super::schedule_player_timer(world, NAME, FLAG_RETURNED_TIMER, member, 4000, 0);
    }
}

/// The two `ThreadPool` screen messages; `true` when `timer` was one. They
/// run whatever the event's state.
pub(crate) fn on_message_timer(world: &World, timer: &str, player: i32) -> bool {
    let (text, secs) = match timer {
        FLAG_ENTERED_TIMER => ("The enemy has entered your zone with the flag", 4),
        FLAG_RETURNED_TIMER => ("Your flag returned to your base!", 3),
        _ => return false,
    };
    let name = helpers::player_name_or_empty(world, player);
    send_screen(world, player, &format!("{name} {text}"), secs);
    true
}
