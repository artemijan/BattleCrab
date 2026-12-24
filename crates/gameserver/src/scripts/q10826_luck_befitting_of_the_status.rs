//! Luck Befitting Of The Status (10826) — port of
//! `dist/game/data/scripts/quests/Q10826_LuckBefittingOfTheStatus/`: the
//! Lady's Knife enchanted to +7 for the Blacksmith of Mammon's certificate and
//! a weapon, once, from 100 while Lionel's third test is on. F176 on the start
//! button. F237: a new knife was had for the asking with the old one still in
//! the bag.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const BLACKSMITH_OF_MAMMON: i32 = 31126;
const LADY_KNIFE: i32 = 45645;
const MERLOT_CERTIFICATE: i32 = 46056;
const KURTIZ_CERTIFICATE: i32 = 46057;
const GUSTAV_CERTIFICATE: i32 = 45636;
const MAMMON_CERTIFICATE: i32 = 45635;
const SPELLBOOK_FATE_OF_THE_EXALTED: i32 = 46036;
const MIN_LEVEL: i32 = 100;

const MAIN: &str = "Q10823_ExaltedOneWhoShattersTheLimit";
const NEEDED: i32 = 7;
const WEAPONS: [(&str, i32); 14] = [
    ("reward_shaper", 17416),
    ("reward_cutter", 17417),
    ("reward_slasher", 17418),
    ("reward_avenger", 17419),
    ("reward_fighter", 17420),
    ("reward_stormer", 17421),
    ("reward_thrower", 17422),
    ("reward_shooter", 17423),
    ("reward_buster", 17424),
    ("reward_caster", 17425),
    ("reward_retributer", 17426),
    ("reward_dualsword", 17427),
    ("reward_dualdagger", 17428),
    ("reward_dualblunt", 17429),
];
pub struct Q10826LuckBefittingOfTheStatus;

impl QuestScript for Q10826LuckBefittingOfTheStatus {
    fn id(&self) -> i32 {
        10826
    }

    fn name(&self) -> &'static str {
        "Q10826_LuckBefittingOfTheStatus"
    }

    fn html_dir(&self) -> &'static str {
        "quests/Q10826_LuckBefittingOfTheStatus"
    }

    fn start_npcs(&self) -> &[i32] {
        &[BLACKSMITH_OF_MAMMON]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[BLACKSMITH_OF_MAMMON]
    }

    fn quest_items(&self) -> &[i32] {
        &[LADY_KNIFE]
    }

    fn start_condition_html(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.player_level() < MIN_LEVEL {
            Some("31126-02.html".to_string())
        } else if ctx.other_quest_cond(MAIN) == 0 {
            Some("31126-03.html".to_string())
        } else {
            None
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        match event {
            "31126-04.htm" | "31126-05.htm" => {}
            "31126-06.html" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; the rest of the start runs again there (a second
                // item, a reset step) and a failed offer is refused (J, fixed:
                // once, from CREATED).
                if ctx.is_created() {
                    if self.start_condition_html(ctx).is_some() {
                        return None;
                    }
                    ctx.start_quest();
                    ctx.give_items(LADY_KNIFE, 1);
                }
            }
            "31126-08.html" if ctx.is_cond(1) && !(ctx.quest_items_count(LADY_KNIFE) > 0) => {
                ctx.give_items(LADY_KNIFE, 1);
            }
            other
                if ctx.is_cond(1) && ctx.item_enchant_level(LADY_KNIFE).unwrap_or(0) >= NEEDED =>
            {
                let &(_, weapon) = WEAPONS.iter().find(|(name, _)| *name == other)?;
                if ctx.player_level() < MIN_LEVEL {
                    return Some(ctx.no_quest_level_reward_html());
                }
                let last = [KURTIZ_CERTIFICATE, MERLOT_CERTIFICATE, GUSTAV_CERTIFICATE]
                    .iter()
                    .all(|&item| ctx.quest_items_count(item) > 0);
                ctx.give_items(weapon, 1);
                ctx.give_items(MAMMON_CERTIFICATE, 1);
                ctx.give_items(SPELLBOOK_FATE_OF_THE_EXALTED, 1);
                ctx.exit_quest(false, true);
                return Some(
                    if last {
                        "31126-15.html"
                    } else {
                        "31126-14.html"
                    }
                    .to_string(),
                );
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        if ctx.is_completed() {
            return Some(ctx.already_completed_html());
        }
        let page = match (ctx.npc_id, ctx.cond()) {
            (_, _) if ctx.is_created() => "31126-01.htm",
            (_, _) if ctx.is_started() => match ctx.item_enchant_level(LADY_KNIFE) {
                None => "31126-07.html",
                Some(..=0) => "31126-09.html",
                Some(1..=4) => "31126-10.html",
                Some(5..=6) => "31126-11.html",
                Some(NEEDED) => "31126-12.html",
                Some(_) => "31126-13.html",
            },
            _ => return Some(ctx.no_quest_html()),
        };
        Some(page.to_string())
    }
}
