//! Duels — the 1v1 vertical slice (`Duel`, `DuelManager`, the `RequestDuel*`
//! packet family).
//!
//! A duel is a consented, consequence-free fight: the loser is not killed, no
//! karma or PvP counters move, and both sides are restored when it ends. Java
//! models it as a `Duel` object owned by `DuelManager`, driven by a countdown
//! task and then a per-second condition check.
//!
//! **Party duels** ride the same machinery: the leaders challenge and answer,
//! every member must pass `canDuel`, and at countdown 4 both teams snapshot
//! (vitals *and* positions) and teleport into a fresh instance built from a
//! random Olympiad arena template — the fight lasts 5 minutes, a surrender by
//! any member forfeits for the whole team, and the end restores and teleports
//! everyone back before the instance dies. Java quirk ported as-is: a member
//! knocked out while a teammate still stands hands the WIN to the *other*
//! team (`onPlayerDefeat`'s inverted `teamdefeated` test), and knocking out
//! the *last* member sets no winner at all — the bout then runs to its
//! timeout tie. Retail surely intended last-man-standing, but this is what
//! the reference does.
//!
//! G25's olympiad matches reuse this shape, which is why the audit put duels
//! here rather than with the end-game milestones.

use crate::game_loop::character::player_info;
use crate::game_loop::space::instances;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{combat, helpers, party};
use crate::model::Player;
use crate::model::components::social::DuelRef;
use crate::model::components::space::Position;
use crate::model::components::stats::{PlayerVitals, Vitals};
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// `Duel.PLAYER_DUEL_DURATION` — 120 s, in 100 ms ticks.
const DUEL_DURATION_TICKS: u64 = 1200;
/// `Duel.PARTY_DUEL_DURATION` — 300 s.
const PARTY_DUEL_DURATION_TICKS: u64 = 3000;
/// `DuelManager.ARENAS` — the four Olympiad arena instance templates (all
/// four share the grassy arena's geometry on this dist).
const DUEL_ARENAS: [i32; 4] = [147, 148, 149, 150];
/// The grassy-arena team spawn points (the same coordinates the olympiad
/// matches use; the zone's spawn list halves map to these two ends).
const DUEL_SPAWN_A: (i32, i32, i32) = (-89597, -252841, -3320);
const DUEL_SPAWN_B: (i32, i32, i32) = (-86544, -252846, -3320);
/// `Duel._countdown` starts at 5 and is decremented once per second; the
/// teleport step (count 4) is party-only, so a 1v1 counts 4…1 then begins.
const COUNTDOWN_START: i32 = 5;
/// One countdown step.
const COUNTDOWN_STEP_TICKS: u64 = 10;
/// `RequestDuelStart`: the challenger must be within 250 units.
const DUEL_REQUEST_RANGE: f64 = 250.0;
/// `checkEndDuelCondition`: drifting more than 1600 units apart cancels it.
const DUEL_MAX_SEPARATION: f64 = 1600.0;

/// One running duel (Java `Duel`), owned by `World.duels`.
#[derive(Debug, Clone)]
pub struct Duel {
    pub id: u32,
    pub player_a: i32,
    pub player_b: i32,
    /// Seconds left on the pre-fight countdown; the duel is live at 0.
    pub countdown: i32,
    /// Absolute tick the duel times out (`_duelEndTime`), set when it starts.
    pub ends_at_tick: u64,
    /// 0 none, 1 = A gave up, 2 = B gave up (`_surrenderRequest`).
    pub surrender: u8,
    /// `PlayerCondition`'s HP/MP/CP snapshot, taken when the duel is created
    /// (before the countdown) and restored at the end — a duel leaves no mark
    /// either way. `[a, b]`.
    pub snapshot: [(f64, f64, f64); 2],
    /// Party duel? (`_partyDuel`). The fields below are empty for a 1v1.
    pub party: bool,
    /// The two teams, leaders first (Java uses the live party; the roster is
    /// fixed when the countdown starts).
    pub team_a: Vec<i32>,
    pub team_b: Vec<i32>,
    /// Per-member `PlayerCondition` for a party duel: vitals + the return
    /// position (`_x/_y/_z`), captured at the count-4 teleport step.
    pub member_snapshot: Vec<(i32, (f64, f64, f64), (i32, i32, i32))>,
    /// The arena instance a party duel fights in (0 until the teleport step).
    pub instance_id: i32,
    /// Members knocked to `DUELSTATE_DEAD` (capped at 1 HP).
    pub defeated: Vec<i32>,
    /// 0 = undecided; 1/2 = that team was declared winner (Java's
    /// `DUELSTATE_WINNER` on the leaders, read by the tick).
    pub winner_team: u8,
    /// A duellist set `DUELSTATE_INTERRUPTED`: hit by a player from outside
    /// the duel, or hitting an NPC or a stranger's summon. A 1v1 is cancelled
    /// on the next condition check; a party duel ignores it, as in Java.
    pub interrupted: bool,
    /// The CP and HP each duellist's `ExDuelUpdateUserInfo` last showed the
    /// other side: Java sends the panel only when CP or HP moved ("In duel MP
    /// updated only with CP or HP"), so an MP-only change sends nothing.
    /// Behind a `RefCell` because the send runs from `&World` status paths.
    pub panel_sent: std::cell::RefCell<Vec<(i32, (i32, i32))>>,
}

impl Duel {
    fn other(&self, oid: i32) -> i32 {
        if oid == self.player_a {
            self.player_b
        } else {
            self.player_a
        }
    }

    /// Every duellist (both members of a 1v1, both rosters of a party duel).
    fn everyone(&self) -> Vec<i32> {
        if self.party {
            self.team_a.iter().chain(&self.team_b).copied().collect()
        } else {
            vec![self.player_a, self.player_b]
        }
    }

    /// 1 or 2 for a rostered member, 0 for a stranger.
    fn team_of(&self, oid: i32) -> u8 {
        if self.team_a.contains(&oid) {
            1
        } else if self.team_b.contains(&oid) {
            2
        } else {
            0
        }
    }

    /// The duellist's side: its roster in a party duel, A = 1 / B = 2 in a
    /// 1v1, 0 for a stranger.
    fn side_of(&self, oid: i32) -> u8 {
        if self.party {
            self.team_of(oid)
        } else if oid == self.player_a {
            1
        } else if oid == self.player_b {
            2
        } else {
            0
        }
    }

    /// `getDuelState() == DUELSTATE_DEAD || == DUELSTATE_WINNER`: knocked
    /// out, or on the side already declared winner (a party surrender sets
    /// the same two states, `doSurrender`).
    fn out_of_the_fight(&self, oid: i32) -> bool {
        let side = self.side_of(oid);
        if self.defeated.contains(&oid) || (self.winner_team != 0 && side == self.winner_team) {
            return true;
        }
        self.party && self.surrender != 0 && side != 0
    }
}

/// How a duel finished — Java's `DuelResult`, minus the party variants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DuelResult {
    /// Someone won outright (the loser dropped or gave up).
    Win { winner: i32, loser: i32 },
    /// Broke off without a winner: timeout, drifting apart, a disconnect.
    Canceled,
}

// ---------------------------------------------------------------------------
// Gates
// ---------------------------------------------------------------------------

/// Java `Player.canDuel()` — and, when it refuses, the message explaining
/// why, in Java's order: in combat or jailed; dead, faking death or below
/// half HP or MP (`getMaxHp() / 2`, integer division); already in or starting
/// a duel; in the Olympiad or signed up for an event; holding a cursed
/// weapon; running a store; mounted or aboard a boat; fishing; standing in a
/// PvP (arena or running siege), peace or siege zone.
pub(crate) fn can_duel(world: &World, oid: i32) -> Result<(), i16> {
    let player = world.objects.get_component::<Player>(&oid);
    if combat::has_attack_stance(world, oid) || player.is_some_and(|p| p.jailed) {
        return Err(sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_ENGAGED_IN_BATTLE);
    }
    let Some(v) = world.objects.get_component::<Vitals>(&oid) else {
        return Err(sm_ids::YOU_ARE_UNABLE_TO_REQUEST_A_DUEL_AT_THIS_TIME);
    };
    if v.dead
        || helpers::is_fake_death(world, oid)
        || v.cur_hp < f64::from(v.max_hp / 2)
        || v.cur_mp < f64::from(v.max_mp / 2)
    {
        return Err(sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_S_HP_OR_MP_IS_BELOW_50);
    }
    if world.objects.has_component::<DuelRef>(&oid) {
        return Err(sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_ALREADY_ENGAGED_IN_A_DUEL);
    }
    if world.olympiad.is_in_mode(oid) || player.is_some_and(Player::is_registered_on_event) {
        return Err(sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_ENGAGED_IN_BATTLE);
    }
    if player.is_some_and(|p| p.cursed_weapon_equipped_id != 0) {
        return Err(sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_IN_A_CHAOTIC_OR_PURPLE_STATE);
    }
    // `_privateStoreType != PrivateStoreType.NONE`.
    if player.is_some_and(|p| p.store_type != 0) {
        return Err(
            sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_ENGAGED_IN_A_PRIVATE_STORE_OR_MANUFACTURE,
        );
    }
    if player.is_some_and(|p| p.mount_type != 0)
        || crate::game_loop::activities::fishing::in_boat(world, oid)
    {
        return Err(sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_RIDING_A_BOAT_FENRIR_OR_STRIDER);
    }
    if crate::game_loop::activities::fishing::is_fishing(world, oid) {
        return Err(sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_FISHING);
    }
    if crate::game_loop::combat::pvp::inside_pvp_zone(world, oid)
        || crate::game_loop::space::zones::has_zone_flag(
            world,
            oid,
            crate::data::zone_data::ZoneKind::Peace,
        )
        || crate::game_loop::combat::pvp::active_siege_residence(world, oid).is_some()
    {
        return Err(
            sm_ids::C1_IS_IN_AN_AREA_WHERE_DUEL_IS_NOT_ALLOWED_AND_YOU_CANNOT_APPLY_FOR_A_DUEL,
        );
    }
    Ok(())
}

pub(crate) fn is_in_duel(world: &World, oid: i32) -> bool {
    world.objects.has_component::<DuelRef>(&oid)
}

/// `Player.isInDuel()`: the duel id once `startDuel` ran `setInDuel` — the
/// countdown is over. During the countdown Java has only `_startingDuel`.
fn live_duel_id(world: &World, oid: i32) -> Option<u32> {
    let id = world.objects.get_component::<DuelRef>(&oid)?.0;
    world
        .duels
        .get(&id)
        .is_some_and(|d| d.countdown <= 0)
        .then_some(id)
}

/// `Player.isAutoAttackable`'s duel arm: `_duelState == DUELSTATE_DUELLING &&
/// getDuelId() == attacker.getDuelId()` — the target is still fighting
/// (not knocked out, not on the winning side) in the duel the attacker is in.
pub(crate) fn duelling_each_other(world: &World, target: i32, attacker: i32) -> bool {
    let Some(id) = live_duel_id(world, target) else {
        return false;
    };
    live_duel_id(world, attacker) == Some(id)
        && world
            .duels
            .get(&id)
            .is_some_and(|d| !d.out_of_the_fight(target))
}

fn interrupt(world: &mut World, duel_id: u32) {
    if let Some(d) = world.duels.get_mut(&duel_id) {
        d.interrupted = true;
    }
}

/// `PlayerStatus.reduceHp`'s duel block, for a hit on `victim` by the player
/// `attacker`: a duellist knocked out or already declared winner takes no
/// player's damage (true = drop the hit), and a hit from a player outside
/// the duel interrupts it.
pub(crate) fn player_hit_blocked(world: &mut World, victim: i32, attacker: i32) -> bool {
    let Some(id) = live_duel_id(world, victim) else {
        return false;
    };
    if world
        .duels
        .get(&id)
        .is_some_and(|d| d.out_of_the_fight(victim))
    {
        return true;
    }
    if world
        .objects
        .get_component::<DuelRef>(&attacker)
        .map(|r| r.0)
        != Some(id)
    {
        interrupt(world, id);
    }
    false
}

/// `NpcStatus.reduceHp` / `SummonStatus.reduceHp`: a duelling player who
/// hits an NPC, or a summon whose owner is not in the same duel, interrupts
/// the duel. Only a player attacker counts (`attacker.asPlayer()`): a
/// duellist's summon may fight on.
pub(crate) fn interrupt_on_npc_hit(world: &mut World, npc: i32, attacker: i32) {
    if !world.objects.has_component::<Player>(&attacker) {
        return;
    }
    let Some(id) = live_duel_id(world, attacker) else {
        return;
    };
    let same_duel = crate::game_loop::servitor::owner_of(world, npc)
        .and_then(|owner| world.objects.get_component::<DuelRef>(&owner))
        .is_some_and(|r| r.0 == id);
    if !same_duel {
        interrupt(world, id);
    }
}

/// Are these two currently dueling *each other*? Damage between them is
/// consequence-free, and the loser is never actually killed.
pub(crate) fn are_dueling(world: &World, a: i32, b: i32) -> bool {
    match (
        world.objects.get_component::<DuelRef>(&a).map(|r| r.0),
        world.objects.get_component::<DuelRef>(&b).map(|r| r.0),
    ) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Request / answer / surrender
// ---------------------------------------------------------------------------

/// `RequestDuelStart` — challenge the named player, or with `party_duel` 1
/// their party.
pub(crate) fn handle_request_duel_start(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::game_loop::character::requests;
    let Some((name, party_duel)) = crate::network::client_packets::combat::read_duel_start(body)
    else {
        return;
    };
    let Some(challenger) = world.player_oid(client_id) else {
        return;
    };
    // Java's fake-player branch is skipped: fake players are a disabled
    // custom feature here.
    let target = party::find_player_by_name(world, &name).map(|(_, oid)| oid);
    let Some(target) = target.filter(|&t| t != challenger) else {
        sm(
            world,
            challenger,
            sm_ids::THERE_IS_NO_OPPONENT_TO_RECEIVE_YOUR_CHALLENGE_FOR_A_DUEL,
            &[],
        );
        return;
    };
    if can_duel(world, challenger).is_err() {
        sm(
            world,
            challenger,
            sm_ids::YOU_ARE_UNABLE_TO_REQUEST_A_DUEL_AT_THIS_TIME,
            &[],
        );
        return;
    }
    if let Err(reason) = can_duel(world, target) {
        // Java forwards the *target's* refusal reason to the challenger.
        let target_name = helpers::player_name_or_empty(world, target);
        sm(
            world,
            challenger,
            reason,
            &[SmParam::PlayerName(target_name)],
        );
        return;
    }
    let target_name = helpers::player_name_or_empty(world, target);
    if distance(world, challenger, target) > DUEL_REQUEST_RANGE {
        sm(
            world,
            challenger,
            sm_ids::C1_IS_TOO_FAR_AWAY_TO_RECEIVE_A_DUEL_CHALLENGE,
            &[SmParam::Text(target_name)],
        );
        return;
    }
    let challenger_name = helpers::player_name_or_empty(world, challenger);
    if party_duel != 1 {
        if requests::is_processing_request(world, target) {
            sm(
                world,
                challenger,
                sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
                &[SmParam::Text(target_name)],
            );
            return;
        }
        requests::on_transaction_request(world, challenger, target);
        helpers::send_to_player(
            world,
            target,
            server_packets::ex_duel_ask_start(&challenger_name, party_duel),
        );
        sm(
            world,
            challenger,
            sm_ids::C1_HAS_BEEN_CHALLENGED_TO_A_DUEL,
            &[SmParam::Text(target_name)],
        );
        sm(
            world,
            target,
            sm_ids::C1_HAS_CHALLENGED_YOU_TO_A_DUEL,
            &[SmParam::Text(challenger_name)],
        );
        return;
    }
    let team_a = party_members_of(world, challenger);
    if team_a.first() != Some(&challenger) {
        helpers::send_message(
            world,
            client_id,
            "You have to be the leader of a party in order to request a party duel.",
        );
        return;
    }
    let team_b = party_members_of(world, target);
    if team_b.is_empty() {
        sm(
            world,
            challenger,
            sm_ids::SINCE_THE_PERSON_YOU_CHALLENGED_IS_NOT_CURRENTLY_IN_A_PARTY_THEY_CANNOT_DUEL_AGAINST_YOUR_PARTY,
            &[],
        );
        return;
    }
    if team_a.contains(&target) {
        helpers::send_message(
            world,
            client_id,
            "This player is a member of your own party.",
        );
        return;
    }
    if team_a.iter().any(|&m| can_duel(world, m).is_err()) {
        helpers::send_message(
            world,
            client_id,
            "Not all the members of your party are ready for a duel.",
        );
        return;
    }
    if team_b.iter().any(|&m| can_duel(world, m).is_err()) {
        sm(
            world,
            challenger,
            sm_ids::THE_OPPOSING_PARTY_IS_CURRENTLY_UNABLE_TO_ACCEPT_A_CHALLENGE_TO_A_DUEL,
            &[],
        );
        return;
    }
    // The ask lands on the *other party's leader*, whoever was targeted.
    let leader_b = team_b[0];
    let leader_name = helpers::player_name_or_empty(world, leader_b);
    if requests::is_processing_request(world, leader_b) {
        sm(
            world,
            challenger,
            sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
            &[SmParam::Text(leader_name)],
        );
        return;
    }
    requests::on_transaction_request(world, challenger, leader_b);
    helpers::send_to_player(
        world,
        leader_b,
        server_packets::ex_duel_ask_start(&challenger_name, party_duel),
    );
    sm(
        world,
        challenger,
        sm_ids::C1_S_PARTY_HAS_BEEN_CHALLENGED_TO_A_DUEL,
        &[SmParam::Text(leader_name)],
    );
    // Java tells the targeted player, who need not be the leader.
    sm(
        world,
        target,
        sm_ids::C1_S_PARTY_HAS_CHALLENGED_YOUR_PARTY_TO_A_DUEL,
        &[SmParam::Text(challenger_name)],
    );
}

fn sm(world: &World, oid: i32, id: i16, params: &[SmParam]) {
    helpers::send_sm_to_player(world, oid, id, params);
}

/// `RequestDuelAnswerStart` — accept (1), refuse automatically (-1) or
/// decline the pending challenge.
pub(crate) fn handle_request_duel_answer(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::game_loop::character::requests;
    let Some((party_duel, response)) =
        crate::network::client_packets::combat::read_duel_answer(body)
    else {
        return;
    };
    let Some(responder) = world.player_oid(client_id) else {
        return;
    };
    let Some(challenger) = requests::active_requester(world, responder) else {
        return;
    };
    let challenger_name = helpers::player_name_or_empty(world, challenger);
    let responder_name = helpers::player_name_or_empty(world, responder);
    if response == 1 {
        if is_in_duel(world, challenger) {
            sm(
                world,
                responder,
                sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_ALREADY_ENGAGED_IN_A_DUEL,
                &[SmParam::Text(challenger_name)],
            );
            return;
        }
        if is_in_duel(world, responder) {
            sm(
                world,
                responder,
                sm_ids::YOU_ARE_UNABLE_TO_REQUEST_A_DUEL_AT_THIS_TIME,
                &[],
            );
            return;
        }
        let (to_responder, to_challenger) = if party_duel == 1 {
            (
                sm_ids::YOU_HAVE_ACCEPTED_C1_S_CHALLENGE_TO_A_PARTY_DUEL_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS,
                sm_ids::S1_HAS_ACCEPTED_YOUR_CHALLENGE_TO_DUEL_AGAINST_THEIR_PARTY_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS,
            )
        } else {
            (
                sm_ids::YOU_HAVE_ACCEPTED_C1_S_CHALLENGE_A_DUEL_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS,
                sm_ids::C1_HAS_ACCEPTED_YOUR_CHALLENGE_TO_A_DUEL_THE_DUEL_WILL_BEGIN_IN_A_FEW_MOMENTS,
            )
        };
        sm(
            world,
            responder,
            to_responder,
            &[SmParam::Text(challenger_name)],
        );
        sm(
            world,
            challenger,
            to_challenger,
            &[SmParam::Text(responder_name)],
        );
        add_duel(world, challenger, responder, party_duel == 1);
    } else if response == -1 {
        sm(
            world,
            challenger,
            sm_ids::C1_IS_SET_TO_REFUSE_DUEL_REQUESTS_AND_CANNOT_RECEIVE_A_DUEL_REQUEST,
            &[SmParam::PlayerName(responder_name)],
        );
    } else if party_duel == 1 {
        sm(
            world,
            challenger,
            sm_ids::THE_OPPOSING_PARTY_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL,
            &[],
        );
    } else {
        sm(
            world,
            challenger,
            sm_ids::C1_HAS_DECLINED_YOUR_CHALLENGE_TO_A_DUEL,
            &[SmParam::PlayerName(responder_name)],
        );
    }
    requests::set_active_requester(world, responder, None);
    requests::on_transaction_response(world, challenger);
}

/// Java `DuelManager.addDuel`: a PvP-flagged duellist (any member, for a
/// party duel) cancels it. A party duel whose side has no party any more
/// stops here (Java dies on the missing party).
fn add_duel(world: &mut World, a: i32, b: i32, party: bool) {
    const ENGAGED_IN_PVP: &str = "The duel was canceled because a duelist engaged in PvP combat.";
    let (team_a, team_b) = if party {
        (party_members_of(world, a), party_members_of(world, b))
    } else {
        (Vec::new(), Vec::new())
    };
    if party && (team_a.is_empty() || team_b.is_empty()) {
        return;
    }
    let everyone: Vec<i32> = if party {
        team_a.iter().chain(&team_b).copied().collect()
    } else {
        vec![a, b]
    };
    let flagged = everyone.iter().any(|&m| {
        world
            .objects
            .get_component::<crate::model::components::combat::PvpState>(&m)
            .is_some_and(|p| p.flag != 0)
    });
    if flagged {
        for m in everyone {
            sm(
                world,
                m,
                sm_ids::S1_2,
                &[SmParam::Text(ENGAGED_IN_PVP.to_string())],
            );
        }
        return;
    }
    start_countdown(world, a, b, party, team_a, team_b);
}

/// The player's party roster, leader first — empty when partyless.
fn party_members_of(world: &World, oid: i32) -> Vec<i32> {
    crate::game_loop::party::party_members(world, oid).unwrap_or_default()
}

/// `RequestDuelSurrender` — give up; the opponent wins.
pub(crate) fn handle_request_duel_surrender(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    // `DuelManager.doSurrender` asks `isInDuel()`: nothing to give up
    // during the countdown.
    let Some(duel_id) = live_duel_id(world, oid) else {
        return;
    };
    let Some(duel) = world.duels.get(&duel_id) else {
        return;
    };
    if duel.party {
        // Java: any member may surrender, forfeiting for the whole team.
        let (winner, loser) = match duel.team_of(oid) {
            1 => (duel.player_b, duel.player_a),
            2 => (duel.player_a, duel.player_b),
            _ => return,
        };
        end_duel(world, duel_id, DuelResult::Win { winner, loser });
        return;
    }
    let winner = duel.other(oid);
    end_duel(world, duel_id, DuelResult::Win { winner, loser: oid });
}

// ---------------------------------------------------------------------------
// Lifecycle
// ---------------------------------------------------------------------------

fn start_countdown(
    world: &mut World,
    a: i32,
    b: i32,
    party: bool,
    team_a: Vec<i32>,
    team_b: Vec<i32>,
) {
    let id = world.next_duel_id;
    world.next_duel_id += 1;
    // `new PlayerCondition(player, …)` — the pre-duel vitals, taken at duel
    // creation.
    let snap = |oid: i32| {
        let v = world.objects.get_component::<Vitals>(&oid);
        let pv = world.objects.get_component::<PlayerVitals>(&oid);
        (
            v.map_or(0.0, |v| v.cur_hp),
            v.map_or(0.0, |v| v.cur_mp),
            pv.map_or(0.0, |p| p.cur_cp),
        )
    };
    let snapshot = [snap(a), snap(b)];
    let everyone: Vec<i32> = if party {
        team_a.iter().chain(&team_b).copied().collect()
    } else {
        Vec::new()
    };
    world.duels.insert(
        id,
        Duel {
            id,
            player_a: a,
            player_b: b,
            countdown: COUNTDOWN_START,
            ends_at_tick: 0,
            surrender: 0,
            snapshot,
            party,
            team_a,
            team_b,
            member_snapshot: Vec::new(),
            instance_id: 0,
            defeated: Vec::new(),
            winner_team: 0,
            interrupted: false,
            panel_sent: Default::default(),
        },
    );
    // Everyone is "in" the duel from the countdown on, so nobody can be
    // challenged again mid-countdown.
    if party {
        // Java announces the upcoming teleport when the duel is created.
        for &oid in &everyone {
            world.objects.add_components(&oid, DuelRef(id));
            helpers::send_sm_to_player(
                world,
                oid,
                sm_ids::IN_A_MOMENT_YOU_WILL_BE_TRANSPORTED_TO_THE_SITE_WHERE_THE_DUEL_WILL_TAKE_PLACE,
                &[],
            );
        }
    } else {
        world.objects.add_components(&a, DuelRef(id));
        world.objects.add_components(&b, DuelRef(id));
    }
    world.scheduler.schedule(
        world.tick + COUNTDOWN_STEP_TICKS,
        ScheduledTask::DuelCountdown { duel_id: id },
    );
}

/// One countdown second (`Duel.countdown`): announce, then either continue or
/// begin. At count 4 a party duel snapshots everyone (vitals + return
/// position), builds the arena instance and teleports both teams in — then
/// waits 20 s (Java's post-teleport grace) before counting on.
pub(crate) fn handle_countdown(world: &mut World, duel_id: u32) {
    let Some(duel) = world.duels.get_mut(&duel_id) else {
        return;
    };
    duel.countdown -= 1;
    let count = duel.countdown;
    let (a, b) = (duel.player_a, duel.player_b);
    let party = duel.party;

    if party && count == 4 {
        teleport_party_duel(world, duel_id);
        world.scheduler.schedule(
            world.tick + 200, // Java: 20 s to complete the teleport
            ScheduledTask::DuelCountdown { duel_id },
        );
        return;
    }
    let members = world
        .duels
        .get(&duel_id)
        .map(|d| d.everyone())
        .unwrap_or_default();
    if count > 0 {
        for oid in members {
            helpers::send_sm_to_player(
                world,
                oid,
                sm_ids::THE_DUEL_WILL_BEGIN_IN_S1_SEC,
                &[SmParam::Long(count as i64)],
            );
        }
        world.scheduler.schedule(
            world.tick + COUNTDOWN_STEP_TICKS,
            ScheduledTask::DuelCountdown { duel_id },
        );
        return;
    }
    for oid in members {
        helpers::send_sm_to_player(world, oid, sm_ids::LET_THE_DUEL_BEGIN, &[]);
    }
    let _ = (a, b);
    start_duel(world, duel_id);
}

/// `Duel.teleportPlayers` + `savePlayerConditions`: snapshot every member
/// (vitals and the spot to return to), spin up an instance from a random
/// Olympiad arena template, and port team A / team B to the two ends.
fn teleport_party_duel(world: &mut World, duel_id: u32) {
    let Some(duel) = world.duels.get(&duel_id) else {
        return;
    };
    let (team_a, team_b) = (duel.team_a.clone(), duel.team_b.clone());
    let template = DUEL_ARENAS[world.roll(DUEL_ARENAS.len() as i32) as usize];
    let instance_id = instances::create_from_template(world, template)
        .unwrap_or_else(|| world.instances.create(0));

    let mut snapshot = Vec::new();
    for &oid in team_a.iter().chain(&team_b) {
        let v = world.objects.get_component::<Vitals>(&oid);
        let pv = world.objects.get_component::<PlayerVitals>(&oid);
        let pos = world
            .objects
            .get_component::<Position>(&oid)
            .map_or((0, 0, 0), |p| (p.x, p.y, p.z));
        snapshot.push((
            oid,
            (
                v.map_or(0.0, |v| v.cur_hp),
                v.map_or(0.0, |v| v.cur_mp),
                pv.map_or(0.0, |p| p.cur_cp),
            ),
            pos,
        ));
    }
    if let Some(d) = world.duels.get_mut(&duel_id) {
        d.member_snapshot = snapshot;
        d.instance_id = instance_id;
    }
    for (team, spawn) in [(team_a, DUEL_SPAWN_A), (team_b, DUEL_SPAWN_B)] {
        for oid in team {
            world.objects.add_components(
                &oid,
                crate::model::components::space::InstanceId(instance_id),
            );
            crate::game_loop::death::teleport_player(world, oid, spawn.0, spawn.1, spawn.2);
        }
    }
}

/// `Duel.startDuel` (the 1v1 branch): both sides go live, get the ready/start
/// packets, and the condition check begins ticking.
fn start_duel(world: &mut World, duel_id: u32) {
    let Some(duel) = world.duels.get_mut(&duel_id) else {
        return;
    };
    let party = duel.party;
    duel.ends_at_tick = world.tick
        + if party {
            PARTY_DUEL_DURATION_TICKS
        } else {
            DUEL_DURATION_TICKS
        };
    let (a, b) = (duel.player_a, duel.player_b);
    let flag = i32::from(party);
    let (team_a, team_b) = (duel.team_a.clone(), duel.team_b.clone());

    if party {
        // `temp.cancelActiveTrade()` for every member, before the packets.
        for &oid in team_a.iter().chain(&team_b) {
            crate::game_loop::commerce::trade::cancel_active_trade(world, oid);
        }
        // Each member gets the ready/start pair and every opponent's duel bar.
        for (mine, theirs) in [(&team_a, &team_b), (&team_b, &team_a)] {
            for &oid in mine {
                helpers::send_to_player(world, oid, server_packets::ex_duel_ready(flag));
                helpers::send_to_player(world, oid, server_packets::ex_duel_start(flag));
                for &opponent in theirs {
                    if let Some(pkt) = duel_user_info(world, opponent) {
                        helpers::send_to_player(world, oid, pkt);
                    }
                }
            }
        }
    } else {
        for oid in [a, b] {
            helpers::send_to_player(world, oid, server_packets::ex_duel_ready(flag));
            helpers::send_to_player(world, oid, server_packets::ex_duel_start(flag));
            // Java broadcasts the opponent's duel HP/MP/CP bar to each side.
            let opponent = if oid == a { b } else { a };
            if let Some(pkt) = duel_user_info(world, opponent) {
                helpers::send_to_player(world, oid, pkt);
            }
        }
    }
    if let Some(duel) = world.duels.get(&duel_id) {
        for oid in duel.everyone() {
            panel_changed(world, duel, oid);
        }
    }
    world
        .scheduler
        .schedule(world.tick + 10, ScheduledTask::DuelTick { duel_id });
}

/// The per-second `checkEndDuelCondition` sweep.
pub(crate) fn handle_tick(world: &mut World, duel_id: u32) {
    let Some(duel) = world.duels.get(&duel_id).cloned() else {
        return;
    };
    let (a, b) = (duel.player_a, duel.player_b);

    // A leader who logged out / vanished cancels it.
    if !world.objects.has_component::<Player>(&a) || !world.objects.has_component::<Player>(&b) {
        end_duel(world, duel_id, DuelResult::Canceled);
        return;
    }
    // A side already declared winner (`onPlayerDefeat`) ends it, for a 1v1
    // and a party duel alike.
    match duel.winner_team {
        1 => {
            end_duel(
                world,
                duel_id,
                DuelResult::Win {
                    winner: a,
                    loser: b,
                },
            );
            return;
        }
        2 => {
            end_duel(
                world,
                duel_id,
                DuelResult::Win {
                    winner: b,
                    loser: a,
                },
            );
            return;
        }
        _ => {}
    }
    if duel.party {
        if world.tick >= duel.ends_at_tick {
            end_duel(world, duel_id, DuelResult::Canceled);
            return;
        }
        // The 1v1 separation / interruption checks don't apply — "party duels
        // take place in arenas" (Java `isDuelistInPvp`).
        world
            .scheduler
            .schedule(world.tick + 10, ScheduledTask::DuelTick { duel_id });
        return;
    }
    // Someone dropped → the other wins.
    for (loser, winner) in [(a, b), (b, a)] {
        if world
            .objects
            .get_component::<Vitals>(&loser)
            .is_some_and(|v| v.dead)
        {
            end_duel(world, duel_id, DuelResult::Win { winner, loser });
            return;
        }
    }
    if world.tick >= duel.ends_at_tick {
        end_duel(world, duel_id, DuelResult::Canceled);
        return;
    }
    // "Duel was interrupted e.g.: player was attacked by mobs / other players".
    if duel.interrupted {
        end_duel(world, duel_id, DuelResult::Canceled);
        return;
    }
    if distance(world, a, b) > DUEL_MAX_SEPARATION {
        end_duel(world, duel_id, DuelResult::Canceled);
        return;
    }
    world
        .scheduler
        .schedule(world.tick + 10, ScheduledTask::DuelTick { duel_id });
}

/// `Duel.endDuel` — announce the outcome, clear the duel state, and restore
/// both sides.
pub(crate) fn end_duel(world: &mut World, duel_id: u32, result: DuelResult) {
    let Some(duel) = world.duels.remove(&duel_id) else {
        return;
    };
    let (a, b) = (duel.player_a, duel.player_b);
    let snapshot = duel.snapshot;
    let flag = i32::from(duel.party);
    let everyone = duel.everyone();

    for &oid in &everyone {
        world.objects.remove_component::<DuelRef>(&oid);
        helpers::send_to_player(world, oid, server_packets::ex_duel_end(flag));
    }

    match result {
        DuelResult::Win { winner, loser } => {
            // A party duel announces "C1's party has won"; a 1v1 "C1 has won".
            let sm = if duel.party {
                sm_ids::C1_S_PARTY_HAS_WON_THE_DUEL
            } else {
                sm_ids::C1_HAS_WON_THE_DUEL
            };
            let wname = helpers::player_name_or_empty(world, winner);
            for &oid in &everyone {
                helpers::send_sm_to_player(world, oid, sm, &[SmParam::PlayerName(wname.clone())]);
            }
            let _ = loser;
        }
        DuelResult::Canceled => {
            for &oid in &everyone {
                helpers::send_sm_to_player(world, oid, sm_ids::THE_DUEL_HAS_ENDED_IN_A_TIE, &[]);
            }
        }
    }

    // `restorePlayerConditions`: a duel leaves no mark. The loser was never
    // actually killed (see `duel_lethal_guard`), so this restores the
    // pre-duel HP/MP/CP snapshot exactly. (Java's `PlayerCondition` also has
    // a duel-debuff removal list, but its feeder — `DuelManager.onBuff` — has
    // no caller anywhere in this Java tree, so nothing is ever registered and
    // nothing is stripped there either.)
    if duel.party {
        // Party duels also teleport everyone back (`PlayerCondition` stored
        // the spot at the count-4 step) and tear the arena instance down.
        for (oid, (hp, mp, cp), (x, y, z)) in duel.member_snapshot {
            restore_condition(world, oid, (hp, mp, cp));
            world
                .objects
                .remove_component::<crate::model::components::space::InstanceId>(&oid);
            crate::game_loop::death::teleport_player(world, oid, x, y, z);
            player_info::broadcast_user_info(world, oid);
        }
        if duel.instance_id != 0 {
            instances::destroy(world, duel.instance_id);
        }
        return;
    }
    for (i, oid) in [a, b].into_iter().enumerate() {
        let (hp, mp, cp) = snapshot[i];
        restore_condition(world, oid, (hp, mp, cp));
        player_info::broadcast_user_info(world, oid);
    }
}

/// A duel never actually kills: `PlayerStatus.reduceHp`'s `newHp <= 0` arm.
/// Called at the HP cut, after the CP pool and the cheat-death check, with
/// the damage left for HP: any blow that would drop a duellist of a live duel
/// to 0 — a player's, a summon's or a monster's — leaves them at 1 HP and
/// reports the defeat (`DuelManager.onPlayerDefeat`). The duel then ends on
/// its next condition check.
///
/// Returns true when the blow was capped.
pub(crate) fn duel_lethal_guard(world: &mut World, target: i32, damage: f64) -> bool {
    let Some(duel_id) = live_duel_id(world, target) else {
        return false;
    };
    let Some(v) = world.objects.get_component_mut::<Vitals>(&target) else {
        return false;
    };
    if v.cur_hp - damage > 0.0 {
        return false;
    }
    v.cur_hp = 1.0;
    on_player_defeat(world, duel_id, target);
    true
}

/// `Duel.onPlayerDefeat`: the victim is `DUELSTATE_DEAD`; in a 1v1 the other
/// side wins. In a party duel, Java quirk ported as behaviour: the knockout
/// hands the WIN to the other team as long as a teammate of the victim still
/// stands; felling the LAST member sets no winner, and the bout runs to its
/// timeout tie. (Retail surely meant last-man-standing.)
fn on_player_defeat(world: &mut World, duel_id: u32, target: i32) {
    let Some(d) = world.duels.get_mut(&duel_id) else {
        return;
    };
    if !d.defeated.contains(&target) {
        d.defeated.push(target);
    }
    let victim_side = d.side_of(target);
    let other_side = if victim_side == 1 { 2 } else { 1 };
    // A side already declared winner stays so (the tick ends the duel
    // within the second).
    if d.winner_team != 0 {
        return;
    }
    if !d.party {
        d.winner_team = other_side;
        return;
    }
    let teammate_standing = match victim_side {
        1 => d.team_a.iter().any(|m| !d.defeated.contains(m)),
        2 => d.team_b.iter().any(|m| !d.defeated.contains(m)),
        _ => false,
    };
    if teammate_standing {
        d.winner_team = other_side;
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// `DuelManager.broadcastToOppositTeam(player, new ExDuelUpdateUserInfo(player))`,
/// from `Player.broadcastStatusUpdate`: once the duel is live, a duellist's
/// bars go to the other side — the opponent of a 1v1, every member of the
/// other team in a party duel. Without it the duel panel showed the bars of
/// the moment the fight began.
pub(crate) fn broadcast_status_to_opposite_team(world: &World, oid: i32) {
    let Some(duel) = live_duel_id(world, oid).and_then(|id| world.duels.get(&id)) else {
        return;
    };
    let others: Vec<i32> = match (duel.party, duel.side_of(oid)) {
        (false, 1) => vec![duel.player_b],
        (false, 2) => vec![duel.player_a],
        (true, 1) => duel.team_b.clone(),
        (true, 2) => duel.team_a.clone(),
        _ => return,
    };
    if !panel_changed(world, duel, oid) {
        return;
    }
    let Some(pkt) = duel_user_info(world, oid) else {
        return;
    };
    for other in others {
        helpers::send_to_player(world, other, pkt.clone());
    }
}

/// Records the duellist's current CP and HP as shown; true when either
/// differs from what the other side last saw (or nothing was shown yet).
fn panel_changed(world: &World, duel: &Duel, oid: i32) -> bool {
    let cp = world
        .objects
        .get_component::<PlayerVitals>(&oid)
        .map_or(0, |pv| pv.cur_cp as i32);
    let hp = world
        .objects
        .get_component::<Vitals>(&oid)
        .map_or(0, |v| v.cur_hp as i32);
    let mut sent = duel.panel_sent.borrow_mut();
    match sent.iter_mut().find(|(who, _)| *who == oid) {
        Some((_, shown)) if *shown == (cp, hp) => false,
        Some((_, shown)) => {
            *shown = (cp, hp);
            true
        }
        None => {
            sent.push((oid, (cp, hp)));
            true
        }
    }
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

/// Java `PlayerCondition.restoreCondition` — put a duellist's HP, MP and CP
/// back to the pre-duel snapshot and clear the death flag.
///
/// Each value is clamped to the *current* maximum rather than restored blind: a
/// buff that expired during the duel can have lowered the ceiling since the
/// snapshot was taken, and an over-max gauge would stick until the next stat
/// recalculation happened to notice.
fn restore_condition(world: &mut World, oid: i32, (hp, mp, cp): (f64, f64, f64)) {
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&oid) {
        v.dead = false;
        v.cur_hp = hp.min(v.max_hp as f64);
        v.cur_mp = mp.min(v.max_mp as f64);
    }
    if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&oid) {
        pv.cur_cp = cp.min(pv.max_cp as f64);
    }
}
