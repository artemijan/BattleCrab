//! The client teleport window — port of `clientpackets/teleports`
//! (`ExRequestTeleport`, the favorites, the raid window) and
//! `Player.castTeleportSkill`.
//!
//! The window picks an id from `TeleportListData.xml` (or a raid boss from
//! `RaidTeleportListData.xml`); the server checks and charges, stores the
//! destination, and casts the Teleport skill, whose
//! `TeleportToTeleportLocation` effect makes the jump when it lands.

use commons::network::PacketReader;
use commons::util::now_millis;

use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{self, send_sm_bare_to_client, send_to_client};
use crate::model::Player;
use crate::model::components::combat::Casting;
use crate::model::components::player::{
    FAVORITE_TELEPORTS, LAST_FREE_RAID_TELEPORT_TIME, PlayerVariables, TeleportState,
};
use crate::network::server_packets::{self, sm_ids};
use crate::world::World;

/// `CommonSkill.TELEPORT`, `GLORIOUS_TELEPORT` and `GLORIOUS_QUICK_ESCAPE`.
const TELEPORT: i32 = 60018;
const GLORIOUS_TELEPORT: i32 = 60020;
const GLORIOUS_QUICK_ESCAPE: i32 = 45429;
/// A day: the free raid trip's window.
const DAY_MS: i64 = 86_400_000;

fn variables(world: &World, oid: i32) -> Option<&PlayerVariables> {
    world.objects.get_component::<PlayerVariables>(&oid)
}

/// `inObserverMode()`: both observer kinds.
fn in_observer_mode(world: &World, oid: i32) -> bool {
    super::observation::is_observing(world, oid)
        || crate::game_loop::olympiad::is_observing(world, oid)
}

/// `isInCombat()`.
fn in_combat(world: &World, oid: i32) -> bool {
    crate::game_loop::combat::has_attack_stance(world, oid)
}

/// `getMovieHolder() != null || isFishing()`.
fn in_movie_or_fishing(world: &World, oid: i32) -> bool {
    world
        .objects
        .has_component::<crate::model::components::space::InMovie>(&oid)
        || world
            .objects
            .get_component::<crate::model::components::player::FishingSession>(&oid)
            .is_some_and(|f| f.is_fishing)
}

/// The places a location can neither be shared from nor teleported to from:
/// movie, fishing, the special places, and `isInsideZone(SIEGE)`. The chat
/// channels and `ExRequestSharedLocationTeleport` share the list.
pub(crate) fn cannot_share_location(world: &World, oid: i32) -> bool {
    in_movie_or_fishing(world, oid)
        || in_special_place(world, oid)
        || super::zones::has_zone_flag(world, oid, crate::data::zone_data::ZoneKind::Siege)
}

/// The places shared by both requests: `isInInstance() || isOnEvent() ||
/// isInOlympiadMode() || inObserverMode() || isInTraingCamp() ||
/// isInTimedHuntingZone()`.
fn in_special_place(world: &World, oid: i32) -> bool {
    helpers::instance_of(world, oid) != 0
        || crate::game_loop::events::arena::is_on_event(world, oid)
        || crate::game_loop::olympiad::matches::in_match(world, oid)
        || in_observer_mode(world, oid)
        || crate::game_loop::character::training_camp::is_in_training_camp(world, oid)
        || super::timed_hunting::in_timed_hunting_zone(world, oid)
}

/// The checks a script's teleport offer makes (`SevenSignsDungeons.
/// canTeleport`): dead, prisoner, movie, fishing, the special places, a
/// private store, or unable to escape.
pub(crate) fn scripted_teleport_refused(world: &World, oid: i32) -> bool {
    helpers::is_dead(world, oid)
        || crate::game_loop::character::prison::is_prisoner(world, oid)
        || in_movie_or_fishing(world, oid)
        || in_special_place(world, oid)
        || world
            .objects
            .get_component::<Player>(&oid)
            .is_some_and(|p| p.store_type != 0)
        || crate::game_loop::skills::abnormal::cannot_escape(world, oid)
}

/// The karma gate: refused with negative reputation unless both
/// `AltKarmaPlayerCanTeleport` and `AltKarmaPlayerCanUseGK` allow it.
fn karma_refused(world: &World, oid: i32) -> bool {
    let cfg = &world.cfg.character;
    (!cfg.alt_karma_player_can_teleport || !cfg.alt_karma_player_can_use_gk)
        && world
            .objects
            .get_component::<Player>(&oid)
            .is_some_and(|p| p.reputation < 0)
}

/// `!TELEPORT_WHILE_SIEGE_IN_PROGRESS` and a running siege over the
/// destination's castle.
fn siege_refused(world: &World, (x, y, z): (i32, i32, i32)) -> bool {
    !world.cfg.character.teleport_while_siege_in_progress
        && crate::game_loop::siege::active_siege_castle_at(world, x, y, z).is_some()
}

/// `ExRequestTeleport` (0xD0:0x169).
pub(crate) fn handle_request_teleport(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some(teleport_id) = r.read_i32() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(teleport) = world.data.teleport_list.get(teleport_id).cloned() else {
        tracing::warn!("No registered teleport location for id: {teleport_id}");
        return;
    };
    if helpers::is_dead(world, oid) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::DEAD_CHARACTERS_CANNOT_USE_TELEPORTATION,
        );
        return;
    }
    if crate::game_loop::character::prison::refuse_prisoner(world, client_id, oid) {
        return;
    }
    // `getMovieHolder() != null || isFishing() || … || isInStoreMode()`.
    let in_store = world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.store_type != 0);
    if in_movie_or_fishing(world, oid) || in_special_place(world, oid) || in_store {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_TELEPORT_RIGHT_NOW);
        return;
    }
    if !world.cfg.character.teleport_while_player_in_combat
        && (in_combat(world, oid) || world.objects.has_component::<Casting>(&oid))
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_TELEPORT_WHILE_IN_COMBAT,
        );
        return;
    }
    if karma_refused(world, oid) || crate::game_loop::skills::abnormal::cannot_escape(world, oid) {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_TELEPORT_RIGHT_NOW);
        return;
    }
    let location = teleport.location();
    if siege_refused(world, location) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_TELEPORT_TO_A_VILLAGE_THAT_IS_IN_A_SIEGE,
        );
        return;
    }
    let level = helpers::level_of(world, oid).unwrap_or(0);
    if level > world.cfg.character.max_free_teleport_level && teleport.price > 0 {
        let mut price = i64::from(teleport.price);
        if teleport.special {
            if inventory::count_of(world, oid, LCOIN_ID) < price {
                send_sm_bare_to_client(world, client_id, sm_ids::THERE_ARE_NOT_ENOUGH_L_COINS);
                return;
            }
        } else {
            // "Tempfix: Adjust teleport price for client discrepancy." —
            // `price *= 0.99f` on an int.
            price = (teleport.price as f32 * 0.99f32) as i64;
            if inventory::adena(world, oid) < price {
                send_sm_bare_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
                return;
            }
        }
        let item_id = if teleport.special { LCOIN_ID } else { ADENA_ID };
        inventory::destroy_item_by_item_id(world, client_id, oid, item_id, price, true);
    }
    go(world, client_id, oid, location);
}

/// `ExBalrogWarTeleport`: to the Balok battlefield for 50,000 adena. The
/// checks are Java's own list for it: no prison, store, karma or siege gate,
/// and combat refuses whatever `TeleportWhilePlayerInCombat` says.
pub(crate) fn handle_balrog_war_teleport(world: &mut World, client_id: u32) {
    use crate::game_loop::npc::bosses::balok::{TELEPORT_COST, TELEPORT_LOCATION};
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if helpers::is_dead(world, oid) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::DEAD_CHARACTERS_CANNOT_USE_TELEPORTATION,
        );
        return;
    }
    if in_movie_or_fishing(world, oid) || in_special_place(world, oid) {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_TELEPORT_RIGHT_NOW);
        return;
    }
    if in_combat(world, oid) || world.objects.has_component::<Casting>(&oid) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_TELEPORT_WHILE_IN_COMBAT,
        );
        return;
    }
    if crate::game_loop::skills::abnormal::cannot_escape(world, oid) {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_TELEPORT_RIGHT_NOW);
        return;
    }
    if !inventory::destroy_item_by_item_id(world, client_id, oid, ADENA_ID, TELEPORT_COST, true) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION,
        );
        return;
    }
    go(world, client_id, oid, TELEPORT_LOCATION);
}

/// The common tail: `abortCast(); stopMove(null); setTeleportLocation(loc);
/// castTeleportSkill()`.
/// `abortCast(); stopMove(null); setTeleportLocation(loc);
/// castTeleportSkill()`: the teleport through the Teleport skill's cast.
pub(crate) fn go(world: &mut World, client_id: u32, oid: i32, location: (i32, i32, i32)) {
    crate::game_loop::skills::cast::abort_cast(world, oid);
    super::position::stop_movement(world, oid);
    let state = TeleportState {
        location: Some(location),
        ..teleport_state(world, oid)
    };
    world.objects.add_components(&oid, state);
    cast_teleport_skill(world, client_id, oid);
}

fn teleport_state(world: &World, oid: i32) -> TeleportState {
    world
        .objects
        .get_component::<TeleportState>(&oid)
        .copied()
        .unwrap_or_default()
}

/// `isCastingTeleportSkill()`: within the hit time plus a second of the
/// last [`cast_teleport_skill`].
pub(crate) fn is_casting_teleport_skill(world: &World, oid: i32) -> bool {
    teleport_state(world, oid).casting_skill_until_ms > now_millis()
}

/// `Quest.teleportToQuestLocation`: no location, death, the special places,
/// combat or a cast, karma and cannot-escape refuse; otherwise the Teleport
/// skill takes the player there. No siege check and no fee.
pub(crate) fn teleport_to_quest_location(
    world: &mut World,
    client_id: u32,
    oid: i32,
    location: Option<(i32, i32, i32)>,
) -> bool {
    let Some(location) = location else {
        return false;
    };
    if helpers::is_dead(world, oid) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::DEAD_CHARACTERS_CANNOT_USE_TELEPORTATION,
        );
        return false;
    }
    if in_movie_or_fishing(world, oid) || in_special_place(world, oid) {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_TELEPORT_RIGHT_NOW);
        return false;
    }
    if !world.cfg.character.teleport_while_player_in_combat
        && (in_combat(world, oid) || world.objects.has_component::<Casting>(&oid))
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_TELEPORT_WHILE_IN_COMBAT,
        );
        return false;
    }
    if karma_refused(world, oid) || crate::game_loop::skills::abnormal::cannot_escape(world, oid) {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_TELEPORT_RIGHT_NOW);
        return false;
    }
    go(world, client_id, oid, location);
    true
}

/// `Player.castTeleportSkill`: stop auto play and auto use (the window goes
/// out switched off), then cast Teleport — Glorious Teleport under Glorious
/// Quick Escape. `isCastingTeleportSkill` holds for the hit time plus a
/// second, which Java spends asleep on the packet thread.
pub(crate) fn cast_teleport_skill(world: &mut World, client_id: u32, oid: i32) {
    crate::game_loop::automation::play::stop_and_send(world, oid);
    let skill_id =
        if crate::game_loop::skills::abnormal::has_buff(world, oid, GLORIOUS_QUICK_ESCAPE) {
            GLORIOUS_TELEPORT
        } else {
            TELEPORT
        };
    let Some(skill) = crate::game_loop::skills::skill_by_id(world, skill_id, 1) else {
        return;
    };
    let until = now_millis() + i64::from(skill.hit_time) + 1000;
    let state = TeleportState {
        casting_skill_until_ms: until,
        ..teleport_state(world, oid)
    };
    world.objects.add_components(&oid, state);
    // `doCast(skill)`: the conditions (`OpCanEscape`), then the cast on the
    // caster — the skill targets itself.
    if let Err(refusal) = crate::game_loop::skills::conditions::check_cast(world, oid, &skill, oid)
    {
        crate::game_loop::skills::conditions::send_refusal(
            world, client_id, oid, &skill, oid, &refusal,
        );
        return;
    }
    crate::game_loop::skills::cast::start_casting(world, client_id, oid, &skill, oid);
}

/// `TeleportToTeleportLocation.instant`: the effector goes to the stored
/// location, which is then cleared.
pub(crate) fn teleport_to_teleport_location(world: &mut World, effector: i32) {
    if !world.objects.has_component::<Player>(&effector) {
        return;
    }
    let Some((x, y, z)) = teleport_state(world, effector).location else {
        return;
    };
    crate::game_loop::death::teleport_player(world, effector, x, y, z);
    if let Some(s) = world.objects.get_component_mut::<TeleportState>(&effector) {
        s.location = None;
    }
}

// ---------------------------------------------------------------------------
// Favorites
// ---------------------------------------------------------------------------

fn send_favorites(world: &World, client_id: u32, oid: i32, enable: bool) {
    let list = variables(world, oid)
        .map(|v| v.get_int_list(FAVORITE_TELEPORTS))
        .unwrap_or_default();
    send_to_client(
        world,
        client_id,
        server_packets::ex_teleport_favorites_list(enable, &list),
    );
}

/// `ExRequestTeleportFavoriteList` (0xD0:0x1B5).
pub(crate) fn handle_favorite_list(world: &mut World, client_id: u32) {
    if let Some(oid) = world.player_oid(client_id) {
        send_favorites(world, client_id, oid, true);
    }
}

/// `ExRequestTeleportFavoritesUIToggle` (0xD0:0x1B6).
pub(crate) fn handle_favorites_ui_toggle(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some(enable) = r.read_u8() else {
        return;
    };
    if let Some(oid) = world.player_oid(client_id) {
        send_favorites(world, client_id, oid, enable == 1);
    }
}

/// `ExRequestTeleportFavoritesAddDel` (0xD0:0x1B7). Java's sweep of the old
/// list re-checks the *requested* id rather than each stored one, so every
/// stored id survives it.
pub(crate) fn handle_favorites_add_del(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(enable), Some(teleport_id)) = (r.read_u8(), r.read_i32()) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if world.data.teleport_list.get(teleport_id).is_none() {
        tracing::warn!("No registered teleport location for id: {teleport_id}");
        return;
    }
    let Some(vars) = world.objects.get_component_mut::<PlayerVariables>(&oid) else {
        return;
    };
    let mut favorites = vars.get_int_list(FAVORITE_TELEPORTS);
    if enable == 1 {
        if !favorites.contains(&teleport_id) {
            favorites.push(teleport_id);
        }
    } else if let Some(i) = favorites.iter().position(|&id| id == teleport_id) {
        favorites.remove(i);
    }
    vars.set_int_list(FAVORITE_TELEPORTS, &favorites);
}

// ---------------------------------------------------------------------------
// Raid teleports
// ---------------------------------------------------------------------------

fn last_free_raid_teleport(world: &World, oid: i32) -> i64 {
    variables(world, oid).map_or(0, |v| v.get_long(LAST_FREE_RAID_TELEPORT_TIME, 0))
}

fn send_raid_info(world: &World, client_id: u32, oid: i32) {
    let available = now_millis() - last_free_raid_teleport(world, oid) < DAY_MS;
    send_to_client(
        world,
        client_id,
        server_packets::ex_raid_teleport_info(available),
    );
}

/// `RequestRaidTeleportInfo` (0xD0:0x19A).
pub(crate) fn handle_raid_teleport_info(world: &mut World, client_id: u32) {
    if let Some(oid) = world.player_oid(client_id) {
        send_raid_info(world, client_id, oid);
    }
}

/// `DatabaseSpawnManager.getStatus(id) == ALIVE`: a live boss on a
/// `dbSave` spawn.
fn raid_boss_alive(world: &World, npc_id: i32) -> bool {
    world.npcs_with_id(npc_id).iter().any(|oid| {
        !helpers::is_dead(world, *oid)
            && world
                .objects
                .get_component::<crate::model::npc::Npc>(oid)
                .is_some_and(|n| {
                    crate::game_loop::npc::bosses::boss_respawn::is_db_saved(world, n.spawn_ref)
                })
    })
}

/// `ExTeleportToRaidPosition` (0xD0:0x19B). The day's first trip is free, and
/// is spent before the L-Coin check.
pub(crate) fn handle_teleport_to_raid_position(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some(raid_id) = r.read_i32() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(teleport) = world.data.raid_teleport_list.get(raid_id).cloned() else {
        tracing::warn!("No registered teleport location for raid id: {raid_id}");
        return;
    };
    if helpers::is_dead(world, oid) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::DEAD_CHARACTERS_CANNOT_USE_TELEPORTATION,
        );
        return;
    }
    let Some(type_name) = world
        .data
        .npc_data
        .get(raid_id)
        .map(|t| t.type_name.clone())
    else {
        return;
    };
    let boss_down = match type_name.as_str() {
        // `GrandBossManager.getStatus` is -1 for a boss it does not hold.
        "GrandBoss" => {
            crate::game_loop::npc::bosses::grand_boss::status(world, raid_id).unwrap_or(-1) != 0
        }
        "RaidBoss" => !raid_boss_alive(world, raid_id),
        _ => false,
    };
    if boss_down {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_TELEPORT_RIGHT_NOW);
        return;
    }
    // `isCastingNow() || isInCombat() || isImmobilized() || …`. Nothing sets
    // `_isImmobilized` on a player.
    if world.objects.has_component::<Casting>(&oid)
        || in_combat(world, oid)
        || in_special_place(world, oid)
        || karma_refused(world, oid)
        || crate::game_loop::skills::abnormal::cannot_escape(world, oid)
    {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_TELEPORT_RIGHT_NOW);
        return;
    }
    let location = teleport.location();
    if siege_refused(world, location) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_TELEPORT_TO_A_VILLAGE_THAT_IS_IN_A_SIEGE,
        );
        return;
    }
    let now = now_millis();
    let price = if now - last_free_raid_teleport(world, oid) > DAY_MS {
        if let Some(v) = world.objects.get_component_mut::<PlayerVariables>(&oid) {
            v.set(LAST_FREE_RAID_TELEPORT_TIME, now);
        }
        0
    } else {
        i64::from(teleport.price)
    };
    if price > 0 {
        if inventory::count_of(world, oid, LCOIN_ID) < price {
            send_sm_bare_to_client(world, client_id, sm_ids::THERE_ARE_NOT_ENOUGH_L_COINS);
            return;
        }
        inventory::destroy_item_by_item_id(world, client_id, oid, LCOIN_ID, price, true);
    }
    go(world, client_id, oid, location);
    send_raid_info(world, client_id, oid);
}

// ---------------------------------------------------------------------------
// Shared locations
// ---------------------------------------------------------------------------

/// The shared-location packets carry `id * 256 + 1`.
fn read_shared_id(body: &[u8]) -> Option<i32> {
    PacketReader::new(body).read_i32().map(|v| (v - 1) / 256)
}

/// `ExRequestSharingLocationUi` (0xD0:0x1A4): the share window, with its fee.
pub(crate) fn handle_sharing_location_ui(world: &mut World, client_id: u32) {
    if world.player_oid(client_id).is_none() {
        return;
    }
    let cost = world.cfg.general.share_location_lcoin_cost;
    send_to_client(
        world,
        client_id,
        server_packets::ex_show_sharing_location_ui(cost),
    );
}

/// `ExRequestSharedLocationTeleportUi` (0xD0:0x1A5): the window for one shared
/// location.
pub(crate) fn handle_shared_location_teleport_ui(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(id) = read_shared_id(body) else {
        return;
    };
    if world.player_oid(client_id).is_none() {
        return;
    }
    let Some(teleport) = world.shared_teleports.get(id) else {
        return;
    };
    let pkt = server_packets::ex_show_shared_location_teleport_ui(
        &teleport.name,
        teleport.id,
        teleport.count(),
        teleport.location,
        world.cfg.general.teleport_share_location_lcoin_cost,
    );
    send_to_client(world, client_id, pkt);
}

/// `ExRequestSharedLocationTeleport` (0xD0:0x1A6): a straight teleport, no
/// skill, for an L-Coin fee; each shared location takes five.
pub(crate) fn handle_shared_location_teleport(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(id) = read_shared_id(body) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(teleport) = world
        .shared_teleports
        .get(id)
        .filter(|t| t.count() > 0)
        .cloned()
    else {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::TELEPORTATION_LIMIT_FOR_THE_COORDINATES_RECEIVED_IS_REACHED,
        );
        return;
    };
    let is_self = world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.name == teleport.name);
    if is_self {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_TELEPORT_TO_YOURSELF);
        return;
    }
    let cost = world.cfg.general.teleport_share_location_lcoin_cost;
    if inventory::count_of(world, oid, LCOIN_ID) < cost {
        send_sm_bare_to_client(world, client_id, sm_ids::THERE_ARE_NOT_ENOUGH_L_COINS);
        return;
    }
    if cannot_share_location(world, oid) {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_TELEPORT_RIGHT_NOW);
        return;
    }
    if inventory::destroy_item_by_item_id(world, client_id, oid, LCOIN_ID, cost, true) {
        if let Some(t) = world.shared_teleports.get_mut(id) {
            t.decrement_count();
        }
        crate::game_loop::skills::cast::abort_cast(world, oid);
        super::position::stop_movement(world, oid);
        let (x, y, z) = teleport.location;
        crate::game_loop::death::teleport_player(world, oid, x, y, z);
    }
}
