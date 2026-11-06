//! `Creature._chargedShots` and `Creature.rechargeShots` for any creature.
//!
//! Java keeps one shot set on every creature and overrides `rechargeShots`
//! per kind: `Player` charges from its auto-use list, `Summon` from its
//! owner's, `Npc` from its template's shot counts (or for free, for a fake
//! player). A player's bits are [`Player::charged_shots`]; every other
//! creature's are the [`ChargedShots`] component, added on the first charge.
//!
//! Java quirks kept (`Npc.rechargeShots`):
//! - A failed soulshot chance roll returns before the spiritshot half is
//!   looked at, so a physical-and-magic recharge can lose both.
//! - The roll is `Rnd.get(100) > chance`, so a chance of 0 still charges one
//!   time in a hundred.

use crate::model::components::combat::ChargedShots;
use crate::model::{Player, ShotType};
use crate::world::World;

/// `Creature.isChargedShot(type)`.
pub(crate) fn is_charged(world: &World, oid: i32, shot: ShotType) -> bool {
    if let Some(p) = world.objects.get_component::<Player>(&oid) {
        return p.is_charged_shot(shot);
    }
    world
        .objects
        .get_component::<ChargedShots>(&oid)
        .is_some_and(|c| c.0 & shot.mask() != 0)
}

/// `Creature.chargeShot(type)`: true when it was not charged before.
pub(crate) fn charge(world: &mut World, oid: i32, shot: ShotType) -> bool {
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        return p.charge_shot(shot);
    }
    if !world.objects.has_component::<ChargedShots>(&oid) {
        world.objects.add_components(&oid, ChargedShots::default());
    }
    world
        .objects
        .get_component_mut::<ChargedShots>(&oid)
        .is_some_and(|c| {
            let was = c.0 & shot.mask() != 0;
            c.0 |= shot.mask();
            !was
        })
}

/// `Creature.unchargeShot(type)`: true when it was charged.
pub(crate) fn uncharge(world: &mut World, oid: i32, shot: ShotType) -> bool {
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        return p.uncharge_shot(shot);
    }
    world
        .objects
        .get_component_mut::<ChargedShots>(&oid)
        .is_some_and(|c| {
            let was = c.0 & shot.mask() != 0;
            c.0 &= !shot.mask();
            was
        })
}

/// `Creature.unchargeAllShots()`.
pub(crate) fn uncharge_all(world: &mut World, oid: i32) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
        p.charged_shots = 0;
    } else if let Some(c) = world.objects.get_component_mut::<ChargedShots>(&oid) {
        c.0 = 0;
    }
}

/// Either soulshot is charged: the "always try to charge soulshots" guard of
/// `Creature.doAttack` and `PlayerAI`'s queued skill.
pub(crate) fn has_soulshot(world: &World, oid: i32) -> bool {
    is_charged(world, oid, ShotType::Soulshots)
        || is_charged(world, oid, ShotType::BlessedSoulshots)
}

/// `Creature.rechargeShots(physical, magic, fish)`, dispatched the way Java's
/// overrides are: player, summon, then NPC. Anything else (a door, a static
/// object) has Java's empty base method.
pub(crate) fn recharge_shots(world: &mut World, oid: i32, physical: bool, magic: bool, fish: bool) {
    if world.objects.has_component::<Player>(&oid) {
        crate::game_loop::items::recharge_shots(world, oid, physical, magic, fish);
    } else if crate::game_loop::servitor::owner_of(world, oid).is_some() {
        crate::game_loop::servitor::recharge_shots(world, oid, physical, magic);
    } else if world.objects.has_component::<crate::model::npc::Npc>(&oid) {
        npc_recharge_shots(world, oid, physical, magic);
    }
}

/// How many shots a spawned NPC still carries — Java's `_soulshotamount` and
/// `_spiritshotamount`, set from the template by `Npc.onSpawn`. Every spawn
/// is a fresh object here, so the first recharge seeds it instead.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub(crate) struct NpcShotsLeft {
    soul: i32,
    spirit: i32,
}

/// `Npc.rechargeShots`.
fn npc_recharge_shots(world: &mut World, oid: i32, physical: bool, magic: bool) {
    if crate::game_loop::npc::fake_player::recharge_shots(world, oid, physical, magic) {
        return;
    }
    let Some((soul, spirit, soul_chance, spirit_chance)) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&oid)
        .and_then(|n| world.data.npc_data.get(n.npc_id))
        .map(|t| {
            (
                t.soul_shot,
                t.spirit_shot,
                t.soul_shot_chance,
                t.spirit_shot_chance,
            )
        })
    else {
        return;
    };
    if !world.objects.has_component::<NpcShotsLeft>(&oid) {
        world
            .objects
            .add_components(&oid, NpcShotsLeft { soul, spirit });
    }
    let left = |world: &World| {
        world
            .objects
            .get_component::<NpcShotsLeft>(&oid)
            .copied()
            .unwrap_or(NpcShotsLeft { soul: 0, spirit: 0 })
    };
    if physical && left(world).soul > 0 {
        if world.roll(100) > soul_chance {
            return;
        }
        if let Some(l) = world.objects.get_component_mut::<NpcShotsLeft>(&oid) {
            l.soul -= 1;
        }
        broadcast_npc_shot(world, oid, 2154);
        charge(world, oid, ShotType::Soulshots);
    }
    if magic && left(world).spirit > 0 {
        if world.roll(100) > spirit_chance {
            return;
        }
        if let Some(l) = world.objects.get_component_mut::<NpcShotsLeft>(&oid) {
            l.spirit -= 1;
        }
        broadcast_npc_shot(world, oid, 2159);
        charge(world, oid, ShotType::Spiritshots);
    }
}

/// `broadcastPacket(new MagicSkillUse(this, this, skillId, 1, 0, 0))`.
pub(crate) fn broadcast_npc_shot(world: &mut World, oid: i32, skill_id: i32) {
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, oid) else {
        return;
    };
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, oid) else {
        return;
    };
    let instance = crate::game_loop::helpers::instance_of(world, oid);
    let me = (oid, pos.x, pos.y, pos.z);
    crate::game_loop::net::broadcast::broadcast_near_region_in(
        world,
        region,
        instance,
        &crate::network::server_packets::magic_skill_use_raw(me, me, skill_id, 1, 0),
    );
}

/// `Skill.activateSkill`'s shot spend, once every target and the self
/// effects have landed: the blessed spiritshot if charged, else the plain
/// one, for a magic skill; otherwise the same for soulshots on a skill that
/// uses them. (Java also skips a cubic caster, which never comes here.)
pub(crate) fn uncharge_skill_shots(
    world: &mut World,
    caster: i32,
    skill: &crate::model::skill::Skill,
) {
    if skill.use_spirit_shot() {
        uncharge_spirit(world, caster);
    } else if skill.use_soul_shot() {
        uncharge_soul(world, caster);
    }
}

/// `SkillChannelizer`'s per-tick spend: like [`uncharge_skill_shots`], but a
/// skill that is not magic spends a soulshot whether it uses one or not.
pub(crate) fn uncharge_channeling_shots(
    world: &mut World,
    caster: i32,
    skill: &crate::model::skill::Skill,
) {
    if skill.use_spirit_shot() {
        uncharge_spirit(world, caster);
    } else {
        uncharge_soul(world, caster);
    }
}

fn uncharge_spirit(world: &mut World, caster: i32) {
    let shot = if is_charged(world, caster, ShotType::BlessedSpiritshots) {
        ShotType::BlessedSpiritshots
    } else {
        ShotType::Spiritshots
    };
    uncharge(world, caster, shot);
}

fn uncharge_soul(world: &mut World, caster: i32) {
    let shot = if is_charged(world, caster, ShotType::BlessedSoulshots) {
        ShotType::BlessedSoulshots
    } else {
        ShotType::Soulshots
    };
    uncharge(world, caster, shot);
}

/// `Attack._soulshotVisualSubstitute`: a player's active ruby's item id, else
/// the active sapphire's, else 0.
pub(crate) fn soulshot_visual(world: &World, oid: i32) -> i32 {
    crate::game_loop::items::active_ruby(world, oid)
        .or_else(|| crate::game_loop::items::active_sapphire(world, oid))
        .map_or(0, |j| j.item_id)
}
