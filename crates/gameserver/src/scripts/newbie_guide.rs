//! Newbie Guide AI — port of
//! `dist/game/data/scripts/ai/others/NewbieGuide/NewbieGuide.java`. The five
//! starter-village guides (one per race) own their chat window through
//! `addFirstTalkId`: without it the client falls back to
//! `data/html/default/<id>.htm`, which does not exist for these NPCs, so the
//! window degrades to `npcdefault.htm`'s lone "Quest" button. The real menu
//! is four entries — advice, NPC locations, support magic, quests.
//!
//! The `Quest NewbieGuide <n>` buttons walk the advice pages, suffixed `m`
//! for mage classes and `f` for everyone else.

use crate::game_loop::quests::{QuestCtx, QuestScript};

/// One guide per starter village, in Java's `NEWBIE_GUIDES` order: Talking
/// Island (Human), Elven, Dark Elf, Dwarven, Orc, Kamael. Each only advises
/// its own race — the `<race>` on the template, not the id, decides.
const NEWBIE_GUIDES: &[i32] = &[30598, 30599, 30600, 30601, 30602, 34110];
/// Java `SOULSHOT_REWARD` / `SPIRITSHOT_REWARD`.
const SOULSHOT_REWARD: (i32, i64) = (91927, 200);
const SPIRITSHOT_REWARD: (i32, i64) = (91928, 100);
/// Java `SUPPORT_MAGIC_STRING` — the menu entry cut from the guide's page
/// when `MaxNewbieBuffLevel` is 0.
const SUPPORT_MAGIC_STRING: &str = "<Button ALIGN=LEFT ICON=\"NORMAL\" action=\"bypass -h Link default/SupportMagic.htm\">Receive help from beneficial magic.</Button>";

/// Java's `TUTORIAL_QUEST`. Essence ships no such quest, so its state is
/// never there and the shot reward below never fires.
const TUTORIAL_QUEST: &str = "Q00255_Tutorial";

pub struct NewbieGuide;

impl QuestScript for NewbieGuide {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "NewbieGuide"
    }
    fn html_dir(&self) -> &'static str {
        "ai/others/NewbieGuide"
    }
    fn start_npcs(&self) -> &[i32] {
        NEWBIE_GUIDES
    }
    fn talk_npcs(&self) -> &[i32] {
        NEWBIE_GUIDES
    }
    fn first_talk_npcs(&self) -> &[i32] {
        NEWBIE_GUIDES
    }

    /// The guide has no quest of its own; talking to it always lands on the
    /// first-talk window.
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    /// `onFirstTalk`: a guide only speaks to its own race; otherwise the
    /// "go find your own people" page. A tutorial graduate (Q255 memoState 5)
    /// gets the second batch of newbie shots on their first visit.
    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_race() != Some(ctx.player_race()) {
            return Some(format!("{}-no.htm", ctx.npc_id));
        }
        // Java: `Q00255_Tutorial` state exists, tutorial enabled, memoState 5
        // → memoState 6 + 200 Soulshots (or 100 Spiritshots for a non-Orc
        // mage) with the matching voice line.
        if !ctx.world.cfg.character.disable_tutorial
            && ctx.other_quest_memo_state(TUTORIAL_QUEST) == 5
        {
            ctx.set_other_quest_var(TUTORIAL_QUEST, crate::model::quest::MEMO_VAR, "6");
            if ctx.is_in_category("MAGE_GROUP") && ctx.player_race() != 3 {
                ctx.give_items(SPIRITSHOT_REWARD.0, SPIRITSHOT_REWARD.1);
                ctx.play_tutorial_voice("tutorial_voice_027_a");
            } else {
                ctx.give_items(SOULSHOT_REWARD.0, SOULSHOT_REWARD.1);
                ctx.play_tutorial_voice("tutorial_voice_026_a");
            }
        }
        Some(menu(ctx))
    }

    /// `onEvent`: `"0"` returns to the menu, every other event opens advice
    /// page `<npcId>-<event><m|f>.htm`.
    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "0" {
            return Some(menu(ctx));
        }
        // Java `Player.isMageClass()` (a `ClassId` flag); `MAGE_GROUP` is
        // this port's established stand-in for it.
        let suffix = if ctx.is_in_category("MAGE_GROUP") {
            "m"
        } else {
            "f"
        };
        Some(format!("{}-{event}{suffix}.htm", ctx.npc_id))
    }
}

/// The guide's menu, `<npcId>.htm`. With `MaxNewbieBuffLevel` 0 Java sends it
/// with the support-magic entry cut out.
fn menu(ctx: &QuestCtx) -> String {
    let file = format!("{}.htm", ctx.npc_id);
    if ctx.world.cfg.character.max_newbie_buff_level > 0 {
        return file;
    }
    ctx.get_htm(&file).replace(SUPPORT_MAGIC_STRING, "")
}
