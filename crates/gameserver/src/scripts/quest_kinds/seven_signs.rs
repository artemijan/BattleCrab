use crate::game_loop::npc::say::npc_say_param;
use crate::game_loop::quests::QuestCtx;
use network::server_packets::quest_sounds;

const YOU_ARE_NOT_THE_OWNER_OF_THAT_ITEM: i32 = 19806;
const NEXT_TIME_I_WILL_SURELY_CAPTURE_YOU: i32 = 19306;
const FIGHT: &str = "fight";

pub(in crate::scripts) fn finish_chapter(ctx: &mut QuestCtx, min_level: i32, page: &str) -> String {
    if ctx.player_level() < min_level {
        return "level_check.html".to_string();
    }
    ctx.add_exp_and_sp(52_518_015, 5_817_677);
    ctx.exit_quest(false, true);
    page.to_string()
}

pub(in crate::scripts) fn alive(ctx: &QuestCtx, monster: i32) -> bool {
    monster != 0 && ctx.npc_location(monster).is_some() && !ctx.is_oid_dead(monster)
}

pub(in crate::scripts) fn busy(ctx: &QuestCtx, caller: i32) -> bool {
    alive(ctx, ctx.npc_var_int_of(caller, FIGHT))
}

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
    ctx.npc_attack_player_desire(monster, player);
    ctx.start_quest_timer_full("despawn", 300_000, monster, 0, false);
}

pub(in crate::scripts) fn evil_thoughts_beaten(
    ctx: &mut QuestCtx,
    cond: i32,
    sculpture: i32,
) -> bool {
    let monster = ctx.npc;
    // The member is picked first and range-checked after.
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
