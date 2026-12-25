//! The Isle of Souls' dailies (587, 588, 752, 753) — port of
//! `Q00587_MoreAggressiveOperation`, `Q00588_HeadOnCrash`,
//! `Q00752_UncoverTheSecret` and `Q00753_ReactingToACrisis` in
//! `dist/game/data/scripts/quests/`: two by Hesed, two by Verna. Penny's
//! missions 567 and 568 ([`crate::scripts::quests::isle_of_souls_missions`]) want a pair each.
//!
//! F176 on the start buttons. F215: 588, 752 and 753 paid at any step; 588's
//! first click on the next day said "no quest"; and 753 finished again, with
//! its sound, at every kill after the last.
//!
//! Nothing in the datapack spawns 588's Spicula Larva, in this chronicle or
//! any other of Java's.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::quests::q10386_mysterious_journey::MYSTERIOUS_JOURNEY;
use data::model::quest::state;
use network::server_packets::quest_sounds;

const HESED: i32 = 33780;
const VERNA: i32 = 33796;
const SCROLL_OF_ESCAPE_ISLE_OF_SOULS_HARBOR: i32 = 36082;

/// The talk all four have: done today, the offer, under way, ready.
fn daily_talk(
    script: &dyn QuestScript,
    ctx: &mut QuestCtx,
    [offer, under_way, ready]: [&str; 3],
    done_today: Option<&str>,
) -> Option<String> {
    ctx.ensure_qs();
    if ctx.is_completed() {
        if !ctx.is_now_available() {
            return Some(match done_today {
                Some(page) => page.to_string(),
                None => ctx.already_completed_daily_html(),
            });
        }
        ctx.set_state(state::CREATED);
        if let Some(refusal) = script.start_condition_html(ctx) {
            return Some(refusal);
        }
    }
    let page = if ctx.is_created() {
        offer
    } else if ctx.is_cond(1) {
        under_way
    } else {
        ready
    };
    Some(page.to_string())
}

/// 752 and 753: level 93, and the Mysterious Journey behind them.
fn after_the_journey(ctx: &QuestCtx) -> Option<String> {
    if ctx.player_level() < 93 {
        Some("lvl.htm".to_string())
    } else if !ctx.other_quest_completed(MYSTERIOUS_JOURNEY) {
        Some("restriction.html".to_string())
    } else {
        None
    }
}

pub const MORE_AGGRESSIVE_OPERATION: &str = "Q00587_MoreAggressiveOperation";
const BERSERK_CONTROL_GOLEM: i32 = 24130;
const CONTROL_GOLEM: i32 = 23261;
const CONTROL_MODULE: i32 = 48383;
/// Around the tents: Yin Spicula, Spiculas 1 to 6, and the golems.
#[rustfmt::skip]
const TENT_KILLS: [i32; 17] = [
    23254, 23246, 23247, 23248, 23249, 23250, 23251,
    23255, 23257, 23259, 23260, 23263, 23264, 23266, 23267,
    BERSERK_CONTROL_GOLEM, CONTROL_GOLEM,
];
const TENT_KILLED: &str = "killed_23254";
const TENT_NEEDED: i32 = 400;
const MODULES_NEEDED: i64 = 4;
/// `NpcStringId.DEFEAT_MONSTERS_AROUND_THE_TENT`.
const DEFEAT_MONSTERS_AROUND_THE_TENT: i32 = 58711;

pub struct Q00587MoreAggressiveOperation;

impl QuestScript for Q00587MoreAggressiveOperation {
    fn id(&self) -> i32 {
        587
    }
    fn name(&self) -> &'static str {
        MORE_AGGRESSIVE_OPERATION
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00587_MoreAggressiveOperation"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HESED]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HESED]
    }
    fn kill_npcs(&self) -> &[i32] {
        &TENT_KILLS
    }
    fn quest_items(&self) -> &[i32] {
        &[CONTROL_MODULE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!(93..=103).contains(&ctx.player_level())).then(|| "33780-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33780-02.htm" | "33780-03.htm" | "33780-07.html" => {}
            "33780-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33780-08.html" if ctx.is_cond(2) => {
                ctx.give_adena(587_070, true);
                ctx.add_exp_and_sp(1_193_302_530, 1_193_280);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let pages = ["33780-01.htm", "33780-05.html", "33780-06.html"];
        daily_talk(self, ctx, pages, None)
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.is_cond(1) {
            return;
        }
        let player = ctx.player;
        match ctx.npc_id {
            // Half of them go berserk, and one of those may have a module.
            CONTROL_GOLEM => {
                if ctx.roll(100) < 50
                    && let Some((x, y, z, _)) = ctx.npc_location(ctx.npc)
                    && let Some(golem) =
                        ctx.add_spawn(BERSERK_CONTROL_GOLEM, (x, y, z, 0), true, 120_000, 0)
                {
                    ctx.npc_attack_player_desire(golem, player);
                }
            }
            BERSERK_CONTROL_GOLEM => {
                if ctx.quest_items_count(CONTROL_MODULE) < MODULES_NEEDED && ctx.roll(100) < 40 {
                    ctx.give_items(CONTROL_MODULE, 1);
                    ctx.play_sound(quest_sounds::ITEMGET);
                }
            }
            _ => {
                let kills = ctx.get_int(TENT_KILLED);
                if kills < TENT_NEEDED {
                    ctx.set_var(TENT_KILLED, (kills + 1).to_string());
                    ctx.play_sound(quest_sounds::ITEMGET);
                }
            }
        }
        if ctx.get_int(TENT_KILLED) >= TENT_NEEDED
            && ctx.quest_items_count(CONTROL_MODULE) >= MODULES_NEEDED
        {
            ctx.set_cond(2, true);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        let kills = ctx.get_int(TENT_KILLED);
        vec![(DEFEAT_MONSTERS_AROUND_THE_TENT, true, kills)]
    }
}

pub const HEAD_ON_CRASH: &str = "Q00588_HeadOnCrash";
const SPICULA_LARVA: i32 = 23304;
const KILL_COUNT: &str = "KillCount";
/// `NpcStringId.DEFEATED_SPICULA_LARVA`.
const DEFEATED_SPICULA_LARVA: i32 = 58811;

pub struct Q00588HeadOnCrash;

impl QuestScript for Q00588HeadOnCrash {
    fn id(&self) -> i32 {
        588
    }
    fn name(&self) -> &'static str {
        HEAD_ON_CRASH
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00588_HeadOnCrash"
    }
    fn start_npcs(&self) -> &[i32] {
        &[VERNA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[VERNA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[SPICULA_LARVA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (!(93..=103).contains(&ctx.player_level())).then(|| "lvl.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33796-02.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33796-05.html" if ctx.is_cond(2) => {
                ctx.give_adena(587_070, true);
                ctx.add_exp_and_sp(1_193_302_530, 1_193_280);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let pages = ["33796-01.htm", "33796-03.html", "33796-04.html"];
        daily_talk(self, ctx, pages, Some("33796-00.htm"))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.is_cond(1) {
            return;
        }
        let kills = ctx.get_int(KILL_COUNT) + 1;
        if kills < 5 {
            ctx.set_var(KILL_COUNT, kills.to_string());
            ctx.play_sound(quest_sounds::ITEMGET);
        } else {
            ctx.set_cond(2, true);
            ctx.unset(KILL_COUNT);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        vec![(DEFEATED_SPICULA_LARVA, true, ctx.get_int(KILL_COUNT))]
    }
}

pub const UNCOVER_THE_SECRET: &str = "Q00752_UncoverTheSecret";
const YINS_TRACE: i32 = 36074;
const YINS_ENIGMATIC_TRACE: i32 = 36075;
/// Yin Spicula, Spicula Elite Guard and Soldier have Yin's Trace; Spiculas 1
/// to 6 and the golems (Twosword, Screw, Light, Broken-bodied) the other.
#[rustfmt::skip]
const TRACED: [i32; 13] = [
    23254, 23303, 23262,
    23246, 23247, 23248, 23249, 23250, 23251, 23257, 23267, 23255, 23259,
];

pub struct Q00752UncoverTheSecret;

impl QuestScript for Q00752UncoverTheSecret {
    fn id(&self) -> i32 {
        752
    }
    fn name(&self) -> &'static str {
        UNCOVER_THE_SECRET
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00752_UncoverTheSecret"
    }
    fn start_npcs(&self) -> &[i32] {
        &[HESED]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HESED]
    }
    fn kill_npcs(&self) -> &[i32] {
        &TRACED
    }
    fn quest_items(&self) -> &[i32] {
        &[YINS_TRACE, YINS_ENIGMATIC_TRACE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        after_the_journey(ctx)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33780-02.htm" | "33780-03.htm" => {}
            "33780-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33780-05.html" if ctx.is_cond(2) => {
                ctx.give_items(SCROLL_OF_ESCAPE_ISLE_OF_SOULS_HARBOR, 1);
                ctx.add_exp_and_sp(408_665_250, 98_079);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let pages = ["33780-01.htm", "33780-04a.html", "33780-05a.html"];
        daily_talk(self, ctx, pages, Some("33780-0.htm"))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.is_cond(1) {
            return;
        }
        let (item, needed, chance) = if TRACED[..3].contains(&ctx.npc_id) {
            (YINS_TRACE, 10, 5)
        } else {
            (YINS_ENIGMATIC_TRACE, 20, 10)
        };
        if ctx.quest_items_count(item) < needed && ctx.roll(100) < chance {
            ctx.give_items(item, 1);
            ctx.play_sound(quest_sounds::ITEMGET);
        }
        if ctx.quest_items_count(YINS_TRACE) >= 10
            && ctx.quest_items_count(YINS_ENIGMATIC_TRACE) >= 20
        {
            ctx.set_cond(2, true);
        }
    }
}

pub const REACTING_TO_A_CRISIS: &str = "Q00753_ReactingToACrisis";
const GOLEM_GENERATOR: i32 = 19296;
const BATTLE_GOLEM: i32 = 23269;
/// Patrol Fighter and Archer, Spicula Fighter and Archer; then the three who
/// may have a Golem Generator with them: Spicula Elite Captain, Spicula
/// Captain, Chief Scout.
const CRISIS_KILLS: [i32; 8] = [
    23270,
    23271,
    23272,
    23273,
    23274,
    23275,
    23276,
    GOLEM_GENERATOR,
];
const OFFICERS: [i32; 3] = [23274, 23275, 23276];
const RED_GATE_KEY: i32 = 36054;
const KEYS_NEEDED: i64 = 30;
const VERNAS_VACCINE: i32 = 36065;
/// Its skill: half a Golem Generator's HP.
const VACCINE: i32 = 9584;
const GENERATORS_DOWN: &str = "19296";
const GENERATORS_NEEDED: i32 = 5;
// NpcStringIds
const THE_GOLEM_GENERATOR_HAS_APPEARED: i32 = 1802298;
const USE_VACCINE_ON_GOLEM_GENERATOR: i32 = 539354;
/// `ExShowScreenMessage.TOP_CENTER`.
const TOP_CENTER: i32 = 2;

pub struct Q00753ReactingToACrisis;

impl QuestScript for Q00753ReactingToACrisis {
    fn id(&self) -> i32 {
        753
    }
    fn name(&self) -> &'static str {
        REACTING_TO_A_CRISIS
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00753_ReactingToACrisis"
    }
    fn start_npcs(&self) -> &[i32] {
        &[VERNA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[VERNA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &CRISIS_KILLS
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &[GOLEM_GENERATOR]
    }
    fn quest_items(&self) -> &[i32] {
        &[RED_GATE_KEY, VERNAS_VACCINE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        after_the_journey(ctx)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33796-02.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(VERNAS_VACCINE, 1);
                }
            }
            "33796-05.html" if ctx.is_cond(2) => {
                ctx.give_items(SCROLL_OF_ESCAPE_ISLE_OF_SOULS_HARBOR, 1);
                ctx.add_exp_and_sp(408_665_250, 98_079);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let pages = ["33796-01.htm", "33796-03.html", "33796-04.html"];
        daily_talk(self, ctx, pages, Some("33796-00.htm"))
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, _targets: &[i32]) {
        let (npc, player) = (ctx.npc, ctx.player);
        // Java asks whether the generator is the caster's target now
        // (`player.getTarget() == npc`), not whether the skill struck it.
        if skill_id == VACCINE && ctx.player_target() == Some(npc) && !ctx.is_oid_dead(npc) {
            let half = ctx.npc_max_hp(npc) * 0.5;
            ctx.npc_reduce_current_hp(npc, half, player);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        // With or without the quest.
        if OFFICERS.contains(&ctx.npc_id)
            && ctx.roll(100) < 10
            && let Some((x, y, z, _)) = ctx.npc_location(ctx.npc)
        {
            let at = (x + 30, y + 30, z, 0);
            ctx.add_spawn(GOLEM_GENERATOR, at, false, 60_000, 0);
            ctx.send_screen_message_npc_string(THE_GOLEM_GENERATOR_HAS_APPEARED, TOP_CENTER, 6000);
        }
        if !ctx.is_cond(1) {
            return;
        }
        if ctx.npc_id == GOLEM_GENERATOR {
            let kills = ctx.get_int(GENERATORS_DOWN);
            if kills < GENERATORS_NEEDED {
                ctx.set_var(GENERATORS_DOWN, (kills + 1).to_string());
            }
            let player = ctx.player;
            if let Some(at) = ctx.npc_location(player) {
                for _ in 0..4 {
                    if let Some(golem) = ctx.add_spawn(BATTLE_GOLEM, at, true, 70_000, 0) {
                        ctx.npc_attack_player_desire(golem, player);
                    }
                }
            }
        } else {
            ctx.give_item_randomly_without_npc(RED_GATE_KEY, 1, KEYS_NEEDED, 0.2, true);
        }
        if ctx.get_int(GENERATORS_DOWN) >= GENERATORS_NEEDED
            && ctx.quest_items_count(RED_GATE_KEY) >= KEYS_NEEDED
        {
            ctx.take_items(VERNAS_VACCINE, -1);
            ctx.set_cond(2, true);
        }
    }

    /// Java sends the count only with a generator's death, so it was gone
    /// after a relog.
    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        let kills = ctx.get_int(GENERATORS_DOWN);
        if !ctx.is_cond(1) || kills == 0 {
            return Vec::new();
        }
        vec![(USE_VACCINE_ON_GOLEM_GENERATOR, true, kills)]
    }
}
