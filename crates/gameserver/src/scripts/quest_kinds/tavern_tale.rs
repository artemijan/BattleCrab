//! The tales lived again in the Mystic Tavern, Devil's Treasure, Tauti (833)
//! and Pitiable Melisa (835): a movie before the teller's eyes begins one, and
//! Settlen pays for it.

use crate::game_loop::quests::QuestCtx;

const FRENZED_TAUTIS_FRAGMENT: i32 = 47884;
const INSANE_KELBIMS_FRAGMENT: i32 = 47885;
const MYSTIC_ARMOR_PIACE: i32 = 46587;
const SOE_MISTYC_TAVERN: i32 = 46564;

/// The prize: the armor piece up to `armor_until` of a hundred.
pub(in crate::scripts) fn give_prize(ctx: &mut QuestCtx, armor_until: i32) {
    let prize = match ctx.roll(100) {
        ..=10 => FRENZED_TAUTIS_FRAGMENT,
        11..=20 => INSANE_KELBIMS_FRAGMENT,
        roll if roll <= armor_until => MYSTIC_ARMOR_PIACE,
        _ => SOE_MISTYC_TAVERN,
    };
    ctx.give_items(prize, 1);
}

/// `onCreatureSee` of the teller: a player new to the tale sees `movie`, and
/// the quest starts.
pub(in crate::scripts) fn begin(ctx: &mut QuestCtx, movie: i32) {
    if ctx.player == 0 {
        return;
    }
    ctx.ensure_qs();
    if ctx.is_created() {
        let player = ctx.player;
        ctx.play_movie(player, movie);
        ctx.start_quest();
    }
}
