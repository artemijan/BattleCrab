//! Good Day to Fly (10273) — port of
//! `dist/game/data/scripts/quests/Q10273_GoodDayToFly/`: Lekon turns the
//! player into a falcon or an owl to bring down five Vulture Riders over the
//! Seed of Destruction's sky. F176: the start button checks nothing; the
//! port checks level 75. F197: the falcon and owl buttons worked from any
//! state, so a player could take either form at will after the quest was
//! done; the port offers them only while it runs.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10273_GoodDayToFly";

const LEKON: i32 = 32557;
const MOBS: [i32; 2] = [
    22614, // Vulture Rider
    22615, // Vulture Rider
];
const MARK: i32 = 13856;
const AURA_BIRD_FALCON: i32 = 5982;
const AURA_BIRD_OWL: i32 = 5983;
const TRANSFORM: &str = "transform";
pub(in crate::scripts) const MIN_LEVEL: i32 = 75;

pub struct Q10273GoodDayToFly;

impl Q10273GoodDayToFly {
    fn take_form(ctx: &mut QuestCtx, skill: i32) {
        let player = ctx.player;
        ctx.apply_skill_effects(skill, 1, player, player);
    }
}

impl QuestScript for Q10273GoodDayToFly {
    fn id(&self) -> i32 {
        10273
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10273_GoodDayToFly"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LEKON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEKON]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }
    fn quest_items(&self) -> &[i32] {
        &[MARK]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        match event {
            "32557-06.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32557-09.html" | "32557-10.html" | "32557-13.html" if !ctx.is_started() => {
                return None;
            }
            "32557-09.html" => {
                ctx.set_var(TRANSFORM, "1".to_string());
                Self::take_form(ctx, AURA_BIRD_FALCON);
            }
            "32557-10.html" => {
                ctx.set_var(TRANSFORM, "2".to_string());
                Self::take_form(ctx, AURA_BIRD_OWL);
            }
            "32557-13.html" => match ctx.get_int(TRANSFORM) {
                1 => Self::take_form(ctx, AURA_BIRD_FALCON),
                2 => Self::take_form(ctx, AURA_BIRD_OWL),
                _ => {}
            },
            _ => {}
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() {
            return;
        }
        let count = ctx.quest_items_count(MARK);
        if ctx.is_cond(1) && count < 5 {
            ctx.give_items(MARK, 1);
            if count == 4 {
                ctx.set_cond(2, true);
            } else {
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let transform = ctx.get_int(TRANSFORM);
        let page = if ctx.is_completed() {
            "32557-0a.html"
        } else if ctx.is_created() {
            if ctx.player_level() < MIN_LEVEL {
                "32557-00.html"
            } else {
                "32557-01.htm"
            }
        } else if ctx.quest_items_count(MARK) >= 5 {
            match transform {
                1 => ctx.give_items(13553, 1),
                2 => ctx.give_items(13554, 1),
                _ => {}
            }
            ctx.give_items(13857, 1);
            ctx.add_exp_and_sp(25160, 2525);
            ctx.exit_quest(false, true);
            "32557-14.html"
        } else if transform == 0 {
            "32557-07.html"
        } else {
            "32557-11.html"
        };
        Some(page.to_string())
    }
}
