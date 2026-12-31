use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers::client_for_player;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::item_data::ADENA_ID;
use data::model::Player;
use network::server_packets::SmParam;
use network::server_packets::sm_ids::YOU_HAVE_DROPPED_S1;

/// A PK past `MinimumPKRequiredToDrop` rolls the karma rates whoever killed
/// him; anyone else above level 4 killed by an NPC rolls the player rates. No
/// drop for a clan-war death, a player kill in a PVP or siege zone, or a GM.
pub(crate) fn on_die_drop_item(world: &mut World, victim_oid: i32, killer_oid: i32) {
    use data::item_data;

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
    let pk_oid = crate::game_loop::combat::pvp::acting_player(world, killer_oid);
    let killer_is_player = world.objects.has_component::<Player>(&pk_oid);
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
    if victim.is_gm(&world.data) && !world.cfg.pvp.karma_drop_gm {
        return;
    }
    let (reputation, pk_kills, level) = (victim.reputation, victim.pk_kills, victim.level);

    let r = &world.cfg.rates;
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

    let candidates = world.comp_or(
        victim_oid,
        Vec::new(),
        |inv: &data::model::inventory::Inventory| inv.items().to_vec(),
    );
    if maybe_position(world, victim_oid).is_none() {
        return;
    }

    let mut dropped = 0;
    let mut dropped_equipped = false;
    for item in candidates {
        let (obj_id, item_id, count) = (item.object_id, item.item_id, item.count);
        let (enchant, mana_left) = (item.enchant_level, item.mana_left);
        let Some(t) = world.data.item_data.get(item_id) else {
            continue;
        };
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
        if equipped
            && let Some(inv) = world
                .objects
                .get_component_mut::<data::model::inventory::Inventory>(&victim_oid)
        {
            inv.unequip_item(obj_id);
            dropped_equipped = true;
        }
        // The augment bonuses must be removed while the instance is still in
        // the bag, or the wearer keeps its stats and skills.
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
            // Removed by object id: another copy of the item may be enchanted
            // or shadow.
            inv.remove_by_object_id(obj_id, count);
        }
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
        // Tested after the drop, so a limit of 0 still drops one item.
        if dropped >= limit {
            break;
        }
    }
    if dropped > 0
        && let Some(client_id) = client_for_player(world, victim_oid)
    {
        crate::game_loop::character::inventory::send_inventory_item_list(world, victim_oid);
        if dropped_equipped {
            crate::game_loop::items::refresh_equip_state(world, client_id, victim_oid);
            crate::game_loop::items::refresh_after_paperdoll_change(world, victim_oid);
        }
    }
}
