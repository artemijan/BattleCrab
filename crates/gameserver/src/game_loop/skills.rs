//! Skills: the casting pipeline (`cast`), effect application (`effects`,
//! `instant`), conditions and affect scopes, abnormal states, skill learning
//! (`acquire`, `ability`), enchanting, and the skill-driven summons (cubics,
//! traps, effect points).
//!
//! Engine code: uses the rest of `game_loop` and the lower crates; never
//! names `crate::scripts`.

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

/// `RequestMagicSkillList` (0x38) — the client asking for its own skill list
/// again, which it does whenever the skills window is reopened.
///
/// Java verifies the packet's object id against the sender's and **logs and
/// drops** a mismatch rather than serving another player's book; that check is
/// the whole reason the packet carries an id it could have derived.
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

/// Java `Player.removeSkill(id)` — take the skill out of the book **and** stop
/// what it landed (`Creature.removeSkill` → `EffectList.stopSkillEffects`).
///
/// Dropping the `SkillBook` entry on its own is not enough: a passive skill's
/// stat effects live on as a hidden `passive` buff, and
/// [`super::stats::passive_skills::recompute_conditioned_passives`] deliberately only
/// manages passive buffs whose skill is *still in the book* (clan skills and
/// the expertise penalties are passive buffs with no book entry and must not be
/// swept), so a skill that has just left it is invisible to that diff and its
/// modifiers would stay applied for the rest of the session.
pub(crate) fn remove_player_skill(world: &mut World, object_id: i32, skill_id: i32) {
    if let Some(book) = world
        .objects
        .get_component_mut::<data::model::components::skills::SkillBook>(&object_id)
    {
        book.0.remove(&skill_id);
    }
    // A no-op when the skill landed nothing (an active skill, or a passive with
    // no stat effects); otherwise it unmerges the modifiers, recomputes the max
    // vitals and rebroadcasts, exactly as a dispel of the same buff would.
    effects::handle_buff_expire(world, object_id, skill_id);
    // `Creature.removeSkill` → `recalculateStats`, whether or not the skill
    // landed anything: a passive whose `OpCheckSkillList` named it goes off.
    super::stats::passive_skills::refresh_world_gated_passives(world, object_id);
}

/// Port of `clientpackets/RequestDispel.runImpl` — the client's alt+click
/// buff-cancel on a buff icon (ex-opcode `0xD0:0x0048`). Strips one buff off the
/// player (forced removal, reverting its stats and refreshing the icons), gated
/// exactly as Java gates it.
pub(crate) fn handle_request_dispel(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let Some(pkt) = cp::combat::RequestDispel::read(ex_body) else {
        return;
    };
    // Java: `(_skillId <= 0) || (_skillLevel <= 0)` → return.
    if pkt.skill_id <= 0 || pkt.skill_level <= 0 {
        return;
    }
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // Java looks up `(skillId, skillLevel, skillSubLevel)`. Only the flags below
    // are read and the removal is by skill id, so the plain `(id, level)` entry
    // gives the same answer as the enchanted one.
    let (can_be_dispelled, is_debuff, is_transform, is_dance, skill_id) =
        match world.data.skill_data.get(pkt.skill_id, pkt.skill_level) {
            Some(skill) => (
                skill.can_be_dispelled,
                skill.is_debuff,
                skill.abnormal_type == "TRANSFORM",
                skill.magic_type == 3, // Java `Skill.isDance()`
                skill.id,
            ),
            None => return,
        };
    // Java: `!skill.canBeDispelled() || skill.isDebuff()` → return, then the
    // TRANSFORM abnormal-type guard, then the dance gate under `DanceCancelBuff`.
    if !can_be_dispelled || is_debuff || is_transform {
        return;
    }
    if is_dance && !world.cfg.character.dance_cancel_buff {
        return;
    }
    // Not Java: dismissing a buff a cancel keeps off would be a way around it.
    let suppressed = world
        .objects
        .get_component::<model::components::skills::SuppressedBuffs>(&pkt.object_id);
    if suppressed.is_some_and(|s| s.holds(skill_id)) {
        return;
    }
    // Java: `player.getObjectId() == _objectId` → `stopSkillEffects(REMOVED, id)`.
    // `handle_buff_expire` is the forced-removal path (reverts stats, rebroadcasts
    // UserInfo + AbnormalStatusUpdate) — same end state as `stopSkillEffects`.
    if pkt.object_id == object_id {
        effects::handle_buff_expire(world, object_id, skill_id);
    } else if crate::game_loop::servitor::pet_of(world, object_id) == Some(pkt.object_id)
        || crate::game_loop::servitor::servitors_of(world, object_id).contains(&pkt.object_id)
    {
        // Java's else branch: the alt-clicked object is the player's pet
        // (`getPet()`) or servitor (`getServitor(_objectId)`) — strip it there.
        effects::handle_buff_expire(world, pkt.object_id, skill_id);
    }
}

/// Java `SkillData.getSkill(id, level)` — a datapack skill, **cloned**.
///
/// The clone is not incidental. Every `apply_*` in the skill pipeline wants
/// `&mut World`, so a borrow of `world.data.skill_data` cannot survive the
/// call; sixty-odd lookup sites all cloned immediately, and each spelled the
/// four-segment path out by hand. This is that, said once.
///
/// Enchanted sub-levels go through `SkillData::get_enchanted` instead — they
/// are a different lookup, not a defaulted argument.
pub(crate) fn skill_by_id(world: &World, id: i32, level: i32) -> Option<model::skill::Skill> {
    world.data.skill_data.get(id, level).cloned()
}

/// Java `SkillData.getSkill(id, level, subLevel)`: [`skill_by_id`] at an
/// enchant sub-level, 0 for the plain skill.
pub(crate) fn skill_variant(
    world: &World,
    id: i32,
    level: i32,
    sub_level: i32,
) -> Option<&model::skill::Skill> {
    world.data.skill_data.get_enchanted(id, level, sub_level)
}

/// The skill as a player knows it: [`skill_variant`], or the plain skill when
/// the datapack has no such enchant.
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

/// Whether a skill of the datapack carries an effect that `pred` looks for.
pub(crate) fn has_effect(
    world: &World,
    skill_id: i32,
    level: i32,
    pred: impl Fn(&model::skill::effects::SkillEffect) -> bool,
) -> bool {
    let skill = world.data.skill_data.get(skill_id, level);
    skill.is_some_and(|s| s.has_effect(pred))
}

/// The level of `skill_id` in the creature's own `SkillBook`, if it is there.
///
/// The persisted book only: transient option grants are not counted (that is
/// [`cast::known_skill_level`]).
pub(crate) fn known_level(world: &World, object_id: i32, skill_id: i32) -> Option<i32> {
    let book = world.comp_opt::<SkillBook>(object_id)?;
    book.0.get(&skill_id).copied()
}

/// Every skill of the creature's own `SkillBook` with its level, by id.
pub(crate) fn known_skills(world: &World, object_id: i32) -> Vec<(i32, i32)> {
    let book = world.comp_opt::<SkillBook>(object_id);
    let mut skills: Vec<_> = book
        .into_iter()
        .flat_map(|b| b.0.iter().map(|(&id, &level)| (id, level)))
        .collect();
    skills.sort_unstable();
    skills
}

/// The skills a learned one took the place of.
pub(crate) fn replaced_skills(world: &World, object_id: i32) -> rustc_hash::FxHashSet<i32> {
    use data::model::components::skills::ReplacedSkills;
    let replaced = world.comp_opt::<ReplacedSkills>(object_id);
    let ids = replaced.into_iter().flat_map(|r| r.replaced.keys());
    ids.copied().collect()
}

/// The enchant sub-level an object holds for `skill_id`, 0 for none (Java's
/// `skill.getSubLevel()` on the known skill).
pub(crate) fn enchant_sub_level(world: &World, object_id: i32, skill_id: i32) -> i32 {
    let enchants = world.comp_opt::<SkillEnchants>(object_id);
    enchants.map_or(0, |e| e.0.get(&skill_id).copied().unwrap_or(0))
}

/// The `NORMAL` item-skill list Java's `PetFood` handler runs.
pub(crate) fn item_skills(world: &World, item_id: i32) -> Vec<(i32, i32)> {
    let item = world.data.item_data.get(item_id);
    item.map_or(Vec::new(), |t| t.item_skills.clone())
}
