//! Secret Buried in the Swamp (31) — port of
//! `dist/game/data/scripts/quests/Q00031_SecretBuriedInTheSwamp/`:
//! Abercrombie sends the player to a dwarf's corpse for Krorin's Journal, then
//! round the four Forgotten Monuments in order. F176: the start button checks
//! nothing; the port checks level 66.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00031_SecretBuriedInTheSwamp";

// NPCs
const ABERCROMBIE: i32 = 31555;
const CORPSE_OF_DWARF: i32 = 31665;
/// The monuments in visiting order: the n-th is read at cond n + 3.
const MONUMENTS: [i32; 4] = [31661, 31662, 31663, 31664];
const TALK_NPCS: [i32; 6] = [ABERCROMBIE, CORPSE_OF_DWARF, 31661, 31662, 31663, 31664];
// Items
const KRORINS_JOURNAL: i32 = 7252;
const MIN_LEVEL: i32 = 66;

/// The cond at which `npc_id` is the monument to read.
fn monument_cond(npc_id: i32) -> Option<i32> {
    let index = MONUMENTS.iter().position(|&m| m == npc_id)?;
    Some(index as i32 + 3)
}

pub struct Q00031SecretBuriedInTheSwamp;

impl QuestScript for Q00031SecretBuriedInTheSwamp {
    fn id(&self) -> i32 {
        31
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00031_SecretBuriedInTheSwamp"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ABERCROMBIE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &TALK_NPCS
    }
    fn quest_items(&self) -> &[i32] {
        &[KRORINS_JOURNAL]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        (ctx.player_level() < MIN_LEVEL).then(|| "31555-03.htm".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31555-02.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31665-02.html" if ctx.is_started() && ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                ctx.give_items(KRORINS_JOURNAL, 1);
            }
            "31555-05.html"
                if ctx.is_started()
                    && ctx.is_cond(2)
                    && ctx.quest_items_count(KRORINS_JOURNAL) > 0 =>
            {
                ctx.take_items(KRORINS_JOURNAL, -1);
                ctx.set_cond(3, true);
            }
            "31661-02.html" | "31662-02.html" | "31663-02.html" | "31664-02.html"
                if ctx.is_started()
                    && monument_cond(ctx.npc_id).is_some_and(|cond| ctx.is_cond(cond)) =>
            {
                let next = ctx.cond() + 1;
                ctx.set_cond(next, true);
            }
            "31555-08.html" if ctx.is_started() && ctx.is_cond(7) => {
                ctx.give_adena(343430, true);
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(1_650_970, 396);
                }
                ctx.exit_quest(false, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = match ctx.npc_id {
            ABERCROMBIE if ctx.is_created() => Some("31555-01.htm".to_string()),
            ABERCROMBIE if ctx.is_completed() => Some(ctx.already_completed_html()),
            ABERCROMBIE => match ctx.cond() {
                1 => Some("31555-02.html".to_string()),
                2 if ctx.quest_items_count(KRORINS_JOURNAL) > 0 => {
                    Some("31555-04.html".to_string())
                }
                3 => Some("31555-06.html".to_string()),
                7 => Some("31555-07.html".to_string()),
                _ => None,
            },
            CORPSE_OF_DWARF if ctx.is_cond(1) => Some("31665-01.html".to_string()),
            CORPSE_OF_DWARF if ctx.is_cond(2) => Some("31665-03.html".to_string()),
            CORPSE_OF_DWARF => None,
            monument => monument_cond(monument).and_then(|cond| {
                if ctx.is_cond(cond) {
                    Some(format!("{monument}-01.html"))
                } else if ctx.is_cond(cond + 1) {
                    Some(format!("{monument}-03.html"))
                } else {
                    None
                }
            }),
        };
        Some(page.unwrap_or_else(|| ctx.no_quest_html()))
    }
}
