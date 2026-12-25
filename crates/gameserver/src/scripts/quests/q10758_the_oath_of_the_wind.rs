//! The Oath of the Wind (10758) — port of
//! `dist/game/data/scripts/quests/Q10758_TheOathOfTheWind/`: Pio summons a
//! Windima (for 3 min) for the player to beat.
//!
//! F167: Java's "Summon it, and do it right." button spawns another Windima
//! on every press, so a player could farm as many as they liked. Here a
//! press while the player's last Windima is still alive does nothing.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10751_winds_of_fate_encounters::ERTHEIA;

pub const QUEST_NAME: &str = "Q10758_TheOathOfTheWind";

// NPC
const PIO: i32 = 33963;
// Monster
const WINDIMA: i32 = 27522;

const MIN_LEVEL: i32 = 28;
const WINDIMA_SPAWN: (i32, i32, i32, i32) = (-93427, 89595, -3216, 0);
/// F167: the object id of the player's live Windima.
const WINDIMA_VAR: &str = "windima";
const ARGHH: i32 = 1802504;
const I_AM_LOYAL_TO_YOU_MASTER_OF_THE_WINDS: i32 = 1802621;

pub struct Q10758TheOathOfTheWind;

impl QuestScript for Q10758TheOathOfTheWind {
    fn id(&self) -> i32 {
        10758
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10758_TheOathOfTheWind"
    }
    fn start_npcs(&self) -> &[i32] {
        &[PIO]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[PIO]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[WINDIMA]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[WINDIMA]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() != ERTHEIA
            || ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q10757_quieting_the_storm::QUEST_NAME,
            )
        {
            return Some("33963-00.htm".to_string());
        }
        None
    }

    /// As in Java, the reward page shows even when its cond is not met.
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33963-01.htm" | "33963-02.htm" => {}
            "33963-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "SPAWN" => {
                if ctx.is_cond(1) && !self.windima_alive(ctx) {
                    let mob = ctx.add_spawn(WINDIMA, WINDIMA_SPAWN, true, 180_000, 0);
                    if let Some(mob) = mob {
                        ctx.set_var(WINDIMA_VAR, mob.to_string());
                        let player = ctx.player;
                        ctx.npc_attack_player_desire(mob, player);
                    }
                }
                return None;
            }
            "33963-06.html" => {
                if ctx.is_cond(2) {
                    ctx.give_story_quest_reward();
                    ctx.add_exp_and_sp(561645, 134);
                    ctx.exit_quest(false, true);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.npc_say(ARGHH);
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.has_qs() && ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
        ctx.npc_say(I_AM_LOYAL_TO_YOU_MASTER_OF_THE_WINDS);
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let html = if ctx.is_created() {
            "33963-01.htm".to_string()
        } else if ctx.is_started() {
            if ctx.is_cond(1) {
                "33963-04.html"
            } else {
                "33963-05.html"
            }
            .to_string()
        } else {
            ctx.already_completed_html()
        };
        Some(html)
    }
}

impl Q10758TheOathOfTheWind {
    /// F167: whether the Windima this player last summoned is still up.
    fn windima_alive(&self, ctx: &QuestCtx) -> bool {
        let oid = ctx.get_int(WINDIMA_VAR);
        oid != 0
            && !ctx.is_oid_dead(oid)
            && crate::game_loop::npc::npc_id_of(ctx.world, oid) == Some(WINDIMA)
    }
}
