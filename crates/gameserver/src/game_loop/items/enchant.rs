//! Enchant scroll flow (Java `EnchantScrolls` item handler +
//! `RequestExAddEnchantScrollItem` / `RequestExTryToPutEnchantTargetItem` /
//! `RequestExTryToPutEnchantSupportItem` / `RequestExRemoveEnchantSupportItem` /
//! `RequestExCancelEnchantItem` / `RequestEnchantItem`), as Essence has them.
//! Built on the [`EnchantData`](crate::data::enchant_data::EnchantData) chance
//! engine.
//!
//! Sequence: double-click a scroll → [`open`] adds an [`EnchantRequest`] and
//! sends `ChooseInventoryItem` → client picks scroll+item
//! ([`handle_add_scroll`]) → picks the target ([`handle_put_target`], which
//! answers with the two probability lists) → hits enchant
//! ([`handle_enchant`]), which destroys the scroll (and support), rolls
//! `chance + bonusRate + support bonus + ENCHANT_RATE`, and applies the
//! outcome.
//!
//! Success: a cursed scroll takes one level off; otherwise the step is
//! `randomEnchantMin`, or a roll over `randomEnchantMin..=Max` with
//! `randomEnchantChance` percent, capped at the template's `maxEnchant`.
//! Within the `Player.ini` announce range the success is broadcast, announced
//! server-wide and fireworked. Failure: a safe scroll keeps the level; a
//! blessed, blessed-down or cursed scroll (or a blessed support) keeps the
//! item at 0 or one level down; anything else destroys it for crystals.
//!
//! Java quirks kept:
//! - With a support, the success adds the support's step (capped at its
//!   `maxEnchant`) and then **one more level**, uncapped.
//! - A cursed success lowers the level without a floor.
//! - A scroll item whose template is gone leaves the request processing,
//!   until the window is cancelled.
//! - `RequestExRemoveEnchantSupportItem` tests `count >= 0`, so the support
//!   always clears.
//! - The two probability lists share an opcode, and the target window sends
//!   both.
//!
//! Challenge points: a destroyed item listed in `EnchantChallengePoints.xml`
//! earns its group points by its enchant level. They buy recharges of six
//! options (`ExRequestSetEnchantChallengePoint`). An option armed for the
//! target's group fires on the next enchant, within its enchant range and
//! under its chance:
//! - +2 instead of the supported +1;
//! - a failure kept, at 0, or one level down.
//!
//! The enchant spends the armed recharge whatever the outcome.
//!
//! Challenge quirks kept:
//! - The two chance options only show in the rate lists. The target window
//!   disarms them, and `calculateSuccess` never reads them.
//! - `handleFailure` sets `_nowGroup` twice, so the failure preview reports
//!   the points as the group.
//!
//! Essence's anti-autoenchant check is commented out, so there is none here.
//!
//! Not here:
//! - The equipped armor's `ON_ENCHANT` skills: the port grants no equipped
//!   item's own skills yet (`ItemSkillsListener`).
//! - The destroy rewards (`ItemCrystallizationData.getRewardItems`): the dist's
//!   `itemsOnEnchantFailure` rows carry no `targetIds`, so Java loads none and
//!   every destroy reports its crystals alone.

use commons::network::PacketReader;
use commons::system_messages::SmParam;

use crate::data::enchant_challenge_data::{
    ChallengeOption, OPTION_NUM_DOWN_PROB, OPTION_NUM_PROTECT_PROB, OPTION_NUM_RESET_PROB,
    OPTION_OVER_UP_PROB, OPTION_PROB_INC1, OPTION_PROB_INC2,
};
use crate::data::enchant_data::{EnchantScroll, EnchantSupport};
use crate::data::item_data::kinds::{CrystalType, EtcItemType};
use crate::data::item_data::template::ItemTemplate;
use crate::game_loop::character::inventory;
use crate::model::components::commerce::EnchantRequest;
use crate::model::components::player::ChallengePoints;
use crate::model::inventory::Inventory;
use crate::network::server_packets::{self as sp, enchant_result, sm_ids};
use crate::world::World;

use crate::game_loop::helpers::{
    self, player_name_or_empty, player_of, send_sm_bare_to_client, send_sm_to_client,
    send_to_client as send,
};
use crate::game_loop::items::{refresh_worn_item, unequip_if_worn};
use crate::game_loop::moderation::punishment;

/// `CommonSkill.FIREWORK`, played on an announced success.
const FIREWORK_SKILL: i32 = 5965;
const FIREWORK_REUSE_MS: i32 = 1500;

/// `broadcastSkillPacket(new MagicSkillUse(player, player, FIREWORK, ...))`:
/// the firework an announced enchant (or blessing) plays.
pub(super) fn broadcast_firework(world: &mut World, player: i32) {
    if let (Some(p), Some(pos)) = (
        world.objects.get_component::<crate::model::Player>(&player),
        world
            .objects
            .get_component::<crate::model::components::space::Position>(&player),
    ) {
        let pkt = sp::magic_skill_use(
            p,
            pos,
            (player, pos.x, pos.y, pos.z),
            FIREWORK_SKILL,
            1,
            0,
            -1,
            FIREWORK_REUSE_MS,
        );
        crate::game_loop::net::broadcast::broadcast_including_self(world, player, &pkt);
    }
}

/// Facts about an inventory item the enchant flow needs (item id + current
/// enchant), or `None` if the object id isn't in the player's inventory.
pub(super) fn item_facts(world: &World, player: i32, object_id: i32) -> Option<(i32, i32)> {
    world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(object_id))
        .map(|it| (it.item_id, it.enchant_level))
}

/// `EnchantScrolls.useItem`: open the enchant window for a scroll — add the
/// request and send `ChooseInventoryItem`. Blocked, with a line, while an
/// item request (`hasItemRequest`) is open. (Called from
/// `items::use_etc_item`.)
pub(crate) fn open(world: &mut World, client_id: u32, player: i32, scroll_object_id: i32) -> bool {
    if crate::game_loop::helpers::has_item_request(world, player) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::ANOTHER_ENCHANTMENT_IS_IN_PROGRESS_PLEASE_COMPLETE_THE_PREVIOUS_TASK_THEN_TRY_AGAIN,
        );
        return false;
    }
    let Some((scroll_item_id, _)) = item_facts(world, player, scroll_object_id) else {
        return false;
    };
    world.objects.add_components(
        &player,
        (
            EnchantRequest {
                scroll_oid: scroll_object_id,
                item_oid: 0,
                support_oid: 0,
                processing: false,
            },
            crate::model::components::commerce::MultiEnchant::default(),
        ),
    );
    send(world, client_id, sp::choose_inventory_item(scroll_item_id));
    true
}

/// `RequestExAddEnchantScrollItem`: the client reports the scroll it wants
/// to enchant with. Essence ignores the second int and opens a request when
/// none is up; the scroll must be in the inventory and a real enchant scroll,
/// acked with `ExPutEnchantScrollItemResult`.
pub(crate) fn handle_add_scroll(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(scroll_oid) = PacketReader::new(body).read_i32() else {
        return;
    };
    if !world.objects.has_component::<EnchantRequest>(&player) {
        world.objects.add_components(
            &player,
            (
                EnchantRequest {
                    scroll_oid,
                    item_oid: 0,
                    support_oid: 0,
                    processing: false,
                },
                crate::model::components::commerce::MultiEnchant::default(),
            ),
        );
    }
    let refuse = |world: &mut World, clear_item: bool| {
        if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
            if clear_item {
                q.item_oid = 0;
            }
            q.scroll_oid = 0;
        }
        // "Message may be custom."
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AUGMENTATION_REQUIREMENTS_ARE_NOT_FULFILLED,
        );
        send(world, client_id, sp::ex_put_enchant_scroll_item_result(0));
    };
    if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
        q.scroll_oid = scroll_oid;
    }
    let Some((scroll_id, _)) = item_facts(world, player, scroll_oid) else {
        refuse(world, true);
        return;
    };
    if world.data.enchant.scroll(scroll_id).is_none() {
        refuse(world, false);
        return;
    }
    send(
        world,
        client_id,
        sp::ex_put_enchant_scroll_item_result(scroll_oid),
    );
}

/// `RequestExTryToPutEnchantTargetItem`: the client picks the target item;
/// validate it against the scroll, ack with `ExPutEnchantTargetItemResult`
/// and send its rates.
pub(crate) fn handle_put_target(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(item_oid) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(q) = world.objects.get_component::<EnchantRequest>(&player) else {
        return;
    };
    if q.processing {
        return;
    }
    let scroll_oid = q.scroll_oid;
    let Some((scroll_item_id, _)) = item_facts(world, player, scroll_oid) else {
        return;
    };
    let Some((item_id, enchant)) = item_facts(world, player, item_oid) else {
        punishment::illegal_action(
            world,
            player,
            &format!(
                "RequestExTryToPutEnchantTargetItem: {player} tried to cheat using a packet manipulation tool! Ban this player!"
            ),
        );
        return;
    };
    let enchantable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_enchantable())
        && !target_gates(world, item_id).blacklisted;
    let below_max = world
        .data
        .enchant
        .scroll(scroll_item_id)
        .is_some_and(|s| enchant < s.max_enchant);
    if !enchantable || !below_max || !validity(world, player, scroll_oid, item_oid) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::DOES_NOT_FIT_STRENGTHENING_CONDITIONS_OF_THE_SCROLL,
        );
        if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
            q.item_oid = 0;
        }
        send(world, client_id, sp::ex_put_enchant_target_item_result(0));
        send(
            world,
            client_id,
            enchant_result(enchant_result::ERROR, (0, 0), (0, 0), 0),
        );
        send(world, client_id, sp::ex_put_enchant_scroll_item_result(1));
        return;
    }
    if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
        q.item_oid = item_oid;
    }
    send(
        world,
        client_id,
        sp::ex_put_enchant_target_item_result(item_oid),
    );
    send_probability_list(world, client_id, player);
    let (Some(scroll), Some(target)) = (
        world.data.enchant.scroll(scroll_item_id),
        world.data.item_data.get(item_id),
    ) else {
        return;
    };
    let chance = scroll_chance(world, scroll, target, enchant);
    if chance > 0.0 {
        // An armed chance option shows here and is disarmed, never reaching
        // the roll (quirk, see the header).
        let mut challenge_chance = 0.0;
        if let Some(group_id) = world
            .data
            .enchant_challenge
            .item(item_id)
            .map(|i| i.group_id)
            && let Some((pending_group, pending_option)) = pending_of(world, player)
            && pending_group == group_id
            && (pending_option == OPTION_PROB_INC1 || pending_option == OPTION_PROB_INC2)
            && let Some(option) = world
                .data
                .enchant_challenge
                .option(pending_group, pending_option)
                .copied()
            && option.covers(enchant)
        {
            challenge_chance = f64::from(option.chance);
            if let Some(cp) = world.objects.get_component_mut::<ChallengePoints>(&player) {
                cp.pending = (-1, -1);
            }
        }
        let rate = enchant_rate_stat(world, player, target);
        send(
            world,
            client_id,
            sp::ex_changed_enchant_target_item_prob_list(
                item_oid,
                ((chance + challenge_chance + rate) * 100.0) as i32,
                (chance * 100.0) as i32,
                (challenge_chance * 100.0) as i32,
                (rate * 100.0) as i32,
            ),
        );
    }
}

/// `RequestExCancelEnchantItem`: close the window.
pub(crate) fn handle_cancel(world: &mut World, client_id: u32) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    send(
        world,
        client_id,
        enchant_result(enchant_result::ERROR, (0, 0), (0, 0), 0),
    );
    world.objects.remove_component::<EnchantRequest>(&player);
    if let Some(cp) = world.objects.get_component_mut::<ChallengePoints>(&player) {
        cp.pending = (-1, -1);
    }
}

/// `RequestExTryToPutEnchantSupportItem`: attach a support item; validate it
/// against the scroll + target and ack with `ExPutEnchantSupportItemResult`.
pub(crate) fn handle_put_support(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(support_oid), Some(item_oid)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) else {
        return;
    };
    if q.processing {
        return;
    }
    q.item_oid = item_oid;
    q.support_oid = support_oid;
    let scroll_oid = q.scroll_oid;

    let present = [item_oid, scroll_oid, support_oid]
        .iter()
        .all(|&oid| item_facts(world, player, oid).is_some());
    if !present {
        // "Message may be custom."
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AUGMENTATION_REQUIREMENTS_ARE_NOT_FULFILLED,
        );
        if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
            q.item_oid = 0;
            q.support_oid = 0;
        }
        return;
    }
    if !validity(world, player, scroll_oid, item_oid)
        || !support_valid(world, player, scroll_oid, item_oid, support_oid)
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AUGMENTATION_REQUIREMENTS_ARE_NOT_FULFILLED,
        );
        if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
            q.support_oid = 0;
        }
        send(world, client_id, sp::ex_put_enchant_support_item_result(0));
        return;
    }
    send(
        world,
        client_id,
        sp::ex_put_enchant_support_item_result(support_oid),
    );
    send_probability_list(world, client_id, player);
}

/// `RequestExRemoveEnchantSupportItem`: clear the support. Java's guard is
/// `support == null || support.getCount() >= 0`, true for any item, so the
/// support always clears.
pub(crate) fn handle_remove_support(world: &mut World, client_id: u32) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) else {
        return;
    };
    if q.processing {
        return;
    }
    q.support_oid = 0;
    send(
        world,
        client_id,
        sp::ex_remove_enchant_support_item_result(),
    );
    send_probability_list(world, client_id, player);
}

/// `EnchantScroll.getChance`: the group chance at the item's level, 100 below
/// the scroll's `safeEnchant`, `-1` when no group resolves.
pub(super) fn scroll_chance(
    world: &World,
    scroll: &EnchantScroll,
    target: &ItemTemplate,
    enchant: i32,
) -> f64 {
    world.data.enchant.base_chance(
        target,
        target.is_magic_weapon,
        scroll.scroll_group_id,
        enchant,
        scroll.safe_enchant,
        0.0,
    )
}

/// The `ENCHANT_RATE` stat as the enchant reads it: only for a grade above
/// NONE and below EVENT.
pub(super) fn enchant_rate_stat(world: &World, player: i32, target: &ItemTemplate) -> f64 {
    let level = target.crystal_type.level();
    if level > CrystalType::None.level() && level < CrystalType::Event.level() {
        helpers::stat_value(world, player, crate::model::stats::Stat::EnchantRate, 0.0)
    } else {
        0.0
    }
}

/// `ChangedEnchantTargetItemProbabilityList(player, false)`, in hundredths of
/// a percent. Nothing while no target is set or the enchant is processing.
///
/// Java quirks kept: the base rate is truncated to a whole percent before
/// the `* 100`, and the passive rate scales the base rather than adding to it.
fn send_probability_list(world: &World, client_id: u32, player: i32) {
    let Some(q) = world.objects.get_component::<EnchantRequest>(&player) else {
        return;
    };
    if q.processing {
        return;
    }
    let (Some((scroll_id, _)), Some((item_id, enchant))) = (
        item_facts(world, player, q.scroll_oid),
        item_facts(world, player, q.item_oid),
    ) else {
        return;
    };
    let Some(target) = world.data.item_data.get(item_id) else {
        return;
    };
    let base = world.data.enchant.scroll(scroll_id).map_or(0, |scroll| {
        (scroll_chance(world, scroll, target, enchant) + scroll.bonus_rate).min(100.0) as i32 * 100
    });
    let support = item_facts(world, player, q.support_oid)
        .and_then(|(id, _)| world.data.enchant.support(id))
        .map_or(0, |s| (s.bonus_rate * 100.0) as i32);
    let passive = (enchant_rate_stat(world, player, target) * 100.0) as i32;
    let passive_base = if passive != 0 {
        f64::from(base) * f64::from(passive) / 10000.0
    } else {
        0.0
    };
    let total = (f64::from(base) + f64::from(support) + passive_base).min(10000.0);
    send(
        world,
        client_id,
        sp::changed_enchant_target_item_probability_list(
            q.item_oid,
            total as i32,
            base,
            support,
            passive_base as i32,
        ),
    );
}

/// Whether the support at `support_oid` is compatible with the scroll + target.
fn support_valid(
    world: &World,
    player: i32,
    scroll_oid: i32,
    item_oid: i32,
    support_oid: i32,
) -> bool {
    let (Some((scroll_item_id, _)), Some((item_id, enchant)), Some((support_item_id, _))) = (
        item_facts(world, player, scroll_oid),
        item_facts(world, player, item_oid),
        item_facts(world, player, support_oid),
    ) else {
        return false;
    };
    let (Some(scroll_tpl), Some(target), Some(support_tpl), Some(support)) = (
        world.data.item_data.get(scroll_item_id),
        world.data.item_data.get(item_id),
        world.data.item_data.get(support_item_id),
        world.data.enchant.support(support_item_id),
    ) else {
        return false;
    };
    let s = scroll_tpl.etc_item_type;
    let sup = support_tpl.etc_item_type;
    world.data.enchant.is_support_valid(
        (
            s.is_enchant_weapon(),
            s.is_blessed(),
            s.is_blessed_down(),
            s.is_giant(),
        ),
        support,
        (
            sup.support_is_weapon(),
            sup.support_is_blessed(),
            sup.support_is_giant(),
        ),
        target,
        enchant,
        target_gates(world, item_id),
    )
}

/// Whether the scroll at `scroll_oid` can enchant the item at `item_oid`
/// (resolves both templates, then defers to `EnchantData::is_target_valid`).
fn validity(world: &World, player: i32, scroll_oid: i32, item_oid: i32) -> bool {
    let Some((scroll_item_id, _)) = item_facts(world, player, scroll_oid) else {
        return false;
    };
    let Some((item_id, enchant)) = item_facts(world, player, item_oid) else {
        return false;
    };
    target_valid(world, scroll_item_id, item_id, enchant)
}

/// `EnchantScroll.isValid(item, null)` by ids: the scroll's own template
/// against the target at its enchant level.
pub(super) fn target_valid(world: &World, scroll_item_id: i32, item_id: i32, enchant: i32) -> bool {
    let Some(scroll) = world.data.enchant.scroll(scroll_item_id) else {
        return false;
    };
    let Some(scroll_tpl) = world.data.item_data.get(scroll_item_id) else {
        return false;
    };
    let Some(target) = world.data.item_data.get(item_id) else {
        return false;
    };
    world.data.enchant.is_target_valid(
        scroll,
        scroll_tpl.etc_item_type.is_enchant_weapon(),
        target,
        enchant,
        target_gates(world, item_id),
    )
}

/// The `Player.ini` gate the data layer cannot reach, resolved for one item:
/// `EnchantBlackList` membership.
fn target_gates(world: &World, item_id: i32) -> crate::data::enchant_data::TargetGates {
    crate::data::enchant_data::TargetGates {
        blacklisted: world
            .cfg
            .character
            .enchant_black_list
            .binary_search(&item_id)
            .is_ok(),
    }
}

/// `RequestEnchantItem`: consume the scroll, roll, and apply the result.
pub(crate) fn handle_enchant(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(item_oid) = PacketReader::new(body).read_i32() else {
        return;
    };

    // Must have a non-processing request; mark it processing.
    let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) else {
        return;
    };
    if q.processing {
        return;
    }
    q.item_oid = item_oid;
    q.processing = true;
    let (scroll_oid, support_oid) = (q.scroll_oid, q.support_oid);

    // `isProcessingTransaction() || isInStoreMode()`.
    let busy = crate::game_loop::helpers::is_in_store_mode(world, player)
        || crate::game_loop::helpers::is_processing_transaction(world, player);
    if busy {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_ENCHANT_WHILE_OPERATING_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP,
        );
        world.objects.remove_component::<EnchantRequest>(&player);
        return;
    }

    let (Some((scroll_item_id, _)), Some((item_id, current))) = (
        item_facts(world, player, scroll_oid),
        item_facts(world, player, item_oid),
    ) else {
        world.objects.remove_component::<EnchantRequest>(&player);
        return;
    };
    // Java returns here without dropping the request (quirk, see the header).
    let Some(scroll) = world.data.enchant.scroll(scroll_item_id).cloned() else {
        return;
    };
    let (Some(scroll_tpl), Some(target_tpl)) = (
        world.data.item_data.get(scroll_item_id).cloned(),
        world.data.item_data.get(item_id).cloned(),
    ) else {
        return;
    };
    let etc = scroll_tpl.etc_item_type;

    // `getSupportItem` is null for a support no longer in the bag, which
    // enchants without one.
    let support = match item_facts(world, player, support_oid) {
        None => None,
        Some((support_id, _)) => {
            let Some(s) = world.data.enchant.support(support_id).copied() else {
                world.objects.remove_component::<EnchantRequest>(&player);
                return;
            };
            let blessed = world
                .data
                .item_data
                .get(support_id)
                .is_some_and(|t| t.etc_item_type.support_is_blessed());
            Some((s, blessed))
        }
    };

    let err = |world: &mut World| {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AUGMENTATION_REQUIREMENTS_ARE_NOT_FULFILLED,
        );
        world.objects.remove_component::<EnchantRequest>(&player);
        send(
            world,
            client_id,
            enchant_result(enchant_result::ERROR, (0, 0), (0, 0), 0),
        );
    };

    // First validation check, also the over-enchant check.
    let valid = validity(world, player, scroll_oid, item_oid)
        && (support.is_none() || support_valid(world, player, scroll_oid, item_oid, support_oid));
    let over_enchanted = world.cfg.character.disable_over_enchanting
        && (current == scroll.max_enchant
            || (target_tpl.enchant_limit != 0 && current == target_tpl.enchant_limit));
    if !valid || over_enchanted {
        err(world);
        return;
    }

    // Destroy the scroll, then the support.
    let destroy_failed = |world: &mut World, what: &str| {
        send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_ITEM_COUNT_2);
        punishment::illegal_action(
            world,
            player,
            &format!("{player} tried to enchant with a {what} he doesn't have"),
        );
        world.objects.remove_component::<EnchantRequest>(&player);
        send(
            world,
            client_id,
            enchant_result(enchant_result::ERROR, (0, 0), (0, 0), 0),
        );
    };
    if inventory::remove_inventory_item_change(world, player, scroll_oid, 1).is_none() {
        destroy_failed(world, "scroll");
        return;
    }
    if support.is_some()
        && inventory::remove_inventory_item_change(world, player, support_oid, 1).is_none()
    {
        destroy_failed(world, "support item");
        return;
    }

    // The challenge option armed for this item's group, if any.
    let armed_for = world
        .data
        .enchant_challenge
        .item(item_id)
        .map(|i| i.group_id)
        .and_then(|group_id| pending_of(world, player).filter(|p| p.0 == group_id));
    let armed = armed_for.and_then(|(group_id, option)| {
        let info = world
            .data
            .enchant_challenge
            .option(group_id, option)
            .copied()?;
        Some((option, info))
    });

    // `calculateSuccess`.
    let chance = scroll_chance(world, &scroll, &target_tpl, current);
    if chance == -1.0 {
        err(world);
        spend_armed_option(world, client_id, player, armed_for);
        inventory::send_inventory_item_list(world, player);
        crate::game_loop::character::player_info::broadcast_user_info(world, player);
        return;
    }
    let support_bonus = support.map_or(0.0, |(s, _)| s.bonus_rate);
    let rate = enchant_rate_stat(world, player, &target_tpl);
    let final_chance = (chance + scroll.bonus_rate + support_bonus + rate).min(100.0);
    let success = world.roll_f64() * 100.0 < final_chance;

    // Java `RequestEnchantItem` `Config.LOG_ITEM_ENCHANTS` — but recorded once
    // here, at the decision, rather than duplicated across Java's
    // success/fail/safe/blessed branches. The outcome is a field, so the record
    // carries the same information without sites that can drift apart.
    if world.cfg.general.log_item_enchants {
        let char_name = world
            .objects
            .get_component::<crate::model::Player>(&player)
            .map(|p| p.name.clone());
        commons::audit::record(
            commons::audit::Category::Enchant,
            serde_json::json!({
                "kind": "item",
                "result": if success { "success" } else { "fail" },
                "char_name": char_name,
                "oid": player,
                "item_oid": item_oid,
                "enchant_from": current,
                "chance": final_chance,
                "scroll_id": scroll.id,
                "support_id": support.as_ref().map(|(s, _)| s.id),
            }),
        );
    }

    if success {
        apply_success(
            world,
            client_id,
            player,
            item_oid,
            current,
            chance,
            (&scroll, etc),
            support.map(|(s, _)| s),
            armed,
            &target_tpl,
        );
    } else {
        let support_blessed = support.is_some_and(|(_, blessed)| blessed);
        apply_failure(
            world,
            client_id,
            player,
            item_oid,
            current,
            etc,
            support_blessed,
            armed,
            &target_tpl,
        );
    }
    spend_armed_option(world, client_id, player, armed_for);

    // The request persists until the client cancels the window (Java only
    // clears `_isProcessing`).
    if let Some(q) = world.objects.get_component_mut::<EnchantRequest>(&player) {
        q.processing = false;
    }
    inventory::send_inventory_item_list(world, player);
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
}

/// The success step of an enchant template: `Rnd.get(1, 100) >=
/// randomEnchantChance ? randomEnchantMin : Rnd.get(randomEnchantMin,
/// randomEnchantMax)`, the range inclusive at both ends (Java `Rnd.get`
/// returns `min` when the range is empty).
fn roll_enchant_step(world: &mut World, chance: i32, min: i32, max: i32) -> i32 {
    if 1 + world.roll(100) >= chance {
        min
    } else if max > min {
        min + world.roll(max - min + 1)
    } else {
        min
    }
}

/// Success: the cursed step down, or the rolled step up (only while the
/// scroll's own chance is above 0), then the result, the announce and the
/// worn item's refresh.
#[allow(clippy::too_many_arguments)]
fn apply_success(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_oid: i32,
    current: i32,
    chance: f64,
    (scroll, etc): (&EnchantScroll, EtcItemType),
    support: Option<EnchantSupport>,
    armed: Option<(i32, ChallengeOption)>,
    target_tpl: &ItemTemplate,
) {
    let new_level = if etc.is_cursed() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_ENCHANT_VALUE_IS_DECREASED_BY_1,
        );
        current - 1
    } else if chance > 0.0 {
        match support {
            Some(s) => {
                let step = roll_enchant_step(world, s.random_chance, s.random_min, s.random_max);
                let stepped = (current + step).min(s.max_enchant);
                // `OPTION_OVER_UP_PROB` turns the extra level into two, read
                // at the stepped level.
                let extra = match armed {
                    Some((OPTION_OVER_UP_PROB, option))
                        if option.covers(stepped) && world.roll(100) < option.chance =>
                    {
                        2
                    }
                    _ => 1,
                };
                stepped + extra
            }
            None => {
                let step = roll_enchant_step(
                    world,
                    scroll.random_chance,
                    scroll.random_min,
                    scroll.random_max,
                );
                (current + step).min(scroll.max_enchant)
            }
        }
    } else {
        current
    };
    super::agathion::set_item_enchant(world, player, item_oid, new_level);
    let item_id = target_tpl.item_id;
    send(
        world,
        client_id,
        enchant_result(enchant_result::SUCCESS, (item_id, 1), (0, 0), new_level),
    );

    let cfg = &world.cfg.character;
    let (min, max) = if target_tpl.type2 == crate::data::item_data::TYPE2_WEAPON {
        (
            cfg.min_weapon_enchant_announce,
            cfg.max_weapon_enchant_announce,
        )
    } else {
        (
            cfg.min_armor_enchant_announce,
            cfg.max_armor_enchant_announce,
        )
    };
    if (min..=max).contains(&new_level) {
        let name = player_name_or_empty(world, player);
        let sm = sp::system_message_with(
            sm_ids::C1_HAS_ENCHANTED_S3_UP_TO_S2,
            &[
                SmParam::Text(name.clone()),
                SmParam::Int(new_level),
                SmParam::ItemName(item_id),
            ],
        );
        crate::game_loop::net::broadcast::broadcast_including_self(world, player, &sm);
        world.broadcast_to_all_online(&sp::ex_item_announce(
            sp::ITEM_ANNOUNCE_ENCHANT,
            &crate::game_loop::character::client_settings::announce_name(world, player),
            item_id,
            new_level,
        ));
        broadcast_firework(world, player);
    }

    // A worn item's enchant glow and stat bonus refresh, after a worn
    // armor piece's `ON_ENCHANT` grants.
    if world
        .objects
        .get_component::<Inventory>(&player)
        .is_some_and(|inv| inv.paperdoll_slot_of(item_oid).is_some())
    {
        super::item_skills::on_enchant_success(world, player, item_oid);
        refresh_worn_item(world, client_id, player, item_oid);
    }
}

/// Failure: the safe scroll keeps the level; otherwise the item comes off,
/// and a blessed, blessed-down or cursed scroll or a blessed support keeps
/// it at 0 or one level down, else it is destroyed for crystals.
#[allow(clippy::too_many_arguments)]
fn apply_failure(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_oid: i32,
    current: i32,
    etc: EtcItemType,
    support_blessed: bool,
    armed: Option<(i32, ChallengeOption)>,
    target_tpl: &ItemTemplate,
) {
    let item_id = target_tpl.item_id;
    // A challenge option fires on a roll under its chance, within its range.
    let fires = |world: &mut World, wanted: i32| match armed {
        Some((option_index, option)) if option_index == wanted && option.covers(current) => {
            world.roll(100) < option.chance
        }
        _ => false,
    };
    if fires(world, OPTION_NUM_PROTECT_PROB) || etc.is_safe() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::ENCHANT_FAILED_THE_ENCHANT_SKILL_FOR_THE_CORRESPONDING_ITEM_WILL_BE_EXACTLY_RETAINED,
        );
        send(
            world,
            client_id,
            enchant_result(enchant_result::SAFE_FAIL_02, (item_id, 1), (0, 0), current),
        );
        return;
    }

    // Unequip on failure, so the item's skills can't stack.
    if world
        .objects
        .get_component::<Inventory>(&player)
        .is_some_and(|inv| inv.paperdoll_slot_of(item_oid).is_some())
    {
        if current > 0 {
            send_sm_to_client(
                world,
                client_id,
                sm_ids::S1_S2_UNEQUIPPED,
                &[SmParam::Int(current), SmParam::ItemName(item_id)],
            );
        } else {
            send_sm_to_client(
                world,
                client_id,
                sm_ids::S1_UNEQUIPPED,
                &[SmParam::ItemName(item_id)],
            );
        }
        unequip_if_worn(world, client_id, player, item_oid);
    }

    let challenge_blessed = fires(world, OPTION_NUM_RESET_PROB);
    let challenge_blessed_down = fires(world, OPTION_NUM_DOWN_PROB);
    if challenge_blessed
        || challenge_blessed_down
        || etc.is_blessed()
        || etc.is_blessed_down()
        || etc.is_cursed()
        || support_blessed
    {
        let new_level = if etc.is_blessed_down() || challenge_blessed_down || etc.is_cursed() {
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::THE_ENCHANT_VALUE_IS_DECREASED_BY_1,
            );
            (current - 1).max(0)
        } else {
            send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::THE_BLESSED_ENCHANT_FAILED_THE_ENCHANT_VALUE_OF_THE_ITEM_BECAME_0,
            );
            0
        };
        super::agathion::set_item_enchant(world, player, item_oid, new_level);
        send(
            world,
            client_id,
            enchant_result(enchant_result::FAIL, (item_id, 1), (0, 0), new_level),
        );
        return;
    }

    // The item earns its group challenge points, then is destroyed; the
    // crystals are those of its enchant level less half the base count.
    let _ = add_failure_points(world, player, item_id, current);
    send_challenge_info(world, client_id, player);
    crate::game_loop::events::black_coupon::create_new_record(
        world,
        player,
        item_id,
        current,
        commons::util::now_millis(),
    );
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.remove_by_object_id(item_oid, 1);
    }
    let crystallizable =
        target_tpl.crystal_type != CrystalType::None && target_tpl.crystal_count > 0;
    let count = if crystallizable {
        (target_tpl.crystal_count_at(current) - (target_tpl.crystal_count + 1) / 2).max(0)
    } else {
        0
    };
    let crystal_id = target_tpl.crystal_type.crystal_item_id().unwrap_or(0);
    if count > 0 && crystal_id != 0 {
        inventory::add_inventory_item(world, player, crystal_id, i64::from(count));
        send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_OBTAINED_S1_X_S2,
            &[
                SmParam::ItemName(crystal_id),
                SmParam::Long(i64::from(count)),
            ],
        );
    }
    if crystal_id == 0 || count == 0 {
        send(
            world,
            client_id,
            enchant_result(enchant_result::NO_CRYSTAL, (0, 0), (0, 0), 0),
        );
    } else {
        send(
            world,
            client_id,
            enchant_result(
                enchant_result::FAIL,
                (crystal_id, i64::from(count)),
                (0, 0),
                0,
            ),
        );
    }
    send_challenge_info(world, client_id, player);
}

// ---------------------------------------------------------------------------
// Enchant challenge points (`EnchantChallengePointData`, `ChallengePoint`)
// ---------------------------------------------------------------------------

/// `getChallengePointsPendingRecharge`, `None` when nothing is armed.
fn pending_of(world: &World, player: i32) -> Option<(i32, i32)> {
    world
        .objects
        .get_component::<ChallengePoints>(&player)
        .map(|cp| cp.pending)
        .filter(|&(group_id, _)| group_id != -1)
}

/// The end of `RequestEnchantItem`: an option armed for the item's group is
/// disarmed and one of its recharges spent, whatever the outcome.
fn spend_armed_option(
    world: &mut World,
    client_id: u32,
    player: i32,
    armed_for: Option<(i32, i32)>,
) {
    let Some((group_id, option)) = armed_for else {
        return;
    };
    if let Some(cp) = world.objects.get_component_mut::<ChallengePoints>(&player) {
        cp.pending = (-1, -1);
        cp.add_recharge(group_id, option, -1);
    }
    send_challenge_info(world, client_id, player);
}

/// `EnchantChallengePointData.handleFailure`: a destroyed item earns its group
/// the points of its enchant level, capped at `maxPoints`.
///
/// Java quirk kept: it sets `_nowGroup` twice, the second time to the points,
/// so the failure preview reports the points as the group and 0 points.
pub(super) fn add_failure_points(
    world: &mut World,
    player: i32,
    item_id: i32,
    enchant: i32,
) -> (i32, i32) {
    let Some(info) = world.data.enchant_challenge.item(item_id) else {
        return (-1, -1);
    };
    let group_id = info.group_id;
    let points = info.points_by_enchant.get(&enchant).copied().unwrap_or(0);
    let max = world.data.enchant_challenge.max_points;
    if points > 0
        && let Some(cp) = world.objects.get_component_mut::<ChallengePoints>(&player)
    {
        let held = cp.points.entry(group_id).or_insert(0);
        *held = (*held + points).min(max);
        cp.now_group = group_id;
        cp.now_group = points;
    }
    (group_id, points)
}

/// `handlers/items/ChallengePointsCoupon`: the coupon's points for its group,
/// spent only when they fit, then the refreshed point info.
///
/// Java quirks kept:
/// - `canAddPoints` wants the new total strictly under `maxPoints`, so a
///   coupon that would land exactly on the cap is refused, though the add
///   itself clamps at the cap.
/// - The destroy is unchecked: the points come either way.
/// - An unknown coupon id answers nothing.
pub(crate) fn use_points_coupon(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_object_id: i32,
    item_id: i32,
) -> bool {
    let (points, group_id) = match item_id {
        97125 => (50, 1), // Rare Accessory Challenge Points +50
        97126 => (50, 2), // Talisman Challenge Points +50
        97127 => (50, 3), // Special Equipment Challenge Points +50
        97276 => (20, 1), // Rare Accessory Challenge Points +20
        97277 => (20, 2), // Talisman Challenge Points +20
        97278 => (20, 3), // Special Equipment Challenge Points +20
        _ => return false,
    };
    let max = world.data.enchant_challenge.max_points;
    let held = world
        .objects
        .get_component::<ChallengePoints>(&player)
        .map_or(0, |cp| cp.points.get(&group_id).copied().unwrap_or(0));
    if max <= held + points {
        crate::game_loop::helpers::send_message_to_player(
            world,
            player,
            "The points of this coupon exceed the limit.",
        );
        return false;
    }
    if let Some(change) = super::destroy_item_by_object_id(world, player, item_object_id, 1) {
        crate::game_loop::character::inventory::send_inventory_update(world, player, vec![change]);
    }
    if let Some(cp) = world.objects.get_component_mut::<ChallengePoints>(&player) {
        let held = cp.points.entry(group_id).or_insert(0);
        *held = (*held + points).min(max);
    }
    send_challenge_info(world, client_id, player);
    true
}

/// `initializeChallengePoints`: per held group, its points and the six
/// options' recharges.
pub(crate) fn challenge_info_rows(cp: &ChallengePoints) -> Vec<(i32, i32, [i32; 6])> {
    cp.points
        .iter()
        .map(|(&group_id, &points)| {
            (
                group_id,
                points,
                std::array::from_fn(|option| cp.recharges_of(group_id, option as i32)),
            )
        })
        .collect()
}

/// The `enchant_challenge_points` and `_recharges` rows of a store.
pub(crate) fn challenge_rows(cp: &ChallengePoints) -> (Vec<(i32, i32)>, Vec<(i32, i32, i32)>) {
    (
        cp.points.iter().map(|(&g, &p)| (g, p)).collect(),
        cp.recharges
            .iter()
            .map(|(&(g, o), &count)| (g, o, count))
            .collect(),
    )
}

/// `ExEnchantChallengePointInfo` to the player.
pub(super) fn send_challenge_info(world: &World, client_id: u32, player: i32) {
    let rows = world
        .objects
        .get_component::<ChallengePoints>(&player)
        .map(challenge_info_rows)
        .unwrap_or_default();
    send(world, client_id, sp::ex_enchant_challenge_point_info(&rows));
}

/// `ExRequestSetEnchantChallengePoint`: arm an option for the target's group,
/// with a recharge already held (`useTicket`) or by buying one with points,
/// then resend the target's rates.
///
/// Java quirk kept: buying at the recharge cap answers nothing but still
/// sends the rates.
pub(crate) fn handle_set_challenge_point(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(option), Some(use_ticket)) = (r.read_i32(), r.read_u8()) else {
        return;
    };
    let refuse = |world: &World| send(world, client_id, sp::ex_set_enchant_challenge_point(false));
    let Some(q) = world
        .objects
        .get_component::<EnchantRequest>(&player)
        .copied()
    else {
        refuse(world);
        return;
    };
    if q.processing {
        refuse(world);
        return;
    }
    let Some((item_id, enchant)) = item_facts(world, player, q.item_oid) else {
        refuse(world);
        return;
    };
    let Some(group_id) = world
        .data
        .enchant_challenge
        .item(item_id)
        .map(|i| i.group_id)
    else {
        refuse(world);
        return;
    };
    let max_charge = world.data.enchant_challenge.max_ticket_charge;
    let fee = world.data.enchant_challenge.fee(option);
    let Some(cp) = world.objects.get_component_mut::<ChallengePoints>(&player) else {
        return;
    };
    let recharges = cp.recharges_of(group_id, option);
    if use_ticket != 0 {
        if recharges <= 0 {
            refuse(world);
            return;
        }
        cp.pending = (group_id, option);
        send(world, client_id, sp::ex_set_enchant_challenge_point(true));
        send_challenge_info(world, client_id, player);
    } else if recharges < max_charge {
        // An index with no fee throws in Java, before any answer.
        let Some(fee) = fee else {
            return;
        };
        let held = cp.points.get(&group_id).copied().unwrap_or(0);
        if held < fee {
            refuse(world);
            return;
        }
        cp.points.insert(group_id, held - fee);
        cp.add_recharge(group_id, option, 1);
        cp.pending = (group_id, option);
        send(world, client_id, sp::ex_set_enchant_challenge_point(true));
        send_challenge_info(world, client_id, player);
    }

    let Some((scroll_id, _)) = item_facts(world, player, q.scroll_oid) else {
        return;
    };
    let (Some(scroll), Some(target)) = (
        world.data.enchant.scroll(scroll_id),
        world.data.item_data.get(item_id),
    ) else {
        return;
    };
    let chance = scroll_chance(world, scroll, target, enchant);
    let challenge_chance = match pending_of(world, player) {
        Some((pending_group, pending_option))
            if pending_group == group_id
                && (pending_option == OPTION_PROB_INC1 || pending_option == OPTION_PROB_INC2) =>
        {
            world
                .data
                .enchant_challenge
                .option(pending_group, pending_option)
                .filter(|o| o.covers(enchant))
                .map_or(0.0, |o| f64::from(o.chance))
        }
        _ => 0.0,
    };
    let rate = enchant_rate_stat(world, player, target);
    send(
        world,
        client_id,
        sp::ex_changed_enchant_target_item_prob_list(
            q.item_oid,
            ((chance + challenge_chance + rate) * 100.0) as i32,
            (chance * 100.0) as i32,
            (challenge_chance * 100.0) as i32,
            (rate * 100.0) as i32,
        ),
    );
}

/// `ExRequestResetEnchantChallengePoint`: disarm the option and resend the
/// target's rates without it.
pub(crate) fn handle_reset_challenge_point(world: &mut World, client_id: u32) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    if let Some(cp) = world.objects.get_component_mut::<ChallengePoints>(&player) {
        cp.pending = (-1, -1);
    }
    send(world, client_id, sp::ex_reset_enchant_challenge_point(true));
    let Some(q) = world
        .objects
        .get_component::<EnchantRequest>(&player)
        .copied()
    else {
        return;
    };
    if q.processing {
        return;
    }
    // Java throws on a missing scroll or target; nothing more is sent.
    let (Some((scroll_id, _)), Some((item_id, enchant))) = (
        item_facts(world, player, q.scroll_oid),
        item_facts(world, player, q.item_oid),
    ) else {
        return;
    };
    let (Some(scroll), Some(target)) = (
        world.data.enchant.scroll(scroll_id),
        world.data.item_data.get(item_id),
    ) else {
        return;
    };
    let chance = scroll_chance(world, scroll, target, enchant);
    let rate = enchant_rate_stat(world, player, target);
    send(
        world,
        client_id,
        sp::ex_changed_enchant_target_item_prob_list(
            q.item_oid,
            ((chance + rate) * 100.0) as i32,
            (chance * 100.0) as i32,
            0,
            (rate * 100.0) as i32,
        ),
    );
}

/// `ExRequestEnchantFailRewardInfo` → `ResetEnchantItemFailRewardInfo`: what
/// the armed enchant would leave on a failure, with the last failure's
/// challenge report (read once). Nothing without a target in the window.
///
/// Java quirk kept: the preview reads the scroll alone, so a challenge option
/// that would save the item shows as its destruction.
pub(crate) fn handle_fail_reward_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(asked_oid) = PacketReader::new(body).read_i32() else {
        return;
    };
    if item_facts(world, player, asked_oid).is_none() {
        return;
    }
    let Some(q) = world
        .objects
        .get_component::<EnchantRequest>(&player)
        .copied()
    else {
        return;
    };
    if q.processing {
        return;
    }
    let (Some((scroll_id, _)), Some((item_id, enchant))) = (
        item_facts(world, player, q.scroll_oid),
        item_facts(world, player, q.item_oid),
    ) else {
        return;
    };
    let (Some(scroll_etc), Some(target)) = (
        world
            .data
            .item_data
            .get(scroll_id)
            .filter(|_| world.data.enchant.scroll(scroll_id).is_some())
            .map(|t| t.etc_item_type),
        world.data.item_data.get(item_id),
    ) else {
        return;
    };
    let support_blessed = item_facts(world, player, q.support_oid)
        .filter(|&(id, _)| world.data.enchant.support(id).is_some())
        .and_then(|(id, _)| world.data.item_data.get(id))
        .is_some_and(|t| t.etc_item_type.support_is_blessed());
    let kept = scroll_etc.is_blessed()
        || support_blessed
        || scroll_etc.is_blessed_down()
        || scroll_etc.is_cursed()
        || scroll_etc.is_safe();
    let reward = if kept {
        Some((item_id, 1))
    } else if target.crystal_type != CrystalType::None && target.crystal_count > 0 {
        Some((
            target.crystal_type.crystal_item_id().unwrap_or(0),
            (target.crystal_count_at(enchant) - (target.crystal_count + 1) / 2).max(0),
        ))
    } else {
        None
    };
    let (group, points) = match world.objects.get_component_mut::<ChallengePoints>(&player) {
        Some(cp) => (
            std::mem::take(&mut cp.now_group),
            std::mem::take(&mut cp.now_point),
        ),
        None => (0, 0),
    };
    send(
        world,
        client_id,
        sp::reset_enchant_item_fail_reward_info(q.item_oid, group, points, reward),
    );
}

/// `ExRequestViewEnchantResult`: the shortcut panel again.
pub(crate) fn handle_view_result(world: &mut World, client_id: u32) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    if let Some(pkt) = crate::game_loop::client::shortcuts::init_packet(world, player) {
        send(world, client_id, pkt);
    }
}

// ---------------------------------------------------------------------------
// Over-enchant protection (`Player.ini`'s `OverEnchantProtection` /
// `OverEnchantPunishment`)
// ---------------------------------------------------------------------------

/// `EnterWorld`'s over-enchant sweep: destroy every equipable item enchanted
/// past its category's ceiling, then punish the owner once if anything went.
/// `UseItem` runs the same test on the one item being used:
/// [`over_enchant_blocks_use`].
///
/// GMs are exempt (`&& !player.isGM()`), which is what makes `//enchant`
/// testable at all.
pub(crate) fn over_enchant_sweep(world: &mut World, player: i32) {
    if !over_enchant_applies(world, player) {
        return;
    }
    // Collect first: the destroy path takes `&mut world`. Keyed on the
    // **object id**, because the rule is about one over-enchanted instance —
    // destroying by item id would also take a plain duplicate of the same id,
    // which is why Java passes the `Item` rather than its template id.
    let offenders: Vec<(i32, i32, i32, i64)> = {
        let Some(inv) = world.objects.get_component::<Inventory>(&player) else {
            return;
        };
        inv.items()
            .iter()
            .filter(|it| is_over_enchanted(world, it.item_id, it.enchant_level))
            .map(|it| (it.object_id, it.item_id, it.enchant_level, it.count))
            .collect()
    };
    if offenders.is_empty() {
        return;
    }
    for (object_id, item_id, enchant, count) in &offenders {
        tracing::info!(
            "Over-enchanted (+{enchant}) item {item_id} has been removed from player {player}"
        );
        crate::game_loop::items::destroy_item_by_object_id(world, player, *object_id, *count);
    }
    punish_over_enchant(world, player);
}

/// `UseItem`'s over-enchant check, inside the equipable branch: an item past
/// its ceiling is destroyed instead of used, and the use stops there whether
/// or not a punishment is configured. Returns whether it fired.
pub(crate) fn over_enchant_blocks_use(world: &mut World, player: i32, item_object_id: i32) -> bool {
    if !over_enchant_applies(world, player) {
        return false;
    }
    let Some((item_id, enchant, count)) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(item_object_id))
        .map(|it| (it.item_id, it.enchant_level, it.count))
    else {
        return false;
    };
    if !is_over_enchanted(world, item_id, enchant) {
        return false;
    }
    tracing::info!(
        "Over-enchanted (+{enchant}) item {item_id} has been removed from player {player}"
    );
    crate::game_loop::items::destroy_item_by_object_id(world, player, item_object_id, count);
    punish_over_enchant(world, player);
    true
}

/// `OVER_ENCHANT_PROTECTION && !player.isGM()`.
fn over_enchant_applies(world: &World, player: i32) -> bool {
    world.cfg.character.over_enchant_protection
        && !world
            .objects
            .get_component::<crate::model::Player>(&player)
            .is_some_and(|p| p.is_gm(&world.data))
}

/// `item.isEquipable() && (…ceiling tests…)`.
fn is_over_enchanted(world: &World, item_id: i32, enchant: i32) -> bool {
    world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_equipable() && world.data.enchant.is_over_enchanted(t, enchant))
}

/// The tail both Java call sites share: two `[Server]` lines, a 6 s banner,
/// and `handleIllegalPlayerAction` — all skipped when the punishment is NONE.
fn punish_over_enchant(world: &mut World, player: i32) {
    let punishment = world.cfg.character.over_enchant_punishment;
    if punishment == crate::model::punishment::IllegalActionPunishment::None {
        return;
    }
    crate::game_loop::helpers::send_message_to_player(
        world,
        player,
        "[Server]: You have over-enchanted items!",
    );
    crate::game_loop::helpers::send_message_to_player(
        world,
        player,
        "[Server]: Respect our server rules.",
    );
    crate::game_loop::helpers::send_to_player(
        world,
        player,
        crate::network::server_packets::ex_show_screen_message(
            "You have over-enchanted items!",
            2,
            6000,
        ),
    );
    crate::game_loop::moderation::punishment::handle_illegal_player_action(
        world,
        player,
        "has over-enchanted items.",
        punishment,
    );
}
