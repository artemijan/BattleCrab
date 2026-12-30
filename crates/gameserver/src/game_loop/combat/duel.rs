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
//! everyone back before the instance dies. A team is beaten when its last
//! member is knocked out (Java's `onPlayerDefeat` tests `anyMatch(DUELLING)`
//! where it means `noneMatch`, handing the win to the other side at the
//! first knockout and never at the last: J, fixed).
//!
//! G25's olympiad matches reuse this shape, which is why the audit put duels
//! here rather than with the end-game milestones.

use crate::game_loop::character::player_info;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::instances;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use crate::game_loop::{combat, helpers, party};
use data::model::Player;
use data::model::components::social::{DuelRef, TransactionKind};
use data::model::components::space::Position;
use data::model::components::stats::{PlayerVitals, Vitals};
use data::model::ticks::ms_to_ticks;
use network::server_packets::{self, SmParam, sm_ids};

/// `Duel.PLAYER_DUEL_DURATION` — 120 s, in 100 ms ticks.
const DUEL_DURATION_TICKS: u64 = 1200;
/// `Duel.PARTY_DUEL_DURATION` — 300 s.
const PARTY_DUEL_DURATION_TICKS: u64 = 3000;
/// `DuelManager.ARENAS` — the four Olympiad arena instance templates (all
/// four share the grassy arena's geometry on this dist).
const DUEL_ARENAS: [i32; 4] = [147, 148, 149, 150];
/// Each arena's `OlympiadStadiumZone.getSpawns()` (`olympiad_stadium.xml`,
/// the zone whose `instanceId` is the template): the first half is team A's
/// end, the second team B's.
#[rustfmt::skip]
const DUEL_SPAWNS: [(i32, [(i32, i32, i32); 6]); 4] = [
    (147, [(-89597, -252841, -3320), (-89578, -252826, -3320), (-89558, -252858, -3320),
           (-86544, -252846, -3320), (-86565, -252863, -3320), (-86580, -252824, -3320)]),
    (148, [(-76949, -252459, -7720), (-76930, -252476, -7720), (-76887, -252497, -7720),
           (-73995, -252460, -7720), (-74019, -252479, -7720), (-74011, -252440, -7720)]),
    (149, [(-89480, -239358, -8450), (-89451, -239343, -8450), (-89411, -239372, -8450),
           (-86729, -239349, -8450), (-86758, -239366, -8450), (-86781, -239337, -8450)]),
    (150, [(-76817, -239184, -8192), (-76793, -239205, -8192), (-76795, -239168, -8192),
           (-74086, -239183, -8192), (-74104, -239200, -8192), (-74116, -239156, -8192)]),
];
/// `Duel._countdown` starts at 5. `ScheduleStartDuelTask` first runs 3 s
/// after the duel is made and counts it down: at 4 it saves the conditions
/// (and teleports a party duel) and waits 20 s, for both kinds; from 3 it
/// announces each second, and at 0 the duel begins.
const COUNTDOWN_START: i32 = 5;
/// `ThreadPool.schedule(new ScheduleStartDuelTask(this), 3000)`.
const COUNTDOWN_FIRST_MS: u64 = 3000;
/// The 20 s wait after count 4 ("give players 20 seconds to complete
/// teleport and get ready").
const COUNTDOWN_TELEPORT_MS: u64 = 20_000;
/// One countdown step, and one `ScheduleDuelTask` condition check.
const DUEL_STEP_MS: u64 = 1000;
/// `ScheduleEndDuelTask`: a decided duel ends 5 s after the kneel.
const DUEL_END_DELAY_MS: u64 = 5000;
/// `Duel.B04_S01`: `new PlaySound(1, "B04_S01", 0, 0, 0, 0, 0)` at the start.
const DUEL_START_MUSIC: &str = "B04_S01";
/// `Team.BLUE` / `Team.RED` / `Team.NONE` ordinals (the UserInfo aura byte).
const TEAM_BLUE: u8 = 1;
const TEAM_RED: u8 = 2;
const TEAM_NONE: u8 = 0;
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
    /// `PlayerCondition`'s HP/MP/CP snapshot of a 1v1, taken at the count-4
    /// step (`savePlayerConditions`) and restored at the end — a duel leaves
    /// no mark either way. `[a, b]`.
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
    /// The duel is decided (`setFinished(true)`): the condition checks have
    /// stopped and `ScheduleEndDuelTask` will end it with this result.
    pub finished: Option<DuelResult>,
}

impl Duel {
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

/// How a duel finished — Java's `DuelResult` (the team-1/team-2 win and
/// surrender variants carry the two leaders).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DuelResult {
    /// Someone won outright (the loser dropped or gave up).
    Win { winner: i32, loser: i32 },
    /// `CANCELED`: broke off — a disconnect, an interruption, drifting apart,
    /// PvP, a forbidden zone. Vitals are *not* restored.
    Canceled,
    /// `TIMEOUT`: the clock ran out; a tie, with vitals restored.
    Timeout,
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
            data::zone_data::ZoneKind::Peace,
        )
        || crate::game_loop::combat::pvp::active_siege_residence(world, oid).is_some()
        || crate::game_loop::space::zones::in_no_pvp(world, oid)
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
    let Some((name, party_duel)) = network::client_packets::combat::read_duel_start(body) else {
        return;
    };
    let Some(challenger) = world.player_oid(client_id) else {
        return;
    };
    // `FakePlayerData.isTalkable(_player)`: a talkable fake player within
    // 250, the challenger out of a PvP, peace or siege zone, is challenged
    // and declines ten seconds later.
    if let Some(fpc) = crate::game_loop::npc::fake_player::talkable_name(world, &name) {
        use crate::game_loop::npc::fake_player;
        let text = [SmParam::Text(fpc.clone())];
        if crate::game_loop::combat::pvp::inside_pvp_zone(world, challenger)
            || crate::game_loop::space::zones::has_zone_flag(
                world,
                challenger,
                data::zone_data::ZoneKind::Peace,
            )
            || crate::game_loop::combat::pvp::active_siege_residence(world, challenger).is_some()
        {
            sm(
                world,
                challenger,
                sm_ids::C1_IS_IN_AN_AREA_WHERE_DUEL_IS_NOT_ALLOWED_AND_YOU_CANNOT_APPLY_FOR_A_DUEL,
                &text,
            );
            return;
        }
        if !fake_player::npc_named_in_range(world, challenger, &fpc, 250.0) {
            sm(
                world,
                challenger,
                sm_ids::C1_IS_TOO_FAR_AWAY_TO_RECEIVE_A_DUEL_CHALLENGE,
                &text,
            );
            return;
        }
        if requests::is_processing_request(world, challenger) {
            sm(
                world,
                challenger,
                sm_ids::C1_IS_ON_ANOTHER_TASK_PLEASE_TRY_AGAIN_LATER,
                &text,
            );
            return;
        }
        sm(
            world,
            challenger,
            sm_ids::C1_HAS_BEEN_CHALLENGED_TO_A_DUEL,
            &text,
        );
        fake_player::schedule_deny(world, challenger, fake_player::DenyKind::Duel, &fpc);
        return;
    }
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
        requests::on_transaction_request(world, challenger, target, TransactionKind::Duel);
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
    requests::on_transaction_request(world, challenger, leader_b, TransactionKind::PartyDuel);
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
    let Some((party_duel, response)) = network::client_packets::combat::read_duel_answer(body)
    else {
        return;
    };
    let Some(responder) = world.player_oid(client_id) else {
        return;
    };
    // Java bug, fixed: Java accepts the duel the answer names, so a challenge
    // to one player could be accepted as one between the two parties.
    let kind = if party_duel == 1 {
        TransactionKind::PartyDuel
    } else {
        TransactionKind::Duel
    };
    let Some(challenger) = requests::requester_for(world, responder, kind) else {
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
    requests::clear_active_request(world, responder);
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
            .get_component::<data::model::components::combat::PvpState>(&m)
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

/// `RequestDuelSurrender` → `Duel.doSurrender`: stop the fight and mark the
/// surrendering side beaten (`DUELSTATE_DEAD`) and the other the winner. The
/// duel ends on the next condition check, as in Java. A second surrender is
/// ignored.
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
    if duel.surrender != 0 {
        return;
    }
    // Java: any member may surrender, forfeiting for the whole team.
    let side = duel.side_of(oid);
    if side == 0 {
        return;
    }
    stop_fighting(world, duel_id);
    let Some(d) = world.duels.get_mut(&duel_id) else {
        return;
    };
    d.surrender = side;
    let beaten: Vec<i32> = match (d.party, side) {
        (true, 1) => d.team_a.clone(),
        (true, _) => d.team_b.clone(),
        (false, 1) => vec![d.player_a],
        (false, _) => vec![d.player_b],
    };
    for m in beaten {
        if !d.defeated.contains(&m) {
            d.defeated.push(m);
        }
    }
    d.winner_team = if side == 1 { 2 } else { 1 };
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
            snapshot: [(0.0, 0.0, 0.0); 2],
            party,
            team_a,
            team_b,
            member_snapshot: Vec::new(),
            instance_id: 0,
            defeated: Vec::new(),
            winner_team: 0,
            interrupted: false,
            panel_sent: Default::default(),
            finished: None,
        },
    );
    // Everyone is "in" the duel from the countdown on (`setStartingDuel`),
    // so nobody can be challenged again mid-countdown.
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
        world.tick + ms_to_ticks(COUNTDOWN_FIRST_MS),
        ScheduledTask::DuelCountdown { duel_id: id },
    );
}

/// One run of `ScheduleStartDuelTask` (`Duel.countdown`). At count 4 —
/// silent — the conditions are saved (`savePlayerConditions`; a party duel
/// also keeps each member's spot and is teleported into its arena) and the
/// next step waits 20 s, for a 1v1 too. Counts 3…1 announce "The duel will
/// begin in N sec", 0 says "Let the duel begin!" and starts it.
pub(crate) fn handle_countdown(world: &mut World, duel_id: u32) {
    let Some(duel) = world.duels.get_mut(&duel_id) else {
        return;
    };
    duel.countdown -= 1;
    let count = duel.countdown;
    let party = duel.party;

    if count == 4 {
        save_player_conditions(world, duel_id);
        if party {
            teleport_party_duel(world, duel_id);
        }
        world.scheduler.schedule(
            world.tick + ms_to_ticks(COUNTDOWN_TELEPORT_MS),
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
            world.tick + ms_to_ticks(DUEL_STEP_MS),
            ScheduledTask::DuelCountdown { duel_id },
        );
        return;
    }
    for oid in members {
        helpers::send_sm_to_player(world, oid, sm_ids::LET_THE_DUEL_BEGIN, &[]);
    }
    start_duel(world, duel_id);
}

/// `Duel.savePlayerConditions`: every duellist's HP/MP/CP — and, in a party
/// duel, the spot to return to (`PlayerCondition._x/_y/_z`).
fn save_player_conditions(world: &mut World, duel_id: u32) {
    let Some(duel) = world.duels.get(&duel_id) else {
        return;
    };
    let vitals = |oid: i32| {
        let v = world.objects.get_component::<Vitals>(&oid);
        let pv = world.objects.get_component::<PlayerVitals>(&oid);
        (
            v.map_or(0.0, |v| v.cur_hp),
            v.map_or(0.0, |v| v.cur_mp),
            pv.map_or(0.0, |p| p.cur_cp),
        )
    };
    if !duel.party {
        let snapshot = [vitals(duel.player_a), vitals(duel.player_b)];
        if let Some(d) = world.duels.get_mut(&duel_id) {
            d.snapshot = snapshot;
        }
        return;
    }
    let snapshot: Vec<_> = duel
        .team_a
        .iter()
        .chain(&duel.team_b)
        .map(|&oid| {
            let pos = world
                .objects
                .get_component::<Position>(&oid)
                .map_or((0, 0, 0), |p| (p.x, p.y, p.z));
            (oid, vitals(oid), pos)
        })
        .collect();
    if let Some(d) = world.duels.get_mut(&duel_id) {
        d.member_snapshot = snapshot;
    }
}

/// `Duel.teleportPlayers`: spin up an instance from a random Olympiad arena
/// template and port team A / team B to the two ends.
fn teleport_party_duel(world: &mut World, duel_id: u32) {
    let Some(duel) = world.duels.get(&duel_id) else {
        return;
    };
    let (team_a, team_b) = (duel.team_a.clone(), duel.team_b.clone());
    let template = DUEL_ARENAS[world.roll(DUEL_ARENAS.len() as i32) as usize];
    let instance_id = instances::create_from_template(world, template)
        .unwrap_or_else(|| world.instances.create(0));
    if let Some(d) = world.duels.get_mut(&duel_id) {
        d.instance_id = instance_id;
    }
    // `spawns.get(Rnd.get(size / 2))` for team A and `spawns.get(Rnd.get(size
    // / 2, size))` for team B. J, fixed: Java's `Rnd.get(origin, bound)` takes
    // the bound in, so one time in four team B's index is `size` and the
    // teleport throws; here it is one of the second half.
    let Some(&(_, spawns)) = DUEL_SPAWNS.iter().find(|(t, _)| *t == template) else {
        return;
    };
    let half = spawns.len() / 2;
    let spawn_a = spawns[world.roll(half as i32) as usize];
    let spawn_b = spawns[half + world.roll((spawns.len() - half) as i32) as usize];
    for (team, spawn) in [(team_a, spawn_a), (team_b, spawn_b)] {
        for oid in team {
            world.objects.add_components(
                &oid,
                data::model::components::space::InstanceId(instance_id),
            );
            crate::game_loop::death::teleport_player(world, oid, spawn.0, spawn.1, spawn.2);
        }
    }
}

/// `setTeam`: the UserInfo team aura (and the duel state with it, for the
/// callers here).
fn set_duel_team(world: &mut World, oid: i32, team: u8) {
    let Some(p) = world.objects.get_component_mut::<Player>(&oid) else {
        return;
    };
    p.team = team;
    crate::game_loop::servitor::broadcast_team_to_summons(world, oid);
}

/// `Duel.startDuel`: both sides go live in Java's packet order, the start
/// music plays, and the per-second condition check begins.
///
/// Party duel: for each member of team A, then team B — cancel the trade,
/// blue/red aura, `broadcastUserInfo`, and that member's duel panel to the
/// other team; then `ExDuelReady` and `ExDuelStart` to both teams. 1v1:
/// the aura, ready/start to both, each side the other's panel, then both
/// `broadcastUserInfo`.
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
        for (mine, theirs, team) in [(&team_a, &team_b, TEAM_BLUE), (&team_b, &team_a, TEAM_RED)] {
            for &oid in mine {
                crate::game_loop::commerce::trade::cancel_active_trade(world, oid);
                set_duel_team(world, oid, team);
                player_info::broadcast_user_info(world, oid);
                if let Some(pkt) = duel_user_info(world, oid) {
                    for &opponent in theirs {
                        helpers::send_to_player(world, opponent, pkt.clone());
                    }
                }
            }
        }
        for pkt in [
            server_packets::ex_duel_ready(flag),
            server_packets::ex_duel_start(flag),
        ] {
            for &oid in team_a.iter().chain(&team_b) {
                helpers::send_to_player(world, oid, pkt.clone());
            }
        }
    } else {
        set_duel_team(world, a, TEAM_BLUE);
        set_duel_team(world, b, TEAM_RED);
        for pkt in [
            server_packets::ex_duel_ready(flag),
            server_packets::ex_duel_start(flag),
        ] {
            helpers::send_to_player(world, a, pkt.clone());
            helpers::send_to_player(world, b, pkt);
        }
        // Java broadcasts the opponent's duel HP/MP/CP bar to each side.
        for (viewer, shown) in [(a, b), (b, a)] {
            if let Some(pkt) = duel_user_info(world, shown) {
                helpers::send_to_player(world, viewer, pkt);
            }
        }
        player_info::broadcast_user_info(world, a);
        player_info::broadcast_user_info(world, b);
    }
    if let Some(duel) = world.duels.get(&duel_id) {
        let everyone = duel.everyone();
        for &oid in &everyone {
            panel_changed(world, duel, oid);
        }
        let music = server_packets::play_music(DUEL_START_MUSIC);
        for oid in everyone {
            helpers::send_to_player(world, oid, music.clone());
        }
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(DUEL_STEP_MS),
        ScheduledTask::DuelTick { duel_id },
    );
}

/// `Duel.stopFighting`: every duellist (and their summons) drops its cast,
/// its attack order and its target, and gets `ActionFailed`.
fn stop_fighting(world: &mut World, duel_id: u32) {
    let Some(duel) = world.duels.get(&duel_id) else {
        return;
    };
    for oid in duel.everyone() {
        crate::game_loop::skills::cast::abort_cast(world, oid);
        // `setIntention(ACTIVE)`, IDLE for a player: the walk stops too.
        crate::game_loop::combat::set_player_idle_intention(world, oid);
        if let Some(cid) = helpers::client_for_player(world, oid) {
            crate::game_loop::combat::target::set_target(world, cid, oid, None);
            helpers::send_action_failed(world, cid);
        }
        for summon in crate::game_loop::servitor::summons_of(world, oid) {
            crate::game_loop::skills::cast::abort_cast(world, summon);
            crate::game_loop::combat::attack::abort_attack(world, summon);
            crate::game_loop::npc::ai::clear_aggro(world, summon);
            world
                .objects
                .remove_component::<data::model::components::summons::SummonCastOrder>(&summon);
            crate::game_loop::npc::ai::set_active_intention(world, summon);
        }
    }
}

/// `getPvpFlag() != 0`.
fn pvp_flagged(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<data::model::components::combat::PvpState>(&oid)
        .is_some_and(|p| p.flag != 0)
}

/// `Duel.isDuelistInPvp(true)`: a PvP-flagged 1v1 duellist cancels the
/// duel, and both are told why. Party duels never ask.
fn duelist_in_pvp(world: &World, duel: &Duel) -> bool {
    const ENGAGED_IN_PVP: &str = "The duel was canceled because a duelist engaged in PvP combat.";
    let flagged = pvp_flagged(world, duel.player_a) || pvp_flagged(world, duel.player_b);
    if flagged {
        helpers::send_text(world, duel.player_a, ENGAGED_IN_PVP);
        helpers::send_text(world, duel.player_b, ENGAGED_IN_PVP);
    }
    flagged
}

/// `checkEndDuelCondition`'s zone line: a 1v1 duellist standing in a peace,
/// PvP (arena), active siege or `NO_PVP` zone.
fn in_forbidden_zone(world: &World, oid: i32) -> bool {
    crate::game_loop::combat::pvp::inside_pvp_zone(world, oid)
        || crate::game_loop::space::zones::has_zone_flag(
            world,
            oid,
            data::zone_data::ZoneKind::Peace,
        )
        || crate::game_loop::space::zones::in_no_pvp(world, oid)
}

/// `Duel.checkEndDuelCondition`, in Java's order: a leader offline cancels;
/// a surrender decides it; the clock runs out; a side declared winner
/// (fighting stops); then, for a 1v1 only, an interruption, more than 1600
/// apart, PvP, or a forbidden zone cancels it.
fn check_end_duel_condition(world: &mut World, duel_id: u32) -> Option<DuelResult> {
    let duel = world.duels.get(&duel_id)?;
    let (a, b) = (duel.player_a, duel.player_b);
    if !world.objects.has_component::<Player>(&a) || !world.objects.has_component::<Player>(&b) {
        return Some(DuelResult::Canceled);
    }
    let a_wins = DuelResult::Win {
        winner: a,
        loser: b,
    };
    let b_wins = DuelResult::Win {
        winner: b,
        loser: a,
    };
    match duel.surrender {
        1 => return Some(b_wins),
        2 => return Some(a_wins),
        _ => {}
    }
    if world.tick >= duel.ends_at_tick {
        return Some(DuelResult::Timeout);
    }
    if duel.winner_team != 0 {
        let result = if duel.winner_team == 1 {
            a_wins
        } else {
            b_wins
        };
        stop_fighting(world, duel_id);
        return Some(result);
    }
    if duel.party {
        return None;
    }
    if duel.interrupted
        || distance(world, a, b) > DUEL_MAX_SEPARATION
        || duelist_in_pvp(world, duel)
        || in_forbidden_zone(world, a)
        || in_forbidden_zone(world, b)
    {
        return Some(DuelResult::Canceled);
    }
    None
}

/// One run of `ScheduleDuelTask`: a cancel ends the duel at once; otherwise
/// a decided duel (win, surrender, timeout) stops checking, the loser kneels
/// (`SocialAction` 7, every member of a beaten party) and the duel ends 5 s
/// later.
pub(crate) fn handle_tick(world: &mut World, duel_id: u32) {
    if !world.duels.contains_key(&duel_id) {
        return;
    }
    match check_end_duel_condition(world, duel_id) {
        None => {
            world.scheduler.schedule(
                world.tick + ms_to_ticks(DUEL_STEP_MS),
                ScheduledTask::DuelTick { duel_id },
            );
        }
        Some(DuelResult::Canceled) => end_duel(world, duel_id, DuelResult::Canceled),
        Some(result) => {
            let Some(duel) = world.duels.get_mut(&duel_id) else {
                return;
            };
            duel.finished = Some(result);
            if let DuelResult::Win { loser, .. } = result {
                let kneelers = if duel.party {
                    if loser == duel.player_a {
                        duel.team_a.clone()
                    } else {
                        duel.team_b.clone()
                    }
                } else {
                    vec![loser]
                };
                for oid in kneelers {
                    let pkt = server_packets::social_action(oid, 7);
                    crate::game_loop::net::broadcast::broadcast_from(world, oid, &pkt);
                }
            }
            world.scheduler.schedule(
                world.tick + ms_to_ticks(DUEL_END_DELAY_MS),
                ScheduledTask::DuelEnd { duel_id },
            );
            // `_duelInstance.destroy()` as the duel is decided: the arena
            // ejects the teams now, and the teleport home follows in 5 s.
            let arena = world
                .duels
                .get_mut(&duel_id)
                .map_or(0, |d| std::mem::take(&mut d.instance_id));
            if arena != 0 {
                instances::destroy(world, arena);
            }
        }
    }
}

/// `ScheduleEndDuelTask`: end a decided duel with the result it was decided
/// with.
pub(crate) fn handle_end(world: &mut World, duel_id: u32) {
    if let Some(result) = world.duels.get(&duel_id).and_then(|d| d.finished) {
        end_duel(world, duel_id, result);
    }
}

/// `Duel.endDuel`: restore everyone (`restorePlayerConditions`: out of the
/// duel, aura off, `broadcastUserInfo`, and — unless the duel was cancelled
/// — HP/MP/CP back to the saved conditions), announce the outcome, then
/// `ExDuelEnd`. A cancel or a timeout first stops the fight.
///
/// A cancelled party duel still returns everyone from the arena and closes
/// it: Java's `restorePlayerConditions(true)` returns before the teleport and
/// leaves the instance standing, stranding the teams there (J, fixed). A
/// decided party duel's arena is already gone (`handle_tick` destroys it 5 s
/// before the teleport back, as Java does).
pub(crate) fn end_duel(world: &mut World, duel_id: u32, result: DuelResult) {
    if matches!(result, DuelResult::Canceled | DuelResult::Timeout) {
        stop_fighting(world, duel_id);
    }
    let Some(duel) = world.duels.remove(&duel_id) else {
        return;
    };
    let (a, b) = (duel.player_a, duel.player_b);
    let flag = i32::from(duel.party);
    let everyone = duel.everyone();
    let restore_vitals = result != DuelResult::Canceled;

    for &oid in &everyone {
        world.objects.remove_component::<DuelRef>(&oid);
        set_duel_team(world, oid, TEAM_NONE);
        // `setInDuel(0)` for a `DUELSTATE_DEAD` player: `enableAllSkills()`
        // (the regen restarts once `knocked_out` no longer holds).
        if duel.defeated.contains(&oid) {
            world
                .objects
                .remove_component::<data::model::components::combat::SkillsDisabled>(&oid);
        }
    }
    // `restorePlayerConditions`. (Java's `PlayerCondition` also has a
    // duel-debuff removal list, but its feeder — `DuelManager.onBuff` — has
    // no caller anywhere in this Java tree, so nothing is ever registered
    // and nothing is stripped there either.)
    if duel.party {
        for (oid, vitals, (x, y, z)) in duel.member_snapshot {
            if restore_vitals {
                restore_condition(world, oid, vitals);
            }
            world
                .objects
                .remove_component::<data::model::components::space::InstanceId>(&oid);
            crate::game_loop::death::teleport_player(world, oid, x, y, z);
        }
        if duel.instance_id != 0 {
            instances::destroy(world, duel.instance_id);
        }
    } else if restore_vitals {
        for (i, oid) in [a, b].into_iter().enumerate() {
            restore_condition(world, oid, duel.snapshot[i]);
        }
    }
    for &oid in &everyone {
        player_info::broadcast_user_info(world, oid);
    }

    let (sm, params) = match result {
        DuelResult::Win { winner, .. } => {
            // A party duel announces "C1's party has won"; a 1v1 "C1 has won".
            let sm = if duel.party {
                sm_ids::C1_S_PARTY_HAS_WON_THE_DUEL
            } else {
                sm_ids::C1_HAS_WON_THE_DUEL
            };
            (
                sm,
                vec![SmParam::PlayerName(helpers::player_name_or_empty(
                    world, winner,
                ))],
            )
        }
        DuelResult::Canceled | DuelResult::Timeout => (sm_ids::THE_DUEL_HAS_ENDED_IN_A_TIE, vec![]),
    };
    for &oid in &everyone {
        helpers::send_sm_to_player(world, oid, sm, &params);
    }
    for &oid in &everyone {
        helpers::send_to_player(world, oid, server_packets::ex_duel_end(flag));
    }
}

/// `DuelManager.onRemoveFromParty` (from `Party.removePartyMember` and the
/// disband): a member leaving his party during a live party duel goes back
/// to his saved spot and out of the duel; a leader leaving sends everyone
/// back and ends the duel with no result.
///
/// Java leaves both with the duel aura on and the client's duel window open,
/// and a leader leaving strands the arena instance and sends nobody a word
/// (J, fixed: aura off, `ExDuelEnd`, the arena closed).
pub(crate) fn on_remove_from_party(world: &mut World, oid: i32) {
    let Some(duel_id) = live_duel_id(world, oid) else {
        return;
    };
    let Some(duel) = world.duels.get(&duel_id) else {
        return;
    };
    if !duel.party {
        return;
    }
    let leavers: Vec<i32> = if oid == duel.player_a || oid == duel.player_b {
        duel.everyone()
    } else {
        vec![oid]
    };
    let whole_duel = leavers.len() > 1;
    for &m in &leavers {
        let Some(d) = world.duels.get_mut(&duel_id) else {
            return;
        };
        let was_defeated = d.defeated.contains(&m);
        d.team_a.retain(|&x| x != m);
        d.team_b.retain(|&x| x != m);
        let spot = d
            .member_snapshot
            .iter()
            .position(|(who, _, _)| *who == m)
            .map(|i| d.member_snapshot.remove(i).2);
        world.objects.remove_component::<DuelRef>(&m);
        set_duel_team(world, m, TEAM_NONE);
        // `setInDuel(0)` for a `DUELSTATE_DEAD` player: `enableAllSkills()`.
        if was_defeated {
            world
                .objects
                .remove_component::<data::model::components::combat::SkillsDisabled>(&m);
        }
        if let Some((x, y, z)) = spot {
            world
                .objects
                .remove_component::<data::model::components::space::InstanceId>(&m);
            crate::game_loop::death::teleport_player(world, m, x, y, z);
        }
        player_info::broadcast_user_info(world, m);
        helpers::send_to_player(world, m, server_packets::ex_duel_end(1));
    }
    if whole_duel {
        let instance_id = world.duels.remove(&duel_id).map_or(0, |d| d.instance_id);
        if instance_id != 0 {
            instances::destroy(world, instance_id);
        }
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
    // `disableAllSkills(); stopHpMpRegeneration();` — the regen half is
    // [`knocked_out`], which the regen tick asks; both end when the duel
    // lets the player go (`setInDuel(0)`).
    world
        .objects
        .add_components(&target, data::model::components::combat::SkillsDisabled);
    on_player_defeat(world, duel_id, target);
    true
}

/// `getDuelState() == DUELSTATE_DEAD` in a live duel: the defeated duellist's
/// regeneration is stopped (`stopHpMpRegeneration`).
pub(crate) fn knocked_out(world: &World, oid: i32) -> bool {
    let Some(duel_id) = live_duel_id(world, oid) else {
        return false;
    };
    world
        .duels
        .get(&duel_id)
        .is_some_and(|d| d.defeated.contains(&oid))
}

/// `Duel.onPlayerDefeat`: the victim is `DUELSTATE_DEAD`; in a 1v1 the other
/// side wins. In a party duel the other team wins once no member of the
/// victim's team is still fighting. Java tests `anyMatch(DUELLING)` there,
/// declaring the winner at the first knockout while a teammate still stands
/// and never at the last one (J, fixed).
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
        _ => true,
    };
    if !teammate_standing {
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
