use crate::game_loop::quests::{QuestCtx, QuestScript};

const WHIRPY: i32 = 30540;
const TAMIL: i32 = 30576;
const ORC_GATEKEEPER_CHARM: i32 = 1658;
const DWARF_GATEKEEPER_TOKEN: i32 = 1659;
const TELEPORT: (i32, i32, i32) = (-80826, 149_775, -3043);

pub struct TeleportWithCharm;

impl QuestScript for TeleportWithCharm {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "TeleportWithCharm"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/TeleportWithCharm"
    }
    fn start_npcs(&self) -> &[i32] {
        &[WHIRPY, TAMIL]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[WHIRPY, TAMIL]
    }
    fn bare_talk(&self) -> bool {
        true
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let token = match ctx.npc_id {
            WHIRPY => DWARF_GATEKEEPER_TOKEN,
            TAMIL => ORC_GATEKEEPER_CHARM,
            _ => return None,
        };
        if ctx.quest_items_count(token) > 0 {
            ctx.take_items(token, 1);
            ctx.teleport_to(TELEPORT.0, TELEPORT.1, TELEPORT.2);
            None
        } else {
            Some(format!("{}-01.htm", ctx.npc_id))
        }
    }
}
