//! Kill rewards: `Attackable.calculateRewards` (XP/SP shares, then the drops to
//! the top damage dealer) and the auto-loot `Player.addItem`. The drop rolls and
//! a player's death drop live in the child modules.

use super::add_exp_and_sp;
use super::award_raid_points;
use super::consume_kill_vitality;
use super::overhit_bonus;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::client_for_player;
use crate::game_loop::helpers::{send_sm_to_client, send_to_client};
use crate::game_loop::items::ground_items::drop_item_from_npc;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use data::item_data::ADENA_ID;
use data::model::Player;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;
use data::model::formulas;
use data::model::region::regions_adjacent;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

use network::server_packets::sm_ids::C1_DIED_AND_DROPPED_S3_S2_S;

pub(crate) mod death_drop;
pub(crate) mod drops;
use drops::{auto_loots, chest_drop_template, event_drops, is_herb, roll_drops, roll_spoil_drops};

/// `Attackable.calculateRewards`: XP/SP shares from the aggro list, and the
/// drops to the top damage dealer — or to the leader of the party that
/// out-damaged him. Party members pool shares and split via
/// `Party.distributeXpAndSp` (G10).
pub(crate) fn calculate_rewards(world: &mut World, npc_oid: i32, killer_oid: i32) {
    let Some(npc) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
    else {
        return;
    };
    let Some(t) = npc.template(&world.data).cloned() else {
        return;
    };
    let Some(npc_region) = region_cell_of(world, npc_oid) else {
        return;
    };
    let (nx, ny, nz) = {
        let Some(pos) = world.objects.get_component::<Position>(&npc_oid) else {
            return;
        };
        (pos.x, pos.y, pos.z)
    };
    // `Config.CHAMPION_ENABLE && _champion` — multiplies the drops below and
    // the exp/sp further down, and decides `useVitalityRate()`, which gates
    // whether this kill charges vitality and pays PA points at all.
    let is_champion = world.cfg.champion.enable
        && world
            .objects
            .get_component::<data::model::npc::Npc>(&npc_oid)
            .is_some_and(|n| n.champion);
    // `_isRaid`, the `isBoss` of `getVitalityPoints(level, exp, _isRaid)`: the
    // two boss classes set it in their constructors, `Monster.onSpawn` on a
    // raid's minion (`setIsRaidMinion(_master.isRaid())`).
    let is_raid = t.is_raid() || crate::game_loop::npc::minions::is_raid_minion(world, npc_oid);
    // `useVitalityRate()` is overridden by the two boss classes:
    // `RaidBoss` returns `RaidbossUseVitality` (False on this dist) and
    // `GrandBoss` a flat `false`, so their exp carries no vitality or exp
    // bonus. A raid minion is a plain `Monster` and keeps the champion rule.
    let use_vitality_rate = match t.type_name.as_str() {
        "RaidBoss" => world.cfg.character.raidboss_use_vitality,
        "GrandBoss" => false,
        _ => world.cfg.champion.uses_vitality_rate(is_champion),
    };

    // Damage shares (players only, > 1 damage, still within reward range —
    // `calculateDistance3D(attacker) > ALT_PARTY_RANGE` drops the entry, so
    // the range is 3D and inclusive).
    let reward_range = f64::from(world.cfg.character.alt_party_range);
    // Java `calculateRewards`: `info.getAttacker().getActingPlayer()` — every
    // damage dealer is resolved to the player behind it, so a **summon's**
    // damage counts for its owner. Without this a summoner's pet did all the
    // work and the owner earned nothing.
    //
    // Collected first because resolving borrows the store while the aggro list
    // is still borrowed.
    let entries: Vec<(i32, f64)> = {
        let Some(aggro) = world
            .objects
            .get_component::<data::model::npc::AggroList>(&npc_oid)
        else {
            return;
        };
        aggro
            .0
            .iter()
            .map(|(&oid, info)| (oid, info.damage))
            .collect()
    };
    let (shares, total_damage, max_dealer) =
        damage_shares(world, &entries, (nx, ny, nz), reward_range);

    let max_damage = max_dealer.map_or(0.0, |(_, d)| d);
    let top_party_leader = top_party_leader(world, &entries, max_damage);

    // Drops go to the leader of the party that out-damaged the top
    // individual, else to the top damage dealer (fall back to the killer); a
    // looter in a party routes every item through `Party.distributeItem`
    // (`Player.doAutoLoot`).
    // The killer fallback resolves too: a pet's killing blow loots for its
    // owner.
    let killer_oid = crate::game_loop::combat::pvp::acting_player(world, killer_oid);

    // Raid points go to the top damage dealer whoever the drops are rolled
    // for — Java's `maxDealer != null && isOnline() ? maxDealer : lastAttacker`.
    if let Some(earner) = max_dealer.map(|(id, _)| id).or(Some(killer_oid)) {
        award_raid_points(world, npc_oid, earner);
    }
    let looter = top_party_leader
        .or(max_dealer.map(|(id, _)| id))
        .or_else(|| {
            world
                .objects
                .has_component::<Player>(&killer_oid)
                .then_some(killer_oid)
        });
    if let Some(looter) = looter {
        drop_loot(
            world,
            npc_oid,
            &t,
            looter,
            killer_oid,
            top_party_leader,
            is_champion,
            (nx, ny),
        );
    }
    // `doItemDrop(lastAttacker)` with no player to drop for: a fake player's
    // kill drops loot under `FakePlayerCanDropItems`.
    if looter.is_none()
        && world.cfg.custom_misc.fake_player_can_drop_items
        && crate::game_loop::npc::fake_player::is_fake(world, killer_oid)
    {
        let drop_template = chest_drop_template(world, npc_oid, &t);
        let drops = roll_drops(
            world,
            drop_template.as_ref().unwrap_or(&t),
            killer_oid,
            is_champion,
        );
        crate::game_loop::npc::fake_player::drop_loot(world, npc_oid, killer_oid, drops);
    }
    if total_damage <= 0.0 {
        return;
    }
    // `Attackable.calculateRewards`: `if (!getMustRewardExpSP()) return;` —
    // an unlocked chest hands out its loot but pays no exp or sp, and a fake
    // player pays none either (`_mustGiveExpSp && !isFakePlayer()`).
    if world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .is_some_and(|n| !n.must_reward_exp_sp)
        || crate::game_loop::npc::fake_player::is_fake(world, npc_oid)
    {
        return;
    }
    // `calculateExpAndSp` per attacker: template reward × rate × damage
    // share × level-gap multiplier. Attackers in a party pool their shares
    // once (the Java party branch); the rest reward solo.
    let (rate_xp, skill_point_rate) = (world.cfg.rates.rate_xp, world.cfg.rates.rate_sp);
    let max_level_diff = world.cfg.rates.monster_exp_max_level_difference;
    let champion_exp_sp = if is_champion {
        world.cfg.champion.rewards_exp_sp
    } else {
        1.0
    };
    let mut processed: rustc_hash::FxHashSet<i32> = rustc_hash::FxHashSet::default();
    for &(player_oid, damage) in &shares {
        if processed.contains(&player_oid) {
            continue;
        }
        let party_id = world
            .objects
            .get_component::<data::model::components::social::PartyRef>(&player_oid)
            .map(|r| r.0);
        let Some(party_id) = party_id else {
            // Solo branch.
            let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
                continue;
            };
            let Some(pregion) = region_cell_of(world, player_oid) else {
                continue;
            };
            if !regions_adjacent(npc_region, pregion) {
                continue; // Java `isInSurroundingRegion(attacker)`.
            }
            let player_level = p.level;
            let gap = formulas::progression::exp_sp_level_gap_multiplier(
                player_level,
                t.level,
                max_level_diff,
            );
            let mut exp = (t.exp * rate_xp * damage / total_damage * gap).max(0.0);
            let mut sp = (t.sp * skill_point_rate * damage / total_damage * gap).max(0.0);
            // Java multiplies both by `CHAMPION_REWARDS_EXP_SP` here — before
            // the over-hit bonus and before the premium rates.
            exp *= champion_exp_sp;
            sp *= champion_exp_sp;
            // `Attackable.onKill`: the over-hit bonus rides on this attacker's
            // share, but only for whoever actually landed the killing blow.
            exp += overhit_bonus(world, npc_oid, player_oid, exp);
            // `if (!attacker.isDead())` — an attacker who died before the mob
            // did hears of the over-hit and earns nothing.
            let dead = world
                .objects
                .get_component::<Vitals>(&player_oid)
                .is_none_or(|v| v.dead);
            if dead {
                continue;
            }
            // `Attackable.onKill`: premium rates apply *before* the vitality /
            // skill bonus multiplier `addExpAndSp` folds in.
            if crate::game_loop::admin::premium::has_premium_status(world, player_oid) {
                exp *= world.cfg.premium.rate_xp;
                sp *= world.cfg.premium.rate_sp;
            }
            add_exp_and_sp(world, player_oid, exp, sp, use_vitality_rate);
            // Java consumes vitality only when `exp > 0`, and keys the amount on
            // the *pre-bonus* exp — the same value it just handed to
            // `addExpAndSp`. A champion kill skips the whole block unless
            // `ChampionEnableVitality` (Java `useVitalityRate()`).
            if exp > 0.0 && use_vitality_rate {
                consume_kill_vitality(world, player_oid, player_level, &t, exp, is_raid);
                // Java pairs the PA-point award with `updateVitalityPoints`
                // inside `if (useVitalityRate())` — but it is *not* behind
                // `Config.ENABLE_VITALITY`, which `consume_kill_vitality`
                // early-returns on, so it has to sit out here.
                crate::game_loop::character::pc_cafe::give_point(world, player_oid, exp);
            }
            continue;
        };

        // Party branch: pool every member's share; alive members within
        // `ALT_PARTY_RANGE` of the corpse are rewarded, the top rewarded
        // level keys the level-gap multiplier and the cutoff. In a command
        // channel the *whole channel* shares (Java `Attackable` line 621:
        // `isInCommandChannel() ? cc.getMembers() : party.getMembers()`).
        let cc_id = crate::game_loop::party::command_channel::cc_id_of_party(world, party_id);
        let members =
            crate::game_loop::party::command_channel::cc_or_party_members(world, party_id);
        let share_of: rustc_hash::FxHashMap<i32, f64> = shares.iter().copied().collect();
        let npc_instance = crate::game_loop::helpers::instance_of(world, npc_oid);
        let mut party_dmg = 0.0;
        let mut rewarded: Vec<(i32, i32)> = Vec::new();
        let mut party_lvl = 0;
        for &m in &members {
            let dead = world
                .objects
                .get_component::<Vitals>(&m)
                .is_none_or(|v| v.dead);
            if dead {
                // A dead member's share stays in Java's `rewards` map and
                // rewards nothing: when its own turn comes, every live
                // member's share is already taken and `partyDmg` is 0.
                continue;
            }
            // `calculateDistance3D(partyPlayer) < ALT_PARTY_RANGE` — 3D and
            // strict, unlike the damage-share gate above.
            let in_range = world
                .objects
                .get_component::<Position>(&m)
                .is_some_and(|p| {
                    crate::game_loop::space::distance::dist3d_xyz(p.x, p.y, p.z, nx, ny, nz)
                        < reward_range
                });
            // `rewards.remove(partyPlayer)`: a share is pooled once. Without
            // the `insert` test a party with a dead damage dealer was paid
            // again on that member's turn, from the same live shares.
            if let Some(&share) = share_of.get(&m)
                && processed.insert(m)
                && in_range
            {
                party_dmg += share;
            }
            if !in_range {
                continue;
            }
            let level = world
                .objects
                .get_component::<Player>(&m)
                .map_or(0, |p| p.level);
            party_lvl = party_lvl.max(level);
            // `Party.getValidMembers`: only a member in the monster's own
            // instance shares the split. Java keeps the others in
            // `rewardedMembers` and hands them `addExpAndSp(0, 0)`; leaving
            // them out of the list is the same thing.
            if crate::game_loop::helpers::instance_of(world, m) == npc_instance {
                rewarded.push((m, level));
            }
        }
        // In a CC the level-gap key is the channel's level (its highest party
        // level), not the rewarded members' max (Java lines 642-646).
        if let Some(id) = cc_id
            && let Some(cc) = world.command_channels.get(&id)
        {
            party_lvl = cc.level;
        }
        processed.insert(player_oid);
        if party_dmg <= 0.0 || rewarded.is_empty() {
            continue;
        }
        // `calculateExpAndSp(partyLvl, partyDmg, totalDamage)` already scales
        // by the party's share of the damage. Java then multiplies by
        // `partyMul = partyDmg / totalDamage` as well, squaring the fraction
        // whenever an outsider helped; that second factor is Java's bug and is
        // not applied here.
        let gap =
            formulas::progression::exp_sp_level_gap_multiplier(party_lvl, t.level, max_level_diff);
        let mut exp = (t.exp * rate_xp * party_dmg / total_damage * gap).max(0.0) * champion_exp_sp;
        let sp =
            (t.sp * skill_point_rate * party_dmg / total_damage * gap).max(0.0) * champion_exp_sp;
        // "When in party, the over-hit exp bonus is given to the whole party
        // and split proportionally." Java tests the over-hitter against the
        // attacker whose map entry happens to be iterated first, so the bonus
        // was lost whenever that was another member; any member of the group
        // who landed the over-hit earns it here.
        let over_hitter = world
            .objects
            .get_component::<data::model::components::combat::Overhit>(&npc_oid)
            .map(|oh| {
                crate::game_loop::servitor::owner_of(world, oh.attacker).unwrap_or(oh.attacker)
            });
        if let Some(over_hitter) = over_hitter
            && members.contains(&over_hitter)
        {
            exp += overhit_bonus(world, npc_oid, over_hitter, exp);
        }
        crate::game_loop::party::distribute_xp_and_sp(
            world,
            &rewarded,
            party_lvl,
            exp,
            sp,
            &t,
            is_raid,
            use_vitality_rate,
        );
    }
}

/// The damage shares: each aggro entry resolved to the player behind it,
/// kept when it dealt more than 1 and stands within `reward_range` (3D,
/// inclusive) of the corpse, a player's own and pet's entries merged. Returns
/// the shares, their total and the top dealer.
fn damage_shares(
    world: &World,
    entries: &[(i32, f64)],
    (nx, ny, nz): (i32, i32, i32),
    reward_range: f64,
) -> (Vec<(i32, f64)>, f64, Option<(i32, f64)>) {
    let mut shares: Vec<(i32, f64)> = Vec::new();
    let mut total_damage = 0.0;
    let mut max_dealer: Option<(i32, f64)> = None;
    for &(dealer_oid, damage) in entries {
        let player_oid = crate::game_loop::combat::pvp::acting_player(world, dealer_oid);
        // Only players earn. A summon resolves to its owner; a mob to itself,
        // which is not a player and so is skipped as before.
        if !world.objects.has_component::<Player>(&player_oid) {
            continue;
        }
        // Range is measured from the **earner**, as Java does — a pet fighting
        // out of its owner's reward range earns them nothing.
        let Some(ppos) = world.objects.get_component::<Position>(&player_oid) else {
            continue;
        };
        if damage <= 1.0 {
            continue;
        }
        let dist =
            crate::game_loop::space::distance::dist3d_xyz(ppos.x, ppos.y, ppos.z, nx, ny, nz);
        if dist > reward_range {
            continue;
        }
        total_damage += damage;
        // A player who both hit the mob and had a pet hit it appears twice;
        // merge rather than double-counting them in the share split.
        if let Some(existing) = shares.iter_mut().find(|(id, _)| *id == player_oid) {
            existing.1 += damage;
        } else {
            shares.push((player_oid, damage));
        }
        let merged = shares
            .iter()
            .find(|(id, _)| *id == player_oid)
            .map_or(damage, |(_, d)| *d);
        if max_dealer.is_none_or(|(_, d)| merged > d) {
            max_dealer = Some((player_oid, merged));
        }
    }
    (shares, total_damage, max_dealer)
}

/// Java's `damagingParties`: each party's damage is the sum of its
/// members' **own** aggro entries above 1 — a summon's entry is not a
/// member's, and no range test applies here.
///
/// Returns that party's leader when `mostDamageParty.damage > maxDamage`.
fn top_party_leader(world: &World, entries: &[(i32, f64)], max_damage: f64) -> Option<i32> {
    let mut party_damage: Vec<(u32, f64)> = Vec::new();
    for &(dealer_oid, damage) in entries {
        if damage <= 1.0 || !world.objects.has_component::<Player>(&dealer_oid) {
            continue;
        }
        let Some(pid) = world
            .objects
            .get_component::<data::model::components::social::PartyRef>(&dealer_oid)
            .map(|r| r.0)
        else {
            continue;
        };
        match party_damage.iter_mut().find(|(id, _)| *id == pid) {
            Some(entry) => entry.1 += damage,
            None => party_damage.push((pid, damage)),
        }
    }
    // `mostDamageParty`, and its leader when
    // `mostDamageParty.damage > maxDamage`.
    let mut most_damage_party: Option<(u32, f64)> = None;
    for &(pid, damage) in &party_damage {
        if most_damage_party.is_none_or(|(_, d)| damage > d) {
            most_damage_party = Some((pid, damage));
        }
    }
    most_damage_party
        .filter(|&(_, damage)| damage > max_damage)
        .and_then(|(pid, _)| {
            world
                .parties
                .get(&pid)
                .map(data::model::party::Party::leader)
        })
}

/// `doItemDrop` for `looter`: the cursed-weapon check, the spoil roll, the
/// death and event drops — on the ground, auto-looted or shared out by the
/// party — and a raid boss's drop announcement.
fn drop_loot(
    world: &mut World,
    npc_oid: i32,
    t: &data::npc_data::NpcTemplate,
    looter: i32,
    killer_oid: i32,
    top_party_leader: Option<i32>,
    is_champion: bool,
    (nx, ny): (i32, i32),
) {
    // `doItemDrop`'s `CursedWeaponsManager.checkDrop(this, player)`,
    // before the spoil and the death drops.
    crate::game_loop::items::cursed_weapon::on_monster_killed(world, npc_oid, looter);
    // `doItemDrop`: a mob that died spoiled rolls its `<spoil>` list into
    // the sweep loot (`DropType.SPOIL`), stashed on the corpse until a
    // `Sweeper` cast claims it. The level-gap gate uses the same main
    // damage dealer as the death drops (Java passes the same `player`).
    // `isSpoiled() && !_plundered`: a plundered mob rolled its spoil
    // while alive and keeps whatever Plunder left.
    let spoiled = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .is_some_and(|n| n.spoiler_object_id != 0 && !n.plundered);
    if spoiled {
        let sweep = roll_spoil_drops(world, t, looter);
        if let Some(npc) = world
            .objects
            .get_component_mut::<data::model::npc::Npc>(&npc_oid)
        {
            // `_sweepItems.set(...)`: `null`/empty → `isSweepActive()` false.
            npc.sweep_items = if sweep.is_empty() { None } else { Some(sweep) };
        }
    }

    // `Chest.doItemDrop` — a chest that was **not** unlocked rolls a
    // *different* npc id's drop list (18265-18286 shift by +3536, the
    // 18287-18298 pairs map onto six fixed ids). So smashing a box open
    // and picking its lock are two different loot tables, and only the
    // Unlock path (`setSpecialDrop`) gets the box's own.
    let drop_template = chest_drop_template(world, npc_oid, t);
    let mut drops = roll_drops(
        world,
        drop_template.as_ref().unwrap_or(t),
        looter,
        is_champion,
    );
    // The event drops ride the same loop below, but only the template's
    // own drops are announced for a raid.
    let death_drop_count = drops.len();
    // `doEventDrop(lastAttacker, this)` (or the top party's leader): the
    // event drops go to whoever landed the killing blow, not to the top
    // damage dealer (round 20).
    let event_looter = top_party_leader.unwrap_or(killer_oid);
    drops.extend(event_drops(world, t, event_looter));
    // A raid's drops follow `AutoLootRaids` (off on this dist — they hit
    // the ground even though `AutoLoot` is on), everything else `AutoLoot`
    // (Java `Attackable.doItemDrop`).
    let is_raid = crate::game_loop::npc::bosses::raid_curse::gives_raid_curse(world, npc_oid);
    // `_isRaid && !_isRaidMinion` — the boss itself, not its adds.
    let announces = t.is_raid();
    for (index, (item_id, count)) in drops.into_iter().enumerate() {
        let looter = if index >= death_drop_count {
            event_looter
        } else {
            looter
        };
        let party_id = world
            .objects
            .get_component::<data::model::components::social::PartyRef>(&looter)
            .map(|r| r.0);
        // `isFlying()` sits beside the item-id list at the head of
        // Java's test: a flying mob's drops never touch the ground.
        // `EventDropManager.doEventDrop` asks the plain `AutoLoot` (or the
        // id list), raid or herb alike, not `doItemDrop`'s three-way test.
        let auto = if index >= death_drop_count {
            let cfg = &world.cfg.character;
            cfg.auto_loot_item_ids.contains(&item_id) || cfg.auto_loot
        } else {
            auto_loots(world, item_id, is_raid)
        };
        if t.flying || auto {
            match party_id {
                // `Player.doAutoLoot`: a herb is never shared out.
                Some(pid) if !is_herb(world, item_id) => crate::game_loop::party::distribute_item(
                    world,
                    pid,
                    looter,
                    item_id,
                    count,
                    (nx, ny),
                ),
                _ => give_item(world, looter, item_id, count),
            }
        } else {
            // `dropItem(player, drop)`: scattered around the corpse.
            drop_item_from_npc(world, npc_oid, item_id, count, looter);
        }
        // "Broadcast message if RaidBoss was defeated" — once per drop,
        // looted or on the ground.
        if announces && index < death_drop_count {
            let sm = server_packets::system_message_with(
                C1_DIED_AND_DROPPED_S3_S2_S,
                &[
                    SmParam::Text(t.name.clone()),
                    SmParam::ItemName(item_id),
                    SmParam::Long(count),
                ],
            );
            crate::game_loop::net::broadcast::broadcast_from(world, npc_oid, &sm);
        }
    }
}

/// `Player.addItem` (auto-loot path): stack or create, persist, notify.
/// Whether a drop is auto-looted at all is [`auto_loots`]'s call, made by the
/// caller: with `AutoLoot = False` the listed ids (adena on this dist) still
/// come here.
pub(crate) fn give_item(world: &mut World, player_oid: i32, item_id: i32, count: i64) {
    let Some(changes) = inventory::add_inventory_item_changes(world, player_oid, item_id, count)
    else {
        tracing::warn!("give_item: object-id pool exhausted, dropping loot {item_id}×{count}");
        return;
    };

    // "You have obtained …" + InventoryUpdate + the weight/adena footers.
    let Some(client_id) = client_for_player(world, player_oid) else {
        return;
    };
    if item_id == ADENA_ID {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_OBTAINED_S1_ADENA,
            &[SmParam::Long(count)],
        );
    } else {
        send_to_client(
            world,
            client_id,
            server_packets::obtained_item_sm(item_id, count),
        );
    }
    // Java `Player.addItem` funnels through `PlayerInventory.addItem` →
    // `sendInventoryUpdate`, so the status-bar adena counter and weight bar
    // refresh with the loot. Sending the bare `InventoryUpdate` left the bar
    // stale until the next relog/item-list.
    inventory::send_inventory_update(world, player_oid, &changes);
}
