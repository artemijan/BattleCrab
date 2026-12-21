//! Grand Olympiad Manager NPC (31688) dialog — port of
//! `dist/game/data/scripts/ai/others/OlyManager/OlyManager.java`: the waiting
//! lists, the class leaderboards, the exchange of points for marks and the
//! equipment multisells. Its two other bypasses, `watchmatch` and
//! `arenachange`, are in `game_loop/olympiad/observer.rs`.

use crate::game_loop::helpers;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::Player;
use crate::model::olympiad::{CompetitionType, OLYMPIAD_MANAGER_NPC};
use crate::network::server_packets::sm_ids;

pub struct OlyManager;

const NPCS: &[i32] = &[OLYMPIAD_MANAGER_NPC];
/// `OlyManager.EQUIPMENT_MULTISELL`.
const EQUIPMENT_MULTISELL: [(&str, i32); 8] = [
    ("SIXTH_SIGEL_GROUP", 917),
    ("SIXTH_TIR_GROUP", 918),
    ("SIXTH_OTHEL_GROUP", 919),
    ("SIXTH_YR_GROUP", 920),
    ("SIXTH_FEOH_GROUP", 921),
    ("SIXTH_IS_GROUP", 923),
    ("SIXTH_WYNN_GROUP", 922),
    ("SIXTH_EOLH_GROUP", 924),
];
const EVISCERATOR: i32 = 188;
const EVISCERATOR_MULTISELL: i32 = 925;
const SAYHA_SEER: i32 = 189;
const SAYHA_SEER_MULTISELL: i32 = 926;

/// The pages the menu links straight to.
const PAGES: [&str; 7] = [
    "OlyManager-info.html",
    "OlyManager-infoHistory.html",
    "OlyManager-infoRules.html",
    "OlyManager-infoPoints.html",
    "OlyManager-infoPointsCalc.html",
    "OlyManager-rank.html",
    "OlyManager-rewards.html",
];

impl QuestScript for OlyManager {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "OlyManager"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/OlyManager"
    }
    fn start_npcs(&self) -> &[i32] {
        NPCS
    }
    fn talk_npcs(&self) -> &[i32] {
        NPCS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        NPCS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    /// `onFirstTalk`: cursed-weapon carriers are turned away; otherwise the
    /// eligible get the main menu and everyone else the "not a noble" page.
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(first_talk_page(ctx).to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if PAGES.contains(&event) {
            return Some(event.to_string());
        }
        match event {
            "index" => Some(first_talk_page(ctx).to_string()),
            "joinMatch" => Some(join_match_page(ctx)),
            "register1v1" => register(ctx, CompetitionType::NonClassed),
            "register1v1class" => register(ctx, CompetitionType::Classed),
            "unregister" => {
                crate::game_loop::olympiad::unregister(ctx.world, ctx.player);
                None
            }
            _ if event.starts_with("rank_") => rank_detail(ctx, event),
            // The point → Mark of Battle exchange.
            "calculatePoints" => Some(if unclaimed_points(ctx) > 0 {
                "OlyManager-calculateEnough.html".to_string()
            } else {
                "OlyManager-calculateNoEnough.html".to_string()
            }),
            "calculatePointsDone" => {
                calculate_points_done(ctx);
                None
            }
            "showEquipmentReward" => {
                show_equipment_reward(ctx);
                None
            }
            _ => None,
        }
    }
}

/// The player's banked, unexchanged Olympiad points.
fn unclaimed_points(ctx: &QuestCtx) -> i32 {
    ctx.player_var_int(crate::game_loop::olympiad::UNCLAIMED_POINTS_VAR, 0)
}

/// `showEquipmentReward`: the multisell of the player's class group.
fn show_equipment_reward(ctx: &mut QuestCtx) {
    let list = match ctx.player_class_id() {
        SAYHA_SEER => Some(SAYHA_SEER_MULTISELL),
        EVISCERATOR => Some(EVISCERATOR_MULTISELL),
        _ => EQUIPMENT_MULTISELL
            .iter()
            .find(|(category, _)| ctx.is_in_category(category))
            .map(|&(_, list)| list),
    };
    if let Some(list) = list {
        crate::game_loop::commerce::multisell::separate_and_send(
            ctx.world,
            ctx.client_id,
            ctx.player,
            Some(ctx.npc),
            list,
            false,
        );
    }
}

/// `calculatePointsDone`: convert the banked points to Marks of Battle
/// (`OlympiadMarkPerPoint` each) and clear the variable — refused while the
/// inventory is over 80 % full.
fn calculate_points_done(ctx: &mut QuestCtx) {
    use crate::game_loop::olympiad::UNCLAIMED_POINTS_VAR;
    if !ctx.is_inventory_under_80() {
        helpers::send_sm_bare_to_client(
            ctx.world,
            ctx.client_id,
            sm_ids::UNABLE_TO_PROCESS_THIS_REQUEST_UNTIL_YOUR_INVENTORY_S_WEIGHT_AND_SLOT_COUNT_ARE_LESS_THAN_80_PERCENT_OF_CAPACITY,
        );
        return;
    }
    let points = unclaimed_points(ctx);
    if points > 0 {
        ctx.unset_player_var(UNCLAIMED_POINTS_VAR);
        // `OlympiadCompRewItem` × `OlympiadMarkPerPoint`.
        let (item, per_point) = (
            ctx.world.cfg.olympiad.comp_reward_item,
            ctx.world.cfg.olympiad.mark_per_point,
        );
        ctx.give_items(item, points as i64 * per_point);
    }
}

/// Java `onFirstTalk` page choice.
fn first_talk_page(ctx: &QuestCtx) -> &'static str {
    let cursed = ctx
        .world
        .objects
        .get_component::<Player>(&ctx.player)
        .is_some_and(|p| p.cursed_weapon_equipped_id != 0);
    if cursed {
        "OlyManager-noCursed.html"
    } else if ctx.is_noble() {
        "OlyManager-noble.html"
    } else {
        "OlyManager-noNoble.html"
    }
}

/// The join page, or the "already registered" page. Fills the round / week /
/// participant-count placeholders.
fn join_match_page(ctx: &mut QuestCtx) -> String {
    if ctx.world.olympiad.is_registered(ctx.player) {
        return "OlyManager-registred.html".to_string();
    }
    let round = ctx.world.olympiad.period;
    let week = ctx.world.olympiad.current_cycle;
    let participants = ctx.world.olympiad.count_opponents();
    let page = if is_class_week(commons::util::now_millis()) {
        "OlyManager-joinMatchClass.html"
    } else {
        "OlyManager-joinMatch.html"
    };
    ctx.get_htm(page)
        .replace("%olympiad_round%", &round.to_string())
        .replace("%olympiad_week%", &week.to_string())
        .replace("%olympiad_participant%", &participants.to_string())
}

/// Whether `now` is in the month's first week, the only one with class bouts.
/// Weeks begin on Monday, and the first is the first whole one
/// (`WeekFields.of(MONDAY, 7)`).
fn is_class_week(now: i64) -> bool {
    let days = now.div_euclid(crate::game_loop::time::MILLIS_PER_DAY);
    let (_, _, day) = commons::util::civil_from_days(days);
    // Epoch day 0 was a Thursday.
    let since_monday = (days + 3).rem_euclid(7);
    (1..=7).contains(&(day - since_monday))
}

/// The two registration buttons: the NPC-side gates (subclass, awakening,
/// points, room in the inventory) then hand off to the manager's `register`.
fn register(ctx: &mut QuestCtx, kind: CompetitionType) -> Option<String> {
    if ctx.is_subclass_active() {
        return Some("OlyManager-subclass.html".to_string());
    }
    if !ctx.is_in_category("SIXTH_CLASS_GROUP") {
        return Some("OlyManager-awaken.html".to_string());
    }
    let (base_class, name) = base_class_and_name(ctx);
    let start_points = ctx.world.cfg.olympiad.start_points;
    if ctx
        .world
        .olympiad
        .noble_points_or_create(ctx.player, base_class, &name, start_points)
        <= 0
    {
        return Some("OlyManager-noPoints.html".to_string());
    }
    if !ctx.is_inventory_under_80() {
        helpers::send_sm_bare_to_client(
            ctx.world,
            ctx.client_id,
            sm_ids::UNABLE_TO_PROCESS_THIS_REQUEST_UNTIL_YOUR_INVENTORY_S_WEIGHT_AND_SLOT_COUNT_ARE_LESS_THAN_80_PERCENT_OF_CAPACITY,
        );
        return None;
    }
    if kind == CompetitionType::NonClassed || is_class_week(commons::util::now_millis()) {
        crate::game_loop::olympiad::register(ctx.world, ctx.player, kind);
    }
    None
}

fn base_class_and_name(ctx: &QuestCtx) -> (i32, String) {
    ctx.world
        .objects
        .get_component::<Player>(&ctx.player)
        .map(|p| (p.base_class_id, p.name.clone()))
        .unwrap_or((0, String::new()))
}

/// `rank_<classId>` — the class leaderboard: `Olympiad.getClassLeaderBoard`'s
/// names filled into the first rows, the rest blanked. Java's page has fifteen
/// rows and the query returns at most ten, so the last five are always blank;
/// a class with nobody ranked blanks all fifteen.
fn rank_detail(ctx: &mut QuestCtx, event: &str) -> Option<String> {
    let class_id = event.strip_prefix("rank_")?.parse::<i32>().ok()?;
    if !ctx
        .world
        .data
        .categories
        .contains("SIXTH_CLASS_GROUP", class_id)
    {
        return None;
    }
    let names = crate::game_loop::olympiad::class_leader_board(ctx.world, class_id);
    let mut html = ctx.get_htm("OlyManager-rankDetail.html");
    for index in 1..=15 {
        let (rank, name) = match names.get(index - 1) {
            // Java writes the rank number only for a row that has a name.
            Some(name) => (index.to_string(), name.clone()),
            None => (String::new(), String::new()),
        };
        html = html
            .replace(&format!("%Rank{index}%"), &rank)
            .replace(&format!("%Name{index}%"), &name);
    }
    Some(html)
}

#[cfg(test)]
mod tests {
    use super::is_class_week;

    /// Midnight of a day of December 2026, which begins on a Tuesday.
    fn december(day: i64) -> i64 {
        commons::util::days_from_civil(2026, 12, day) * 86_400_000
    }

    #[test]
    fn the_class_week_is_the_first_whole_week_of_the_month() {
        assert!(!is_class_week(december(1)));
        assert!(!is_class_week(december(6)));
        assert!(is_class_week(december(7)));
        assert!(is_class_week(december(13)));
        assert!(!is_class_week(december(14)));
    }
}
