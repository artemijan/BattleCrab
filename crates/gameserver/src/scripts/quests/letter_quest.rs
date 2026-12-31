//! Port of `dist/game/data/scripts/quests/LetterQuest.java`, the base of
//! the "Letters from the Queen" (Ertheia) and "Kekropus' Letter" quests.
//!
//! A letter quest has no start NPC. A player who qualifies sees a tutorial
//! question mark at login and on every level-up; clicking it starts the
//! quest, plays the sender's voice line, gives a teleport scroll and shows
//! `popup.html`, whose button teleports the player to the start location
//! (taking the scroll). At cond 1, any bypass the player sends moves the
//! quest to cond 2, as Java's listener does. Abandoning a letter quest
//! starts it again ("This quest cannot be deleted").
//!
//! Each quest keeps its own `QuestScript` impl and calls in here from its
//! global-event hooks, the way the Java subclasses inherit them.

use crate::game_loop::quests::QuestCtx;
use crate::scripts::quests::q10751_winds_of_fate_encounters::{
    ERTHEIA, TOP_CENTER, tutorial_teleport,
};
use network::server_packets::{quest_sounds, sm_ids};

const QUEEN_NAVARI_HAS_SENT_A_LETTER: i32 = 575_500;
const KEKROPUS_LETTER_HAS_ARRIVED: i32 = 539_051;

/// The fields Java's subclasses set in their constructors.
pub(in crate::scripts) struct Letter {
    pub quest_id: i32,
    /// `setStartLocation(itemId, loc)`: the scroll given at the start, and
    /// where the popup's button sends the player.
    pub start_soe: i32,
    pub teleport: (i32, i32, i32),
    /// `setIsErtheiaQuest`: Ertheia only, or everyone but Ertheia.
    pub ertheia: bool,
    /// `setStartQuestSound`.
    pub start_sound: &'static str,
    /// `setLevel(min, max)`.
    pub min_level: i32,
    pub max_level: i32,
    /// `canShowTutorialMark`.
    pub mark: Mark,
}

/// Who a letter's `canShowTutorialMark` lets through.
pub(in crate::scripts) enum Mark {
    /// The base class: everyone.
    Anyone,
    /// Only mages, as the Swamp of Screams and Forest of the Dead letters
    /// split them.
    Mages,
    /// Only fighters.
    Fighters,
    /// Only this class, as Navari's Varka and Ketra letters pick Ripper and
    /// Stratomancer.
    Class(i32),
}

impl Letter {
    /// The start conditions, in Java's order (race, then level), both with
    /// an empty page.
    pub(in crate::scripts) fn start_condition_html(&self, ctx: &QuestCtx) -> Option<String> {
        if (ctx.player_race() == ERTHEIA) != self.ertheia {
            return Some(String::new());
        }
        ctx.cond_level(self.min_level, self.max_level, "")
    }

    /// `canStartQuest`: `canShowTutorialMark` and the start conditions.
    fn can_start(&self, ctx: &QuestCtx) -> bool {
        let marked = match self.mark {
            Mark::Anyone => true,
            Mark::Mages => ctx.is_mage_class(),
            Mark::Fighters => !ctx.is_mage_class(),
            Mark::Class(class) => ctx.player_class_id() == class,
        };
        marked && self.start_condition_html(ctx).is_none()
    }

    fn teleport_command(&self) -> String {
        format!("Q{}_teleport", self.quest_id)
    }

    fn show_mark(&self, ctx: &mut QuestCtx) {
        ctx.tutorial_show_question_mark(self.quest_id, 1);
        ctx.play_sound(quest_sounds::TUTORIAL);
        let message = if self.ertheia {
            QUEEN_NAVARI_HAS_SENT_A_LETTER
        } else {
            KEKROPUS_LETTER_HAS_ARRIVED
        };
        ctx.send_screen_message_npc_string(message, TOP_CENTER, 10000);
    }

    /// `ON_PLAYER_PRESS_TUTORIAL_MARK`. Java answers a press whatever the
    /// quest's state, so a sent mark id gave a started or finished letter
    /// another escape scroll each time; here only a new quest starts.
    pub(in crate::scripts) fn on_tutorial_mark(&self, ctx: &mut QuestCtx, mark_id: i32) {
        if mark_id != self.quest_id || !ctx.is_created() || !self.can_start(ctx) {
            return;
        }
        let html = ctx
            .get_htm("popup.html")
            .replace("%teleport%", &self.teleport_command());
        ctx.ensure_qs();
        ctx.start_quest();
        ctx.play_voice(self.start_sound);
        ctx.tutorial_show_html(&html);
        ctx.give_items(self.start_soe, 1);
    }

    /// `ON_PLAYER_BYPASS`.
    pub(in crate::scripts) fn on_player_bypass(&self, ctx: &mut QuestCtx, command: &str) {
        if command == self.teleport_command() {
            if ctx.has_qs()
                && ctx.is_cond(1)
                && ctx.quest_items_count(self.start_soe) > 0
                && tutorial_teleport(ctx, self.teleport)
            {
                ctx.take_items(self.start_soe, -1);
            }
            ctx.tutorial_close_html();
            ctx.clear_tutorial_html_actions();
        }
        if ctx.has_qs() && ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
    }

    /// `ON_PLAYER_LEVEL_CHANGED`.
    pub(in crate::scripts) fn on_level_changed(
        &self,
        ctx: &mut QuestCtx,
        old_level: i32,
        new_level: i32,
    ) {
        if ctx.world.cfg.character.disable_tutorial {
            return;
        }
        if !ctx.has_qs()
            && old_level < new_level
            && self.can_start(ctx)
            && !ctx.is_in_category("ALLOWED_BALTHUS_CLASSES")
        {
            self.show_mark(ctx);
        }
    }

    /// `ON_PLAYER_LOGIN`.
    pub(in crate::scripts) fn on_login(&self, ctx: &mut QuestCtx) {
        if ctx.world.cfg.character.disable_tutorial {
            return;
        }
        if !ctx.has_qs() && self.can_start(ctx) && !ctx.is_in_category("ALLOWED_BALTHUS_CLASSES") {
            self.show_mark(ctx);
        }
    }

    /// `onQuestAborted`: the quest starts again.
    pub(in crate::scripts) fn on_quest_aborted(ctx: &mut QuestCtx) {
        ctx.ensure_qs();
        ctx.start_quest();
        ctx.send_sm(sm_ids::THIS_QUEST_CANNOT_BE_DELETED);
    }
}

/// Whether `event` asks for the `page` of `npc`.
pub(in crate::scripts) fn is_page_of(event: &str, npc: i32, page: &str) -> bool {
    event == format!("{npc}-{page}")
}

/// `onTalk` of the two people a letter leads to: the `first` answers with his
/// `offer` until the player has the way on from him, the `second` after that.
pub(in crate::scripts) fn talk_on_the_way(
    ctx: &QuestCtx,
    [first, second]: [i32; 2],
    offer: &str,
) -> String {
    if !ctx.is_started() {
        return ctx.no_quest_html();
    }
    if ctx.npc_id == first {
        let page = if ctx.is_cond(2) { offer } else { "04.html" };
        format!("{first}-{page}")
    } else if ctx.is_cond(3) {
        format!("{second}-01.html")
    } else {
        ctx.no_quest_html()
    }
}
