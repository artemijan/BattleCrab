//! Sakum's Impact (10337) — port of
//! `dist/game/data/scripts/quests/Q10337_SakumsImpact/`: the Adventurers'
//! Guildsman sends the player to Silvan, who wants fifteen Skeleton Warriors,
//! twenty Ruin Imps and twenty-five bats; Lef pays.
//!
//! Java gives both start conditions an empty page, so a player who doesn't
//! qualify isn't offered the quest at all. The bat counter shows in the
//! quest log under id 27458, as Java writes it ("Somehow quest log react on
//! bad ID, maybe client bug").

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10337_SakumsImpact";

// NPCs
const ADVENTURE_GUILDSMAN: i32 = 31795;
const SILVAN: i32 = 33178;
const LEF: i32 = 33510;
const SKELETON_WARRIOR: i32 = 23022;
const RUIN_IMP: i32 = 20506;
const RUIN_IMP_ELDER: i32 = 20507;
const RUIN_BAT: i32 = 23023;
const SCAVENGER_BAT: i32 = 20411;
/// The id Java's quest log shows the bat counter under.
const BAT_LOG_ID: i32 = 27458;

const MIN_LEVEL: i32 = 28;
const MAX_LEVEL: i32 = 40;
const ERTHEIA: i32 = 6;

/// The counters (by the id each is stored under) and their caps.
const COUNTERS: [(i32, i32); 3] = [(SKELETON_WARRIOR, 15), (RUIN_IMP, 20), (SCAVENGER_BAT, 25)];

pub struct Q10337SakumsImpact;

fn killed(npc: i32) -> String {
    format!("killed_{npc}")
}

impl QuestScript for Q10337SakumsImpact {
    fn id(&self) -> i32 {
        10337
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10337_SakumsImpact"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ADVENTURE_GUILDSMAN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ADVENTURE_GUILDSMAN, SILVAN, LEF]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            SKELETON_WARRIOR,
            RUIN_IMP,
            RUIN_IMP_ELDER,
            SCAVENGER_BAT,
            RUIN_BAT,
        ]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some(String::new());
        }
        ctx.cond_level(MIN_LEVEL, MAX_LEVEL, "")
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31795-02.htm" | "33178-02.html" => Some(event.to_string()),
            "31795-03.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.set_cond(2, false); // arrow hack
                    ctx.set_cond(1, false);
                }
                Some(event.to_string())
            }
            "33178-03.html" if ctx.is_cond(1) => {
                ctx.set_cond(2, false);
                Some(event.to_string())
            }
            "33510-04.html" if ctx.is_cond(3) => {
                ctx.add_exp_and_sp(1000000, 156);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(2) {
            return;
        }
        let slot = match ctx.npc_id {
            RUIN_IMP_ELDER => RUIN_IMP,
            RUIN_BAT => SCAVENGER_BAT,
            id => id,
        };
        if let Some(&(_, cap)) = COUNTERS.iter().find(|(id, _)| *id == slot) {
            let n = ctx.get_int(&killed(slot));
            if n < cap {
                ctx.set_var(&killed(slot), (n + 1).to_string());
                ctx.play_sound(quest_sounds::ITEMGET);
            }
        }
        if COUNTERS
            .iter()
            .all(|&(id, cap)| ctx.get_int(&killed(id)) == cap)
        {
            ctx.set_cond(3, true);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let mut html = ctx.no_quest_html();
        if ctx.is_created() {
            if ctx.npc_id == ADVENTURE_GUILDSMAN {
                html = "31795-01.htm".to_string();
            }
        } else if ctx.is_started() {
            let page = match (ctx.npc_id, ctx.cond()) {
                (ADVENTURE_GUILDSMAN, 1..=3) => Some("31795-04.html"),
                (SILVAN, 1) => Some("33178-01.html"),
                (SILVAN, 2) => Some("33178-04.html"),
                (SILVAN, 3) => Some("33178-05.html"),
                (LEF, 1) => Some("33510-01.html"),
                (LEF, 2) => Some("33510-02.html"),
                (LEF, 3) => Some("33510-03.html"),
                _ => None,
            };
            if let Some(page) = page {
                html = page.to_string();
            }
        } else {
            html = match ctx.npc_id {
                ADVENTURE_GUILDSMAN => "31795-05.html",
                SILVAN => "33178-06.html",
                _ => "33510-05.html",
            }
            .to_string();
        }
        Some(html)
    }

    fn npc_log_list(&self, ctx: &mut QuestCtx) -> Vec<(i32, bool, i32)> {
        if ctx.is_started() && ctx.is_cond(2) {
            return vec![
                (
                    SKELETON_WARRIOR,
                    false,
                    ctx.get_int(&killed(SKELETON_WARRIOR)),
                ),
                (RUIN_IMP, false, ctx.get_int(&killed(RUIN_IMP))),
                (BAT_LOG_ID, false, ctx.get_int(&killed(SCAVENGER_BAT))),
            ];
        }
        Vec::new()
    }
}
