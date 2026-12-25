//! Seven Signs, Girl of Doubt (10292) — port of
//! `dist/game/data/scripts/quests/Q10292_SevenSignsGirlOfDoubt/`: after 198,
//! from 81, Wood and Franz ([`crate::scripts::instances::ssq_hideout_of_the_dawn`]) send the
//! player to Elcadia in her tent ([`crate::scripts::instances::ssq_elcadias_tent`]), who asks
//! for ten marks, then for two creatures killed within a minute, then for
//! news of Embryo from Hardin.
//!
//! F176 on the start button. F209: one player's two creatures made Elcadia
//! busy in every tent; Franz's last button set the quest back to cond 2 at
//! any time; and Wood's page for a player who is done does not exist under
//! the name asked for. Round 9: the step buttons work only at the NPC whose
//! page carries them.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10292_SevenSignsGirlOfDoubt";

const HARDIN: i32 = 30832;
const WOOD: i32 = 32593;
const FRANZ: i32 = 32597;
const ELCADIA: i32 = 32784;
const ELCADIAS_MARK: i32 = 17226;
const MARK_COUNT: i64 = 10;
const FARM_BANDIT: i32 = 18906;
const BEAST_DEVOURER: i32 = 18907;
const CREATURE_OF_THE_DUSK1: i32 = 27422;
const CREATURE_OF_THE_DUSK2: i32 = 27424;
const MIN_LEVEL: i32 = 81;
const CREATURE_TIME_MS: u64 = 60_000;
/// How many of the two creatures have fallen.
const FELLED: &str = "ex";

pub struct Q10292SevenSignsGirlOfDoubt;

/// Whether the creatures are loose in the player's tent.
fn under_test(ctx: &QuestCtx) -> bool {
    let world = ctx.player_instance();
    [CREATURE_OF_THE_DUSK1, CREATURE_OF_THE_DUSK2]
        .iter()
        .any(|id| !ctx.instance_alive_npcs(world, *id).is_empty())
}

impl QuestScript for Q10292SevenSignsGirlOfDoubt {
    fn id(&self) -> i32 {
        10292
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10292_SevenSignsGirlOfDoubt"
    }
    fn start_npcs(&self) -> &[i32] {
        &[WOOD]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[WOOD, FRANZ, ELCADIA, HARDIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            FARM_BANDIT,
            BEAST_DEVOURER,
            CREATURE_OF_THE_DUSK1,
            CREATURE_OF_THE_DUSK2,
        ]
    }
    fn quest_items(&self) -> &[i32] {
        &[ELCADIAS_MARK]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL
            || !ctx.other_quest_completed(
                crate::scripts::quests::q00198_seven_signs_embryo::QUEST_NAME,
            ))
        .then(|| "32593-03.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let cond = ctx.cond();
        let marks = cond == 4 && ctx.quest_items_count(ELCADIAS_MARK) >= MARK_COUNT;
        // Java takes a step's button at any NPC; each belongs to the NPC
        // whose page carries it.
        let at_elcadia = ctx.npc_id == ELCADIA;
        match event {
            "32593-04.htm" | "32593-06.htm" | "32597-02.html" | "32597-06.html" => {}
            "32593-05.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "32597-07.html" if cond == 1 && ctx.npc_id == FRANZ => ctx.set_cond(2, true),
            "32784-02.html" if cond == 2 => {}
            "32784-03.html" if cond == 2 && at_elcadia => ctx.set_cond(3, true),
            "32784-06.html" if marks => ctx.play_sound(quest_sounds::MIDDLE),
            "32784-08.html" if marks && at_elcadia => {
                ctx.take_items(ELCADIAS_MARK, MARK_COUNT);
                ctx.set_cond(5, true);
            }
            "32784-12.html" | "32784-13.html" if cond == 6 => {}
            "32784-14.html" if cond == 6 && at_elcadia => ctx.set_cond(7, true),
            "SPAWN" => {
                if cond == 5 && at_elcadia && !under_test(ctx) {
                    ctx.unset(FELLED);
                    let world = ctx.npc_instance();
                    for (id, at) in [
                        (CREATURE_OF_THE_DUSK1, (89440, -238016, -9632, 335)),
                        (CREATURE_OF_THE_DUSK2, (89524, -238131, -9632, 56)),
                    ] {
                        ctx.add_spawn(id, at, false, CREATURE_TIME_MS, world);
                    }
                }
                return None;
            }
            "30832-02.html" if cond == 7 && ctx.npc_id == HARDIN => ctx.set_cond(8, true),
            "30832-03.html" if cond == 8 => {}
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if matches!(ctx.npc_id, FARM_BANDIT | BEAST_DEVOURER) {
            if ctx.retarget_random_party_member(3, 3)
                && ctx.give_item_randomly(ELCADIAS_MARK, 1, MARK_COUNT, 1.0, true)
            {
                ctx.set_cond(4, true);
            }
        } else if ctx.has_qs() && ctx.is_cond(5) {
            let felled = ctx.get_int(FELLED) + 1;
            ctx.set_var(FELLED, felled.to_string());
            if felled == 2 {
                ctx.unset(FELLED);
                ctx.set_cond(6, true);
            }
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match (ctx.npc_id, ctx.cond()) {
            (WOOD, _) if ctx.is_completed() => "32593-02.htm",
            (WOOD, _) if ctx.is_created() => "32593-01.htm",
            (WOOD, _) => "32593-07.html",
            (FRANZ, 1) => "32597-01.html",
            (FRANZ, 2) => "32597-03.html",
            (ELCADIA, 2) => "32784-01.html",
            (ELCADIA, 3) => "32784-04.html",
            (ELCADIA, 4) if ctx.quest_items_count(ELCADIAS_MARK) >= MARK_COUNT => {
                ctx.play_sound(quest_sounds::MIDDLE);
                "32784-05.html"
            }
            (ELCADIA, 5) if under_test(ctx) => "32784-17.html",
            (ELCADIA, 5) => "32784-07.html",
            (ELCADIA, 6) => "32784-11.html",
            (ELCADIA, 7) => "32784-15.html",
            (ELCADIA, 8) if ctx.is_subclass_active() => "32784-18.html",
            (ELCADIA, 8) => {
                ctx.add_exp_and_sp(10_000_000, 1_000_000);
                ctx.exit_quest(false, true);
                "32784-16.html"
            }
            (HARDIN, 7) => "30832-01.html",
            (HARDIN, 8) => "30832-04.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
