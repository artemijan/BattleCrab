//! Collecting in the Air (10274) — port of
//! `dist/game/data/scripts/quests/Q10274_CollectingInTheAir/`: after 10273,
//! Lekon hands over eight Star Stone Collection Scrolls; read at a red, blue
//! or green Star Stone, each breaks it for its colour. F176: the start button
//! checks nothing and gave eight scrolls on every press; the port checks
//! level 75 and 10273, and starts once.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::quests::q10273_good_day_to_fly::MIN_LEVEL;
use network::server_packets::quest_sounds;

pub const QUEST_NAME: &str = "Q10274_CollectingInTheAir";

const LEKON: i32 = 32557;
// Items
const SCROLL: i32 = 13844;
const RED: i32 = 13858;
const BLUE: i32 = 13859;
const GREEN: i32 = 13860;
/// Red, blue and green Star Stones.
const MOBS: [i32; 9] = [
    18684, 18685, 18686, // Red Star Stone
    18687, 18688, 18689, // Blue Star Stone
    18690, 18691, 18692, // Green Star Stone
];
/// The collection scroll's skill.
const COLLECT: i32 = 2630;

pub struct Q10274CollectingInTheAir;

impl Q10274CollectingInTheAir {
    fn may_start(ctx: &QuestCtx) -> bool {
        ctx.player_level() >= MIN_LEVEL
            && ctx.other_quest_completed(crate::scripts::quests::q10273_good_day_to_fly::QUEST_NAME)
    }
}

impl QuestScript for Q10274CollectingInTheAir {
    fn id(&self) -> i32 {
        10274
    }
    fn name(&self) -> &'static str {
        QUEST_NAME
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q10274_CollectingInTheAir"
    }
    fn start_npcs(&self) -> &[i32] {
        &[LEKON]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[LEKON]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &MOBS
    }
    fn quest_items(&self) -> &[i32] {
        &[SCROLL, RED, BLUE, GREEN]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return Some(ctx.no_quest_html());
        }
        // J, fixed: Java's re-press gives eight more scrolls.
        if event == "32557-03.html" && ctx.is_created() {
            if !Self::may_start(ctx) {
                return None;
            }
            ctx.start_quest();
            ctx.give_items(SCROLL, 8);
        }
        Some(event.to_string())
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, _targets: &[i32]) {
        if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(1) || skill_id != COLLECT {
            return;
        }
        let colour = match ctx.npc_id {
            18684..=18686 => RED,
            18687..=18689 => BLUE,
            _ => GREEN,
        };
        ctx.give_items(colour, 1);
        ctx.play_sound(quest_sounds::ITEMGET);
        let (npc, caster) = (ctx.npc, ctx.player);
        ctx.npc_do_die(npc, caster);
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.is_completed() {
            "32557-0a.html"
        } else if ctx.is_created() {
            if Self::may_start(ctx) {
                "32557-01.htm"
            } else {
                "32557-00.html"
            }
        } else if [RED, BLUE, GREEN]
            .iter()
            .map(|&c| ctx.quest_items_count(c))
            .sum::<i64>()
            >= 8
        {
            ctx.give_items(13728, 1);
            ctx.add_exp_and_sp(25160, 2525);
            ctx.exit_quest(false, true);
            "32557-05.html"
        } else {
            "32557-04.html"
        };
        Some(page.to_string())
    }
}
