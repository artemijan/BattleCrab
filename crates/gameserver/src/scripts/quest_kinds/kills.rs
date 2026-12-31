use crate::game_loop::quests::QuestCtx;
use commons::util::lookup;
use network::server_packets::quest_sounds;

/// On the last kill only the `next_cond` sound plays, not the item sound.
pub(in crate::scripts) fn count_kill(ctx: &mut QuestCtx, var: &str, needed: i32, next_cond: i32) {
    let count = ctx.get_int(var) + 1;
    ctx.set_var(var, count.to_string());
    if count >= needed {
        ctx.set_cond(next_cond, true);
    } else {
        ctx.play_sound(quest_sounds::ITEMGET);
    }
}

pub(in crate::scripts) fn count_kill_at(ctx: &mut QuestCtx, cond: i32, var: &str, needed: i32) {
    if under_way_at(ctx, cond) {
        count_kill(ctx, var, needed, cond + 1);
    }
}

pub(in crate::scripts) fn under_way_at(ctx: &QuestCtx, cond: i32) -> bool {
    ctx.has_qs() && ctx.is_started() && ctx.is_cond(cond)
}

pub(in crate::scripts) fn count_up_to(ctx: &mut QuestCtx, var: &str, cap: i32) -> i32 {
    let count = ctx.get_int(var);
    if count >= cap {
        return count;
    }
    ctx.set_var(var, (count + 1).to_string());
    ctx.play_sound(quest_sounds::ITEMGET);
    count + 1
}

pub(in crate::scripts) fn killed_var(npc_id: i32) -> String {
    format!("killed_{npc_id}")
}

pub(in crate::scripts) fn count_among(
    ctx: &mut QuestCtx,
    counters: &[(i32, i32)],
    npc_id: i32,
    next_cond: i32,
) {
    if let Some(cap) = lookup(counters, npc_id) {
        count_up_to(ctx, &killed_var(npc_id), cap);
    }
    let full = |&(id, cap): &(i32, i32)| ctx.get_int(&killed_var(id)) == cap;
    if counters.iter().all(full) {
        ctx.set_cond(next_cond, true);
    }
}

pub(in crate::scripts) fn count_silently(
    ctx: &mut QuestCtx,
    var: &str,
    needed: i32,
    next_cond: i32,
) {
    let kills = ctx.get_int(var) + 1;
    if kills > needed {
        return;
    }
    ctx.set_var(var, kills.to_string());
    if kills == needed {
        ctx.set_cond(next_cond, true);
    }
}

pub(in crate::scripts) fn count_in_memo(ctx: &mut QuestCtx, needed: i32) {
    if !ctx.is_cond(1) {
        return;
    }
    let count = ctx.memo_state() + 1;
    ctx.set_memo_state(count);
    if count >= needed {
        ctx.set_cond(2, true);
    }
    ctx.send_npc_log_list();
}

/// Returns the cond and the count; cond 2 is the smallest of the `sizes`
/// missions, and up.
pub(in crate::scripts) fn count_for_mission(
    ctx: &mut QuestCtx,
    sizes: i32,
    var: &str,
) -> Option<(i32, i32)> {
    let cond = ctx.cond();
    if !(2..2 + sizes).contains(&cond) {
        return None;
    }
    let killed = ctx.get_int(var) + 1;
    ctx.set_var(var, killed.to_string());
    Some((cond, killed))
}

pub(in crate::scripts) fn call_avenger(ctx: &mut QuestCtx, npc_id: i32) {
    let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
        return;
    };
    if let Some(avenger) = ctx.add_spawn(npc_id, (x, y, z, 0), true, 120_000, 0) {
        let player = ctx.player;
        ctx.npc_attack_player_desire(avenger, player);
    }
}

/// No range check: every party member at cond 1 moves on, wherever they are.
pub(in crate::scripts) fn advance_party(ctx: &mut QuestCtx) {
    for player in ctx.players_for_each(true, false) {
        ctx.retarget(player);
        if ctx.is_cond(1) {
            ctx.set_cond(2, true);
        }
    }
}

/// In range here is `AltPartyRange` plus both collision radii, 2D, same
/// instance.
pub(in crate::scripts) fn advance_party_within_reach(ctx: &mut QuestCtx, command_channel: bool) {
    let near = |ctx: &QuestCtx, member, range| ctx.check_if_in_range(member, range, false);
    advance_those(ctx, command_channel, near);
}

/// In range here is `AltPartyRange`, 3D, centre to centre.
pub(in crate::scripts) fn advance_party_near_npc(ctx: &mut QuestCtx, command_channel: bool) {
    let near = |ctx: &QuestCtx, member, range| ctx.in_range_of_npc(member, range, true);
    advance_those(ctx, command_channel, near);
}

fn advance_those(
    ctx: &mut QuestCtx,
    command_channel: bool,
    near: impl Fn(&QuestCtx, i32, i32) -> bool,
) {
    let range = ctx.world.cfg.character.alt_party_range;
    for member in ctx.players_for_each(true, command_channel) {
        if near(ctx, member, range) {
            ctx.retarget(member);
            advance(ctx, 1);
        }
    }
}

/// (item, how many the quest needs, chance).
pub(in crate::scripts) type Loot = (i32, i64, f64);

pub(in crate::scripts) fn collect(
    ctx: &mut QuestCtx,
    cond: i32,
    (item, limit, chance): Loot,
    with_sound: bool,
) {
    if ctx.is_started() && ctx.is_cond(cond) && ctx.give_item_randomly(item, 1, limit, chance, true)
    {
        ctx.set_cond(cond + 1, with_sound);
    }
}

pub(in crate::scripts) fn collect_each_near(ctx: &mut QuestCtx, cond: i32, loot: Loot) {
    each_near(ctx, |ctx| collect(ctx, cond, loot, true));
}

pub(in crate::scripts) fn each_near_finds(ctx: &mut QuestCtx, cond: i32, item: i32, limit: i64) {
    each_near(ctx, |ctx| collect_one(ctx, cond, item, limit));
}

pub(in crate::scripts) struct PartyDrop {
    pub from: &'static [i32],
    pub cond: i32,
    pub item: i32,
    pub needed: i64,
    /// (wins, out of); `None` wins every kill, with no roll.
    pub odds: Option<(i32, i32)>,
}

pub(in crate::scripts) fn collect_for_one(ctx: &mut QuestCtx, drops: &[PartyDrop]) {
    let Some(drop) = drops.iter().find(|drop| drop.from.contains(&ctx.npc_id)) else {
        return;
    };
    if !ctx.retarget_random_party_member_on_cond(drop.cond)
        || drop.odds.is_some_and(|(wins, of)| ctx.roll(of) >= wins)
    {
        return;
    }
    if one_more(ctx, drop.item, drop.needed) {
        ctx.set_cond(drop.cond + 1, true);
    }
}

/// Returns whether there are `needed` now; the item sound plays only while
/// short of it.
pub(in crate::scripts) fn one_more(ctx: &mut QuestCtx, item: i32, needed: i64) -> bool {
    ctx.give_items(item, 1);
    let enough = ctx.quest_items_count(item) >= needed;
    if !enough {
        ctx.play_sound(quest_sounds::ITEMGET);
    }
    enough
}

/// Runs `step` with no npc in the context, so a champion's kill brings no
/// bonus.
pub(in crate::scripts) fn without_npc(ctx: &mut QuestCtx, step: impl FnOnce(&mut QuestCtx)) {
    let npc = std::mem::replace(&mut ctx.npc, 0);
    step(ctx);
    ctx.npc = npc;
}

pub(in crate::scripts) fn collect_without_npc(
    ctx: &mut QuestCtx,
    cond: i32,
    loot: Loot,
    with_sound: bool,
) {
    without_npc(ctx, |ctx| collect(ctx, cond, loot, with_sound));
}

/// The killer weighs `player_chance` in the pick.
pub(in crate::scripts) fn collect_by_one(
    ctx: &mut QuestCtx,
    (cond, player_chance): (i32, i32),
    (item, limit, chance): Loot,
) {
    if ctx.retarget_random_party_member(cond, player_chance)
        && ctx.give_item_randomly_without_npc(item, 1, limit, chance, true)
    {
        ctx.set_cond(cond + 1, true);
    }
}

/// The item sound plays for the last one too.
pub(in crate::scripts) fn collect_one(ctx: &mut QuestCtx, cond: i32, item: i32, limit: i64) {
    if !ctx.is_cond(cond) {
        return;
    }
    ctx.give_items(item, 1);
    ctx.play_sound(quest_sounds::ITEMGET);
    if ctx.quest_items_count(item) >= limit {
        ctx.set_cond(cond + 1, true);
    }
}

/// In range is `AltPartyRange`, 3D, centre to centre; `step` runs with the
/// context turned to each member.
pub(in crate::scripts) fn each_near(ctx: &mut QuestCtx, mut step: impl FnMut(&mut QuestCtx)) {
    let range = ctx.world.cfg.character.alt_party_range;
    for player in ctx.players_for_each(true, false) {
        if ctx.in_range_of_npc(player, range, true) {
            ctx.retarget(player);
            step(ctx);
        }
    }
}

/// In range is `AltPartyRange` plus both collision radii, 2D, same instance;
/// `step` runs with the context turned to each member.
pub(in crate::scripts) fn each_within_reach_at(
    ctx: &mut QuestCtx,
    cond: i32,
    mut step: impl FnMut(&mut QuestCtx),
) {
    let range = ctx.world.cfg.character.alt_party_range;
    for member in ctx.players_for_each(true, false) {
        if !ctx.check_if_in_range(member, range, false) {
            continue;
        }
        ctx.retarget(member);
        if ctx.is_cond(cond) {
            step(ctx);
        }
    }
}

pub(in crate::scripts) fn advance(ctx: &mut QuestCtx, cond: i32) {
    if ctx.is_cond(cond) {
        ctx.set_cond(cond + 1, true);
    }
}

/// Unlike [`count_kill`], the item sound plays for the last one too.
pub(in crate::scripts) fn count_each(ctx: &mut QuestCtx, cond: i32, var: &str, needed: i32) {
    if !ctx.is_cond(cond) {
        return;
    }
    let killed = ctx.get_int(var) + 1;
    ctx.set_var(var, killed.to_string());
    ctx.play_sound(quest_sounds::ITEMGET);
    if killed >= needed {
        ctx.set_cond(cond + 1, true);
    }
}

/// (npc or `NpcString` id, whether it is an `NpcString`, count).
pub(in crate::scripts) type KillLog = Vec<(i32, bool, i32)>;

pub(in crate::scripts) fn log(
    ctx: &QuestCtx,
    cond: i32,
    (line, is_npc_string): (i32, bool),
    var: &str,
) -> KillLog {
    if !ctx.is_started() || !ctx.is_cond(cond) {
        return Vec::new();
    }
    vec![(line, is_npc_string, ctx.get_int(var))]
}

/// Lists nothing before the first kill.
pub(in crate::scripts) fn log_begun(
    ctx: &QuestCtx,
    cond: i32,
    counter: (i32, bool),
    var: &str,
) -> KillLog {
    let mut rows = log(ctx, cond, counter, var);
    rows.retain(|row| row.2 > 0);
    rows
}

pub(in crate::scripts) fn log_each(ctx: &QuestCtx, cond: i32, ids: &[i32]) -> KillLog {
    log_counted(ctx, cond, "", ids)
}

pub(in crate::scripts) fn log_counted(
    ctx: &QuestCtx,
    cond: i32,
    prefix: &str,
    ids: &[i32],
) -> KillLog {
    if !ctx.is_started() || !ctx.is_cond(cond) {
        return Vec::new();
    }
    let row = |&id: &i32| (id, false, ctx.get_int(&format!("{prefix}{id}")));
    ids.iter().map(row).collect()
}

pub(in crate::scripts) fn log_mission(ctx: &QuestCtx, npc_string: i32, var: &str) -> KillLog {
    if ctx.cond() < 2 {
        return Vec::new();
    }
    vec![(npc_string, true, ctx.get_int(var))]
}

pub(in crate::scripts) fn advance_by_one_of(
    ctx: &mut QuestCtx,
    cond: i32,
    (ids, needed): (&[i32], i32),
    with_sound: bool,
) {
    if !ctx.retarget_random_party_member(cond, 3) {
        return;
    }
    let var = ctx.npc_id.to_string();
    let killed = ctx.get_int(&var);
    if killed < needed {
        ctx.set_var(&var, (killed + 1).to_string());
        if with_sound {
            ctx.play_sound(quest_sounds::ITEMGET);
        }
    }
    ctx.send_npc_log_list();
    if ids.iter().all(|id| ctx.get_int(&id.to_string()) >= needed) {
        ctx.set_cond(cond + 1, with_sound);
    }
}

/// At 50 of the item the quest can be handed in, at 500 it is full.
pub(in crate::scripts) fn gather_from_seed(ctx: &mut QuestCtx, item: i32) {
    for player in ctx.players_for_each(true, false) {
        ctx.retarget(player);
        if !ctx.in_range_of_npc(player, 1000, true) || !(ctx.is_cond(1) || ctx.is_cond(2)) {
            continue;
        }
        ctx.give_item_randomly(item, 1, 500, 0.25, true);
        let gathered = ctx.quest_items_count(item);
        if ctx.is_cond(1) && gathered >= 50 {
            ctx.set_cond(2, true);
        }
        if ctx.is_cond(2) && gathered >= 500 {
            ctx.set_cond(3, true);
        }
    }
}

pub(in crate::scripts) fn advance_holding(ctx: &mut QuestCtx, cond: i32, item: i32, needed: i64) {
    if ctx.is_cond(cond) && ctx.quest_items_count(item) >= needed {
        ctx.set_cond(cond + 1, true);
    }
}

pub(in crate::scripts) fn resend_log(ctx: &mut QuestCtx) {
    if ctx.is_started() {
        ctx.send_npc_log_list();
    }
}
