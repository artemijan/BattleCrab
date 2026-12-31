//! Trials Before The Battle (10848) — port of
//! `dist/game/data/scripts/quests/Q10848_TrialsBeforeTheBattle/`: five hundred
//! proofs of readiness, and a word with Devianne, Erica and Sporcha, for
//! Leona's spellbook, once, from 99 for those the Blackbird Clan trusts. F176
//! on the start button. F237: Leona's last page led back to itself, and the
//! camp's buttons worked at any step.

use crate::game_loop::quests::tables::{
    ALREADY_COMPLETED, ANY,
    Cond::{FactionLevel, MinLevel},
    StartRule, TalkPage,
    When::{At, Completed, Created},
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use data::enums::Faction;

const LEONA: i32 = 31595;
const DEVIANNE: i32 = 31590;
const ERICA: i32 = 31619;
const SPORCHA: i32 = 34230;
const DARK_WIZARD_OF_MAGIC: i32 = 23784;
const SCORPION_KING: i32 = 23785;
const PROOFS_OF_BATTLE_READINESS: i32 = 47187;
const SPELLBOOK_HELL_HOUND: i32 = 47148;
const RUNE_STONE: i32 = 39738;
const MIN_LEVEL: i32 = 99;
const ITEM_COUNT: i32 = 500;

/// Who may take the quest.
const START: &[StartRule] = &[
    (
        FactionLevel(Faction::BlackbirdClan, 6),
        "lionna_blackbird_q10848_02a.htm",
    ),
    (MinLevel(MIN_LEVEL), "lionna_blackbird_q10848_02.htm"),
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (LEONA, Created, "lionna_blackbird_q10848_01.htm"),
    (LEONA, At(1), "lionna_blackbird_q10848_07.htm"),
    (LEONA, At(2), "lionna_blackbird_q10848_08.htm"),
    (LEONA, At(3), "lionna_blackbird_q10848_10.htm"),
    (LEONA, At(6), "lionna_blackbird_q10848_11.htm"),
    (DEVIANNE, At(3), "truthseeker_devianne_q10848_01.htm"),
    (DEVIANNE, At(4), "truthseeker_devianne_q10848_04.htm"),
    (ERICA, At(4), "erica_ken_weber_q10848_01.htm"),
    (ERICA, At(5), "erica_ken_weber_q10848_04.htm"),
    (SPORCHA, At(5), "blackbird_sporcha_q10848_01.htm"),
    (SPORCHA, At(6), "blackbird_sporcha_q10848_04.htm"),
    (ANY, Completed, ALREADY_COMPLETED),
];

pub struct Q10848TrialsBeforeTheBattle;

impl QuestScript for Q10848TrialsBeforeTheBattle {
    fn id(&self) -> i32 {
        10848
    }

    fn name(&self) -> &'static str {
        "Q10848_TrialsBeforeTheBattle"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10848_TrialsBeforeTheBattle"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LEONA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LEONA, DEVIANNE, ERICA, SPORCHA]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[DARK_WIZARD_OF_MAGIC, SCORPION_KING]
    }

    fn quest_items(&self) -> &[i32] {
        &[PROOFS_OF_BATTLE_READINESS]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "lionna_blackbird_q10848_04.htm"
            | "lionna_blackbird_q10848_05.htm"
            | "truthseeker_devianne_q10848_02.htm"
            | "erica_ken_weber_q10848_02.htm"
            | "blackbird_sporcha_q10848_02.htm" => {}
            "lionna_blackbird_q10848_06.htm" => {
                ctx.accept_quest()?;
            }
            "lionna_blackbird_q10848_09.htm" if ctx.is_cond(2) => {
                ctx.set_cond(3, true);
            }
            "truthseeker_devianne_q10848_03.htm" if ctx.is_cond(3) => {
                ctx.set_cond(4, true);
            }
            "erica_ken_weber_q10848_03.htm" if ctx.is_cond(4) => {
                ctx.set_cond(5, true);
            }
            "blackbird_sporcha_q10848_03.htm" if ctx.is_cond(5) => {
                ctx.set_cond(6, true);
            }
            "lionna_blackbird_q10848_11.htm" if ctx.is_cond(6) => {
                return Some("lionna_blackbird_q10848_12.htm".to_string());
            }
            "lionna_blackbird_q10848_13.htm" if ctx.is_cond(6) => {
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                ctx.exit_quest(false, true);
                ctx.give_items(SPELLBOOK_HELL_HOUND, 1);
                ctx.give_items(RUNE_STONE, 21);
                ctx.add_exp_and_sp(253_076_784, 0);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn talk_pages(&self) -> &[TalkPage] {
        TALK
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if !ctx.has_qs() {
            return;
        }
        if ctx.is_cond(1)
            && ctx.give_item_randomly(PROOFS_OF_BATTLE_READINESS, 1, ITEM_COUNT.into(), 1.0, true)
        {
            ctx.set_cond(2, true);
        }
    }
}
