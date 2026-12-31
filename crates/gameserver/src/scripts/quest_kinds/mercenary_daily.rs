//! The Forest of the Dead and Swamp of Screams dailies of the mercenaries at
//! 65-70, Assisting the Golden Ram Army (761) and An Ominous Request (762):
//! fifty of one item open the hand-in, and every one of a second item gathered
//! after them raises the pay.

use crate::game_loop::quests::{QuestCtx, QuestType};
use network::server_packets::quest_sounds;

pub(in crate::scripts) const MIN_LEVEL: i32 = 65;

/// Steel Door Guild Reward Box (Low-grade).
const STEEL_DOOR_BOX: i32 = 37391;

/// Minimum count of the second item, exp, sp and boxes, best first.
const REWARD: [(i64, i64, i64, i64); 10] = [
    (900, 141_403_500, 33_930, 10),
    (800, 127_263_150, 30_537, 9),
    (700, 113_122_800, 27_144, 8),
    (600, 98_982_450, 23_751, 7),
    (500, 84_842_100, 20_358, 6),
    (400, 70_701_750, 16_965, 5),
    (300, 56_546_400, 13_572, 4),
    (200, 42_421_050, 10_179, 3),
    (100, 28_280_700, 6789, 2),
    (0, 14_140_350, 3393, 1),
];

const TOP_CENTER: i32 = 2;
const YOU_CAN_GATHER_MORE: i32 = 1_802_544;

/// `onKill`: one of the `first` until there are fifty, then of the `second`.
pub(in crate::scripts) fn gather(ctx: &mut QuestCtx, first: i32, second: i32) {
    if !ctx.has_qs() || !ctx.is_started() || ctx.cond() > 2 || ctx.roll(100) >= 15 {
        return;
    }
    if ctx.quest_items_count(first) < 50 {
        ctx.give_items(first, 1);
        ctx.play_sound(quest_sounds::ITEMGET);
        if ctx.quest_items_count(first) >= 50 {
            ctx.set_cond(2, true);
            ctx.send_screen_message_npc_string(YOU_CAN_GATHER_MORE, TOP_CENTER, 6000);
        }
    } else {
        ctx.give_items(second, 1);
        ctx.play_sound(quest_sounds::ITEMGET);
    }
}

/// The hand-in, by how many of the `second` item there are.
pub(in crate::scripts) fn pay(ctx: &mut QuestCtx, second: i32) {
    let count = ctx.quest_items_count(second);
    let Some(&(_, exp, sp, boxes)) = REWARD.iter().find(|row| count >= row.0) else {
        return;
    };
    if ctx.player_level() >= MIN_LEVEL {
        ctx.add_exp_and_sp(exp, sp);
    }
    ctx.give_items(STEEL_DOOR_BOX, boxes);
    ctx.exit_quest_type(QuestType::Daily, true);
}
