use super::effects;
use crate::game_loop::helpers;
use crate::game_loop::npc::is_chest;
use crate::game_loop::world::World;
use data::model::components::stats::Vitals;
use data::model::formulas;
use data::model::skill::Skill;
use network::server_packets;

use network::server_packets::sm_ids;

pub(in crate::game_loop::skills) mod dispel;
pub(crate) mod heal;
pub(crate) mod magic;
pub(in crate::game_loop::skills) mod physical;

#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag per shot kind, as Java's formulas take them, and whether a crit may happen"
)]
pub(super) struct CastCtx {
    pub caster_oid: i32,
    pub target_oid: i32,
    pub can_crit: bool,
    pub ss: bool,
    pub sps: bool,
    pub bss: bool,
    pub shots_bonus: f64,
    pub heal_caster: formulas::heal::HealCaster,
}

impl CastCtx {
    pub(super) fn roll_mcrit(&self, world: &mut World, skill: &Skill) -> bool {
        if !self.can_crit {
            return false;
        }
        if skill.magic_type == 1 {
            effects::rolls::roll_magic_crit(world, self.caster_oid, self.target_oid, skill)
        } else {
            effects::roll_physical_skill_crit(world, self.caster_oid, skill.magic_critical_rate)
        }
    }
}

pub(super) fn open_door(
    world: &mut World,
    ctx: &CastCtx,
    _skill: &Skill,
    chance: i32,
    is_item: bool,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    let Some(door_id) = world
        .objects
        .get_component::<data::model::door::Door>(&target_oid)
        .map(|d| d.door_id)
    else {
        return;
    };
    if crate::game_loop::helpers::instance_of(world, caster_oid)
        != crate::game_loop::helpers::instance_of(world, target_oid)
    {
        return;
    }
    let openable_by_skill = world
        .data
        .door_data
        .get(door_id)
        .is_some_and(|t| t.open_method == data::door_data::DoorOpenMethod::BySkill);
    let of_fort = crate::game_loop::space::position::maybe_position(world, target_oid)
        .is_some_and(|p| world.data.zone_data.siege_fort_at(p.x, p.y, p.z).is_some());
    if of_fort || (!openable_by_skill && !is_item) {
        effects::send_sm(world, caster_oid, sm_ids::THIS_DOOR_CANNOT_BE_UNLOCKED);
        return;
    }
    let already_open = crate::game_loop::npc::doors::door_open_state(world, target_oid, door_id);
    if world.roll(100) < chance && !already_open {
        crate::game_loop::npc::doors::open_door(world, target_oid);
    } else {
        effects::send_sm(
            world,
            caster_oid,
            sm_ids::YOU_HAVE_FAILED_TO_UNLOCK_THE_DOOR,
        );
    }
}

pub(super) fn open_chest(world: &mut World, ctx: &CastCtx) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    let dead = helpers::is_dead(world, target_oid);
    if !is_chest(world, target_oid)
        || dead
        || crate::game_loop::helpers::instance_of(world, caster_oid)
            != crate::game_loop::helpers::instance_of(world, target_oid)
    {
        return;
    }
    let player_level = effects::creature_level(world, caster_oid);
    let chest_level = effects::creature_level(world, target_oid);
    let band = if player_level <= 77 { 6 } else { 5 };
    if (chest_level - player_level).abs() <= band {
        effects::broadcast_social_action(world, caster_oid, 3);
        if let Some(n) = world
            .objects
            .get_component_mut::<data::model::npc::Npc>(&target_oid)
        {
            n.special_drop = true;
            n.must_reward_exp_sp = false;
        }
        let max_hp = world
            .objects
            .get_component::<Vitals>(&target_oid)
            .map_or(0.0, |v| f64::from(v.max_hp));
        crate::game_loop::combat::apply_physical_damage(
            world,
            caster_oid,
            target_oid,
            max_hp,
            crate::game_loop::combat::DamageHit {
                overload: true,
                ..crate::game_loop::combat::DamageHit::SKILL
            },
        );
    } else {
        effects::broadcast_social_action(world, caster_oid, 13);
        crate::game_loop::npc::minions::add_hate(world, target_oid, caster_oid, 1.0);
    }
}

pub(super) fn unsummon(world: &mut World, ctx: &CastCtx, skill: &Skill, chance: i32) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    // A negative chance always lands.
    if chance >= 0 {
        let target_level = effects::creature_level(world, target_oid);
        if skill.magic_level > 0 && (target_level - 9) > skill.magic_level {
            return;
        }
        let rate = f64::from(chance)
            * effects::attribute_mod(world, caster_oid, target_oid, skill)
            * effects::calc_general_trait_bonus(
                world,
                caster_oid,
                target_oid,
                skill.trait_type,
                false,
            );
        if rate < 100.0 && rate <= f64::from(world.roll(100)) {
            return;
        }
    }
    // A pet is a summon but not a servitor, so Erase does nothing to it.
    let Some(owner) = crate::game_loop::servitor::owner_of(world, target_oid) else {
        return;
    };
    if crate::game_loop::servitor::pet_of(world, owner) == Some(target_oid) {
        return;
    }
    crate::game_loop::servitor::unsummon(world, target_oid);
    helpers::send_sm_bare_to_player(
        world,
        owner,
        server_packets::sm_ids::YOUR_SERVITOR_HAS_VANISHED_YOU_LL_NEED_TO_SUMMON_A_NEW_ONE,
    );
}
