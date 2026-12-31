//! The Fishermans Other Hobby (938) — port of
//! `dist/game/data/scripts/quests/Q00938_TheFishermansOtherHobby/`: Forty
//! nimble fish for the fishing guild, again and again, from 85. F176 on the
//! start button.

use crate::game_loop::quests::tables::{
    Button,
    Cond::MinLevel,
    Press::{Accept, DoWhen, Show},
    StartRule,
    Step::{FactionPoints, FinishRepeatable, Give, Take},
    When::HoldingAt,
};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quest_kinds::talk;
use crate::scripts::quests::q00937_to_revive_the_fishing_guild::FISHERMEN;
use data::enums::Faction;
use network::server_packets::quest_sounds;

const SANTIAGOS_REEL_FRAGMENT: i32 = 47562;
const MIN_LEVEL: i32 = 85;
const NIMBLE_FISH: i32 = 47551;

const NIMBLE_FISH_NEEDED: i64 = 40;

/// Who may take the quest.
const START: &[StartRule] = &[(MinLevel(MIN_LEVEL), "noLevel.htm")];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("Guild-02.htm", Show),
    ("Guild-03.htm", Show),
    ("Guild-04.htm", Accept),
    (
        "Guild-07.html",
        DoWhen(
            HoldingAt(2, NIMBLE_FISH, NIMBLE_FISH_NEEDED),
            &[
                Take(NIMBLE_FISH, NIMBLE_FISH_NEEDED),
                Give(SANTIAGOS_REEL_FRAGMENT, 2),
                FactionPoints(Faction::FishingGuild, 100),
                FinishRepeatable,
            ],
        ),
    ),
];

pub struct Q00938TheFishermansOtherHobby;

impl QuestScript for Q00938TheFishermansOtherHobby {
    fn id(&self) -> i32 {
        938
    }

    fn name(&self) -> &'static str {
        "Q00938_TheFishermansOtherHobby"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00938_TheFishermansOtherHobby"
    }

    fn start_npcs(&self) -> &[i32] {
        &FISHERMEN
    }

    fn talk_npcs(&self) -> &[i32] {
        &FISHERMEN
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        talk::by_cond_else_no_quest(ctx, "Guild-01.htm", "Guild-05.html", "Guild-06.html")
    }

    fn on_fishing(&self, ctx: &mut QuestCtx, win: bool) {
        if !win || !ctx.has_qs() || !ctx.is_cond(1) {
            return;
        }
        if ctx.quest_items_count(NIMBLE_FISH) >= NIMBLE_FISH_NEEDED {
            ctx.set_cond(2, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn handles_global_events(&self) -> bool {
        true
    }
}
