//! Duels (`Duel`, `DuelManager`, the `RequestDuel*` packets), 1v1 and party.
//!
//! A duel is created on the answer (`DuelManager.addDuel`), counts down
//! (`ScheduleStartDuelTask`: 3 s, then the count-4 step that saves every
//! duellist's condition and, for a party duel, ports both parties into an
//! Olympiad arena instance and waits 20 s; then 3, 2, 1, begin), and once
//! started is checked every second (`checkEndDuelCondition`). A decided duel
//! kneels the loser and ends 5 s later; a cancelled one ends at once.
//!
//! The per-player state is Java's: `StartingDuel` from creation, then a
//! `DuelRef` (duel id + `DUELSTATE_*`) from `startDuel` to `setInDuel(0)`. A
//! lethal blow on a duellist leaves 1 HP and marks them `DEAD`
//! (`PlayerStatus.reduceHp`, whoever struck it); the opponent becomes
//! `WINNER`, which the next check reads.
//!
//! Kept from Java:
//! - the duel's end time is fixed at creation, so the countdown (26 s) comes
//!   out of the 120 s / 300 s;
//! - a knockout in a party duel hands the win to the other party only while
//!   a teammate of the victim is still `DUELLING`; felling the last one sets
//!   no winner and the duel runs to its timeout;
//! - `CANCELED` restores nothing (no vitals, no port back) and leaves a party
//!   in the arena instance, which is only destroyed on a decided duel;
//! - a party leader leaving their party ports every saved duellist back,
//!   clears their duel state and nulls both leaders, so the next check
//!   removes the duel without a message, `ExDuelEnd` or team reset;
//! - `teleportPlayers` picks team B's spot with `Rnd.get(size / 2, size)`,
//!   inclusive, so one time in four it indexes past the six arena spawns:
//!   Java's task dies on the exception with team A ported and nobody
//!   counting on; the port stops the same way;
//! - `startDuel` finding a leader already in a duel drops the duel silently,
//!   leaving `_startingDuel` set on everyone.

use crate::game_loop::character::player_info;
use crate::game_loop::space::instances;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{combat, helpers, party};
use crate::model::Player;
use crate::model::components::social::{DuelRef, DuelState, StartingDuel};
use crate::model::components::stats::{PlayerVitals, Vitals};
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// `Duel.PLAYER_DUEL_DURATION` — 120 s, in 100 ms ticks.
const DUEL_DURATION_TICKS: u64 = 1200;
/// `Duel.PARTY_DUEL_DURATION` — 300 s.
const PARTY_DUEL_DURATION_TICKS: u64 = 3000;
/// `DuelManager.ARENAS`: the four Olympiad arena instance templates.
const DUEL_ARENAS: [i32; 4] = [147, 148, 149, 150];
/// `Duel._countdown`'s start.
const COUNTDOWN_START: i32 = 5;
/// `ThreadPool.schedule(new ScheduleStartDuelTask(this), 3000)`.
const START_DELAY_TICKS: u64 = 30;
/// The count-4 step's "20 seconds to complete teleport and get ready".
const TELEPORT_WAIT_TICKS: u64 = 200;
/// One countdown second, and one condition check.
const SECOND_TICKS: u64 = 10;
/// `ScheduleEndDuelTask`'s 5 s after a decided duel.
const END_DELAY_TICKS: u64 = 50;
/// `RequestDuelStart`: the challenger must be within 250 units.
const DUEL_REQUEST_RANGE: f64 = 250.0;
/// `checkEndDuelCondition`: drifting more than 1600 units apart cancels it.
const DUEL_MAX_SEPARATION: f64 = 1600.0;
/// `Creature.setTeam`'s `Team.NONE`, `BLUE` and `RED`.
const TEAM_NONE: u8 = 0;
const TEAM_BLUE: u8 = 1;
const TEAM_RED: u8 = 2;
/// `SocialAction` 7, the loser's kneel.
const KNEEL: i32 = 7;
const ENGAGED_IN_PVP: &str = "The duel was canceled because a duelist engaged in PvP combat.";

/// `Duel.PlayerCondition`: the vitals (and, in a party duel, the spot) saved
/// at the count-4 step.
#[derive(Debug, Clone)]
pub struct PlayerCondition {
    pub oid: i32,
    pub hp: f64,
    pub mp: f64,
    pub cp: f64,
    pub pos: Option<(i32, i32, i32)>,
}

/// One duel (Java `Duel`), owned by `World.duels`.
#[derive(Debug, Clone)]
pub struct Duel {
    pub id: u32,
    /// The two leaders; 0 once `onRemoveFromParty` nulls them.
    pub player_a: i32,
    pub player_b: i32,
    pub party: bool,
    /// `_duelEndTime`, fixed when the duel is created.
    pub ends_at_tick: u64,
    /// `_surrenderRequest`: 0, or the team (1 or 2) that gave up.
    pub surrender: u8,
    pub countdown: i32,
    pub finished: bool,
    pub conditions: Vec<PlayerCondition>,
    /// `_duelInstance`, 0 until a party duel's teleport.
    pub instance_id: i32,
}

/// Java `DuelResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuelResult {
    Continue,
    Team1Win,
    Team2Win,
    Team1Surrender,
    Team2Surrender,
    Canceled,
    Timeout,
}

// ---------------------------------------------------------------------------
// Gates and state
// ---------------------------------------------------------------------------

/// Java `Player.canDuel()` — and, when it refuses, the message explaining why
/// (`_noDuelReason`), checked in Java's order.
///
///
/// Kept from Java: a jailed player gets the "in battle" reason, and so does
/// one on an event.
pub(crate) fn can_duel(world: &World, oid: i32) -> Result<(), i16> {
    let player = world.objects.get_component::<Player>(&oid);
    if combat::has_attack_stance(world, oid) || player.is_some_and(|p| p.jailed) {
        return Err(sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_ENGAGED_IN_BATTLE);
    }
    let Some(v) = world.objects.get_component::<Vitals>(&oid) else {
        return Err(sm_ids::YOU_ARE_UNABLE_TO_REQUEST_A_DUEL_AT_THIS_TIME);
    };
    if helpers::is_alike_dead(world, oid)
        || v.cur_hp < (v.max_hp as f64 / 2.0)
        || v.cur_mp < (v.max_mp as f64 / 2.0)
    {
        return Err(sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_S_HP_OR_MP_IS_BELOW_50);
    }
    if is_in_duel(world, oid) || world.objects.has_component::<StartingDuel>(&oid) {
        return Err(sm_ids::C1_IS_ALREADY_IN_A_DUEL);
    }
    if crate::game_loop::olympiad::in_match(world, oid) {
        return Err(
            sm_ids::C1_IS_PARTICIPATING_IN_THE_OLYMPIAD_OR_THE_CEREMONY_OF_CHAOS_AND_THEREFORE_CANNOT_DUEL,
        );
    }
    if crate::game_loop::events::arena::is_on_event(world, oid) {
        return Err(sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_ENGAGED_IN_BATTLE);
    }
    if crate::game_loop::items::cursed_weapon::is_cursed(world, oid) {
        return Err(sm_ids::C1_IS_IN_A_CHAOTIC_OR_PURPLE_STATE_AND_CANNOT_PARTICIPATE_IN_A_DUEL);
    }
    if helpers::is_in_store_mode(world, oid) {
        return Err(sm_ids::C1_CANNOT_DUEL_AS_THEY_ARE_CURRENTLY_IN_A_PRIVATE_STORE_OR_MANUFACTURE);
    }
    if player.is_some_and(|p| p.is_mounted())
        || crate::game_loop::space::boats::is_in_boat(world, oid)
    {
        return Err(sm_ids::C1_IS_RIDING_A_BOAT_FENRIR_OR_STRIDER_AND_THEREFORE_CANNOT_DUEL);
    }
    if crate::game_loop::activities::fishing::is_fishing(world, oid) {
        return Err(sm_ids::C1_CANNOT_DUEL_AS_THEY_ARE_CURRENTLY_FISHING);
    }
    if in_no_duel_zone(world, oid) {
        return Err(
            sm_ids::C1_IS_IN_AN_AREA_WHERE_DUEL_IS_NOT_ALLOWED_AND_YOU_CANNOT_APPLY_FOR_A_DUEL,
        );
    }
    Ok(())
}

/// `isInsideZone(PVP) || PEACE || SIEGE || NO_PVP`, the zone test `canDuel`
/// and `checkEndDuelCondition` share.
fn in_no_duel_zone(world: &World, oid: i32) -> bool {
    use crate::data::zone_data::ZoneKind;
    use crate::game_loop::space::zones::has_zone_flag;
    has_zone_flag(world, oid, ZoneKind::Pvp)
        || has_zone_flag(world, oid, ZoneKind::Peace)
        || crate::game_loop::admin::mounts::in_active_siege(world, oid)
        || world
            .objects
            .get_component::<crate::model::components::space::ZoneFlags>(&oid)
            .is_some_and(|f| f.no_pvp)
}

/// `Player.isInDuel()`.
pub(crate) fn is_in_duel(world: &World, oid: i32) -> bool {
    world.objects.has_component::<DuelRef>(&oid)
}

/// `Player.getDuelId()`: 0 outside a duel.
fn duel_id(world: &World, oid: i32) -> u32 {
    world
        .objects
        .get_component::<DuelRef>(&oid)
        .map_or(0, |r| r.id)
}

/// `Player.getDuelState()`; `None` is `DUELSTATE_NODUEL`.
pub(crate) fn duel_state(world: &World, oid: i32) -> Option<DuelState> {
    world
        .objects
        .get_component::<DuelRef>(&oid)
        .map(|r| r.state)
}

/// `Player.setDuelState`. Java also writes the field of a player in no duel,
/// which nothing reads until `setInDuel` resets it; here only a duellist has
/// the state.
fn set_duel_state(world: &mut World, oid: i32, state: DuelState) {
    if let Some(r) = world.objects.get_component_mut::<DuelRef>(&oid) {
        r.state = state;
    }
}

/// `Player.setInDuel(duelId)`: in (`DUELLING`) for a non-zero id; out
/// otherwise, a `DEAD` duellist getting their skills and regeneration back.
/// Either way `_startingDuel` clears.
fn set_in_duel(world: &mut World, oid: i32, id: u32) {
    if id > 0 {
        world.objects.add_components(&oid, DuelRef::duelling(id));
    } else {
        if duel_state(world, oid) == Some(DuelState::Dead) {
            world
                .objects
                .remove_component::<crate::model::components::combat::SkillsDisabled>(&oid);
        }
        world.objects.remove_component::<DuelRef>(&oid);
    }
    world.objects.remove_component::<StartingDuel>(&oid);
}

/// `Creature.asPlayer()` of an attacker: the player, or a summon's owner.
fn attacker_player(world: &World, attacker: i32) -> Option<i32> {
    if world.objects.has_component::<Player>(&attacker) {
        Some(attacker)
    } else {
        crate::game_loop::servitor::owner_of(world, attacker)
    }
}

/// `Player.isAutoAttackable`'s duel arm: a playable (or a shadow or guardian)
/// whose player is in the same duel as a `DUELLING` target.
pub(crate) fn auto_attackable_in_duel(world: &World, attacker: i32, target: i32) -> bool {
    use crate::model::components::summons::{Guardian, Shadow};
    let Some(r) = world.objects.get_component::<DuelRef>(&target) else {
        return false;
    };
    let playable = world.objects.has_component::<Player>(&attacker)
        || crate::game_loop::servitor::owner_of(world, attacker).is_some()
        || world.objects.has_component::<Shadow>(&attacker)
        || world.objects.has_component::<Guardian>(&attacker);
    playable
        && r.state == DuelState::Duelling
        && duel_id(world, combat::pvp::acting_player(world, attacker)) == r.id
}

/// `updatePvPStatus(target)`'s duel arm: no flag for hitting your own duel's
/// opponent.
pub(crate) fn same_duel(world: &World, oid: i32, target: i32) -> bool {
    is_in_duel(world, oid) && duel_id(world, target) == duel_id(world, oid)
}

/// `PlayerStatus.reduceHp`'s opening duel block, for a player attacker (or a
/// summon's owner): a `DEAD` or `WINNER` duellist takes nothing (`true`), and
/// a blow from outside their duel interrupts it.
pub(crate) fn blocks_player_damage(world: &mut World, target: i32, attacker: i32) -> bool {
    let Some(ap) = attacker_player(world, attacker) else {
        return false;
    };
    let Some(r) = world.objects.get_component::<DuelRef>(&target).copied() else {
        return false;
    };
    if matches!(r.state, DuelState::Dead | DuelState::Winner) {
        return true;
    }
    if duel_id(world, ap) != r.id {
        set_duel_state(world, target, DuelState::Interrupted);
    }
    false
}

/// `PlayerStatus.reduceHp`'s lethal duel arm, after the HP is left at 1:
/// skills off, regeneration stopped (it skips a `DEAD` duellist), the
/// attacker's AI to active with an `ActionFailed`, and the defeat reported.
pub(crate) fn on_lethal_blow(world: &mut World, target: i32, attacker: i32) {
    world
        .objects
        .add_components(&target, crate::model::components::combat::SkillsDisabled);
    if world.objects.has_component::<Player>(&attacker) {
        combat::intent::set_intention_idle(world, attacker);
        if let Some(cid) = helpers::client_for_player(world, attacker) {
            helpers::send_action_failed(world, cid);
        }
    } else {
        crate::game_loop::npc::ai::set_active_intention(world, attacker);
    }
    on_player_defeat(world, target);
}

/// `NpcStatus.reduceHp` / `SummonStatus.reduceHp`: a duellist striking an NPC
/// interrupts their duel, and so does striking a summon whose owner is not in
/// the same duel.
pub(crate) fn on_npc_attacked(world: &mut World, npc: i32, attacker: i32) {
    let Some(ap) = attacker_player(world, attacker) else {
        return;
    };
    let interrupts = match crate::game_loop::servitor::owner_of(world, npc) {
        Some(owner) => duel_id(world, owner) != duel_id(world, ap),
        None => is_in_duel(world, ap),
    };
    if interrupts {
        set_duel_state(world, ap, DuelState::Interrupted);
    }
}

/// `Player.broadcastStatusUpdate`'s duel tail: the duellist's bar to the other
/// side (`DuelManager.broadcastToOppositTeam`).
pub(crate) fn broadcast_status_update(world: &World, oid: i32) {
    let id = duel_id(world, oid);
    let Some(d) = world.duels.get(&id) else {
        return;
    };
    if d.player_a == 0 || d.player_b == 0 {
        return;
    }
    let Some(pkt) = duel_user_info(world, oid) else {
        return;
    };
    let other = if oid == d.player_a {
        d.player_b
    } else if oid == d.player_b {
        d.player_a
    } else if d.party && party_has(world, d.player_a, oid) {
        d.player_b
    } else if d.party && party_has(world, d.player_b, oid) {
        d.player_a
    } else {
        return;
    };
    broadcast_to_team(world, d, other, &pkt);
}

// ---------------------------------------------------------------------------
// Request / answer / surrender
// ---------------------------------------------------------------------------

/// `RequestDuelStart`'s fake player branch, ahead of the party-duel split: a
/// talkable fake player outside a pvp, peace or siege zone and within 250
/// takes the challenge, and declines 10 s later. `false` when `name` is no
/// talkable fake player.
fn duel_fake_player(world: &mut World, challenger: i32, name: &str) -> bool {
    use crate::data::zone_data::ZoneKind;
    use crate::game_loop::npc::fake_player;
    let Some(name) = fake_player::talkable_name(world, name) else {
        return false;
    };
    let text = [crate::network::server_packets::SmParam::Text(name.clone())];
    use crate::game_loop::space::zones::has_zone_flag;
    let in_no_duel_zone = has_zone_flag(world, challenger, ZoneKind::Pvp)
        || has_zone_flag(world, challenger, ZoneKind::Peace)
        || crate::game_loop::admin::mounts::in_active_siege(world, challenger);
    if in_no_duel_zone {
        helpers::send_sm_to_player(
            world,
            challenger,
            sm_ids::C1_IS_IN_AN_AREA_WHERE_DUEL_IS_NOT_ALLOWED_AND_YOU_CANNOT_APPLY_FOR_A_DUEL,
            &text,
        );
        return true;
    }
    if !fake_player::named_npc_in_range(world, challenger, &name, 250) {
        helpers::send_sm_to_player(
            world,
            challenger,
            sm_ids::C1_IS_TOO_FAR_AWAY_TO_RECEIVE_A_DUEL_CHALLENGE,
            &text,
        );
        return true;
    }
    if fake_player::is_processing_request(world, challenger) {
        helpers::send_sm_to_player(
            world,
            challenger,
            sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
            &text,
        );
        return true;
    }
    helpers::send_sm_to_player(
        world,
        challenger,
        sm_ids::C1_HAS_BEEN_CHALLENGED_TO_A_DUEL,
        &text,
    );
    fake_player::block_request_and_deny(
        world,
        challenger,
        crate::model::components::social::FakePlayerRequest::Duel { name },
    );
    true
}

/// `RequestDuelStart` — challenge the named player (or their party).
pub(crate) fn handle_request_duel_start(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((name, party_duel)) = crate::network::client_packets::combat::read_duel_start(body)
    else {
        return;
    };
    let Some(challenger) = world.player_oid(client_id) else {
        return;
    };
    if duel_fake_player(world, challenger, &name) {
        return;
    }
    let target = party::find_player_by_name(world, &name).map(|(_, t)| t);
    let Some(target) = target.filter(|&t| t != challenger) else {
        helpers::send_sm_to_player(
            world,
            challenger,
            sm_ids::THERE_IS_NO_OPPONENT_TO_RECEIVE_YOUR_CHALLENGE_FOR_A_DUEL,
            &[],
        );
        return;
    };
    if can_duel(world, challenger).is_err() {
        helpers::send_sm_to_player(
            world,
            challenger,
            sm_ids::YOU_ARE_UNABLE_TO_REQUEST_A_DUEL_AT_THIS_TIME,
            &[],
        );
        return;
    }
    if let Err(reason) = can_duel(world, target) {
        // `sendPacket(getNoDuelReason())`: the bare id, no name.
        helpers::send_sm_to_player(world, challenger, reason, &[]);
        return;
    }
    let target_name = helpers::player_name_or_empty(world, target);
    if distance(world, challenger, target) > DUEL_REQUEST_RANGE {
        helpers::send_sm_to_player(
            world,
            challenger,
            sm_ids::C1_IS_TOO_FAR_AWAY_TO_RECEIVE_A_DUEL_CHALLENGE,
            &[SmParam::Text(target_name)],
        );
        return;
    }
    let challenger_name = helpers::player_name_or_empty(world, challenger);
    if party_duel == 1 {
        let mine = party::party_members(world, challenger);
        if mine.as_ref().and_then(|m| m.first()) != Some(&challenger) {
            helpers::send_message_to_player(
                world,
                challenger,
                "You have to be the leader of a party in order to request a party duel.",
            );
            return;
        }
        let mine = mine.unwrap_or_default();
        let Some(theirs) = party::party_members(world, target) else {
            helpers::send_sm_to_player(
                world,
                challenger,
                sm_ids::SINCE_THE_PERSON_YOU_CHALLENGED_IS_NOT_CURRENTLY_IN_A_PARTY_THEY_CANNOT_DUEL_AGAINST_YOUR_PARTY,
                &[],
            );
            return;
        };
        if mine.contains(&target) {
            helpers::send_message_to_player(
                world,
                challenger,
                "This player is a member of your own party.",
            );
            return;
        }
        if mine.iter().any(|&m| can_duel(world, m).is_err()) {
            helpers::send_message_to_player(
                world,
                challenger,
                "Not all the members of your party are ready for a duel.",
            );
            return;
        }
        if theirs.iter().any(|&m| can_duel(world, m).is_err()) {
            helpers::send_sm_to_player(
                world,
                challenger,
                sm_ids::THE_OPPOSING_PARTY_IS_CURRENTLY_UNABLE_TO_ACCEPT_A_CHALLENGE_TO_A_DUEL,
                &[],
            );
            return;
        }
        let Some(&leader) = theirs.first() else {
            return;
        };
        let leader_name = helpers::player_name_or_empty(world, leader);
        if crate::game_loop::npc::fake_player::is_processing_request(world, leader) {
            helpers::send_sm_to_player(
                world,
                challenger,
                sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
                &[SmParam::Text(leader_name)],
            );
            return;
        }
        ask(world, challenger, leader, &challenger_name, 1);
        helpers::send_sm_to_player(
            world,
            challenger,
            sm_ids::C1_S_PARTY_HAS_BEEN_CHALLENGED_TO_A_DUEL,
            &[SmParam::Text(leader_name)],
        );
        helpers::send_sm_to_player(
            world,
            target,
            sm_ids::C1_S_PARTY_HAS_CHALLENGED_YOUR_PARTY_TO_A_DUEL,
            &[SmParam::Text(challenger_name)],
        );
        return;
    }
    if crate::game_loop::npc::fake_player::is_processing_request(world, target) {
        helpers::send_sm_to_player(
            world,
            challenger,
            sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
            &[SmParam::Text(target_name)],
        );
        return;
    }
    ask(world, challenger, target, &challenger_name, party_duel);
    helpers::send_sm_to_player(
        world,
        challenger,
        sm_ids::C1_HAS_BEEN_CHALLENGED_TO_A_DUEL,
        &[SmParam::Text(target_name)],
    );
    helpers::send_sm_to_player(
        world,
        target,
        sm_ids::C1_HAS_CHALLENGED_YOU_TO_A_DUEL,
        &[SmParam::Text(challenger_name)],
    );
}

/// `onTransactionRequest(target)` and the `ExDuelAskStart` on their screen.
fn ask(world: &mut World, challenger: i32, target: i32, challenger_name: &str, party_duel: i32) {
    party::invite::install_request(
        world,
        challenger,
        target,
        crate::model::components::social::RequestKind::Duel,
        party::REQUEST_TIMEOUT_TICKS,
    );
    helpers::send_to_player(
        world,
        target,
        server_packets::ex_duel_ask_start(challenger_name, party_duel),
    );
}

/// `RequestDuelAnswerStart`: 1 accepts, -1 is "set to refuse", anything else
/// declines; the party flag is the packet's.
pub(crate) fn handle_request_duel_answer(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((party_duel, response)) =
        crate::network::client_packets::combat::read_duel_answer(body)
    else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(requestor) = party::invite::active_requester(world, player) else {
        return;
    };
    if response == 1 {
        // Both early returns leave the request standing (Java returns
        // before `setActiveRequester(null)`).
        if is_in_duel(world, requestor) {
            let name = helpers::player_name_or_empty(world, requestor);
            helpers::send_sm_to_player(
                world,
                player,
                sm_ids::C1_IS_ALREADY_IN_A_DUEL,
                &[SmParam::Text(name)],
            );
            return;
        }
        if is_in_duel(world, player) {
            helpers::send_sm_to_player(
                world,
                player,
                sm_ids::YOU_ARE_UNABLE_TO_REQUEST_A_DUEL_AT_THIS_TIME,
                &[],
            );
            return;
        }
        let (to_player, to_requestor) = if party_duel == 1 {
            (
                sm_ids::YOU_HAVE_ACCEPTED_C1_S_CHALLENGE_TO_A_PARTY_DUEL_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS,
                sm_ids::C1_HAS_ACCEPTED_YOUR_CHALLENGE_TO_DUEL_AGAINST_THEIR_PARTY_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS,
            )
        } else {
            (
                sm_ids::YOU_HAVE_ACCEPTED_C1_S_CHALLENGE_A_DUEL_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS,
                sm_ids::C1_HAS_ACCEPTED_YOUR_CHALLENGE_TO_A_DUEL_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS,
            )
        };
        let requestor_name = helpers::player_name_or_empty(world, requestor);
        let player_name = helpers::player_name_or_empty(world, player);
        helpers::send_sm_to_player(world, player, to_player, &[SmParam::Text(requestor_name)]);
        helpers::send_sm_to_player(
            world,
            requestor,
            to_requestor,
            &[SmParam::Text(player_name)],
        );
        add_duel(world, requestor, player, party_duel == 1);
    } else if response == -1 {
        let name = helpers::player_name_or_empty(world, player);
        helpers::send_sm_to_player(
            world,
            requestor,
            sm_ids::C1_IS_SET_TO_REFUSE_DUEL_REQUESTS_AND_CANNOT_RECEIVE_A_DUEL_REQUEST,
            &[SmParam::PlayerName(name)],
        );
    } else if party_duel == 1 {
        helpers::send_sm_to_player(
            world,
            requestor,
            sm_ids::THE_OPPOSING_PARTY_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL,
            &[],
        );
    } else {
        let name = helpers::player_name_or_empty(world, player);
        helpers::send_sm_to_player(
            world,
            requestor,
            sm_ids::C1_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL,
            &[SmParam::PlayerName(name)],
        );
    }
    party::invite::drop_active_request(world, player);
}

/// `RequestDuelSurrender` → `DuelManager.doSurrender` → `Duel.doSurrender`:
/// once per duel, everyone stops, the surrendering side is `DEAD` and the
/// other `WINNER`; the next check ends it.
pub(crate) fn handle_request_duel_surrender(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if !is_in_duel(world, oid) {
        return;
    }
    let Some(d) = world.duels.get(&duel_id(world, oid)).cloned() else {
        return;
    };
    if d.surrender != 0 {
        return;
    }
    stop_fighting(world, &d);
    let (a, b) = (d.player_a, d.player_b);
    let (code, losers, winners) = if d.party {
        if party_has(world, a, oid) {
            (1, team(world, &d, a), team(world, &d, b))
        } else if party_has(world, b, oid) {
            (2, team(world, &d, b), team(world, &d, a))
        } else {
            return;
        }
    } else if oid == a {
        (1, vec![a], vec![b])
    } else if oid == b {
        (2, vec![b], vec![a])
    } else {
        return;
    };
    if let Some(d) = world.duels.get_mut(&d.id) {
        d.surrender = code;
    }
    for m in losers {
        set_duel_state(world, m, DuelState::Dead);
    }
    for m in winners {
        set_duel_state(world, m, DuelState::Winner);
    }
}

/// `Duel.onPlayerDefeat`: the fallen duellist is `DEAD`; in a 1v1 the other
/// wins, in a party duel the other party wins while one of the fallen
/// player's party is still `DUELLING`.
fn on_player_defeat(world: &mut World, oid: i32) {
    set_duel_state(world, oid, DuelState::Dead);
    let Some(d) = world.duels.get(&duel_id(world, oid)).cloned() else {
        return;
    };
    if d.party {
        let own = party::party_members(world, oid).unwrap_or_else(|| vec![oid]);
        let team_defeated = own
            .iter()
            .any(|&m| duel_state(world, m) == Some(DuelState::Duelling));
        if team_defeated {
            let winner = if party_has(world, d.player_a, oid) {
                d.player_b
            } else {
                d.player_a
            };
            for m in party::party_members(world, winner).unwrap_or_else(|| vec![winner]) {
                set_duel_state(world, m, DuelState::Winner);
            }
        }
    } else if oid == d.player_a {
        set_duel_state(world, d.player_b, DuelState::Winner);
    } else {
        set_duel_state(world, d.player_a, DuelState::Winner);
    }
}

/// `DuelManager.onRemoveFromParty` for a duellist who just left a party: in a
/// party duel, a leader leaving ports every saved duellist back and ends their
/// duel state, nulling both leaders; anyone else goes back alone.
pub(crate) fn on_remove_from_party(world: &mut World, oid: i32) {
    if !is_in_duel(world, oid) {
        return;
    }
    let id = duel_id(world, oid);
    let Some(d) = world.duels.get(&id).cloned() else {
        return;
    };
    if !d.party {
        return;
    }
    if oid == d.player_a || oid == d.player_b {
        for c in &d.conditions {
            teleport_back(world, &d, c);
            set_in_duel(world, c.oid, 0);
        }
        if let Some(d) = world.duels.get_mut(&id) {
            d.player_a = 0;
            d.player_b = 0;
        }
    } else {
        let cond = world.duels.get_mut(&id).and_then(|d| {
            let i = d.conditions.iter().position(|c| c.oid == oid)?;
            Some(d.conditions.remove(i))
        });
        if let Some(c) = cond {
            teleport_back(world, &d, &c);
        }
        set_in_duel(world, oid, 0);
    }
}

// ---------------------------------------------------------------------------
// Lifecycle
// ---------------------------------------------------------------------------

/// `DuelManager.addDuel`: refused when anyone is PvP-flagged, else a new
/// `Duel` (every duellist `_startingDuel`, a party told it will be ported)
/// whose start task runs in 3 s.
fn add_duel(world: &mut World, a: i32, b: i32, party_duel: bool) {
    let members = |world: &World, leader: i32| {
        if party_duel {
            party::party_members(world, leader).unwrap_or_default()
        } else {
            vec![leader]
        }
    };
    let everyone: Vec<i32> = members(world, a)
        .into_iter()
        .chain(members(world, b))
        .collect();
    if everyone
        .iter()
        .any(|&m| combat::pvp::flag_of(world, m) != 0)
    {
        for m in everyone {
            helpers::send_message_to_player(world, m, ENGAGED_IN_PVP);
        }
        return;
    }
    let id = world.next_duel_id;
    world.next_duel_id += 1;
    for &m in &everyone {
        world.objects.add_components(&m, StartingDuel);
    }
    let d = Duel {
        id,
        player_a: a,
        player_b: b,
        party: party_duel,
        ends_at_tick: world.tick
            + if party_duel {
                PARTY_DUEL_DURATION_TICKS
            } else {
                DUEL_DURATION_TICKS
            },
        surrender: 0,
        countdown: COUNTDOWN_START,
        finished: false,
        conditions: Vec::new(),
        instance_id: 0,
    };
    if party_duel {
        send_sm_to_teams(
            world,
            &d,
            sm_ids::IN_A_MOMENT_YOU_WILL_BE_TRANSPORTED_TO_THE_SITE_WHERE_THE_DUEL_WILL_TAKE_PLACE,
            &[],
        );
    }
    world.duels.insert(id, d);
    world.scheduler.schedule(
        world.tick + START_DELAY_TICKS,
        ScheduledTask::DuelCountdown { duel_id: id },
    );
}

/// `ScheduleStartDuelTask.run`: count down; at 4 save the conditions and port
/// a party duel in, then wait 20 s; on to 0, then start.
pub(crate) fn handle_countdown(world: &mut World, duel_id: u32) {
    let Some(d) = world.duels.get_mut(&duel_id) else {
        return;
    };
    d.countdown -= 1;
    let count = d.countdown;
    let d = d.clone();
    if count <= 3 {
        if count > 0 {
            send_sm_to_teams(
                world,
                &d,
                sm_ids::THE_DUEL_STARTS_IN_S1_SEC,
                &[SmParam::Int(count)],
            );
        } else {
            send_sm_to_teams(world, &d, sm_ids::LET_THE_DUEL_BEGIN, &[]);
        }
    }
    if count == 4 {
        save_player_conditions(world, duel_id);
        if !teleport_players(world, duel_id) {
            tracing::warn!("There has been a problem while runing a duel start task!");
            return;
        }
        world.scheduler.schedule(
            world.tick + TELEPORT_WAIT_TICKS,
            ScheduledTask::DuelCountdown { duel_id },
        );
    } else if count > 0 {
        world.scheduler.schedule(
            world.tick + SECOND_TICKS,
            ScheduledTask::DuelCountdown { duel_id },
        );
    } else {
        start_duel(world, duel_id);
    }
}

/// `Duel.savePlayerConditions`: every duellist's HP/MP/CP, and their spot in a
/// party duel.
fn save_player_conditions(world: &mut World, id: u32) {
    let Some(d) = world.duels.get(&id).cloned() else {
        return;
    };
    let mut conditions: Vec<PlayerCondition> = Vec::new();
    for oid in both_teams(world, &d) {
        let v = world.objects.get_component::<Vitals>(&oid);
        let pv = world.objects.get_component::<PlayerVitals>(&oid);
        let cond = PlayerCondition {
            oid,
            hp: v.map_or(0.0, |v| v.cur_hp),
            mp: v.map_or(0.0, |v| v.cur_mp),
            cp: pv.map_or(0.0, |p| p.cur_cp),
            pos: d
                .party
                .then(|| maybe_position(world, oid).map(|p| (p.x, p.y, p.z)))
                .flatten(),
        };
        // `_playerConditions.put(objectId, …)`.
        conditions.retain(|c| c.oid != oid);
        conditions.push(cond);
    }
    if let Some(d) = world.duels.get_mut(&id) {
        d.conditions = conditions;
    }
}

/// `Duel.teleportPlayers`: a party duel's parties into a fresh instance of a
/// random arena template, team A at a spawn from the first half of the
/// zone's list, team B from the second. `false` where Java throws (no zone,
/// or the inclusive upper pick past the list).
fn teleport_players(world: &mut World, id: u32) -> bool {
    let Some(d) = world.duels.get(&id).cloned() else {
        return true;
    };
    if !d.party {
        return true;
    }
    let template = DUEL_ARENAS[world.roll(DUEL_ARENAS.len() as i32) as usize];
    let Some(spawns) = world
        .data
        .zone_data
        .olympiad_stadiums()
        .iter()
        .find(|z| z.instance_template_id == template)
        .map(|z| z.spawns.clone())
    else {
        tracing::error!("Unable to find a party duel arena!");
        return false;
    };
    let Some(instance_id) = instances::create_from_template(world, template, 0) else {
        return false;
    };
    if let Some(d) = world.duels.get_mut(&id) {
        d.instance_id = instance_id;
    }
    let half = spawns.len() as i32 / 2;
    let Some(&spawn1) = spawns.get(world.roll(half) as usize) else {
        return false;
    };
    for m in team(world, &d, d.player_a) {
        enter_arena(world, m, instance_id, spawn1);
    }
    // `Rnd.get(size / 2, size)`: both ends inclusive.
    let len = spawns.len() as i32;
    let i2 = if half >= len {
        half
    } else {
        half + world.roll(len - half + 1)
    };
    let Some(&spawn2) = spawns.get(i2 as usize) else {
        return false;
    };
    for m in team(world, &d, d.player_b) {
        enter_arena(world, m, instance_id, spawn2);
    }
    true
}

/// `teleToLocation(x, y, z, 0, 0, instance)`.
fn enter_arena(world: &mut World, oid: i32, instance_id: i32, at: (i32, i32, i32)) {
    if helpers::instance_of(world, oid) != instance_id {
        instances::leave(world, oid);
        instances::enter_at(world, oid, instance_id, Some(at));
    } else {
        crate::game_loop::death::teleport_player(world, oid, at.0, at.1, at.2);
    }
}

/// `Duel.startDuel`: dropped if a leader is gone or already duelling; else
/// everyone is set in the duel with their team colour, the bars go to the
/// other side, the ready/start pair and the music play, and the check starts
/// a second later.
fn start_duel(world: &mut World, id: u32) {
    let Some(d) = world.duels.get(&id).cloned() else {
        return;
    };
    let (a, b) = (d.player_a, d.player_b);
    if a == 0 || b == 0 || is_in_duel(world, a) || is_in_duel(world, b) {
        world.duels.remove(&id);
        return;
    }
    let flag = i32::from(d.party);
    if d.party {
        for (leader, other, colour) in [(a, b, TEAM_BLUE), (b, a, TEAM_RED)] {
            for m in team(world, &d, leader) {
                crate::game_loop::commerce::trade::cancel_active_trade(world, m);
                set_in_duel(world, m, id);
                crate::game_loop::admin::effects::set_team(world, m, colour);
                player_info::broadcast_user_info(world, m);
                if let Some(pkt) = duel_user_info(world, m) {
                    broadcast_to_team(world, &d, other, &pkt);
                }
            }
        }
        for pkt in [
            server_packets::ex_duel_ready(flag),
            server_packets::ex_duel_start(flag),
        ] {
            broadcast_to_team(world, &d, a, &pkt);
            broadcast_to_team(world, &d, b, &pkt);
        }
        open_instance_doors(world, d.instance_id);
    } else {
        set_in_duel(world, a, id);
        crate::game_loop::admin::effects::set_team(world, a, TEAM_BLUE);
        set_in_duel(world, b, id);
        crate::game_loop::admin::effects::set_team(world, b, TEAM_RED);
        for pkt in [
            server_packets::ex_duel_ready(flag),
            server_packets::ex_duel_start(flag),
        ] {
            broadcast_to_team(world, &d, a, &pkt);
            broadcast_to_team(world, &d, b, &pkt);
        }
        if let Some(pkt) = duel_user_info(world, b) {
            broadcast_to_team(world, &d, a, &pkt);
        }
        if let Some(pkt) = duel_user_info(world, a) {
            broadcast_to_team(world, &d, b, &pkt);
        }
        player_info::broadcast_user_info(world, a);
        player_info::broadcast_user_info(world, b);
    }
    let music = server_packets::play_music("B04_S01");
    broadcast_to_team(world, &d, a, &music);
    broadcast_to_team(world, &d, b, &music);
    world.scheduler.schedule(
        world.tick + SECOND_TICKS,
        ScheduledTask::DuelTick { duel_id: id },
    );
}

/// `for (Door door : _duelInstance.getDoors()) if (!door.isOpen()) openMe()`.
fn open_instance_doors(world: &mut World, instance_id: i32) {
    let doors: Vec<i32> = world
        .instances
        .get(instance_id)
        .map(|i| i.doors.clone())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|oid| {
            world
                .objects
                .get_component::<crate::model::door::Door>(&oid)
                .map(|d| d.door_id)
        })
        .collect();
    for door_id in doors {
        if !instances::is_door_open(world, instance_id, door_id) {
            instances::open_close_door(world, instance_id, door_id, true);
        }
    }
}

/// `ScheduleDuelTask.run`, every second of a running duel: a cancel ends it
/// at once; a decision kneels the loser, destroys the arena instance, and
/// ends the duel 5 s later with a fresh check's result.
pub(crate) fn handle_tick(world: &mut World, duel_id: u32) {
    if !world.duels.contains_key(&duel_id) {
        return;
    }
    match check_end_duel_condition(world, duel_id) {
        DuelResult::Canceled => {
            set_finished(world, duel_id);
            end_duel(world, duel_id, DuelResult::Canceled);
        }
        DuelResult::Continue => {
            world.scheduler.schedule(
                world.tick + SECOND_TICKS,
                ScheduledTask::DuelTick { duel_id },
            );
        }
        _ => {
            set_finished(world, duel_id);
            play_kneel_animation(world, duel_id);
            let result = check_end_duel_condition(world, duel_id);
            world.scheduler.schedule(
                world.tick + END_DELAY_TICKS,
                ScheduledTask::DuelEnd { duel_id, result },
            );
            let instance_id = world.duels.get(&duel_id).map_or(0, |d| d.instance_id);
            if instance_id != 0 {
                instances::destroy(world, instance_id);
            }
        }
    }
}

fn set_finished(world: &mut World, id: u32) {
    if let Some(d) = world.duels.get_mut(&id) {
        d.finished = true;
    }
}

/// `Duel.checkEndDuelCondition`.
fn check_end_duel_condition(world: &mut World, id: u32) -> DuelResult {
    let Some(d) = world.duels.get(&id).cloned() else {
        return DuelResult::Canceled;
    };
    let (a, b) = (d.player_a, d.player_b);
    let online = |oid: i32| oid != 0 && world.objects.has_component::<Player>(&oid);
    if !online(a) || !online(b) {
        return DuelResult::Canceled;
    }
    if d.surrender != 0 {
        return if d.surrender == 1 {
            DuelResult::Team1Surrender
        } else {
            DuelResult::Team2Surrender
        };
    }
    if world.tick >= d.ends_at_tick {
        return DuelResult::Timeout;
    }
    if duel_state(world, a) == Some(DuelState::Winner) {
        stop_fighting(world, &d);
        return DuelResult::Team1Win;
    }
    if duel_state(world, b) == Some(DuelState::Winner) {
        stop_fighting(world, &d);
        return DuelResult::Team2Win;
    }
    if !d.party {
        if duel_state(world, a) == Some(DuelState::Interrupted)
            || duel_state(world, b) == Some(DuelState::Interrupted)
        {
            return DuelResult::Canceled;
        }
        if distance(world, a, b) > DUEL_MAX_SEPARATION {
            return DuelResult::Canceled;
        }
        // `isDuelistInPvp(true)`.
        if combat::pvp::flag_of(world, a) != 0 || combat::pvp::flag_of(world, b) != 0 {
            helpers::send_message_to_player(world, a, ENGAGED_IN_PVP);
            helpers::send_message_to_player(world, b, ENGAGED_IN_PVP);
            return DuelResult::Canceled;
        }
        if in_no_duel_zone(world, a) || in_no_duel_zone(world, b) {
            return DuelResult::Canceled;
        }
    }
    DuelResult::Continue
}

/// `Duel.playKneelAnimation`: the loser (and their party) kneels.
fn play_kneel_animation(world: &mut World, id: u32) {
    let Some(d) = world.duels.get(&id).cloned() else {
        return;
    };
    // `getLooser()`.
    if !d.finished || d.player_a == 0 || d.player_b == 0 {
        return;
    }
    let looser = if duel_state(world, d.player_a) == Some(DuelState::Winner) {
        d.player_b
    } else if duel_state(world, d.player_b) == Some(DuelState::Winner) {
        d.player_a
    } else {
        return;
    };
    let kneeling = if d.party {
        party::party_members(world, looser).unwrap_or_else(|| vec![looser])
    } else {
        vec![looser]
    };
    for m in kneeling {
        crate::game_loop::net::broadcast::broadcast_including_self(
            world,
            m,
            &server_packets::social_action(m, KNEEL),
        );
    }
}

/// `ScheduledTask::DuelEnd`: `ScheduleEndDuelTask`.
pub(crate) fn handle_end(world: &mut World, duel_id: u32, result: DuelResult) {
    end_duel(world, duel_id, result);
}

/// `Duel.endDuel`.
fn end_duel(world: &mut World, id: u32, result: DuelResult) {
    let Some(d) = world.duels.get(&id).cloned() else {
        return;
    };
    let (a, b) = (d.player_a, d.player_b);
    if a == 0 || b == 0 {
        world.duels.remove(&id);
        return;
    }
    let won = if d.party {
        sm_ids::C1_S_PARTY_HAS_WON_THE_DUEL
    } else {
        sm_ids::C1_HAS_WON_THE_DUEL
    };
    match result {
        DuelResult::Team1Win | DuelResult::Team2Surrender => {
            restore_player_conditions(world, &d, false);
            let name = helpers::player_name_or_empty(world, a);
            send_sm_to_teams(world, &d, won, &[SmParam::Text(name)]);
        }
        DuelResult::Team1Surrender | DuelResult::Team2Win => {
            restore_player_conditions(world, &d, false);
            let name = helpers::player_name_or_empty(world, b);
            send_sm_to_teams(world, &d, won, &[SmParam::Text(name)]);
        }
        DuelResult::Canceled => {
            stop_fighting(world, &d);
            restore_player_conditions(world, &d, true);
            send_sm_to_teams(world, &d, sm_ids::THE_DUEL_HAS_ENDED_IN_A_TIE, &[]);
        }
        DuelResult::Timeout => {
            stop_fighting(world, &d);
            restore_player_conditions(world, &d, false);
            send_sm_to_teams(world, &d, sm_ids::THE_DUEL_HAS_ENDED_IN_A_TIE, &[]);
        }
        DuelResult::Continue => {}
    }
    let end = server_packets::ex_duel_end(i32::from(d.party));
    broadcast_to_team(world, &d, a, &end);
    broadcast_to_team(world, &d, b, &end);
    world.duels.remove(&id);
}

/// `Duel.restorePlayerConditions`: everyone out of the duel with no team
/// colour; unless the end was abnormal, the saved vitals back (and a party
/// duel's spots).
fn restore_player_conditions(world: &mut World, d: &Duel, abnormal: bool) {
    for m in both_teams(world, d) {
        set_in_duel(world, m, 0);
        crate::game_loop::admin::effects::set_team(world, m, TEAM_NONE);
        player_info::broadcast_user_info(world, m);
    }
    if abnormal {
        return;
    }
    // `PlayerCondition.restoreCondition`. Its debuff list is fed by
    // `DuelManager.onBuff`, which nothing in Java calls.
    for c in &d.conditions {
        if !world.objects.has_component::<Player>(&c.oid) {
            continue;
        }
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&c.oid) {
            v.cur_hp = c.hp.min(v.max_hp as f64);
            v.cur_mp = c.mp.min(v.max_mp as f64);
        }
        if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&c.oid) {
            pv.cur_cp = c.cp.min(pv.max_cp as f64);
        }
        teleport_back(world, d, c);
    }
}

/// `PlayerCondition.teleportBack`: a party duellist to their saved spot, in
/// whatever instance they are in.
fn teleport_back(world: &mut World, d: &Duel, c: &PlayerCondition) {
    if !d.party {
        return;
    }
    if let Some((x, y, z)) = c.pos {
        crate::game_loop::death::teleport_player(world, c.oid, x, y, z);
    }
}

/// `Duel.stopFighting`: every duellist stops casting, goes idle, drops their
/// target and gets an `ActionFailed`; their summons stop too.
fn stop_fighting(world: &mut World, d: &Duel) {
    for m in both_teams(world, d) {
        crate::game_loop::skills::cast::abort_cast(world, m);
        combat::intent::set_intention_idle(world, m);
        if let Some(cid) = helpers::client_for_player(world, m) {
            combat::target::set_target(world, cid, m, None);
            helpers::send_action_failed(world, cid);
        }
        let summons: Vec<i32> = crate::game_loop::servitor::all_servitors(world, m)
            .into_iter()
            .chain(crate::game_loop::servitor::pet::pet_of(world, m))
            .collect();
        for s in summons {
            crate::game_loop::skills::cast::abort_cast(world, s);
            combat::attack::abort_attack(world, s);
            combat::target::set_ref(world, s, None);
            crate::game_loop::npc::ai::set_active_intention(world, s);
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// `broadcastToTeam1/2`'s roster: the leader's party in a party duel (while
/// they have one), else the leader; nobody once the leader is nulled.
fn team(world: &World, d: &Duel, leader: i32) -> Vec<i32> {
    if leader == 0 {
        return Vec::new();
    }
    if d.party
        && let Some(members) = party::party_members(world, leader)
    {
        return members;
    }
    vec![leader]
}

fn both_teams(world: &World, d: &Duel) -> Vec<i32> {
    let mut all = team(world, d, d.player_a);
    all.extend(team(world, d, d.player_b));
    all
}

/// `leader.getParty().getMembers().contains(oid)`.
fn party_has(world: &World, leader: i32, oid: i32) -> bool {
    leader != 0 && party::party_members(world, leader).is_some_and(|m| m.contains(&oid))
}

fn broadcast_to_team(world: &World, d: &Duel, leader: i32, pkt: &[u8]) {
    for m in team(world, d, leader) {
        helpers::send_to_player(world, m, pkt.to_vec());
    }
}

fn send_sm_to_teams(world: &World, d: &Duel, id: i16, params: &[SmParam]) {
    let pkt = server_packets::system_message_with(id, params);
    broadcast_to_team(world, d, d.player_a, &pkt);
    broadcast_to_team(world, d, d.player_b, &pkt);
}

fn duel_user_info(world: &World, oid: i32) -> Option<Vec<u8>> {
    let p = world.objects.get_component::<Player>(&oid)?;
    let v = world.objects.get_component::<Vitals>(&oid)?;
    let pv = world.objects.get_component::<PlayerVitals>(&oid)?;
    Some(server_packets::ex_duel_update_user_info(
        &p.name,
        oid,
        p.class_id,
        v.cur_hp as i32,
        v.max_hp,
        v.cur_mp as i32,
        v.max_mp,
        pv.cur_cp as i32,
        pv.max_cp,
        p.level,
    ))
}

fn distance(world: &World, a: i32, b: i32) -> f64 {
    let (Some(pa), Some(pb)) = (maybe_position(world, a), maybe_position(world, b)) else {
        return f64::MAX;
    };
    let (dx, dy) = ((pa.x - pb.x) as f64, (pa.y - pb.y) as f64);
    (dx * dx + dy * dy).sqrt()
}
