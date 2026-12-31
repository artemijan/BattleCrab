use crate::game_loop::world::World;
use data::model::components::combat::ChargedShots;
use data::model::npc::Npc;

const SOULSHOT_VISUAL: i32 = 2154;
const SPIRITSHOT_VISUAL: i32 = 2159;
const FAKE_SOULSHOT_VISUAL: i32 = 9193;
const FAKE_SPIRITSHOT_VISUAL: i32 = 9195;

/// A missed chance roll ends the whole call (magic half included), and the
/// counter can drop without the charge changing. Summons use the owner's Beast
/// shots instead ([`crate::game_loop::servitor::recharge_shots`]).
pub(crate) fn recharge_shots(world: &mut World, npc_oid: i32, physical: bool, magic: bool) {
    if world.cfg.custom_misc.fake_player_use_shots
        && crate::game_loop::npc::fake_player::is_fake(world, npc_oid)
    {
        if physical {
            crate::game_loop::items::broadcast_shot_visual(
                world,
                npc_oid,
                &[(FAKE_SOULSHOT_VISUAL, 1)],
            );
            charge(world, npc_oid, true);
        }
        if magic {
            crate::game_loop::items::broadcast_shot_visual(
                world,
                npc_oid,
                &[(FAKE_SPIRITSHOT_VISUAL, 1)],
            );
            charge(world, npc_oid, false);
        }
        return;
    }
    let Some((template_id, soulshots, spiritshots)) = world
        .objects
        .get_component::<Npc>(&npc_oid)
        .map(|n| (n.npc_id, n.soulshot_amount, n.spiritshot_amount))
    else {
        return;
    };
    let Some((soul_chance, spirit_chance)) = world
        .data
        .npc_data
        .get(template_id)
        .map(|t| (t.soul_shot_chance, t.spirit_shot_chance))
    else {
        return;
    };

    if physical && soulshots > 0 {
        if world.roll(100) > soul_chance {
            return;
        }
        if let Some(n) = world.objects.get_component_mut::<Npc>(&npc_oid) {
            n.soulshot_amount -= 1;
        }
        crate::game_loop::items::broadcast_shot_visual(world, npc_oid, &[(SOULSHOT_VISUAL, 1)]);
        charge(world, npc_oid, true);
    }

    if magic && spiritshots > 0 {
        if world.roll(100) > spirit_chance {
            return;
        }
        if let Some(n) = world.objects.get_component_mut::<Npc>(&npc_oid) {
            n.spiritshot_amount -= 1;
        }
        crate::game_loop::items::broadcast_shot_visual(world, npc_oid, &[(SPIRITSHOT_VISUAL, 1)]);
        charge(world, npc_oid, false);
    }
}

pub(crate) fn charge(world: &mut World, npc_oid: i32, physical: bool) {
    if world
        .objects
        .get_component::<ChargedShots>(&npc_oid)
        .is_none()
    {
        world
            .objects
            .add_components(&npc_oid, ChargedShots::default());
    }
    if let Some(c) = world.objects.get_component_mut::<ChargedShots>(&npc_oid) {
        if physical {
            c.soulshot = true;
        } else {
            c.spiritshot = true;
        }
    }
}
