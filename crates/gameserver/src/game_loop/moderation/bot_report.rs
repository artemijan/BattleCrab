//! Port of `gameserver/data/BotReportTable.java` + the
//! `handlers/playeractions/BotReport.java` entry point.
//!
//! A player targets a suspected bot and uses the client's report button
//! (`/AutoHuntingReport`, `ActionData.xml` id 65). Each reporter has 7 points a
//! day and a cooldown between reports; each report is remembered per (bot,
//! reporter) pair so the same person cannot report the same target twice. When
//! a bot's report count crosses a threshold in `BotReportPunishments.xml` it is
//! cast a punishment skill — chat block, party block, trade block, a speed
//! debuff, or the PvP flag.
//!
//! **The entry point is in the datapack, not `java/`.** `reportBot` has no
//! caller anywhere under `java/`; the only one is a *player action handler*
//! shipped in `dist/game/data/scripts/handlers/playeractions/`. Grepping only
//! the Java source tree makes this feature look dead.
//!
//! A **fake player** whose holder is `fakePlayerTalkable` can be reported
//! too (round 43): the report is counted and saved, but not punished, since
//! the punish path needs a `Player`.

use crate::game_loop::skills::skill_by_id;
use rustc_hash::FxHashMap;

use crate::config::bot_report::BotReportConfig;
use crate::game_loop::clans;
use crate::model::Player;
use crate::model::ticks::ms_to_ticks;
use crate::network::server_packets::{SmParam, sm_ids};
use crate::world::World;

/// Java `BotReportTable`'s action-block ids. Negative by design: they share a
/// namespace with real `ActionData.xml` ids, which are non-negative.
/// No skill on this dist blocks attacking or "all actions", so these two have
/// no reader; they are kept because the five ids are one namespace and a future
/// punishment skill referencing `-1`/`-4` must not silently mean nothing.
#[allow(dead_code)]
pub const ATTACK_ACTION_BLOCK_ID: i32 = -1;
pub const TRADE_ACTION_BLOCK_ID: i32 = -2;
pub const PARTY_ACTION_BLOCK_ID: i32 = -3;
#[allow(dead_code)]
pub const ACTION_BLOCK_ID: i32 = -4;
pub const CHAT_BLOCK_ID: i32 = -5;

/// `ActionData.xml` id 65 — the `/AutoHuntingReport` button. Dispatch reaches
/// the handler by name (`player_actions`), so nothing outside the tests needs
/// the id; it stays as the name for it.
#[allow(dead_code)]
pub const BOT_REPORT_ACTION_ID: i32 = 65;

/// Java `PlayerStat._startingXp`: the character's exp when this session
/// entered the world. `reportBot` refuses a target whose exp still equals it.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct StartingExp(pub i64);

/// `setStartingExp(getExp())` at `EnterWorld`, under `EnableBotReportButton`
/// (Java's setter ignores the call with the feature off).
///
/// Round 16 (J): Java has the setter and the check but **no caller** of the
/// setter, so `_startingXp` stays 0 and the check means "the target has no
/// exp at all" rather than what its message says ("has not acquired any XP
/// after connecting"). The snapshot is taken here, as the message means.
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

/// Java `ReporterCharData`: a reporter's daily budget.
#[derive(Debug, Clone, Copy)]
pub struct ReporterCharData {
    /// Java `_reportPoints`, starting at 7 and reset daily.
    pub points: i8,
    /// Java `_lastReport` — millis, 0 = never.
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

/// Java's hard-coded `setPoints(7)` / `_reportPoints = 7`.
pub const DAILY_POINTS: i8 = 7;

/// Java `ReportedCharData`: who reported this character, and when.
#[derive(Debug, Clone, Default)]
pub struct ReportedCharData {
    /// reporter object id → report time (millis).
    pub reporters: FxHashMap<i32, i64>,
}

impl ReportedCharData {
    pub fn report_count(&self) -> usize {
        self.reporters.len()
    }
}

/// The in-memory registries (Java's three maps on the singleton).
#[derive(Debug, Default)]
pub struct BotReportTable {
    /// bot object id → its reports.
    pub reports: FxHashMap<i32, ReportedCharData>,
    /// reporter object id → daily budget.
    pub reporters: FxHashMap<i32, ReporterCharData>,
    /// Java `_ipRegistry`: last report time per reporter address, so a second
    /// character on the same connection cannot double up. Java packs the four
    /// octets into an int; keying by the address string is equivalent and also
    /// works for IPv6, which Java's `hashIp` would throw on.
    pub ip_registry: FxHashMap<String, i64>,
}

/// Why a report was refused, so the caller can send the right message. Java
/// sends each `SystemMessage` inline and returns `false`.
enum Refusal {
    /// No message — Java returns `false` silently.
    Silent,
    Sm(i16),
    /// `YOU_CAN_MAKE_ANOTHER_REPORT_IN_S1_MINUTE_S_YOU_HAVE_S2_POINT_S_REMAINING`
    Cooldown {
        minutes: i32,
        points: i32,
    },
}

/// Java `handlers/playeractions/BotReport.useAction` — the button itself.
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

/// Java `BotReportTable.reportBot`.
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
    let ip = player_ip(world, reporter_oid);
    let points_left = {
        let table = &mut world.bot_reports;
        table
            .reports
            .entry(target_oid)
            .or_default()
            .reporters
            .insert(reporter_oid, now);
        let rep = table.reporters.entry(reporter_oid).or_default();
        // Java `registerReport`: spend a point and stamp the time.
        rep.points -= 1;
        rep.last_report = now;
        table.ip_registry.insert(ip, now);
        rep.points
    };

    // `bot.getName()`: a fake player's is its template name.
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
        &[SmParam::Text(bot_name), SmParam::Int(points_left as i32)],
    );

    // `if (bot.isPlayer()) handleReport(...)`: a fake player is not punished.
    if world.objects.has_component::<Player>(&target_oid) {
        handle_report(world, target_oid);
    }
    let _ = client_id;
    true
}

/// Every refusal in `reportBot`, in Java's order. Split out so the mutation
/// above is unconditional once this returns `Ok`.
fn check_report(world: &World, reporter_oid: i32, target_oid: i32) -> Result<(), Refusal> {
    // Java: the target must be a player (or a talkable fake player) and not
    // the reporter themselves.
    let talkable_fake =
        crate::game_loop::npc::fake_player::info(world, target_oid).is_some_and(|f| f.talkable);
    if target_oid == reporter_oid
        || (world.objects.get_component::<Player>(&target_oid).is_none() && !talkable_fake)
    {
        return Err(Refusal::Silent);
    }

    // `isInsideZone(PEACE) || isInsideZone(PVP)`: an active siege zone counts
    // as PvP (`SiegeZone.onEnter` sets `ZoneId.PVP` while the siege runs), and
    // a PvP instance as PvP rather than peace, as Java's zone ids have them.
    use crate::data::zone_data::ZoneKind;
    use crate::game_loop::space::zones::in_zone;
    let protected = in_zone(world, target_oid, ZoneKind::Peace)
        || in_zone(world, target_oid, ZoneKind::Pvp)
        || crate::game_loop::combat::pvp::active_siege_residence(world, target_oid).is_some();
    if protected {
        return Err(Refusal::Sm(
            sm_ids::YOU_CANNOT_REPORT_A_CHARACTER_IN_THIS_AREA,
        ));
    }

    // `isInOlympiadMode()` only: a character merely registered for the
    // Olympiad can still be reported.
    if world.olympiad.is_in_mode(target_oid) {
        return Err(Refusal::Sm(sm_ids::THIS_CHARACTER_CANNOT_MAKE_A_REPORT_YOU_CANNOT_MAKE_A_REPORT_WHILE_LOCATED_INSIDE_A_PEACE_ZONE_OR_A_BATTLEGROUND_WHILE_YOU_ARE_AN_OPPOSING_CLAN_MEMBER_DURING_A_CLAN_WAR_OR_WHILE_PARTICIPATING_IN_THE_OLYMPIAD));
    }

    // Clan war: you cannot report someone you are already at war with.
    if at_war_with(world, reporter_oid, target_oid) {
        return Err(Refusal::Sm(
            sm_ids::YOU_CANNOT_REPORT_WHEN_A_CLAN_WAR_HAS_BEEN_DECLARED,
        ));
    }

    // Java: `bot.getExp() == bot.getStat().getStartingExp()` — "has not
    // acquired any XP after connecting". The snapshot is [`StartingExp`]
    // (J, fixed: Java never sets it, see [`on_enter_world`]); a character
    // without one compares against 0, Java's field default.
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
    // Java: a *reported* character may not report anyone. Note the lookup is
    // `_reports.containsKey(reporterId)` — the reporter's own object id in the
    // **reported** map.
    if table.reports.contains_key(&reporter_oid) {
        return Err(Refusal::Sm(
            sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_AND_CANNOT_REPORT_OTHER_USERS,
        ));
    }

    let delay = world.cfg.bot_report.report_delay_millis;
    let now = commons::util::now_millis();
    let ip = player_ip(world, reporter_oid);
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
            // Round 16 (J): Java prints `reuse / 60000`, the minutes *since*
            // the last report, in "You can make another report in $s1 min.";
            // the message means the minutes left.
            return Err(Refusal::Cooldown {
                minutes: ((delay - reuse) / 60_000) as i32,
                points: rep.points as i32,
            });
        }
    }

    Ok(())
}

/// Java's `reportedBySameClan`: is any existing reporter in the would-be
/// reporter's clan?
fn reported_by_same_clan(world: &World, rcd: &ReportedCharData, reporter_oid: i32) -> bool {
    let Some(clan_id) = clans::clan_of(world, reporter_oid) else {
        return false;
    };
    rcd.reporters.keys().any(|&other| {
        world
            .objects
            .get_component::<Player>(&other)
            .is_some_and(|p| p.clan_id == clan_id)
    })
}

fn at_war_with(world: &World, a_oid: i32, b_oid: i32) -> bool {
    let clan_of = |oid: i32| clans::clan_of(world, oid);
    let (Some(a), Some(b)) = (clan_of(a_oid), clan_of(b_oid)) else {
        return false;
    };
    clans::wars::at_war_between(world, a, b)
}

/// The reporter's address (Java `hashIp` off the `GameClient`).
fn player_ip(world: &World, object_id: i32) -> String {
    world
        .clients
        .session_of_player(object_id)
        .map(|s| s.addr().ip().to_string())
        .unwrap_or_default()
}

/// Java `AbstractEffect.checkCondition`, as `TradeRequest` uses it: does any
/// live `BOT_PENALTY` buff on this player block `action_id`?
///
/// Java looks up the *first* buff of abnormal type `BOT_PENALTY` and walks its
/// effects; every `BlockAction` carrier on this dist declares that abnormal
/// type, so scanning the bearer's `BlockAction` effects is equivalent and does
/// not need the abnormal-type index.
pub(crate) fn is_action_blocked(world: &World, player_oid: i32, action_id: i32) -> bool {
    let Some(buffs) = world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&player_oid)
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
                    crate::model::skill::effects::SkillEffect::BlockAction { blocked_actions } => {
                        blocked_actions.contains(&action_id)
                    }
                    _ => false,
                })
            })
    })
}

/// Java `handleReport`: the exact-count punishment, then every "range"
/// punishment (a negative `neededReportCount` means "at least |n| reports").
fn handle_report(world: &mut World, bot_oid: i32) {
    let count = world
        .bot_reports
        .reports
        .get(&bot_oid)
        .map(ReportedCharData::report_count)
        .unwrap_or(0) as i32;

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
        // `_systemMessageId > -1`.
        if sys_message_id >= 0
            && let Ok(id) = i16::try_from(sys_message_id)
        {
            crate::game_loop::helpers::send_sm_to_player(world, bot_oid, id, &[]);
        }
    }
}

/// Java `scheduleResetPointTask`: the first reset at the next
/// `BotReportPointsResetHour`. Called once at game-loop start.
pub(crate) fn schedule_initial_points_reset(world: &mut World) {
    let now = commons::util::now_millis();
    let (hour, minute) = world.cfg.bot_report.reset_hour;
    let day = 86_400_000i64;
    let target_of_day = (hour as i64) * 3_600_000 + (minute as i64) * 60_000;
    let mut delay_ms = target_of_day - now.rem_euclid(day);
    if delay_ms < 0 {
        delay_ms += day;
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms),
        crate::scheduler::ScheduledTask::BotReportPointsReset,
    );
}

/// Java `ResetPointTask.run` → `resetPointsAndSchedule()`: reset, then re-arm.
pub(crate) fn handle_points_reset(world: &mut World) {
    reset_report_points(world);
    schedule_initial_points_reset(world);
}

/// Java `resetPointsAndSchedule`, run by the daily task: everyone's budget
/// back to 7.
pub(crate) fn reset_report_points(world: &mut World) {
    for rep in world.bot_reports.reporters.values_mut() {
        rep.points = DAILY_POINTS;
    }
    tracing::info!(
        "BotReport: daily report points reset for {} reporters.",
        world.bot_reports.reporters.len()
    );
}

/// Java `loadReportedCharData`, from the rows the DB worker read.
///
/// The second half is the subtle part: a report made **after** the most recent
/// daily reset has already cost its reporter a point, so the reporter's budget
/// is rebuilt from those rows rather than starting fresh at 7.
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

/// Java `saveReportedCharData` — called at shutdown, clears and rewrites the
/// whole table.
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
    let _ = world
        .db
        .send(crate::db::DbCommand::StoreBotReports { rows });
}

/// The most recent occurrence of `BotReportPointsResetHour` (Java builds this
/// with a `Calendar`, stepping back a day when today's slot is still ahead).
pub(crate) fn last_reset_millis(cfg: &BotReportConfig, now: i64) -> i64 {
    let (hour, minute) = cfg.reset_hour;
    let day = 86_400_000i64;
    let midnight = now - now.rem_euclid(day);
    let today = midnight + (hour as i64) * 3_600_000 + (minute as i64) * 60_000;
    if now < today { today - day } else { today }
}
