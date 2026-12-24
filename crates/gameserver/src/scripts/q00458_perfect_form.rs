//! Perfect Form (458) — port of
//! `dist/game/data/scripts/quests/Q00458_PerfectForm/`: Forty of the Beast
//! Farm's fattened animals for Kelleyia, who pays by how many fell to an
//! over-hit, daily, from 82. F176 on the start button.

use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::model::quest::state;
use crate::network::server_packets::quest_sounds;

const KELLEYIA: i32 = 32768;
const ICARUS_WEAPON_RECIPES: [i32; 9] = [
    10373, 10374, 10375, 10376, 10377, 10378, 10379, 10380, 10381,
];
const ICARUS_WEAPON_PIECES: [i32; 9] = [
    10397, 10398, 10399, 10400, 10401, 10402, 10403, 10404, 10405,
];

const GOLDEN_SPICE: i32 = 15482;
const CRYSTAL_SPICE: i32 = 15483;
/// The animals at their fattest; the younger one's id is one less.
const ANIMALS: [i32; 4] = [18879, 18886, 18893, 18900];
const OF_EACH: i32 = 10;
fn verdict(ctx: &mut QuestCtx, counter: &str, page: i32, great: i32, fair: i32) -> String {
    let number = ctx.get_int(counter);
    let rank = if number >= great {
        "a"
    } else if number >= fair {
        "b"
    } else {
        "c"
    };
    ctx.get_htm(&format!("32768-{page}{rank}.html"))
        .replace("<?number?>", &number.to_string())
}
fn add_one(ctx: &mut QuestCtx, counter: &str) {
    let number = ctx.get_int(counter) + 1;
    ctx.set_var(counter, number.to_string());
}
pub struct Q00458PerfectForm;

impl QuestScript for Q00458PerfectForm {
    fn id(&self) -> i32 {
        458
    }

    fn name(&self) -> &'static str {
        "Q00458_PerfectForm"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00458_PerfectForm"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KELLEYIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KELLEYIA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[18878, 18879, 18885, 18886, 18892, 18893, 18899, 18900]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() <= 81).then(|| "32768-00.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32768-02.html" | "32768-03.html" | "32768-04.html" | "32768-05.html"
            | "32768-06.htm" | "32768-07.htm" | "32768-08.htm" | "32768-09.htm" => {}
            "32768-10.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "results1" if ctx.is_cond(2) => {
                return Some(verdict(ctx, "overhitsTotal", 14, 35, 10));
            }
            "results2" if ctx.is_cond(2) => {
                return Some(verdict(ctx, "overhitsCritical", 15, 30, 5));
            }
            "results3" if ctx.is_cond(2) => {
                return Some(verdict(ctx, "overhitsConsecutive", 16, 20, 7));
            }
            "32768-17.html" if ctx.is_cond(2) => {
                let in_a_row = ctx.get_int("overhitsConsecutive");
                let pick = ctx.roll(ICARUS_WEAPON_PIECES.len() as i32) as usize;
                if in_a_row >= 20 {
                    ctx.reward_items(ICARUS_WEAPON_RECIPES[pick], 1);
                } else if in_a_row >= 7 {
                    ctx.reward_items(ICARUS_WEAPON_PIECES[pick], 5);
                } else {
                    ctx.reward_items(ICARUS_WEAPON_PIECES[pick], 2);
                    ctx.give_items(GOLDEN_SPICE, 10);
                    ctx.give_items(CRYSTAL_SPICE, 10);
                }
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
                return Some("32768-18.htm".to_string());
            }
            ctx.set_state(state::CREATED);
            if let Some(refusal) = self.start_condition_html(ctx) {
                return Some(refusal);
            }
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "32768-01.htm",
            (_, 1) if ctx.is_started() => {
                if ANIMALS.iter().all(|id| ctx.get_int(&id.to_string()) == 0) {
                    "32768-11.html"
                } else {
                    "32768-12.html"
                }
            }
            (_, _) if ctx.is_started() => "32768-13.html",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if !ctx.is_cond(1) {
            return;
        }
        let id = ctx.npc_id;
        let animal = if ANIMALS.contains(&id) { id } else { id + 1 }.to_string();
        if ctx.get_int(&animal) >= OF_EACH {
            return;
        }
        add_one(ctx, &animal);
        if let Some(damage) = ctx.npc_overhit_damage() {
            add_one(ctx, "overhitsTotal");
            let max = ctx.npc_max_hp(ctx.npc);
            if max > 0.0 && (max + damage) / max >= 1.2 {
                add_one(ctx, "overhitsCritical");
            }
            add_one(ctx, "overhitsConsecutive");
        } else if ctx.get_int("overhitsConsecutive") > 0 {
            ctx.set_var("overhitsConsecutive", "0");
        }
        if ANIMALS
            .iter()
            .all(|id| ctx.get_int(&id.to_string()) >= OF_EACH)
        {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if !ctx.is_cond(1) {
            return Vec::new();
        }
        ANIMALS
            .iter()
            .map(|&id| (id, false, ctx.get_int(&id.to_string())))
            .collect()
    }
}
