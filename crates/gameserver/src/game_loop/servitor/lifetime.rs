use super::LEASH_DISTANCE;
use super::LIFE_TICK_SECS;
use super::sync_pet_row;
use super::sync_summon_row;
use super::unsummon;
use crate::game_loop::character::inventory;
use crate::game_loop::space::position;
use crate::game_loop::{helpers, npc};
use commons::number::ToNumber;
use data::model::components;

use crate::game_loop::time::TICKS_PER_SECOND;

use crate::game_loop::world::World;
use network::server_packets;
pub(crate) fn broadcast_summon_info(world: &mut World, servitor_oid: i32, summoned: bool) {
    use data::model::components::space::RegionCell;
    let world: &World = world;
    let Some(link) = world
        .objects
        .get_component::<components::summons::ServitorOf>(&servitor_oid)
        .copied()
    else {
        return;
    };
    let Some(region) = position::region_cell_of(world, servitor_oid) else {
        return;
    };
    let value = u8::from(!summoned);
    for cs in world.clients.values() {
        let crate::game_loop::session::ClientSession::InGame(session) = cs else {
            continue;
        };
        let viewer = session.player_object_id();
        if viewer == link.owner_object_id {
            continue;
        }
        let Some(vr) = world.objects.get_component::<RegionCell>(&viewer) else {
            continue;
        };
        if data::model::region::regions_adjacent(region, vr.0)
            && !crate::game_loop::space::visibility::hidden_from(world, servitor_oid, viewer)
            && let Some(pkt) = summon_info_packet(world, servitor_oid, viewer, value, summoned)
        {
            cs.send(pkt);
        }
    }
}

pub(crate) fn summon_info_packet(
    world: &World,
    servitor_oid: i32,
    viewer: i32,
    value: u8,
    show_summon_animation: bool,
) -> Option<Vec<u8>> {
    let link = world
        .objects
        .get_component::<components::summons::ServitorOf>(&servitor_oid)
        .copied()?;
    let owner_oid = link.owner_object_id;
    let t = world
        .objects
        .get_component::<data::model::npc::Npc>(&servitor_oid)?
        .template(&world.data)?;
    let pos = world.comp_opt::<components::space::Position>(servitor_oid)?;
    let vitals = world.comp_opt::<components::stats::Vitals>(servitor_oid)?;
    let speeds = world
        .objects
        .get_component::<components::stats::Speeds>(&servitor_oid)?;
    let combat = world
        .objects
        .get_component::<components::stats::CombatStats>(&servitor_oid)?;
    let owner = world
        .objects
        .get_component::<data::model::Player>(&owner_oid);
    let is_pet = world
        .objects
        .has_component::<components::summons::PetOf>(&servitor_oid);
    let (weapon, armor) = if is_pet {
        world
            .objects
            .get_component::<data::model::inventory::PetInventory>(&owner_oid)
            .map_or((0, 0), |inv| {
                use data::model::inventory::PaperdollSlot;
                (
                    inv.0.paperdoll_item_id(PaperdollSlot::RHand),
                    inv.0.paperdoll_item_id(PaperdollSlot::Chest),
                )
            })
    } else {
        (0, 0)
    };
    let clan = owner.filter(|p| p.clan_id != 0).map(|p| {
        let large = if p.hides_clan() {
            0
        } else {
            crate::game_loop::character::player_info::clan_crest_large_id(world, p.clan_id)
        };
        [
            p.visible_clan_id(),
            p.visible_clan_crest_id(),
            large,
            p.visible_ally_id(),
            p.visible_ally_crest_id(),
        ]
    });
    let owner_name = owner.map_or_default(|p| p.name.clone());
    let name = crate::game_loop::servitor::pet::summon_display_name(world, servitor_oid, &t.name);
    let visuals = crate::game_loop::skills::abnormal::visual_effects(world, servitor_oid);
    Some(server_packets::summon_info(
        &server_packets::SummonInfoView {
            object_id: servitor_oid,
            t,
            pos,
            vitals,
            speeds,
            combat,
            owner_name: &owner_name,
            name: &name,
            value,
            show_summon_animation,
            auto_attackable: crate::game_loop::combat::pvp::is_player_auto_attackable(
                world, viewer, owner_oid,
            ),
            relation: crate::game_loop::combat::pvp::full_relation(world, owner_oid, viewer),
            in_combat: crate::game_loop::combat::has_attack_stance(world, servitor_oid),
            in_water: crate::game_loop::space::visibility::in_water_zone(world, servitor_oid),
            transformation_display_id: world
                .objects
                .get_component::<components::summons::SummonTransform>(&servitor_oid)
                .map_or(0, |t| t.display_id),
            pvp_flag: crate::game_loop::combat::pvp::flag_of(world, owner_oid),
            reputation: owner.map_or(0, |p| p.reputation),
            team: owner.map_or(0, |p| p.team),
            clan,
            weapon,
            armor,
            abnormal_visuals: &visuals,
            pet: is_pet,
        },
    ))
}

pub(crate) fn handle_life_tick(world: &mut World, servitor_oid: i32) {
    use network::server_packets::{SmParam, sm_ids};
    let Some(link) = world
        .objects
        .get_component::<components::summons::ServitorOf>(&servitor_oid)
        .copied()
    else {
        return;
    };
    if helpers::is_dead(world, servitor_oid) {
        return;
    }
    let owner = link.owner_object_id;

    if world.tick >= link.expires_at_tick {
        notify_owner(world, owner, sm_ids::YOUR_SERVITOR_PASSED_AWAY, &[]);
        unsummon(world, servitor_oid);
        return;
    }

    let interval =
        super::consume_interval_secs(world, npc::npc_id_of(world, servitor_oid).unwrap_or(0));
    if link.consume_item_id > 0 && world.tick >= link.next_consume_tick {
        use data::model::inventory::Inventory;
        let have = world
            .objects
            .get_component::<Inventory>(&owner)
            .map_or(0, |inv| inv.count_of(link.consume_item_id));
        let taken = have >= link.consume_item_count;
        if taken {
            let changes = world
                .objects
                .get_component_mut::<Inventory>(&owner)
                .map_or_default(|inv| {
                    inv.remove_item(link.consume_item_id, link.consume_item_count)
                });
            inventory::send_inventory_update(world, owner, &changes);
            notify_owner(
                world,
                owner,
                sm_ids::A_SUMMONED_MONSTER_USES_S1,
                &[SmParam::ItemName(link.consume_item_id)],
            );
            if let Some(l) = world
                .objects
                .get_component_mut::<components::summons::ServitorOf>(&servitor_oid)
            {
                l.next_consume_tick = world.tick + interval * TICKS_PER_SECOND;
            }
        } else {
            notify_owner(
                world,
                owner,
                sm_ids::SINCE_YOU_DO_NOT_HAVE_ENOUGH_ITEMS_TO_MAINTAIN_THE_SERVITOR_S_STAY_THE_SERVITOR_HAS_DISAPPEARED,
                &[],
            );
            unsummon(world, servitor_oid);
            return;
        }
    }

    if link.life_time_secs > 0 {
        let counter = super::remaining_life_ms(world, &link) - LIFE_TICK_SECS.to_i32() * 1000;
        helpers::send_to_player(
            world,
            owner,
            server_packets::set_summon_remain_time(
                link.life_time_secs.saturating_mul(1000),
                counter.max(0),
            ),
        );
    }

    // Sets the intention only: the Hold toggle is not touched, so a held
    // servitor trails its owner until Hold is pressed again.
    if crate::game_loop::space::distance::distance_3d(world, servitor_oid, owner)
        .is_some_and(|d| d > LEASH_DISTANCE)
    {
        super::ai::set_follow_intention(world, servitor_oid);
    }

    world.scheduler.schedule(
        world.tick + LIFE_TICK_SECS * TICKS_PER_SECOND,
        crate::game_loop::scheduler::ScheduledTask::ServitorLifeTick { servitor_oid },
    );
}

pub(super) fn notify_owner(
    world: &World,
    owner_oid: i32,
    sm: i16,
    params: &[server_packets::SmParam],
) {
    helpers::send_sm_to_player(world, owner_oid, sm, params);
}

pub(crate) fn on_owner_leave_world(world: &mut World, owner_oid: i32) {
    // Save the summon's state before `unsummon`: nothing is left to read after
    // it.
    sync_pet_row(world, owner_oid);
    super::pet::mark_pet_for_restore(world, owner_oid);
    sync_summon_row(world, owner_oid);
    for summon in super::pet_of(world, owner_oid)
        .into_iter()
        .chain(super::servitors_of(world, owner_oid))
    {
        unsummon(world, summon);
    }
}
