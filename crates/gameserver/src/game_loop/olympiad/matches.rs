//! The bouts: the game-manager sweep that draws them (`OlympiadGameManager`),
//! the stadium's own clock (`OlympiadGameTask`), and what happens to the two
//! fighters on the way in and out (`AbstractOlympiadGame`,
//! `OlympiadGameNormal`). The verdict is in [`super::verdict`].

use super::GAME_MANAGER_PERIOD_MS;
use super::fire_at;
use super::send_sm_int;
use super::stadium;
use crate::game_loop::helpers;
use crate::game_loop::helpers::send_sm_bare_to_player as send_sm;
use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::servitor;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::space::InstanceId;
use data::model::components::stats::Vitals;
use data::model::olympiad::{CompetitionType, Fighter, MatchState, OlympiadMatch};
use network::server_packets as sp;
use network::server_packets::{SmParam, sm_ids};

/// Java `Player.isInOlympiadMode()`: from the port into the arena to the port
/// back, so neither while waiting for it nor while registered or spectating.
pub(crate) fn in_match(world: &World, object_id: i32) -> bool {
    world.olympiad.is_in_mode(object_id)
}

/// Java `isInOlympiadMode() && isOlympiadStart()`: the battle is on.
pub(crate) fn is_fighting(world: &World, object_id: i32) -> bool {
    world.olympiad.is_in_mode(object_id)
        && world
            .olympiad
            .match_of(object_id)
            .is_some_and(OlympiadMatch::is_battle_started)
}

/// Java `isInOlympiadMode() && !isOlympiadStart()`: in the arena with the
/// battle not begun, or already over. Nothing hostile is allowed.
pub(crate) fn is_held_back(world: &World, object_id: i32) -> bool {
    world.olympiad.is_in_mode(object_id) && !is_fighting(world, object_id)
}

/// Java's `isInOlympiadMode() && (getOlympiadGameId() == target.getOlympiadGameId())`
/// — the two players are opponents in the *same* running match.
pub(crate) fn same_match(world: &World, a: i32, b: i32) -> bool {
    a != b && world.olympiad.match_of(a).is_some_and(|m| m.contains(b))
}

// --- the draw (`OlympiadGameManager`) ---------------------------------------

/// Sweeps with too few waiting before they are told so (`_delay >= 10`).
const SWEEPS_BEFORE_DELAY_NOTICE: u32 = 10;

/// `OlympiadGameManager.run`, every 30 s while the window is open.
pub(crate) fn handle_game_manager(world: &mut World) {
    if !world.olympiad.in_comp_period {
        return; // window closed — the sweep stops until it reopens
    }
    make_matches(world);
    world.scheduler.schedule(
        fire_at(world, GAME_MANAGER_PERIOD_MS),
        ScheduledTask::OlympiadGameManager,
    );
}

/// Fill the idle stadiums: class bouts first while a class group is ready,
/// then class-irrelevant ones.
fn make_matches(world: &mut World) {
    let classed_min = world.cfg.olympiad.classed_participants;
    let mut ready_classes: Vec<i32> = world
        .olympiad
        .class_registers
        .iter()
        .filter(|(_, set)| set.len() >= classed_min)
        .map(|(&group, _)| group)
        .collect();
    let non_classed =
        world.olympiad.non_class_registers.len() >= world.cfg.olympiad.nonclassed_participants;
    if ready_classes.is_empty() && !non_classed {
        world.olympiad.delayed_sweeps += 1;
        if world.olympiad.delayed_sweeps >= SWEEPS_BEFORE_DELAY_NOTICE {
            world.olympiad.delayed_sweeps = 0;
            for &id in world
                .olympiad
                .non_class_registers
                .iter()
                .chain(world.olympiad.class_registers.values().flatten())
            {
                send_sm(
                    world,
                    id,
                    sm_ids::THE_GAMES_MAY_BE_DELAYED_DUE_TO_AN_INSUFFICIENT_NUMBER_OF_PLAYERS_WAITING,
                );
            }
        }
        return;
    }
    world.olympiad.delayed_sweeps = 0;
    for arena in 0..stadium::STADIUM_COUNT {
        if world.olympiad.match_in(arena).is_some() {
            continue;
        }
        if let Some((one, two)) = draw_classed(world, &mut ready_classes) {
            start_match(world, arena, CompetitionType::Classed, one, two);
            continue;
        }
        if non_classed && let Some((one, two)) = draw_pair(world, None) {
            start_match(world, arena, CompetitionType::NonClassed, one, two);
            continue;
        }
        break;
    }
}

/// `OlympiadGameClassed.createGame`: a random ready class group gives the
/// pair; one that cannot is out for this sweep.
fn draw_classed(world: &mut World, ready: &mut Vec<i32>) -> Option<(i32, i32)> {
    while !ready.is_empty() {
        let index = world.roll(ready.len() as i32) as usize;
        if let Some(pair) = draw_pair(world, Some(ready[index])) {
            return Some(pair);
        }
        ready.remove(index);
    }
    None
}

/// `OlympiadGameNormal.createListOfParticipants`: two random online players
/// out of a waiting list. The offline ones met on the way are dropped.
fn draw_pair(world: &mut World, class_group: Option<i32>) -> Option<(i32, i32)> {
    while waiting(world, class_group) > 1 {
        let Some(one) = take_random(world, class_group) else {
            break;
        };
        if !is_online(world, one) {
            continue;
        }
        let Some(two) = take_random(world, class_group) else {
            break;
        };
        if !is_online(world, two) {
            if let Some(set) = waiting_list(world, class_group) {
                set.insert(one);
            }
            continue;
        }
        return Some((one, two));
    }
    None
}

fn waiting_list(
    world: &mut World,
    class_group: Option<i32>,
) -> Option<&mut rustc_hash::FxHashSet<i32>> {
    match class_group {
        None => Some(&mut world.olympiad.non_class_registers),
        Some(group) => world.olympiad.class_registers.get_mut(&group),
    }
}

fn waiting(world: &mut World, class_group: Option<i32>) -> usize {
    waiting_list(world, class_group).map_or(0, |set| set.len())
}

fn take_random(world: &mut World, class_group: Option<i32>) -> Option<i32> {
    let len = waiting(world, class_group);
    let index = world.roll(len as i32) as usize;
    let set = waiting_list(world, class_group)?;
    let id = *set.iter().nth(index)?;
    set.remove(&id);
    Some(id)
}

pub(super) fn is_online(world: &World, object_id: i32) -> bool {
    world.objects.get_component::<Player>(&object_id).is_some()
}

/// `new Participant(player, side)`.
fn fighter(world: &World, object_id: i32) -> Fighter {
    let Some(p) = world.objects.get_component::<Player>(&object_id) else {
        return Fighter::new(object_id, "-".to_string(), 0);
    };
    let mut f = Fighter::new(object_id, p.name.clone(), p.base_class_id);
    f.clan_id = p.clan_id;
    f.clan_name = world
        .clans
        .get(&p.clan_id)
        .map(|c| c.name.clone())
        .unwrap_or_default();
    f
}

/// `OlympiadGameTask.attachGame`: the stadium takes the pair and its clock
/// starts.
pub(crate) fn start_match(
    world: &mut World,
    arena: usize,
    kind: CompetitionType,
    one: i32,
    two: i32,
) {
    let m = OlympiadMatch::new(arena, kind, fighter(world, one), fighter(world, two));
    tracing::info!("Olympiad: match in arena {arena}: {one} vs {two}.");
    world.olympiad.matches.push(m);
    handle_game_task(world, arena);
}

// --- the stadium's clock (`OlympiadGameTask`) -------------------------------

const TELEPORT_TO_ARENA_TIMES: &[i64] = &[120, 60, 30, 15, 10, 5, 4, 3, 2, 1, 0];
const BATTLE_START_TIME_FIRST: &[i64] = &[60, 55, 50, 40, 30, 20, 10, 0];
const BATTLE_START_TIME_SECOND: &[i64] = &[10, 5, 4, 3, 2, 1, 0];
const BATTLE_END_TIME_SECOND: &[i64] = &[120, 60, 30, 10, 5];
const TELEPORT_TO_TOWN_TIMES: &[i64] = &[40, 30, 20, 10, 5, 4, 3, 2, 1, 0];

/// `OlympiadGameTask.getDelay`: the next mark below `now`, and the seconds to
/// it. Past the last but one there is none: −1, a second later.
fn next_mark(times: &[i64], now: i64) -> (i64, i64) {
    times[..times.len() - 1]
        .iter()
        .find(|&&t| t < now)
        .map_or((-1, 1), |&t| (t, now - t))
}

fn set_clock(world: &mut World, arena: usize, state: MatchState, countdown: i64) {
    if let Some(m) = world.olympiad.matches.iter_mut().find(|m| m.arena == arena) {
        m.state = state;
        m.countdown = countdown;
    }
}

/// `OlympiadGameTask.run`: one step of the stadium's clock.
pub(crate) fn handle_game_task(world: &mut World, arena: usize) {
    let Some(m) = world.olympiad.match_in(arena).cloned() else {
        return;
    };
    let mut delay = 1;
    match m.state {
        MatchState::Begin => {
            let wait = world.cfg.olympiad.wait_time_secs;
            set_clock(world, arena, MatchState::TeleportToArena, wait);
        }
        MatchState::TeleportToArena => {
            if m.countdown > 0 {
                tell_fighters_int(
                    world,
                    &m,
                    sm_ids::YOU_WILL_BE_MOVED_TO_THE_OLYMPIAD_STADIUM_IN_S1_SEC,
                    m.countdown,
                );
            }
            if m.countdown == 1 {
                for f in &m.fighters {
                    // `OlympiadGameNormal`: `stopTransformation(true)`.
                    crate::game_loop::admin::transforms::stop_transformation(world, f.object_id);
                }
            }
            let (next, wait) = next_mark(TELEPORT_TO_ARENA_TIMES, m.countdown);
            delay = wait;
            let state = if next <= 0 {
                MatchState::GameStarted
            } else {
                m.state
            };
            set_clock(world, arena, state, next);
        }
        MatchState::GameStarted => {
            if start_game(world, arena) {
                set_clock(
                    world,
                    arena,
                    MatchState::BattleCountdownFirst,
                    BATTLE_START_TIME_FIRST[0],
                );
                super::observer::refresh_observers(world, arena);
                delay = 5;
            } else {
                set_clock(world, arena, MatchState::GameStopped, 0);
            }
        }
        MatchState::BattleCountdownFirst => {
            if m.countdown == 55 {
                for f in &m.fighters {
                    crate::game_loop::admin::vitals::heal_creature(world, f.object_id);
                }
            } else if m.countdown > 0 {
                announce_start(world, arena, m.countdown);
            }
            let (next, wait) = next_mark(BATTLE_START_TIME_FIRST, m.countdown);
            delay = wait;
            if next > 0 {
                set_clock(world, arena, m.state, next);
            } else {
                set_invulnerable(world, &m, true);
                for f in fighters_mut(world, arena) {
                    f.damage = 0;
                }
                stadium::set_doors(world, arena, true);
                let (next, wait) = next_mark(BATTLE_START_TIME_SECOND, BATTLE_START_TIME_SECOND[0]);
                delay = wait;
                set_clock(world, arena, MatchState::BattleCountdownSecond, next);
            }
        }
        MatchState::BattleCountdownSecond => {
            if m.countdown > 0 {
                announce_start(world, arena, m.countdown);
            }
            let (next, wait) = next_mark(BATTLE_START_TIME_SECOND, m.countdown);
            delay = wait;
            if next > 0 {
                set_clock(world, arena, m.state, next);
            } else {
                set_clock(world, arena, MatchState::BattleStarted, 0);
                set_invulnerable(world, &m, false);
            }
        }
        MatchState::BattleStarted => {
            stadium::delete_buffers(world, arena);
            if m.fighters.iter().all(|f| is_present(world, f)) {
                start_battle(world, arena);
            } else {
                set_clock(world, arena, MatchState::GameStopped, 0);
            }
        }
        MatchState::BattleInProgress => {
            let fought = m.countdown + 1000;
            let limit = world.cfg.olympiad.battle_ms;
            let remaining = (limit - fought) / 1000;
            if BATTLE_END_TIME_SECOND.contains(&remaining) {
                stadium::broadcast(
                    world,
                    arena,
                    &sp::system_message_with(
                        sm_ids::THE_GAME_WILL_END_IN_S1_SEC,
                        &[SmParam::Int(remaining as i32)],
                    ),
                );
            }
            let over = m
                .fighters
                .iter()
                .any(|f| !is_present(world, f) || helpers::is_dead(world, f.object_id));
            let state = if over || fought > limit {
                MatchState::GameStopped
            } else {
                m.state
            };
            set_clock(world, arena, state, fought);
        }
        MatchState::GameStopped => {
            super::verdict::validate_winner(world, arena);
            // F259: after a default nobody was moved. Java still strips the
            // opponent who was ready, makes them invulnerable where they
            // stand and counts forty seconds to a return to town.
            if m.fighters.iter().any(|f| f.defaulted) {
                world.olympiad.matches.retain(|x| x.arena != arena);
                return;
            }
            let (next, wait) = next_mark(TELEPORT_TO_TOWN_TIMES, TELEPORT_TO_TOWN_TIMES[0]);
            delay = wait;
            set_clock(world, arena, MatchState::TeleportToTown, next);
            for oid in present(world, &m) {
                clean_effects(world, oid);
            }
            set_invulnerable(world, &m, true);
            stadium::update_zone_status(world, arena);
        }
        MatchState::TeleportToTown => {
            if m.countdown > 0 {
                tell_fighters_int(
                    world,
                    &m,
                    sm_ids::YOU_WILL_BE_MOVED_BACK_TO_TOWN_IN_S1_SEC,
                    m.countdown,
                );
            }
            let (next, wait) = next_mark(TELEPORT_TO_TOWN_TIMES, m.countdown);
            delay = wait;
            let state = if next <= 0 {
                MatchState::Cleanup
            } else {
                m.state
            };
            set_clock(world, arena, state, next);
        }
        MatchState::Cleanup => {
            set_invulnerable(world, &m, false);
            for oid in present(world, &m) {
                status_back(world, oid);
            }
            for f in &m.fighters {
                if is_present(world, f) {
                    port_back(world, f);
                }
            }
            world.olympiad.matches.retain(|x| x.arena != arena);
            stadium::set_doors(world, arena, false);
            return;
        }
    }
    world.scheduler.schedule(
        fire_at(world, delay * 1000),
        ScheduledTask::OlympiadGameTask { arena },
    );
}

/// Still in the world, and never gone since the game started.
fn is_present(world: &World, f: &Fighter) -> bool {
    !f.disconnected && is_online(world, f.object_id)
}

fn present(world: &World, m: &OlympiadMatch) -> Vec<i32> {
    m.fighters
        .iter()
        .filter(|f| is_present(world, f))
        .map(|f| f.object_id)
        .collect()
}

pub(super) fn fighters_mut(world: &mut World, arena: usize) -> impl Iterator<Item = &mut Fighter> {
    world
        .olympiad
        .matches
        .iter_mut()
        .filter(move |m| m.arena == arena)
        .flat_map(|m| m.fighters.iter_mut())
}

fn tell_fighters_int(world: &World, m: &OlympiadMatch, sm: i16, value: i64) {
    for f in &m.fighters {
        send_sm_int(world, f.object_id, sm, value as i32);
    }
}

fn announce_start(world: &World, arena: usize, seconds: i64) {
    stadium::broadcast(
        world,
        arena,
        &sp::system_message_with(
            sm_ids::THE_MATCH_WILL_START_IN_S1_SEC,
            &[SmParam::Int(seconds as i32)],
        ),
    );
}

/// `makePlayersInvul` / `removePlayersInvul`. F259: a fighter who left and
/// came back is in town by now and keeps out of it.
fn set_invulnerable(world: &mut World, m: &OlympiadMatch, on: bool) {
    for oid in present(world, m) {
        helpers::update_admin_flags(world, oid, |f| f.invul = on);
    }
}

// --- into the arena ---------------------------------------------------------

/// `OlympiadGameTask.startGame`: `false` when a fighter defaulted.
fn start_game(world: &mut World, arena: usize) -> bool {
    if check_defaulted(world, arena) {
        return false;
    }
    stadium::set_doors(world, arena, false);
    stadium::spawn_buffers(world, arena);
    let instance = stadium::instance_of_stadium(world, arena);
    let Some(ids) = world
        .olympiad
        .match_in(arena)
        .map(|m| [m.fighters[0].object_id, m.fighters[1].object_id])
    else {
        return false;
    };
    for (side, oid) in ids.into_iter().enumerate() {
        port_to_arena(world, arena, side, oid, instance);
    }
    for oid in ids {
        removals(world, oid);
    }
    if world.cfg.olympiad.announce_games {
        stadium::announce(world, arena);
    }
    true
}

/// `OlympiadGameNormal.checkDefaulted`: who is not fit to fight, and what the
/// other one is told about it.
fn check_defaulted(world: &mut World, arena: usize) -> bool {
    let Some(ids) = world
        .olympiad
        .match_in(arena)
        .map(|m| [m.fighters[0].object_id, m.fighters[1].object_id])
    else {
        return true;
    };
    let mut any = false;
    for (side, oid) in ids.into_iter().enumerate() {
        let Some(reason) = default_reason(world, oid) else {
            continue;
        };
        any = true;
        if let Some(f) = fighters_mut(world, arena).nth(side) {
            f.defaulted = true;
        }
        send_sm(world, ids[1 - side], reason);
    }
    any
}

/// `AbstractOlympiadGame.checkDefaulted`: the line for the opponent, with the
/// fighter told their own reason.
fn default_reason(world: &World, oid: i32) -> Option<i16> {
    const GONE: i16 = sm_ids::YOUR_OPPONENT_MADE_HASTE_WITH_THEIR_TAIL_BETWEEN_THEIR_LEGS_THE_MATCH_HAS_BEEN_CANCELLED;
    const UNFIT: i16 = sm_ids::YOUR_OPPONENT_DOES_NOT_MEET_THE_REQUIREMENTS_TO_DO_BATTLE_THE_MATCH_HAS_BEEN_CANCELLED;
    let Some(p) = world.objects.get_component::<Player>(&oid) else {
        return Some(GONE);
    };
    if helpers::client_for_player(world, oid).is_none() {
        return Some(GONE);
    }
    if super::is_observing(world, oid)
        || crate::game_loop::space::observation::is_observing(world, oid)
    {
        return Some(UNFIT);
    }
    let name = SmParam::PlayerName(p.name.clone());
    if helpers::is_dead(world, oid) {
        send_sm_to_player(
            world,
            oid,
            sm_ids::C1_IS_CURRENTLY_DEAD_AND_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD,
            &[name],
        );
        return Some(UNFIT);
    }
    if p.is_subclass_active() {
        send_sm_to_player(
            world,
            oid,
            sm_ids::C1_DOES_NOT_MEET_THE_PARTICIPATION_REQUIREMENTS_YOU_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD_BECAUSE_YOU_HAVE_CHANGED_YOUR_CLASS_TO_SUBCLASS,
            &[name],
        );
        return Some(UNFIT);
    }
    if p.cursed_weapon_equipped_id != 0 {
        send_sm_to_player(
            world,
            oid,
            sm_ids::C1_DOES_NOT_MEET_THE_PARTICIPATION_REQUIREMENTS_THE_OWNER_OF_S2_CANNOT_PARTICIPATE_IN_THE_OLYMPIAD,
            &[name, SmParam::ItemName(p.cursed_weapon_equipped_id)],
        );
        return Some(UNFIT);
    }
    if !inventory_under_90(world, oid) {
        send_sm_to_player(
            world,
            oid,
            sm_ids::C1_DOES_NOT_MEET_THE_PARTICIPATION_REQUIREMENTS_AS_THE_INVENTORY_WEIGHT_SLOT_IS_FILLED_BEYOND_80,
            &[name],
        );
        return Some(UNFIT);
    }
    None
}

/// How many items the player holds, quest items too, and how many they may.
pub(crate) fn inventory_fill(world: &World, oid: i32) -> (usize, i32) {
    let size = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&oid)
        .map_or(0, |inv| inv.items().len());
    let limit = crate::game_loop::stats::weight::inventory_limit(world, oid);
    (size, limit)
}

/// `isInventoryUnder90(true)`: quest items count too.
fn inventory_under_90(world: &World, oid: i32) -> bool {
    let (size, limit) = inventory_fill(world, oid);
    size as f64 <= f64::from(limit) * 0.9
}

/// `AbstractOlympiadGame.portPlayerToArena`.
fn port_to_arena(world: &mut World, arena: usize, side: usize, oid: i32, instance: i32) {
    let from = pos_of(world, oid);
    if let Some(f) = fighters_mut(world, arena).nth(side) {
        f.return_pos = from;
    }
    crate::game_loop::character::sit_stand::stand_up(world, oid);
    crate::game_loop::combat::target::drop_target_notify(world, oid);
    world.olympiad.in_mode.insert(oid);
    world.objects.add_components(&oid, InstanceId(instance));
    let (x, y, z) = stadium::arena_of(arena).spawns[side];
    crate::game_loop::death::teleport_player(world, oid, x, y, z);
    helpers::send_to_player(world, oid, sp::ex_olympiad_mode(2));
    // `OpNotOlympiad` passives (the sealed and expertise runes) go off. Java
    // gets there through `removals`' effect stops, each a `recalculateStats`;
    // the port re-reads them where the mode flips, which is the same moment
    // with or without a buff to strip.
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, oid);
}

/// `AbstractOlympiadGame.removals`: nobody brings anything into the arena.
fn removals(world: &mut World, oid: i32) {
    strip_effects(world, oid);
    crate::game_loop::clans::clan_skills::remove_clan_skills_from_member(world, oid);
    crate::game_loop::combat::attack::abort_attack(world, oid);
    crate::game_loop::skills::cast::abort_cast(world, oid);
    helpers::update_admin_flags(world, oid, |f| f.hidden = false);
    crate::game_loop::admin::vitals::heal_creature(world, oid);
    if let Some(pet) = servitor::pet_of(world, oid) {
        servitor::unsummon(world, pet);
    }
    for s in servitor::servitors_of(world, oid) {
        strip_effects(world, s);
        crate::game_loop::combat::attack::abort_attack(world, s);
        crate::game_loop::skills::cast::abort_cast(world, s);
    }
    crate::game_loop::skills::cubic::stop_cubics_by_others(world, oid);
    expel_from_party(world, oid);
    if world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.agathion_id > 0)
    {
        crate::game_loop::skills::cubic::clear_agathion(world, oid);
        crate::game_loop::character::player_info::broadcast_user_info(world, oid);
    }
    crate::game_loop::items::check_item_restriction(world, oid);
    enable_skills(world, oid);
}

/// Out of the party, as if thrown out of it; nothing without one.
pub(crate) fn expel_from_party(world: &mut World, oid: i32) {
    use data::model::components::social::PartyRef;
    if let Some(&PartyRef(party)) = world.objects.get_component::<PartyRef>(&oid) {
        crate::game_loop::party::remove_party_member(
            world,
            party,
            oid,
            crate::game_loop::party::LeaveType::Expelled,
        );
    }
}

/// Forgets the running reuse of the skills with these reuse keys.
pub(crate) fn clear_reuses(world: &mut World, oid: i32, keys: &[i32]) {
    if let Some(r) = world
        .objects
        .get_component_mut::<data::model::components::skills::Reuses>(&oid)
    {
        for key in keys {
            r.0.remove(key);
        }
    }
}

/// "enable skills with cool time <= 15 minutes".
pub(crate) fn enable_skills(world: &mut World, oid: i32) {
    const FIFTEEN_MINUTES_MS: i32 = 900_000;
    let keys: Vec<i32> = world
        .objects
        .get_component::<data::model::components::skills::SkillBook>(&oid)
        .map(|b| {
            b.0.iter()
                .map(|(&id, &level)| (id, level))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, level)| crate::game_loop::skills::skill_by_id(world, id, level))
        .filter(|s| s.reuse_delay <= FIFTEEN_MINUTES_MS)
        .map(|s| s.reuse_key())
        .collect();
    if let Some(d) = world
        .objects
        .get_component_mut::<data::model::components::skills::DisabledSkills>(&oid)
    {
        for key in &keys {
            d.0.remove(key);
        }
    }
    clear_reuses(world, oid, &keys);
    crate::game_loop::admin::refresh_skill_list(world, oid);
    let packet = world
        .objects
        .get_component::<data::model::components::skills::Reuses>(&oid)
        .map(|r| sp::skill_cool_time(r, world.tick, &world.data.skill_data));
    if let Some(packet) = packet {
        helpers::send_to_player(world, oid, packet);
    }
}

/// `stopAllEffectsExceptThoseThatLastThroughDeath`, then every effect of a
/// skill that is `blockedInOlympiad`.
pub(crate) fn strip_effects(world: &mut World, oid: i32) {
    crate::game_loop::skills::effects::expire_buffs_where(world, oid, |world, b| {
        !b.passive
            && world
                .data
                .skill_data
                .get(b.skill_id, b.skill_level)
                .is_none_or(|s| !s.stay_after_death || s.blocked_in_olympiad)
    });
}

/// `OlympiadGameTask.startBattle` with both there.
fn start_battle(world: &mut World, arena: usize) {
    set_clock(world, arena, MatchState::BattleInProgress, 0);
    let now = commons::util::now_millis();
    if let Some(m) = world.olympiad.matches.iter_mut().find(|m| m.arena == arena) {
        m.start_time = now;
    }
    let Some(m) = world.olympiad.match_in(arena).cloned() else {
        return;
    };
    // `makeCompetitionStart`: `updateEffectIcons()` for both fighters.
    for f in &m.fighters {
        crate::game_loop::skills::effects::icons::update_effect_icons(world, f.object_id);
    }
    for side in 0..2 {
        stadium::broadcast(world, arena, &stadium::user_info(world, &m, side));
    }
    stadium::broadcast(
        world,
        arena,
        &sp::system_message_with(sm_ids::THE_MATCH_HAS_STARTED_FIGHT, &[]),
    );
    stadium::update_zone_status(world, arena);
}

// --- the fight --------------------------------------------------------------

/// `OlympiadGameManager.notifyCompetitorDamage`: what a fighter, their summon,
/// trap, clone or cubic dealt to the other side.
pub(crate) fn add_damage(world: &mut World, attacker: i32, target: i32, damage: i32) {
    let owner = crate::game_loop::combat::pvp::acting_player(world, attacker);
    if !world.olympiad.is_in_mode(owner)
        || !world.olympiad.is_in_mode(target)
        || !same_match(world, owner, target)
        || crate::game_loop::skills::abnormal::is_hp_blocked(world, target)
    {
        return;
    }
    for m in &mut world.olympiad.matches {
        if let Some(side) = m.side_of(owner) {
            m.fighters[side].damage = m.fighters[side].damage.saturating_add(damage);
        }
    }
}

/// Attack and cast aborted, intention idle.
fn abort_actions(world: &mut World, oid: i32) {
    crate::game_loop::combat::attack::abort_attack(world, oid);
    crate::game_loop::skills::cast::abort_cast(world, oid);
    world
        .objects
        .remove_component::<data::model::components::combat::Intent>(&oid);
}

/// `PlayerStatus.reduceHp`: a fighter who runs out of HP does not die. They
/// drop what they are doing and the stadium's clock finds them down.
pub(crate) fn fall(world: &mut World, oid: i32) {
    abort_actions(world, oid);
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&oid) {
        v.dead = true;
        v.cur_hp = 0.0;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.pending_revive = true;
    }
    for summon in servitor::summons_of(world, oid) {
        servitor::summon_stop(world, summon);
    }
}

// --- and out again ----------------------------------------------------------

/// `AbstractOlympiadGame.cleanEffects`.
fn clean_effects(world: &mut World, oid: i32) {
    stop(world, oid);
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&oid) {
        v.dead = false;
    }
    strip_effects(world, oid);
    crate::game_loop::skills::effects::souls::clear_souls(world, oid);
    crate::game_loop::skills::effects::charges::clear_charges(world, oid);
    // `setAgathionId(0)`, with no packet.
    crate::game_loop::skills::cubic::clear_agathion(world, oid);
    for summon in servitor::summons_of(world, oid) {
        if !helpers::is_dead(world, summon) {
            crate::game_loop::combat::attack::abort_attack(world, summon);
            crate::game_loop::skills::cast::abort_cast(world, summon);
            servitor::summon_stop(world, summon);
            strip_effects(world, summon);
        }
    }
    crate::game_loop::admin::vitals::heal_creature(world, oid);
}

/// Target dropped, attack and cast aborted, intention idle.
pub(crate) fn stop(world: &mut World, oid: i32) {
    crate::game_loop::combat::target::drop_target_notify(world, oid);
    abort_actions(world, oid);
    crate::game_loop::combat::forget_queued_actions(world, oid);
}

/// `AbstractOlympiadGame.playerStatusBack`.
fn status_back(world: &mut World, oid: i32) {
    crate::game_loop::admin::transforms::remove_transform(world, oid);
    world.olympiad.in_mode.remove(&oid);
    helpers::send_to_player(world, oid, sp::ex_olympiad_mode(0));
    // …and back on. Java recalculates here only for a clan member
    // (`addSkillEffects`); a clanless player kept the runes off until the next
    // recalculation, a stale-state bug not kept.
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, oid);
    let clan = crate::game_loop::clans::clan_of_or_zero(world, oid);
    if clan != 0 {
        crate::game_loop::clans::clan_skills::apply_clan_skills_to_member(world, clan, oid);
        crate::game_loop::admin::refresh_skill_list(world, oid);
    }
    crate::game_loop::admin::vitals::heal_creature(world, oid);
}

/// A fighter's `Player._lastLoc`: set by `portPlayerToArena` (Java
/// `AbstractOlympiadGame.java:184`) and unset by `portPlayerBack`, so
/// `storeCharBase` saves the pre-arena spot during the match. The match is
/// dropped at cleanup, right after the port back. A disconnected (or jailed)
/// fighter is left out: the leave path already moved the stored position, and
/// Java saving the pre-arena spot for a jailed fighter would let them out of
/// jail at the next login (J, fixed).
pub(crate) fn saved_position(world: &World, oid: i32) -> Option<(i32, i32, i32)> {
    world
        .olympiad
        .matches
        .iter()
        .filter_map(|m| m.side_of(oid).map(|side| &m.fighters[side]))
        .find(|f| !f.disconnected)
        .and_then(|f| f.return_pos)
}

/// `AbstractOlympiadGame.portPlayerBack`.
fn port_back(world: &mut World, f: &Fighter) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&f.object_id) {
        p.pending_revive = false;
    }
    world.objects.remove_component::<InstanceId>(&f.object_id);
    if let Some((x, y, z)) = f.return_pos {
        crate::game_loop::death::teleport_player(world, f.object_id, x, y, z);
    }
}

/// `OlympiadManager.removeDisconnectedCompetitor`, from `Player.deleteMe`: the
/// player leaves the waiting lists, and a bout already in the arena is lost.
/// They are saved where they were before it. (Java saves the arena's own
/// coordinates and leaves them there at the next login, F259.)
pub(crate) fn on_leave_world(world: &mut World, oid: i32) {
    let back = forfeit(world, oid);
    if world.olympiad.in_mode.contains(&oid) {
        get_up(world, oid);
        world.olympiad.in_mode.remove(&oid);
        leave_stadium_to(world, oid, back);
    }
    super::observer::on_leave_world(world, oid);
}

/// The same for somebody who is jailed and stays in the world
/// (`JailHandler.applyToPlayer`); the jail does the teleport.
pub(crate) fn on_jailed(world: &mut World, oid: i32) {
    forfeit(world, oid);
    if world.olympiad.in_mode.contains(&oid) {
        get_up(world, oid);
        helpers::update_admin_flags(world, oid, |f| f.invul = false);
        status_back(world, oid);
        world.objects.remove_component::<InstanceId>(&oid);
    }
}

/// A fallen fighter is whole again: the fall was no death.
fn get_up(world: &mut World, oid: i32) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.pending_revive = false;
    }
    let fallen = helpers::is_dead(world, oid);
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&oid) {
        v.dead = false;
    }
    if fallen {
        crate::game_loop::admin::vitals::heal_creature(world, oid);
    }
}

/// Off the waiting lists, and a bout past its start is lost. Returns where the
/// fighter came from.
fn forfeit(world: &mut World, oid: i32) -> Option<(i32, i32, i32)> {
    world.olympiad.remove_registration(oid);
    let mut back = None;
    for m in &mut world.olympiad.matches {
        if !m.is_game_started() {
            continue;
        }
        if let Some(side) = m.side_of(oid) {
            m.fighters[side].disconnected = true;
            back = m.fighters[side].return_pos;
        }
    }
    back
}

/// Out of the stadium's instance to `back`, for somebody who is leaving the
/// world: only the stored position moves.
pub(super) fn leave_stadium_to(world: &mut World, oid: i32, back: Option<(i32, i32, i32)>) {
    world.objects.remove_component::<InstanceId>(&oid);
    if let Some(place) = back {
        crate::game_loop::space::position::write_position(world, oid, place);
    }
}
