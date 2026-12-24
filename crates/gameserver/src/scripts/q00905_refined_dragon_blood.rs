//! Refined Dragon Blood (905) — port of
//! `dist/game/data/scripts/quests/Q00905_RefinedDragonBlood/`: Ten unrefined
//! bloods of each kind from the Dragon Valley for a Separated Soul, who
//! refines one, daily, from 85. F176 on the start button. F237: the refined
//! blood was to be had at any step.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const SEPARATED_SOULS: [i32; 8] = [32864, 32865, 32866, 32867, 32868, 32869, 32870, 32891];
const UNREFINED_RED_DRAGON_BLOOD: i32 = 21913;
const UNREFINED_BLUE_DRAGON_BLOOD: i32 = 21914;
const REFINED_RED_DRAGON_BLOOD: i32 = 21903;
const REFINED_BLUE_DRAGON_BLOOD: i32 = 21904;
const MIN_LEVEL: i32 = 85;

const MONSTERS: [i32; 10] = [
    22844, 22845, 22846, 22847, 22848, 22849, 22850, 22851, 22852, 22853,
];
const DRAGON_BLOOD_COUNT: i64 = 10;
pub struct Q00905RefinedDragonBlood;

impl QuestScript for Q00905RefinedDragonBlood {
    fn id(&self) -> i32 {
        905
    }

    fn name(&self) -> &'static str {
        "Q00905_RefinedDragonBlood"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00905_RefinedDragonBlood"
    }

    fn start_npcs(&self) -> &[i32] {
        &SEPARATED_SOULS
    }

    fn talk_npcs(&self) -> &[i32] {
        &SEPARATED_SOULS
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[UNREFINED_RED_DRAGON_BLOOD, UNREFINED_BLUE_DRAGON_BLOOD]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "32864-02.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // Round 22: every button wants level 85, the pay ones too, as in
        // Java.
        if !ctx.has_qs() || ctx.player_level() < MIN_LEVEL {
            return None;
        }
        match event {
            "32864-04.htm" | "32864-09.html" | "32864-10.html" => {}
            "32864-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32864-11.html" if ctx.is_cond(2) => {
                ctx.give_items(REFINED_RED_DRAGON_BLOOD, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            "32864-12.html" if ctx.is_cond(2) => {
                ctx.give_items(REFINED_BLUE_DRAGON_BLOOD, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            if !ctx.is_now_available() {
                return Some("32864-03.html".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "32864-01.htm",
            (_, 1) if ctx.is_started() => "32864-06.html",
            (_, _) if ctx.is_started() && ctx.get_int("wait") == 1 => "32864-08.html",
            (_, _) if ctx.is_started() => {
                ctx.set_var("wait", "1");
                "32864-07.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.check_if_in_range(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            let blood = if (22847..=22851).contains(&ctx.npc_id) {
                UNREFINED_RED_DRAGON_BLOOD
            } else {
                UNREFINED_BLUE_DRAGON_BLOOD
            };
            if !ctx.is_cond(1) || ctx.quest_items_count(blood) >= DRAGON_BLOOD_COUNT {
                continue;
            }
            ctx.give_items(blood, 1);
            if ctx.quest_items_count(UNREFINED_RED_DRAGON_BLOOD) >= DRAGON_BLOOD_COUNT
                && ctx.quest_items_count(UNREFINED_BLUE_DRAGON_BLOOD) >= DRAGON_BLOOD_COUNT
            {
                ctx.set_cond(2, true);
            } else {
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
    }
}
