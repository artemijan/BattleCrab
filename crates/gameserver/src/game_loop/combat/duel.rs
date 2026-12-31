use crate::game_loop::character::player_info;
use crate::game_loop::combat::pvp::flag_of;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::instances;
use crate::game_loop::space::position::positions_of;
use crate::game_loop::world::World;
use crate::game_loop::{combat, helpers, party};
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::social::{DuelRef, TransactionKind};
use data::model::components::space::Position;
use data::model::components::stats::{PlayerVitals, Vitals};
use data::model::ticks::ms_to_ticks;
use network::server_packets::{self, SmParam, sm_ids};
use std::cell::RefCell;

const DUEL_DURATION_TICKS: u64 = 1200;
const PARTY_DUEL_DURATION_TICKS: u64 = 3000;
const DUEL_ARENAS: [i32; 4] = [147, 148, 149, 150];
#[rustfmt::skip]
const DUEL_SPAWNS: [(i32, [(i32, i32, i32); 6]); 4] = [
    (147, [(-89597, -252_841, -3320), (-89578, -252_826, -3320), (-89558, -252_858, -3320),
           (-86544, -252_846, -3320), (-86565, -252_863, -3320), (-86580, -252_824, -3320)]),
    (148, [(-76949, -252_459, -7720), (-76930, -252_476, -7720), (-76887, -252_497, -7720),
           (-73995, -252_460, -7720), (-74019, -252_479, -7720), (-74011, -252_440, -7720)]),
    (149, [(-89480, -239_358, -8450), (-89451, -239_343, -8450), (-89411, -239_372, -8450),
           (-86729, -239_349, -8450), (-86758, -239_366, -8450), (-86781, -239_337, -8450)]),
    (150, [(-76817, -239_184, -8192), (-76793, -239_205, -8192), (-76795, -239_168, -8192),
           (-74086, -239_183, -8192), (-74104, -239_200, -8192), (-74116, -239_156, -8192)]),
];
const COUNTDOWN_START: i32 = 5;
const COUNTDOWN_FIRST_MS: u64 = 3000;
const COUNTDOWN_TELEPORT_MS: u64 = 20_000;
const DUEL_STEP_MS: u64 = 1000;
const DUEL_END_DELAY_MS: u64 = 5000;
const DUEL_START_MUSIC: &str = "B04_S01";
const TEAM_BLUE: u8 = 1;
const TEAM_RED: u8 = 2;
const TEAM_NONE: u8 = 0;
const DUEL_REQUEST_RANGE: f64 = 250.0;
const DUEL_MAX_SEPARATION: f64 = 1600.0;

#[derive(Debug, Clone)]
pub struct Duel {
    pub id: u32,
    pub player_a: i32,
    pub player_b: i32,
    pub countdown: i32,
    pub ends_at_tick: u64,
    pub surrender: u8,
    /// HP, MP and CP of a 1v1, `[a, b]`, restored when it ends.
    pub snapshot: [(f64, f64, f64); 2],
    pub party: bool,
    pub team_a: Vec<i32>,
    pub team_b: Vec<i32>,
    pub member_snapshot: Vec<(i32, (f64, f64, f64), (i32, i32, i32))>,
    pub instance_id: i32,
    pub defeated: Vec<i32>,
    pub winner_team: u8,
    pub interrupted: bool,
    /// The duel panel is sent only when CP or HP moved, so an MP-only change
    /// sends nothing. A `RefCell` because the send runs from `&World` status
    /// paths.
    pub panel_sent: std::cell::RefCell<Vec<(i32, (i32, i32))>>,
    pub finished: Option<DuelResult>,
}

impl Duel {
    fn everyone(&self) -> Vec<i32> {
        if self.party {
            self.team_a.iter().chain(&self.team_b).copied().collect()
        } else {
            vec![self.player_a, self.player_b]
        }
    }

    fn team_of(&self, oid: i32) -> u8 {
        if self.team_a.contains(&oid) {
            1
        } else if self.team_b.contains(&oid) {
            2
        } else {
            0
        }
    }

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

    fn out_of_the_fight(&self, oid: i32) -> bool {
        let side = self.side_of(oid);
        if self.defeated.contains(&oid) || (self.winner_team != 0 && side == self.winner_team) {
            return true;
        }
        self.party && self.surrender != 0 && side != 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DuelResult {
    Win {
        winner: i32,
        loser: i32,
    },
    /// Vitals are not restored.
    Canceled,
    /// A tie, with vitals restored.
    Timeout,
}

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
    if in_pvp_or_peace_zone(world, oid)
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

fn live_duel_id(world: &World, oid: i32) -> Option<u32> {
    let id = world.objects.get_component::<DuelRef>(&oid)?.0;
    world
        .duels
        .get(&id)
        .is_some_and(|d| d.countdown <= 0)
        .then_some(id)
}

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

pub(crate) fn are_dueling(world: &World, a: i32, b: i32) -> bool {
    world.comp_shared::<DuelRef>(a, b)
}

pub(crate) fn handle_request_duel_start(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::game_loop::character::requests;
    let Some((name, party_duel)) = network::client_packets::combat::read_duel_start(body) else {
        return;
    };
    let Some(challenger) = world.player_oid(client_id) else {
        return;
    };
    if let Some(fpc) = crate::game_loop::npc::fake_player::talkable_name(world, &name) {
        use crate::game_loop::npc::fake_player;
        let text = [SmParam::Text(fpc.clone())];
        if in_pvp_or_peace_zone(world, challenger)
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

pub(crate) fn handle_request_duel_answer(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::game_loop::character::requests;
    let Some((party_duel, response)) = network::client_packets::combat::read_duel_answer(body)
    else {
        return;
    };
    let Some(responder) = world.player_oid(client_id) else {
        return;
    };
    // The kind is taken from the pending request, not from the answer, or a
    // challenge to one player could be accepted as a party duel.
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
    let flagged = everyone.iter().any(|&m| flag_of(world, m) != 0);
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

fn party_members_of(world: &World, oid: i32) -> Vec<i32> {
    crate::game_loop::party::party_members(world, oid).unwrap_or_default()
}

pub(crate) fn handle_request_duel_surrender(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(duel_id) = live_duel_id(world, oid) else {
        return;
    };
    let Some(duel) = world.duels.get(&duel_id) else {
        return;
    };
    if duel.surrender != 0 {
        return;
    }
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
            panel_sent: RefCell::default(),
            finished: None,
        },
    );
    if party {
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
    let members = world.duels.get(&duel_id).map_or_default(Duel::everyone);
    if count > 0 {
        for oid in members {
            helpers::send_sm_to_player(
                world,
                oid,
                sm_ids::THE_DUEL_WILL_BEGIN_IN_S1_SEC,
                &[SmParam::Long(i64::from(count))],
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

fn teleport_party_duel(world: &mut World, duel_id: u32) {
    let Some(duel) = world.duels.get(&duel_id) else {
        return;
    };
    let (team_a, team_b) = (duel.team_a.clone(), duel.team_b.clone());
    let template = *world.pick(&DUEL_ARENAS);
    let instance_id = instances::create_from_template(world, template)
        .unwrap_or_else(|| world.instances.create(0));
    if let Some(d) = world.duels.get_mut(&duel_id) {
        d.instance_id = instance_id;
    }
    // Team A takes a spawn from the first half, team B from the second.
    let Some(&(_, spawns)) = DUEL_SPAWNS.iter().find(|(t, _)| *t == template) else {
        return;
    };
    let half = spawns.len() / 2;
    let spawn_a = spawns[world.roll_index(half)];
    let spawn_b = spawns[half + world.roll_index(spawns.len() - half)];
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

fn set_duel_team(world: &mut World, oid: i32, team: u8) {
    let Some(p) = world.objects.get_component_mut::<Player>(&oid) else {
        return;
    };
    p.team = team;
    crate::game_loop::servitor::broadcast_team_to_summons(world, oid);
}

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
        for (viewer, shown) in [(a, b), (b, a)] {
            helpers::send_any_to_player(world, viewer, duel_user_info(world, shown));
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

fn stop_fighting(world: &mut World, duel_id: u32) {
    let Some(duel) = world.duels.get(&duel_id) else {
        return;
    };
    for oid in duel.everyone() {
        crate::game_loop::skills::cast::abort_cast(world, oid);
        crate::game_loop::combat::set_player_idle_intention(world, oid);
        if let Some(cid) = helpers::client_for_player(world, oid) {
            crate::game_loop::combat::target::set_target(world, cid, oid, None);
            helpers::send_action_failed(world, cid);
        }
        for summon in crate::game_loop::servitor::summons_of(world, oid) {
            crate::game_loop::skills::cast::abort_cast(world, summon);
            crate::game_loop::combat::attack::abort_attack(world, summon);
            crate::game_loop::servitor::drop_orders(world, summon);
        }
    }
}

/// Party duels never check `PvP` flags.
fn duelist_in_pvp(world: &World, duel: &Duel) -> bool {
    const ENGAGED_IN_PVP: &str = "The duel was canceled because a duelist engaged in PvP combat.";
    let flagged = flag_of(world, duel.player_a) != 0 || flag_of(world, duel.player_b) != 0;
    if flagged {
        helpers::send_text(world, duel.player_a, ENGAGED_IN_PVP);
        helpers::send_text(world, duel.player_b, ENGAGED_IN_PVP);
    }
    flagged
}

fn in_forbidden_zone(world: &World, oid: i32) -> bool {
    in_pvp_or_peace_zone(world, oid) || crate::game_loop::space::zones::in_no_pvp(world, oid)
}

fn in_pvp_or_peace_zone(world: &World, oid: i32) -> bool {
    use crate::game_loop::space::zones::has_zone_flag;
    crate::game_loop::combat::pvp::inside_pvp_zone(world, oid)
        || has_zone_flag(world, oid, data::zone_data::ZoneKind::Peace)
}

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

pub(crate) fn handle_end(world: &mut World, duel_id: u32) {
    if let Some(result) = world.duels.get(&duel_id).and_then(|d| d.finished) {
        end_duel(world, duel_id, result);
    }
}

/// A cancelled party duel still returns everyone and closes the arena. A
/// decided one has already lost its arena in `handle_tick`.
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
        if duel.defeated.contains(&oid) {
            world
                .objects
                .remove_component::<data::model::components::combat::SkillsDisabled>(&oid);
        }
    }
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

/// A duel never kills: a lethal blow from anyone on a duellist of a live duel
/// leaves 1 HP and reports the defeat. Returns true when the blow was capped.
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
    world
        .objects
        .add_components(&target, data::model::components::combat::SkillsDisabled);
    on_player_defeat(world, duel_id, target);
    true
}

pub(crate) fn knocked_out(world: &World, oid: i32) -> bool {
    let Some(duel_id) = live_duel_id(world, oid) else {
        return false;
    };
    world
        .duels
        .get(&duel_id)
        .is_some_and(|d| d.defeated.contains(&oid))
}

/// A party duel is won only when no member of the victim's team is still
/// fighting.
fn on_player_defeat(world: &mut World, duel_id: u32, target: i32) {
    let Some(d) = world.duels.get_mut(&duel_id) else {
        return;
    };
    if !d.defeated.contains(&target) {
        d.defeated.push(target);
    }
    let victim_side = d.side_of(target);
    let other_side = if victim_side == 1 { 2 } else { 1 };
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

fn panel_changed(world: &World, duel: &Duel, oid: i32) -> bool {
    let cp = world
        .objects
        .get_component::<PlayerVitals>(&oid)
        .map_or(0, |pv| pv.cur_cp.to_i32());
    let hp = world
        .objects
        .get_component::<Vitals>(&oid)
        .map_or(0, |v| v.cur_hp.to_i32());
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
        v.cur_hp.to_i32(),
        v.max_hp,
        v.cur_mp.to_i32(),
        v.max_mp,
        pv.cur_cp.to_i32(),
        pv.max_cp,
        p.level,
    ))
}

fn distance(world: &World, a: i32, b: i32) -> f64 {
    positions_of(world, a, b).map_or(f64::MAX, |(from, to)| from.distance_2d(&to))
}

/// Each value is clamped to the current maximum: a buff may have expired since
/// the snapshot.
fn restore_condition(world: &mut World, oid: i32, (hp, mp, cp): (f64, f64, f64)) {
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&oid) {
        v.dead = false;
        v.cur_hp = hp.min(f64::from(v.max_hp));
        v.cur_mp = mp.min(f64::from(v.max_mp));
    }
    if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&oid) {
        pv.cur_cp = cp.min(f64::from(pv.max_cp));
    }
}
