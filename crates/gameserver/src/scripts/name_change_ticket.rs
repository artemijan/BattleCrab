//! NameChangeTicket — port of `ai/others/NameChangeTicket`. The ticket's page
//! (`data/html/item/23622.htm`) sends `item_<objectId>_Script
//! NameChangeTicket <name>`; a player holding a ticket is renamed and the
//! ticket spent.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const NAME_CHANGE_TICKET: i32 = 23622;

pub struct NameChangeTicket;

fn message(ctx: &QuestCtx, text: &str) {
    crate::game_loop::helpers::send_message(ctx.world, ctx.client_id, text);
}

impl QuestScript for NameChangeTicket {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "NameChangeTicket"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }
    /// `ON_PLAYER_BYPASS` on `GLOBAL_PLAYERS`.
    fn handles_global_events(&self) -> bool {
        true
    }

    fn on_player_bypass(&self, ctx: &mut QuestCtx, command: &str) {
        if !command.contains("_Script NameChangeTicket ") {
            return;
        }
        if ctx.quest_items_count(NAME_CHANGE_TICKET) == 0 {
            return;
        }
        // Java's `command.split(" ")[2]` throws on a missing name, which
        // ends the listener: nothing happens.
        let Some(new_name) = command.split(' ').nth(2).map(str::trim) else {
            return;
        };
        // `StringUtil.isAlphaNumeric`: not empty, letters and digits only.
        if new_name.is_empty() || !new_name.chars().all(char::is_alphanumeric) {
            message(ctx, "Name must only contain alphanumeric characters.");
            return;
        }
        if crate::game_loop::character::rename::name_exists(ctx.world, new_name) {
            message(ctx, &format!("Name {new_name} already exists."));
            return;
        }
        ctx.take_items(NAME_CHANGE_TICKET, 1);
        crate::game_loop::character::rename::rename(ctx.world, ctx.player, new_name);
        message(ctx, "Your name has been changed.");
    }
}
