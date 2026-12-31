use crate::game_loop::helpers::stat_add;
use crate::game_loop::npc::npc_template;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
/// Only a debuff with an `activateRate` can be reflected; the incoming skill's
/// magic flag picks the stat.
pub(super) fn calc_buff_debuff_reflection(
    world: &mut World,
    target_oid: i32,
    skill: &Skill,
) -> bool {
    use data::model::stats::Stat;
    if !skill.is_debuff || skill.activate_rate == -1 {
        return false;
    }
    let stat = if skill.magic_type == 1 {
        Stat::ReflectSkillMagic
    } else {
        Stat::ReflectSkillPhysic
    };
    let chance = stat_add(world, target_oid, stat);
    if chance <= 0.0 {
        return false;
    }
    chance > f64::from(world.roll(100))
}

/// `None` for an npc caster, or a target that is neither attackable nor
/// playable.
pub(super) fn matchup_effects(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> Option<Vec<SkillEffect>> {
    if !world.objects.has_component::<Player>(&caster_oid) {
        return None;
    }
    if world.objects.has_component::<Player>(&target_oid) {
        return Some(skill.pvp_effects.clone());
    }
    let attackable = npc_template(world, target_oid)
        .is_some_and(data::npc_data::NpcTemplate::is_attackable_class);
    attackable.then(|| skill.pve_effects.clone())
}

/// True for a player or what acts for one (summon, decoy, totem, trap,
/// Incarnation). Other NPC casters flag no one and add no `-effectPoint` hate.
pub(crate) fn caster_has_player(world: &World, caster_oid: i32) -> bool {
    if world.objects.has_component::<Player>(&caster_oid)
        || crate::game_loop::servitor::owner_of(world, caster_oid).is_some()
    {
        return true;
    }
    let acts_for_summoner = crate::game_loop::npc::decoy::owner_of(world, caster_oid).is_some()
        || crate::game_loop::skills::trap::is_trap(world, caster_oid)
        || crate::game_loop::npc::doppelganger::is_doppelganger(world, caster_oid)
        || npc_template(world, caster_oid).is_some_and(|t| t.type_name == "EffectPoint");
    acts_for_summoner && {
        let owner = crate::game_loop::combat::pvp::acting_player(world, caster_oid);
        owner != caster_oid && world.objects.has_component::<Player>(&owner)
    }
}

pub(crate) fn apply_cast_consequences(
    world: &mut World,
    player_object_id: i32,
    target_oid: i32,
    skill: &Skill,
) {
    let target_is_player = world.objects.has_component::<Player>(&target_oid);
    let target_is_monster = !target_is_player
        && npc_template(world, target_oid)
            .is_some_and(data::npc_data::NpcTemplate::is_auto_attackable);
    if skill.is_bad() {
        if target_is_player || crate::game_loop::servitor::owner_of(world, target_oid).is_some() {
            crate::game_loop::combat::pvp::update_pvp_status_target(
                world,
                player_object_id,
                target_oid,
            );
            if !skill.has_hate_effect() && target_oid != player_object_id {
                if target_is_player {
                    crate::game_loop::servitor::defend_owner(world, target_oid, player_object_id);
                } else if world
                    .objects
                    .get_component::<data::model::components::summons::ServitorOf>(&target_oid)
                    .is_some_and(|l| l.defending)
                {
                    crate::game_loop::servitor::all_servitors_defend(
                        world,
                        target_oid,
                        player_object_id,
                    );
                } else {
                    crate::game_loop::servitor::avoid_attack(world, target_oid, player_object_id);
                }
            }
        } else if target_is_monster {
            // Added whether or not the effects landed, so a resisted debuff
            // still draws retaliation. A skill with a hate effect (aggro
            // shedding) must not wake the AI, but the `-effectPoint` hate is
            // still added.
            if !skill.has_hate_effect() {
                crate::game_loop::combat::npc_wake_on_attacked(world, target_oid, player_object_id);
                // The attack-by list entry comes first, so the faction call
                // goes out even on a first cast.
                crate::game_loop::npc::ai::faction::faction_call_on_attacked(
                    world,
                    target_oid,
                    player_object_id,
                    true,
                );
            }
            let hate = f64::from(-skill.effect_point);
            if hate != 0.0
                && target_oid != player_object_id
                && !crate::game_loop::skills::trap::is_triggered_trap(world, player_object_id)
                && let Some(aggro) = world
                    .objects
                    .get_component_mut::<data::model::npc::AggroList>(&target_oid)
            {
                aggro.0.entry(player_object_id).or_default().hate += hate;
            }
            crate::game_loop::npc::fake_player::flag_striker(world, player_object_id, target_oid);
        }
    } else if target_oid != player_object_id {
        // Supporting a monster or a flagged or PK player (or their summon)
        // flags the caster.
        let playable_owner = if target_is_player {
            Some(target_oid)
        } else {
            crate::game_loop::servitor::owner_of(world, target_oid)
        };
        let target_is_flagged = playable_owner.is_some_and(|owner| {
            world
                .objects
                .get_component::<data::model::components::combat::PvpState>(&owner)
                .is_some_and(|s| s.flag > 0)
                || world
                    .objects
                    .get_component::<Player>(&owner)
                    .is_some_and(|p| p.reputation < 0)
        });
        // Supporting a fake player flags only while it is flagged or red, and
        // never with `FakePlayerAutoAttackable`.
        let fake_ok = match world
            .objects
            .get_component::<data::model::npc::Npc>(&target_oid)
            .filter(|_| crate::game_loop::npc::fake_player::is_fake(world, target_oid))
        {
            Some(n) => {
                !world.cfg.custom_misc.fake_player_auto_attackable
                    && (n.script_value != 0 || n.reputation < 0)
            }
            None => true,
        };
        let flag_self =
            ((skill.effect_point > 0 && target_is_monster) || target_is_flagged) && fake_ok;
        if flag_self {
            crate::game_loop::combat::pvp::update_pvp_status(world, player_object_id);
        }
    }
}
