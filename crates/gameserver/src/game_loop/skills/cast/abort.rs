use super::stop_casting;
use crate::game_loop::helpers::send_sm_bare_to_player;
use crate::game_loop::helpers::send_to_player;
use crate::game_loop::net::broadcast;
use crate::game_loop::world::World;
use data::model::components::combat::Casting;
use network::server_packets;
pub(crate) fn set_cast_item_potion(world: &mut World, object_id: i32) {
    world.comp_edit(object_id, |cast: &mut Casting| cast.0.item_potion = true);
}

pub(crate) fn set_cast_trigger_item(world: &mut World, object_id: i32, item_object_id: i32) {
    world.comp_edit(object_id, |cast: &mut Casting| {
        cast.0.trigger_item_object_id = item_object_id;
    });
}

/// Only casts not yet launched can be aborted; the scheduled phase tasks go
/// stale by the seq mismatch.
pub(crate) fn abort_cast(world: &mut World, object_id: i32) {
    let abortable = world
        .objects
        .get_component::<Casting>(&object_id)
        .is_some_and(|c| !c.0.launched);
    if !abortable {
        return;
    }
    emit_cast_abort(world, object_id);
}

/// `MagicSkillCanceled` must include the caster: it is the only packet that
/// stops the cast animation client-side.
fn emit_cast_abort(world: &mut World, object_id: i32) {
    broadcast::broadcast_including_self(
        world,
        object_id,
        &server_packets::magic_skill_canceld(object_id),
    );
    send_to_player(world, object_id, server_packets::action_failed());
    stop_casting(world, object_id);
}

/// No gate at all: a cast already launched is killed too, so a stun in the
/// launched window still stops the skill.
pub(crate) fn abort_all_skill_casters(world: &mut World, object_id: i32) {
    if !world.objects.has_component::<Casting>(&object_id) {
        return;
    }
    emit_cast_abort(world, object_id);
}

/// Aborts only while the caster has nothing selected, launched or not: used by
/// teleports, which fire from the finish phase.
pub(crate) fn abort_cast_when_untargeted(world: &mut World, object_id: i32) {
    if !world.objects.has_component::<Casting>(&object_id) {
        return;
    }
    if crate::game_loop::combat::target::current(world, object_id).is_some() {
        return;
    }
    emit_cast_abort(world, object_id);
}

/// Applies only while the caster has nothing selected, so a caster with the
/// object itself selected keeps casting.
pub(crate) fn abort_cast_aimed_at(world: &mut World, caster_oid: i32, object_id: i32) {
    if world
        .objects
        .get_component::<Casting>(&caster_oid)
        .is_some_and(|c| c.0.target_object_id == object_id)
    {
        abort_cast_when_untargeted(world, caster_oid);
    }
}

/// Only a magic skill is broken by damage.
pub(crate) fn break_cast(world: &mut World, object_id: i32) {
    let breakable = world
        .objects
        .get_component::<Casting>(&object_id)
        .filter(|c| !c.0.launched)
        .and_then(|c| crate::game_loop::skills::skill_by_id(world, c.0.skill_id, c.0.skill_level))
        .is_some_and(|s| s.magic_type == 1);
    if !breakable {
        return;
    }
    abort_cast(world, object_id);
    send_sm_bare_to_player(
        world,
        object_id,
        server_packets::sm_ids::YOUR_CASTING_HAS_BEEN_INTERRUPTED,
    );
}

/// The learned level wins over a transient grant of the same id.
pub(crate) fn known_skill_level(world: &World, object_id: i32, skill_id: i32) -> Option<i32> {
    if let Some(level) = world
        .objects
        .get_component::<data::model::components::skills::SkillBook>(&object_id)
        .and_then(|book| book.0.get(&skill_id).copied())
    {
        return Some(level);
    }
    world
        .objects
        .get_component::<data::model::components::skills::OptionSkills>(&object_id)
        .and_then(|opts| opts.0.get(&skill_id).copied())
}
