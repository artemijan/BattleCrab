use super::grant_and_notify;
use super::magic_success_input;
use crate::game_loop::helpers::send_sm_bare_to_player as send_sm;
use crate::game_loop::helpers::send_to_player;
use crate::game_loop::npc::npc_template;
use crate::model::components::stats::Vitals;
use crate::model::formulas;
use crate::model::skill::Skill;
use crate::network::server_packets;
use crate::world::World;

/// `handlers/effecthandlers/Spoil.java` + its `calcSuccess`
/// (`Formulas.calcMagicSuccess`): mark a live monster spoiled so its `<spoil>`
/// list rolls into sweep loot on death, wake its AI (`EVT_ATTACKED`), and
/// message the caster. A resisted cast does nothing and says nothing — the
/// roll comes first, as `applyEffectScope` asks `calcSuccess` before it runs
/// `instant` — then non-monster/dead targets are rejected and an already-
/// spoiled mob reports it.
pub(crate) fn apply_spoil(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) {
    use crate::model::npc::Npc;
    use server_packets::sm_ids;

    // `calcSuccess` = `Formulas.calcMagicSuccess`, unconditional here — Spoil's
    // own handler calls it directly, so `MagicFailures` doesn't gate it. A
    // failure skips `instant()` whole: no message at all.
    if !magic_succeeds(world, caster_oid, target_oid, skill) {
        return;
    }
    // `!effected.isMonster() || effected.isDead()` → INVALID_TARGET.
    let is_monster = crate::game_loop::combat::is_npc_oid(target_oid)
        && npc_template(world, target_oid).is_some_and(|t| t.is_auto_attackable());
    let dead = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| v.dead)
        .unwrap_or(true);
    if !is_monster || dead {
        send_sm(world, caster_oid, sm_ids::INVALID_TARGET);
        return;
    }
    // `target.isSpoiled()` → already spoiled.
    if world
        .objects
        .get_component::<Npc>(&target_oid)
        .map(|n| n.spoiler_object_id != 0)
        .unwrap_or(false)
    {
        send_sm(world, caster_oid, sm_ids::IT_HAS_ALREADY_BEEN_SPOILED);
        return;
    }
    if let Some(npc) = world.objects.get_component_mut::<Npc>(&target_oid) {
        npc.spoiler_object_id = caster_oid;
    }
    send_sm(
        world,
        caster_oid,
        sm_ids::THE_SPOIL_CONDITION_HAS_BEEN_ACTIVATED,
    );
    // `target.getAI().notifyEvent(EVT_ATTACKED, effector)`.
    crate::game_loop::combat::npc_wake_on_attacked(world, target_oid, caster_oid);
    // … whose `onActionAttacked` makes the faction call.
    crate::game_loop::npc::ai::faction::faction_call_on_attacked(
        world, target_oid, caster_oid, false,
    );
}

/// `Formulas.calcMagicSuccess` — the `calcSuccess` of `Spoil` and `Plunder`.
fn magic_succeeds(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) -> bool {
    let penalty = world
        .cfg
        .npc
        .skill_chance_penalty_for_lvl_differences
        .clone();
    let input = magic_success_input(world, caster_oid, target_oid, skill, &penalty);
    formulas::magic::calc_magic_success(&input, world.roll(100))
}

/// `handlers/skill/effects/Plunder.java` — spoil and sweep a **live** monster
/// in one go: `setPlundered` rolls its `<spoil>` list now and claims it for
/// the caster, then the loot is handed out as a sweep would. Short of the
/// slots or the weight, it stays on the mob (no message), and its death
/// won't roll another.
pub(crate) fn apply_plunder(world: &mut World, caster_oid: i32, target_oid: i32, skill: &Skill) {
    use crate::model::npc::Npc;
    use server_packets::sm_ids;

    if !magic_succeeds(world, caster_oid, target_oid, skill)
        || !world
            .objects
            .has_component::<crate::model::Player>(&caster_oid)
    {
        return;
    }
    // `!effected.isMonster()` — no dead check, unlike Spoil.
    let Some(t) = crate::game_loop::combat::is_npc_oid(target_oid)
        .then(|| npc_template(world, target_oid))
        .flatten()
        .filter(|t| t.is_auto_attackable())
        .cloned()
    else {
        send_sm(world, caster_oid, sm_ids::INVALID_TARGET);
        return;
    };
    if world
        .objects
        .get_component::<Npc>(&target_oid)
        .is_some_and(|n| n.spoiler_object_id != 0)
    {
        send_sm(
            world,
            caster_oid,
            sm_ids::PLUNDER_SKILL_HAS_BEEN_ALREADY_USED_ON_THIS_TARGET,
        );
        return;
    }
    let loot = crate::game_loop::death::roll_spoil_drops(world, &t, caster_oid);
    if let Some(npc) = world.objects.get_component_mut::<Npc>(&target_oid) {
        npc.plundered = true;
        npc.spoiler_object_id = caster_oid;
        npc.sweep_items = if loot.is_empty() {
            None
        } else {
            Some(loot.clone())
        };
    }
    if !sweep_fits(world, caster_oid, &loot) {
        return;
    }
    if let Some(items) = world
        .objects
        .get_component_mut::<Npc>(&target_oid)
        .and_then(|n| n.sweep_items.take())
    {
        // Salvation's `player.tryLuck()`: a lucky plunder doubles every count.
        let factor = if crate::game_loop::character::luck::try_luck(world, caster_oid) {
            2
        } else {
            1
        };
        let items = items
            .into_iter()
            .map(|(id, count)| (id, count * factor))
            .collect();
        // Alone, `addItem(PICKUP, …)`: the "obtained" lines.
        hand_out_sweep(world, caster_oid, target_oid, items, false);
    }
    // `getAI().notifyAction(Action.ATTACKED, effector)`.
    crate::game_loop::combat::npc_wake_on_attacked(world, target_oid, caster_oid);
    // … whose `onActionAttacked` makes the faction call.
    crate::game_loop::npc::ai::faction::faction_call_on_attacked(
        world, target_oid, caster_oid, false,
    );
}

/// `checkInventorySlotsAndWeight(getSpoilLootItems(), …)`: the slots and
/// the carry weight for the sweep loot.
///
/// Java's `getSpoilLootItems` yields one *template* per line, so the count is
/// never looked at: a line needs one slot when its item is not stackable or
/// not yet held (even a non-stackable line of 3), and `lootWeight +=
/// item.getWeight()` adds one unit's weight per line — quirks and all.
pub(crate) fn sweep_fits(world: &World, caster_oid: i32, pending: &[(i32, i64)]) -> bool {
    let mut slots = 0i64;
    let mut loot_weight = 0i64;
    let inventory = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&caster_oid);
    for &(item_id, _) in pending {
        let template = world.data.item_data.get(item_id);
        let stackable = template.is_some_and(|t| t.is_stackable);
        let held = inventory.map_or(0, |i| i.count_of(item_id));
        slots += i64::from(!stackable || held <= 0);
        loot_weight += template.map_or(0, |t| i64::from(t.weight));
    }
    crate::game_loop::stats::weight::validate_capacity(world, caster_oid, slots)
        && crate::game_loop::stats::weight::validate_weight(world, caster_oid, loot_weight)
}

/// `Attackable.checkSpoilOwner`'s test: the sweeper spoiled it, or is in the
/// spoiler's looter party (`isInLooterParty`: the command channel when there
/// is one, else the party).
pub(crate) fn is_spoil_owner(world: &World, sweeper: i32, spoiler: i32) -> bool {
    sweeper == spoiler
        || crate::game_loop::party::command_channel::is_in_looter_party(world, sweeper, spoiler)
}

use crate::network::server_packets::sm_ids::C1_HAS_OBTAINED_S2_BY_USING_SWEEPER;
use crate::network::server_packets::sm_ids::C1_HAS_OBTAINED_S3_S2_S_BY_USING_SWEEPER;

/// The claimed sweep loot, item by item: the sweeper alone, or in a party
/// `Party.distributeItem(player, item, true, monster)` — adena split between
/// the members in range, anything else to the sweeper (or to a member picked
/// under a `*_INCLUDING_SPOIL` loot rule) with the "by using sweeper" notice
/// to the rest of the party.
///
/// The looter's own line follows the `ItemProcessType` Java adds it under:
/// `SWEEP` ("You have earned …") for the party's spoil looter and for a solo
/// `Sweeper` (`solo_sweep`), `PICKUP` ("You have obtained …") for a solo
/// `Plunder`.
fn hand_out_sweep(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    items: Vec<(i32, i64)>,
    solo_sweep: bool,
) {
    use crate::model::components::space::Position;
    use server_packets::SmParam;
    let corpse = world
        .objects
        .get_component::<Position>(&target_oid)
        .map(|p| (p.x, p.y))
        .unwrap_or((0, 0));
    let party_id = world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&caster_oid)
        .map(|r| r.0);
    for (item_id, count) in items {
        // Sweep loot always enters the looter's inventory (Java `addItem`),
        // bypassing the auto-loot ground-drop toggle.
        let Some(party_id) = party_id else {
            if solo_sweep {
                grant_sweep(world, caster_oid, item_id, count);
            } else {
                grant_and_notify(world, caster_oid, &[(item_id, count, 0)]);
            }
            continue;
        };
        if item_id == crate::data::item_data::ADENA_ID {
            // `distributeAdena(player, itemCount, target)`.
            crate::game_loop::party::distribute_item(
                world, party_id, caster_oid, item_id, count, corpse,
            );
            continue;
        }
        let looter =
            crate::game_loop::party::spoil_looter(world, caster_oid, item_id, true, corpse);
        grant_sweep(world, looter, item_id, count);
        let looter_name = crate::game_loop::helpers::player_name_or_empty(world, looter);
        let sm = if count > 1 {
            server_packets::system_message_with(
                C1_HAS_OBTAINED_S3_S2_S_BY_USING_SWEEPER,
                &[
                    SmParam::Text(looter_name),
                    SmParam::ItemName(item_id),
                    SmParam::Long(count),
                ],
            )
        } else {
            server_packets::system_message_with(
                C1_HAS_OBTAINED_S2_BY_USING_SWEEPER,
                &[SmParam::Text(looter_name), SmParam::ItemName(item_id)],
            )
        };
        crate::game_loop::party::broadcast_to_party(world, party_id, &sm, Some(looter));
    }
}

/// `looter.addItem(ItemProcessType.SWEEP, …, true)`: the item with the
/// "You have earned" line (`S2 S1(s)` for a stack of more than one), which is
/// what `Player.addItem` sends for the `SWEEP` process.
fn grant_sweep(world: &mut World, looter: i32, item_id: i32, count: i64) {
    use server_packets::SmParam;
    use server_packets::sm_ids;
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, looter) else {
        grant_and_notify(world, looter, &[(item_id, count, 0)]);
        return;
    };
    let sm = if count > 1 {
        server_packets::system_message_with(
            sm_ids::YOU_HAVE_EARNED_S2_S1_S,
            &[SmParam::ItemName(item_id), SmParam::Long(count)],
        )
    } else {
        server_packets::system_message_with(
            sm_ids::YOU_HAVE_EARNED_S1,
            &[SmParam::ItemName(item_id)],
        )
    };
    let src = crate::model::inventory::ItemInstance::detached(0, item_id, count, 0);
    crate::game_loop::character::inventory::give_item_carrying(
        world, client_id, looter, item_id, count, &src, sm,
    );
}

/// `handlers/skill/effects/Sweeper.java`: hand out the spoil loot rolled at
/// death (`Attackable.takeSweep`). The `OpSweeper` cast condition already said
/// why a sweep cannot happen; the effect re-runs the owner and room checks
/// **silently** (`checkSpoilOwner(player, false)`,
/// `checkInventorySlotsAndWeight(…, false, false)`) and distributes the items.
pub(crate) fn apply_sweeper(world: &mut World, caster_oid: i32, target_oid: i32) {
    use crate::model::npc::Npc;

    // `!effector.isPlayer() || !effected.isAttackable()`.
    if !world
        .objects
        .has_component::<crate::model::Player>(&caster_oid)
        || !npc_template(world, target_oid).is_some_and(|t| t.is_attackable_class())
    {
        return;
    }
    // `checkSpoilOwner(player, false)`.
    let spoiler = world
        .objects
        .get_component::<Npc>(&target_oid)
        .map(|n| n.spoiler_object_id)
        .unwrap_or(0);
    if !is_spoil_owner(world, caster_oid, spoiler) {
        return;
    }
    // `checkInventorySlotsAndWeight(spoilLootItems, false, false)` — the loot
    // stays on the corpse when it does not fit.
    let pending: Vec<(i32, i64)> = world
        .objects
        .get_component::<Npc>(&target_oid)
        .and_then(|n| n.sweep_items.clone())
        .unwrap_or_default();
    if !sweep_fits(world, caster_oid, &pending) {
        return;
    }
    // `takeSweep()` — atomically claim the loot (a second sweep gets nothing).
    let Some(items) = world
        .objects
        .get_component_mut::<Npc>(&target_oid)
        .and_then(|n| n.sweep_items.take())
    else {
        return;
    };
    hand_out_sweep(world, caster_oid, target_oid, items, true);
}

/// `handlers/effecthandlers/Sow.java` — the manor sow (skill 2097). The Seed
/// item handler has already flagged the mob (`seed_id`/`seeder_object_id`); on a
/// live `canBeSown` monster the caster sowed and hasn't yet seeded, roll
/// `calcSuccess` and — on success — mark it seeded and stash the crop it yields.
///
/// The seed is spent here, as in Java (`destroyItemByItemId(seedId, 1, …,
/// false)`, silent), before the roll: the item-skill path that cast the sow
/// skill never consumes it, a `SEED` item having no consume skill.
pub(crate) fn apply_sow(world: &mut World, caster_oid: i32, target_oid: i32) {
    use crate::model::Player;
    use crate::model::npc::Npc;
    use server_packets::sm_ids;

    let Some(player_level) = world
        .objects
        .get_component::<Player>(&caster_oid)
        .map(|p| p.level)
    else {
        return;
    };
    if !crate::game_loop::combat::is_npc_oid(target_oid) {
        return;
    }
    let Some((seed_id, seeder, seeded, can_be_sown, target_level, skill_ids)) = world
        .objects
        .get_component::<Npc>(&target_oid)
        .and_then(|npc| {
            let state = (npc.seed_id, npc.seeder_object_id, npc.seeded);
            npc.template(&world.data).map(|t| {
                (
                    state.0,
                    state.1,
                    state.2,
                    t.can_be_sown,
                    t.level,
                    t.skill_list.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
                )
            })
        })
    else {
        return;
    };
    let dead = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| v.dead)
        .unwrap_or(true);
    // Java: dead / !canBeSown / already seeded / not this player's seed → bail.
    if dead || !can_be_sown || seeded || seed_id == 0 || seeder != caster_oid {
        return;
    }
    let Some((crop_id, seed_level, alternative)) = world
        .data
        .manor
        .seed_by_id(seed_id)
        .map(|s| (s.crop_id, s.level, s.alternative))
    else {
        return;
    };
    // Consuming the used seed; without one the sow does nothing.
    let client_id = crate::game_loop::helpers::client_for_player(world, caster_oid).unwrap_or(0);
    if crate::game_loop::character::inventory::count_of(world, caster_oid, seed_id) < 1
        || !crate::game_loop::character::inventory::take_items(
            world, client_id, caster_oid, seed_id, 1,
        )
    {
        return;
    }

    let sown = calc_sow_success(
        seed_level,
        alternative,
        player_level,
        target_level,
        world.roll(99),
    );
    if sown {
        // `player.sendPacket(QuestSound.ITEMSOUND_QUEST_ITEMGET.getPacket())`,
        // which Java fires before flagging the mob. Private to the sower even
        // when partied — only the result message below is broadcast.
        send_to_player(
            world,
            caster_oid,
            server_packets::play_sound(server_packets::quest_sounds::ITEMGET),
        );
        // The crop count: a "strong type" mob (skills 4303..=4310) multiplies it
        // ×2..×9, plus a hi-level-mob bonus, all scaled by `RateDropManor`.
        let mut count: i64 = 1;
        for id in &skill_ids {
            if (4303..=4310).contains(id) {
                count *= (*id - 4301) as i64; // 4303→×2 … 4310→×9
            }
        }
        let diff = target_level - seed_level - 5;
        if diff > 0 {
            count += diff as i64;
        }
        let harvest_count = count * world.cfg.rates.rate_drop_manor as i64;
        if let Some(npc) = world.objects.get_component_mut::<Npc>(&target_oid) {
            npc.seeded = true;
            npc.harvest_item = Some((crop_id, harvest_count));
        }
    }

    // Java builds one `SystemMessage` for either outcome and then routes it:
    // `party.broadcastPacket(sm)` when the sower is grouped, else a plain
    // `player.sendPacket(sm)`. The whole party learns the result, not just the
    // caster — a sown mob is shared loot, so this is information the group
    // needs, not flavour.
    let sm_id = if sown {
        sm_ids::THE_SEED_WAS_SUCCESSFULLY_SOWN
    } else {
        sm_ids::THE_SEED_WAS_NOT_SOWN
    };
    match world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&caster_oid)
        .map(|p| p.0)
    {
        Some(party_id) => {
            let sm = server_packets::system_message_with(sm_id, &[]);
            crate::game_loop::party::broadcast_to_party(world, party_id, &sm, None);
        }
        None => send_sm(world, caster_oid, sm_id),
    }

    // Java sets the mob's AI to IDLE after a sow attempt.
    crate::game_loop::npc::ai::set_active_intention(world, target_oid);
}

/// `Sow.calcSuccess`: a level-scaled chance (base 90 %, or 20 % for the
/// alternative seed), never below 1 % — what Java's "chance can't be less than
/// 1%" means; its `Math.max(basicSuccess, 1)` discards its result, so a large
/// level mismatch there always fails.
pub(crate) fn calc_sow_success(
    seed_level: i32,
    alternative: bool,
    player_level: i32,
    target_level: i32,
    roll: i32,
) -> bool {
    let min = seed_level - 5;
    let max = seed_level + 5;
    let mut basic = if alternative { 20 } else { 90 };
    if target_level < min {
        basic -= 5 * (min - target_level);
    }
    if target_level > max {
        basic -= 5 * (target_level - max);
    }
    let diff = (player_level - target_level).abs();
    if diff > 5 {
        basic -= 5 * (diff - 5);
    }
    roll < basic.max(1)
}

/// `handlers/effecthandlers/Harvesting.java` — the manor harvest (skill 2098):
/// on a dead, seeded corpse the caster sowed, roll `calcSuccess` and hand over
/// the stashed crop (`Attackable.takeHarvest`), telling the rest of the party.
///
/// Java picks its two messages by the *harvester's* stack count and names the
/// harvester in the "S2 S1" one, and gives the party line its count before the
/// item; here both go by the crop and its count, as they mean to.
pub(crate) fn apply_harvesting(world: &mut World, caster_oid: i32, target_oid: i32) {
    use crate::model::Player;
    use crate::model::npc::Npc;
    use server_packets::sm_ids;

    let Some(player_level) = world
        .objects
        .get_component::<Player>(&caster_oid)
        .map(|p| p.level)
    else {
        return;
    };
    if !crate::game_loop::combat::is_npc_oid(target_oid) {
        return;
    }
    let dead = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| v.dead)
        .unwrap_or(false);
    if !dead {
        return;
    }
    let Some((seeder, seeded, target_level)) = world
        .objects
        .get_component::<Npc>(&target_oid)
        .and_then(|npc| {
            let state = (npc.seeder_object_id, npc.seeded);
            npc.template(&world.data)
                .map(|t| (state.0, state.1, t.level))
        })
    else {
        return;
    };
    if caster_oid != seeder {
        send_sm(world, caster_oid, sm_ids::YOU_ARE_NOT_AUTHORIZED_TO_HARVEST);
        return;
    }
    if !seeded {
        send_sm(
            world,
            caster_oid,
            sm_ids::THE_HARVEST_FAILED_BECAUSE_THE_SEED_WAS_NOT_SOWN,
        );
        return;
    }
    if !calc_harvest_success(player_level, target_level, world.roll(99)) {
        send_sm(world, caster_oid, sm_ids::THE_HARVEST_HAS_FAILED);
        return;
    }
    // `takeHarvest()` — read and clear the stashed crop.
    let Some((crop_id, count)) = world
        .objects
        .get_component_mut::<Npc>(&target_oid)
        .and_then(|npc| npc.harvest_item.take())
    else {
        return;
    };
    grant_and_notify(world, caster_oid, &[(crop_id, count, 0)]);
    // `party.broadcastToPartyMembers(player, sm)`: everyone but the harvester.
    let Some(party_id) = world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&caster_oid)
        .map(|p| p.0)
    else {
        return;
    };
    let name = crate::game_loop::helpers::player_name_or_empty(world, caster_oid);
    let sm = if count > 1 {
        server_packets::system_message_with(
            sm_ids::C1_HARVESTED_S3_S2_S,
            &[
                server_packets::SmParam::Text(name),
                server_packets::SmParam::ItemName(crop_id),
                server_packets::SmParam::Long(count),
            ],
        )
    } else {
        server_packets::system_message_with(
            sm_ids::C1_HARVESTED_S2,
            &[
                server_packets::SmParam::Text(name),
                server_packets::SmParam::ItemName(crop_id),
            ],
        )
    };
    crate::game_loop::party::broadcast_to_party(world, party_id, &sm, Some(caster_oid));
}

/// `Harvesting.calcSuccess`: base 100 %, a 5 % penalty per level of gap beyond
/// 5, floored at 1 %.
pub(crate) fn calc_harvest_success(player_level: i32, target_level: i32, roll: i32) -> bool {
    let diff = (player_level - target_level).abs();
    let mut basic = 100;
    if diff > 5 {
        basic -= (diff - 5) * 5;
    }
    if basic < 1 {
        basic = 1;
    }
    roll < basic
}

/// `handlers/effecthandlers/ConsumeBody.java`: decay the swept corpse at once
/// (`Npc.endDecayTask` → `onDecay`). Paired after `Sweeper` on skill 42 so the
/// body vanishes immediately.
///
/// Only a dead NPC that is the caster's **own target** (`effector.getTarget()
/// != effected` bails): Sweeper Festival (444) sweeps every corpse around the
/// caster but consumes only the selected one. A summon's corpse is never
/// consumed — Java's summon clause compares the effector with
/// `effected.asPlayer()`, which is null for a summon. An NPC caster holds no
/// target here (its aggro list is its aim), so the target clause is asked of
/// a player only.
pub(crate) fn apply_consume_body(world: &mut World, caster_oid: i32, target_oid: i32) {
    if !crate::game_loop::combat::is_npc_oid(target_oid)
        || crate::game_loop::servitor::owner_of(world, target_oid).is_some()
    {
        return;
    }
    if world
        .objects
        .has_component::<crate::model::Player>(&caster_oid)
        && crate::game_loop::combat::target::current(world, caster_oid) != Some(target_oid)
    {
        return;
    }
    if world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| !v.dead)
        .unwrap_or(true)
    {
        return;
    }
    // `endDecayTask()` runs `onDecay` now; the corpse's originally-scheduled
    // `NpcDecay` task then becomes a no-op (the entity is already despawned).
    crate::game_loop::npc::handle_npc_decay(world, target_oid);
}
