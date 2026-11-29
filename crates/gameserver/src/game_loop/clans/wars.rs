use super::MS_PER_TICK;
use super::academy;
use super::add_clan_reputation;
use super::broadcast_clan_status;
use super::broadcast_to_clan;
use super::by_name;
use super::clan_membership;
use super::clan_name_or_empty;
use super::online_members;
use crate::db::DbCommand;
use crate::game_loop::clans;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::helpers::send_sm_to_player as send_sm_with;
use crate::game_loop::helpers::send_to_client;
use crate::model::Player;
use crate::model::clan::{CL_PLEDGE_WAR, ClanWar, ClanWarState, WAR_TIMEOUT_MS};
use crate::network::server_packets;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::world::World;
use commons::network::PacketReader;
use commons::util::now_millis;

/// The war between two clans, either direction (Java `Clan.getWarWith`).
pub(crate) fn war_between(world: &World, a: i32, b: i32) -> Option<&ClanWar> {
    world.clan_wars.iter().find(|w| {
        (w.attacker_id == a && w.attacked_id == b) || (w.attacker_id == b && w.attacked_id == a)
    })
}

fn war_between_mut(world: &mut World, a: i32, b: i32) -> Option<&mut ClanWar> {
    world.clan_wars.iter_mut().find(|w| {
        (w.attacker_id == a && w.attacked_id == b) || (w.attacker_id == b && w.attacked_id == a)
    })
}

/// Whether a **mutual** war runs between the two clans — the state that makes
/// kills lawful (`checkIfPvP`) and both sides freely attackable.
pub(crate) fn mutual_war_between(world: &World, a: i32, b: i32) -> bool {
    a != 0 && b != 0 && war_between(world, a, b).is_some_and(|w| w.state == ClanWarState::Mutual)
}

/// Java `Player.atWarWith` (any war, whatever state) — quarters the death-XP
/// penalty when the killer is a war enemy.
pub(crate) fn at_war_between(world: &World, a: i32, b: i32) -> bool {
    a != 0 && b != 0 && war_between(world, a, b).is_some()
}

/// Java `Clan.isAtWar` — the dissolve gate.
pub(crate) fn clan_is_at_war(world: &World, clan_id: i32) -> bool {
    world.clan_wars.iter().any(|w| w.involves(clan_id))
}

fn store_war(world: &World, war: &ClanWar) {
    let _ = world.db.send(DbCommand::SaveClanWar {
        attacker: war.attacker_id,
        attacked: war.attacked_id,
        attacker_kills: war.attacker_kills,
        attacked_kills: war.attacked_kills,
        winner: war.winner_id,
        start_time: war.start_time,
        end_time: war.end_time,
        state: war.state.id(),
    });
}

/// Java `RelationChanged`'s war bits, from `Player.getRelation(target)`:
/// the subject's clan at war with the viewer's — one sword for a pending
/// declaration *by the subject's side*, both swords for MUTUAL. Essence's
/// MUTUAL value already holds the single-sword bit.
pub(crate) fn war_relation_bits(world: &World, subject_oid: i32, viewer_oid: i32) -> i32 {
    const RELATION_DECLARED_WAR: i32 = 0x2000; // single sword
    const RELATION_MUTUAL_WAR: i32 = 0x6000; // double swords
    let subject_clan = clan_of_or_zero(world, subject_oid);
    let viewer_clan = clan_of_or_zero(world, viewer_oid);
    if subject_clan == 0 || viewer_clan == 0 || subject_clan == viewer_clan {
        return 0;
    }
    let Some(war) = war_between(world, subject_clan, viewer_clan) else {
        return 0;
    };
    match war.state {
        ClanWarState::Declaration | ClanWarState::BloodDeclaration => {
            if war.attacker_id != viewer_clan {
                RELATION_DECLARED_WAR
            } else {
                0
            }
        }
        ClanWarState::Mutual => RELATION_MUTUAL_WAR,
        _ => 0,
    }
}

/// `broadcastUserInfo(UserInfoType.CLAN)` to every online member of both war
/// sides + the per-viewer relation refresh (the war swords ride
/// `RelationChanged`).
fn broadcast_war_status(world: &mut World, clan_a: i32, clan_b: i32) {
    for clan_id in [clan_a, clan_b] {
        for oid in online_members(world, clan_id) {
            crate::game_loop::character::player_info::broadcast_user_info(world, oid);
            crate::game_loop::combat::pvp::broadcast_siege_relation(world, oid);
        }
    }
}

/// The war tab rows for one clan's `PledgeReceiveWarList`.
fn war_list_rows(world: &World, clan_id: i32) -> Vec<(String, i32, i32, i32, i32)> {
    world
        .clan_wars
        .iter()
        .filter(|w| w.involves(clan_id))
        .filter_map(|w| {
            let other = world.clans.get(&w.opposing(clan_id))?;
            Some((
                other.name.clone(),
                w.state_for(clan_id) as i32,
                w.remaining_time(),
                w.kill_difference(clan_id),
                w.kill_to_start(),
            ))
        })
        .collect()
}

pub(crate) fn send_war_list(world: &World, client_id: u32, clan_id: i32, tab: i32) {
    send_to_client(
        world,
        client_id,
        server_packets::pledge_receive_war_list(tab, &war_list_rows(world, clan_id)),
    );
}

/// `RequestPledgeWarList` (ex 0x17).
pub(crate) fn handle_request_pledge_war_list(world: &World, client_id: u32, ex_body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = PacketReader::new(ex_body);
    let _unk = r.read_i32();
    let tab = r.read_i32().unwrap_or(0);
    let Some((clan_id, _, _)) = clan_membership(world, player) else {
        return;
    };
    send_war_list(world, client_id, clan_id, tab);
}

/// `RequestStartPledgeWar` (0x03): declare war by clan name — the full Java
/// guard chain, the redeclare-makes-mutual branch, then a fresh
/// BLOOD_DECLARATION war with the 7-day answer window.
pub(crate) fn handle_request_start_pledge_war(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(name) = PacketReader::new(body).read_string() else {
        return;
    };
    let Some((clan_id, privs, _)) = clan_membership(world, player) else {
        return;
    };
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    if clan.level < 3 || clan.members.len() < world.cfg.character.clan_members_for_war {
        send_sm_with(
            world,
            player,
            sm_ids::CLAN_WAR_NEEDS_LEVEL_3_AND_15_MEMBERS,
            &[],
        );
        return;
    }
    if !clan.has_privilege(player, privs, CL_PLEDGE_WAR) {
        send_sm_with(
            world,
            player,
            sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
            &[],
        );
        return;
    }
    if world
        .clan_wars
        .iter()
        .filter(|w| w.involves(clan_id))
        .count()
        >= 30
    {
        send_sm_with(
            world,
            player,
            sm_ids::CANNOT_DECLARE_WAR_ON_MORE_THAN_30_CLANS,
            &[],
        );
        return;
    }
    let Some(target) = by_name(world, &name) else {
        send_sm_with(world, player, sm_ids::CLAN_WAR_TARGET_DOES_NOT_EXIST, &[]);
        return;
    };
    let target_id = target.id;
    if target_id == clan_id {
        send_sm_with(
            world,
            player,
            sm_ids::FOOL_YOU_CANNOT_DECLARE_WAR_AGAINST_YOUR_OWN_CLAN,
            &[],
        );
        return;
    }
    let same_ally = {
        let a = world.clans.get(&clan_id).map(|c| c.ally_id).unwrap_or(0);
        a != 0 && a == target.ally_id
    };
    if same_ally {
        send_sm_with(
            world,
            player,
            sm_ids::CANNOT_DECLARE_WAR_ON_ALLIED_CLAN,
            &[],
        );
        return;
    }
    if target.level < 3 || target.members.len() < world.cfg.character.clan_members_for_war {
        send_sm_with(
            world,
            player,
            sm_ids::CLAN_WAR_NEEDS_LEVEL_3_AND_15_MEMBERS,
            &[],
        );
        return;
    }
    if target.dissolving_expiry_time > now_millis() {
        send_sm_with(
            world,
            player,
            sm_ids::CANNOT_DECLARE_WAR_ON_DISSOLVING_CLAN,
            &[],
        );
        return;
    }
    let target_name = target.name.clone();

    if let Some(war) = war_between(world, clan_id, target_id) {
        if war.state_for(clan_id) == ClanWarState::Win {
            send_sm_with(
                world,
                player,
                sm_ids::CANNOT_DECLARE_WAR_21_DAYS_AFTER_DEFEAT_WITH_S1,
                &[SmParam::Text(target_name)],
            );
            return;
        }
        if war.state == ClanWarState::Mutual {
            crate::game_loop::helpers::send_message_to_player(
                world,
                player,
                &format!("You have already been at war with {target_name}."),
            );
            return;
        }
        if war.state == ClanWarState::BloodDeclaration {
            // Java passes the declared-on clan as `attacker`.
            mutual_clan_war_accepted(world, target_id, clan_id);
            let war = war_between(world, clan_id, target_id)
                .expect("checked above")
                .clone();
            store_war(world, &war);
            broadcast_war_status(world, clan_id, target_id);
            send_war_list(world, client_id, clan_id, 0);
            return;
        }
    }

    declare_war(world, clan_id, target_id);
    broadcast_war_status(world, clan_id, target_id);
    send_war_list(world, client_id, clan_id, 0);
}

/// `new ClanWar(attacker, attacked)` + `ClanTable.storeClanWars`: a fresh
/// BLOOD_DECLARATION with the 7-day answer window, announced to both clans.
/// It replaces any war the pair still has (`addWar` is a map put).
pub(crate) fn declare_war(world: &mut World, clan_id: i32, target_id: i32) {
    world
        .clan_wars
        .retain(|w| !(w.involves(clan_id) && w.involves(target_id)));
    let war = ClanWar::new(
        clan_id,
        target_id,
        ClanWarState::BloodDeclaration,
        now_millis(),
    );
    store_war(world, &war);
    let timeout_ticks = (WAR_TIMEOUT_MS / MS_PER_TICK) as u64;
    world.scheduler.schedule(
        world.tick + timeout_ticks,
        crate::scheduler::ScheduledTask::ClanWarTimeout {
            attacker: clan_id,
            attacked: target_id,
        },
    );
    world.clan_wars.push(war);
    let clan_name = clan_name_or_empty(world, clan_id);
    let target_name = clan_name_or_empty(world, target_id);
    let declared = server_packets::system_message_with(
        sm_ids::YOU_HAVE_DECLARED_A_CLAN_WAR_WITH_S1,
        &[SmParam::Text(target_name)],
    );
    broadcast_to_clan(world, clan_id, &declared);
    let warned = server_packets::system_message_with(
        sm_ids::S1_HAS_DECLARED_A_CLAN_WAR_KILL_5_TO_START,
        &[SmParam::Text(clan_name)],
    );
    broadcast_to_clan(world, target_id, &warned);
}

/// `ClanWar.mutualClanWarAccepted(attacker, attacked)`: the side named
/// `attacker` counts as having declared; once both sides have, the war goes
/// MUTUAL and each clan hears the other's name (the pending timeout no-ops on
/// the state change).
pub(crate) fn mutual_clan_war_accepted(world: &mut World, attacker: i32, attacked: i32) {
    let Some(w) = war_between_mut(world, attacker, attacked) else {
        return;
    };
    if attacker == w.attacker_id {
        w.attacker_declared = true;
    } else if attacker == w.attacked_id {
        w.attacked_declared = true;
    }
    if !(w.attacker_declared && w.attacked_declared) {
        return;
    }
    w.state = ClanWarState::Mutual;
    let attacker_name = clan_name_or_empty(world, attacker);
    let attacked_name = clan_name_or_empty(world, attacked);
    let started = |name| {
        server_packets::system_message_with(
            sm_ids::CLAN_WAR_STARTED_WITH_CLAN_S1,
            &[SmParam::Text(name)],
        )
    };
    broadcast_to_clan(world, attacked, &started(attacker_name));
    broadcast_to_clan(world, attacker, &started(attacked_name));
}

/// `RequestStopPledgeWar` (0x05): a mutual cease-fire — costs 500 reputation,
/// blocked while any clan member is in combat.
pub(crate) fn handle_request_stop_pledge_war(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(name) = PacketReader::new(body).read_string() else {
        return;
    };
    let Some((clan_id, privs, _)) = clan_membership(world, player) else {
        return;
    };
    let Some(target) = by_name(world, &name) else {
        crate::game_loop::helpers::send_message_to_player(world, player, "No such clan.");
        return;
    };
    let target_id = target.id;
    if war_between(world, clan_id, target_id).is_none() {
        crate::game_loop::helpers::send_message_to_player(
            world,
            player,
            "You aren't at war with this clan.",
        );
        return;
    }
    let has_priv = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.has_privilege(player, privs, CL_PLEDGE_WAR));
    if !has_priv {
        send_sm_with(
            world,
            player,
            sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
            &[],
        );
        return;
    }
    if world
        .clans
        .get(&clan_id)
        .map(|c| c.reputation_score)
        .unwrap_or(0)
        <= 500
    {
        send_sm_with(world, player, sm_ids::THE_CLAN_REPUTATION_IS_TOO_LOW, &[]);
        return;
    }
    let member_in_combat = online_members(world, clan_id)
        .iter()
        .any(|&oid| crate::game_loop::combat::has_attack_stance(world, oid));
    if member_in_combat {
        send_sm_with(
            world,
            player,
            sm_ids::CEASE_FIRE_CANNOT_BE_CALLED_WHILE_MEMBERS_IN_BATTLE,
            &[],
        );
        return;
    }

    add_clan_reputation(world, clan_id, -500);
    let lost = crate::network::enter_world::system_message(
        sm_ids::YOUR_CLAN_LOST_500_REPUTATION_FOR_WITHDRAWING_FROM_THE_WAR,
    );
    broadcast_to_clan(world, clan_id, &lost);
    delete_clan_wars(world, clan_id, target_id);
    broadcast_war_status(world, clan_id, target_id);
}

/// `RequestSurrenderPledgeWar` (0x07) → `ClanWar.cancel`: declare defeat in a
/// mutual war — 500 reputation, the other side wins, the war ends and is torn
/// down moments later.
pub(crate) fn handle_request_surrender_pledge_war(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(name) = PacketReader::new(body).read_string() else {
        return;
    };
    let Some((clan_id, privs)) = clans::clan_and_privs(world, player) else {
        return;
    };
    let player_name = player_name_or_empty(world, player);
    if clan_id == 0 {
        return;
    }
    let member_in_combat = online_members(world, clan_id)
        .iter()
        .any(|&oid| crate::game_loop::combat::has_attack_stance(world, oid));
    if member_in_combat {
        send_sm_with(
            world,
            player,
            sm_ids::CEASE_FIRE_CANNOT_BE_CALLED_WHILE_MEMBERS_IN_BATTLE,
            &[],
        );
        return;
    }
    let Some(target) = by_name(world, &name) else {
        crate::game_loop::helpers::send_message_to_player(world, player, "No such clan.");
        return;
    };
    let target_id = target.id;
    let target_name = target.name.clone();
    let has_priv = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.has_privilege(player, privs, CL_PLEDGE_WAR));
    if !has_priv {
        send_sm_with(
            world,
            player,
            sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_DO_THAT,
            &[],
        );
        return;
    }
    let Some(war) = war_between(world, clan_id, target_id) else {
        send_sm_with(
            world,
            player,
            sm_ids::YOU_HAVE_NOT_DECLARED_A_CLAN_WAR_AGAINST_THE_CLAN_S1,
            &[SmParam::Text(target_name.clone())],
        );
        return;
    };
    if war.state == ClanWarState::BloodDeclaration {
        send_sm_with(
            world,
            player,
            sm_ids::CANNOT_DECLARE_DEFEAT_BEFORE_7_DAYS_WITH_CLAN_S1,
            &[SmParam::Text(target_name.clone())],
        );
        return;
    }

    // `ClanWar.cancel(player, cancelor)`.
    add_clan_reputation(world, clan_id, -500);
    let clan_name = clan_name_or_empty(world, clan_id);
    send_to_client(
        world,
        client_id,
        server_packets::surrender_pledge_war(&clan_name, &player_name),
    );
    let lost = server_packets::system_message_with(
        sm_ids::THE_WAR_ENDED_BY_YOUR_DEFEAT_DECLARATION_WITH_THE_S1_CLAN,
        &[SmParam::Text(target_name)],
    );
    broadcast_to_clan(world, clan_id, &lost);
    let won = server_packets::system_message_with(
        sm_ids::THE_WAR_ENDED_BY_THE_S1_CLAN_S_DEFEAT_DECLARATION,
        &[SmParam::Text(clan_name)],
    );
    broadcast_to_clan(world, target_id, &won);
    if let Some(w) = war_between_mut(world, clan_id, target_id) {
        w.winner_id = target_id;
        w.end_time = now_millis();
    }
    let war = war_between(world, clan_id, target_id)
        .expect("just updated")
        .clone();
    store_war(world, &war);
    // Java tears the ended war down 5 s later (the 21-day retention constant is
    // dead code in the live path).
    world.scheduler.schedule(
        world.tick + 50,
        crate::scheduler::ScheduledTask::ClanWarDelete {
            clan1: clan_id,
            clan2: target_id,
        },
    );
    broadcast_war_status(world, clan_id, target_id);
}

/// `ClanTable.deleteClanWars` — drop the war from memory + DB and reset both
/// clans' windows.
pub(crate) fn delete_clan_wars(world: &mut World, clan1: i32, clan2: i32) {
    world.clan_wars.retain(|w| {
        !((w.attacker_id == clan1 && w.attacked_id == clan2)
            || (w.attacker_id == clan2 && w.attacked_id == clan1))
    });
    let _ = world.db.send(DbCommand::DeleteClanWar { clan1, clan2 });
    broadcast_clan_status(world, clan1);
    broadcast_clan_status(world, clan2);
}

/// `ClanWar.clanWarTimeout` — 7 days of BLOOD_DECLARATION without an answer:
/// the war goes TIE and is torn down. A war gone MUTUAL in the meantime makes
/// this a no-op (Java cancels the task; the state check is our seq).
pub(crate) fn handle_clan_war_timeout(world: &mut World, attacker: i32, attacked: i32) {
    let Some(war) = war_between(world, attacker, attacked) else {
        return;
    };
    if war.state != ClanWarState::BloodDeclaration && war.state != ClanWarState::Declaration {
        return;
    }
    let attacker_name = clan_name_or_empty(world, attacker);
    let attacked_name = clan_name_or_empty(world, attacked);
    let cancelled = server_packets::system_message_with(
        sm_ids::A_CLAN_WAR_DECLARED_BY_CLAN_S1_WAS_CANCELLED,
        &[SmParam::Text(attacker_name)],
    );
    broadcast_to_clan(world, attacked, &cancelled);
    let no_fight_back = server_packets::system_message_with(
        sm_ids::BECAUSE_CLAN_S1_DID_NOT_FIGHT_BACK_THE_WAR_WAS_CANCELLED,
        &[SmParam::Text(attacked_name)],
    );
    broadcast_to_clan(world, attacker, &no_fight_back);
    if let Some(w) = war_between_mut(world, attacker, attacked) {
        w.state = ClanWarState::Tie;
        w.end_time = now_millis();
    }
    let war = war_between(world, attacker, attacked)
        .expect("just updated")
        .clone();
    store_war(world, &war);
    world.scheduler.schedule(
        world.tick + 50,
        crate::scheduler::ScheduledTask::ClanWarDelete {
            clan1: attacker,
            clan2: attacked,
        },
    );
    broadcast_war_status(world, attacker, attacked);
}

/// Boot re-arm (Java `ClanWar`'s restore constructor): pending declarations
/// get their remaining answer window; already-ended wars are torn down
/// shortly after boot (the live Java path's behavior).
pub(crate) fn rearm_clan_wars_at_boot(world: &mut World) {
    let now = now_millis();
    let wars: Vec<(i32, i32, i64, ClanWarState)> = world
        .clan_wars
        .iter()
        .map(|w| (w.attacker_id, w.attacked_id, w.start_time, w.state))
        .collect();
    for (attacker, attacked, start, state) in wars {
        let ended = world
            .clan_wars
            .iter()
            .find(|w| w.attacker_id == attacker && w.attacked_id == attacked)
            .is_some_and(|w| w.end_time > 0);
        if ended {
            world.scheduler.schedule(
                world.tick + 100,
                crate::scheduler::ScheduledTask::ClanWarDelete {
                    clan1: attacker,
                    clan2: attacked,
                },
            );
        } else if matches!(
            state,
            ClanWarState::BloodDeclaration | ClanWarState::Declaration
        ) {
            let remaining_ticks = (((start + WAR_TIMEOUT_MS) - now).max(0) / MS_PER_TICK) as u64;
            world.scheduler.schedule(
                world.tick + remaining_ticks,
                crate::scheduler::ScheduledTask::ClanWarTimeout { attacker, attacked },
            );
        }
    }
}

/// Java `ClanWar.onKill` — a war-relevant player kill. The caller (the death
/// pipeline) has already checked: killer and victim are players outside
/// PVP/siege zones, both clanned. Academy members on **either** side are
/// exempt, as in Java — a clan cannot farm war points off its own trainees.
/// (Java also runs an AntiFeed check, unported.)
pub(crate) fn clan_war_on_kill(world: &mut World, killer_oid: i32, victim_oid: i32) {
    let (killer_clan, killer_name) = match world.objects.get_component::<Player>(&killer_oid) {
        Some(p) => (p.clan_id, p.name.clone()),
        None => return,
    };
    let (victim_clan, victim_name, victim_level, victim_rep) =
        match world.objects.get_component::<Player>(&victim_oid) {
            Some(p) => (p.clan_id, p.name.clone(), p.level, p.reputation),
            None => return,
        };
    if killer_clan == 0 || victim_clan == 0 {
        return;
    }
    // Java `Player.doDie`: `!isAcademyMember() && !pk.isAcademyMember()`.
    if academy::is_academy_member(world, killer_oid)
        || academy::is_academy_member(world, victim_oid)
    {
        return;
    }
    let Some(war) = war_between(world, killer_clan, victim_clan) else {
        return;
    };
    let (state, attacker_id) = (war.state, war.attacker_id);

    if victim_level > 4 && state == ClanWarState::Mutual {
        // Mutual war: `ReputationScorePerKill` moves from the victim's clan to
        // the killer's — but only while the victim clan has any to lose.
        let per_kill = world.cfg.feature.reputation_score_per_kill;
        if world
            .clans
            .get(&victim_clan)
            .map(|c| c.reputation_score)
            .unwrap_or(0)
            > 0
        {
            add_clan_reputation(world, victim_clan, -per_kill);
            add_clan_reputation(world, killer_clan, per_kill);
        }
        if world.cfg.feature.clan_war_kill_message {
            // Essence's kill log in place of the two messages, with the PvP
            // streaks it shows.
            use crate::model::components::player::{PVP_STREAK, PlayerVariables};
            if let Some(v) = world
                .objects
                .get_component_mut::<PlayerVariables>(&victim_oid)
            {
                v.remove(PVP_STREAK);
            }
            if let Some(v) = world
                .objects
                .get_component_mut::<PlayerVariables>(&killer_oid)
            {
                let streak = v.get_int(PVP_STREAK, 0);
                v.set(PVP_STREAK, streak + 1);
            }
            let line = |world: &World, oid: i32| {
                let p = world.objects.get_component::<Player>(&oid);
                server_packets::EnemyKillLogLine {
                    name: p.map(|p| p.name.clone()).unwrap_or_default(),
                    class_id: p.map_or(0, |p| p.class_id),
                    race: p.map_or(0, |p| p.race),
                    sex: p.map_or(0, |p| i32::from(p.is_female)),
                    kills: world
                        .objects
                        .get_component::<PlayerVariables>(&oid)
                        .map_or(0, |v| v.get_int(PVP_STREAK, 0)),
                }
            };
            let (killer, victim) = (line(world, killer_oid), line(world, victim_oid));
            broadcast_to_clan(
                world,
                killer_clan,
                &server_packets::ex_enemy_kill_log(true, &killer, &victim),
            );
            broadcast_to_clan(
                world,
                victim_clan,
                &server_packets::ex_enemy_kill_log(false, &killer, &victim),
            );
        } else {
            // Essence tells every online member, the killer and the victim
            // included; Salvation left them out.
            let killer_clan_name = clan_name_or_empty(world, killer_clan);
            let victim_clan_name = clan_name_or_empty(world, victim_clan);
            let down = server_packets::system_message_with(
                sm_ids::C1_IS_KILLED_BY_A_MEMBER_OF_THE_S2_CLAN_CLAN_REPUTATION_POINTS_1,
                &[
                    SmParam::PlayerName(victim_name),
                    SmParam::Text(killer_clan_name),
                ],
            );
            broadcast_to_clan(world, victim_clan, &down);
            let up = server_packets::system_message_with(
                sm_ids::A_MEMBER_OF_THE_S1_CLAN_IS_KILLED_BY_C2_CLAN_REPUTATION_POINTS_1,
                &[
                    SmParam::Text(victim_clan_name),
                    SmParam::PlayerName(killer_name),
                ],
            );
            broadcast_to_clan(world, killer_clan, &up);
        }
        if let Some(w) = war_between_mut(world, killer_clan, victim_clan) {
            if killer_clan == attacker_id {
                w.attacker_kills += 1;
            } else {
                w.attacked_kills += 1;
            }
        }
    } else if state == ClanWarState::BloodDeclaration
        && victim_clan == attacker_id
        && victim_rep >= 0
    {
        // The attacked side kills a declarer: 5 such kills force the war MUTUAL.
        let kill_count = {
            let w = war_between_mut(world, killer_clan, victim_clan).expect("checked above");
            w.attacked_kills += 1;
            w.attacked_kills
        };
        if kill_count >= 5 {
            if let Some(w) = war_between_mut(world, killer_clan, victim_clan) {
                w.state = ClanWarState::Mutual;
            }
            let killer_clan_name = clan_name_or_empty(world, killer_clan);
            let victim_clan_name = clan_name_or_empty(world, victim_clan);
            let started_k = server_packets::system_message_with(
                sm_ids::CLAN_WAR_STARTED_WITH_CLAN_S1,
                &[SmParam::Text(victim_clan_name)],
            );
            broadcast_to_clan(world, killer_clan, &started_k);
            let started_v = server_packets::system_message_with(
                sm_ids::CLAN_WAR_STARTED_WITH_CLAN_S1,
                &[SmParam::Text(killer_clan_name)],
            );
            broadcast_to_clan(world, victim_clan, &started_v);
            broadcast_war_status(world, killer_clan, victim_clan);
        } else {
            let victim_clan_name = clan_name_or_empty(world, victim_clan);
            let progress = server_packets::system_message_with(
                sm_ids::S1_MEMBER_KILLED_S2_MORE_KILLS_TO_START_WAR,
                &[
                    SmParam::Text(victim_clan_name),
                    SmParam::Int(5 - kill_count),
                ],
            );
            broadcast_to_clan(world, killer_clan, &progress);
        }
    } else {
        return;
    }
    let war = war_between(world, killer_clan, victim_clan)
        .expect("checked above")
        .clone();
    store_war(world, &war);
}

// --- G18 slice 5: alliances ------------------------------------------------

/// The `(String, int)` body the three replies share; Java ignores the
/// string except to log it in the surrender reply.
fn read_reply(body: &[u8]) -> Option<(String, i32)> {
    let mut r = PacketReader::new(body);
    Some((r.read_string()?, r.read_i32()?))
}

/// `RequestReplyStartPledgeWar` (0x04). Java acts on whatever the player's
/// active requester is, though no Essence path opens a war ask: a yes with
/// both clans set accepts a BLOOD_DECLARATION war of the requestor's clan
/// against the player's. With no such war Java's `getWarWith` is null and
/// `getState()` throws, so the request is not cleared.
pub(crate) fn handle_reply_start_pledge_war(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::game_loop::party::invite;
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some((_, answer)) = read_reply(body) else {
        return;
    };
    let Some(requestor) = invite::active_requester(world, player) else {
        return;
    };
    if answer == 1 {
        let attacked = clan_of_or_zero(world, player);
        let attacker = clan_of_or_zero(world, requestor);
        if attacked != 0 && attacker != 0 {
            let Some(state) = war_between(world, attacker, attacked).map(|w| w.state) else {
                return;
            };
            if state == ClanWarState::BloodDeclaration {
                mutual_clan_war_accepted(world, attacker, attacked);
                if let Some(w) = war_between(world, attacker, attacked).cloned() {
                    store_war(world, &w);
                }
            }
        }
    } else {
        crate::game_loop::helpers::send_sm_bare_to_player(
            world,
            requestor,
            sm_ids::THE_S1_CLAN_DID_NOT_RESPOND_WAR_PROCLAMATION_HAS_BEEN_REFUSED_2,
        );
    }
    invite::drop_active_request(world, player);
}

/// `RequestReplyStopPledgeWar` (0x06): a yes ends the war between the two
/// clans (`deleteClanWars`), a no tells the requestor it was denied.
pub(crate) fn handle_reply_stop_pledge_war(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::game_loop::party::invite;
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some((_, answer)) = read_reply(body) else {
        return;
    };
    let Some(requestor) = invite::active_requester(world, player) else {
        return;
    };
    if answer == 1 {
        let (a, b) = (
            clan_of_or_zero(world, requestor),
            clan_of_or_zero(world, player),
        );
        delete_clan_wars(world, a, b);
    } else {
        crate::game_loop::helpers::send_sm_bare_to_player(
            world,
            requestor,
            sm_ids::REQUEST_TO_END_WAR_HAS_BEEN_DENIED,
        );
    }
    invite::drop_active_request(world, player);
}

/// `RequestReplySurrenderPledgeWar` (0x08): a yes ends the war, a no is only
/// logged. Java then calls `player.onTransactionRequest(requestor)` rather
/// than clearing anything: the player becomes the requestor of a fresh
/// request of the same kind, which the requestor now has to answer.
pub(crate) fn handle_reply_surrender_pledge_war(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::game_loop::party::invite;
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some((name, answer)) = read_reply(body) else {
        return;
    };
    let Some(requestor) = invite::active_requester(world, player) else {
        return;
    };
    if answer == 1 {
        let (a, b) = (
            clan_of_or_zero(world, requestor),
            clan_of_or_zero(world, player),
        );
        delete_clan_wars(world, a, b);
    } else {
        tracing::info!(
            "RequestReplySurrenderPledgeWar: Missing implementation for answer: {answer} and name: {name}!"
        );
    }
    let kind = world
        .objects
        .get_component::<crate::model::components::social::PendingRequest>(&player)
        .map(|r| r.kind);
    match kind {
        Some(kind) => {
            invite::clear_linked_request(world, player);
            invite::install_request(
                world,
                player,
                requestor,
                kind,
                crate::game_loop::party::REQUEST_TIMEOUT_TICKS,
            );
        }
        // A trade request: `onTransactionRequest` makes the player the one
        // waiting on the requestor's answer.
        None => {
            world
                .objects
                .remove_component::<crate::model::components::commerce::PendingTrade>(&player);
            world.objects.add_components(
                &requestor,
                crate::model::components::commerce::PendingTrade { from: player },
            );
        }
    }
}
