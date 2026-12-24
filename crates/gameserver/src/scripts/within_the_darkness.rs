//! The logic of the two "Within The Darkness" quests, Light Within The
//! Darkness (726) and Hope Within The Darkness (727): a warden whose prison
//! or dungeon was emptied forgives a kill and pays Knight's Epaulettes to a
//! player of the clan that holds the warden's fortress or castle. The step
//! past the first is set by the dungeon's own script.
//!
//! Each quest is a `const` of [`WithinTheDarkness`] in its own file.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const KNIGHT_EPALUETTE: i32 = 9912;

/// What differs between the fortress quest and the castle quest.
pub(super) struct WithinTheDarkness {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The wardens: they start the quest and are the ones to talk to.
    pub wardens: &'static [i32],
    pub min_level: i32,
    /// Whether the player's clan holds the warden's fortress or castle.
    pub holds: fn(&QuestCtx) -> bool,
    /// The Knight's Epaulettes paid at the end.
    pub epaulettes: i64,
}

impl QuestScript for WithinTheDarkness {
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
        self.wardens
    }

    fn talk_npcs(&self) -> &[i32] {
        self.wardens
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < self.min_level {
            Some("Warden-00a.htm".to_string())
        } else if !(self.holds)(ctx) {
            Some("Warden-00b.htm".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "Warden-03.html" | "Warden-04.html" => {}
            "Warden-02.htm" => {
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "Warden-01.htm",
            (_, 1) if ctx.is_started() => "Warden-03.html",
            (_, _) if ctx.is_started() => {
                ctx.forgive_pk_kills(1);
                ctx.give_items(KNIGHT_EPALUETTE, self.epaulettes);
                ctx.exit_quest(true, false);
                "Warden-05.html"
            }
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
