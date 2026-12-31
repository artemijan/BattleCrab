//! Servitor summoning — the first G29 slice.
//!
//! `Summon` is the single biggest unported effect on the whole ranking (24
//! learnable skills). This slice covers summoning, ownership, unsummon and the
//! owner's `PetInfo` view; follow/attack AI and the `SummonInfo` packet that
//! shows a servitor to *other* players are separate slices.

mod death;
mod equipment;
mod feeding;
mod multi;
mod naming;
mod persistence;
mod pet_items;
mod pet_packets;
mod pet_summon;
mod progression;
mod pvp;
pub(super) mod servitor;
mod shots;
mod skills;

use super::*;
use crate::game_loop::servitor::evolve;
use crate::game_loop::servitor::pet_restore_exp;
use crate::game_loop::servitor::{add_pet_exp, split_exp_with_pet};
use crate::game_loop::servitor::{
    first_servitor, handle_life_tick, on_owner_leave_world, pet_of, servitor_follow_tick,
    summon_attack, summon_attack_order, summon_cast_think, summon_pet, summon_servitor,
    summon_stop, summon_toggle_follow, unsummon,
};
use crate::game_loop::servitor::{handle_pet_action, handle_servitor_action};
use crate::game_loop::skills::skill_by_id;
use data::model::components::summons::ServitorOf;
use data::model::components::summons::{PetOf, PlayerPets};
use data::model::components::summons::{SummonCastOrder, SummonHold};
use data::model::inventory::PetInventory;
use data::model::skill::effects::SkillEffect;

pub(super) const OWNER: i32 = 9901;

pub(super) const CID: u32 = 1;

pub(super) const PANTHER: i32 = 14799;

/// Register a Summon skill for [`PANTHER`] under `skill_id` and teach it to
/// [`OWNER`] — the two steps every relog fixture needs before it can summon.
fn teach_summon_skill(world: &mut World, skill_id: i32) {
    world.data.skill_data.insert_for_test(Skill {
        id: skill_id,
        level: 1,
        effects: vec![SkillEffect::Summon {
            npc_id: PANTHER,
            life_time: 1200,
            consume_item_id: 0,
            consume_item_count: 0,
        }],
        ..Default::default()
    });
    world.comp_mut::<SkillBook>(OWNER).0.insert(skill_id, 1);
}

/// Add `skill_id` at level 1 to [`PANTHER`]'s template, so the servitor
/// summoned from it can cast the skill.
fn give_panther_skill(world: &mut World, skill_id: i32) {
    let mut tpl = world.data.npc_data.get(PANTHER).unwrap().clone();
    tpl.skill_list.push((skill_id, 1));
    world.data.npc_data.insert_for_test(tpl);
    world.data.pet_skills.insert_for_test(PANTHER, skill_id, 1);
}

/// A distinct object id for the sparring dummy.
///
/// **Not `NPC_OID`.** A servitor is spawned through the runtime allocator,
/// which starts at `FIRST_NPC_OBJECT_ID` — the very id `NPC_OID` is — so a
/// fixture NPC placed there silently *replaces* the servitor. Three tests
/// failed on exactly that before this constant existed.
const FOE: i32 = NPC_OID + 10;

const DIST: &str = data::DIST_GAME;

/// An NPC that can be summoned: [`register_npc_vitals`], with a name and 10 wide.
fn register_summon(world: &mut World, npc_id: i32, type_name: &str, level: i32, hp: f64, mp: f64) {
    register_npc_vitals(world, npc_id, type_name, level, hp, mp);
    edit_npc(world, npc_id, |t| {
        t.name = format!("{type_name} {npc_id}");
        t.collision_radius = 10.0;
    });
}

pub(super) fn servitor_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let mut made = combat_test_world();
    for id in [PANTHER, PANTHER + 1] {
        register_summon(&mut made.0, id, "Servitor", 20, 400.0, 200.0);
    }
    made
}

/// [`servitor_world`] with [`OWNER`] in it, nothing summoned yet.
fn owner_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    with_caster(servitor_world().0, OWNER)
}

/// [`owner_world`] with a [`PANTHER`] out, summoned for good.
fn owner_with_servitor() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx) = owner_world();
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 283, 0, 0, 0).unwrap();
    (world, rx, servitor)
}

/// [`owner_world`] with the Wolf of [`summoned_pet`] out.
fn owner_with_pet() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx) = owner_world();
    let pet = summoned_pet(&mut world);
    (world, rx, pet)
}

/// [`OWNER`] with a [`PANTHER`] out, and the player `other` standing `apart`
/// from them.
fn servitor_and_player(other: i32, apart: i32) -> (World, i32) {
    let (mut world, _rxs) = with_two_casters(servitor_world().0, OWNER, other, apart);
    let servitor = summon_servitor(&mut world, OWNER, PANTHER, 1, 1200, 0, 0).unwrap();
    (world, servitor)
}

/// [`OWNER`] and a player 60 away who will see what is summoned; nothing waits
/// in either queue. The owner's comes first.
fn owner_and_bystander() -> (World, [UnboundedReceiver<bytes::Bytes>; 2]) {
    let (world, mut rxs) = with_two_casters(servitor_world().0, OWNER, OWNER + 1, 60);
    for rx in &mut rxs {
        drain(rx);
    }
    (world, rxs)
}

// ---------------------------------------------------------------------------
// Summon / unsummon
// ---------------------------------------------------------------------------

const WOLF_NPC: i32 = 12077;

const WOLF_COLLAR: i32 = 2375;

/// Register the Wolf's pet template + NPC template, and give the owner a
/// collar. Returns the collar's **object id**, which is the pet's identity.
pub(super) fn give_collar(world: &mut World) -> i32 {
    register_summon(world, WOLF_NPC, "Pet", 1, 300.0, 100.0);
    let level_1 = data::pet_data::PetLevel {
        max_meal: 248,
        consume_meal_in_normal: 10,
        consume_meal_in_battle: 15,
        ..Default::default()
    };
    let t = pet_template(WOLF_NPC, WOLF_COLLAR, [(1, level_1)]);
    world.data.pet_data.insert_for_test(t);
    give_item(world, OWNER, 7_100_001, WOLF_COLLAR, 1);
    world
        .bag(OWNER)
        .first_of_item(WOLF_COLLAR)
        .unwrap()
        .object_id
}

/// A pet species that eats Wolf Food, with these level rows.
fn pet_template<const N: usize>(
    npc_id: i32,
    item_id: i32,
    levels: [(i32, data::pet_data::PetLevel); N],
) -> data::pet_data::PetTemplate {
    data::pet_data::PetTemplate {
        npc_id,
        item_id,
        food: vec![2515],
        hungry_limit: 55,
        load: 54_510,
        levels: levels.into_iter().collect(),
        sync_level: false,
        skills: Vec::new(),
    }
}

/// The Wolf out of its collar with [`give_collar`]'s one bare level row;
/// [`summoned_pet`] gives it the exp curve and the stats too.
fn plain_wolf(world: &mut World) -> i32 {
    collar_and_wolf(world).1
}

/// [`plain_wolf`], the collar it came out of first.
fn collar_and_wolf(world: &mut World) -> (i32, i32) {
    let collar = give_collar(world);
    park_collar(world, collar);
    (collar, summon_pet(world, OWNER).expect("summoned"))
}

/// Put `count` of an item into the pet's bag; its object id there.
fn give_pet_item(world: &mut World, object_id: i32, item_id: i32, count: i64) -> i32 {
    let World { data, objects, .. } = world;
    objects
        .get_component_mut::<PetInventory>(&OWNER)
        .unwrap()
        .0
        .add_item(&data.item_data, object_id, item_id, count)
}

/// How many of an item the pet's bag holds.
fn pet_item_count(world: &World, item_id: i32) -> i64 {
    world.comp::<PetInventory>(OWNER).0.count_of(item_id)
}

/// Another player casts a full resurrection on [`OWNER`]'s pet.
fn offer_pet_revival(world: &mut World, pet_oid: i32) {
    let reviver = OWNER + 5;
    if !world.objects.has_component::<Player>(&reviver) {
        let _ = ingame_caster(world, CID + 5, reviver, 50, 0);
    }
    crate::game_loop::death::revive_request(world, reviver, pet_oid, 100, 70, 70, 0, 1016, 0);
}

/// What [`OWNER`]'s servitor summoned by `skill` was last put away with
/// (`SummonEffectTable`, class index 0), as `(skill id, seconds left)`.
fn stored_servitor_buffs(world: &World, skill: i32) -> Option<Vec<(i32, i32)>> {
    let stored = world.comp_opt::<model::components::summons::StoredSummonEffects>(OWNER)?;
    let rows = stored.0.servitors.get(&(0, skill))?.iter();
    Some(rows.map(|r| (r.skill_id, r.remaining_time_secs)).collect())
}

pub(super) fn park_collar(world: &mut World, collar_oid: i32) {
    world.player_mut(OWNER).pending_pet_collar = Some(collar_oid);
}

/// Give the Wolf template a level-2 row so level-dependent lookups have
/// somewhere to move to — with a single level every "restored at level N"
/// assertion would pass vacuously.
fn add_wolf_level_2(world: &mut World) {
    let mut t = world.data.pet_data.get(WOLF_NPC).unwrap().clone();
    t.levels.insert(
        2,
        data::pet_data::PetLevel {
            max_meal: 300,
            exp: 5_000,
            ..Default::default()
        },
    );
    world.data.pet_data.insert_for_test(t);
}

fn saved_row(
    collar_oid: i32,
    level: i32,
    exp: i64,
    fed: i32,
    cur_hp: f64,
) -> data::model::rows::PetRow {
    data::model::rows::PetRow {
        collar_object_id: collar_oid,
        name: Some("Wolf".into()),
        level,
        cur_hp,
        cur_mp: 10.0,
        exp,
        sp: 7,
        fed,
        restore: false,
    }
}

fn put_saved(world: &mut World, row: data::model::rows::PetRow) {
    world
        .comp_mut::<PlayerPets>(OWNER)
        .0
        .insert(row.collar_object_id, row);
}

const WOLF_FOOD: i32 = 2515;

/// The Wolf Food skill (2048) — a single `Feed` effect restoring 100.
const WOLF_FOOD_SKILL: i32 = 2048;

/// Register the food item + its `Feed` skill so the eat path has something
/// real to run. Without the skill the item would be consumed for nothing,
/// which is exactly the bug the `Feed` parse arm fixes.
fn register_food(world: &mut World, restores: i32) {
    let mut item = data::item_data::template::ItemTemplate::default();
    item.item_id = WOLF_FOOD;
    item.name = "Wolf Food".into();
    // 2515 ships `for_npc="true"`, which is Java's first gate on the pet
    // window — without it `RequestPetUseItem` refuses the item outright.
    item.for_npc = true;
    item.is_stackable = true;
    item.item_skills = vec![(WOLF_FOOD_SKILL, 1)];
    item.handler = data::item_data::kinds::ItemHandler::PetFood;
    world.data.item_data.insert_for_test(item);

    let skill = Skill {
        id: WOLF_FOOD_SKILL,
        level: 1,
        effects: vec![SkillEffect::Feed {
            normal: restores,
            ride: 0,
            wyvern: 0,
        }],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(skill);
}

fn put_food_in_pet(world: &mut World, count: i64) {
    give_pet_item(world, 7_200_001, WOLF_FOOD, count);
}

/// [`plain_wolf`] with two helpings of Wolf Food in its bag, its own bar at
/// `fed`.
fn wolf_with_food(world: &mut World, fed: i32) -> i32 {
    register_food(world, 100);
    let pet_oid = plain_wolf(world);
    put_food_in_pet(world, 2);
    world.comp_mut::<PetOf>(pet_oid).fed = fed;
    pet_oid
}

fn fed(world: &World, pet_oid: i32) -> i32 {
    world.comp::<PetOf>(pet_oid).fed
}

/// Extend the Wolf with a level-2 row that costs 5000 exp and a real
/// `get_exp_type`, so the split and the level-up both have somewhere to go.
///
/// The table runs to level 4, and `MAX_PET_LEVEL` is set to 4, the dist's
/// shape in small: the top row only bounds the exp, so a pet stops at 3.
fn wolf_with_exp_curve(world: &mut World) {
    let mut t = world.data.pet_data.get(WOLF_NPC).unwrap().clone();
    // Three reachable levels, not two: with only two, a level-2 pet sits at the
    // cap and the death penalty's level *band* is empty — which made the first
    // draft of the death tests measure nothing.
    world.data.experience.max_pet_level = 4;
    for (lvl, exp, meal) in [
        (1, 0i64, 248),
        (2, 5_000, 300),
        (3, 20_000, 340),
        (4, 80_000, 380),
    ] {
        t.levels.insert(
            lvl,
            data::pet_data::PetLevel {
                max_meal: meal,
                consume_meal_in_normal: 10,
                consume_meal_in_battle: 15,
                exp,
                // The owner keeps 73%, so the pet takes 27% — the real value
                // on this species.
                owner_exp_taken: 73,
                // Level 2 is strictly stronger, so "did levelling do anything?"
                // is answerable rather than vacuous.
                p_atk: 10.0 * f64::from(lvl),
                m_atk: 8.0 * f64::from(lvl),
                p_def: 20.0 * f64::from(lvl),
                m_def: 15.0 * f64::from(lvl),
                max_hp: 100.0 * f64::from(lvl),
                max_mp: 50.0 * f64::from(lvl),
                regen_hp: 2.0,
                regen_mp: 0.9,
                // Cost rises with level, so "does the cost follow the level?"
                // is answerable rather than vacuous.
                soulshot_count: 1 + lvl,
                spiritshot_count: 1 + lvl,
                ..Default::default()
            },
        );
    }
    world.data.pet_data.insert_for_test(t);
}

pub(super) fn summoned_pet(world: &mut World) -> i32 {
    let collar = give_collar(world);
    wolf_with_exp_curve(world);
    park_collar(world, collar);
    summon_pet(world, OWNER).unwrap()
}

fn pet_level(world: &World, pet_oid: i32) -> i32 {
    world.comp::<PetOf>(pet_oid).level
}

fn pet_exp(world: &World, pet_oid: i32) -> i64 {
    world.comp::<PetOf>(pet_oid).exp
}

const BEAST_SOULSHOT: i32 = 6645;

const BEAST_SPIRITSHOT: i32 = 6646;

/// Register [`BEAST_SOULSHOT`] or [`BEAST_SPIRITSHOT`].
fn register_beast_shot(world: &mut World, item_id: i32) {
    use data::item_data::kinds::{ActionType, ItemHandler};
    let mut t = data::item_data::template::ItemTemplate::default();
    t.item_id = item_id;
    t.name = "Beast Shot".into();
    t.is_stackable = true;
    (t.handler, t.default_action) = if item_id == BEAST_SOULSHOT {
        (ItemHandler::BeastSoulShot, ActionType::SummonSoulshot)
    } else {
        (ItemHandler::BeastSpiritShot, ActionType::SummonSpiritshot)
    };
    world.data.item_data.insert_for_test(t);
}

/// `count` of [`BEAST_SOULSHOT`] or [`BEAST_SPIRITSHOT`] in the owner's bag,
/// armed for auto-use.
fn give_owner_shots(world: &mut World, item_id: i32, count: i64) {
    register_beast_shot(world, item_id);
    give_item(world, OWNER, 7_500_000 + item_id, item_id, count);
    world.player_mut(OWNER).auto_shots.push(item_id);
}

const GREAT_WOLF_NPC: i32 = 16025;

const GREAT_WOLF_COLLAR: i32 = 9882;

/// Register the Great Wolf so the evolution has somewhere to land, with a
/// two-entry level table (min level 55, then 56) so a level can be *read back*
/// from carried exp.
fn add_great_wolf(world: &mut World) {
    register_summon(world, GREAT_WOLF_NPC, "Pet", 55, 900.0, 300.0);
    let lvl = |exp: i64| data::pet_data::PetLevel {
        max_meal: 300,
        consume_meal_in_normal: 10,
        consume_meal_in_battle: 15,
        exp,
        ..Default::default()
    };
    let t = pet_template(
        GREAT_WOLF_NPC,
        GREAT_WOLF_COLLAR,
        [(55, lvl(1_000_000)), (56, lvl(1_200_000))],
    );
    world.data.pet_data.insert_for_test(t);
}

/// Hit `summon_oid` for 50, as an auto-attack from `attacker`.
fn hit_summon(world: &mut World, summon_oid: i32, attacker: i32) {
    combat::npc_receive_damage(
        world,
        summon_oid,
        attacker,
        50.0,
        combat::DamageHit::default(),
    );
}

/// Servitor Wind Walk's shape: a flat run-speed increase on the summon, lasting
/// `abnormal_time` seconds.
fn servitor_wind_walk(abnormal_time: i32) -> Skill {
    Skill {
        id: 1144,
        level: 1,
        target_type: TargetType::Summon,
        abnormal_time,
        effects: vec![SkillEffect::StatModifier(
            model::skill::effects::StatModifierEffect {
                stat: Stat::RunSpeed,
                mode: model::stats::StatModifierType::Diff,
                amount: 50.0,
                ..Default::default()
            },
        )],
        ..Default::default()
    }
}
