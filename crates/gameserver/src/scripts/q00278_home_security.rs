//! Home Security (278) — port of
//! `dist/game/data/scripts/quests/Q00278_HomeSecurity/`: Tunatun's
//! repeatable from 82: 300 Sel Mahum Manes from the Beast Farm's raiders
//! for enchant scrolls or Water Crystals. F176: the start button checked
//! nothing; the port checks level and state. F206: the reward button paid
//! at any step; the port pays for the 300 manes. Round 9: the buttons are
//! answered only at Tunatun.

use crate::game_loop::quests::{QuestCtx, QuestScript};

pub const QUEST_NAME: &str = "Q00278_HomeSecurity";

const TUNATUN: i32 = 31537;
const FARM_RAVAGER_CRAZY: i32 = 18905;
const FARM_BANDIT: i32 = 18906;
const BEAST_DEVOURER: i32 = 18907;
const SEL_MAHUM_MANE: i32 = 15531;
const MANE_COUNT: i64 = 300;
const MIN_LEVEL: i32 = 82;
/// The reward by a roll of 100: the roll it stays under, item, count.
const REWARDS: [(i32, i32, i64); 13] = [
    (10, 960, 1),
    (19, 960, 2),
    (27, 960, 3),
    (34, 960, 4),
    (40, 960, 5),
    (45, 960, 6),
    (49, 960, 7),
    (52, 960, 8),
    (54, 960, 9),
    (55, 960, 10),
    (75, 9553, 1),
    (90, 9553, 2),
    (100, 959, 1),
];

pub struct Q00278HomeSecurity;

impl QuestScript for Q00278HomeSecurity {
    fn id(&self) -> i32 {
        278
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00278_HomeSecurity"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TUNATUN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TUNATUN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[FARM_RAVAGER_CRAZY, FARM_BANDIT, BEAST_DEVOURER]
    }
    fn quest_items(&self) -> &[i32] {
        &[SEL_MAHUM_MANE]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() || ctx.npc_id != TUNATUN {
            return None;
        }
        let old_enough = ctx.player_level() >= MIN_LEVEL;
        match event {
            "31537-02.htm" if !old_enough => return Some("31537-03.html".to_string()),
            "31537-02.htm" => {}
            "31537-04.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if !old_enough {
                        return None;
                    }
                    ctx.start_quest();
                }
            }
            "31537-07.html" => {
                if !ctx.is_cond(2) || ctx.quest_items_count(SEL_MAHUM_MANE) < MANE_COUNT {
                    return None;
                }
                let roll = ctx.roll(100);
                let &(_, item, count) = REWARDS.iter().find(|(under, ..)| roll < *under)?;
                ctx.give_items(item, count);
                ctx.exit_quest(true, true);
            }
            _ => return None,
        }
        Some(event.to_string())
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_created() {
            "31537-01.htm"
        } else if !ctx.is_started() {
            return Some(ctx.no_quest_html());
        } else if ctx.is_cond(1) || ctx.quest_items_count(SEL_MAHUM_MANE) < MANE_COUNT {
            "31537-06.html"
        } else {
            "31537-05.html"
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc_id = ctx.npc_id;
        if !ctx.retarget_random_party_member(1, 3) {
            return;
        }
        let (count, chance) = if npc_id == FARM_RAVAGER_CRAZY {
            let most = if ctx.roll(1000) < 486 { 6 } else { 5 };
            (i64::from(ctx.roll(most) + 1), 1.0)
        } else {
            (1, 0.85)
        };
        if ctx.give_item_randomly(SEL_MAHUM_MANE, count, MANE_COUNT, chance, true) {
            ctx.set_cond(2, true);
        }
    }
}
