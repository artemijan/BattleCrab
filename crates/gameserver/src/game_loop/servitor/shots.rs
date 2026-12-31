use crate::game_loop::world::World;
#[derive(Clone, Copy, PartialEq, Eq)]
enum SummonShot {
    Soulshot,
    Spiritshot,
}

impl SummonShot {
    fn action(self) -> data::item_data::kinds::ActionType {
        use data::item_data::kinds::ActionType;
        match self {
            SummonShot::Soulshot => ActionType::SummonSoulshot,
            SummonShot::Spiritshot => ActionType::SummonSpiritshot,
        }
    }
}

pub(crate) fn shots_per_hit(world: &World, summon_oid: i32, physical: bool) -> i64 {
    let pet_level = world
        .objects
        .get_component::<data::model::components::summons::PetOf>(&summon_oid)
        .map(|p| p.level);
    if let Some(level) = pet_level {
        return i64::from(
            crate::game_loop::npc::npc_id_of(world, summon_oid)
                .and_then(|id| world.data.pet_data.get(id))
                .and_then(|t| t.levels.get(&level))
                .map_or(1, |l| {
                    if physical {
                        l.soulshot_count
                    } else {
                        l.spiritshot_count
                    }
                })
                .max(1),
        );
    }
    let per_hit = crate::game_loop::npc::npc_template(world, summon_oid)
        .map_or(0, |t| if physical { t.soul_shot } else { t.spirit_shot });
    if per_hit > 0 { i64::from(per_hit) } else { 1 }
}

/// The owner's auto-shot list is the switch. One use charges the pet and every
/// uncharged living servitor for the sum of their costs, and charges none of
/// them (dropping the toggle) when the stack is short.
fn recharge_summon_shot(world: &mut World, summon_oid: i32, kind: SummonShot) -> bool {
    use data::model::components::combat::ChargedShots;

    let charged = |world: &World, blessed: bool| {
        if blessed {
            return blessed_spiritshot_charged(world, summon_oid);
        }
        world
            .objects
            .get_component::<ChargedShots>(&summon_oid)
            .is_some_and(|c| match kind {
                SummonShot::Soulshot => c.soulshot,
                SummonShot::Spiritshot => c.spiritshot,
            })
    };
    let Some(owner) = super::owner_of(world, summon_oid) else {
        return charged(world, false) || charged(world, kind == SummonShot::Spiritshot);
    };

    for item_id in crate::game_loop::items::auto_shots(world, owner) {
        let Some((action, handler)) = world
            .data
            .item_data
            .get(item_id)
            .map(|t| (t.default_action, t.handler))
        else {
            continue;
        };
        if action != kind.action() {
            continue;
        }
        let have = world
            .objects
            .get_component::<data::model::inventory::Inventory>(&owner)
            .map_or(0, |inv| inv.count_of(item_id));
        if have == 0 {
            crate::game_loop::items::disable_auto_shot(world, owner, item_id);
            continue;
        }
        crate::game_loop::items::use_beast_shot(world, owner, item_id, handler);
    }
    charged(world, false) || charged(world, kind == SummonShot::Spiritshot)
}

/// `BeastSpiritShot.onItemUse`'s `isBlessed`: the two Blessed Beast
/// Spiritshots, by id as Java has them ("TODO: Unhardcode these!").
pub(crate) fn is_blessed_beast_spiritshot(item_id: i32) -> bool {
    item_id == 6647 || item_id == 20334
}

pub(crate) fn blessed_spiritshot_charged(world: &World, summon_oid: i32) -> bool {
    world.has::<data::model::components::combat::ChargedBlessedSpiritshot>(summon_oid)
}

pub(crate) fn charge_blessed_spiritshot(world: &mut World, summon_oid: i32) {
    if !blessed_spiritshot_charged(world, summon_oid) {
        world.objects.add_components(
            &summon_oid,
            data::model::components::combat::ChargedBlessedSpiritshot,
        );
    }
}

pub(super) fn disable_beast_auto_shots(world: &mut World, owner: i32) {
    use data::item_data::kinds::ItemHandler;
    for item_id in crate::game_loop::items::auto_shots(world, owner) {
        if world.data.item_data.get(item_id).is_some_and(|t| {
            matches!(
                t.handler,
                ItemHandler::BeastSoulShot | ItemHandler::BeastSpiritShot
            )
        }) {
            crate::game_loop::items::disable_auto_shot(world, owner, item_id);
        }
    }
}

/// An NPC with no owner is a monster and uses its own shots.
pub(crate) fn recharge_shots(world: &mut World, summon_oid: i32, physical: bool) -> bool {
    let charged = |world: &World| {
        crate::game_loop::items::summon_shot_charged(world, summon_oid, true, false)
    };
    if !physical {
        return charged(world);
    }
    if super::owner_of(world, summon_oid).is_none() {
        if !charged(world) {
            crate::game_loop::npc::shots::recharge_shots(world, summon_oid, true, false);
        }
        return charged(world);
    }
    recharge_summon_shot(world, summon_oid, SummonShot::Soulshot)
}

/// Spend only on a landed hit: a miss keeps the charge.
pub(crate) fn uncharge_soulshot(world: &mut World, summon_oid: i32) -> bool {
    use data::model::components::combat::ChargedShots;
    match world.objects.get_component_mut::<ChargedShots>(&summon_oid) {
        Some(c) if c.soulshot => {
            c.soulshot = false;
            true
        }
        _ => false,
    }
}

pub(crate) fn recharge_spiritshots(world: &mut World, summon_oid: i32) -> bool {
    recharge_summon_shot(world, summon_oid, SummonShot::Spiritshot)
}

/// A spiritshot is consumed by the cast, so this is called from the effect
/// path.
pub(crate) fn uncharge_spiritshot(world: &mut World, summon_oid: i32) -> bool {
    use data::model::components::combat::{ChargedBlessedSpiritshot, ChargedShots};
    if world
        .objects
        .remove_component::<ChargedBlessedSpiritshot>(&summon_oid)
        .is_some()
    {
        return true;
    }
    match world.objects.get_component_mut::<ChargedShots>(&summon_oid) {
        Some(c) if c.spiritshot => {
            c.spiritshot = false;
            true
        }
        _ => false,
    }
}
