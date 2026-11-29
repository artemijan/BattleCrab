use crate::data::npc_data::NpcTemplate;
use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::model::components;

use crate::model::Player;

use crate::network::server_packets;
use crate::network::server_packets::SmParam;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// `Attackable.calculateOverhitExp` — the bonus XP a killing `<overHit>` blow
/// earns, and the "over-hit!" notice that goes with it.
///
/// The bonus is the excess damage as a share of the victim's **max** HP,
/// **capped at 25 %**, applied to that attacker's exp share. Returns 0 for
/// anyone who didn't land the over-hit blow, and clears the record so a single
/// kill pays it once.
pub(crate) fn overhit_bonus(world: &mut World, npc_oid: i32, attacker_oid: i32, exp: f64) -> f64 {
    use crate::model::components::combat::Overhit;
    let Some(oh) = world.objects.get_component::<Overhit>(&npc_oid).copied() else {
        return 0.0;
    };
    if oh.attacker != attacker_oid {
        return 0.0;
    }
    let max_hp = world
        .objects
        .get_component::<components::stats::Vitals>(&npc_oid)
        .map(|v| v.max_hp as f64)
        .unwrap_or(0.0);
    if max_hp <= 0.0 {
        return 0.0;
    }
    world.objects.remove_component::<Overhit>(&npc_oid);
    let percentage = ((oh.damage * 100.0) / max_hp).min(25.0);
    helpers::send_sm_bare_to_player(world, attacker_oid, sm_ids::OVER_HIT);
    helpers::send_to_player(
        world,
        attacker_oid,
        crate::network::server_packets::ex_magic_attack_info(
            attacker_oid,
            npc_oid,
            crate::network::server_packets::magic_attack_info::OVERHIT,
        ),
    );
    (percentage / 100.0) * exp
}

/// The vitality half of `Attackable.onKill`'s reward block: charge the killer
/// for the kill (`updateVitalityPoints(getVitalityPoints(level, exp, isRaid),
/// true, false)`).
///
/// `RaidbossUseVitality = False` on this dist, so raid kills are skipped
/// outright — Java expresses the same thing through
/// `Config.RAIDBOSS_USE_VITALITY` gating `_isRaid` into the boss branch.
pub(crate) fn consume_kill_vitality(
    world: &mut World,
    player_oid: i32,
    player_level: i32,
    t: &NpcTemplate,
    exp: f64,
) {
    if !world.cfg.character.enable_vitality {
        return;
    }
    let is_boss = t.is_raid();
    if is_boss && !world.cfg.character.raidboss_use_vitality {
        return;
    }
    let delta = crate::game_loop::character::vitality::kill_vitality_delta(
        world,
        t.level,
        t.exp,
        player_level,
        exp,
        is_boss,
    );
    crate::game_loop::character::vitality::update_vitality_points(world, player_oid, delta, true);
    // (Java's `givePcCafePoint` sits beside this call in `Attackable.onKill`,
    // but outside the vitality-enabled guard above — see the two call sites.)
}

/// `PlayerStat.addExpAndSp(addToExp, addToSp, useBonuses)`.
///
/// `use_bonuses` is Java's third argument: the kill path passes
/// `Attackable.useVitalityRate()` — true for an ordinary mob, and false for a
/// champion unless `ChampionEnableVitality` — while quest rewards and
/// `//add_exp_sp` go through the two-argument overload, which passes **false**. When set, the vitality/skill exp bonus
/// multiplies the reward and the acquisition message reports the surplus in its
/// "bonus" slots — which is where the client's floating "+N XP bonus" comes
/// from.
///
/// Amounts stay `f64` until the final `Math.round`, as in Java, so the bonus
/// never compounds a rounding error.
/// `Attackable.onKill`/`Party.distributeXpAndSp`, after `addExpAndSp`: the
/// killer's clan earns hunting points on the exp, taken through the vitality
/// bonus multiplier when the kill uses it.
pub(crate) fn add_hunting_points(world: &mut World, player_oid: i32, exp: f64, use_bonuses: bool) {
    let mut final_exp = exp;
    if use_bonuses {
        final_exp *= crate::game_loop::character::vitality::exp_bonus_multiplier(world, player_oid);
    }
    crate::game_loop::clans::reward::add_hunting_points(world, player_oid, final_exp);
}

/// `PlayerStat.FANCY_FISHING_ROD_SKILL`.
const FANCY_FISHING_ROD_SKILL: i32 = 21484;

/// `PlayerStat.addExpAndSp`. Nothing for an access level without `gainExp`.
/// The message follows what `addExp` and `addSp` report: exp blocked (an
/// `.expoff` player) but SP added gives "acquired S1 SP", the reverse "acquired
/// S1 XP", and otherwise the bonus line whenever either amount is positive.
/// Quirk kept: `addExp` reports success for a player already at the cap and
/// `addSp(0)` does too, so a capped player or an exp-only award still gets the
/// four-part line.
pub(crate) fn add_exp_and_sp(
    world: &mut World,
    player_oid: i32,
    exp: f64,
    sp: f64,
    use_bonuses: bool,
) {
    if !can_gain_exp(world, player_oid) {
        return;
    }
    let (bonus_exp, bonus_sp) =
        if use_bonuses && crate::game_loop::activities::fishing::is_fishing(world, player_oid) {
            // While fishing the vitality/skill bonus is replaced by the rod's:
            // ×1.5 for each `FANCY_FISHING_ROD_SKILL` it carries. No Essence rod
            // has one, so a fishing player's award goes in unboosted.
            let rod = world
                .objects
                .get_component::<crate::model::inventory::Inventory>(&player_oid)
                .map(|inv| inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::RHand))
                .unwrap_or(0);
            let mut bonus = 1.0;
            if world.data.item_data.weapon_type(rod)
                == crate::data::item_data::kinds::WeaponType::FishingRod
                && let Some(t) = world.data.item_data.get(rod)
            {
                let fancy = t
                    .item_skills
                    .iter()
                    .map(|&(id, _)| id)
                    .chain(t.typed_skills.iter().map(|s| s.skill_id))
                    .filter(|&id| id == FANCY_FISHING_ROD_SKILL)
                    .count();
                for _ in 0..fancy {
                    bonus *= 1.5;
                }
            }
            (bonus, bonus)
        } else if use_bonuses {
            (
                crate::game_loop::character::vitality::exp_bonus_multiplier(world, player_oid),
                crate::game_loop::character::vitality::sp_bonus_multiplier(world, player_oid),
            )
        } else {
            (1.0, 1.0)
        };
    let (base_exp, base_sp) = (exp, sp);
    let (mut add_exp_value, mut add_sp_value) = (exp * bonus_exp, sp * bonus_sp);

    // Java `PlayerStat.addExpAndSp`: a nearby pet takes its cut **out of the
    // owner's award**, not on top of it — hunting with a pet costs the player
    // exp. The split happens after the bonuses, so the pet shares them.
    let (owner_ratio, pet_exp, pet_sp) = crate::game_loop::servitor::split_exp_with_pet(
        world,
        player_oid,
        add_exp_value,
        add_sp_value,
    );
    if pet_exp > 0.0 || pet_sp > 0.0 {
        crate::game_loop::servitor::add_pet_exp(world, player_oid, pet_exp, pet_sp);
    }
    add_exp_value *= owner_ratio;
    add_sp_value *= owner_ratio;

    let (exp, sp) = (add_exp_value.round() as i64, add_sp_value.round() as i64);
    let exp_added = add_exp(world, player_oid, exp);
    let sp_added = add_sp(world, player_oid, sp);
    if !exp_added && sp_added {
        helpers::send_sm_to_player(
            world,
            player_oid,
            sm_ids::YOU_HAVE_ACQUIRED_S1_SP,
            &[SmParam::Long(sp)],
        );
    } else if exp_added && !sp_added {
        helpers::send_sm_to_player(
            world,
            player_oid,
            sm_ids::YOU_HAVE_ACQUIRED_S1_XP,
            &[SmParam::Long(exp)],
        );
    } else if exp > 0 || sp > 0 {
        helpers::send_sm_to_player(
            world,
            player_oid,
            sm_ids::YOU_HAVE_ACQUIRED_S1_XP_BONUS_S2_AND_S3_SP_BONUS_S4,
            &[
                SmParam::Long(exp),
                SmParam::Long((add_exp_value - base_exp).round() as i64),
                SmParam::Long(sp),
                SmParam::Long((add_sp_value - base_sp).round() as i64),
            ],
        );
    }
}

/// `AccessLevel.canGainExp` of the player's access level.
fn can_gain_exp(world: &World, player_oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| world.data.admin.access_level(p.access_level).gain_exp)
}

/// `PlayerStat.addExp`, as `getStat().addExp(value)` calls it: the access
/// level's `gainExp`, then `PlayableStat.addExp` — the `ON_PLAYABLE_EXP_CHANGED`
/// listeners (`SoulEating`'s hook, then `.expoff`'s, which terminates for a
/// living player: a dead one still gains), the cap, the level change — and the
/// karma block. False when nothing was let through.
///
/// Quirks kept: an amount that would take the exp below zero, and a gain for a
/// player already one point short of the cap, change nothing but still report
/// success and still run the karma block, on the amount asked for. A negative
/// amount otherwise lowers the exp.
pub(crate) fn add_exp(world: &mut World, player_oid: i32, exp: i64) -> bool {
    if !can_gain_exp(world, player_oid) {
        return false;
    }
    crate::game_loop::skills::effects::souls::on_exp_gained(world, player_oid, exp);
    if crate::game_loop::social::chat::exp_gain_off(world, player_oid)
        && !helpers::is_dead(world, player_oid)
    {
        return false;
    }
    let max_level = world.data.experience.max_level as i32;
    let cap = exp_cap(world, player_oid);
    let changed = {
        let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) else {
            return false;
        };
        if p.exp + exp < 0 || (exp > 0 && p.exp == cap) {
            None
        } else {
            p.exp = (p.exp + exp).min(cap);
            Some((p.level, p.exp))
        }
    };
    reduce_karma_for_exp(world, player_oid, exp);
    if let Some((old_level, new_exp)) = changed {
        let new_level = level_for_exp(world, new_exp, max_level);
        apply_level_change(world, player_oid, old_level, new_level);
        on_levels_gained(world, player_oid, old_level, new_level);
        // `PlayerStat.addExp`'s last line, level change or not.
        crate::game_loop::character::player_info::update_user_info(world, player_oid);
    }
    true
}

/// `PlayableStat.addSp` alone: up to `MAX_SP`. False — nothing added — for
/// a negative amount or a player already at the ceiling, which is what gates
/// `PlayerStat.addSp`'s UserInfo broadcast.
pub(crate) fn add_sp(world: &mut World, player_oid: i32, sp: i64) -> bool {
    let sp_ceiling = world.cfg.character.sp_ceiling();
    let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) else {
        return false;
    };
    if sp < 0 || p.sp >= sp_ceiling {
        return false;
    }
    p.sp = p.sp.saturating_add(sp).min(sp_ceiling);
    // `PlayerStat.addSp`: the exp and sp block of the `UserInfo`.
    crate::game_loop::character::player_info::broadcast_user_info_types(
        world,
        player_oid,
        &[crate::enums::UserInfoType::CurrentHpMpCpExpSp],
    );
    true
}

/// `PlayableStat.addExp`'s level-gain block: `ExNewSkillToLearnByLevelUp`
/// when the class tree has something to learn, the clan's level-up
/// reputation and, with the tutorial on, `sendQuestList`.
fn on_levels_gained(world: &mut World, player_oid: i32, old_level: i32, new_level: i32) {
    let level = helpers::level_of(world, player_oid).unwrap_or(new_level);
    if level <= old_level {
        return;
    }
    if has_available_skills(world, player_oid, level) {
        helpers::send_to_player(
            world,
            player_oid,
            server_packets::ex_new_skill_to_learn_by_level_up(),
        );
    }
    crate::game_loop::clans::level_up_reputation(world, player_oid, level);
    if !world.cfg.character.disable_tutorial {
        crate::game_loop::quests::new_quest::send_quest_list(world, player_oid);
    }
}

/// `SkillTreeData.hasAvailableSkills`: a manual entry of the complete class
/// tree, at or under the player's level, whose level is one past the known
/// one (or 1 for an unknown skill). Divine Inspiration, autoGet and
/// learnedByFS entries do not count.
fn has_available_skills(world: &World, player_oid: i32, level: i32) -> bool {
    let Some(class_id) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| p.class_id)
    else {
        return false;
    };
    world
        .data
        .skill_trees
        .complete_entries(class_id)
        .into_iter()
        .filter(|s| {
            s.skill_id != crate::data::skill_tree::DIVINE_INSPIRATION_SKILL_ID
                && !s.auto_get
                && !s.learned_by_fs
                && s.get_level <= level
        })
        .any(|s| {
            match crate::game_loop::skills::cast::known_skill_level(world, player_oid, s.skill_id) {
                Some(known) => known == s.skill_level - 1,
                None => s.skill_level == 1,
            }
        })
}

/// The exp a player may not reach: one point short of the level above the
/// highest they may hold.
fn exp_cap(world: &World, player_oid: i32) -> i64 {
    let max_level = world.data.experience.max_level as i32;
    // `SubClassHolder.MAX_LEVEL` — a subclass has its own ceiling,
    // `min(MaxSubclassLevel, experienceTable.maxLevel - 1)`, below the base
    // class's. The port had none, so a subclass levelled all the way to the
    // table maximum. Applied as an exp cap, the same way the table cap is:
    // stop the bar one point short of the next level and the level never
    // follows.
    //
    // The bound below is the level the character may *reach*; the cap is the
    // exp one point short of the level above it, because `exp_for_level(N) - 1`
    // stops you at `N - 1`.
    let reachable = if world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.class_index != 0)
    {
        world
            .cfg
            .character
            .max_subclass_level
            .clamp(1, max_level - 1)
    } else {
        max_level - 1
    };
    world.data.experience.exp_for_level(reachable + 1) - 1
}

/// Java `PlayerStat.addExp`'s karma block: earning experience works a PK's
/// reputation back toward 0.
///
/// ```java
/// if (!player.isCursedWeaponEquipped() && (player.getReputation() < 0)
///     && (player.isGM() || !player.isInsideZone(ZoneId.PVP)))
/// {
///     final int karmaLost = Formulas.calculateKarmaLost(player, value);
///     if (karmaLost > 0) player.setReputation(Math.min(reputation + karmaLost, 0));
/// }
/// ```
///
/// The three gates are all exemptions, and the middle one is the reason this is
/// cheap to call unconditionally: only a player with **negative** reputation —
/// a PK — has anything to work off. A cursed-weapon bearer is exempt because
/// their karma is the weapon's, not theirs, and it is cleared when the weapon
/// leaves. The arena gate exempts an *ordinary* player grinding inside a PvP
/// zone, but not a GM — Java's `isGM() ||` short-circuits ahead of it.
fn reduce_karma_for_exp(world: &mut World, player_oid: i32, exp: i64) {
    let Some((reputation, level, cursed)) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| (p.reputation, p.level, p.cursed_weapon_equipped_id != 0))
    else {
        return;
    };
    if cursed || reputation >= 0 {
        return;
    }
    if !crate::game_loop::helpers::is_gm(world, player_oid)
        && crate::game_loop::combat::pvp::in_pvp_zone(world, player_oid)
    {
        return;
    }
    let karma_lost = calculate_karma_lost(world, level, exp as f64);
    if karma_lost <= 0 {
        return;
    }
    // `setReputation(Math.min(getReputation() + karmaLost, 0))` — a PK working
    // their karma off stops at clean rather than going positive; the setter's
    // own `MAX_REPUTATION` ceiling sits above it.
    let max_reputation = world.cfg.pvp.max_reputation;
    let mut before = 0;
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        before = p.reputation;
        p.reputation = (p.reputation + karma_lost).min(0).min(max_reputation);
    }
    crate::game_loop::character::pk_penalty::on_reputation_set(world, player_oid, before);
    // The karma flag and name colour other clients draw come off the
    // reputation sign, so a PK crossing back to 0 has to be redrawn.
    crate::game_loop::combat::pvp::update_pvp_title_and_color(world, player_oid, false);
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
}

/// Java `Formulas.calculateKarmaLost(player, finalExp)`:
///
/// ```java
/// final double karmaLossMod = KarmaLossData.getInstance().getModifier(player.getLevel());
/// if (finalExp > 0) return (int) ((Math.abs(finalExp / RatesConfig.RATE_KARMA_LOST) / karmaLossMod) / 30);
/// return (int) ((Math.abs(finalExp) / karmaLossMod) / 30);
/// ```
///
/// The rate divides the experience *before* the per-level divisor, so raising
/// `RateXp` on a server that leaves `RateKarmaLost = -1` (this dist) does not
/// speed redemption up: both sides scale together and the two cancel. That is
/// deliberate in Java — the alternative would make karma trivial on a high-rate
/// server.
///
/// The negative branch exists because Java calls this from the death path too,
/// where `finalExp` is the experience *lost*; nothing in this port reaches it
/// yet, and it is ported for shape rather than left to surprise the next caller.
pub(crate) fn calculate_karma_lost(world: &World, level: i32, final_exp: f64) -> i32 {
    let mul = world.data.karma.modifier(level);
    if mul <= 0.0 {
        return 0;
    }
    let scaled = if final_exp > 0.0 {
        (final_exp / world.cfg.rates.rate_karma_lost).abs()
    } else {
        final_exp.abs()
    };
    ((scaled / mul) / 30.0) as i32
}

/// Java `Player.removeExpAndSp` → `PlayerStat.removeExpAndSp(exp, sp, true)`,
/// used by `//remove_exp_sp`, `//set_level` downwards and the Delevel Manager.
///
/// `PlayableStat.removeExp` (only for a positive `exp`): when the loss would
/// cross under the current level's threshold and delevelling is off or the
/// level is at or under `DelevelMinimum`, the loss is cut to the threshold;
/// it never leaves the total under 1. `removeSp` floors at 0. Either part
/// done, the player hears "Your XP has decreased by" and "Your SP has
/// decreased by" with the amounts *asked*, not the ones taken (Java's
/// `addLong(addToExp)`); a dropped level's `broadcastStatusUpdate` is the one
/// [`add_level`] already sends.
pub(crate) fn remove_exp_and_sp(world: &mut World, player_oid: i32, exp: i64, sp: i64) {
    let max_level = world.data.experience.max_level as i32;
    let (delevel, delevel_minimum) = (
        world.cfg.character.player_delevel,
        world.cfg.character.delevel_minimum,
    );
    let Some((old_level, cur_exp)) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| (p.level, p.exp))
    else {
        return;
    };
    let floor = world.data.experience.exp_for_level(old_level);
    let mut new_exp = cur_exp;
    if exp > 0 {
        let mut value = exp;
        if cur_exp - value < floor && (!delevel || old_level <= delevel_minimum) {
            value = cur_exp - floor;
        }
        if cur_exp - value < 0 {
            value = cur_exp - 1;
        }
        new_exp = cur_exp - value;
    }
    if exp <= 0 && sp <= 0 {
        return;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.exp = new_exp;
        if sp > 0 {
            p.sp -= p.sp.min(sp);
        }
    }
    let new_level = level_for_exp(world, new_exp, max_level);
    apply_level_change(world, player_oid, old_level, new_level);
    crate::game_loop::character::player_info::update_user_info(world, player_oid);
    for (id, amount) in [
        (sm_ids::YOUR_XP_HAS_DECREASED_BY_S1, exp),
        (sm_ids::YOUR_SP_HAS_DECREASED_BY_S1, sp),
    ] {
        helpers::send_sm_to_player(world, player_oid, id, &[SmParam::Long(amount)]);
    }
}

/// Land an exp change: relevel if the threshold moved, otherwise just refresh
/// the exp bar (Java `player.updateUserInfo()`).
///
/// `set_level` already broadcasts, so the `UserInfo` send is only needed on the
/// no-level-change path.
fn apply_level_change(world: &mut World, player_oid: i32, old_level: i32, new_level: i32) {
    if new_level != old_level {
        add_level(world, player_oid, old_level, new_level);
    }
}

/// The `PlayableStat.addExp` level scan: highest level whose threshold the
/// exp total clears.
pub(crate) fn level_for_exp(world: &World, exp: i64, max_level: i32) -> i32 {
    let mut level = 1;
    for l in 1..=max_level {
        if exp >= world.data.experience.exp_for_level(l) {
            level = l;
        } else {
            break;
        }
    }
    level
}

/// `PlayerStat.setLevel`'s first two lines: nothing may be set above
/// `ExperienceData.getMaxLevel() - 1` — 80 on this dist.
///
/// The exp paths cannot exceed it (their cap is `exp_for_level(max_level) - 1`,
/// one point short of the row above), but `//set_level`, the community board's
/// delevel and the subclass swap all set a level outright, so the clamp lives
/// at Java's own funnel rather than at each caller.
pub(crate) fn cap_level(world: &World, level: i32) -> i32 {
    let table_max = world.data.experience.max_level as i32;
    if table_max > 1 {
        level.clamp(1, table_max - 1)
    } else {
        // `ExperienceData::empty()` — the fixtures that run without a
        // datapack. Java always has a table, so there is no ceiling to read
        // and clamping to `0 - 1` would put every character at level 1.
        level.max(1)
    }
}

/// `PlayerStat.addLevel` (up or down): recompute vitals/stats, grant new
/// autoGet skills, broadcast the level-up flourish.
/// `PlayerStat.addLevel`: [`set_level`], then the `ON_PLAYER_LEVEL_CHANGED`
/// notification. The exp paths (`addExp` / `removeExp`) level through here;
/// a class or subclass switch sets the level without the event.
pub(crate) fn add_level(world: &mut World, player_oid: i32, old_level: i32, new_level: i32) {
    let Some(leveled_up) = set_level_core(world, player_oid, new_level) else {
        return;
    };
    let level = helpers::level_of(world, player_oid).unwrap_or(new_level);
    let client_id = helpers::client_for_player(world, player_oid);
    // `PlayerStat.addLevel`, in Java's order: the flourish and the line, then
    // the status bar (it carries the level), the claimable count, the skills.
    if leveled_up {
        broadcast::broadcast_including_self(
            world,
            player_oid,
            &server_packets::social_action(player_oid, server_packets::SOCIAL_ACTION_LEVEL_UP),
        );
        if let Some(cid) = client_id {
            helpers::send_sm_bare_to_client(world, cid, sm_ids::YOUR_LEVEL_HAS_INCREASED);
        }
    }
    if let Some((vitals, pvitals)) = helpers::vitals_pair(world, player_oid) {
        use server_packets::status_update_type as st;
        broadcast::broadcast_including_self(
            world,
            player_oid,
            &server_packets::status_update_visible(
                player_oid,
                true,
                &[
                    (0x01, level),
                    (st::MAX_HP, vitals.max_hp),
                    (st::CUR_HP, vitals.cur_hp as i32),
                    (st::MAX_MP, vitals.max_mp),
                    (st::CUR_MP, vitals.cur_mp as i32),
                    (st::MAX_CP, pvitals.max_cp),
                    (st::CUR_CP, pvitals.cur_cp as i32),
                ],
            ),
        );
    }
    crate::game_loop::character::daily_missions::on_level_changed_count(world, player_oid);
    reward_skills(world, player_oid);
    check_player_skills(world, player_oid);
    crate::game_loop::party::notify_party_all(world, player_oid);
    crate::game_loop::character::player_info::update_user_info(world, player_oid);
    crate::game_loop::admin::send_acquire_skill_list(world, player_oid);
    crate::game_loop::character::reco::send_ex_vote(world, player_oid);
    crate::game_loop::character::daily_missions::send_list(world, player_oid);
    crate::game_loop::admin::send_skill_list(world, player_oid);
    crate::game_loop::quests::dispatch::notify_level_changed(world, player_oid, old_level, level);
    // The `SecondClassChange` / `ThirdClassChange` level listeners.
    crate::game_loop::character::class_change::notify_transfer_alarm(world, player_oid);
}

/// The mechanics of a level change — the level, the maximum vitals (a
/// level-up fills HP, MP and CP), the stat refold. `Some(whether it went up)`.
fn set_level_core(world: &mut World, player_oid: i32, new_level: i32) -> Option<bool> {
    let new_level = cap_level(world, new_level);
    let leveled_up = {
        let p = world.objects.get_component_mut::<Player>(&player_oid)?;
        let up = new_level > p.level;
        p.level = new_level;
        up
    };
    // Vitals follow the level tables (`getMaxHp` etc. read level).
    {
        let data = &world.data;
        let (p, mut vitals, mut pvitals, base, mods, inventory, mut speeds, mut combat) =
            world.objects.get_many_mut::<(
                &mut Player,
                &mut components::stats::Vitals,
                &mut components::stats::PlayerVitals,
                &components::stats::BaseStats,
                &components::stats::StatModifiers,
                &crate::model::inventory::Inventory,
                &mut components::stats::Speeds,
                &mut crate::model::components::stats::CombatStats,
            )>(&player_oid)?;
        let t = data
            .player_templates
            .get_or_base(p.class_id, p.base_class_id)
            .cloned()
            .unwrap_or_default();
        vitals.max_hp =
            crate::model::max_vitals::calc_max_hp(data, &t, base, p.level, Some(inventory), mods)
                as i32;
        vitals.max_mp =
            crate::model::max_vitals::calc_max_mp(data, &t, base, p.level, Some(inventory), mods)
                as i32;
        pvitals.max_cp =
            crate::model::max_vitals::calc_max_cp(data, &t, base, p.level, mods) as i32;
        if leveled_up {
            // Classic level-up: all vitals refill (Mobius Java only refills
            // CP here, but retail Classic restores HP/MP too).
            vitals.cur_hp = vitals.max_hp as f64;
            vitals.cur_mp = vitals.max_mp as f64;
            pvitals.cur_cp = pvitals.max_cp as f64;
        } else {
            vitals.cur_hp = vitals.cur_hp.min(vitals.max_hp as f64);
            vitals.cur_mp = vitals.cur_mp.min(vitals.max_mp as f64);
            pvitals.cur_cp = pvitals.cur_cp.min(pvitals.max_cp as f64);
        }
        p.recalculate_stats(data, base, mods, inventory, &mut speeds, &mut combat);
    }
    // No `stat_pump::request`: Java's `setLevel` never schedules a recompute
    // (the stats read the level live), so no modified-stats `UserInfo` follows.
    Some(leveled_up)
}

/// A level set outright (the delevel, the subclass swap): the mechanics, then
/// the skills, the flourish and the full refresh.
pub(crate) fn set_level(world: &mut World, player_oid: i32, new_level: i32) {
    let Some(leveled_up) = set_level_core(world, player_oid, new_level) else {
        return;
    };
    // `rewardSkills`: grant the skills now reachable (autoGet only, or — with
    // `AutoLearnSkills` — every reachable class skill).
    reward_skills(world, player_oid);

    // `Player.checkPlayerSkills` (`PlayableStat.addLevel` on a delevel, and
    // inside `rewardSkills`): downgrade/remove any skill that now outranks the
    // level. No-op on a level-up (nothing sits above the higher level).
    check_player_skills(world, player_oid);

    if leveled_up {
        broadcast::broadcast_including_self(
            world,
            player_oid,
            &server_packets::social_action(player_oid, server_packets::SOCIAL_ACTION_LEVEL_UP),
        );
    }
    // Status + full info refresh (`broadcastStatusUpdate` + `updateUserInfo`
    // + `SkillList`).
    let Some((vitals, pvitals)) = helpers::vitals_pair(world, player_oid) else {
        return;
    };
    broadcast::broadcast_including_self(
        world,
        player_oid,
        &server_packets::status_update(
            player_oid,
            &[
                (server_packets::status_update_type::MAX_HP, vitals.max_hp),
                (
                    server_packets::status_update_type::CUR_HP,
                    vitals.cur_hp as i32,
                ),
                (server_packets::status_update_type::MAX_MP, vitals.max_mp),
                (
                    server_packets::status_update_type::CUR_MP,
                    vitals.cur_mp as i32,
                ),
                (server_packets::status_update_type::MAX_CP, pvitals.max_cp),
                (
                    server_packets::status_update_type::CUR_CP,
                    pvitals.cur_cp as i32,
                ),
            ],
        ),
    );
    // Java `PlayerStat.addLevel` → `PartySmallWindowUpdate(this, true)`.
    crate::game_loop::party::notify_party_all(world, player_oid);
    if let Some(client_id) = helpers::client_for_player(world, player_oid)
        && let Some(user_info) =
            crate::game_loop::character::player_info::user_info_packet(world, player_oid)
    {
        if leveled_up {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOUR_LEVEL_HAS_INCREASED);
        }
        helpers::send_to_client(world, client_id, user_info);
        refresh_skill_list(world, player_oid);
    }
}

/// Java `Player.rewardSkills` skill selection: with `AutoLearnSkills` on,
/// every class skill reachable at `level`; otherwise autoGet skills only.
/// Returns the `(id, level)` pairs that are new or an upgrade over `known`.
pub(crate) fn reward_skill_grants(
    data: &crate::data::GameData,
    cfg: &crate::config::CharacterConfig,
    class_id: i32,
    level: i32,
    known: &std::collections::HashMap<i32, i32>,
    replaced: Option<&components::skills::ReplacedSkills>,
    is_gm: bool,
) -> Vec<(i32, i32)> {
    if cfg.auto_learn_skills {
        return data.skill_trees.all_available_skills(
            class_id,
            level,
            known,
            cfg.auto_learn_skills_without_items,
            cfg.auto_learn_divine_inspiration || is_gm,
        );
    }
    let mut granted = Vec::new();
    let mut seen: std::collections::HashMap<i32, i32> = std::collections::HashMap::new();
    for learn in data.skill_trees.auto_get_skills(class_id, level) {
        // `getKnownSkill(getReplacementSkill(id))`: a swapped-out skill is
        // measured by its replacement.
        let held = replaced.map_or(learn.skill_id, |r| r.replacement_of(learn.skill_id));
        let cur = seen
            .get(&learn.skill_id)
            .copied()
            .unwrap_or_else(|| known.get(&held).copied().unwrap_or(0));
        if learn.skill_level > cur {
            seen.insert(learn.skill_id, learn.skill_level);
            granted.push((learn.skill_id, learn.skill_level));
        }
    }
    granted
}

/// `Player.rewardSkills` for a live in-world player: grant the reachable
/// skills, persist them, and roll any upgrades into panel shortcuts. With
/// `AutoLearnSkills` it mirrors Java's `ShortCutInit` + "learned N skills"
/// notice.
pub(crate) fn reward_skills(world: &mut World, player_oid: i32) {
    let (class_id, level, known, is_gm) = {
        let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
            return;
        };
        let skills = world
            .objects
            .get_component::<components::skills::SkillBook>(&player_oid)
            .cloned()
            .unwrap_or_default();
        (p.class_id, p.level, skills.0, p.is_gm(&world.data))
    };
    let mut granted = reward_skill_grants(
        &world.data,
        &world.cfg.character,
        class_id,
        level,
        &known,
        world
            .objects
            .get_component::<components::skills::ReplacedSkills>(&player_oid),
        is_gm,
    );
    // `giveAvailableSkills` skips a skill a `ReplaceSkillBySkill` has swapped
    // out — it is not in the book, but it is not lost either.
    if world.cfg.character.auto_learn_skills {
        granted.retain(|&(id, _)| {
            crate::game_loop::skills::replace::replacement_skill(world, player_oid, id) == id
        });
    }
    learn_granted(world, player_oid, &granted);
    // Then, in Java's order: the race tree (every entry the level reaches, in
    // file order, each `addSkill(skill, true)`), the free mount skills
    // (`addSkill(skill, false)`, kept out of the save), the rebirth skills,
    // and `checkItemRestriction`.
    let race_skills: Vec<(i32, i32)> = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| {
            world
                .data
                .skill_trees
                .race_skill_tree(p.race)
                .iter()
                .filter(|l| p.level >= l.get_level)
                .map(|l| (l.skill_id, l.skill_level))
                .collect()
        })
        .unwrap_or_default();
    for (id, lvl) in race_skills {
        if world.data.skill_data.get(id, lvl).is_some() {
            crate::game_loop::admin::skills::learn_skill(world, player_oid, id, lvl);
        }
    }
    let mounts = [
        (world.cfg.free_mounts.strider, FREE_STRIDER_SKILL),
        (world.cfg.free_mounts.wyvern, FREE_WYVERN_SKILL),
    ];
    for (on, id) in mounts {
        if on && world.data.skill_data.get(id, 1).is_some() {
            crate::game_loop::admin::skills::learn_skill(world, player_oid, id, 1);
        }
    }
    if world.cfg.rebirth.allow {
        crate::game_loop::character::rebirth::grant_rebirth_skills(world, player_oid);
    }
    crate::game_loop::items::check_item_restriction(world, player_oid);
}

/// `FreeMounts.ini`'s skills. On Essence 49991 is "NPC's M. Def. Reduction"
/// and 49992 "NPC's M. Def. Bonus", not mounts: Java adds them all the
/// same.
pub(crate) const FREE_STRIDER_SKILL: i32 = 49991;
pub(crate) const FREE_WYVERN_SKILL: i32 = 49992;

/// `Player.giveAvailableSkills(includeByFs, includeAutoGet,
/// includeRequiredItems)` whatever `AutoLearnSkills` says: every class skill
/// reachable at the current level, a replaced one skipped.
pub(crate) fn give_available_skills(
    world: &mut World,
    player_oid: i32,
    include_required_items: bool,
    include_divine_inspiration: bool,
) {
    let Some((class_id, level)) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| (p.class_id, p.level))
    else {
        return;
    };
    let known = world
        .objects
        .get_component::<components::skills::SkillBook>(&player_oid)
        .map(|b| b.0.clone())
        .unwrap_or_default();
    let mut granted: Vec<(i32, i32)> = world
        .data
        .skill_trees
        .all_available_skills(
            class_id,
            level,
            &known,
            include_required_items,
            include_divine_inspiration,
        )
        .into_iter()
        .collect();
    granted.retain(|&(id, _)| {
        crate::game_loop::skills::replace::replacement_skill(world, player_oid, id) == id
    });
    learn_granted(world, player_oid, &granted);
}

/// The learning half of `giveAvailableSkills`: into the book, the panel
/// shortcuts updated, and with `AutoLearnSkills` the shortcut panel and the
/// "learned N skills" line.
fn learn_granted(world: &mut World, player_oid: i32, granted: &[(i32, i32)]) {
    if granted.is_empty() {
        return;
    }
    if let Some(book) = world
        .objects
        .get_component_mut::<components::skills::SkillBook>(&player_oid)
    {
        for &(id, lvl) in granted {
            book.0.insert(id, lvl);
        }
    }
    for &(id, lvl) in granted {
        // Memory-first: the grant already landed in the `SkillBook`; it persists
        // on the next flush. `updateShortCuts` — panel slots holding the skill
        // pick up the level (also in-memory).
        crate::game_loop::client::shortcuts::update_skill_shortcuts(world, player_oid, id, lvl);
    }
    if world.cfg.character.auto_learn_skills
        && let Some(client_id) = helpers::client_for_player(world, player_oid)
    {
        let count = granted
            .iter()
            .map(|&(id, _)| id)
            .collect::<std::collections::HashSet<_>>()
            .len();
        if let Some(pkt) = crate::game_loop::client::shortcuts::init_packet(world, player_oid) {
            helpers::send_to_client(world, client_id, pkt);
        }
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            &format!("You have learned {count} new skills."),
        );
    }
}

/// Java `Player.checkPlayerSkills` + `deacreaseSkillLevel`, as a reusable
/// filter: downgrade or remove the entries in `skills` that the character's
/// `level` no longer supports (config `StrictDelevelSkillRemoval` grace),
/// persisting each change to `character_skills`. Mutates `skills` in place and
/// returns the applied `(skill_id, Some(new_level) | None)` changes so the
/// caller can sync panel shortcuts and — for a live player — recompute passive
/// stats. Empty / no-op when `DecreaseSkillOnDelevel` is off.
///
/// The two call sites: character select (filtering the DB-loaded skill list
/// before the `Player` is built, so `from_char` folds the corrected passives)
/// and every level-down (`PlayerStat.addLevel`, via [`check_player_skills`]).
pub(crate) fn maybe_skill_remove_on_delevel(
    world: &World,
    char_id: i32,
    class_id: i32,
    level: i32,
    skills: &mut std::collections::HashMap<i32, i32>,
) -> Vec<(i32, Option<i32>)> {
    if !world.cfg.character.decrease_skill_level {
        return Vec::new();
    }
    let changes = world
        .data
        .skill_trees
        .delevel_skill_changes(class_id, level, skills);
    let _ = char_id; // memory-first: the changes below persist on the next flush.
    for &(skill_id, action) in &changes {
        match action {
            // `deacreaseSkillLevel` → `addSkill(getSkill(id, nextLevel))`.
            Some(new_level) => {
                skills.insert(skill_id, new_level);
            }
            // `deacreaseSkillLevel` → `removeSkill(skill, true)`.
            None => {
                skills.remove(&skill_id);
            }
        }
    }
    changes
}

/// `Player.checkPlayerSkills` for a live in-world player (a level-down):
/// [`maybe_skill_remove_on_delevel`] on the `SkillBook`, then roll the changes
/// into panel shortcuts and re-fold the passive stats (only passive skills move
/// `UserInfo` stats), broadcasting the fresh stats.
pub(crate) fn check_player_skills(world: &mut World, player_oid: i32) {
    let (class_id, level, mut known) = {
        let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
            return;
        };
        // `PlayableStat.addLevel`: `!playable.isGM() && DECREASE_SKILL_LEVEL`. A GM
        // keeps every skill it has, whatever its level.
        if p.is_gm(&world.data) {
            return;
        }
        let skills = world
            .objects
            .get_component::<components::skills::SkillBook>(&player_oid)
            .cloned()
            .unwrap_or_default();
        (p.class_id, p.level, skills.0)
    };
    let changes = maybe_skill_remove_on_delevel(world, player_oid, class_id, level, &mut known);
    if changes.is_empty() {
        return;
    }
    // Write the filtered book back, then sync the panel shortcuts.
    if let Some(book) = world
        .objects
        .get_component_mut::<components::skills::SkillBook>(&player_oid)
    {
        book.0 = known;
    }
    for &(skill_id, action) in &changes {
        match action {
            Some(new_level) => crate::game_loop::client::shortcuts::update_skill_shortcuts(
                world, player_oid, skill_id, new_level,
            ),
            None => crate::game_loop::client::shortcuts::remove_skill_shortcuts(
                world, player_oid, skill_id,
            ),
        }
    }
    recompute_passives_after_skill_change(world, player_oid, &changes);
}

/// Re-derive a live player's passive-skill stat contributions after a delevel
/// skill change: drop the removed skills' passive buffs, then re-fold the
/// armor-conditioned passives (a downgraded passive re-applies at its new
/// level). Only passive skills carry stat modifiers, so removing/downgrading an
/// active skill leaves the stats untouched here. Updates the stat components in
/// place but sends no packet — the caller (`set_level`) already broadcasts a
/// fresh `UserInfo` for the level change, so this avoids a redundant second one.
fn recompute_passives_after_skill_change(
    world: &mut World,
    player_oid: i32,
    changes: &[(i32, Option<i32>)],
) {
    let removed: Vec<i32> = changes
        .iter()
        .filter_map(|&(id, action)| action.is_none().then_some(id))
        .collect();
    if !removed.is_empty() {
        crate::game_loop::stats::context::with_stat_ctx(world, player_oid, |ctx| {
            for &skill_id in &removed {
                ctx.remove(skill_id);
            }
        });
    }
    // Re-fold conditioned passives from the corrected book (handles downgrades),
    // component-only — no send.
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, player_oid);
}

// ---------------------------------------------------------------------------
// Player death + revive
// ---------------------------------------------------------------------------
