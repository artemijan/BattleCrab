//! Blacksmith's Soul - 2 (10356) — port of
//! `dist/game/data/scripts/quests/Q10356_BlacksmithsSoul2/`: an improved
//! shadow ingot and a shadow weapon given up for Mammon's research, and the
//! research weapon brought to +7, once, from 99 after part 1. F176 on the
//! start button. F237: every shadow weapon the player owned was taken away as
//! a quest item when the quest ended or was dropped, and the buttons worked at
//! any step.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const BLACKSMITH_MAMMON: i32 = 31126;
const SHADAI: i32 = 32347;
const ISHUMA: i32 = 32615;
const IMPROVED_SHADOW_INGOT: i32 = 47896;
const RESEARCH_SHADOW_WEAPON: i32 = 47890;
const SHADOW_CRYSTAL: i32 = 47899;
const MAIN_LEVEL: i32 = 99;
const BRING_SHADOW_WEAPON: i32 = 535605;
const ENCHANT_THE_RESEARCH_WEAPON: i32 = 535606;

const SHADOW_WEAPONS: [i32; 10] = [
    46317, 46318, 46319, 46320, 46321, 46322, 46323, 46324, 46325, 46326,
];
const RESEARCH_ENCHANT: i32 = 7;
fn research_done(ctx: &QuestCtx) -> bool {
    ctx.item_enchant_level(RESEARCH_SHADOW_WEAPON)
        .is_some_and(|level| level >= RESEARCH_ENCHANT)
}
/// `SHADOW_WEAPON_n`: the weapon's place in the list.
fn weapon(event: &str) -> Option<i32> {
    let n: usize = event.strip_prefix("SHADOW_WEAPON_")?.parse().ok()?;
    SHADOW_WEAPONS.get(n.checked_sub(1)?).copied()
}
pub struct Q10356BlacksmithsSoul2;

impl QuestScript for Q10356BlacksmithsSoul2 {
    fn id(&self) -> i32 {
        10356
    }

    fn name(&self) -> &'static str {
        "Q10356_BlacksmithsSoul2"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10356_BlacksmithsSoul2"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BLACKSMITH_MAMMON]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BLACKSMITH_MAMMON, SHADAI, ISHUMA]
    }

    fn quest_items(&self) -> &[i32] {
        &[IMPROVED_SHADOW_INGOT, RESEARCH_SHADOW_WEAPON]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if !ctx.other_quest_completed("Q10355_BlacksmithsSoul1") {
            Some("31126-02.htm".to_string())
        } else if ctx.player_level() < MAIN_LEVEL {
            Some(ctx.no_quest_html())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31126-01.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31126-04.htm" if ctx.is_cond(1) => {
                if !(ctx.quest_items_count(IMPROVED_SHADOW_INGOT) > 0) {
                    return Some("31126-03r.htm".to_string());
                }
                ctx.take_items(IMPROVED_SHADOW_INGOT, 1);
                ctx.set_cond(2, false);
            }
            "RESEARCH_SHADOW_WEAPON7" if ctx.is_cond(4) => {
                if !research_done(ctx) {
                    return Some("31126-08.htm".to_string());
                }
                ctx.take_items(RESEARCH_SHADOW_WEAPON, -1);
                ctx.give_items(SHADOW_CRYSTAL, 2);
                ctx.set_cond(5, true);
                return None;
            }
            other if ctx.is_cond(2) => {
                let weapon = weapon(other)?;
                if !(ctx.quest_items_count(weapon) > 0) {
                    return None;
                }
                ctx.take_items(weapon, 1);
                ctx.give_items(RESEARCH_SHADOW_WEAPON, 1);
                ctx.set_cond(3, true);
                return Some("31126-06.htm".to_string());
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (BLACKSMITH_MAMMON, _) if ctx.is_created() => "31126-00.htm",
            (BLACKSMITH_MAMMON, 1) if ctx.is_started() => "31126-03.htm",
            (BLACKSMITH_MAMMON, 2) if ctx.is_started() => "31126-05.htm",
            (BLACKSMITH_MAMMON, 3) if ctx.is_started() => {
                ctx.set_cond(4, true);
                "31126-08.htm"
            }
            (BLACKSMITH_MAMMON, 4) if ctx.is_started() => {
                if ctx.quest_items_count(RESEARCH_SHADOW_WEAPON) > 0 {
                    "31126-07.htm"
                } else {
                    ctx.give_items(RESEARCH_SHADOW_WEAPON, 1);
                    "31126-06.htm"
                }
            }
            (BLACKSMITH_MAMMON, 6) if ctx.is_started() => {
                ctx.add_exp_and_sp(32_958_000_000, 29_662_200);
                ctx.exit_quest(false, true);
                "31126-09.htm"
            }
            (SHADAI, 5) if ctx.is_started() && (ctx.quest_items_count(SHADOW_CRYSTAL) > 0) => {
                ctx.take_items(SHADOW_CRYSTAL, -1);
                ctx.set_cond(6, true);
                "32347-00.htm"
            }
            (ISHUMA, 5) if ctx.is_started() && (ctx.quest_items_count(SHADOW_CRYSTAL) > 0) => {
                ctx.take_items(SHADOW_CRYSTAL, -1);
                ctx.set_cond(6, true);
                "32615-00.htm"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.is_cond(2)
            && SHADOW_WEAPONS
                .iter()
                .any(|&weapon| ctx.quest_items_count(weapon) > 0)
        {
            return vec![(BRING_SHADOW_WEAPON, true, 1)];
        }
        if ctx.is_cond(4) && research_done(ctx) {
            return vec![(ENCHANT_THE_RESEARCH_WEAPON, true, 1)];
        }
        Vec::new()
    }
}
