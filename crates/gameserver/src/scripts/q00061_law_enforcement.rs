//! Law Enforcement (61) — port of
//! `dist/game/data/scripts/quests/Q00061_LawEnforcement/`: the Kamael
//! Inspector's transfer to Judicator at 76. Liane sends the player through
//! Pantheon to the museum, where Kekropus and Eindburgh hear the case.
//! F176: the start button checks nothing; the port checks level, race and
//! class. F201: Eindburgh made whatever class was active a Judicator, so a
//! player who had switched to a subclass since starting lost that class;
//! the port transfers only an active Inspector.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00061_LawEnforcement";

const LIANE: i32 = 32222;
const PANTHEON: i32 = 32972;
const KEKROPUS: i32 = 32138;
const EINDBURGH: i32 = 32469;
const MUSEUM: (i32, i32, i32) = (-114711, 243911, -7968);
const MIN_LEVEL: i32 = 76;
const KAMAEL: i32 = 5;
const INSPECTOR: i32 = 135;
const JUDICATOR: i32 = 136;

pub struct Q00061LawEnforcement;

impl QuestScript for Q00061LawEnforcement {
    fn id(&self) -> i32 {
        61
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00061_LawEnforcement"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LIANE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LIANE, PANTHEON, KEKROPUS, EINDBURGH]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        let page = if ctx.player_level() < MIN_LEVEL {
            "32222-03.htm"
        } else if ctx.player_race() != KAMAEL {
            "32222-02.htm"
        } else if ctx.player_class_id() != INSPECTOR {
            "32222-03.htm"
        } else {
            return None;
        };
        Some(page.to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32222-04.htm" | "32138-02.html" | "32138-03.html" | "32138-04.html"
            | "32138-05.html" | "32138-06.html" | "32138-07.html" | "32138-08.html"
            | "32469-02.html" | "32469-03.html" | "32469-04.html" | "32469-05.html"
            | "32469-06.html" | "32469-07.html" => Some(event.to_string()),
            "32222-05.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some(event.to_string())
            }
            "teleport" => {
                if ctx.is_started() && ctx.is_cond(1) {
                    ctx.set_cond(2, true);
                    ctx.teleport_to(MUSEUM.0, MUSEUM.1, MUSEUM.2);
                }
                None
            }
            "32138-09.html" => {
                if !ctx.is_started() || !ctx.is_cond(2) {
                    return None;
                }
                ctx.set_cond(3, true);
                Some(event.to_string())
            }
            "32469-08.html" | "32469-09.html" => {
                if !ctx.is_started() || !ctx.is_cond(3) {
                    return None;
                }
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                if ctx.player_class_id() != INSPECTOR {
                    return None;
                }
                ctx.set_class_id(JUDICATOR);
                ctx.give_adena(26000, true);
                ctx.exit_quest(false, true);
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        let page = if ctx.is_created() {
            (npc == LIANE).then_some("32222-01.htm")
        } else if ctx.is_started() {
            match (npc, ctx.cond()) {
                (LIANE, 1) => Some("32222-06.html"),
                (PANTHEON, 1) => Some("32972-01.html"),
                (KEKROPUS, 2) => Some("32138-01.html"),
                (KEKROPUS, 3) => Some("32138-10.html"),
                (EINDBURGH, 3) => Some("32469-01.html"),
                _ => None,
            }
        } else {
            return Some(ctx.already_completed_html());
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
