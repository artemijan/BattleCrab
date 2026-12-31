use crate::game_loop::skills::skill_by_id;
use commons::number::ToNumber;
use rustc_hash::FxHashMap;

use crate::game_loop::world::World;
use crate::game_loop::{clans, helpers};
use data::config::bot_report::BotReportConfig;
use data::model::Player;
use data::model::ticks::ms_to_ticks;
use network::server_packets::{SmParam, sm_ids};

/// Negative because they share a namespace with the `ActionData.xml` ids.
#[allow(dead_code)]
pub const ATTACK_ACTION_BLOCK_ID: i32 = -1;
pub const TRADE_ACTION_BLOCK_ID: i32 = -2;
pub const PARTY_ACTION_BLOCK_ID: i32 = -3;
#[allow(dead_code)]
pub const ACTION_BLOCK_ID: i32 = -4;
pub const CHAT_BLOCK_ID: i32 = -5;

#[allow(dead_code)]
pub const BOT_REPORT_ACTION_ID: i32 = 65;

#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct StartingExp(pub i64);

pub(crate) fn on_enter_world(world: &mut World, player_oid: i32) {
    if !world.cfg.bot_report.enabled {
        return;
    }
    if let Some(exp) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| p.exp)
    {
        world.objects.add_components(&player_oid, StartingExp(exp));
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ReporterCharData {
    pub points: i8,
    /// Millis, 0 = never.
    pub last_report: i64,
}

impl Default for ReporterCharData {
    fn default() -> Self {
        Self {
            points: DAILY_POINTS,
            last_report: 0,
        }
    }
}

pub const DAILY_POINTS: i8 = 7;

#[derive(Debug, Clone, Default)]
pub struct ReportedCharData {
    /// Reporter object id to report time (millis).
    pub reporters: FxHashMap<i32, i64>,
}

impl ReportedCharData {
    pub fn report_count(&self) -> usize {
        self.reporters.len()
    }
}

#[derive(Debug, Default)]
pub struct BotReportTable {
    /// Keyed by the bot's object id.
    pub reports: FxHashMap<i32, ReportedCharData>,
    /// Keyed by the reporter's object id.
    pub reporters: FxHashMap<i32, ReporterCharData>,
    /// Last report time per reporter address, so a second character on the same
    /// connection cannot report again.
    pub ip_registry: FxHashMap<String, i64>,
}

enum Refusal {
    Silent,
    Sm(i16),
    Cooldown { minutes: i32, points: i32 },
}

pub(crate) fn handle_bot_report_action(world: &mut World, client_id: u32, player_oid: i32) {
    if !world.cfg.bot_report.enabled {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            player_oid,
            sm_ids::S1_2,
            &[SmParam::Text("This feature is disabled.".into())],
        );
        return;
    }
    let _ = report_bot(world, client_id, player_oid);
}

pub(crate) fn report_bot(world: &mut World, client_id: u32, reporter_oid: i32) -> bool {
    let Some(target_oid) = crate::game_loop::combat::target::current(world, reporter_oid) else {
        return false;
    };

    match check_report(world, reporter_oid, target_oid) {
        Err(Refusal::Silent) => return false,
        Err(Refusal::Sm(id)) => {
            crate::game_loop::helpers::send_sm_to_player(world, reporter_oid, id, &[]);
            return false;
        }
        Err(Refusal::Cooldown { minutes, points }) => {
            crate::game_loop::helpers::send_sm_to_player(
                world,
                reporter_oid,
                sm_ids::YOU_CAN_MAKE_ANOTHER_REPORT_IN_S1_MIN_YOU_HAVE_S2_POINT_S_REMAINING_ON_THIS_ACCOUNT,
                &[SmParam::Int(minutes), SmParam::Int(points)],
            );
            return false;
        }
        Ok(()) => {}
    }

    let now = commons::util::now_millis();
    let ip = helpers::player_ip(world, reporter_oid).unwrap_or_default();
    let points_left = {
        let table = &mut world.bot_reports;
        table
            .reports
            .entry(target_oid)
            .or_default()
            .reporters
            .insert(reporter_oid, now);
        let rep = table.reporters.entry(reporter_oid).or_default();
        rep.points -= 1;
        rep.last_report = now;
        table.ip_registry.insert(ip, now);
        rep.points
    };

    let bot_name =
        crate::game_loop::npc::fake_player::object_name(world, target_oid).unwrap_or_default();
    crate::game_loop::helpers::send_sm_to_player(
        world,
        reporter_oid,
        sm_ids::C1_WAS_REPORTED_AS_A_BOT,
        &[SmParam::Text(bot_name.clone())],
    );
    crate::game_loop::helpers::send_sm_to_player(
        world,
        reporter_oid,
        sm_ids::YOU_HAVE_USED_A_REPORT_POINT_ON_C1_YOU_HAVE_S2_POINTS_REMAINING_ON_THIS_ACCOUNT,
        &[
            SmParam::Text(bot_name),
            SmParam::Int(i32::from(points_left)),
        ],
    );

    if world.objects.has_component::<Player>(&target_oid) {
        handle_report(world, target_oid);
    }
    let _ = client_id;
    true
}

fn check_report(world: &World, reporter_oid: i32, target_oid: i32) -> Result<(), Refusal> {
    use crate::game_loop::space::zones::in_zone;
    use data::zone_data::ZoneKind;

    let talkable_fake =
        crate::game_loop::npc::fake_player::info(world, target_oid).is_some_and(|f| f.talkable);
    if target_oid == reporter_oid
        || (world.objects.get_component::<Player>(&target_oid).is_none() && !talkable_fake)
    {
        return Err(Refusal::Silent);
    }

    let protected = in_zone(world, target_oid, ZoneKind::Peace)
        || in_zone(world, target_oid, ZoneKind::Pvp)
        || crate::game_loop::combat::pvp::active_siege_residence(world, target_oid).is_some();
    if protected {
        return Err(Refusal::Sm(
            sm_ids::YOU_CANNOT_REPORT_A_CHARACTER_IN_THIS_AREA,
        ));
    }

    if world.olympiad.is_in_mode(target_oid) {
        return Err(Refusal::Sm(sm_ids::THIS_CHARACTER_CANNOT_MAKE_A_REPORT_YOU_CANNOT_MAKE_A_REPORT_WHILE_LOCATED_INSIDE_A_PEACE_ZONE_OR_A_BATTLEGROUND_WHILE_YOU_ARE_AN_OPPOSING_CLAN_MEMBER_DURING_A_CLAN_WAR_OR_WHILE_PARTICIPATING_IN_THE_OLYMPIAD));
    }

    if at_war_with(world, reporter_oid, target_oid) {
        return Err(Refusal::Sm(
            sm_ids::YOU_CANNOT_REPORT_WHEN_A_CLAN_WAR_HAS_BEEN_DECLARED,
        ));
    }

    let starting = world
        .objects
        .get_component::<StartingExp>(&target_oid)
        .map_or(0, |s| s.0);
    let gained_nothing = world
        .objects
        .get_component::<Player>(&target_oid)
        .is_some_and(|p| p.exp == starting);
    if gained_nothing {
        return Err(Refusal::Sm(
            sm_ids::YOU_CANNOT_REPORT_A_CHARACTER_WHO_HAS_NOT_ACQUIRED_ANY_XP_AFTER_CONNECTING,
        ));
    }

    let table = &world.bot_reports;
    // The reporter's own id is looked up among the reported: a reported
    // character may not report anyone.
    if table.reports.contains_key(&reporter_oid) {
        return Err(Refusal::Sm(
            sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_AND_CANNOT_REPORT_OTHER_USERS,
        ));
    }

    let delay = world.cfg.bot_report.report_delay_millis;
    let now = commons::util::now_millis();
    let ip = helpers::player_ip(world, reporter_oid).unwrap_or_default();
    if let Some(&last) = table.ip_registry.get(&ip)
        && (now - last) <= delay
    {
        return Err(Refusal::Sm(sm_ids::THIS_CHARACTER_CANNOT_MAKE_A_REPORT_THE_TARGET_HAS_ALREADY_BEEN_REPORTED_BY_EITHER_YOUR_CLAN_OR_ALLIANCE_OR_HAS_ALREADY_BEEN_REPORTED_FROM_YOUR_CURRENT_IP));
    }

    if let Some(rcd) = table.reports.get(&target_oid) {
        if rcd.reporters.contains_key(&reporter_oid) {
            return Err(Refusal::Sm(
                sm_ids::YOU_CANNOT_REPORT_THIS_PERSON_AGAIN_AT_THIS_TIME,
            ));
        }
        if !world.cfg.bot_report.allow_reports_from_same_clan_members
            && reported_by_same_clan(world, rcd, reporter_oid)
        {
            return Err(Refusal::Sm(sm_ids::THIS_CHARACTER_CANNOT_MAKE_A_REPORT_THE_TARGET_HAS_ALREADY_BEEN_REPORTED_BY_EITHER_YOUR_CLAN_OR_ALLIANCE_OR_HAS_ALREADY_BEEN_REPORTED_FROM_YOUR_CURRENT_IP));
        }
    }

    if let Some(rep) = table.reporters.get(&reporter_oid) {
        if rep.points == 0 {
            return Err(Refusal::Sm(sm_ids::YOU_SPENT_ALL_AVAILABLE_POINTS_THEY_WILL_BECOME_AVAILABLE_WHEN_THEY_ARE_RESET_AT_06_30_AM_EVERY_DAY));
        }
        let reuse = now - rep.last_report;
        if reuse < delay {
            return Err(Refusal::Cooldown {
                minutes: ((delay - reuse) / 60_000).to_i32(),
                points: i32::from(rep.points),
            });
        }
    }

    Ok(())
}

fn reported_by_same_clan(world: &World, rcd: &ReportedCharData, reporter_oid: i32) -> bool {
    let Some(clan_id) = clans::clan_of(world, reporter_oid) else {
        return false;
    };
    rcd.reporters
        .keys()
        .any(|&other| clans::clan_of(world, other) == Some(clan_id))
}

fn at_war_with(world: &World, a_oid: i32, b_oid: i32) -> bool {
    let clan_of = |oid: i32| clans::clan_of(world, oid);
    let (Some(a), Some(b)) = (clan_of(a_oid), clan_of(b_oid)) else {
        return false;
    };
    clans::wars::at_war_between(world, a, b)
}

pub(crate) fn is_action_blocked(world: &World, player_oid: i32, action_id: i32) -> bool {
    let Some(buffs) = world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&player_oid)
    else {
        return false;
    };
    buffs.0.iter().any(|buff| {
        world
            .data
            .skill_data
            .get(buff.skill_id, 1)
            .is_some_and(|skill| {
                skill.effects.iter().any(|e| match e {
                    data::model::skill::effects::SkillEffect::BlockAction { blocked_actions } => {
                        blocked_actions.contains(&action_id)
                    }
                    _ => false,
                })
            })
    })
}

/// A negative needed count means "at least |n| reports".
fn handle_report(world: &mut World, bot_oid: i32) {
    let count = world
        .bot_reports
        .reports
        .get(&bot_oid)
        .map_or(0, ReportedCharData::report_count)
        .to_i32();

    let to_apply: Vec<(i32, i32, i32)> = world
        .cfg
        .bot_report
        .punishments
        .iter()
        .filter(|p| {
            p.needed_report_count == count
                || (p.needed_report_count < 0 && -p.needed_report_count <= count)
        })
        .map(|p| (p.skill_id, p.skill_level, p.sys_message_id))
        .collect();

    for (skill_id, skill_level, sys_message_id) in to_apply {
        let Some(skill) = skill_by_id(world, skill_id, skill_level) else {
            tracing::warn!(
                "BotReport: could not punish with skill {skill_id}-{skill_level}: no such skill."
            );
            continue;
        };
        crate::game_loop::skills::effects::apply_skill_effects(world, bot_oid, bot_oid, &skill);
        if sys_message_id >= 0
            && let Ok(id) = i16::try_from(sys_message_id)
        {
            crate::game_loop::helpers::send_sm_to_player(world, bot_oid, id, &[]);
        }
    }
}

pub(crate) fn schedule_initial_points_reset(world: &mut World) {
    let now = commons::util::now_millis();
    let (hour, minute) = world.cfg.bot_report.reset_hour;
    let day = 86_400_000i64;
    let target_of_day = i64::from(hour) * 3_600_000 + i64::from(minute) * 60_000;
    let mut delay_ms = target_of_day - now.rem_euclid(day);
    if delay_ms < 0 {
        delay_ms += day;
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms),
        crate::game_loop::scheduler::ScheduledTask::BotReportPointsReset,
    );
}

pub(crate) fn handle_points_reset(world: &mut World) {
    reset_report_points(world);
    schedule_initial_points_reset(world);
}

pub(crate) fn reset_report_points(world: &mut World) {
    for rep in world.bot_reports.reporters.values_mut() {
        rep.points = DAILY_POINTS;
    }
    tracing::info!(
        "BotReport: daily report points reset for {} reporters.",
        world.bot_reports.reporters.len()
    );
}

/// A report made after the last daily reset has already cost its reporter a
/// point, so budgets are rebuilt from those rows.
pub(crate) fn on_loaded(world: &mut World, rows: Vec<(i32, i32, i64)>, last_reset: i64) {
    let table = &mut world.bot_reports;
    for (bot_id, reporter_id, report_time) in rows {
        table
            .reports
            .entry(bot_id)
            .or_default()
            .reporters
            .insert(reporter_id, report_time);
        if report_time > last_reset {
            match table.reporters.get_mut(&reporter_id) {
                Some(rep) => rep.points -= 1,
                None => {
                    table.reporters.insert(
                        reporter_id,
                        ReporterCharData {
                            points: DAILY_POINTS - 1,
                            last_report: 0,
                        },
                    );
                }
            }
        }
    }
    tracing::info!("BotReport: loaded {} bot reports.", table.reports.len());
}

pub(crate) fn save_reports(world: &World) {
    let rows: Vec<(i32, i32, i64)> = world
        .bot_reports
        .reports
        .iter()
        .flat_map(|(bot_id, rcd)| {
            rcd.reporters
                .iter()
                .map(move |(reporter_id, time)| (*bot_id, *reporter_id, *time))
        })
        .collect();
    let _ = world.db.send(db::DbCommand::StoreBotReports { rows });
}

pub(crate) fn last_reset_millis(cfg: &BotReportConfig, now: i64) -> i64 {
    let (hour, minute) = cfg.reset_hour;
    let day = 86_400_000i64;
    let midnight = now - now.rem_euclid(day);
    let today = midnight + i64::from(hour) * 3_600_000 + i64::from(minute) * 60_000;
    if now < today { today - day } else { today }
}
