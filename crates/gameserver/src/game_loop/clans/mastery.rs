//! Salvation clan mastery: the `ClanMasteryData` tree, development points,
//! and the five timed mastery skills (19538–19542). These are the pledge V2
//! packets `RequestExPledgeMasteryInfo`/`Set`/`Reset` (ex 0x144–0x146) and
//! `RequestExPledgeSkillInfo`/`Activate` (ex 0x147–0x148), plus the
//! `Clan` methods behind them.
//!
//! State lives in the clan's [`ClanVariables`](data::model::clan::ClanVariables)
//! under Java's keys:
//! - `CLAN_MASTERY_<id>` = "true";
//! - `CLAN_DEVELOPMENT_POINTS` = the used points;
//! - `CLAN_MASTERY_SKILL_TIME_<skill>` = the end time in ms.
//!
//! Java bugs fixed (plan F1–F5):
//! - `RequestExPledgeMasterySet` looks the node up first. Java checked the
//!   development points before it, so an unknown id got the points refusal.
//! - `RequestExPledgeSkillActivate` switches a running skill off before the
//!   price and prerequisite checks, and sends the updated skill info.
//! - A switch-off cancels the skill's removal timer, so the timer can't end
//!   a later activation early.
//! - A timed skill that expired while the server was down is removed at
//!   the first sweep after load.
//! - The "development points" refusal is spelled correctly.

use super::add_clan_reputation;
use super::add_clan_skill;
use super::remove_clan_skill;
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use commons::network::PacketReader;
use commons::util::now_millis;
use data::model::Player;
use data::model::clan::{CLAN_DEVELOPMENT_POINTS, CLAN_MASTERY, CLAN_MASTERY_SKILL_TIME, Clan};
use db::DbCommand;
use network::server_packets;

/// Java's 15-day mastery skill duration (`1296000000`).
const MASTERY_SKILL_DURATION_MS: i64 = 1_296_000_000;

/// The timed mastery skills, as Java's constructor and `removeAllMasteries`
/// list them.
const MASTERY_SKILLS: [i32; 5] = [19538, 19539, 19540, 19541, 19542];

/// `RequestExPledgeMasteryReset`'s fixed price.
const RESET_REPUTATION_COST: i32 = 10_000;

/// How often the removal timers are checked (1 s).
pub(crate) const SWEEP_PERIOD: u64 = 10;

/// `RequestExPledgeSkillInfo`/`Activate`'s switch: the mastery each timed
/// skill needs, and its reputation price. Unknown ids get `(0, 0)`.
fn mastery_skill_terms(skill_id: i32) -> (i32, i32) {
    match skill_id {
        19538 => (4, 40_000),
        19539 => (9, 30_000),
        19540 => (11, 50_000),
        19541 => (14, 30_000),
        19542 => (16, 50_000),
        _ => (0, 0),
    }
}

fn set_var(world: &mut World, clan_id: i32, var: String, val: String) {
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.variables.set(&var, val.clone());
    }
    let _ = world
        .db
        .send(DbCommand::SaveClanVariable { clan_id, var, val });
}

fn remove_var(world: &mut World, clan_id: i32, var: String) {
    let had = world
        .clans
        .get_mut(&clan_id)
        .is_some_and(|c| c.variables.remove(&var));
    if had {
        let _ = world
            .db
            .send(DbCommand::DeleteClanVariable { clan_id, var });
    }
}

/// Java `Clan.setDevelopmentPoints(count)`.
fn set_development_points(world: &mut World, clan_id: i32, count: i32) {
    set_var(
        world,
        clan_id,
        CLAN_DEVELOPMENT_POINTS.to_string(),
        count.to_string(),
    );
}

/// Java `Clan.addMasterySkill(id)`: stamp the 15-day end time, queue the
/// removal timer, and grant the skill at level 1.
fn add_mastery_skill(world: &mut World, clan_id: i32, skill_id: i32) {
    let end = now_millis() + MASTERY_SKILL_DURATION_MS;
    set_var(
        world,
        clan_id,
        format!("{CLAN_MASTERY_SKILL_TIME}{skill_id}"),
        end.to_string(),
    );
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.mastery_skill_tasks.push((skill_id, end));
    }
    if world.data.skill_data.get(skill_id, 1).is_some() {
        add_clan_skill(world, clan_id, skill_id, 1);
    }
}

/// Java `Clan.removeMasterySkill(id)`.
///
/// Fixed (F3): it also drops the skill's pending removal timers. Java left
/// them queued, so an old timer could end a later activation early.
fn remove_mastery_skill(world: &mut World, clan_id: i32, skill_id: i32) {
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.mastery_skill_tasks.retain(|&(id, _)| id != skill_id);
    }
    remove_var(
        world,
        clan_id,
        format!("{CLAN_MASTERY_SKILL_TIME}{skill_id}"),
    );
    remove_clan_skill(world, clan_id, skill_id);
}

/// Java `Clan.removeAllMasteries()`: every node's flag and skills, the
/// pending timers, then the five timed skills.
fn remove_all_masteries(world: &mut World, clan_id: i32) {
    let nodes: Vec<(i32, Vec<(i32, i32)>)> = world
        .data
        .clan_masteries
        .masteries()
        .map(|m| (m.id, m.skills.clone()))
        .collect();
    for (id, skills) in nodes {
        remove_var(world, clan_id, format!("{CLAN_MASTERY}{id}"));
        for (skill_id, _) in skills {
            remove_clan_skill(world, clan_id, skill_id);
        }
    }
    if let Some(c) = world.clans.get_mut(&clan_id) {
        c.mastery_skill_tasks.clear();
    }
    for skill_id in MASTERY_SKILLS {
        remove_mastery_skill(world, clan_id, skill_id);
    }
}

/// Java `Clan(int clanId)`'s tail, run once the clans are loaded: queue a
/// removal timer for each timed skill with time left.
pub(crate) fn restore_tasks(world: &mut World) {
    let now = now_millis();
    for clan in world.clans.values_mut() {
        clan.mastery_skill_tasks.clear();
        for skill_id in MASTERY_SKILLS {
            let end = clan
                .variables
                .get_long(&format!("{CLAN_MASTERY_SKILL_TIME}{skill_id}"));
            if end == 0 {
                continue;
            }
            // Fixed (F4): an end time already past is due now, so the first
            // sweep removes the skill. Java scheduled only the timers with
            // time left, and the expired skill stayed for good.
            clan.mastery_skill_tasks.push((skill_id, end.max(now)));
        }
    }
}

/// Fire every removal timer that is due.
pub(crate) fn sweep(world: &mut World) {
    let now = now_millis();
    let mut due = Vec::new();
    for clan in world.clans.values_mut() {
        if clan.mastery_skill_tasks.is_empty() {
            continue;
        }
        clan.mastery_skill_tasks.retain(|&(skill_id, at)| {
            if at <= now {
                due.push((clan.id, skill_id));
                false
            } else {
                true
            }
        });
    }
    for (clan_id, skill_id) in due {
        remove_mastery_skill(world, clan_id, skill_id);
    }
}

/// The sender and their clan id, or `None` when clanless (every handler's first
/// gate).
pub(super) fn sender_clan(world: &World, client_id: u32) -> Option<(i32, i32)> {
    let oid = world.player_oid(client_id)?;
    let clan_id = world.comp_opt::<Player>(oid)?.clan_id;
    world.clans.contains_key(&clan_id).then_some((oid, clan_id))
}

/// The clan the sender leads. A member who does not lead it is refused, a
/// clanless player gets nothing.
fn clan_led_by_sender(world: &World, client_id: u32) -> Option<&Clan> {
    let (oid, clan_id) = sender_clan(world, client_id)?;
    let clan = &world.clans[&clan_id];
    if oid != clan.leader_id {
        helpers::send_message(
            world,
            client_id,
            "You do not have enough privileges to take this action.",
        );
        return None;
    }
    Some(clan)
}

/// The clan the sender leads and the id (a mastery's or a skill's) the packet
/// names.
fn leader_request<'w>(world: &'w World, client_id: u32, body: &[u8]) -> Option<(&'w Clan, i32)> {
    let id = PacketReader::new(body).read_i32()?;
    Some((clan_led_by_sender(world, client_id)?, id))
}

fn mastery_info(world: &World, clan: &Clan) -> Vec<u8> {
    server_packets::ex_pledge_mastery_info(clan, &world.data.clan_masteries)
}

fn send_mastery_info(world: &World, client_id: u32, clan_id: i32) {
    super::send_about_clan(world, client_id, clan_id, mastery_info);
}

/// `RequestExPledgeMasteryInfo` (ex 0x144).
pub(crate) fn handle_mastery_info(world: &mut World, client_id: u32) {
    let clan_id = sender_clan(world, client_id).map_or(0, |(_, clan_id)| clan_id);
    send_mastery_info(world, client_id, clan_id);
}

/// `RequestExPledgeMasterySet` (ex 0x145): the leader learns a node.
pub(crate) fn handle_mastery_set(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((clan, mastery_id)) = leader_request(world, client_id, body) else {
        return;
    };
    let clan_id = clan.id;
    let refuse = |world: &World, text: &str| helpers::send_message(world, client_id, text);
    // Fixed (F1): the node is looked up before any other check, so an
    // unknown id never draws the points refusal.
    let Some(mastery) = world.data.clan_masteries.get(mastery_id).cloned() else {
        return;
    };
    if clan.has_mastery(mastery_id) {
        refuse(world, "This mastery is already available.");
        return;
    }
    if clan.total_development_points() <= clan.used_development_points() {
        // Fixed (F5): Java spells it "develpment".
        refuse(world, "Your clan development points are not sufficient.");
        return;
    }
    if clan.level < mastery.clan_level {
        refuse(world, "Your clan level is lower than the requirement.");
        return;
    }
    if clan.reputation_score < mastery.clan_reputation {
        refuse(world, "Your clan reputation is lower than the requirement.");
        return;
    }
    let previous = mastery.previous_mastery;
    let previous_alt = mastery.previous_mastery_alt;
    if previous_alt > 0 {
        if !clan.has_mastery(previous) && !clan.has_mastery(previous_alt) {
            refuse(world, "You need to learn a previous mastery.");
            return;
        }
    } else if previous > 0 && !clan.has_mastery(previous) {
        refuse(world, "You need to learn the previous mastery.");
        return;
    }
    let used = clan.used_development_points();

    add_clan_reputation(world, clan_id, -mastery.clan_reputation);
    set_var(
        world,
        clan_id,
        format!("{CLAN_MASTERY}{}", mastery.id),
        "true".to_string(),
    );
    set_development_points(world, clan_id, used + 1);
    for &(skill_id, level) in &mastery.skills {
        add_clan_skill(world, clan_id, skill_id, level);
    }
    send_mastery_info(world, client_id, clan_id);
}

/// `RequestExPledgeMasteryReset` (ex 0x146): for 10000 reputation the leader
/// clears every node and timed skill and gets the points back.
pub(crate) fn handle_mastery_reset(world: &mut World, client_id: u32) {
    let Some(clan) = clan_led_by_sender(world, client_id) else {
        return;
    };
    let clan_id = clan.id;
    if clan.reputation_score < RESET_REPUTATION_COST {
        helpers::send_message(
            world,
            client_id,
            &format!("You need {RESET_REPUTATION_COST} clan reputation."),
        );
        return;
    }
    add_clan_reputation(world, clan_id, -RESET_REPUTATION_COST);
    remove_all_masteries(world, clan_id);
    set_development_points(world, clan_id, 0);
    send_mastery_info(world, client_id, clan_id);
}

/// `RequestExPledgeSkillInfo` (ex 0x147): one timed skill's state. It shows
/// as active (2) with its seconds left, learnable (1) once its mastery is
/// known, else 0 with time -1. The level is echoed back.
pub(crate) fn handle_skill_info(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(skill_id), Some(skill_level)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some((_, clan_id)) = sender_clan(world, client_id) else {
        return;
    };
    let clan = &world.clans[&clan_id];
    let (previous, _) = mastery_skill_terms(skill_id);
    let remaining = clan.mastery_skill_remaining_time(skill_id, now_millis());
    let (time, available) = if remaining > 0 {
        (remaining / 1000, 2)
    } else if clan.has_mastery(previous) {
        (-1, 1)
    } else {
        (-1, 0)
    };
    let pkt = server_packets::ex_pledge_skill_info(skill_id, skill_level, time, available);
    helpers::send_to_client(world, client_id, pkt);
}

/// `RequestExPledgeSkillActivate` (ex 0x148): the leader switches a timed
/// skill on for its price, or off while it runs.
pub(crate) fn handle_skill_activate(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((clan, skill_id)) = leader_request(world, client_id, body) else {
        return;
    };
    let clan_id = clan.id;
    let (previous, cost) = mastery_skill_terms(skill_id);
    // Fixed (F2): a running skill switches off before the price and
    // prerequisite checks (Java checked both first), and the window gets
    // the new state.
    if clan.mastery_skill_remaining_time(skill_id, now_millis()) > 0 {
        let available = u8::from(clan.has_mastery(previous));
        remove_mastery_skill(world, clan_id, skill_id);
        let pkt = server_packets::ex_pledge_skill_info(skill_id, 1, -1, available);
        helpers::send_to_client(world, client_id, pkt);
        return;
    }
    if clan.reputation_score < cost {
        helpers::send_message(
            world,
            client_id,
            "Your clan reputation is lower than the requirement.",
        );
        return;
    }
    if !clan.has_mastery(previous) {
        helpers::send_message(world, client_id, "You need to learn the previous mastery.");
        return;
    }
    add_clan_reputation(world, clan_id, -cost);
    add_mastery_skill(world, clan_id, skill_id);
    let pkt = server_packets::ex_pledge_skill_info(skill_id, 1, 1_296_000, 2);
    helpers::send_to_client(world, client_id, pkt);
}
