//! Kill-count steps shared by many quests.

use crate::game_loop::quests::QuestCtx;
use commons::util::lookup;
use network::server_packets::quest_sounds;

/// One more kill on the quest variable `var`: at `needed` the quest moves to
/// `next_cond` (with its own sound), short of it the item sound plays.
///
/// Callers: [`count_kill_at`], Embryo in the Swamp of Screams (10410) and
/// Embryo in the Forest of the Dead (10413), Blackbird's Name Value (10839),
/// Time to Recover (10840), The Voice of Authority (10389), Hit and Run
/// (10446), Train Like the Real Thing (10541), Investigate the Forest (10794)
/// and Crossing Fate (10797).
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
/// Callers: Report on the Situation at the Ruins (10366), In Search of the Eye
/// of Argos (10416), A Mercenary Helper (10790), Save the Souls (10793),
/// Resident Problem Solver (10786) and the Dragon Valley hunts at cond 1; Certification of Value (10353) and
/// Recertification of Value (482) at cond 2.
pub(in crate::scripts) fn count_kill_at(ctx: &mut QuestCtx, cond: i32, var: &str, needed: i32) {
    if under_way_at(ctx, cond) {
        count_kill(ctx, var, needed, cond + 1);
    }
}

/// Whether the player's quest is started and stands at `cond`.
pub(in crate::scripts) fn under_way_at(ctx: &QuestCtx, cond: i32) -> bool {
    ctx.has_qs() && ctx.is_started() && ctx.is_cond(cond)
}

/// One more on the counter `var`, which stops at `cap`, and what it stands at
/// now. The item sound plays for each one that counts.
pub(in crate::scripts) fn count_up_to(ctx: &mut QuestCtx, var: &str, cap: i32) -> i32 {
    let count = ctx.get_int(var);
    if count >= cap {
        return count;
    }
    ctx.set_var(var, (count + 1).to_string());
    ctx.play_sound(quest_sounds::ITEMGET);
    count + 1
}

/// The variable that counts the kills of `npc_id` in the quests that name it
/// after the monster.
pub(in crate::scripts) fn killed_var(npc_id: i32) -> String {
    format!("killed_{npc_id}")
}

/// One more kill of `npc_id` on its [`killed_var`], up to its cap in
/// `counters`; with all of them full the quest moves to `next_cond`.
///
/// Callers: Request to Find Sakum (10335), Sakum's Impact (10337), Divided
/// Sakum, Poslof (10358), Mutual Benefit (10394).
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

/// One more kill on `var` without a sound of its own; at `needed` the quest
/// moves to `next_cond`, and nothing counts any more.
///
/// Callers: An Orc in Love (10761), A Weakened Barrier (10780).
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

/// One more on the memo state of a quest at cond 1, which moves to cond 2 at
/// `needed`. The log follows every one of them.
///
/// Callers: Eva's Blessing (828), The Way of the Giant's Pawn (830).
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

/// One more kill on `var` while a mission of one of `sizes` sizes is under way
/// (`cond` 2 for the smallest, and up): that `cond`, and the count.
///
/// Callers: the faction dailies and the supply missions.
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

/// Another monster comes where the npc fell, for two minutes, and goes for the
/// player.
///
/// Callers: Disparaging the Phantoms (930), Memories of the Wind (931), Energy
/// of Sadness and Anger (10832).
pub(in crate::scripts) fn call_avenger(ctx: &mut QuestCtx, npc_id: i32) {
    let Some((x, y, z, _)) = ctx.npc_location(ctx.npc) else {
        return;
    };
    if let Some(avenger) = ctx.add_spawn(npc_id, (x, y, z, 0), true, 120_000, 0) {
        let player = ctx.player;
        ctx.npc_attack_player_desire(avenger, player);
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
/// cond 1 moves to cond 2; or of its command channel with
/// `command_channel`.
///
/// Callers: the Crystal Caverns dailies, Thwarting Mimir's Plan (10540)
/// without the command channel; The Villain of the Underground Mine, Teredor
/// (459), A Sick Ambition (10459) with it.
pub(in crate::scripts) fn advance_party_within_reach(ctx: &mut QuestCtx, command_channel: bool) {
    let near = |ctx: &QuestCtx, member, range| ctx.check_if_in_range(member, range, false);
    advance_those(ctx, command_channel, near);
}

/// Every member of the killer's party, or of its command channel with
/// `command_channel`, within `AltPartyRange` of the npc (3D, centre
/// to centre) at cond 1 moves to cond 2.
///
/// Callers: Block the Exit (760), Attack the Command Post (824), Abandoned
/// God's Creature (10312), Undecaying Memory of the Past (10316) and the
/// Hunter's Guild hunts without the command channel; Slay Dark Lord Ekimus
/// (776) and Tiat (777), Owner of Hall (10351), Resurrected Owner of Hall
/// (10354), Day of Liberation (10382) with it.
pub(in crate::scripts) fn advance_party_near_npc(ctx: &mut QuestCtx, command_channel: bool) {
    let near = |ctx: &QuestCtx, member, range| ctx.in_range_of_npc(member, range, true);
    advance_those(ctx, command_channel, near);
}

/// Of the killer's party, or its command channel, the members at cond 1 who are
/// `near`, at `AltPartyRange`, move to cond 2.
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

/// What a kill leaves: the item, how many of it the quest needs, and the chance
/// of it.
pub(in crate::scripts) type Loot = (i32, i64, f64);

/// One more of the item from this kill for a quest at `cond`; with the last one
/// the quest moves on, `with_sound` or without.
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

/// [`collect`] for everyone [`each_near`] the npc.
pub(in crate::scripts) fn collect_each_near(ctx: &mut QuestCtx, cond: i32, loot: Loot) {
    each_near(ctx, |ctx| collect(ctx, cond, loot, true));
}

/// [`collect_one`] for everyone [`each_near`] the npc.
pub(in crate::scripts) fn each_near_finds(ctx: &mut QuestCtx, cond: i32, item: i32, limit: i64) {
    each_near(ctx, |ctx| collect_one(ctx, cond, item, limit));
}

/// What a kill leaves for one member of the killer's party at `cond`, picked
/// by `getRandomPartyMember(player, cond)`.
pub(in crate::scripts) struct PartyDrop {
    pub from: &'static [i32],
    pub cond: i32,
    pub item: i32,
    /// The quest moves on at so many.
    pub needed: i64,
    /// So many rolls out of so many win it; without odds every kill does, and
    /// nothing is rolled.
    pub odds: Option<(i32, i32)>,
}

/// The first of `drops` that the killed npc has.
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

/// One more `item`: whether there are `needed` of them now. Short of it the
/// item sound plays.
pub(in crate::scripts) fn one_more(ctx: &mut QuestCtx, item: i32, needed: i64) -> bool {
    ctx.give_items(item, 1);
    let enough = ctx.quest_items_count(item) >= needed;
    if !enough {
        ctx.play_sound(quest_sounds::ITEMGET);
    }
    enough
}

/// Runs `step` with no npc in the context, for Java's `giveItemRandomly`
/// calls that pass none: a champion's kill brings no bonus there.
pub(in crate::scripts) fn without_npc(ctx: &mut QuestCtx, step: impl FnOnce(&mut QuestCtx)) {
    let npc = std::mem::replace(&mut ctx.npc, 0);
    step(ctx);
    ctx.npc = npc;
}

/// [`collect`], [`without_npc`].
pub(in crate::scripts) fn collect_without_npc(
    ctx: &mut QuestCtx,
    cond: i32,
    loot: Loot,
    with_sound: bool,
) {
    without_npc(ctx, |ctx| collect(ctx, cond, loot, with_sound));
}

/// [`collect`], [`without_npc`], for one member of the killer's party picked by
/// `getRandomPartyMemberState(player, cond, playerChance, npc)`, the killer
/// weighing `player_chance`.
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

/// One `item` from every kill for a quest at `cond`, which moves on at
/// `limit` of them. The item sound plays for the last one too.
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

/// Runs `step` for every member of the killer's party within `AltPartyRange`
/// of the npc (3D, centre to centre), the context turned to them.
pub(in crate::scripts) fn each_near(ctx: &mut QuestCtx, mut step: impl FnMut(&mut QuestCtx)) {
    let range = ctx.world.cfg.character.alt_party_range;
    for player in ctx.players_for_each(true, false) {
        if ctx.in_range_of_npc(player, range, true) {
            ctx.retarget(player);
            step(ctx);
        }
    }
}

/// Runs `step` for every member of the killer's party whose quest stands at
/// `cond` and who is within Java's `checkIfInRange` of the npc (`AltPartyRange`
/// plus both collision radii, 2D, same instance), the context turned to them.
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

/// The kill a quest at `cond` waits for: it moves on.
pub(in crate::scripts) fn advance(ctx: &mut QuestCtx, cond: i32) {
    if ctx.is_cond(cond) {
        ctx.set_cond(cond + 1, true);
    }
}

/// One more kill on `var` for a quest at `cond`, which moves on at `needed`.
/// Unlike in [`count_kill`] the item sound plays for the last one too.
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

/// The rows of a kill counter, as `npc_log_list` answers them: the npc or
/// `NpcString` it is for, whether it is an `NpcString`, and the count.
pub(in crate::scripts) type KillLog = Vec<(i32, bool, i32)>;

/// The count in `var` on one line, at `cond` only.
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

/// [`log`], from the first kill on: Java lists nothing before
/// it.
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

/// At `cond`, a line for each of the monsters `ids`, counted in variables
/// named by their ids.
pub(in crate::scripts) fn log_each(ctx: &QuestCtx, cond: i32, ids: &[i32]) -> KillLog {
    log_counted(ctx, cond, "", ids)
}

/// [`log_each`], for variables named by `prefix` and the id.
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

/// The count in `var` once a mission of a faction daily is chosen (`cond` 2).
pub(in crate::scripts) fn log_mission(ctx: &QuestCtx, npc_string: i32, var: &str) -> KillLog {
    if ctx.cond() < 2 {
        return Vec::new();
    }
    vec![(npc_string, true, ctx.get_int(var))]
}

/// One more kill of this monster for one member of the killer's party, picked
/// by `getRandomPartyMemberState(player, cond, 3, npc)`; with `needed` of each
/// of `ids` down the quest moves on. `with_sound` is for both steps.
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

/// Utilize the Darkness, Seed of Infinity (780) and of Annihilation (781):
/// everyone of the party within 1,000 of the npc looks for one more `item`. At
/// 50 of them the quest can be handed in, at 500 it is full.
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

/// The step a quest at `cond` waits for is `needed` of `item` in the bag.
pub(in crate::scripts) fn advance_holding(ctx: &mut QuestCtx, cond: i32, item: i32, needed: i64) {
    if ctx.is_cond(cond) && ctx.quest_items_count(item) >= needed {
        ctx.set_cond(cond + 1, true);
    }
}

/// The counter of a quest under way, for a player back in the game.
pub(in crate::scripts) fn resend_log(ctx: &mut QuestCtx) {
    if ctx.is_started() {
        ctx.send_npc_log_list();
    }
}
