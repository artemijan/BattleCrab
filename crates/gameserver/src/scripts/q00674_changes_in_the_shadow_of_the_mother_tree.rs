//! Changes In The Shadow Of The Mother Tree (674) — port of
//! `dist/game/data/scripts/quests/Q00674_ChangesInTheShadowOfTheMotherTree/`:
//! The creatures under the Mother Tree for Ceriel, paid by Nerupa, more for
//! those the Mother Tree Guardians trust, daily, from 103. F176 on the start
//! button. F237: the larger missions could be taken by a forged button, or
//! changed for another once under way.

use crate::game_loop::character::faction::Faction;
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const CERIEL: i32 = 34415;
const NERUPA: i32 = 34412;
const MONSTERS: [i32; 9] = [
    24118, 24120, 24122, 24124, 24126, 24139, 24140, 24141, 24142,
];
const BASIC_SUPPLY_BOX: i32 = 48397;
const INTERMEDIATE_SUPPLY_BOX: i32 = 48398;
const ADVANCED_SUPPLY_BOX: i32 = 48399;
const MIN_LEVEL: i32 = 103;
const ELIMINATE_THE_GIANT: i32 = 92411;

fn trust(ctx: &QuestCtx) -> i32 {
    ctx.faction_level(Faction::MotherTreeGuardians)
}
fn missions(ctx: &QuestCtx) -> &'static str {
    match trust(ctx) {
        ..6 => "34415-04.htm",
        6..7 => "34415-04a.htm",
        _ => "34415-04b.htm",
    }
}
const KILLED: &str = "AncientGhosts";
pub struct Q00674ChangesInTheShadowOfTheMotherTree;

impl QuestScript for Q00674ChangesInTheShadowOfTheMotherTree {
    fn id(&self) -> i32 {
        674
    }

    fn name(&self) -> &'static str {
        "Q00674_ChangesInTheShadowOfTheMotherTree"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00674_ChangesInTheShadowOfTheMotherTree"
    }

    fn start_npcs(&self) -> &[i32] {
        &[CERIEL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[CERIEL, NERUPA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "34415-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "34415-02.htm" | "34415-03.htm" | "34415-04.htm" | "34415-04a.htm"
            | "34415-04b.htm" | "34415-06.html" | "34415-06a.html" | "34415-06b.html" => {}
            "select_mission" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                return Some(missions(ctx).to_string());
            }
            "return" => {
                return Some(missions(ctx).to_string());
            }
            "34415-07.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, true);
            }
            "34415-07a.html" if ctx.is_cond(1) && trust(ctx) >= 6 => {
                ctx.set_cond(3, true);
            }
            "34415-07b.html" if ctx.is_cond(1) && trust(ctx) >= 7 => {
                ctx.set_cond(4, true);
            }
            "34412-10.html" if ctx.cond() > 4 => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let size = ctx.cond() - 4;
                let (rare, some, most) = match size {
                    1 => (
                        ADVANCED_SUPPLY_BOX,
                        INTERMEDIATE_SUPPLY_BOX,
                        BASIC_SUPPLY_BOX,
                    ),
                    2 => (
                        ADVANCED_SUPPLY_BOX,
                        BASIC_SUPPLY_BOX,
                        INTERMEDIATE_SUPPLY_BOX,
                    ),
                    _ => (
                        BASIC_SUPPLY_BOX,
                        INTERMEDIATE_SUPPLY_BOX,
                        ADVANCED_SUPPLY_BOX,
                    ),
                };
                let prize = match ctx.roll(100) {
                    ..2 => rare,
                    2..20 => some,
                    _ => most,
                };
                ctx.give_items(prize, 1);
                ctx.add_exp_and_sp(
                    27_191_624_760 * i64::from(size),
                    27_191_610 * i64::from(size),
                );
                ctx.add_faction_points(Faction::MotherTreeGuardians, 100 * size);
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
                return Some(ctx.already_completed_daily_html());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (CERIEL, _) if ctx.is_created() => "34415-01.htm",
            (CERIEL, 1) if ctx.is_started() => missions(ctx),
            (CERIEL, 2) if ctx.is_started() => "34415-08.html",
            (CERIEL, 3) if ctx.is_started() => "34415-08a.html",
            (CERIEL, 4) if ctx.is_started() => "34415-08b.html",
            (NERUPA, 5) if ctx.is_started() => "34412-09.html",
            (NERUPA, 6) if ctx.is_started() => "34412-09.html",
            (NERUPA, 7) if ctx.is_started() => "34412-09.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        let cond = ctx.cond();
        if !(2..=4).contains(&cond) {
            return;
        }
        let killed = ctx.get_int(KILLED) + 1;
        ctx.set_var(KILLED, killed.to_string());
        // Java plays the item sound for every one, and the step's on top
        // at the last.
        ctx.play_sound(quest_sounds::ITEMGET);
        if killed >= (cond - 1) * 200 {
            ctx.set_cond(cond + 3, true);
        }
        ctx.send_npc_log_list();
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.cond() < 2 {
            return Vec::new();
        }
        vec![(ELIMINATE_THE_GIANT, true, ctx.get_int(KILLED))]
    }
}
