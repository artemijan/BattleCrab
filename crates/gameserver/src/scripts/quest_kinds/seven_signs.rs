//! What the Seven Signs quests share: the pay of a chapter (192 to 197), and
//! the fight with Shilen's Evil Thoughts that Cain (193) and Lawrence (197)
//! call up for the Sculpture of Doubt.

use crate::game_loop::npc::say::npc_say_param;
use crate::game_loop::quests::QuestCtx;
use network::server_packets::quest_sounds;

const YOU_ARE_NOT_THE_OWNER_OF_THAT_ITEM: i32 = 19806;
const NEXT_TIME_I_WILL_SURELY_CAPTURE_YOU: i32 = 19306;
/// The caller's var: the Shilen's Evil Thoughts he called up.
const FIGHT: &str = "fight";

/// The end of a chapter, for a player of `min_level`: its experience, and
/// `page`. The page that refuses a lower one.
///
/// Callers: 192, 193, 194, 195, 196 and 197.
pub(in crate::scripts) fn finish_chapter(ctx: &mut QuestCtx, min_level: i32, page: &str) -> String {
    if ctx.player_level() < min_level {
        return "level_check.html".to_string();
    }
    ctx.add_exp_and_sp(52_518_015, 5_817_677);
    ctx.exit_quest(false, true);
    page.to_string()
}

/// Whether `monster` is still standing.
pub(in crate::scripts) fn alive(ctx: &QuestCtx, monster: i32) -> bool {
    monster != 0 && ctx.npc_location(monster).is_some() && !ctx.is_oid_dead(monster)
}

/// `caller` is busy while the monster he called lives.
pub(in crate::scripts) fn busy(ctx: &QuestCtx, caller: i32) -> bool {
    alive(ctx, ctx.npc_var_int_of(caller, FIGHT))
}

/// `caller` calls up the Evil Thoughts `npc_id`, which go for the player, for
/// five minutes.
pub(in crate::scripts) fn call_evil_thoughts(
    ctx: &mut QuestCtx,
    caller: i32,
    npc_id: i32,
    at: (i32, i32, i32, i32),
) {
    let player = ctx.player;
    let Some(monster) = ctx.add_spawn(npc_id, at, false, 0, 0) else {
        return;
    };
    ctx.set_npc_var_int_of(caller, FIGHT, monster);
    ctx.npc_say_of(monster, YOU_ARE_NOT_THE_OWNER_OF_THAT_ITEM);
    // Java's `setRunning`, 999 hate and ATTACK: one `addAttackPlayerDesire`,
    // not 999 on top of it.
    ctx.npc_attack_player_desire(monster, player);
    // `startQuestTimer("despawn", 300000, monster, null)`.
    ctx.start_quest_timer_full("despawn", 300_000, monster, 0, false);
}

/// The Evil Thoughts are beaten: one member of the killer's party at `cond`
/// has their `sculpture`, and the next step. Whether there was one.
pub(in crate::scripts) fn evil_thoughts_beaten(
    ctx: &mut QuestCtx,
    cond: i32,
    sculpture: i32,
) -> bool {
    let monster = ctx.npc;
    // `getRandomPartyMember(player, cond)`, then the range check.
    if !ctx.retarget_random_party_member_on_cond(cond) {
        return false;
    }
    ctx.give_items(sculpture, 1);
    ctx.play_sound(quest_sounds::FINISH);
    ctx.set_cond(cond + 1, false);
    ctx.cancel_quest_timers("despawn");
    let name = ctx.player_name();
    npc_say_param(
        ctx.world,
        monster,
        NEXT_TIME_I_WILL_SURELY_CAPTURE_YOU,
        Some(&name),
    );
    true
}
