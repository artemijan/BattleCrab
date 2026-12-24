//! Into the Flame (618) — port of
//! `dist/game/data/scripts/quests/Q00618_IntoTheFlame/`, a repeatable quest
//! at 60: fifty vacualite ores from the Forge of the Gods, smelted by Hilda,
//! for Klein's Vacualite Floating Stone.
//!
//! F188: a kill gives the ore to a party member on cond 2 but checks the
//! killer's ore count against the fifty, so a party member could gather past
//! fifty while the killer had fewer, and then Hilda, who wants exactly
//! fifty, never smelted it; and a killer with fifty stopped everyone's ore.
//! The port counts the member's ore. F176: the start button checks nothing;
//! the port checks Klein's level 60.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets::quest_sounds;

const KLEIN: i32 = 31540;
const HILDA: i32 = 31271;
/// Monster, ore chance out of 1000.
const MONSTERS: [(i32, i32); 8] = [
    (21274, 630),
    (21276, 630),
    (21282, 670),
    (21283, 670),
    (21284, 670),
    (21290, 710),
    (21291, 710),
    (21292, 710),
];
const MONSTER_IDS: [i32; 8] = {
    let mut ids = [0; 8];
    let mut i = 0;
    while i < 8 {
        ids[i] = MONSTERS[i].0;
        i += 1;
    }
    ids
};
const VACUALITE_ORE: i32 = 7265;
const VACUALITE: i32 = 7266;
const VACUALITE_FLOATING_STONE: i32 = 7267;
const MIN_LEVEL: i32 = 60;
const REQUIRED_COUNT: i64 = 50;

pub struct Q00618IntoTheFlame;

impl QuestScript for Q00618IntoTheFlame {
    fn id(&self) -> i32 {
        618
    }
    fn name(&self) -> &'static str {
        "Q00618_IntoTheFlame"
    }
    fn html_dir(&self) -> &'static str {
        "quests/Q00618_IntoTheFlame"
    }
    fn start_npcs(&self) -> &[i32] {
        &[KLEIN]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[HILDA, KLEIN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &MONSTER_IDS
    }
    fn quest_items(&self) -> &[i32] {
        &[VACUALITE_ORE, VACUALITE]
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if !ctx.has_qs() {
            return None;
        }
        let page = match event {
            "31540-03.htm" => {
                // Java's `startQuest` does nothing past CREATED and the page
                // still shows; a failed offer is refused (J, fixed: Java starts).
                if ctx.is_created() {
                    if ctx.player_level() < MIN_LEVEL {
                        return None;
                    }
                    ctx.start_quest();
                }
                event
            }
            "31540-05.html" => {
                if ctx.quest_items_count(VACUALITE) == 0 {
                    "31540-03.htm"
                } else {
                    ctx.give_items(VACUALITE_FLOATING_STONE, 1);
                    ctx.exit_quest(true, true);
                    event
                }
            }
            "31271-02.html" if ctx.is_started() && ctx.is_cond(1) => {
                ctx.set_cond(2, true);
                event
            }
            "31271-05.html" => {
                if ctx.is_started()
                    && ctx.is_cond(3)
                    && ctx.quest_items_count(VACUALITE_ORE) == REQUIRED_COUNT
                {
                    ctx.take_items(VACUALITE_ORE, -1);
                    ctx.give_items(VACUALITE, 1);
                    ctx.set_cond(4, true);
                    event
                } else {
                    "31271-03.html"
                }
            }
            _ => return None,
        };
        Some(page.to_string())
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let Some(&(_, chance)) = MONSTERS.iter().find(|m| m.0 == ctx.npc_id) else {
            return;
        };
        if !ctx.retarget_random_party_member_on_cond(2)
            || ctx.quest_items_count(VACUALITE_ORE) >= REQUIRED_COUNT
            || ctx.roll(1000) >= chance
        {
            return;
        }
        ctx.give_items(VACUALITE_ORE, 1);
        if ctx.quest_items_count(VACUALITE_ORE) >= REQUIRED_COUNT {
            ctx.set_cond(3, true);
        } else {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        ctx.ensure_qs();
        let page = if ctx.npc_id == KLEIN {
            if ctx.is_created() {
                Some(if ctx.player_level() < MIN_LEVEL {
                    "31540-01.html"
                } else {
                    "31540-02.htm"
                })
            } else if ctx.is_started() {
                Some(if ctx.is_cond(4) {
                    "31540-04.html"
                } else {
                    "31540-03.htm"
                })
            } else {
                None
            }
        } else if !ctx.is_started() {
            None
        } else {
            match ctx.cond() {
                1 => Some("31271-01.html"),
                2 => Some("31271-03.html"),
                3 => Some("31271-04.html"),
                4 => Some("31271-06.html"),
                _ => None,
            }
        };
        Some(page.map_or_else(|| ctx.no_quest_html(), str::to_string))
    }
}
