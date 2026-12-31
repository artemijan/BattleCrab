//! The plainest value of types with many fields. A test writes the fields it is
//! about: `GrandBoss { status: 1, ..test_grand_boss(BOSS) }`.

use super::*;
use data::instance_data::ReenterType;
use data::instance_data::{EnterType, ExitType, InstanceTemplate};
use data::model::CastState;
use data::model::components::summons::{PetOf, ServitorOf};
use data::model::grand_boss::GrandBoss;
pub(crate) use data::model::skill::effects::stat_modifier_for_test as stat_modifier;
use data::multisell_data::{Ingredient, MultisellEntry, MultisellList, Product};
use data::npc_data::DropHolder;
use data::zone_data::ZoneRules;
use data::zone_data::{Zone, ZoneKind};
use std::collections::HashMap;

pub(crate) fn test_grand_boss(boss_id: i32) -> GrandBoss {
    GrandBoss {
        boss_id,
        loc_x: 0,
        loc_y: 0,
        loc_z: 0,
        heading: 0,
        respawn_time: 0,
        current_hp: 0.0,
        current_mp: 0.0,
        status: 0,
    }
}

/// Drop lines as `(item, min, max, chance in percent)`, none of them lucky.
pub(crate) fn drop_lines<const N: usize>(rows: [(i32, i64, i64, f64); N]) -> Vec<DropHolder> {
    let line = |(item_id, min, max, chance)| DropHolder {
        item_id,
        min,
        max,
        chance,
        lucky: false,
    };
    rows.map(line).into()
}

/// A servitor that costs nothing and never expires.
pub(crate) fn servitor_of(owner_object_id: i32) -> ServitorOf {
    ServitorOf {
        owner_object_id,
        reference_skill: 0,
        expires_at_tick: u64::MAX,
        life_time_secs: 0,
        following: false,
        defending: false,
        consume_item_id: 0,
        consume_item_count: 0,
        next_consume_tick: u64::MAX,
        summon_points: 0,
    }
}

/// A pet of `level` with no collar, food or experience.
pub(crate) fn plain_pet(level: i32) -> PetOf {
    PetOf {
        collar_object_id: 0,
        fed: 0,
        max_fed: 0,
        level,
        exp: 0,
        sp: 0,
        exp_before_death: 0,
    }
}

/// A cast of level 1 under way, not launched yet.
pub(crate) fn cast_of(skill_id: i32, target_object_id: i32) -> CastState {
    CastState {
        skill_id,
        skill_level: 1,
        skill_sub_level: 0,
        target_object_id,
        seq: 1,
        launched: false,
        cancel_ms: 0,
        cool_ms: 0,
        trigger_item_object_id: 0,
        item_potion: false,
        targets: None,
        shift: false,
    }
}

/// An empty instance without limits, entered at 5000, 5000.
pub(crate) fn test_instance(id: i32) -> InstanceTemplate {
    InstanceTemplate {
        id,
        name: None,
        max_worlds: -1,
        duration_min: -1,
        empty_destroy_min: 0,
        enter_type: EnterType::Fixed,
        enter_locations: vec![(5000, 5000, 100, 0)],
        exit: ExitType::Origin,
        doors: Vec::new(),
        groups: Vec::new(),
        conditions: Vec::new(),
        reenter: Vec::new(),
        reenter_type: ReenterType::default(),
        remove_buffs: false,
        is_pvp: false,
        params: HashMap::default(),
    }
}

pub(crate) fn test_zone(kind: ZoneKind, territory: Territory) -> Zone {
    Zone {
        id: 1,
        name: String::new(),
        kind,
        territory,
        castle_id: 0,
        clan_hall_id: 0,
        effect: None,
        damage: None,
        swamp: None,
        condition: None,
        mother_tree: None,
        sayune_map_id: 0,
        sayune_shut: false,
        teleport: None,
        rules: ZoneRules::default(),
    }
}

/// An untaxed exchange list `npc` may open (-1: the community board). An entry
/// is what it takes and what it gives, as `(item id, count)`.
pub(crate) fn test_multisell(
    list_id: i32,
    npc: i32,
    entries: &[(&[(i32, i64)], (i32, i64))],
) -> MultisellList {
    let mut list = MultisellList {
        list_id,
        is_chance_multisell: false,
        apply_taxes: false,
        maintain_enchantment: false,
        ingredient_multiplier: 1.0,
        product_multiplier: 1.0,
        entries: Vec::new(),
        npcs_allowed: Some([npc].into_iter().collect()),
    };
    for &(takes, (id, count)) in entries {
        let mut entry = MultisellEntry {
            ingredients: Vec::new(),
            products: vec![Product {
                id,
                count,
                chance: None,
                enchant_level: 0,
            }],
            stackable: false,
        };
        for &(id, count) in takes {
            entry.ingredients.push(Ingredient {
                id,
                count,
                enchant_level: 0,
                maintain: false,
            });
        }
        list.entries.push(entry);
    }
    list
}
