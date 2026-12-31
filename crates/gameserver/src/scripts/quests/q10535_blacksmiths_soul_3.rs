//! Blacksmith's Soul - 3 (10535) — port of
//! `dist/game/data/scripts/quests/Q10535_BlacksmithsSoul3/`: 500 crystals from
//! Hellbound and 500 ores from the Giant's Cave, for Shadai and Ishuma in
//! Mammon's name, with the party near the kill, once, from 99 after part 2.
//! F237: Java's two lists of monsters end where they say, its step numbers are
//! kept.

use crate::game_loop::quests::tables::{
    Cond::{Finished, MinLevel},
    NO_QUEST, StartRule,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

const BLACKSMITH_MAMMON: i32 = 31126;
const SHADAI: i32 = 32347;
const ISHUMA: i32 = 32615;
const HELL_MONSTERS: [i32; 10] = [
    23386, 23387, 23388, 23384, 23385, 23399, 23398, 23397, 23395, 23396,
];
const OREWITH_GIANTS_ENERGY: i32 = 47892;
const CRYSTAL_WITH_MAGOCAL_POWER: i32 = 47891;
const ENCHANTED_SHADOW_INGOT: i32 = 47886;
const MAIN_LEVEL: i32 = 99;

const NEEDED: i64 = 500;
const KILL_RANGE: i32 = 1000;

/// Who may take the quest.
const START: &[StartRule] = &[
    (Finished("Q10356_BlacksmithsSoul2"), NO_QUEST),
    (MinLevel(MAIN_LEVEL), NO_QUEST),
];

const KILL_NPCS: &[i32] = &[
    23386, 23387, 23388, 23384, 23385, 23399, 23398, 23397, 23395, 23396, 23727, 23728, 23729,
];

pub struct Q10535BlacksmithsSoul3;

impl QuestScript for Q10535BlacksmithsSoul3 {
    fn id(&self) -> i32 {
        10535
    }

    fn name(&self) -> &'static str {
        "Q10535_BlacksmithsSoul3"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10535_BlacksmithsSoul3"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BLACKSMITH_MAMMON]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BLACKSMITH_MAMMON, SHADAI, ISHUMA]
    }

    fn kill_npcs(&self) -> &[i32] {
        KILL_NPCS
    }

    fn quest_items(&self) -> &[i32] {
        &[OREWITH_GIANTS_ENERGY, CRYSTAL_WITH_MAGOCAL_POWER]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (BLACKSMITH_MAMMON, _) if ctx.is_created() => {
                if let Some(refusal) = self.start_condition_html(ctx) {
                    return Some(refusal);
                }
                ctx.start_quest();
                "31126-00.htm"
            }
            (BLACKSMITH_MAMMON, 1) if ctx.is_started() => "31126-00.htm",
            (BLACKSMITH_MAMMON, 9) if ctx.is_started() => {
                ctx.add_exp_and_sp(40_346_120_829, 36_311_508);
                ctx.give_items(ENCHANTED_SHADOW_INGOT, 1);
                ctx.exit_quest(false, true);
                "31126-01.htm"
            }
            (SHADAI, 7)
                if ctx.is_started()
                    && ctx.quest_items_count(CRYSTAL_WITH_MAGOCAL_POWER) >= NEEDED
                    && ctx.quest_items_count(OREWITH_GIANTS_ENERGY) >= NEEDED =>
            {
                ctx.take_items(CRYSTAL_WITH_MAGOCAL_POWER, -1);
                ctx.set_cond(8, true);
                "32347-00.htm"
            }
            (ISHUMA, 8)
                if ctx.is_started() && ctx.quest_items_count(OREWITH_GIANTS_ENERGY) >= NEEDED =>
            {
                ctx.take_items(OREWITH_GIANTS_ENERGY, -1);
                ctx.set_cond(9, true);
                "32615-00.htm"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        for player in ctx.players_for_each(true, false) {
            ctx.retarget(player);
            if !ctx.is_cond(1) || !ctx.in_range_of_npc(player, KILL_RANGE, true) {
                continue;
            }
            let item = if HELL_MONSTERS.contains(&ctx.npc_id) {
                CRYSTAL_WITH_MAGOCAL_POWER
            } else {
                OREWITH_GIANTS_ENERGY
            };
            if ctx.quest_items_count(item) < NEEDED {
                ctx.give_items(item, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if ctx.quest_items_count(CRYSTAL_WITH_MAGOCAL_POWER) >= NEEDED
                && ctx.quest_items_count(OREWITH_GIANTS_ENERGY) >= NEEDED
            {
                ctx.set_cond(7, true);
            }
        }
    }
}
