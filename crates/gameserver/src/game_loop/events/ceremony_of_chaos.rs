//! The Ceremony of Chaos: the port of
//! `data/scripts/instances/CeremonyOfChaos/CeremonyOfChaos.java` and the
//! `ceremonyofchaos` client packets.
//!
//! On the evenings the configuration names, over and over until midnight:
//! five minutes to register, a minute's notice, then up to eighteen nameless
//! "Challengers" of about the same level in each arena, everyone against
//! everyone. A minute to get ready, five to fight. The last one standing wins;
//! when the time is up, whoever of those still standing killed most; otherwise
//! it is a tie. The winner is paid, and so is the best killer. Every month the
//! winner of the most Marks of Battle is the Ruler.
//!
//! F265, fixed here:
//! - nothing ever opened the registration;
//! - with too few registered it stayed open, and never ended;
//! - one arena took everybody, and the limit of one arena was that of all;
//! - who gave up was dropped from the match inside the arena and never sent
//!   out;
//! - kills by a servitor or pet did not count;
//! - the winner was whoever had killed most, the fallen included, not the last
//!   one standing;
//! - the *second* best killer was paid, 123 Marks of Battle instead of the
//!   configured reward;
//! - everyone was told they had won;
//! - the month's marks counted the Mysterious Box;
//! - at the end of its time the arena simply closed on them;
//! - the arena's own exit, Rune, has two coordinates swapped.

use super::arena;
use crate::game_loop::combat::death;
use crate::game_loop::helpers;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::servitor;
use crate::game_loop::skills::effects;
use crate::game_loop::space::instances;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::space::visibility;
use crate::game_loop::upkeep::global_vars;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::combat::Immobilized;
use data::model::components::social::PartyRef;
use data::model::components::space::InstanceId;
use data::model::components::stats::{PlayerVitals, Vitals};
use data::model::event::{CeremonyMatch, CeremonyPhase, CeremonyStep, Challenger};
use data::model::ticks::ms_to_ticks;
use network::server_packets::{self, CuriousMember, SmParam, sm_ids};

const TEMPLATES: [i32; 4] = [224, 225, 226, 227];
const PAGES: &str = "data/scripts/instances/CeremonyOfChaos/";
/// Ceremony of Chaos - Attack, Magic and Defense.
const ITEMS: [i32; 3] = [35991, 35992, 35993];
const ENERGY_OF_CHAOS: (i32, i32) = (7115, 1);
/// Mysterious Herb of Power, Mysterious Herb of Magic, Chaos Sympathy.
const END_BUFFS: [(i32, i32); 3] = [(9540, 1), (9541, 1), (19102, 1)];
const MARK_OF_BATTLE: i32 = 45584;
const RUNE: (i32, i32, i32) = (43_201, -47_324, -792);

const REGISTRATION_MS: u64 = 300_000;
const RETRY_MS: u64 = 600_000;
const BETWEEN_MS: u64 = 60_000;
/// The fight lasts what is left of the arena's time (`update` shows
/// `getInstanceWorld().getRemainingTime()`); this only stands in for an arena
/// without one.
const FIGHT_MS: u64 = 300_000;
/// The match-end countdown's 30 seconds, and one to spare.
const LEAVING_TICKS: u64 = 310;

const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;

const IDLE: i32 = 0;
const REGISTRATION: i32 = 1;
const PREPARE: i32 = 2;

pub(crate) const MARKS_VAR: &str = "CEREMONY_OF_CHAOS_MARKS";
const TOP_MARKS: &str = "COC_TOP_MARKS";
const TOP_MEMBER: &str = "COC_TOP_MEMBER";
const TRUE_HERO: &str = "COC_TRUE_HERO";
const TRUE_HERO_REWARDED: &str = "COC_TRUE_HERO_REWARDED";

// --- the clock ---------------------------------------------------------------

fn step_in(world: &mut World, delay_ms: u64, step: CeremonyStep) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms),
        ScheduledTask::Ceremony(step),
    );
}

/// How long until matches may be held: 0 within the hours.
pub(crate) fn until_open(days: &[i64], start_hour: i64, now: i64) -> Option<i64> {
    let today = now.div_euclid(DAY_MS);
    (0..=7).find_map(|ahead| {
        let day = today + ahead;
        // 1 January 1970 was a Thursday; Sunday is 0.
        if !days.contains(&(day + 4).rem_euclid(7)) {
            return None;
        }
        let opens = day * DAY_MS + start_hour * HOUR_MS;
        Some((opens - now).max(0))
    })
}

/// At boot: the first registration.
pub(crate) fn start(world: &mut World) {
    open_next(world, BETWEEN_MS);
}

/// The next registration: `delay_ms` from now, or when the hours begin.
fn open_next(world: &mut World, delay_ms: u64) {
    let cfg = &world.cfg.ceremony_of_chaos;
    let now = world.now_millis() + delay_ms as i64;
    if let Some(left) = until_open(&cfg.competition_days, cfg.start_hour, now) {
        step_in(world, delay_ms + left as u64, CeremonyStep::Open);
    }
}

/// `ScheduledTask::Ceremony`
pub(crate) fn on_step(world: &mut World, step: CeremonyStep) {
    match step {
        CeremonyStep::Open => registration_start(world),
        CeremonyStep::Close => registration_end(world),
        CeremonyStep::MovesIn(left) => moves_in(world, left),
        CeremonyStep::Words(id, n) => {
            let message = match n {
                1 => sm_ids::PROVE_YOUR_ABILITIES,
                2 => sm_ids::THERE_ARE_NO_ALLIES_HERE_EVERYONE_IS_AN_ENEMY,
                _ => sm_ids::IT_WILL_BE_A_LONELY_BATTLE_BUT_I_WISH_YOU_VICTORY,
            };
            tell(world, id, message, &[]);
        }
        CeremonyStep::StartsIn(id, left) => starts_in(world, id, left),
        CeremonyStep::Update(id) => update(world, id),
        CeremonyStep::LeavesIn(id, left) => leaves_in(world, id, left),
    }
}

// --- registration ------------------------------------------------------------

/// `registrationStart`
fn registration_start(world: &mut World) {
    if world.events.ceremony.registering || !world.events.ceremony.matches.is_empty() {
        return;
    }
    let cfg = &world.cfg.ceremony_of_chaos;
    let now = world.now_millis();
    if until_open(&cfg.competition_days, cfg.start_hour, now) != Some(0) {
        open_next(world, 0);
        return;
    }
    world.events.ceremony.registering = true;
    world.events.ceremony.registered.clear();
    for player in world.in_game_player_oids().collect::<Vec<_>>() {
        helpers::send_sm_bare_to_player(
            world,
            player,
            sm_ids::REGISTRATION_FOR_THE_CEREMONY_OF_CHAOS_HAS_BEGUN,
        );
        if refusal(world, player).is_none() {
            send_state(world, player, REGISTRATION);
        }
    }
    step_in(world, REGISTRATION_MS, CeremonyStep::Close);
}

fn send_state(world: &World, player: i32, state: i32) {
    helpers::send_to_player(world, player, server_packets::ex_curious_house_state(state));
}

/// `registrationEnd`
fn registration_end(world: &mut World) {
    world.events.ceremony.registering = false;
    let enough =
        world.events.ceremony.registered.len() >= world.cfg.ceremony_of_chaos.min_players.max(2);
    if !enough {
        for player in std::mem::take(&mut world.events.ceremony.registered) {
            arena::set_registered(world, player, false);
        }
    }
    for player in world.in_game_player_oids().collect::<Vec<_>>() {
        helpers::send_sm_bare_to_player(
            world,
            player,
            sm_ids::REGISTRATION_FOR_THE_CEREMONY_OF_CHAOS_HAS_ENDED,
        );
        if !world.events.ceremony.registered.contains(&player) {
            send_state(world, player, IDLE);
        }
    }
    if enough {
        moves_in(world, 60);
    } else {
        open_next(world, RETRY_MS);
    }
}

/// `canRegister`: the message that says why not.
fn refusal(world: &World, player: i32) -> Option<i16> {
    let p = world.objects.get_component::<Player>(&player)?;
    let state = &world.events.ceremony;
    let registered = state.registered.contains(&player);
    let cfg = &world.cfg.ceremony_of_chaos;
    Some(if p.level < 85 {
        sm_ids::ONLY_CHARACTERS_LEVEL_85_OR_ABOVE_MAY_PARTICIPATE_IN_THE_TOURNAMENT
    } else if p.is_flying() {
        sm_ids::YOU_CANNOT_PARTICIPATE_IN_THE_CEREMONY_OF_CHAOS_AS_A_FLYING_TRANSFORMED_OBJECT
    } else if !world
        .data
        .categories
        .contains("SIXTH_CLASS_GROUP", p.class_id)
    {
        sm_ids::ONLY_CHARACTERS_WHO_HAVE_COMPLETED_THE_3RD_CLASS_TRANSFER_MAY_PARTICIPATE
    } else if !crate::game_loop::stats::weight::is_inventory_under_80(world, player)
        || world
            .objects
            .get_component::<data::model::components::stats::WeightPenalty>(&player)
            .is_some_and(|w| w.level != 0)
    {
        sm_ids::UNABLE_TO_PROCESS_THIS_REQUEST_UNTIL_YOUR_INVENTORY_S_WEIGHT_AND_SLOT_COUNT_ARE_LESS_THAN_80_PERCENT_OF_CAPACITY
    } else if world.clans.get(&p.clan_id).is_none_or(|c| c.level < 6) {
        sm_ids::ONLY_CHARACTERS_WHO_ARE_A_PART_OF_A_CLAN_OF_LEVEL_6_OR_ABOVE_MAY_PARTICIPATE
    } else if !registered && state.registered.len() >= cfg.max_arenas * cfg.max_players {
        sm_ids::THERE_ARE_TOO_MANY_CHALLENGERS_YOU_CANNOT_PARTICIPATE_NOW
    } else if p.cursed_weapon_equipped_id != 0 || p.reputation < 0 {
        sm_ids::WAITING_LIST_REGISTRATION_IS_NOT_ALLOWED_WHILE_THE_CURSED_SWORD_IS_BEING_USED
    } else if crate::game_loop::combat::duel::is_in_duel(world, player) {
        sm_ids::YOU_CANNOT_REGISTER_IN_THE_WAITING_LIST_DURING_A_DUEL
    } else if crate::game_loop::olympiad::registration::is_registered_in_comp(world, player) {
        sm_ids::YOU_CANNOT_REGISTER_IN_THE_WAITING_LIST_WHILE_PARTICIPATING_IN_OLYMPIAD
    } else if !registered && arena::is_engaged(world, player) {
        sm_ids::YOU_CANNOT_REGISTER_FOR_THE_WAITING_LIST_WHILE_PARTICIPATING_IN_ANOTHER_EVENT
    } else if helpers::instance_of(world, player) != 0 {
        sm_ids::YOU_MAY_NOT_REGISTER_WHILE_USING_THE_INSTANT_ZONE
    } else if crate::game_loop::combat::pvp::is_in_siege(world, player) {
        sm_ids::YOU_CANNOT_REGISTER_FOR_THE_WAITING_LIST_ON_THE_BATTLEFIELD_CASTLE_SIEGE_FORTRESS_SIEGE
    } else if crate::game_loop::clans::in_siege_zone(world, player) {
        sm_ids::YOU_CANNOT_REGISTER_IN_THE_WAITING_LIST_WHILE_BEING_INSIDE_OF_A_BATTLEGROUND
    } else if crate::game_loop::activities::fishing::is_fishing(world, player) {
        sm_ids::YOU_CANNOT_PARTICIPATE_IN_THE_CEREMONY_OF_CHAOS_WHILE_FISHING
    } else {
        return None;
    })
}

/// The registration is open to this player; otherwise they are told why not.
fn may_register(world: &World, player: i32) -> bool {
    if !world.events.ceremony.registering {
        return false;
    }
    let message = if world.events.ceremony.registered.contains(&player) {
        Some(sm_ids::YOU_ARE_ON_THE_WAITING_LIST_FOR_THE_CEREMONY_OF_CHAOS)
    } else {
        refusal(world, player)
    };
    if let Some(message) = message {
        helpers::send_sm_bare_to_player(world, player, message);
    }
    message.is_none()
}

fn send_page(world: &World, player: i32, page: &str) {
    let Some(client_id) = helpers::client_for_player(world, player) else {
        return;
    };
    if let Some(html) = crate::game_loop::helpers::read_htm_for_client(
        world,
        client_id,
        format!("{}{PAGES}{page}", world.data.root),
    ) {
        helpers::send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
    }
}

/// `RequestCuriousHouseHtml`: the invitation.
pub(crate) fn handle_html(world: &mut World, client_id: u32) {
    if let Some(player) = world.player_oid(client_id)
        && may_register(world, player)
    {
        send_page(world, player, "invite.htm");
    }
}

/// `RequestJoinCuriousHouse`, and the invitation's button
/// (`pledgegame?command=apply`): `RegisterPlayer`.
pub(crate) fn handle_join(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if !may_register(world, player) {
        return;
    }
    world.events.ceremony.registered.push(player);
    arena::set_registered(world, player, true);
    for message in [
        sm_ids::YOU_ARE_NOW_ON_THE_WAITING_LIST_YOU_WILL_AUTOMATICALLY_BE_TELEPORTED_WHEN_THE_TOURNAMENT_STARTS_AND_WILL_BE_REMOVED_FROM_THE_WAITING_LIST_IF_YOU_LOG_OUT_IF_YOU_CANCEL_REGISTRATION_WITHIN_THE_LAST_MIN_OF_ENTERING_THE_ARENA_AFTER_SIGNING_UP_30_TIMES_OR_MORE_OR_FORFEIT_AFTER_ENTERING_THE_ARENA_30_TIMES_OR_MORE_DURING_A_CYCLE_YOU_BECOME_INELIGIBLE_FOR_PARTICIPATION_IN_THE_CEREMONY_OF_CHAOS_UNTIL_THE_NEXT_CYCLE_ALL_THE_BUFFS_EXCEPT_THE_VITALITY_BUFF_WILL_BE_REMOVED_ONCE_YOU_ENTER_THE_ARENAS,
        sm_ids::EXCEPT_THE_VITALITY_BUFF_ALL_BUFFS_INCLUDING_ART_OF_SEDUCTION_WILL_BE_DELETED,
    ] {
        helpers::send_sm_bare_to_player(world, player, message);
    }
    send_state(world, player, PREPARE);
}

/// `RequestCancelCuriousHouse`: `UnregisterPlayer`.
pub(crate) fn handle_cancel(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if unregister(world, player) {
        helpers::send_sm_bare_to_player(
            world,
            player,
            sm_ids::YOU_HAVE_BEEN_TAKEN_OFF_THE_WAIT_LIST_YOU_MAY_ONLY_ENTER_THE_WAIT_LIST_ON_MON_THURS_EVERY_QUARTER_OF_AN_HR_FOR_5_MIN_BETWEEN_20_00_AND_23_40_IF_YOU_CANCEL_REGISTRATION_OR_CHOOSE_TO_FORFEIT_AFTER_ENTERING_A_MATCH_30_TIMES_OR_MORE_DURING_A_CYCLE_YOU_MUST_WAIT_UNTIL_THE_NEXT_CYCLE_TO_PARTICIPATE_IN_THE_CEREMONY_OF_CHAOS_UPON_ENTERING_THE_ARENA_ALL_BUFFS_EXCLUDING_VITALITY_BUFFS_ARE_REMOVED,
        );
        send_state(world, player, IDLE);
    }
}

fn unregister(world: &mut World, player: i32) -> bool {
    let list = &mut world.events.ceremony.registered;
    let before = list.len();
    list.retain(|&oid| oid != player);
    let was = list.len() != before;
    if was {
        arena::set_registered(world, player, false);
    }
    was
}

/// `count_down`
fn moves_in(world: &mut World, left: i32) {
    if left == 0 {
        prepare(world);
        return;
    }
    for &player in &world.events.ceremony.registered {
        helpers::send_sm_to_player(
            world,
            player,
            sm_ids::YOU_WILL_BE_MOVED_TO_THE_ARENA_IN_S1_SEC,
            &[SmParam::Byte(left)],
        );
    }
    let next = match left {
        60 => 10,
        10 => 5,
        n => n - 1,
    };
    step_in(
        world,
        (left - next) as u64 * 1000,
        CeremonyStep::MovesIn(next),
    );
}

// --- into the arena ----------------------------------------------------------

/// How many go into each arena: as few arenas as hold them, evenly filled.
pub(crate) fn split(players: usize, max_players: usize, max_arenas: usize) -> Vec<usize> {
    let arenas = players.div_ceil(max_players.max(1)).min(max_arenas);
    (0..arenas)
        .map(|n| players / arenas + usize::from(n < players % arenas))
        .map(|n| n.min(max_players))
        .collect()
}

/// `prepareForFight`
fn prepare(world: &mut World) {
    let mut players = Vec::new();
    for player in world.events.ceremony.registered.clone() {
        match refusal(world, player) {
            None => players.push(player),
            Some(message) => {
                helpers::send_sm_bare_to_player(world, player, message);
                send_state(world, player, IDLE);
            }
        }
    }
    for player in std::mem::take(&mut world.events.ceremony.registered) {
        arena::set_registered(world, player, false);
    }
    if players.len() < world.cfg.ceremony_of_chaos.min_players.max(2) {
        for player in players {
            send_state(world, player, IDLE);
        }
        open_next(world, RETRY_MS);
        return;
    }
    players.sort_by_key(|&player| helpers::level_of(world, player));
    let cfg = &world.cfg.ceremony_of_chaos;
    let sizes = split(players.len(), cfg.max_players, cfg.max_arenas);
    let mut rest = players.into_iter();
    for size in sizes {
        let group: Vec<i32> = rest.by_ref().take(size).collect();
        open_arena(world, group);
    }
    if world.events.ceremony.matches.is_empty() {
        open_next(world, BETWEEN_MS);
    }
}

/// `preparePlayers`, for one arena.
fn open_arena(world: &mut World, players: Vec<i32>) {
    let template = TEMPLATES[world.roll(TEMPLATES.len() as i32) as usize];
    let places = world
        .data
        .instance_templates
        .get(template)
        .map(|t| t.enter_locations.clone())
        .unwrap_or_default();
    let instance = if places.is_empty() {
        None
    } else {
        instances::create_from_template(world, template)
    };
    let Some(instance) = instance else {
        for player in players {
            send_state(world, player, IDLE);
        }
        return;
    };
    // `leaveObserverMode()` first, so the way home starts from where they
    // stood (round 20). Java's `inObserverMode()` is also true for an
    // Olympiad spectator, whom `leaveObserverMode()` takes out with the tower
    // exit: the stadium id stays set and no `ExOlympiadMode(0)` is sent, so
    // the client keeps the spectator bars (J, fixed: an Olympiad spectator
    // leaves through `leaveOlympiadObserverMode`).
    for &player in &players {
        let Some(client_id) = helpers::client_for_player(world, player) else {
            continue;
        };
        if crate::game_loop::space::observation::is_observing(world, player) {
            crate::game_loop::space::observation::handle_observer_return(world, client_id, player);
        } else if crate::game_loop::olympiad::is_observing(world, player) {
            crate::game_loop::olympiad::leave_observer(world, client_id, player);
        }
    }
    world.events.ceremony.next_id += 1;
    let id = world.events.ceremony.next_id;
    let challengers: Vec<Challenger> = players
        .iter()
        .map(|&player| Challenger {
            player,
            score: 0,
            defeated: false,
            from: pos_of(world, player).unwrap_or(RUNE),
        })
        .collect();
    world.events.ceremony.matches.push(CeremonyMatch {
        id,
        instance,
        challengers,
        phase: CeremonyPhase::Waiting,
        ends_at_tick: 0,
    });
    for (n, &player) in players.iter().enumerate() {
        make_ready(world, player, n + 1);
        let from = pos_of(world, player).unwrap_or(RUNE);
        world.instances.add_member(instance, player, from);
        world.objects.add_components(&player, InstanceId(instance));
        let (x, y, z, heading) = places[n % places.len()];
        death::teleport_player_headed(world, player, x, y, z, heading);
    }
    let list = server_packets::ex_curious_house_member_list(
        world.cfg.ceremony_of_chaos.max_players as i32,
        &players.iter().map(|&p| bars(world, p)).collect::<Vec<_>>(),
    );
    for &player in &players {
        helpers::send_to_player(world, player, server_packets::ex_curious_house_enter());
        helpers::send_to_player(world, player, list.clone());
        send_page(world, player, "started.htm");
    }
    step_in(world, 100, CeremonyStep::StartsIn(id, 60));
    for (n, at) in [(1, 10_000), (2, 14_000), (3, 18_000)] {
        step_in(world, at, CeremonyStep::Words(id, n));
    }
}

/// A nameless challenger without buffs, pet, party or agathion, whole, unseen
/// and unmoving.
fn make_ready(world: &mut World, player: i32, position: usize) {
    if let Some(&PartyRef(party)) = world.objects.get_component::<PartyRef>(&player) {
        crate::game_loop::party::remove_party_member(
            world,
            party,
            player,
            crate::game_loop::party::LeaveType::Expelled,
        );
    }
    if helpers::is_dead(world, player) {
        death::do_revive(world, player);
    }
    crate::game_loop::character::sit_stand::stand_up(world, player);
    crate::game_loop::olympiad::matches::stop(world, player);
    crate::game_loop::olympiad::matches::strip_effects(world, player);
    crate::game_loop::space::position::stop_movement(world, player);
    if let Some(pet) = servitor::pet_of(world, player) {
        servitor::unsummon(world, pet);
    }
    crate::game_loop::skills::cubic::clear_agathion(world, player);
    crate::game_loop::admin::vitals::heal_creature(world, player);
    crate::game_loop::olympiad::matches::enable_skills(world, player);
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.visible_name = Some(format!("Challenger{position}"));
        p.on_solo_event = true;
        p.on_event = true;
    }
    arena::cast_on_self(world, player, ENERGY_OF_CHAOS);
    for item in ITEMS {
        arena::give(world, player, item, 1);
    }
    hold(world, player, true);
    for summon in servitor::servitors_of(world, player) {
        crate::game_loop::olympiad::matches::strip_effects(world, summon);
        visibility::set_summon_invisible(world, summon, true);
        world.objects.add_components(&summon, Immobilized);
    }
}

/// Unseen, unmoving and unhurt, or no longer.
fn hold(world: &mut World, player: i32, held: bool) {
    helpers::update_admin_flags(world, player, |f| f.invul = held);
    if held {
        world.objects.add_components(&player, Immobilized);
    } else {
        world.objects.remove_component::<Immobilized>(&player);
    }
    visibility::set_invisible(world, player, held);
}

fn bars(world: &World, player: i32) -> CuriousMember {
    let (max_hp, cur_hp) = world
        .objects
        .get_component::<Vitals>(&player)
        .map_or((0, 0), |v| (v.max_hp, v.cur_hp as i32));
    let (max_cp, cur_cp) = world
        .objects
        .get_component::<PlayerVitals>(&player)
        .map_or((0, 0), |v| (v.max_cp, v.cur_cp as i32));
    CuriousMember {
        object_id: player,
        max_hp,
        max_cp,
        cur_hp,
        cur_cp,
    }
}

// --- the fight ---------------------------------------------------------------

fn match_of(world: &World, id: u32) -> Option<&CeremonyMatch> {
    world.events.ceremony.matches.iter().find(|m| m.id == id)
}

fn match_mut(world: &mut World, id: u32) -> Option<&mut CeremonyMatch> {
    world
        .events
        .ceremony
        .matches
        .iter_mut()
        .find(|m| m.id == id)
}

/// The match this player is in.
fn match_id_of(world: &World, player: i32) -> Option<u32> {
    world
        .events
        .ceremony
        .matches
        .iter()
        .find(|m| m.challengers.iter().any(|c| c.player == player))
        .map(|m| m.id)
}

pub(crate) fn is_challenger(world: &World, player: i32) -> bool {
    match_id_of(world, player).is_some()
}

fn challengers(world: &World, id: u32) -> Vec<Challenger> {
    match_of(world, id)
        .map(|m| m.challengers.clone())
        .unwrap_or_default()
}

fn tell(world: &World, id: u32, message: i16, params: &[SmParam]) {
    for c in challengers(world, id) {
        helpers::send_sm_to_player(world, c.player, message, params);
    }
}

/// `match_start_countdown`, and `startFight` at its end.
fn starts_in(world: &mut World, id: u32, left: i32) {
    if match_of(world, id).is_none() {
        return;
    }
    if left > 0 {
        tell(
            world,
            id,
            sm_ids::THE_MATCH_WILL_START_IN_S1_SEC,
            &[SmParam::Byte(left)],
        );
        // `time == 1` starts the fight with its own line, not a second later
        // (round 20).
        if left > 1 {
            let next = match left {
                60 => 30,
                30 | 20 => left - 10,
                10 => 5,
                n => n - 1,
            };
            step_in(
                world,
                (left - next) as u64 * 1000,
                CeremonyStep::StartsIn(id, next),
            );
            return;
        }
    }
    // Round 20: the fight runs to the end of the arena's time, as Java's
    // clock shows it, a second short so the end is ours and not the
    // instance's clean-up.
    let ends_at_tick = match_of(world, id)
        .and_then(|m| world.instances.get(m.instance))
        .and_then(|i| i.end_tick)
        .map_or(world.tick + ms_to_ticks(FIGHT_MS), |end| {
            end.saturating_sub(10)
        });
    if let Some(m) = match_mut(world, id) {
        m.phase = CeremonyPhase::Fighting;
        m.ends_at_tick = ends_at_tick;
    }
    tell(world, id, sm_ids::THE_MATCH_HAS_STARTED_FIGHT, &[]);
    for c in challengers(world, id) {
        hold(world, c.player, false);
        for summon in servitor::servitors_of(world, c.player) {
            world.objects.remove_component::<Immobilized>(&summon);
            visibility::set_summon_invisible(world, summon, false);
        }
    }
    update(world, id);
}

/// `update`, each second.
fn update(world: &mut World, id: u32) {
    let Some(m) = match_of(world, id).filter(|m| m.phase == CeremonyPhase::Fighting) else {
        return;
    };
    let left = (m.ends_at_tick.saturating_sub(world.tick) / 10) as i32;
    let all = challengers(world, id);
    let mut packets = vec![server_packets::ex_curious_house_remain_time(left)];
    packets.extend(
        all.iter()
            .map(|c| server_packets::ex_curious_house_member_update(&bars(world, c.player))),
    );
    for c in &all {
        for packet in &packets {
            helpers::send_to_player(world, c.player, packet.clone());
        }
    }
    if left == 0 || all.iter().filter(|c| !c.defeated).count() <= 1 {
        stop_fight(world, id, left);
    } else {
        step_in(world, 1000, CeremonyStep::Update(id));
    }
}

/// `onPlayerDeath`: the killer scores, and the fallen watches on.
pub(crate) fn on_player_death(world: &mut World, player: i32, killer: i32) {
    let Some(m) = match_id_of(world, player).and_then(|id| match_mut(world, id)) else {
        return;
    };
    if m.phase != CeremonyPhase::Fighting {
        return;
    }
    for c in &mut m.challengers {
        if c.player == player {
            c.defeated = true;
        } else if c.player == killer {
            c.score += 1;
        }
    }
    visibility::set_invisible(world, player, true);
    helpers::send_to_player(
        world,
        player,
        server_packets::ex_curious_house_observe_mode(true),
    );
}

/// The last one standing; or whoever of those standing killed most, if nobody
/// killed as many.
pub(crate) fn winner_of(challengers: &[Challenger]) -> Option<i32> {
    let standing: Vec<&Challenger> = challengers.iter().filter(|c| !c.defeated).collect();
    let top = standing.iter().map(|c| c.score).max()?;
    let mut best = standing.iter().filter(|c| c.score == top);
    let winner = best.next()?;
    best.next().is_none().then_some(winner.player)
}

/// `stopFight`
fn stop_fight(world: &mut World, id: u32, time: i32) {
    let Some(instance) = match_mut(world, id).map(|m| {
        m.phase = CeremonyPhase::Ended;
        m.instance
    }) else {
        return;
    };
    // The way home takes 30 seconds; an arena whose time is up keeps them.
    let left = world
        .instances
        .get(instance)
        .and_then(|i| i.end_tick)
        .map(|end| end.saturating_sub(world.tick));
    if left.is_some_and(|left| left <= LEAVING_TICKS) {
        instances::add_time(world, instance, 1);
    }
    let all = challengers(world, id);
    let winner = winner_of(&all);
    match winner {
        Some(winner) => {
            let name = helpers::player_name_or_empty(world, winner);
            tell(
                world,
                id,
                sm_ids::CONGRATULATIONS_C1_YOU_WIN_THE_MATCH,
                &[SmParam::Text(name)],
            );
            reward_winner(world, winner);
        }
        None => tell(
            world,
            id,
            sm_ids::THERE_IS_NO_VICTOR_THE_MATCH_ENDS_IN_A_TIE,
            &[],
        ),
    }
    // Round 20: one best killer, and only beside a winner (`bestKillers.get(0)`
    // in the winner's branch); a tie pays nobody.
    let top = all.iter().map(|c| c.score).max().unwrap_or(0);
    let best_killer = all.iter().find(|c| top > 0 && c.score == top);
    if let Some(c) = best_killer.filter(|_| winner.is_some()) {
        for (item, count) in world.cfg.ceremony_of_chaos.best_killer_rewards.clone() {
            arena::give(world, c.player, item, count);
        }
    }
    let rows: Vec<(i32, i32, i32)> = all
        .iter()
        .filter(|c| winner.map_or(!c.defeated, |w| w == c.player))
        .map(|c| {
            let class = world
                .objects
                .get_component::<Player>(&c.player)
                .map_or(0, |p| p.class_id);
            (c.player, class, c.score)
        })
        .collect();
    let max = world.cfg.ceremony_of_chaos.max_players as i32;
    for c in &all {
        let result = match winner {
            None => 0,
            Some(winner) if winner == c.player => 1,
            Some(_) => 2,
        };
        helpers::send_to_player(
            world,
            c.player,
            server_packets::ex_curious_house_result(result, max, &rows, time),
        );
    }
    for c in &all {
        crate::game_loop::clans::mission::on_ceremony_result(world, c.player);
        crate::game_loop::quests::dispatch::notify_ceremony_match_result(world, c.player);
    }
    step_in(world, 30_000, CeremonyStep::LeavesIn(id, 30));
}

fn reward_winner(world: &mut World, winner: i32) {
    let mut marks = 0;
    for (item, count) in world.cfg.ceremony_of_chaos.winner_rewards.clone() {
        arena::give(world, winner, item, count);
        if item == MARK_OF_BATTLE {
            marks += count as i32;
        }
    }
    let total = helpers::player_var_int(world, winner, MARKS_VAR, 0) + marks;
    helpers::set_player_var_int(world, winner, MARKS_VAR, total);
    if i64::from(total) > global_vars::get_i64(world, TOP_MARKS, 0) {
        global_vars::set(world, TOP_MARKS, total);
        global_vars::set(world, TOP_MEMBER, winner);
    }
}

// --- and out again -----------------------------------------------------------

/// `match_end_countdown`, and `teleportPlayersOut` at its end.
fn leaves_in(world: &mut World, id: u32, left: i32) {
    let Some(m) = match_of(world, id) else {
        return;
    };
    let instance = m.instance;
    // Every step says it, "0 sec" included.
    tell(
        world,
        id,
        sm_ids::IN_S1_SEC_YOU_WILL_BE_MOVED_TO_WHERE_YOU_WERE_BEFORE_THE_CEREMONY_OF_CHAOS,
        &[SmParam::Byte(left)],
    );
    if left > 0 {
        let next = if left > 10 { left - 10 } else { left - 1 };
        step_in(
            world,
            (left - next) as u64 * 1000,
            CeremonyStep::LeavesIn(id, next),
        );
        return;
    }
    for c in challengers(world, id) {
        release(world, c.player);
        for buff in END_BUFFS {
            arena::cast_on_self(world, c.player, buff);
        }
        let (x, y, z) = c.from;
        death::teleport_player(world, c.player, x, y, z);
    }
    close_arena(world, id, instance);
}

fn close_arena(world: &mut World, id: u32, instance: i32) {
    world.events.ceremony.matches.retain(|m| m.id != id);
    instances::destroy(world, instance);
    if world.events.ceremony.matches.is_empty() {
        open_next(world, BETWEEN_MS);
    }
}

/// An ordinary player again, out of the instance.
fn release(world: &mut World, player: i32) {
    if helpers::is_dead(world, player) {
        arena::raise(world, player);
    }
    effects::expire_buffs_where(world, player, |_, b| b.skill_id == ENERGY_OF_CHAOS.0);
    // Round 20: the three potions not drunk stay in the bag, as in Java
    // (they work in the arenas only).
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.visible_name = None;
        p.on_solo_event = false;
        p.on_event = false;
    }
    for summon in servitor::servitors_of(world, player) {
        world.objects.remove_component::<Immobilized>(&summon);
        if world
            .objects
            .has_component::<data::model::components::space::HiddenNpc>(&summon)
        {
            visibility::set_summon_invisible(world, summon, false);
        }
    }
    let instance = helpers::instance_of(world, player);
    world.instances.remove_member(instance, player, world.tick);
    world.objects.remove_component::<InstanceId>(&player);
    hold(world, player, false);
    for packet in [
        server_packets::ex_curious_house_leave(),
        server_packets::ex_curious_house_observe_mode(false),
    ] {
        helpers::send_to_player(world, player, packet);
    }
}

/// Off the match's list. An arena nobody is left in closes.
fn drop_out(world: &mut World, player: i32) -> Option<(i32, i32, i32)> {
    let id = match_id_of(world, player)?;
    let m = match_mut(world, id)?;
    let at = m.challengers.iter().position(|c| c.player == player)?;
    let from = m.challengers.remove(at).from;
    let (instance, empty) = (m.instance, m.challengers.is_empty());
    release(world, player);
    if empty {
        close_arena(world, id, instance);
    }
    Some(from)
}

/// `RequestLeaveCuriousHouse`: whoever gives up goes to Rune, as the Butler
/// says.
pub(crate) fn handle_leave(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if drop_out(world, player).is_none() {
        return;
    }
    helpers::send_sm_bare_to_player(
        world,
        player,
        sm_ids::YOU_HAVE_BEEN_TRANSPORTED_OUT_OF_THE_CEREMONY_OF_CHAOS_AS_YOU_HAVE_FORFEITED_THE_MATCH,
    );
    let (x, y, z) = RUNE;
    death::teleport_player(world, player, x, y, z);
}

pub(crate) fn on_logout(world: &mut World, player: i32) {
    unregister(world, player);
    if let Some(from) = drop_out(world, player) {
        crate::game_loop::space::position::set_position(world, player, from);
    }
}

// --- the month's Ruler -------------------------------------------------------

/// `DailyResetManager.resetCeremonyOfChaos`, on the 1st: who won the most
/// marks is the Ruler for a month.
pub(crate) fn monthly_reset(world: &mut World) {
    let top = global_vars::get_i64(world, TOP_MEMBER, 0);
    global_vars::set(world, TRUE_HERO, top);
    global_vars::set(world, TRUE_HERO_REWARDED, false);
    global_vars::set(world, TOP_MARKS, 0);
    global_vars::set(world, TOP_MEMBER, 0);
    for player in world.in_game_player_oids().collect::<Vec<_>>() {
        if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
            p.true_hero = false;
        }
    }
}

/// `EnterWorld`: the Ruler's aura, and once their reward.
pub(crate) fn on_login(world: &mut World, player: i32) {
    if global_vars::get_i64(world, TRUE_HERO, 0) != i64::from(player) {
        return;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.true_hero = true;
    }
    if global_vars::get_bool(world, TRUE_HERO_REWARDED, true) {
        return;
    }
    global_vars::set(world, TRUE_HERO_REWARDED, true);
    let cfg = world.cfg.ceremony_of_chaos.clone();
    for (item, count) in cfg.monthly_winner_rewards {
        arena::give(world, player, item, count);
    }
    if cfg.monthly_winner_fame > 0 {
        crate::game_loop::siege::set_fame_clamped(world, player, |fame| {
            fame.saturating_add(cfg.monthly_winner_fame)
        });
        if let Some(client_id) = helpers::client_for_player(world, player) {
            helpers::send_message(
                world,
                client_id,
                &format!(
                    "You have been rewarded with {} fame points.",
                    cfg.monthly_winner_fame
                ),
            );
        }
    }
    let clan = crate::game_loop::clans::clan_of_or_zero(world, player);
    if clan != 0 && cfg.monthly_winner_clan_reputation > 0 {
        crate::game_loop::clans::add_clan_reputation(
            world,
            clan,
            cfg.monthly_winner_clan_reputation,
        );
    }
}
