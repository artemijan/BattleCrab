//! The three pet-ticket quests: Help the Uncle! (42), Help the Sister! (43)
//! and Help the Son! (44), ports of `quests/Q0004N_HelpThe*`.
//!
//! Each is the same quest: the relative wants a tool, then thirty pieces
//! from some monsters, which he joins into one thing; a second NPC looks at
//! it, and the relative pays with a Pet Ticket. They differ in the two
//! NPCs, the monsters, the items, the level, and in what the relative says
//! to a player whose tool is gone.
//!
//! F60: in Java 43 and 44 hand the ticket out without checking the cond;
//! all three check for 5 here, as 42 does.
//!
//! The pages are named `<npc id>-<page>`.
//!
//! Each quest file holds its `PetTicketQuest` as `QUEST`; the logic is here
//! once.

use crate::game_loop::quests::{QuestCtx, QuestScript};

fn has(ctx: &QuestCtx, item: i32) -> bool {
    ctx.quest_items_count(item) > 0
}

/// What one of the three differs from the others in.
pub(in crate::scripts) struct PetTicketQuest {
    pub id: i32,
    pub name: &'static str,
    pub html_dir: &'static str,
    /// The relative who starts and pays, then the one who looks at the
    /// joined pieces. Their ids prefix their pages.
    pub talk_npcs: [i32; 2],
    pub monsters: &'static [i32],
    pub min_level: i32,
    /// The tool the relative asks for first.
    pub tool: i32,
    /// The joined thing, then the piece the monsters drop.
    pub quest_items: [i32; 2],
    pub pet_ticket: i32,
    /// The relative's page for a player who no longer has the tool when he
    /// hands it over. Help the Sister! has none and shows the no-quest page.
    pub no_tool_page: Option<&'static str>,
}

impl PetTicketQuest {
    fn giver(&self) -> i32 {
        self.talk_npcs[0]
    }

    fn helper(&self) -> i32 {
        self.talk_npcs[1]
    }

    fn whole(&self) -> i32 {
        self.quest_items[0]
    }

    fn piece(&self) -> i32 {
        self.quest_items[1]
    }

    fn giver_page(&self, page: &str) -> String {
        format!("{}-{page}", self.giver())
    }

    fn helper_page(&self, page: &str) -> String {
        format!("{}-{page}", self.helper())
    }
}

impl QuestScript for PetTicketQuest {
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
    fn kill_npcs(&self) -> &[i32] {
        self.monsters
    }
    fn quest_items(&self) -> &[i32] {
        &self.quest_items
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let npc = ctx.npc_id;
        let html = if npc == self.giver() {
            if ctx.is_created() {
                if ctx.player_level() >= self.min_level {
                    self.giver_page("00.htm")
                } else {
                    self.giver_page("00a.html")
                }
            } else if ctx.is_completed() {
                ctx.already_completed_html()
            } else {
                let page = match ctx.cond() {
                    1 => {
                        if has(ctx, self.tool) {
                            "02.html"
                        } else {
                            "02a.html"
                        }
                    }
                    2 => "04.html",
                    3 => "05.html",
                    4 => "07.html",
                    5 => "08.html",
                    _ => return Some(ctx.no_quest_html()),
                };
                self.giver_page(page)
            }
        } else if npc == self.helper() && ctx.is_started() {
            match ctx.cond() {
                4 => self.helper_page("01.html"),
                5 => self.helper_page("03.html"),
                _ => ctx.no_quest_html(),
            }
        } else {
            ctx.no_quest_html()
        };
        Some(html)
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        let giver_prefix = self.giver_page("");
        let helper_prefix = self.helper_page("");
        match (
            event.strip_prefix(giver_prefix.as_str()),
            event.strip_prefix(helper_prefix.as_str()),
        ) {
            (Some("01.htm"), _) => {
                if ctx.is_created() {
                    if ctx.player_level() < self.min_level {
                        return None;
                    }
                    ctx.start_quest();
                }
                Some(event.to_string())
            }
            (Some("03.html"), _) => {
                if has(ctx, self.tool) {
                    ctx.take_items(self.tool, 1);
                    ctx.set_cond(2, true);
                    Some(event.to_string())
                } else {
                    Some(
                        self.no_tool_page
                            .map_or_else(|| ctx.no_quest_html(), str::to_string),
                    )
                }
            }
            (Some("06.html"), _) => {
                if ctx.quest_items_count(self.piece()) == 30 {
                    ctx.take_items(self.piece(), -1);
                    ctx.give_items(self.whole(), 1);
                    ctx.set_cond(4, true);
                    Some(event.to_string())
                } else {
                    Some(self.giver_page("06a.html"))
                }
            }
            (_, Some("02.html")) => {
                if has(ctx, self.whole()) {
                    ctx.take_items(self.whole(), -1);
                    ctx.set_cond(5, true);
                    Some(event.to_string())
                } else {
                    Some(self.helper_page("02a.html"))
                }
            }
            (Some("09.html"), _) => {
                if ctx.is_cond(5) {
                    ctx.give_items(self.pet_ticket, 1);
                    ctx.exit_quest(false, true);
                }
                Some(event.to_string())
            }
            _ => Some(event.to_string()),
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        ctx.collect_toward_on_cond(2, self.piece(), 30, 3);
    }
}
