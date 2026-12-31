//! Operation Roaring Flame (778) — port of
//! `dist/game/data/scripts/quests/Q00778_OperationRoaringFlame/`: Five hundred
//! of Turakan's letters and five hundred broken weapons from the Raiders'
//! Crossroads for Bruener, daily, from 97 after "An Impending Threat". F176 on
//! the start button.

use crate::game_loop::quests::tables::{
    ANY,
    Cond::{Finished, MinLevel},
    StartRule, TalkPage,
    When::{At, Created, DoneToday},
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use network::server_packets::quest_sounds;

const BRUENER: i32 = 33840;
const MOBS: [i32; 10] = [
    23314, 23315, 23316, 23317, 23318, 23319, 23320, 23321, 23322, 23324,
];
const TURAKANS_SECRET_LETTER: i32 = 36682;
const BROKEN_WEAPON_FRAGMENT: i32 = 36683;
const SCROLL_OF_ESCAPE_RAIDERS_CROSSROAD: i32 = 37017;
const ELIXIR_OF_BLESSING: i32 = 32316;
const ELIXIR_OF_MIND: i32 = 30358;
const ELIXIR_OF_LIFE: i32 = 30357;
const ELMORE_NOBLE_BOX: i32 = 37022;
const ENERGY_OF_DESTRUCTION: i32 = 35562;
const MIN_LEVEL: i32 = 97;

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "33840-00.htm"),
    (Finished("Q10445_AnImpendingThreat"), "33840-00.htm"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, DoneToday, "Complete.html"),
    (ANY, Created, "33840-01.htm"),
    (ANY, At(1), "33840-04.html"),
    (ANY, At(2), "33840-05.html"),
];

pub struct Q00778OperationRoaringFlame;

impl QuestScript for Q00778OperationRoaringFlame {
    fn id(&self) -> i32 {
        778
    }

    fn name(&self) -> &'static str {
        "Q00778_OperationRoaringFlame"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00778_OperationRoaringFlame"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BRUENER]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BRUENER]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MOBS
    }

    fn quest_items(&self) -> &[i32] {
        &[TURAKANS_SECRET_LETTER, BROKEN_WEAPON_FRAGMENT]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "33840-02.htm" => {}
            "33840-03.htm" => {
                ctx.accept_quest()?;
            }
            "33840-06.html" if ctx.is_cond(2) => {
                ctx.add_exp_and_sp(3_470_807_368, 28_945_440);
                ctx.give_items(SCROLL_OF_ESCAPE_RAIDERS_CROSSROAD, 1);
                for item in [ELIXIR_OF_BLESSING, ELIXIR_OF_MIND, ELIXIR_OF_LIFE] {
                    ctx.give_items(item, 5);
                }
                ctx.give_items(ELMORE_NOBLE_BOX, 1);
                ctx.give_items(ENERGY_OF_DESTRUCTION, 1);
                ctx.exit_quest_type(QuestType::Daily, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let range = ctx.world.cfg.character.alt_party_range;
        for player in ctx.players_for_each(true, false) {
            if !ctx.check_if_in_range(player, range, false) {
                continue;
            }
            ctx.retarget(player);
            if !ctx.is_cond(1) {
                continue;
            }
            if ctx.quest_items_count(TURAKANS_SECRET_LETTER) < 500 && ctx.roll(100) < 70 {
                let letters = 1 + ctx.roll(2);
                ctx.give_items(TURAKANS_SECRET_LETTER, i64::from(letters));
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if ctx.quest_items_count(BROKEN_WEAPON_FRAGMENT) < 500 {
                let fragments = 1 + ctx.roll(2);
                ctx.give_items(BROKEN_WEAPON_FRAGMENT, i64::from(fragments));
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if ctx.quest_items_count(TURAKANS_SECRET_LETTER) >= 500
                && ctx.quest_items_count(BROKEN_WEAPON_FRAGMENT) >= 500
            {
                ctx.set_cond(2, true);
            }
        }
    }
}
