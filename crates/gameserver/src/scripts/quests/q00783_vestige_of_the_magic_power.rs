//! Vestige Of The Magic Power (783) — port of
//! `dist/game/data/scripts/quests/Q00783_VestigeOfTheMagicPower/`: High-grade
//! fragments of chaos for Leona Blackbird: 300, 600 or 900 of them, daily,
//! from 99 after "Elikia's Letter". F176 on the start button. F237: the three
//! missions all asked for 300, the advanced one could never be chosen (it set
//! the intermediate one's step), and the choice could be changed under way.
//! Round 6: a player alone is counted within `AltPartyRange`, as in Java.

use crate::game_loop::quests::tables::{
    Button,
    Cond::{Finished, MinLevel},
    Press::{Accept, Do, Show},
    StartRule,
    Step::SetCond,
};
use crate::game_loop::quests::{QuestCtx, QuestScript, QuestType};
use commons::unsigned::ToUnsigned;
use data::enums::Faction;

const LEONA_BLACKBIRD: i32 = 31595;
const MONSTERS: [i32; 10] = [
    23384, 23385, 23386, 23387, 23388, 23395, 23396, 23397, 23398, 23399,
];
const MIN_LEVEL: i32 = 99;
const HIGH_GRADE_FRAGMENT_OF_CHAOS: i32 = 46557;
const BASIC_SUPPLY_BOX: i32 = 47356;
const INTERMEDIATE_SUPPLY_BOX: i32 = 47357;
const ADVANCED_SUPPLY_BOX: i32 = 47358;

/// The chances of a basic, an intermediate and an advanced box, by mission.
const CHANCES: [[f64; 3]; 3] = [[0.9, 0.4, 0.2], [0.4, 0.9, 0.2], [0.2, 0.5, 0.9]];
fn pay(ctx: &mut QuestCtx, size: i32) {
    ctx.exit_quest_type(QuestType::Daily, true);
    ctx.add_faction_points(Faction::BlackbirdClan, 100 * size);
    let chances = CHANCES[(size - 1).to_usize()];
    for (supply, chance) in [
        BASIC_SUPPLY_BOX,
        INTERMEDIATE_SUPPLY_BOX,
        ADVANCED_SUPPLY_BOX,
    ]
    .into_iter()
    .zip(chances)
    {
        ctx.give_item_randomly_without_npc(supply, 1, 1, chance, false);
    }
    if size == 3 {
        ctx.give_items(ADVANCED_SUPPLY_BOX, 1);
    }
    ctx.add_exp_and_sp(
        12_113_489_880 * i64::from(size),
        12_113_460 * i64::from(size),
    );
}

/// Who may take the quest.
const START: &[StartRule] = &[
    (MinLevel(MIN_LEVEL), "31595-00.htm"),
    (Finished("Q10455_ElikiasLetter"), "31595-00.htm"),
];

/// The buttons on its pages.
const BUTTONS: &[Button] = &[
    ("31595-02.htm", Show),
    ("31595-03.htm", Show),
    ("31595-05.htm", Show),
    ("31595-06.htm", Show),
    ("31595-07.htm", Show),
    ("31595-04.htm", Accept),
    ("31595-05a.htm", Do(1, &[SetCond(2)])),
    ("31595-06a.htm", Do(1, &[SetCond(3)])),
    ("31595-07a.htm", Do(1, &[SetCond(4)])),
];

pub struct Q00783VestigeOfTheMagicPower;

impl QuestScript for Q00783VestigeOfTheMagicPower {
    fn id(&self) -> i32 {
        783
    }

    fn name(&self) -> &'static str {
        "Q00783_VestigeOfTheMagicPower"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q00783_VestigeOfTheMagicPower"
    }

    fn start_npcs(&self) -> &[i32] {
        &[LEONA_BLACKBIRD]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[LEONA_BLACKBIRD]
    }

    fn kill_npcs(&self) -> &[i32] {
        &MONSTERS
    }

    fn quest_items(&self) -> &[i32] {
        &[HIGH_GRADE_FRAGMENT_OF_CHAOS]
    }

    fn start_rules(&self) -> &[StartRule] {
        START
    }

    fn buttons(&self) -> &[Button] {
        BUTTONS
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if let Some(answer) = ctx.done_today("31595-00a.htm") {
            return Some(answer);
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "31595-01.htm",
            (_, 1) if ctx.is_started() => "31595-04.htm",
            (_, 5) if ctx.is_started() => {
                pay(ctx, 1);
                "31595-05b.htm"
            }
            (_, 6) if ctx.is_started() => {
                pay(ctx, 2);
                "31595-06b.htm"
            }
            (_, 7) if ctx.is_started() => {
                pay(ctx, 3);
                "31595-07b.htm"
            }
            (_, _) if ctx.is_started() => "31595-08.htm",
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let players = ctx.players_for_each(true, false);
        // Java measures a party member at 1000, but a player alone through
        // `getRandomPartyMemberState`, at `AltPartyRange` (round 6).
        let reach = if players.len() == 1 {
            ctx.world.cfg.character.alt_party_range
        } else {
            1000
        };
        for player in players {
            ctx.retarget(player);
            let cond = ctx.cond();
            if (2..=4).contains(&cond)
                && ctx.in_range_of_npc(player, reach, true)
                && ctx.give_item_randomly(
                    HIGH_GRADE_FRAGMENT_OF_CHAOS,
                    1,
                    i64::from(cond - 1) * 300,
                    1.0,
                    true,
                )
            {
                ctx.set_cond(cond + 3, true);
            }
        }
    }
}
