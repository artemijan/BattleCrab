pub(crate) mod ability;
pub(crate) mod abnormal;
pub(crate) mod acquire;
pub(crate) mod added;
pub(crate) mod affect;
pub(crate) mod alter;
pub(crate) mod cast;
pub(crate) mod conditions;
pub(crate) mod cubic;
pub(in crate::game_loop) mod effect_point;
pub(crate) mod effects;
pub(crate) mod enchant;
pub mod expertise;
pub(crate) mod instant;
pub(crate) mod limits;
pub(crate) mod replace;
pub(crate) mod trap;

use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::world::World;
use data::model;
use data::model::components::skills::{SkillBook, SkillEnchants};
use network::client_packets as cp;

pub(crate) fn handle_request_magic_skill_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, object_id)) =
        crate::game_loop::helpers::player_and_fields::<i32>(world, client_id, body)
    else {
        return;
    };
    if object_id != player {
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "skill-list",
            &format!(
                "Player {player} requested RequestMagicSkillList with different object id: {object_id}"
            ),
        );
        return;
    }
    refresh_skill_list(world, object_id);
}

pub(crate) fn remove_player_skill(world: &mut World, object_id: i32, skill_id: i32) {
    if let Some(book) = world
        .objects
        .get_component_mut::<data::model::components::skills::SkillBook>(&object_id)
    {
        book.0.remove(&skill_id);
    }
    effects::handle_buff_expire(world, object_id, skill_id);
    super::stats::passive_skills::refresh_world_gated_passives(world, object_id);
}

pub(crate) fn handle_request_dispel(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let Some(pkt) = cp::combat::RequestDispel::read(ex_body) else {
        return;
    };
    if pkt.skill_id <= 0 || pkt.skill_level <= 0 {
        return;
    }
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // Removal is by skill id, so the unenchanted entry gives the same flags.
    let (can_be_dispelled, is_debuff, is_transform, is_dance, skill_id) =
        match world.data.skill_data.get(pkt.skill_id, pkt.skill_level) {
            Some(skill) => (
                skill.can_be_dispelled,
                skill.is_debuff,
                skill.abnormal_type == "TRANSFORM",
                skill.magic_type == 3, // True for a dance.
                skill.id,
            ),
            None => return,
        };
    if !can_be_dispelled || is_debuff || is_transform {
        return;
    }
    if is_dance && !world.cfg.character.dance_cancel_buff {
        return;
    }
    // A buff a cancel keeps suppressed cannot be dismissed, which would be a
    // way around the cancel.
    let suppressed = world
        .objects
        .get_component::<model::components::skills::SuppressedBuffs>(&pkt.object_id);
    if suppressed.is_some_and(|s| s.holds(skill_id)) {
        return;
    }
    if pkt.object_id == object_id {
        effects::handle_buff_expire(world, object_id, skill_id);
    } else if crate::game_loop::servitor::pet_of(world, object_id) == Some(pkt.object_id)
        || crate::game_loop::servitor::servitors_of(world, object_id).contains(&pkt.object_id)
    {
        effects::handle_buff_expire(world, pkt.object_id, skill_id);
    }
}

pub(crate) fn skill_by_id(world: &World, id: i32, level: i32) -> Option<model::skill::Skill> {
    world.data.skill_data.get(id, level).cloned()
}

pub(crate) fn skill_variant(
    world: &World,
    id: i32,
    level: i32,
    sub_level: i32,
) -> Option<&model::skill::Skill> {
    world.data.skill_data.get_enchanted(id, level, sub_level)
}

pub(crate) fn skill_as_known(
    world: &World,
    id: i32,
    level: i32,
    sub_level: i32,
) -> Option<model::skill::Skill> {
    skill_variant(world, id, level, sub_level)
        .cloned()
        .or_else(|| skill_by_id(world, id, level))
}

pub(crate) fn has_effect(
    world: &World,
    skill_id: i32,
    level: i32,
    pred: impl Fn(&model::skill::effects::SkillEffect) -> bool,
) -> bool {
    let skill = world.data.skill_data.get(skill_id, level);
    skill.is_some_and(|s| s.has_effect(pred))
}

/// The persisted book only: transient option grants are not counted.
pub(crate) fn known_level(world: &World, object_id: i32, skill_id: i32) -> Option<i32> {
    let book = world.comp_opt::<SkillBook>(object_id)?;
    book.0.get(&skill_id).copied()
}

pub(crate) fn known_skills(world: &World, object_id: i32) -> Vec<(i32, i32)> {
    let book = world.comp_opt::<SkillBook>(object_id);
    let mut skills: Vec<_> = book
        .into_iter()
        .flat_map(|b| b.0.iter().map(|(&id, &level)| (id, level)))
        .collect();
    skills.sort_unstable();
    skills
}

pub(crate) fn replaced_skills(world: &World, object_id: i32) -> rustc_hash::FxHashSet<i32> {
    use data::model::components::skills::ReplacedSkills;
    let replaced = world.comp_opt::<ReplacedSkills>(object_id);
    let ids = replaced.into_iter().flat_map(|r| r.replaced.keys());
    ids.copied().collect()
}

pub(crate) fn enchant_sub_level(world: &World, object_id: i32, skill_id: i32) -> i32 {
    let enchants = world.comp_opt::<SkillEnchants>(object_id);
    enchants.map_or(0, |e| e.0.get(&skill_id).copied().unwrap_or(0))
}

pub(crate) fn item_skills(world: &World, item_id: i32) -> Vec<(i32, i32)> {
    let item = world.data.item_data.get(item_id);
    item.map_or(Vec::new(), |t| t.item_skills.clone())
}
