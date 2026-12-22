//! Summon shots: Beast Soulshot/Spiritshot charging and spending.

use crate::game_loop::helpers::{send_sm_to_player, send_to_player};
use crate::network::server_packets;
use crate::world::World;
/// Which Beast shot a recharge is after. Java has one
/// `Summon.rechargeShots(physical, magic, blessed)` covering both; the two
/// differ only in the four values gathered here.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SummonShot {
    Soulshot,
    Spiritshot,
}

impl SummonShot {
    /// The `default_action` that marks an auto-shot entry as this kind's.
    fn action(self) -> crate::data::item_data::kinds::ActionType {
        use crate::data::item_data::kinds::ActionType;
        match self {
            SummonShot::Soulshot => ActionType::SummonSoulshot,
            SummonShot::Spiritshot => ActionType::SummonSpiritshot,
        }
    }

    /// `ExAutoSoulShot`'s type field, for the toggle-off echo.
    fn shot_type(self) -> i32 {
        match self {
            SummonShot::Soulshot => crate::model::ShotType::Soulshots as i32,
            SummonShot::Spiritshot => crate::model::ShotType::Spiritshots as i32,
        }
    }
}

/// Java `Player.disableAutoShot` — take an item off the auto-use list and tell
/// the client, so the lit toggle in the shot bar actually goes dark.
///
/// The echo is the point: the server is turning this off on the player's
/// behalf, and without `ExAutoSoulShot` the client keeps showing auto-use
/// armed for a shot that will never fire again.
fn disable_auto_shot(world: &mut World, owner: i32, item_id: i32, shot_type: i32) {
    if !crate::game_loop::items::remove_auto_shot(world, owner, item_id) {
        return;
    }
    send_to_player(
        world,
        owner,
        server_packets::ex_auto_soul_shot(item_id, false, shot_type),
    );
    send_sm_to_player(
        world,
        owner,
        server_packets::sm_ids::THE_AUTOMATIC_USE_OF_S1_HAS_BEEN_DEACTIVATED,
        &[server_packets::SmParam::ItemName(item_id)],
    );
}

/// Java `Summon.getSoulShotsPerHit()` / `getSpiritShotsPerHit()` — how many
/// of the owner's Beast shots one charge of this summon costs.
///
/// A `Pet` overrides both with its level row (`getPetLevelData()`); every
/// other summon reads its NPC template's `<shots soul= spirit=>`, with 1
/// standing in for an unset (non-positive) value.
pub(crate) fn shots_per_hit(world: &World, summon_oid: i32, physical: bool) -> i64 {
    let pet_level = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&summon_oid)
        .map(|p| p.level);
    if let Some(level) = pet_level {
        return crate::game_loop::npc::npc_id_of(world, summon_oid)
            .and_then(|id| world.data.pet_data.get(id))
            .and_then(|t| t.levels.get(&level))
            .map(|l| {
                if physical {
                    l.soulshot_count
                } else {
                    l.spiritshot_count
                }
            })
            .unwrap_or(1)
            .max(1) as i64;
    }
    let per_hit = crate::game_loop::npc::npc_template(world, summon_oid)
        .map(|t| if physical { t.soul_shot } else { t.spirit_shot })
        .unwrap_or(0);
    if per_hit > 0 { per_hit as i64 } else { 1 }
}

/// Java `Summon.rechargeShots` — run the `BeastSoulShot`/`BeastSpiritShot`
/// handler for every Beast shot of this kind the **owner** has armed.
///
/// The owner's auto-shot list is the switch: a Beast shot only fires if the
/// player toggled it on. The handler
/// ([`use_beast_shot`](crate::game_loop::items::use_beast_shot)) is the same
/// one a click by hand runs, so one pass charges the pet **and every living
/// servitor** not charged yet, for the sum of their [`shots_per_hit`] — and
/// charges none of them when the stack is short of that sum, retiring the
/// toggle through `disableAutoShot` instead.
///
/// An armed item gone from the bag entirely is `Summon.rechargeShots`'s own
/// `removeAutoSoulShot`; the port echoes that one to the client too, or a
/// player who runs dry keeps a lit toggle over a summon that silently stopped
/// using shots.
///
/// Java prunes *every* absent entry on this pass, ours only this kind's — the
/// rest are the player's own shots, which [`crate::game_loop::items::recharge_shots`]
/// already prunes on the owner's own swing and cast.
///
/// A Blessed Beast Spiritshot (6647, 20334) charges `BLESSED_SPIRITSHOTS`
/// ([`charge_blessed_spiritshot`]), as `BeastSpiritShot.onItemUse` does.
///
/// Returns true when the summon ends up charged.
fn recharge_summon_shot(world: &mut World, summon_oid: i32, kind: SummonShot) -> bool {
    use crate::model::components::combat::ChargedShots;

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

    // Java iterates the owner's auto-shot list and picks the entries whose
    // `default_action` marks them as *summon* shots; each one's handler does
    // the rest.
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
            .get_component::<crate::model::inventory::Inventory>(&owner)
            .map(|inv| inv.count_of(item_id))
            .unwrap_or(0);
        if have == 0 {
            disable_auto_shot(world, owner, item_id, kind.shot_type());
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

/// `summon.isChargedShot(BLESSED_SPIRITSHOTS)`.
pub(crate) fn blessed_spiritshot_charged(world: &World, summon_oid: i32) -> bool {
    world
        .objects
        .has_component::<crate::model::components::combat::ChargedBlessedSpiritshot>(&summon_oid)
}

/// `summon.chargeShot(BLESSED_SPIRITSHOTS)`.
pub(crate) fn charge_blessed_spiritshot(world: &mut World, summon_oid: i32) {
    if !blessed_spiritshot_charged(world, summon_oid) {
        world.objects.add_components(
            &summon_oid,
            crate::model::components::combat::ChargedBlessedSpiritshot,
        );
    }
}

/// `Summon.unSummon`'s tail: every armed shot whose handler name contains
/// "Beast" goes dark on the owner, through `Player.disableAutoShot` —
/// `ExAutoSoulShot(itemId, false, 0)` and the deactivation message. Java does
/// this on any unsummon, other summons still out or not.
pub(super) fn disable_beast_auto_shots(world: &mut World, owner: i32) {
    use crate::data::item_data::kinds::ItemHandler;
    for item_id in crate::game_loop::items::auto_shots(world, owner) {
        if world.data.item_data.get(item_id).is_some_and(|t| {
            matches!(
                t.handler,
                ItemHandler::BeastSoulShot | ItemHandler::BeastSpiritShot
            )
        }) {
            disable_auto_shot(world, owner, item_id, 0);
        }
    }
}

/// Charge a summon's Beast Soulshot before it swings. `physical` false is the
/// no-op arm of Java's `rechargeShots(physical, …)`.
///
/// An NPC with no owner is no `Summon`: the call is `Npc.rechargeShots`, the
/// monster's own shots ([`crate::game_loop::npc::shots`]), under
/// `Creature.doAttack`'s `!isChargedShot(SOULSHOTS)`.
pub(crate) fn recharge_shots(world: &mut World, summon_oid: i32, physical: bool) -> bool {
    let charged = |world: &World| {
        world
            .objects
            .get_component::<crate::model::components::combat::ChargedShots>(&summon_oid)
            .is_some_and(|c| c.soulshot)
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

/// Spend a summon's charged soulshot (Java `unchargeShot(SOULSHOTS)`), which
/// happens on a landed hit only — a miss keeps the charge.
pub(crate) fn uncharge_soulshot(world: &mut World, summon_oid: i32) -> bool {
    use crate::model::components::combat::ChargedShots;
    match world.objects.get_component_mut::<ChargedShots>(&summon_oid) {
        Some(c) if c.soulshot => {
            c.soulshot = false;
            true
        }
        _ => false,
    }
}

/// Charge a summon's Beast Spiritshot from its owner — the magic counterpart of
/// [`recharge_shots`], costing the pet level's `spiritshot_count`. True when
/// the summon ends up with a spiritshot charged, plain or blessed. Summons
/// only: a monster's spiritshots are charged where Java does it, at the end
/// of a cast ([`crate::game_loop::skills::effects::recharge_cast_shots`]).
pub(crate) fn recharge_spiritshots(world: &mut World, summon_oid: i32) -> bool {
    recharge_summon_shot(world, summon_oid, SummonShot::Spiritshot)
}

/// Spend a summon's charged spiritshot. Unlike the soulshot — spent by a
/// landed swing — a magic shot is consumed by the **cast**, so this is called
/// from the effect path. `Skill.activateSkill`:
/// `unchargeShot(isChargedShot(BLESSED_SPIRITSHOTS) ? BLESSED_SPIRITSHOTS :
/// SPIRITSHOTS)`.
pub(crate) fn uncharge_spiritshot(world: &mut World, summon_oid: i32) -> bool {
    use crate::model::components::combat::{ChargedBlessedSpiritshot, ChargedShots};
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
