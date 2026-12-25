//! Life Energy Repository (10710) — port of
//! `dist/game/data/scripts/quests/Q10710_LifeEnergyRepository/`: after 10406,
//! Shuvann sends the player to blow up the Life Energy Repository near the
//! Devastated Castle; five embryos rush to defend it.
//!
//! F190: Java names the repository 33961, the Magic Circle Control Device
//! of 10709, so the repository (33962) — whose page carries the "action"
//! button — was not the quest's NPC, and the control device listed a quest
//! it had nothing for. The port uses 33962 and takes "action" only from it.
//! F176: the start button checks nothing; the port checks level and 10406.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q10710_LifeEnergyRepository";

const SHUVANN: i32 = 33867;
const LIFE_ENERGY: i32 = 33962;
const EMBRYO: i32 = 27521;
const FRAGMENT: i32 = 39512;
const EMBRYO_LOC: [(i32, i32, i32); 5] = [
    (177832, -14365, -2464),
    (177531, -14191, -2464),
    (177746, -14364, -2464),
    (177658, -14223, -2464),
    (177555, -14281, -2464),
];
const MIN_LEVEL: i32 = 61;
const MAX_LEVEL: i32 = 65;
const THE_REPOSITORY_IS_ATTACKED_FIGHT_FIGHT: i32 = 1802496;

pub struct Q10710LifeEnergyRepository;

impl QuestScript for Q10710LifeEnergyRepository {
    fn id(&self) -> i32 {
        10710
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10710_LifeEnergyRepository"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SHUVANN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SHUVANN, LIFE_ENERGY]
    }
    fn quest_items(&self) -> &[i32] {
        &[FRAGMENT]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "33867-08.htm") {
            return Some(html);
        }
        (!ctx.other_quest_completed(
            crate::scripts::quests::q10406_before_darkness_bears_fruit::QUEST_NAME,
        ))
        .then(|| "33867-08.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "action" {
            if ctx.npc_id != LIFE_ENERGY {
                return None;
            }
            if !(ctx.has_qs() && ctx.is_started() && ctx.is_cond(1)) {
                return Some("33962.html".to_string());
            }
            ctx.set_cond(2, true);
            ctx.give_items(FRAGMENT, 1);
            let player = ctx.player;
            for (x, y, z) in EMBRYO_LOC {
                if let Some(embryo) = ctx.add_spawn(EMBRYO, (x, y, z, 0), false, 120_000, 0) {
                    ctx.npc_say_of(embryo, THE_REPOSITORY_IS_ATTACKED_FIGHT_FIGHT);
                    ctx.npc_attack_player_desire(embryo, player);
                }
            }
            return None;
        }
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33867-02.htm" | "33867-03.htm" => {}
            "33867-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "33867-07.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(15207327, 750);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.npc_id != SHUVANN {
            return Some(ctx.no_quest_html());
        }
        Some(if ctx.is_created() {
            "33867-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33867-05.html"
            } else {
                "33867-06.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        })
    }
}
