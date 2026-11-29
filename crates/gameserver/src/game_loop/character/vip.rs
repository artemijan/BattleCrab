//! Port of the VIP system (`mechanics/vip/VipManager`, `Player`'s VIP
//! methods, the `vip` client packets and `DailyResetManager.resetVip`).
//!
//! The account's VIP points (account variable `VipPoints`) set its tier by
//! `data/Vip.xml`, capped at `MaxVipLevel`. A tier above 0 expires 30 days
//! after it was reached or last renewed, losing that tier's depreciated
//! points, and gives its bonus skill, held but never stored. Points come
//! from the `VipUp` effect (the VIP Gain Scrolls) and, with
//! `LShopAffectPoints`, the limit shop and craft; the prime shop's are not
//! ported.
//!
//! Java quirks kept:
//! - With VIP off, `updateVipPoints` throws on the empty tier list before it
//!   writes anything, so a VIP Gain Scroll does nothing.
//! - A tier change removes only the skill of the tier just below the new
//!   one. A drop or a jump of two leaves the old skill held until relog,
//!   and a drop to 0 removes nothing.
//! - Each tier change renews the 30 days, a drop too.
//!
//! The load listener (`ON_PLAYER_LOAD`, Java's character select) and the
//! login one (`ON_PLAYER_LOGIN`) both run near the end of enter-world,
//! one after the other, so their packets come after the enter-world burst,
//! not before it. `ExBrPremiumState`, in that burst, reads the tier from the
//! stored points ([`tier_from_account_vars`]), before the load's expiry check.

use crate::data::vip_data::VipTier;
use crate::game_loop::World;
use crate::game_loop::helpers;
use crate::model::components::player::{AccountVariables, Vip};
use crate::model::components::skills::{OptionSkills, SkillBook};
use crate::network::server_packets as sp;

/// `AccountVariables.VIP_POINTS`.
pub(crate) const VIP_POINTS: &str = "VipPoints";
/// `AccountVariables.VIP_EXPIRATION`: when the tier expires (epoch ms).
pub(crate) const VIP_EXPIRATION: &str = "VipExpiration";
/// `AccountVariables.VIP_ITEM_BOUGHT`: the daily VIP gift was taken.
pub(crate) const VIP_ITEM_BOUGHT: &str = "Vip_Item_Bought";

/// A tier lasts 30 days.
const TIER_DURATION_MS: i64 = 30 * 24 * 3_600_000;

/// `VipManager.getVipInfo(points)`: the last tier whose required points
/// `points` reaches, capped at the max tier. `None` where Java throws: a
/// missing tier, the empty list with VIP off, or points below tier 0's.
fn info_for_points(world: &World, points: i64) -> Option<&VipTier> {
    let data = &world.data.vip;
    let max = world.cfg.vip.max_tier;
    for i in 0..data.len() as i32 {
        if points < data.get(i)?.points_required {
            return data.get((i - 1).min(max));
        }
    }
    data.get(max)
}

/// `VipManager.getVipTier(points)`.
fn tier_for_points(world: &World, points: i64) -> Option<i32> {
    info_for_points(world, points).map(|v| v.tier.min(world.cfg.vip.max_tier))
}

/// The tier the account's stored points give, for the enter-world burst
/// before the character is in the world: 0 with VIP off.
pub(crate) fn tier_from_account_vars(world: &World, vars: &AccountVariables) -> i32 {
    if !world.cfg.vip.enabled {
        return 0;
    }
    let points = vars
        .0
        .get(VIP_POINTS)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    info_for_points(world, points).map_or(0, |v| v.tier)
}

/// `Player.getVipTier()`.
pub(crate) fn tier_of(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Vip>(&oid)
        .map_or(0, |v| v.tier)
}

fn set_tier(world: &mut World, oid: i32, tier: i32) {
    world.objects.add_components(&oid, Vip { tier });
}

/// `Player.getVipPoints()`.
pub(crate) fn points_of(world: &World, oid: i32) -> i64 {
    helpers::account_var_int(world, oid, VIP_POINTS, 0i64)
}

fn expiration_of(world: &World, oid: i32) -> i64 {
    helpers::account_var_int(world, oid, VIP_EXPIRATION, 0i64)
}

/// `getPointsToLevel(tier)`: 0 for a missing tier.
fn points_required(world: &World, tier: i32) -> i64 {
    world.data.vip.get(tier).map_or(0, |v| v.points_required)
}

/// `getPointsDepreciatedOnLevel(tier)`: 0 for a missing tier.
fn points_depreciated(world: &World, tier: i32) -> i64 {
    world.data.vip.get(tier).map_or(0, |v| v.points_depreciated)
}

/// `new ReceiveVipInfo(player)`, which Java writes empty with VIP off.
fn send_info(world: &mut World, oid: i32, now: i64) {
    if !world.cfg.vip.enabled {
        return;
    }
    let tier = tier_of(world, oid);
    let info = sp::VipInfo {
        tier,
        points: points_of(world, oid),
        // `ChronoUnit.SECONDS.between`, truncated toward zero, then `(int)`.
        duration: ((expiration_of(world, oid) - now) / 1000) as i32,
        next_level_points: points_required(world, tier + 1),
        current_level_points: points_required(world, tier),
        previous_level_points: points_depreciated(world, tier),
    };
    helpers::send_to_player(world, oid, sp::receive_vip_info(&info));
}

/// `Player.updateVipPoints(points)`.
pub(crate) fn update_points(world: &mut World, oid: i32, delta: i64) {
    update_points_at(world, oid, delta, commons::util::now_millis());
}

pub(crate) fn update_points_at(world: &mut World, oid: i32, delta: i64, now: i64) {
    if delta == 0 {
        return;
    }
    let old = points_of(world, oid);
    let Some(current) = tier_for_points(world, old) else {
        return;
    };
    helpers::set_account_var_int(world, oid, VIP_POINTS, old + delta);
    let Some(tier) = tier_for_points(world, old + delta) else {
        return;
    };
    if tier != current {
        set_tier(world, oid, tier);
        if tier > 0 {
            helpers::set_account_var_int(world, oid, VIP_EXPIRATION, now + TIER_DURATION_MS);
            manage_tier_at(world, oid, now);
        } else {
            helpers::set_account_var_int(world, oid, VIP_EXPIRATION, 0i64);
        }
    }
    send_info(world, oid, now);
}

/// `VipManager.checkVipTierExpiration`: an expired tier loses its
/// depreciated points and is renewed for 30 days.
fn check_expiration_at(world: &mut World, oid: i32, now: i64) -> bool {
    if now <= expiration_of(world, oid) {
        return false;
    }
    let lose = points_depreciated(world, tier_of(world, oid));
    update_points_at(world, oid, -lose, now);
    helpers::set_account_var_int(world, oid, VIP_EXPIRATION, now + TIER_DURATION_MS);
    true
}

/// `VipManager.manageTier`: the expiry check, then the tier's skill in
/// place of the one below it.
fn manage_tier_at(world: &mut World, oid: i32, now: i64) {
    if !check_expiration_at(world, oid, now) {
        send_info(world, oid, now);
    }
    let tier = tier_of(world, oid);
    if tier > 1 {
        let old = world.data.vip.skill_id(tier - 1);
        if old > 0 {
            remove_skill(world, oid, old);
        }
    }
    let skill = world.data.vip.skill_id(tier);
    if skill > 0 {
        add_unstored_skill(world, oid, skill);
    }
    // `addSkill` starts a passive's stats at once.
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, oid);
}

/// `addSkill(skill)`: held, never stored.
fn add_unstored_skill(world: &mut World, oid: i32, skill_id: i32) {
    if world.data.skill_data.get(skill_id, 1).is_none() {
        return;
    }
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&oid) {
        o.0.insert(skill_id, 1);
    }
}

/// `removeSkill(skill)`, from either map, with its passive's stats.
fn remove_skill(world: &mut World, oid: i32, skill_id: i32) {
    if world.data.skill_data.get(skill_id, 1).is_none() {
        return;
    }
    let mut removed = false;
    if let Some(o) = world.objects.get_component_mut::<OptionSkills>(&oid) {
        removed |= o.0.remove(&skill_id).is_some();
    }
    if let Some(b) = world.objects.get_component_mut::<SkillBook>(&oid) {
        removed |= b.0.remove(&skill_id).is_some();
    }
    if removed {
        crate::game_loop::stats::context::with_stat_ctx(world, oid, |ctx| ctx.remove(skill_id));
    }
}

/// `onPlayerLoaded` then `onVipLogin`, at enter-world.
pub(crate) fn on_enter_world(world: &mut World, oid: i32) {
    on_enter_world_at(world, oid, commons::util::now_millis());
}

pub(crate) fn on_enter_world_at(world: &mut World, oid: i32, now: i64) {
    if !world.cfg.vip.enabled {
        return;
    }
    let Some(tier) = info_for_points(world, points_of(world, oid)).map(|v| v.tier) else {
        return;
    };
    set_tier(world, oid, tier);
    if tier <= 0 {
        send_info(world, oid, now);
        helpers::send_to_player(world, oid, sp::ex_br_new_icon_cash_btn_wnd(0));
        return;
    }
    manage_tier_at(world, oid, now);
    // `onVipLogin`, the listener the load added.
    let gift =
        tier_of(world, oid) > 0 && helpers::account_var_int(world, oid, VIP_ITEM_BOUGHT, 0i64) <= 0;
    helpers::send_to_player(world, oid, sp::ex_br_new_icon_cash_btn_wnd(i16::from(gift)));
    send_info(world, oid, now);
}

/// `ExRequestVipInfo`.
pub(crate) fn handle_info(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    send_info(world, oid, commons::util::now_millis());
}

/// `RequestVipLuckGameInfo`.
pub(crate) fn handle_lucky_game_info(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some((adena, lcoins)) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
        .map(|inv| (inv.adena(), inv.count_of(crate::data::item_data::LCOIN_ID)))
    else {
        return;
    };
    helpers::send_to_client(
        world,
        client_id,
        sp::receive_vip_lucky_game_info(adena, lcoins),
    );
}

/// `DailyResetManager.resetVip`: every account's gift flag goes, and an
/// online tier past its expiry depreciates. Runs with VIP off too.
pub(crate) fn on_daily_reset(world: &mut World) {
    on_daily_reset_at(world, commons::util::now_millis());
}

pub(crate) fn on_daily_reset_at(world: &mut World, now: i64) {
    let _ = world.db.send(crate::db::DbCommand::DeleteAccountVarForAll {
        var: VIP_ITEM_BOUGHT.to_string(),
    });
    let players: Vec<i32> = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
        .collect();
    for oid in players {
        if tier_of(world, oid) > 0 {
            check_expiration_at(world, oid, now);
        }
        helpers::unset_account_var(world, oid, VIP_ITEM_BOUGHT);
    }
}
