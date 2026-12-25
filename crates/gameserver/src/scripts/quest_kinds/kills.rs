//! Kill-count steps shared by many quests.

use crate::game_loop::quests::QuestCtx;
use crate::network::server_packets::quest_sounds;

/// One more kill on the quest variable `var`: at `needed` the quest moves to
/// `next_cond` (with its own sound), short of it the item sound plays.
///
/// Callers: [`count_kill_at`], Embryo in the Swamp of Screams (10410) and
/// Embryo in the Forest of the Dead (10413), Blackbird's Name Value (10839)
/// and Time to Recover (10840).
pub(in crate::scripts) fn count_kill(ctx: &mut QuestCtx, var: &str, needed: i32, next_cond: i32) {
    let count = ctx.get_int(var) + 1;
    ctx.set_var(var, count.to_string());
    if count >= needed {
        ctx.set_cond(next_cond, true);
    } else {
        ctx.play_sound(quest_sounds::ITEMGET);
    }
}

/// [`count_kill`] for a started quest at `cond`, moving it to `cond + 1`.
///
/// Callers: In Search of the Eye of Argos (10416), A Mercenary Helper
/// (10790), Save the Souls (10793) at cond 1; Certification of Value (10353),
/// Recertification of Value (482) at cond 2.
pub(in crate::scripts) fn count_kill_at(ctx: &mut QuestCtx, cond: i32, var: &str, needed: i32) {
    if !ctx.has_qs() || !ctx.is_started() || !ctx.is_cond(cond) {
        return;
    }
    count_kill(ctx, var, needed, cond + 1);
}

/// Every member of the killer's party, or of its command channel when
/// `include_command_channel`, at cond 1 and within `AltPartyRange` of the
/// npc (3D) moves to cond 2.
///
/// Callers: Owner of Hall (10351), Resurrected Owner of Hall (10354), Day of
/// Liberation (10382) with the command channel; Abandoned God's Creature
/// (10312), Undecaying Memory of the Past (10316) without.
pub(in crate::scripts) fn advance_group_in_range(
    ctx: &mut QuestCtx,
    include_command_channel: bool,
) {
    let range = ctx.world.cfg.character.alt_party_range;
    for member in ctx.players_for_each(true, include_command_channel) {
        ctx.retarget(member);
        if ctx.is_cond(1) && ctx.in_range_of_npc(member, range, true) {
            ctx.set_cond(2, true);
        }
    }
}

/// Every member of the killer's party at cond 1 moves to cond 2, wherever
/// they are.
///
/// Callers: Final Embryo Apostle (10454), Bloody Battle - Meeting the
/// Commander (10846).
pub(in crate::scripts) fn advance_party(ctx: &mut QuestCtx) {
    for player in ctx.players_for_each(true, false) {
        ctx.retarget(player);
        if ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
    }
}

/// Every member of the killer's party within Java's `checkIfInRange` of the
/// npc (`AltPartyRange` plus both collision radii, 2D, same instance) at
/// cond 1 moves to cond 2.
///
/// Callers: the Crystal Caverns dailies, Thwarting Mimir's Plan (10540).
pub(in crate::scripts) fn advance_party_within_reach(ctx: &mut QuestCtx) {
    let range = ctx.world.cfg.character.alt_party_range;
    for player in ctx.players_for_each(true, false) {
        if !ctx.check_if_in_range(player, range, false) {
            continue;
        }
        ctx.retarget(player);
        if ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
    }
}

/// Every member of the killer's party, or of its command channel when
/// `include_command_channel`, within `AltPartyRange` of the npc (3D, centre
/// to centre) at cond 1 moves to cond 2.
///
/// Callers: Block the Exit (760), Attack the Command Post (824) without the
/// command channel; Slay Dark Lord Ekimus (776) with it.
pub(in crate::scripts) fn advance_party_near_npc(
    ctx: &mut QuestCtx,
    include_command_channel: bool,
) {
    let range = ctx.world.cfg.character.alt_party_range;
    for player in ctx.players_for_each(true, include_command_channel) {
        if !ctx.in_range_of_npc(player, range, true) {
            continue;
        }
        ctx.retarget(player);
        if ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
    }
}
