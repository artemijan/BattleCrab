mod buffs;
mod cast;
mod charges;
mod damage;
mod damage_mods;
mod debuffs;
mod dispel;
pub(super) mod fly;
mod hate;
mod learning;
mod npc;
pub(super) mod passives;
mod reuse;
mod souls;
mod suppress;
mod targeting;

use super::*;
use crate::game_loop::combat::death;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::skills::expertise;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::stats::passive_skills;
use commons::system_messages::generated::{
    C1_HAS_RESISTED_S2_CHANCE_WAS_S3, S1_LANDED_ON_C2_CHANCE_WAS_S3,
};

fn spawn_debuff_target(world: &mut World, a_rx: &mut UnboundedReceiver<bytes::Bytes>) -> i32 {
    let npc_oid = NPC_OID + 14;
    spawn_monster(world, npc_oid, 40, 0, 1_000_000);
    drain(a_rx);
    npc_oid
}

pub(super) fn casting_skill_at_another(
    skill_id: i32,
    ctrl: bool,
) -> (World, [UnboundedReceiver<bytes::Bytes>; 2]) {
    let (mut world, rxs) = with_two_casters(cast_test_world().0, 3001, 3002, 100);
    handle_action(&mut world, 1, &action_body(3002, 0));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(skill_id, ctrl));
    (world, rxs)
}

fn lone_caster_and(skill: &Skill) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = cast_test_world();
    world.data.skill_data.insert_for_test(skill.clone());
    with_caster(world, 3001)
}

/// A Mystic, because a magic skill's cast time scales with magic casting speed,
/// which a level-1 Fighter has almost none of.
fn mystic_knowing(oid: i32, skill_id: i32) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let mut chr = dummy_char(oid, "Mystic");
    chr.class_id = 10;
    chr.base_class_id = 10;
    chr.skills = vec![(skill_id, 1, 0)];
    let bundle = Player::from_char(&world.data, &chr);
    let rx = ingame_bundle(&mut world, 1, vec![], bundle);
    world.vitals_mut(oid).cur_mp = 200.0;
    (world, rx)
}

#[track_caller]
pub(super) fn assert_a_nuke_cannot_see(
    world: &mut World,
    a_rx: &mut UnboundedReceiver<bytes::Bytes>,
    target: i32,
) {
    handle_action(world, 1, &action_body(target, 0));
    drain(a_rx);
    handle_request_magic_skill_use(world, 1, &magic_skill_use_body(1177, true));
    assert_eq!(
        sm_id(&a_rx.try_recv().unwrap()),
        server_packets::sm_ids::CANNOT_SEE_TARGET
    );
    assert!(!world.objects.has_component::<Casting>(&3001));
}

pub(super) fn swing_under_way(
    world: &mut World,
    a_rx: &mut UnboundedReceiver<bytes::Bytes>,
    npc_oid: i32,
) -> u64 {
    handle_action(world, 1, &action_body(npc_oid, 0));
    world.force_rolls([0, 99, 10]);
    handle_attack_request(world, 1, &attack_request_body(npc_oid));
    drain(a_rx);
    let swing = world.comp::<model::components::combat::AttackState>(3001);
    swing.attack_end_tick
}

fn synthetic_buff(
    id: i32,
    level: i32,
    abnormal_type: &str,
    abnormal_level: i32,
    magic_type: i32,
) -> Skill {
    use model::skill::effects::SkillEffect;
    use model::stats::{Stat, StatModifierType};
    Skill {
        id,
        level,
        magic_type,
        effect_point: 100,
        abnormal_time: 100,
        abnormal_level,
        abnormal_type: abnormal_type.into(),
        effects: vec![SkillEffect::StatModifier(stat_modifier(
            Stat::PhysicalDefence,
            StatModifierType::Per,
            8.0,
        ))],
        ..Default::default()
    }
}

pub(super) fn arm(world: &mut World, object_id: i32, item_id: i32) {
    let mut inv = world.bag(object_id).clone();
    let oid = inv.add_item(&world.data.item_data, 0x5000_0000 + item_id, item_id, 1);
    inv.equip_item(
        &world.data.item_data,
        oid,
        data::model::inventory::OpenSlots::BEFORE_ENTER_WORLD,
    );
    world.objects.add_components(&object_id, inv);
}
