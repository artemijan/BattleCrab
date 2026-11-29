//! Pets — the collar-summoned half: collar/owner links, DB row sync,
//! summoning from a collar, and pet equipment.

use super::PetInfoKind;
use super::SIN_EATER_DISPLAY_ID;
use super::is_uncontrollable;
use super::recalculate_pet_stats;
use super::send_pet_info;
use super::send_pet_item_list;
use super::set_summon_link;
use super::start_feed;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::space::position::maybe_position;

use crate::model::components::stats::Vitals;
use crate::model::components::summons::ServitorOf;
use crate::network::server_packets;
use crate::world::World;
/// The object id of the collar that summoned the player's currently-out pet.
///
/// Java reads this as `player.getPet().getControlObjectId()` at each use site;
/// here it is one lookup so the sell/trade lists cannot drift apart. `None`
/// when no pet is out — which is also the case for a *servitor* owner, since a
/// skill-summoned servitor has no collar.
pub(crate) fn active_pet_collar(world: &World, owner_oid: i32) -> Option<i32> {
    let pet = pet_of(world, owner_oid)?;
    world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet)
        .map(|p| p.collar_object_id)
}

/// Java `Player.getPet()` — a player has at most one.
pub(crate) fn pet_of(world: &World, owner_oid: i32) -> Option<i32> {
    let oid = world
        .objects
        .get_component::<crate::model::components::summons::SummonRef>(&owner_oid)?
        .pet?;
    world
        .objects
        .get_component::<crate::model::npc::Npc>(&oid)
        .map(|_| oid)
}
/// Fold a live pet's state back into its owner's `PlayerPets` map (Java
/// `Pet.storeMe`, minus the DB write — the row rides out with the character's
/// next flush).
///
/// Called before every character save and on unsummon. A no-op when the player
/// has no pet out, which is the common case, so it is cheap to call
/// unconditionally rather than tracking a dirty flag.
pub(crate) fn sync_pet_row(world: &mut World, owner_oid: i32) {
    let Some(pet_oid) = pet_of(world, owner_oid) else {
        return;
    };
    let Some(pet) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .copied()
    else {
        return;
    };
    let (cur_hp, cur_mp) = world
        .objects
        .get_component::<Vitals>(&pet_oid)
        .map(|v| (v.cur_hp, v.cur_mp))
        .unwrap_or((0.0, 0.0));
    // Java stores `getName()`: the pet's own name, `null` until one is set.
    let name = world
        .objects
        .get_component::<crate::model::components::summons::PetName>(&pet_oid)
        .map(|n| n.0.clone())
        .unwrap_or_default();
    // `Summon.unSummon` stores the skill map to `pet_skills`; the evolve row
    // is the collar's and outlives the pet.
    let skills = world
        .objects
        .get_component::<crate::model::components::summons::PetSkills>(&pet_oid)
        .map(|s| s.0.clone())
        .unwrap_or_default();
    let evolve = world
        .objects
        .get_component::<crate::model::components::summons::PlayerPets>(&owner_oid)
        .and_then(|p| p.0.get(&pet.collar_object_id))
        .and_then(|r| r.evolve);
    let row = crate::db::PetRow {
        evolve,
        skills,
        collar_object_id: pet.collar_object_id,
        name,
        level: pet.level,
        cur_hp,
        cur_mp,
        exp: pet.exp,
        sp: pet.sp,
        fed: pet.fed,
        // The pet is alive in the world at this moment, so if the owner is on
        // their way out it should come back next login. `on_owner_leave_world`
        // calls this *before* the unsummon precisely so this reads true.
        restore: world.cfg.character.restore_pet_on_reconnect,
    };
    if let Some(pets) = world
        .objects
        .get_component_mut::<crate::model::components::summons::PlayerPets>(&owner_oid)
    {
        pets.0.insert(row.collar_object_id, row);
    }
}

/// `SummonPet.instant` — bring out the pet bound to the collar the player just
/// used.
///
/// The collar arrives through `Player.pending_pet_collar` (Java's
/// `PetItemHolder`) and is **taken**, so a stale value can never summon a
/// second pet. Every stat comes from `PetData`, keyed by the collar's *item*
/// id; the collar's *object* id becomes the pet's identity.
///
/// A pet reuses [`ServitorOf`] for the owner link and follow state, so it
/// inherits follow/attack/leash from the servitor AI — "owned summon" is the
/// same relationship whether it came from a skill or a collar. Its own state
/// (collar, food bar) lives in `PetOf`.
pub(crate) fn summon_pet(world: &mut World, owner_oid: i32) -> Option<i32> {
    use crate::model::components::summons::PetOf;
    use crate::network::server_packets::sm_ids;

    world
        .objects
        .get_component::<crate::model::Player>(&owner_oid)?;
    // `if (player.hasPet() || player.isMounted())` → "You already have a pet."
    if pet_of(world, owner_oid).is_some()
        || world
            .objects
            .get_component::<crate::model::Player>(&owner_oid)
            .is_some_and(crate::model::Player::is_mounted)
    {
        helpers::send_sm_bare_to_player(world, owner_oid, sm_ids::YOU_ALREADY_HAVE_A_PET);
        return None;
    }
    // Java logs and bails when the holder is missing — the effect was reached
    // without going through the item handler.
    let collar_object_id = world
        .objects
        .get_component_mut::<crate::model::Player>(&owner_oid)
        .and_then(|p| p.pending_pet_collar.take())?;

    // The collar must still be in the owner's inventory (Java re-checks).
    let collar_item_id = inventory::item_id_of(world, owner_oid, collar_object_id)?;

    // Java `Pet.restore`: the saved row keyed by this collar, or a fresh pet.
    // Here the row is already in memory (`PlayerPets`, loaded at login).
    let mut saved = world
        .objects
        .get_component::<crate::model::components::summons::PlayerPets>(&owner_oid)
        .and_then(|p| p.0.get(&collar_object_id).cloned());

    // `player.getPetEvolve(collar)` picks the species: the collar's first at
    // `EvolveLevel.None` until it has evolved, then the stored index at the
    // stored level. `npcId == -1` is refused.
    let npc_id = match saved.as_ref().and_then(|r| r.evolve) {
        Some((index, level)) if level != 0 => {
            world
                .data
                .pet_data
                .by_evolve_index(collar_item_id, level, index)
        }
        _ => world.data.pet_data.by_evolve(collar_item_id, 0),
    }?
    .npc_id;
    if npc_id == -1 {
        return None;
    }

    let owner_level = world
        .objects
        .get_component::<crate::model::Player>(&owner_oid)
        .map(|p| p.level)
        .unwrap_or(1);
    let (template_level, display_id) = world
        .data
        .npc_data
        .get(npc_id)
        .map(|t| (t.level, t.display_id))
        .unwrap_or((1, npc_id));

    let level = match &saved {
        Some(row) => row.level,
        // `new Pet(template, owner, control)`: the Sin Eater (display id 12564)
        // is summoned at its *owner's* level; every other species starts at its
        // template level.
        None if display_id == SIN_EATER_DISPLAY_ID => owner_level,
        None => template_level,
    };
    let (level, max_fed, exp_floor) = {
        let t = world.data.pet_data.get(npc_id)?;
        // `Math.max(level, getPetMinLevel(id))` — see `PetTemplate::min_level`.
        let level = level.max(t.min_level());
        (level, t.max_meal(level), t.exp_for_level(level))
    };

    // Java spawns the pet beside its owner, not on top of them.
    let pos = maybe_position(world, owner_oid)?;
    let pet_oid = crate::game_loop::npc::spawn_npc_at(
        world,
        npc_id,
        pos.x + 50,
        pos.y + 100,
        pos.z,
        pos.heading,
    )?;

    world.objects.add_components(
        &pet_oid,
        ServitorOf {
            owner_object_id: owner_oid,
            // A pet is not tied to a skill and never expires or pays upkeep —
            // it is fed instead, which `PetOf` tracks.
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            life_remaining_ms: 0,
            following: true,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
        },
    );
    world.objects.add_components(
        &pet_oid,
        PetOf {
            collar_object_id,
            fed: saved
                .as_ref()
                .map(|r| r.fed.min(max_fed))
                .unwrap_or(max_fed),
            max_fed,
            level,
            // "DS: update experience based by level. Avoiding pet delevels due
            // to exp per level values changed." — a stored exp below what this
            // level now costs is raised to the level's floor, so a retuned
            // datapack curve can't demote a pet the player already levelled.
            exp: saved
                .as_ref()
                .map(|r| r.exp.max(exp_floor))
                .unwrap_or(exp_floor),
            sp: saved.as_ref().map(|r| r.sp).unwrap_or(0),
            exp_before_death: 0,
        },
    );

    // Stats first: they set max HP/MP, which the vitals below are measured
    // against. A pet's stats come from its per-level pet row, not the NPC
    // template, so this must run before either branch.
    //
    // `Pet.restoreSkills` first: the stored skill map comes back onto the pet
    // and the rows are deleted, so the saved row holds none while it is out.
    let skills = saved
        .as_mut()
        .map(|r| std::mem::take(&mut r.skills))
        .unwrap_or_default();
    if let Some(pets) = world
        .objects
        .get_component_mut::<crate::model::components::summons::PlayerPets>(&owner_oid)
        && let Some(row) = pets.0.get_mut(&collar_object_id)
    {
        row.skills.clear();
    }
    world.objects.add_components(
        &pet_oid,
        crate::model::components::summons::PetSkills(skills),
    );
    // `pet.setName(rset.getString("name"))`: only a restored pet calls it, so
    // only it re-flags the collar.
    let name = saved.as_ref().map(|r| r.name.clone()).unwrap_or_default();
    if saved.is_some() {
        super::essence::flag_collar_name(world, owner_oid, collar_object_id, !name.is_empty());
    }
    world
        .objects
        .add_components(&pet_oid, crate::model::components::summons::PetName(name));
    recalculate_pet_stats(world, pet_oid);

    // A fresh pet spawns full; a restored one keeps the vitals it was stored
    // with (Java `setCurrentHp/Mp` from the row).
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&pet_oid) {
        match &saved {
            Some(row) => {
                v.cur_hp = row.cur_hp.min(v.max_hp as f64);
                v.cur_mp = row.cur_mp.min(v.max_mp as f64);
            }
            None => {
                v.cur_hp = v.max_hp as f64;
                v.cur_mp = v.max_mp as f64;
            }
        }
    }
    // Java's restore marks a pet stored with `curHp < 1` as dead
    // (`setDead(true)` + `stopHpMpRegeneration()`) and summons the corpse.
    // Reachable now that pets can die (slice 14).
    if saved.as_ref().is_some_and(|r| r.cur_hp < 1.0)
        && let Some(v) = world.objects.get_component_mut::<Vitals>(&pet_oid)
    {
        v.dead = true;
        v.cur_hp = 0.0;
    }
    set_summon_link(world, owner_oid, None, Some(pet_oid), true);
    // Java `PetInventory.restore`'s tail: "check for equipped items from other
    // pets" — every worn item is re-judged against the *summoned* pet and
    // unequipped if it fails, which is what stops a strider's saddle staying on
    // a wolf. It runs here rather than at character load because the port keeps
    // the pet inventory on the owner: there is no pet to judge against until
    // this point. The link above must already exist for the conditions to see
    // the pet as a summon at all.
    unequip_items_this_pet_cannot_wear(world, owner_oid, pet_oid);
    // Java `Pet.spawnMe` → `startFeed()`: the food clock runs from summon.
    start_feed(world, pet_oid);
    // `Summon.onSpawn`: `updateAndBroadcastStatus(0)`, then the pet's own
    // `PetSummonInfo`, `ExPetSkillList(true)`, `PetItemList`, and the party
    // window.
    super::on_summon_spawn(world, owner_oid, pet_oid);
    send_pet_info(world, owner_oid, pet_oid, PetInfoKind::Summoned);
    super::essence::send_pet_skill_list(world, owner_oid, pet_oid, true);
    send_pet_item_list(world, owner_oid);
    super::broadcast_party_pet_window(world, owner_oid, pet_oid, false);
    // `Summon.onSpawn`: `rechargeShots(true, true, false)`.
    crate::game_loop::combat::charged::recharge_shots(world, pet_oid, true, true, false);
    // `ai/others/Servitors/SinEater.onSummonSpawn` — the one pet with a voice.
    crate::scripts::sin_eater::on_spawn(world, pet_oid);
    // `ai/areas/BeastFarm/BabyPets.onSummonSpawn` — the three baby pets heal
    // their owner on a 5 s timer. A no-op for every other species.
    crate::scripts::baby_pets::on_summon_spawn(world, pet_oid);
    if let Some(npc_id) = crate::game_loop::npc::npc_id_of(world, pet_oid) {
        crate::game_loop::quests::dispatch::notify_summon_spawn(world, owner_oid, pet_oid, npc_id);
    }
    Some(pet_oid)
}

/// `spawnMe(oldX, oldY, oldZ)` after a summon: move the pet where the old one
/// stood. The region index has to follow the move or the pet would stay
/// listed in the cell `spawn_npc_at` chose.
pub(crate) fn place_pet(
    world: &mut World,
    pet_oid: i32,
    pos: crate::model::components::space::Position,
) {
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::components::space::Position>(&pet_oid)
    {
        *p = pos;
    }
    crate::game_loop::space::visibility::update_npc_region(world, pet_oid);
}

/// Equip or unequip an item in the pet's own paperdoll.
///
/// `PetInventory` wraps the ordinary `Inventory`, which already owns a
/// paperdoll and all the slot-displacement rules — so a pet's armour reuses the
/// player's equip logic wholesale rather than growing a second copy. Java does
/// the same: `PetInventory extends Inventory`.
///
/// Toggling matches Java's `useEquippableItem`: clicking a worn item takes it
/// off.
pub(crate) fn equip_pet_item(world: &mut World, owner_oid: i32, pet_oid: i32, object_id: i32) {
    let World { data, objects, .. } = world;
    let Some(pi) = objects.get_component_mut::<crate::model::inventory::PetInventory>(&owner_oid)
    else {
        return;
    };
    let worn = pi.0.paperdoll_slot_of(object_id).is_some();
    if worn {
        pi.0.unequip_item(object_id);
    } else {
        pi.0.equip_item(
            &data.item_data,
            object_id,
            crate::model::inventory::OpenSlots::NONE,
        );
    }
    // Gear changes the pet's defences, so its stats and the client's view of
    // them both have to be rebuilt.
    recalculate_pet_stats(world, pet_oid);
    send_pet_item_list(world, owner_oid);
    // `PetInventory.refreshWeight` → `updateAndBroadcastStatus(1)`.
    super::update_and_broadcast_status(world, pet_oid, 1);
}

/// `Npc.INTERACTION_DISTANCE`-ish reach for a pet lifting an item — Java's
/// `thinkPickUp` uses `maybeMoveToPawn(target, 36)`, the same 36 units the
/// player path uses.
const PET_PICKUP_RANGE: f64 = 36.0;

/// `RequestPetGetItem` (0x98) — order the pet to fetch a ground item.
///
/// Every guard here is Java's, in Java's order, and each answers with
/// `ActionFailed` rather than a message except the hunger one. The
/// fort-siege combat-flag check has no counterpart (forts are off-chronicle);
/// the castle siege-guard *ticket* check does — a mercenary ticket lying in a
/// castle's grounds may not be pocketed by a pet.
pub(crate) fn handle_request_pet_get_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(owner_oid) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some(item_oid) = r.read_i32() else {
        return;
    };
    // `!player.hasPet()` — a servitor is not a pet and cannot fetch.
    let Some(pet_oid) = pet_of(world, owner_oid) else {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    };
    let Some(ground) = world
        .objects
        .get_component::<crate::model::components::commerce::GroundItem>(&item_oid)
        .cloned()
    else {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    };
    // `CastleManager.getCastle(item)` + `getSiegeGuardByItem(castle, item)` —
    // a mercenary posting ticket lying on castle ground stays where it was
    // dropped, pet or no pet.
    let on_castle_ticket = maybe_position(world, item_oid)
        .and_then(|p| world.data.zone_data.siege_castle_at(p.x, p.y, p.z))
        .is_some_and(|castle_id| {
            world
                .data
                .castle_siege_guards
                .by_item(castle_id, ground.item_id)
                .is_some()
        });
    if on_castle_ticket || crate::game_loop::siege::combat_flag::is_combat(ground.item_id) {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    }
    if helpers::is_dead(world, pet_oid) {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    }
    // `pet.isUncontrollable()` — a starved pet takes no orders, and this one
    // *does* get told why.
    if is_uncontrollable(world, pet_oid) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            server_packets::sm_ids::WHEN_YOUR_PETS_HUNGER_GAUGE_IS_AT_0_YOU_CANNOT_USE_YOUR_PET,
        );
        return;
    }

    // `setIntention(AI_INTENTION_PICK_UP, item)`: stop trailing the owner and
    // walk. The follow flag comes back when the errand ends, which is what
    // Java's `getFollowStatus()` save/restore around `doPickupItem` does.
    if let Some(l) = world.objects.get_component_mut::<ServitorOf>(&pet_oid) {
        l.following = false;
    }
    world.objects.add_components(
        &pet_oid,
        crate::model::components::summons::SummonPickup {
            item_object_id: item_oid,
        },
    );
    // Think once now so a pet already standing on the item lifts it without
    // waiting a tick — the same reason the player path thinks synchronously.
    pet_pickup_think(world, pet_oid);
}

/// The `SummonPickup` half of the summon think: walk, then lift.
///
/// Returns `true` while the errand is still running, which tells the caller to
/// skip the follow tick — an errand outranks trailing the owner.
pub(crate) fn pet_pickup_think(world: &mut World, pet_oid: i32) -> bool {
    let Some(order) = world
        .objects
        .get_component::<crate::model::components::summons::SummonPickup>(&pet_oid)
        .copied()
    else {
        return false;
    };
    let item_oid = order.item_object_id;
    // `checkTargetLost` — someone else lifted it, or it decayed.
    let gone = !world
        .objects
        .has_component::<crate::model::components::commerce::GroundItem>(&item_oid);
    if gone || helpers::is_dead(world, pet_oid) {
        end_pickup(world, pet_oid);
        return false;
    }
    let (Some(item_pos), Some(pet_pos)) = (
        maybe_position(world, item_oid),
        maybe_position(world, pet_oid),
    ) else {
        end_pickup(world, pet_oid);
        return false;
    };
    let dx = f64::from(item_pos.x - pet_pos.x);
    let dy = f64::from(item_pos.y - pet_pos.y);
    if (dx * dx + dy * dy).sqrt() > PET_PICKUP_RANGE {
        crate::game_loop::ai::move_npc_to(world, pet_oid, item_pos.x, item_pos.y, item_pos.z);
        return true;
    }
    end_pickup(world, pet_oid);
    pet_pickup_item(world, pet_oid, item_oid);
    false
}

/// Drop the errand and go back to trailing the owner (Java restores
/// `getFollowStatus()` after `doPickupItem`).
fn end_pickup(world: &mut World, pet_oid: i32) {
    world
        .objects
        .remove_component::<crate::model::components::summons::SummonPickup>(&pet_oid);
    if let Some(l) = world.objects.get_component_mut::<ServitorOf>(&pet_oid) {
        l.following = true;
    }
}

/// `Pet.doPickupItem` — the Essence pet lifts for its **owner**.
///
/// The loot rules are the owner's: drop protection and the owner check ask
/// with the owner, and the room is the owner's inventory (unless the owner's
/// party hands loot out). What the pet picks up goes to the owner, or through
/// the owner's party when its rule is not finders keepers; a herb is used by
/// the pet itself. Every line reaches the owner.
///
/// Kept from Java: the `PetItemList` after the add lists the pet's own bag,
/// which the pickup did not change.
fn pet_pickup_item(world: &mut World, pet_oid: i32, item_oid: i32) {
    use crate::model::components::commerce::GroundItem;
    use crate::network::server_packets::{SmParam, sm_ids};
    if helpers::is_dead(world, pet_oid) {
        return;
    }
    let Some(owner_oid) = super::owner_of(world, pet_oid) else {
        return;
    };
    let Some(client_id) = crate::game_loop::helpers::client_for_player(world, owner_oid) else {
        return;
    };
    // `setIntentionIdle()` and a `StopMove` to everyone around.
    world
        .objects
        .remove_component::<crate::model::components::space::Movement>(&pet_oid);
    if let Some(pos) = maybe_position(world, pet_oid) {
        crate::game_loop::net::broadcast::broadcast_including_self(
            world,
            pet_oid,
            &server_packets::stop_move(pet_oid, pos.x, pos.y, pos.z, pos.heading),
        );
    }
    let Some(g) = world
        .objects
        .get_component::<GroundItem>(&item_oid)
        .cloned()
    else {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        return;
    };
    if crate::game_loop::items::cursed_weapon::is_cursed_item(world, g.item_id) {
        crate::game_loop::helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
            &[SmParam::ItemName(g.item_id)],
        );
        return;
    }
    // `FortSiegeManager.isCombat`: a pet never lifts a Combat Flag.
    if crate::game_loop::siege::combat_flag::is_combat(g.item_id) {
        return;
    }
    // `getDropProtection().tryPickUp(pet)` asks with the owner.
    if !crate::game_loop::items::ground_items::try_pick_up(world, &g, owner_oid) {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        crate::game_loop::helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
            &[SmParam::ItemName(g.item_id)],
        );
        return;
    }
    let party = world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&owner_oid)
        .map(|r| r.0);
    let finders_keepers = |world: &World| {
        party.is_none_or(|pid| {
            world
                .parties
                .get(&pid)
                .is_some_and(|p| p.distribution == crate::model::party::LootRule::FindersKeepers)
        })
    };
    if finders_keepers(world)
        && !crate::game_loop::stats::weight::validate_capacity_item(world, owner_oid, g.item_id)
    {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOUR_PET_CANNOT_CARRY_ANY_MORE_ITEMS,
        );
        return;
    }
    // Loot protection, measured against the owner exactly as Java does.
    if g.owner_id != 0
        && world.tick < g.owner_until_tick
        && g.owner_id != owner_oid
        && !crate::game_loop::party::command_channel::is_in_looter_party(
            world, owner_oid, g.owner_id,
        )
    {
        let sm = if g.item_id == crate::data::item_data::ADENA_ID {
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1_ADENA,
                &[SmParam::Long(g.count)],
            )
        } else if g.count > 1 {
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S2_S1_S,
                &[SmParam::ItemName(g.item_id), SmParam::Long(g.count)],
            )
        } else {
            server_packets::system_message_with(
                sm_ids::YOU_HAVE_FAILED_TO_PICK_UP_S1,
                &[SmParam::ItemName(g.item_id)],
            )
        };
        crate::game_loop::helpers::send_action_failed(world, client_id);
        crate::game_loop::helpers::send_to_client(world, client_id, sm);
        return;
    }
    crate::game_loop::items::ground_items::pickup_me(world, pet_oid, item_oid);

    let herb = world
        .data
        .item_data
        .get(g.item_id)
        .is_some_and(|t| t.ex_immediate_effect);
    if herb {
        crate::game_loop::items::etc_item::use_picked_herb(world, pet_oid, g.item_id);
        super::lifetime::on_status_update(world, pet_oid);
        return;
    }
    let sm = if g.item_id == crate::data::item_data::ADENA_ID {
        server_packets::system_message_with(
            sm_ids::YOUR_GUARDIAN_HAS_PICKED_UP_S1_ADENA,
            &[SmParam::Long(g.count)],
        )
    } else if g.enchant > 0 {
        server_packets::system_message_with(
            sm_ids::YOUR_GUARDIAN_HAS_PICKED_UP_S1_S2,
            &[SmParam::Int(g.enchant), SmParam::ItemName(g.item_id)],
        )
    } else if g.count > 1 {
        server_packets::system_message_with(
            sm_ids::YOUR_GUARDIAN_HAS_PICKED_UP_S1_X_S2,
            &[SmParam::Long(g.count), SmParam::ItemName(g.item_id)],
        )
    } else {
        server_packets::system_message_with(
            sm_ids::YOUR_GUARDIAN_HAS_PICKED_UP_S1,
            &[SmParam::ItemName(g.item_id)],
        )
    };
    crate::game_loop::helpers::send_to_client(world, client_id, sm);
    // "If owner is in party and it is not finders keepers, distribute the
    // item instead of stealing it."
    match party {
        Some(pid) if !finders_keepers(world) => crate::game_loop::party::distribute_picked_item(
            world, pid, owner_oid, g.item_id, g.count, g.enchant,
        ),
        _ => {
            if inventory::add_ground_item(world, owner_oid, g.item_id, g.count, g.enchant).is_some()
            {
                send_pet_item_list(world, owner_oid);
            }
        }
    }
}

/// `PetInventory.validateCapacity(Item)`: a slot unless the pet already holds
/// a stack of it, and a herb never needs one; measured against
/// `Pet.getInventoryLimit()` (`MaximumSlotsForPet`).
pub(crate) fn pet_inventory_has_room(world: &World, owner_oid: i32, item_id: i32) -> bool {
    let Some(pi) = world
        .objects
        .get_component::<crate::model::inventory::PetInventory>(&owner_oid)
    else {
        return false;
    };
    let (stackable, herb) = world
        .data
        .item_data
        .get(item_id)
        .map_or((false, false), |t| (t.is_stackable, t.ex_immediate_effect));
    let slots = usize::from(!(stackable && pi.0.count_of(item_id) > 0) && !herb);
    pi.0.items().len() + slots <= world.cfg.npc.inventory_maximum_pet
}

/// `PetInventory.restore`'s validation pass: strip the equipped items whose
/// `<cond>` the summoned pet does not satisfy.
///
/// Java's `unEquipItemInSlot` here is silent — no message, no packet — because
/// the `PetItemList` that `summon_pet` sends next carries the corrected
/// paperdoll anyway.
fn unequip_items_this_pet_cannot_wear(world: &mut World, owner_oid: i32, pet_oid: i32) {
    let worn: Vec<(i32, i32)> = world
        .objects
        .get_component::<crate::model::inventory::PetInventory>(&owner_oid)
        .map(|pi| {
            pi.0.equipped_items()
                .iter()
                .map(|i| (i.object_id, i.item_id))
                .collect()
        })
        .unwrap_or_default();
    let failing: Vec<i32> = worn
        .into_iter()
        .filter(|&(_, item_id)| {
            world.data.item_data.get(item_id).is_some_and(|t| {
                !crate::game_loop::items::check_condition(world, pet_oid, t, false)
            })
        })
        .map(|(object_id, _)| object_id)
        .collect();
    if failing.is_empty() {
        return;
    }
    if let Some(pi) = world
        .objects
        .get_component_mut::<crate::model::inventory::PetInventory>(&owner_oid)
    {
        for object_id in failing {
            pi.0.unequip_item(object_id);
        }
    }
    recalculate_pet_stats(world, pet_oid);
}
