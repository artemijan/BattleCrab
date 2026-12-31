//! Alchemy, the Ertheia's craft: Java's `clientpackets/alchemy`. The skills
//! turn potions into better ones; the Alchemy Cube melts anything with a price
//! down to Air Stones.

use crate::game_loop::character::inventory::{self, added_changes, send_inventory_update};
use crate::game_loop::helpers::{
    is_gm, player, player_race, send_sm_bare_to_client, send_to_client,
};
use crate::game_loop::skills::cast::known_skill_level;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::stats::weight::{validate_capacity, validate_weight};
use crate::game_loop::world::World;
use commons::network::PacketReader;
use commons::number::ToNumber;
use data::enums::Race;
use data::model::inventory::Inventory;
use network::server_packets::{self, CubeOutcome, CubeShare, sm_ids};

const ALCHEMY_CUBE: i32 = 17943;
/// The flash when a Tempest Stone comes with the Air Stones.
const CUBE_LUCK: (i32, i32) = (17966, 1);
const AIR_STONE: i32 = 39461;
const TEMPEST_STONE: i32 = 39592;
const ELCYUM_CRYSTAL: i32 = 36514;
const CUBE_SLOTS: i32 = 4;
const CUBE_MOST: i64 = 10_000;

fn is_ertheia(world: &World, oid: i32) -> bool {
    player_race(world, oid) == Some(Race::Ertheia)
}

/// What nobody does alchemy during.
fn busy(world: &World, oid: i32) -> Option<i16> {
    if crate::game_loop::combat::has_attack_stance(world, oid) {
        Some(sm_ids::YOU_CANNOT_USE_ALCHEMY_DURING_BATTLE)
    } else if player(world, oid).is_some_and(|p| p.store_type != 0) {
        Some(sm_ids::YOU_CANNOT_USE_ALCHEMY_WHILE_TRADING_OR_USING_A_PRIVATE_STORE_OR_SHOP)
    } else if crate::game_loop::helpers::is_dead(world, oid) {
        Some(sm_ids::YOU_CANNOT_USE_ALCHEMY_WHILE_DEAD)
    } else if crate::game_loop::skills::abnormal::is_movement_disabled(world, oid) {
        Some(sm_ids::YOU_CANNOT_USE_ALCHEMY_WHILE_IMMOBILE)
    } else {
        None
    }
}

/// `RequestAlchemySkillList` (ex 0x100).
pub(crate) fn handle_skill_list(world: &World, client_id: u32) {
    if let Some(oid) = world.player_oid(client_id)
        && is_ertheia(world, oid)
    {
        crate::game_loop::skills::acquire::send_alchemy_skill_list(world, oid);
    }
}

/// `RequestAlchemyConversion` (ex 0x102): `times` tries of one skill.
pub(crate) fn handle_conversion(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(times), Some(_), Some(skill_id), Some(level)) =
        (r.read_i32(), r.read_i16(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(oid) = world
        .player_oid(client_id)
        .filter(|&oid| is_ertheia(world, oid))
    else {
        return;
    };
    let (made, spoiled) = match convert(world, client_id, oid, i64::from(times), (skill_id, level))
    {
        Ok(counts) => counts,
        Err(message) => {
            if let Some(message) = message {
                send_sm_bare_to_client(world, client_id, message);
            }
            (0, 0)
        }
    };
    send_to_client(
        world,
        client_id,
        server_packets::ex_alchemy_conversion(made, spoiled),
    );
}

/// How many tries succeeded and how many failed.
fn convert(
    world: &mut World,
    client_id: u32,
    oid: i32,
    times: i64,
    (skill_id, level): (i32, i32),
) -> Result<(i32, i32), Option<i16>> {
    if times < 1 {
        return Err(None);
    }
    if let Some(message) = busy(world, oid) {
        return Err(Some(message));
    }
    // F261: Java converted by any recipe, known or not.
    if known_skill_level(world, oid, skill_id).is_none_or(|known| known < level) {
        return Err(None);
    }
    let craft = world
        .data
        .alchemy
        .get(skill_id, level)
        .cloned()
        .ok_or(None)?;
    let short = world
        .objects
        .get_component::<Inventory>(&oid)
        .is_none_or(|bag| {
            craft
                .ingredients
                .iter()
                .any(|&(id, count)| bag.count_of(id) < count.saturating_mul(times))
        });
    if short {
        return Err(Some(sm_ids::NOT_ENOUGH_INGREDIENTS));
    }

    let mut made = 0;
    for _ in 0..times {
        if world.roll(100).to_f32() < craft.chance() {
            made += 1;
        }
    }
    let spoiled = times - made;
    // Java's count: a slot for each of the two that stacks, held already or not,
    // and one for every try that gives what does not.
    let (mut weight, mut slots) = (0i64, 0i64);
    for ((item, _), tries) in [(craft.on_success, made), (craft.on_failure, spoiled)] {
        if let Some(t) = world.data.item_data.get(item) {
            weight = weight.saturating_add(i64::from(t.weight).saturating_mul(tries));
            slots = slots.saturating_add(if t.is_stackable { 1 } else { tries });
        }
    }
    if !validate_weight(world, oid, weight) || !validate_capacity(world, oid, slots) {
        return Err(Some(
            sm_ids::THERE_IS_NOT_ENOUGH_INVENTORY_SPACE_PLEASE_MAKE_MORE_ROOM_AND_TRY_AGAIN,
        ));
    }
    for &(item, count) in &craft.ingredients {
        inventory::take_items(world, client_id, oid, item, count * times);
    }
    for ((item, count), tries) in [(craft.on_success, made), (craft.on_failure, spoiled)] {
        if tries > 0
            && let Some(added) =
                inventory::add_inventory_item_tracked(world, oid, item, count * tries)
        {
            let changes = added_changes(world, oid, &added);
            send_inventory_update(world, oid, &changes);
            crate::game_loop::quests::notify_item_create(world, client_id, oid, item);
        }
    }
    Ok((made.to_i32(), spoiled.to_i32()))
}

/// `RequestAlchemyTryMixCube` (ex 0x101).
///
/// `readImpl`: a line count outside 1–4 leaves the list empty, which runs on
/// to `FAIL_ITEM_WRONG` (no air stones); an item count outside 1–10000 sets
/// the list to `null`, so `runImpl` dies on it after the busy and skill
/// checks with no answer (`items` is `None` here).
pub(crate) fn handle_mix_cube(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some(lines) = r.read_i32() else {
        return;
    };
    let mut items: Option<Vec<(i32, i64)>> = Some(Vec::new());
    if (1..=CUBE_SLOTS).contains(&lines) {
        for _ in 0..lines {
            let (Some(id), Some(count)) = (r.read_i32(), r.read_i64()) else {
                return;
            };
            if !(1..=CUBE_MOST).contains(&count) {
                items = None;
                break;
            }
            if let Some(list) = items.as_mut() {
                list.push((id, count));
            }
        }
    }
    let Some(oid) = world
        .player_oid(client_id)
        .filter(|&oid| is_ertheia(world, oid))
    else {
        return;
    };
    if let Some(message) = busy(world, oid) {
        send_sm_bare_to_client(world, client_id, message);
        return;
    }
    let (outcome, shares) = match mix(world, client_id, oid, items.as_deref()) {
        Ok(shares) => (CubeOutcome::SuccessNormal, shares),
        // An object id the bag does not hold: Java returns with no answer.
        Err(None) => return,
        Err(Some((outcome, message))) => {
            if let Some(message) = message {
                send_sm_bare_to_client(world, client_id, message);
            }
            (outcome, Vec::new())
        }
    };
    send_to_client(
        world,
        client_id,
        server_packets::ex_try_mix_cube(outcome, &shares),
    );
}

type CubeRefusal = (CubeOutcome, Option<i16>);

/// What the items are worth and how many of them are Elcyum Crystals.
/// `Err(None)` is Java's silent return (an item the bag does not hold).
fn appraise(
    world: &World,
    oid: i32,
    items: &[(i32, i64)],
) -> Result<(i64, i64), Option<CubeRefusal>> {
    const WRONG: CubeRefusal = (CubeOutcome::FailItemWrong, None);
    let bag = world.objects.get_component::<Inventory>(&oid).ok_or(None)?;
    let (mut price, mut elcyum) = (0i64, 0i64);
    for (i, &(item_oid, count)) in items.iter().enumerate() {
        // F261: the same stack in two slots passed, and broke off half way
        // with the first lot gone.
        if items[..i].iter().any(|&(other, _)| other == item_oid) {
            return Err(Some(WRONG));
        }
        let item = bag.by_object_id(item_oid).ok_or(None)?;
        if item.count < count {
            return Err(Some(WRONG));
        }
        let worth = world
            .data
            .item_data
            .get(item.item_id)
            .map_or(0, |t| t.price);
        if worth == 0 {
            return Err(Some((WRONG.0, Some(sm_ids::THIS_ITEM_CANNOT_BE_COMBINED))));
        }
        if item.enchant_level > 0 || item.is_augmented() {
            return Err(Some((
                WRONG.0,
                Some(sm_ids::YOU_CANNOT_COMBINE_ITEMS_THAT_HAVE_BEEN_ENCHANTED_OR_AUGMENTED),
            )));
        }
        // Java's `long` sum wraps; here a total too big to count is refused.
        price = worth
            .checked_mul(count)
            .and_then(|line| line.checked_add(price))
            .ok_or(Some(WRONG))?;
        if item.item_id == ELCYUM_CRYSTAL {
            elcyum = count;
        } else if i == 3 {
            // The fourth place is the crystal's.
            return Err(Some(WRONG));
        }
    }
    Ok((price, elcyum))
}

/// `MagicSkillUse(player, ALCHEMY_CUBE_RANDOM_SUCCESS, 500, 1500)`.
fn flash(world: &World, oid: i32) {
    let Some((p, pos)) = player(world, oid).zip(maybe_position(world, oid)) else {
        return;
    };
    let target = (oid, pos.x, pos.y, pos.z);
    let ground = world
        .objects
        .get_component::<data::model::components::space::GroundSkillTarget>(&oid)
        .map(|g| (g.x, g.y, g.z));
    let packet = server_packets::magic_skill_use(
        p,
        &pos,
        target,
        ground,
        CUBE_LUCK.0,
        CUBE_LUCK.1,
        500,
        -1,
        1500,
    );
    crate::game_loop::net::broadcast::broadcast_including_self(world, oid, &packet);
}

fn mix(
    world: &mut World,
    client_id: u32,
    oid: i32,
    items: Option<&[(i32, i64)]>,
) -> Result<Vec<(CubeShare, i32, i64)>, Option<CubeRefusal>> {
    if known_skill_level(world, oid, ALCHEMY_CUBE).is_none() && !is_gm(world, oid) {
        return Err(Some((CubeOutcome::FailSkillWrong, None)));
    }
    // Java's `null` list: the first loop throws.
    let items = items.ok_or(None)?;
    let (price, elcyum) = appraise(world, oid, items)?;
    if price < 0 {
        return Err(Some((CubeOutcome::FailItemWrong, None)));
    }
    // `(int) Math.floor((itemsPrice / 5000) * (size < 3 ? 0.3f : 0.5f))`: a
    // float product, and the `(int)` cast saturates.
    let share: f32 = if items.len() < 3 { 0.3 } else { 0.5 };
    let mut stones: i32 = ((price / 5000).to_f32() * share).floor().to_i32();
    if stones <= 0 {
        return Err(Some((CubeOutcome::FailItemWrong, None)));
    }
    let mut changes = Vec::new();
    for &(item_oid, count) in items {
        changes.extend(crate::game_loop::items::destroy_item_by_object_id(
            world, oid, item_oid, count,
        ));
    }
    send_inventory_update(world, oid, &changes);

    let mut shares = Vec::new();
    if elcyum > 0 && world.roll(100) < 50 {
        flash(world, oid);
        inventory::give_item_with_earned_message(world, client_id, oid, TEMPEST_STONE, 1);
        crate::game_loop::quests::notify_item_create(world, client_id, oid, TEMPEST_STONE);
        shares.push((CubeShare::Extra, TEMPEST_STONE, 1));
    }
    // One in a hundred for every thousand crystals.
    let bonus = world.roll_f64() * 100.0 < (elcyum / 1000).to_f64();
    if bonus {
        // `airStonesCount *= Math.min(elcyumCrystals, 2)`: Java narrows the
        // long product to an `int` and wraps; the port stops at the most.
        stones = (i64::from(stones) * elcyum.min(2)).to_i32();
    }
    let stones = i64::from(stones);
    inventory::give_item_with_earned_message(world, client_id, oid, AIR_STONE, stones);
    crate::game_loop::quests::notify_item_create(world, client_id, oid, AIR_STONE);
    let share = if bonus {
        CubeShare::Bonus
    } else {
        CubeShare::Normal
    };
    shares.push((share, AIR_STONE, stones));
    Ok(shares)
}
