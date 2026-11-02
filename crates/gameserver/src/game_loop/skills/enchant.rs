//! Skill enchanting on Essence: the star enchant. `SkillEnchantData` lists
//! the enchantable skills, each with a star level; the player charges that
//! star's exp pool with items (`RequestExSkillEnchantCharge`), and
//! `RequestExEnchantSkill` (ex 0x0F) pays a flat 1000000 adena and rolls the
//! next sub-level (1001–1003) at the star table's odds. The legacy route
//! packets (`RequestExEnchantSkillInfo` 0x0E, `…InfoDetail` 0x43) still
//! answer from `EnchantSkillGroups`.
//!
//! Java quirks ported as written (dist is spec):
//! - The roll is `Rnd.get(100) <= chance` — a 50% step succeeds 51 times in
//!   100, and a step past the skill's max (odds 0) still succeeds 1 in 100.
//! - The charged exp never feeds the roll. A success empties the pool; a
//!   failure sets it to `90000 × tries` (capped at 900001) and counts the
//!   try, unless the pool already held more than 900000, which empties it.
//!   The star's `expOnFail` is never read.
//! - An unenchanted skill accepts any target sub-level: the +1 step check
//!   only runs once the skill has a sub-level.
//! - The charge's adena fee is the *last* accepted item's count × the star
//!   fee, not the sum, and the exp is credited before the destroy, whether
//!   the destroy goes through or not.

use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_sm_bare_to_client, send_sm_to_client, send_to_client};
use crate::game_loop::skills::replace::replacement_skill;
use crate::model::Player;
use crate::model::components::player::{PlayerVariables, SKILL_ENCHANT_STAR, SKILL_TRY_ENCHANT};
use crate::model::components::skills::{SkillBook, SkillEnchants};
use crate::network::server_packets;
use crate::world::World;
use commons::network::PacketReader;
use tracing::warn;

/// The flat fee `RequestExEnchantSkill` charges per try.
const ENCHANT_FEE: i64 = 1_000_000;

/// `SkillEnchantType` ordinals (Java enum order): NORMAL, BLESSED, UNTRAIN,
/// CHANGE, IMMORTAL.
const CHANGE: i32 = 3;
const TYPE_COUNT: i32 = 5;

/// The `EnchantSkillGroups` key for a type; UNTRAIN has no rows there.
fn type_name(t: i32) -> Option<&'static str> {
    match t {
        0 => Some("NORMAL"),
        1 => Some("BLESSED"),
        CHANGE => Some("CHANGE"),
        4 => Some("IMMORTAL"),
        _ => None,
    }
}

/// `RequestExEnchantSkill.runImpl`'s busy-state refusals, transaction-only:
/// `isAllowedToEnchantSkills()` (transformed / attack stance / casting /
/// aboard a boat), `isSellingBuffs()`, `isInOlympiadMode()` and
/// `getPrivateStoreType() != NONE`. Java's remaining
/// `isAllowedToEnchantSkills` leg, the subclass lock, has no port
/// equivalent: a subclass change completes within its own tick, so no
/// packet can arrive mid-change.
fn busy_for_enchant(world: &World, object_id: i32) -> bool {
    let transformed_or_selling = world
        .objects
        .get_component::<Player>(&object_id)
        .is_none_or(|p| p.transform_id != 0 || p.selling_buffs);
    transformed_or_selling
        || world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&object_id)
        || world
            .objects
            .has_component::<crate::model::boat::InVehicle>(&object_id)
        || world
            .objects
            .has_component::<crate::model::components::commerce::PrivateStore>(&object_id)
        || world
            .objects
            .has_component::<crate::model::components::commerce::PrivateBuyStore>(&object_id)
        || crate::game_loop::combat::has_attack_stance(world, object_id)
        || crate::game_loop::olympiad::in_match(world, object_id)
}

/// `RequestExEnchantSkillInfo` (ex 0x0E: `d skillId, h level, h sub`) — the
/// window asking which routes a known skill can take → `ExEnchantSkillInfo`.
/// Essence comments out the class gate; the skill and the known one are
/// read through the replacement, the routes off the id as sent.
pub(crate) fn handle_request_enchant_skill_info(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let mut r = PacketReader::new(ex_body);
    let (Some(skill_id), Some(level), Some(sub)) = (r.read_i32(), r.read_i16(), r.read_i16())
    else {
        return;
    };
    let (level, sub) = (level as i32, sub as i32);
    if skill_id <= 0 || level <= 0 || sub < 0 {
        return;
    }
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let replaced_id = replacement_skill(world, object_id, skill_id);
    if world
        .data
        .skill_data
        .get_enchanted(replaced_id, level, sub)
        .is_none()
    {
        return;
    }
    let routes = world.data.skill_data.enchant_routes(skill_id, level);
    if routes.is_empty() {
        return;
    }
    let route_starts: Vec<i32> = routes.iter().map(|&(first, _)| first).collect();
    if known_skill(world, object_id, replaced_id) != Some((level, sub)) {
        return;
    }
    let max_enchant = world.data.enchant_skill_groups.len() as i32;
    let pkt = crate::network::enter_world::ex_enchant_skill_info(
        replaced_id,
        level,
        sub,
        sub,
        &route_starts,
        max_enchant,
    );
    send_to_client(world, client_id, pkt);
}

/// The `d type, d skillId, h level, h sub` body both enchant requests carry,
/// with the two shorts widened to `i32` and the request sanity-checked: an
/// out-of-range enchant type, a non-positive skill or level, or a negative sub
/// is a malformed packet and yields `None`.
fn read_enchant_request(ex_body: &[u8]) -> Option<(i32, i32, i32, i32)> {
    let mut r = PacketReader::new(ex_body);
    let ty = r.read_i32()?;
    let skill_id = r.read_i32()?;
    let level = r.read_i16()?;
    let sub = r.read_i16()?;
    let (level, sub) = (level as i32, sub as i32);
    if skill_id <= 0 || level <= 0 || sub < 0 || !(0..TYPE_COUNT).contains(&ty) {
        return None;
    }
    Some((ty, skill_id, level, sub))
}

/// `RequestExEnchantSkillInfoDetail` (ex 0x43: `d type, d skillId, h level,
/// h sub`) — the cost preview for one step → `ExEnchantSkillInfoDetail`.
pub(crate) fn handle_request_enchant_skill_info_detail(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some((ty, skill_id, level, sub)) = read_enchant_request(ex_body) else {
        return;
    };
    let Some(name) = type_name(ty) else { return };
    let Some(cost) = world.data.enchant_skill_groups.cost_for(sub % 1000) else {
        return;
    };
    let sp = cost.sp.get(name).copied().unwrap_or(0);
    let chance = cost.chance.get(name).copied().unwrap_or(100);
    let items: Vec<(i32, i64)> = cost.items.get(name).cloned().unwrap_or_default();
    let pkt = crate::network::enter_world::ex_enchant_skill_info_detail(
        ty, skill_id, level, sub, sp, chance, &items,
    );
    send_to_client(world, client_id, pkt);
}

/// The player's known (level, sub) for a skill id.
fn known_skill(world: &World, object_id: i32, skill_id: i32) -> Option<(i32, i32)> {
    let level = world
        .objects
        .get_component::<SkillBook>(&object_id)?
        .0
        .get(&skill_id)
        .copied()?;
    let sub = world
        .objects
        .get_component::<SkillEnchants>(&object_id)
        .and_then(|e| e.0.get(&skill_id).copied())
        .unwrap_or(0);
    Some((level, sub))
}

/// `Player.getSkillEnchantExp(star)`.
fn star_exp(world: &World, object_id: i32, star: i32) -> i32 {
    world
        .objects
        .get_component::<PlayerVariables>(&object_id)
        .map_or(0, |v| v.get_int(&format!("{SKILL_ENCHANT_STAR}{star}"), 0))
}

/// `Player.getSkillTryEnchant(star)` (1 when unset).
fn star_tries(world: &World, object_id: i32, star: i32) -> i32 {
    world
        .objects
        .get_component::<PlayerVariables>(&object_id)
        .map_or(1, |v| v.get_int(&format!("{SKILL_TRY_ENCHANT}{star}"), 1))
}

/// `setSkillEnchantExp` / `setSkillTryEnchant`, either left alone on `None`.
fn set_star(world: &mut World, object_id: i32, star: i32, exp: Option<i32>, tries: Option<i32>) {
    let Some(vars) = world
        .objects
        .get_component_mut::<PlayerVariables>(&object_id)
    else {
        return;
    };
    if let Some(exp) = exp {
        vars.set_int(&format!("{SKILL_ENCHANT_STAR}{star}"), exp);
    }
    if let Some(tries) = tries {
        vars.set_int(&format!("{SKILL_TRY_ENCHANT}{star}"), tries);
    }
}

/// `new ExSkillEnchantInfo(skill, player)` for `(skill_id, sub)`. Java
/// throws for a skill `SkillEnchantData` doesn't list or a star it has no
/// row for; nothing is sent then.
fn send_skill_enchant_info(world: &World, client_id: u32, object_id: i32, skill_id: i32, sub: i32) {
    let data = &world.data.skill_enchant;
    let Some(star) = data
        .skill_enchant(skill_id)
        .and_then(|e| data.star(e.star_level))
    else {
        return;
    };
    let pkt = crate::network::enter_world::ex_skill_enchant_info(
        skill_id,
        sub,
        star_exp(world, object_id, star.level),
        star.exp_max,
        data.chance(skill_id, sub),
    );
    send_to_client(world, client_id, pkt);
}

/// `RequestExSkillEnchantInfo` (ex 0x273: `d skillId, d level, d sub`) →
/// `ExSkillEnchantInfo` for the skill as sent, known or not.
pub(crate) fn handle_request_skill_enchant_info(world: &mut World, client_id: u32, ex_body: &[u8]) {
    let mut r = PacketReader::new(ex_body);
    let (Some(skill_id), Some(level), Some(sub)) = (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if !world.data.skill_enchant.is_enchantable(skill_id) {
        warn!("Skill does not exist at SkillEnchantData id-{skill_id}");
        return;
    }
    if world
        .data
        .skill_data
        .get_enchanted(skill_id, level, sub)
        .is_some()
    {
        send_skill_enchant_info(world, client_id, object_id, skill_id, sub);
    }
}

/// `RequestExSkillEnchantCharge` (ex 0x274: `d skillId, d level, d sub,
/// d count, count × (d objectId, q count)`) — feed items into the skill's
/// star pool. Each listed item worth exp at that star (and not of a higher
/// star) is destroyed for its exp; the pool is capped at the star's
/// `expMax`, and the adena fee is paid at the end.
pub(crate) fn handle_request_skill_enchant_charge(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    use server_packets::sm_ids;

    let mut r = PacketReader::new(ex_body);
    let (Some(skill_id), Some(level), Some(sub), Some(size)) =
        (r.read_i32(), r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let mut charges = Vec::new();
    for _ in 0..size.max(0) {
        let (Some(object_id), Some(count)) = (r.read_i32(), r.read_i64()) else {
            return;
        };
        if count > 0 {
            charges.push((object_id, count));
        }
    }
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if world
        .data
        .skill_data
        .get_enchanted(skill_id, level, sub)
        .is_none()
    {
        return;
    }
    let data = &world.data.skill_enchant;
    let Some(star) = data
        .skill_enchant(skill_id)
        .and_then(|e| data.star(e.star_level))
    else {
        return;
    };
    let mut cur_exp = star_exp(world, object_id, star.level);
    let mut fee_adena = 0;
    for (item_oid, count) in charges {
        let Some(item_id) = inventory::item_id_of(world, object_id, item_oid) else {
            warn!("RequestExSkillEnchantCharge: {object_id} charged a missing item {item_oid}");
            continue;
        };
        let Some(item_exp) = world.data.skill_enchant.enchant_item(star.level, item_id) else {
            warn!("RequestExSkillEnchantCharge: {object_id} charged unlisted item {item_id}");
            continue;
        };
        fee_adena = count * star.fee_adena;
        if inventory::adena(world, object_id) < fee_adena {
            send_sm_bare_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
            send_to_client(
                world,
                client_id,
                crate::network::enter_world::ex_skill_enchant_charge(skill_id, 0),
            );
            return;
        }
        if item_exp.star_level <= star.level {
            cur_exp += item_exp.exp * count as i32;
            inventory::destroy_item_with_message(world, client_id, object_id, item_oid, count);
        } else {
            warn!(
                "RequestExSkillEnchantCharge: {object_id} charged item {item_id} of star {} into star {}",
                item_exp.star_level, star.level
            );
        }
    }
    set_star(
        world,
        object_id,
        star.level,
        Some(star.exp_max.min(cur_exp)),
        None,
    );
    inventory::destroy_item_by_item_id(
        world,
        client_id,
        object_id,
        crate::data::item_data::ADENA_ID,
        fee_adena,
        true,
    );
    send_to_client(
        world,
        client_id,
        crate::network::enter_world::ex_skill_enchant_charge(skill_id, 0),
    );
    send_skill_enchant_info(world, client_id, object_id, skill_id, sub);
}

/// `RequestExEnchantSkill` (ex 0x0F: `d type, d skillId, h level, h sub`) —
/// the star enchant transaction: validate the step, pay the flat fee, roll
/// the star table's odds, apply.
pub(crate) fn handle_request_enchant_skill(world: &mut World, client_id: u32, ex_body: &[u8]) {
    use server_packets::{SmParam, sm_ids};

    let Some((ty, sent_id, level, target_sub)) = read_enchant_request(ex_body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if busy_for_enchant(world, object_id) {
        return;
    }
    let skill_id = replacement_skill(world, object_id, sent_id);
    let Some((known_level, cur_sub)) = known_skill(world, object_id, skill_id) else {
        return;
    };
    if !world.data.skill_enchant.is_enchantable(skill_id) || known_level != level {
        return;
    }
    // Step validation: CHANGE must stay on the same step of another route;
    // everything else advances by exactly 1. An unenchanted skill skips it.
    if cur_sub > 0 {
        if ty == CHANGE {
            if (target_sub % 1000) != (cur_sub % 1000) {
                warn!(
                    "RequestExEnchantSkill: {object_id} sent sub level group {} for skill {sent_id}, expected {}",
                    target_sub % 1000,
                    cur_sub % 1000
                );
                return;
            }
        } else if cur_sub + 1 != target_sub {
            warn!(
                "RequestExEnchantSkill: {object_id} sent sub level {target_sub} for skill {sent_id}, expected {}",
                cur_sub + 1
            );
            return;
        }
    }
    let data = &world.data.skill_enchant;
    let Some(star) = data
        .skill_enchant(skill_id)
        .and_then(|e| data.star(e.star_level))
    else {
        warn!("RequestExEnchantSkill: skill {skill_id} has no star");
        return;
    };
    if inventory::adena(world, object_id) < ENCHANT_FEE {
        return;
    }
    inventory::destroy_item_by_item_id(
        world,
        client_id,
        object_id,
        crate::data::item_data::ADENA_ID,
        ENCHANT_FEE,
        true,
    );

    let chance = world.data.skill_enchant.chance(skill_id, cur_sub);
    let mut sub_now = cur_sub;
    if world.roll(100) <= chance {
        // Java's `getSkill` of a step that doesn't exist is null and the
        // packet throws here, after the fee.
        if world
            .data
            .skill_data
            .get_enchanted(skill_id, level, target_sub)
            .is_none()
        {
            return;
        }
        // Java `Config.LOG_SKILL_ENCHANTS`: successes only.
        if world.cfg.general.log_skill_enchants {
            let char_name = world
                .objects
                .get_component::<Player>(&object_id)
                .map(|p| p.name.clone());
            commons::audit::record(
                commons::audit::Category::Enchant,
                serde_json::json!({
                    "kind": "skill",
                    "result": "success",
                    "char_name": char_name,
                    "oid": object_id,
                    "skill_id": skill_id,
                    "level": level,
                    "sub_level": target_sub,
                }),
            );
        }
        // Java carries the running cooldown over to the new sub-level
        // (`addTimeStamp(enchantedSkill, reuse)`); the port's reuse key
        // ignores the sub-level, so it stays as it is.
        if let Some(ench) = world.objects.get_component_mut::<SkillEnchants>(&object_id) {
            if target_sub > 0 {
                ench.0.insert(skill_id, target_sub);
            } else {
                ench.0.remove(&skill_id);
            }
        }
        sub_now = target_sub;
        send_sm_to_client(
            world,
            client_id,
            sm_ids::SKILL_ENCHANT_WAS_SUCCESSFUL_S1_HAS_BEEN_ENCHANTED,
            &[SmParam::SkillName {
                id: skill_id,
                level: 1,
            }],
        );
        send_to_client(
            world,
            client_id,
            crate::network::enter_world::ex_enchant_skill_result(true),
        );
        set_star(world, object_id, star.level, Some(0), Some(1));
    } else {
        send_to_client(
            world,
            client_id,
            crate::network::enter_world::ex_enchant_skill_result(false),
        );
        let cur_exp = star_exp(world, object_id, star.level);
        if cur_exp > 900_000 {
            set_star(world, object_id, star.level, Some(0), None);
        } else {
            let tries = star_tries(world, object_id, star.level);
            set_star(
                world,
                object_id,
                star.level,
                Some(900_001.min(90_000 * tries)),
                Some(tries + 1),
            );
        }
    }

    send_skill_enchant_info(world, client_id, object_id, skill_id, sub_now);
    // `updateShortcuts(id, level, subLevel)`: the port's shortcuts carry no
    // sub-level, so only the level is rewritten.
    crate::game_loop::client::shortcuts::update_skill_shortcuts(world, object_id, skill_id, level);
    crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
    refresh_skill_list(world, object_id);
}

/// Java's `removeSkill` + `addSkill` of the `(skill_id, level, sub)` variant:
/// the old skill's effects come off, the book takes the level, the enchant
/// map the sub-level, and the passives are re-pumped. A variant the data
/// lacks is `addSkill(null)`, a no-op, so the skill is simply gone.
fn swap_skill_variant(world: &mut World, object_id: i32, skill_id: i32, level: i32, sub: i32) {
    crate::game_loop::skills::remove_player_skill(world, object_id, skill_id);
    if world
        .data
        .skill_data
        .get_enchanted(skill_id, level, sub)
        .is_none()
    {
        return;
    }
    if let Some(book) = world.objects.get_component_mut::<SkillBook>(&object_id) {
        book.0.insert(skill_id, level);
    }
    if let Some(ench) = world.objects.get_component_mut::<SkillEnchants>(&object_id) {
        if sub > 0 {
            ench.0.insert(skill_id, sub);
        } else {
            ench.0.remove(&skill_id);
        }
    }
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, object_id);
}

/// The three guaranteed-enchant coupons, for +1, +2 and +3.
const GUARANTEE_COUPONS: [i32; 3] = [100678, 100679, 100680];
/// The adena fee every extraction pays.
const EXTRACT_FEE_ADENA: i64 = 3_000_000;

/// `RequestExtractSkillEnchant` (ex 0x2AE: `d skillId, d level, d sub,
/// d commissionItemId`) — trade a +1/+2/+3 for its guaranteed coupon: the
/// L-Coin commission by step (35280 / 97020 / 308600) plus 3000000 adena.
///
/// Ported as written: the commission item is whatever id the client sends,
/// any other sub-level pays the +3 commission for one adena, and the skill
/// goes back to the packet's level, not the known one.
pub(crate) fn handle_request_extract_skill_enchant(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    use server_packets::{SmParam, sm_ids};

    let mut r = PacketReader::new(ex_body);
    let (Some(skill_id), Some(level), Some(sub), Some(coin_id)) =
        (r.read_i32(), r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let (fee, reward_id) = match sub {
        1001 => (35_280, GUARANTEE_COUPONS[0]),
        1002 => (97_020, GUARANTEE_COUPONS[1]),
        1003 => (308_600, GUARANTEE_COUPONS[2]),
        _ => (308_600, crate::data::item_data::ADENA_ID),
    };
    let refuse = |world: &World, why: &str| {
        warn!("RequestExtractSkillEnchant: {object_id} {why} (skill {skill_id})");
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_ENCHANTMENT_CANNOT_BE_EXTRACTED,
        );
    };
    if world.data.item_data.get(reward_id).is_none() {
        refuse(world, "has no reward item");
        return;
    }
    if world
        .data
        .skill_data
        .get_enchanted(skill_id, level, sub)
        .is_none()
    {
        refuse(world, "asked for a skill that does not exist");
        return;
    }
    let Some((_, known_sub)) = known_skill(world, object_id, skill_id) else {
        refuse(world, "does not know the skill");
        return;
    };
    if known_sub != sub {
        refuse(world, "knows a different sub-level");
        return;
    }
    let coins = inventory::count_of(world, object_id, coin_id);
    if coins < fee {
        send_sm_bare_to_client(world, client_id, sm_ids::NOT_ENOUGH_L2_COINS);
        return;
    }
    if inventory::adena(world, object_id) < EXTRACT_FEE_ADENA {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
        return;
    }
    if !crate::game_loop::stats::weight::validate_capacity(world, object_id, 1) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::UNABLE_TO_EXTRACT_BECAUSE_INVENTORY_IS_FULL,
        );
        return;
    }
    if crate::game_loop::combat::has_attack_stance(world, object_id) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::UNABLE_TO_EXTRACT_WHILE_IN_COMBAT_MODE,
        );
        return;
    }
    inventory::destroy_item_by_item_id(
        world,
        client_id,
        object_id,
        crate::data::item_data::ADENA_ID,
        EXTRACT_FEE_ADENA,
        true,
    );
    let mut result = 1;
    if inventory::destroy_item_by_item_id(world, client_id, object_id, coin_id, fee, true) {
        swap_skill_variant(world, object_id, skill_id, level, 0);
        refresh_skill_list(world, object_id);
        crate::game_loop::client::shortcuts::update_skill_shortcuts(
            world, object_id, skill_id, level,
        );
        inventory::give_item_with_earned_message(world, client_id, object_id, reward_id, 1);
        send_sm_to_client(
            world,
            client_id,
            sm_ids::EXTRACTED_S1_S2_SUCCESSFULLY,
            &[SmParam::ItemName(reward_id), SmParam::Text("x1".into())],
        );
        result = 0;
    }
    send_to_client(
        world,
        client_id,
        crate::network::enter_world::ex_extract_skill_enchant(result, skill_id, level, sub),
    );
}

/// `RequestSkillEnchantConfirm` (ex 0x2AF: `d skillId, d couponId,
/// d commissionItemId`) — spend a guaranteed coupon: the known skill jumps
/// to the coupon's step for an L-Coin commission (15120 / 41580 / 132300)
/// and 1/2/3 million adena.
///
/// Ported as written: nothing checks the skill is enchantable or the coupon
/// is one of the three (any other item resets the skill to +0 at the +3
/// price), the commission item is whatever id the client sends, and the
/// adena is paid even when the destroys fail.
pub(crate) fn handle_request_skill_enchant_confirm(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    use server_packets::sm_ids;

    let mut r = PacketReader::new(ex_body);
    let (Some(skill_id), Some(coupon_id), Some(coin_id)) =
        (r.read_i32(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let (fee, sub, fee_adena) = match GUARANTEE_COUPONS.iter().position(|&c| c == coupon_id) {
        Some(0) => (15_120, 1001, 1_000_000),
        Some(1) => (41_580, 1002, 2_000_000),
        _ => (
            132_300,
            if coupon_id == GUARANTEE_COUPONS[2] {
                1003
            } else {
                0
            },
            3_000_000,
        ),
    };
    if inventory::count_of(world, object_id, coupon_id) <= 0 {
        warn!("RequestSkillEnchantConfirm: {object_id} has no coupon {coupon_id}");
        return;
    }
    let Some((level, _)) = known_skill(world, object_id, skill_id) else {
        warn!("RequestSkillEnchantConfirm: {object_id} does not know skill {skill_id}");
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_ENCHANTMENT_CANNOT_BE_EXTRACTED,
        );
        return;
    };
    let coins = inventory::count_of(world, object_id, coin_id);
    if coins < fee {
        send_sm_bare_to_client(world, client_id, sm_ids::NOT_ENOUGH_L2_COINS);
        return;
    }
    if inventory::adena(world, object_id) < fee_adena {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
        return;
    }
    inventory::destroy_item_by_item_id(
        world,
        client_id,
        object_id,
        crate::data::item_data::ADENA_ID,
        fee_adena,
        true,
    );
    let mut result = 1;
    if inventory::destroy_item_by_item_id(world, client_id, object_id, coin_id, fee, true)
        && inventory::destroy_item_by_item_id(world, client_id, object_id, coupon_id, 1, true)
    {
        swap_skill_variant(world, object_id, skill_id, level, sub);
        refresh_skill_list(world, object_id);
        crate::game_loop::client::shortcuts::update_skill_shortcuts(
            world, object_id, skill_id, level,
        );
        result = 0;
    }
    send_to_client(
        world,
        client_id,
        crate::network::enter_world::ex_request_skill_enchant_confirm(result, skill_id, level, sub),
    );
}
