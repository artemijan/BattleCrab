//! The two suspicious vagabond quests: A Suspicious Vagabond in the Swamp
//! (10409) and A Suspicious Vagabond in the Forest (10412), ports of
//! `dist/game/data/scripts/quests/Q104NN_ASuspiciousVagabondInThe*/`.
//!
//! An NPC sends a player of the other races at 65–70, of one class group,
//! to find the wounded vagabond. They differ in the NPC, the vagabond, the
//! class group and the two pages of refusal.
//!
//! The pages are named `<npc id>-<page>`.
//!
//! Each quest file holds its `SuspiciousVagabond` as `QUEST`; the logic is
//! here once.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const MIN_LEVEL: i32 = 65;
const MAX_LEVEL: i32 = 70;
const ERTHEIA: i32 = 6;

/// What one of the two differs from the other in.
pub(in crate::scripts) struct SuspiciousVagabond {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The NPC that gives the quest, then the vagabond; each one's id
    /// prefixes its pages.
    pub talk_npcs: [i32; 2],
    /// The category the player's class must be in.
    pub class_group: &'static str,
    /// The giver's page for an Ertheia.
    pub ertheia_page: &'static str,
    /// The giver's page for the wrong level or class group.
    pub refusal_page: &'static str,
}

impl SuspiciousVagabond {
    /// A page of the NPC that gives the quest.
    fn page(&self, page: &str) -> String {
        format!("{}-{page}", self.talk_npcs[0])
    }
}

impl QuestScript for SuspiciousVagabond {
    fn id(&self) -> i32 {
        self.id
    }
    fn name(&self) -> &'static str {
        self.name
    }
    fn html_dir(&self) -> &'static str {
        self.html_dir
    }
    fn start_npcs(&self) -> &[i32] {
        &self.talk_npcs[..1]
    }
    fn talk_npcs(&self) -> &[i32] {
        &self.talk_npcs
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_race() == ERTHEIA {
            return Some(self.page(self.ertheia_page));
        }
        if let Some(html) = ctx.cond_level(MIN_LEVEL, MAX_LEVEL, &self.page(self.refusal_page)) {
            return Some(html);
        }
        (!ctx.is_in_category(self.class_group)).then(|| self.page(self.refusal_page))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event.strip_prefix(&self.page(""))? {
            "02.htm" | "03.htm" => {}
            "04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "07.html" if ctx.is_started() && ctx.is_cond(2) => {
                ctx.exit_quest(false, true);
                ctx.give_story_quest_reward();
                if ctx.player_level() >= MIN_LEVEL {
                    ctx.add_exp_and_sp(7541520, 226);
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let [giver_id, vagabond_id] = self.talk_npcs;
        let giver = ctx.npc_id == giver_id;
        let page = if ctx.is_created() {
            giver.then(|| self.page("01.htm"))
        } else if ctx.is_started() {
            if giver {
                Some(if ctx.is_cond(1) {
                    self.page("05.html")
                } else {
                    self.page("06.html")
                })
            } else if ctx.is_cond(1) {
                ctx.set_cond(2, true);
                Some(format!("{vagabond_id}-01.html"))
            } else {
                None
            }
        } else if giver {
            return Some(ctx.already_completed_html());
        } else {
            None
        };
        Some(page.unwrap_or_else(|| ctx.no_quest_html()))
    }
}
