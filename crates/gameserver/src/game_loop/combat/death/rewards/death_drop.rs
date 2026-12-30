//! `Player.onDieDropItem`: part of a dead player's inventory scattered on the
//! ground (karma and player rates).

use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers::client_for_player;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::item_data::ADENA_ID;
use data::model::Player;
use network::server_packets::SmParam;
use network::server_packets::sm_ids::YOU_HAVE_DROPPED_S1;

/// `Player.onDieDropItem` — scatter part of the victim's inventory.
///
/// Two rate sets, per Java:
/// * a victim who is a PK past `MinimumPKRequiredToDrop` rolls the **karma**
///   rates whoever killed him — a player, a monster or a guard;
/// * anyone else above level 4 killed by an **NPC** uses the (much gentler)
///   player rates, which is why an ordinary death to a mob can still cost an
///   item. A clean victim killed by a player drops nothing.
///
/// Nothing drops inside a PVP zone when a player did the killing (arena deaths
/// are free, and so are deaths in a running siege's zone), and GMs are exempt.
///
/// Each dropped item lands near the corpse (`Player.dropItem`: ±25, z+20)
/// and is reported with `YOU_HAVE_DROPPED_S1`.
///
/// Items the datapack marks `is_dropable="false"` and time-limited items are
/// skipped, per Java's filter.
///
/// Java's per-item filter is ported in full: `isShadowItem() ||
/// isTimeLimitedItem() || !isDropable() || ADENA || TYPE2_QUEST`. The
/// shadow-item leg reads the **instance's** mana, not the template's
/// `duration`, because two copies of one item id can differ.
///
/// Not modelled: the active pet's control item — Java compares
/// `_pet.getControlObjectId()` (an *object* id) against `itemDrop.getId()` (an
/// *item* id), a comparison that cannot match, so porting it would add a
/// branch that never fires; revisit only if a capture ever shows a summoned
/// pet's collar surviving a karma drop through some other guard. Nor
/// the `KarmaListNonDroppableItems`/`..._PET_ITEMS` whitelists (neither is
/// populated on this dist). The clan-war exemption — a clean victim killed by
/// a war enemy drops nothing — is the first gate below.
pub(crate) fn on_die_drop_item(world: &mut World, victim_oid: i32, killer_oid: i32) {
    use data::item_data;

    // `onDieDropItem`'s first gate: a clean (reputation >= 0) victim whose
    // clan is at war with the killer's drops nothing — war deaths are free.
    {
        let pk = crate::game_loop::combat::pvp::acting_player(world, killer_oid);
        let vc = world
            .objects
            .get_component::<Player>(&victim_oid)
            .map(|p| (p.reputation, p.clan_id));
        let kc = clan_of_or_zero(world, pk);
        if let Some((rep, victim_clan)) = vc
            && rep >= 0
            && crate::game_loop::clans::at_war_between(world, kc, victim_clan)
        {
            return;
        }
    }
    // `pk = killer.asPlayer()`: the player behind the killer, a summon's
    // owner included.
    let pk_oid = crate::game_loop::combat::pvp::acting_player(world, killer_oid);
    let killer_is_player = world.objects.has_component::<Player>(&pk_oid);
    // `!isInsideZone(ZoneId.PVP) || (pk == null)`: arena deaths cost nothing
    // when another player did it. A `SiegeZone` raises `ZoneId.PVP` for as
    // long as its siege runs, so a siege death is free in the same way.
    if killer_is_player
        && (crate::game_loop::space::zones::has_zone_flag(
            world,
            victim_oid,
            data::zone_data::ZoneKind::Pvp,
        ) || crate::game_loop::combat::pvp::active_siege_residence(world, victim_oid).is_some())
    {
        return;
    }
    let Some(victim) = world.objects.get_component::<Player>(&victim_oid) else {
        return;
    };
    // `!isGM() || Config.KARMA_DROP_GM` — a GM's corpse drops only when the
    // config says it may. False on this dist, so a GM never drops.
    if victim.is_gm(&world.data) && !world.cfg.pvp.karma_drop_gm {
        return;
    }
    let (reputation, pk_kills, level) = (victim.reputation, victim.pk_kills, victim.level);

    let r = &world.cfg.rates;
    // `(getReputation() < 0) && (_pkKills >= pkLimit)` comes first and does
    // not look at the killer: a repeat PK killed by a monster or a guard
    // rolls the karma drop too.
    let (rate, item_pct, equip_pct, weapon_pct, limit) =
        if reputation < 0 && pk_kills >= r.karma_pk_limit {
            (
                r.karma_rate_drop,
                r.karma_rate_drop_item,
                r.karma_rate_drop_equip,
                r.karma_rate_drop_equip_weapon,
                r.karma_drop_limit,
            )
        } else if crate::game_loop::combat::is_npc_oid(killer_oid)
            && crate::game_loop::servitor::owner_of(world, killer_oid).is_none()
            && level > 4
        {
            // `killer.isNpc() && (getLevel() > 4)` — a summon is a playable, not
            // an NPC, and a clean victim it kills drops nothing.
            (
                r.player_rate_drop,
                r.player_rate_drop_item,
                r.player_rate_drop_equip,
                r.player_rate_drop_equip_weapon,
                r.player_drop_limit,
            )
        } else {
            return;
        };

    if rate <= 0 || world.roll(100) >= rate {
        return;
    }

    // Snapshot first: dropping mutates the inventory underneath us. `mana_left`
    // rides along because `isShadowItem()` is a property of the **instance**
    // (Java `Item._mana >= 0`), not of the template — two copies of the same
    // item id can differ.
    let candidates: Vec<(i32, i32, i64, i32, i32)> = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&victim_oid)
        .map(|inv| {
            inv.items()
                .iter()
                .map(|i| {
                    (
                        i.object_id,
                        i.item_id,
                        i.count,
                        i.enchant_level,
                        i.mana_left,
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    if maybe_position(world, victim_oid).is_none() {
        return;
    }

    let mut dropped = 0;
    let mut dropped_equipped = false;
    for (obj_id, item_id, count, enchant, mana_left) in candidates {
        let Some(t) = world.data.item_data.get(item_id) else {
            continue;
        };
        // Java's filter, in full: `isShadowItem() || isTimeLimitedItem() ||
        // !isDropable() || ADENA || TYPE2_QUEST || the active pet's control
        // item || either `PVP.ini` list`. The pet-control leg is **dead in
        // Java**: it compares `_pet.getControlObjectId()` — an id from the
        // world pool, which starts at 0x10000000 — against `itemDrop.getId()`,
        // a template id no higher than five digits, so the two can never be
        // equal. A summoned pet's collar is kept off the ground by
        // `ListOfPetItems` instead, which is what actually contains 2375. The shadow-item leg is the
        // *instance's* mana (`_mana >= 0`), which is why `mana_left` is carried
        // through the snapshot rather than read off the template — 295 shadow
        // items are reachable on this chronicle, and without this a Shadow
        // weapon scattered on a karma death.
        // `Item.isDropable()` is the instance's rule too: an augmented item
        // (`AltAllowAugmentTrade`) or one with a visual id never scatters.
        let dropable = world
            .objects
            .get_component::<data::model::inventory::Inventory>(&victim_oid)
            .and_then(|inv| inv.by_object_id(obj_id))
            .is_some_and(|it| {
                crate::game_loop::items::item_lock::is_dropable(world, victim_oid, it, t)
            });
        if item_id == ADENA_ID
            || t.is_quest_item
            || t.type2 == item_data::TYPE2_QUEST
            || !dropable
            || t.is_time_limited()
            || crate::game_loop::items::item_mana::is_shadow_item(mana_left)
            // `PVP.ini`'s two lists (`KARMA_LIST_NONDROPPABLE_ITEMS` and its
            // pet twin): 30 ids a PK never scatters — adena, the hero
            // weapons and circlet, the newbie gear — plus 12 pet items.
            // Java binary-searches both; the lists are sorted at load, so
            // `binary_search` here is the same operation.
            || world
                .cfg
                .rates
                .karma_nondroppable_items
                .binary_search(&item_id)
                .is_ok()
            || world
                .cfg
                .rates
                .karma_nondroppable_pet_items
                .binary_search(&item_id)
                .is_ok()
        {
            continue;
        }
        let equipped = world
            .objects
            .get_component::<data::model::inventory::Inventory>(&victim_oid)
            .is_some_and(|inv| inv.paperdoll_slot_of(obj_id).is_some());
        let chance = if equipped {
            if t.type2 == item_data::TYPE2_WEAPON {
                weapon_pct
            } else {
                equip_pct
            }
        } else {
            item_pct
        };
        if chance <= 0 || world.roll(100) >= chance {
            continue;
        }
        // Equipped items come off first (`unEquipItemInSlot`).
        if equipped
            && let Some(inv) = world
                .objects
                .get_component_mut::<data::model::inventory::Inventory>(&victim_oid)
        {
            inv.unequip_item(obj_id);
            dropped_equipped = true;
        }
        // Java's unequip listener drops the augment bonuses. It has to run here,
        // while the instance is still in the bag: once the removal below takes
        // it out there is nothing left to read its option ids from, and the
        // wearer would keep an augmented weapon's stats and granted skills
        // after scattering it on the ground.
        if equipped {
            crate::game_loop::stats::options::remove_item_options(world, victim_oid, obj_id);
            crate::game_loop::items::enchant_options::clear(world, victim_oid, obj_id);
        }
        let src = world
            .objects
            .get_component::<data::model::inventory::Inventory>(&victim_oid)
            .and_then(|inv| inv.by_object_id(obj_id).copied());
        if let Some(inv) = world
            .objects
            .get_component_mut::<data::model::inventory::Inventory>(&victim_oid)
        {
            // This instance: another copy of the item may be enchanted or shadow.
            inv.remove_by_object_id(obj_id, count);
        }
        // `dropItem(ItemProcessType.DEATH, itemDrop, killer, true)`: scattered
        // around the corpse, and the victim is told what went.
        let _ = crate::game_loop::items::ground_items::drop_item_from_player(
            world,
            victim_oid,
            item_id,
            count,
            enchant,
            crate::game_loop::items::ground_items::DropSource::Player,
            src,
        );
        crate::game_loop::helpers::send_sm_to_player(
            world,
            victim_oid,
            YOU_HAVE_DROPPED_S1,
            &[SmParam::ItemName(item_id)],
        );
        dropped += 1;
        // `if (++dropCount >= dropLimit) break;` — tested after the drop, so
        // a limit of 0 still lets one item go.
        if dropped >= limit {
            break;
        }
    }
    if dropped > 0
        && let Some(client_id) = client_for_player(world, victim_oid)
    {
        crate::game_loop::character::inventory::send_inventory_item_list(world, victim_oid);
        // Anything that came off the paperdoll needs the client's own equip
        // snapshot resent, or the corpse keeps rendering gear it just scattered
        // on the ground (`ExUserInfoEquipSlot`, not `ItemList`, drives it).
        if dropped_equipped {
            crate::game_loop::items::refresh_equip_state(world, client_id, victim_oid);
            // Gear leaving the paperdoll can flip the grade penalty, the weight
            // penalty and any armor-conditioned passive — Java fires these off
            // the same unequip listener.
            crate::game_loop::items::refresh_after_paperdoll_change(world, victim_oid);
        }
    }
}
