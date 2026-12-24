//! Recertification of Value (482) — port of
//! `dist/game/data/scripts/quests/Q00482_RecertificationOfValue/`, the daily
//! repeat of 10353: Rieyi (33406) sends the player back to Kyuori for ten
//! more Tower of Insolence kills, and buffs or teleports them on request.
//!
//! Neither NPC spawns anywhere in Salvation's data (see 10353).
//!
//! F180: the Java script cannot be finished. Rieyi offers nothing to a
//! player without a state; the hunt counts only before Kyuori's go-ahead,
//! each monster kind on its own, and never reaches its last step (it checks
//! for ten inside the branch for fewer than ten); Kyuori's waiting page reads
//! the count of one kind only; her talk at the last step shows the reward
//! page without the reward, and her reward button checks no step. Rieyi's
//! "once a day" and offer pages are swapped, and her buffs land on herself.
//! The port: Rieyi offers the quest, the ten kills of any kind count after
//! Kyuori's go-ahead, Kyuori pays at the last step only, and the buffs go to
//! the player and their summons. Round 22: Kyuori's `04` page opens, her
//! buttons answer at her only, and the offer after the reset checks the
//! start conditions.

use super::q10353_certification_of_value::{
    DUMMY_MONSTER, KYUORI, TOKEN_OF_INSOLENCE_TOWER, TOWER_OF_INSOLENCE_MONSTERS,
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q00482_RecertificationOfValue";

const RIEYI: i32 = 33406;
const WARRIOR_BUFFS: [i32; 6] = [4322, 4323, 5637, 4324, 4325, 4326];
const MAGE_BUFFS: [i32; 7] = [4322, 4323, 5637, 4328, 4329, 4330, 4331];
const SUMMON_BUFFS: [i32; 10] = [4322, 4323, 5637, 4324, 4325, 4326, 4328, 4329, 4330, 4331];
const HASTE: i32 = 4327;
const HASTE2: i32 = 5632;
const CUBIC: i32 = 4338;
const TOWER_OF_INSOLENCE: (i32, i32, i32) = (114312, 13413, -5096);

const MIN_LEVEL: i32 = 48;
const KILL_COUNT_VAR: &str = "KillCount";

pub struct Q00482RecertificationOfValue;

fn reward(ctx: &mut QuestCtx) {
    ctx.exit_quest_type(QuestType::Daily, true);
    ctx.add_exp_and_sp(1_500_000, 360);
    ctx.give_items(TOKEN_OF_INSOLENCE_TOWER, 1);
}

/// The haste a level gets: 4327 at 6–39, 5632 at 40–75.
fn haste_for(level: i32) -> Option<i32> {
    match level {
        6..=39 => Some(HASTE),
        40..=75 => Some(HASTE2),
        _ => None,
    }
}

impl QuestScript for Q00482RecertificationOfValue {
    fn id(&self) -> i32 {
        482
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00482_RecertificationOfValue"
    }
    fn start_npcs(&self) -> &[i32] {
        &[RIEYI]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[RIEYI, KYUORI]
    }
    fn kill_npcs(&self) -> &[i32] {
        &TOWER_OF_INSOLENCE_MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let ready = ctx.player_level() >= MIN_LEVEL
            && ctx.other_quest_completed(super::q10353_certification_of_value::QUEST_NAME);
        (!ready).then(|| "liason_starter2_q0482_02.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let level = ctx.player_level();
        match event {
            "liason_starter2_q0482_05.htm"
            | "liason_starter2_q0482_06.htm"
            | "liason_starter2_q0482_07.htm" => Some(event.to_string()),
            "liason_starter2_q0482_08.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.set_memo_state(1);
                }
                Some(event.to_string())
            }
            // J, fixed: Kyuori's `02` page links to `04`, which Java's switch
            // does not list, so the button closed the window.
            "oman_cuori_q0482_04.htm" if ctx.npc_id == KYUORI => Some(event.to_string()),
            "oman_cuori_q0482_02.htm"
                if ctx.npc_id == KYUORI && ctx.is_started() && ctx.is_cond(1) =>
            {
                ctx.set_cond(2, true);
                ctx.set_memo_state(2);
                Some(event.to_string())
            }
            "oman_cuori_q0482_07.htm"
                if ctx.npc_id == KYUORI && ctx.is_started() && ctx.is_cond(3) =>
            {
                reward(ctx);
                Some(event.to_string())
            }
            "EXIT" if ctx.npc_id == RIEYI => {
                let (x, y, z) = TOWER_OF_INSOLENCE;
                ctx.teleport_to(x, y, z);
                None
            }
            "BUFF_PLAYER" if ctx.npc_id == RIEYI => {
                let player = ctx.player;
                if ctx.is_in_category("MAGE_GROUP") {
                    for skill in MAGE_BUFFS {
                        ctx.npc_trigger_cast(player, skill, 1);
                    }
                    if (16..=34).contains(&level) {
                        ctx.npc_trigger_cast(player, CUBIC, 1);
                    }
                } else {
                    for skill in WARRIOR_BUFFS {
                        ctx.npc_trigger_cast(player, skill, 1);
                    }
                    if let Some(haste) = haste_for(level) {
                        ctx.npc_trigger_cast(player, haste, 1);
                    }
                }
                None
            }
            "BUFF_SUMMON" if ctx.npc_id == RIEYI => {
                let mut summons = crate::game_loop::servitor::servitors_of(ctx.world, ctx.player);
                summons.extend(crate::game_loop::servitor::pet_of(ctx.world, ctx.player));
                for summon in summons {
                    for skill in SUMMON_BUFFS {
                        ctx.npc_trigger_cast(summon, skill, 1);
                    }
                    if let Some(haste) = haste_for(level) {
                        ctx.npc_trigger_cast(summon, haste, 1);
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                let page = if ctx.npc_id == RIEYI {
                    "liason_starter2_q0482_03.htm"
                } else {
                    "oman_cuori_q0482_03.htm"
                };
                return Some(page.to_string());
            }
            ctx.set_state(crate::model::quest::state::CREATED);
            // The offer after the reset reads the start conditions, as the
            // dispatcher does for every other new quest (round 7's 764).
            if ctx.npc_id == RIEYI
                && let Some(html) = self.start_condition_html(ctx)
            {
                return Some(html);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (RIEYI, 0) => Some("liason_starter2_q0482_01.htm"),
            (RIEYI, _) => Some("liason_starter2_q0482_09.htm"),
            (_, 1) => Some("oman_cuori_q0482_01.htm"),
            (_, 2) if ctx.get_int(KILL_COUNT_VAR) < 1 => Some("oman_cuori_q0482_05.htm"),
            (_, 2) => Some("oman_cuori_q0482_06.htm"),
            (_, 3) => {
                reward(ctx);
                Some("oman_cuori_q0482_07.htm")
            }
            _ => None,
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(2) {
            return;
        }
        let count = ctx.get_int(KILL_COUNT_VAR) + 1;
        ctx.set_var(KILL_COUNT_VAR, count.to_string());
        if count >= 10 {
            ctx.set_cond(3, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(2) {
            return Vec::new();
        }
        vec![(DUMMY_MONSTER, false, ctx.get_int(KILL_COUNT_VAR))]
    }
}
