//! Utilize the Darkness - Seed of Destruction (779) — port of
//! `dist/game/data/scripts/quests/Q00779_UtilizeTheDarknessSeedOfDestruction/`:
//! 50 to 500 totems off the seed's garrison for Sergeant Allenos, between 93
//! and 97, daily. F176 on the start button, and F235 on the reward's, which
//! ended the quest for the day, unpaid, before it was done.

use crate::game_loop::quests::tables::{
    ANY,
    Cond::LevelIn,
    DONE_FOR_TODAY, StartRule, TalkPage,
    When::{At, Created, DoneToday, Holding, Started},
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use crate::scripts::ai::bosses::tiat::seed_of_destruction::ALLENOS;
use crate::scripts::quests::q00777_slay_dark_lord_tiat::{LEVELS, TIATS_CHARM};
use network::server_packets::quest_sounds;

const TIATS_TOTEM: i32 = 38579;
const ENOUGH: i64 = 50;
const MOST: i64 = 500;
const TOTEMS_A_CHARM: i64 = 5;

/// Who may take the quest.
const START: &[StartRule] = &[(LevelIn(LEVELS), "32526-00.htm")];

const KILL_NPCS: &[i32] = &[
    22536, 22537, 22538, 22539, 22540, 22541, 22542, 22543, 22544, 22546, 22547, 22548, 22550,
    22551, 22552,
];

/// What its NPCs say.
const TALK: &[TalkPage] = &[
    (ANY, DoneToday, DONE_FOR_TODAY),
    (ANY, Created, "32526-01.htm"),
    (ANY, At(1), "32526-04.html"),
    (ANY, Holding(TIATS_TOTEM, MOST), "32526-07.html"),
    (ANY, Started, "32526-05.html"),
];

pub struct Q00779UtilizeTheDarknessSeedOfDestruction;

impl QuestScript for Q00779UtilizeTheDarknessSeedOfDestruction {
    fn id(&self) -> i32 {
        779
    }
    fn name(&self) -> &'static str {
        "Q00779_UtilizeTheDarknessSeedOfDestruction"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00779_UtilizeTheDarknessSeedOfDestruction"
    }
    fn start_npcs(&self) -> &[i32] {
        &[ALLENOS]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[ALLENOS]
    }
    fn kill_npcs(&self) -> &[i32] {
        KILL_NPCS
    }
    fn quest_items(&self) -> &[i32] {
        &[TIATS_TOTEM]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "32526-02.htm" | "32526-08.html" => {}
            "32526-03.htm" => {
                ctx.accept_quest()?;
            }
            "32526-06.html" if ctx.is_cond(2) && ctx.player_level() >= *LEVELS.start() => {
                let charms = ctx.quest_items_count(TIATS_TOTEM) / TOTEMS_A_CHARM;
                ctx.give_items(TIATS_CHARM, charms);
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
            if !ctx.is_started() {
                continue;
            }
            if ctx.quest_items_count(TIATS_TOTEM) < MOST && ctx.roll(100) < 20 {
                ctx.give_items(TIATS_TOTEM, 1);
                ctx.play_sound(quest_sounds::ITEMGET);
            }
            if ctx.is_cond(1) && ctx.quest_items_count(TIATS_TOTEM) >= ENOUGH {
                ctx.set_cond(2, true);
            }
        }
    }
}
