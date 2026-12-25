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
/// anyone who didn't land the over-hit blow. The record stays for the quest
/// scripts, and is cleared once they have heard of the kill.
pub(crate) fn overhit_bonus(world: &mut World, npc_oid: i32, attacker_oid: i32, exp: f64) -> f64 {
    use crate::model::components::combat::Overhit;
    let Some(oh) = world.objects.get_component::<Overhit>(&npc_oid).copied() else {
        return 0.0;
    };
    // `overhitAttacker.asPlayer() == attacker`: a summon's blow is its owner's.
    let player = crate::game_loop::servitor::owner_of(world, oh.attacker).unwrap_or(oh.attacker);
    if player != attacker_oid {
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
    let percentage = ((oh.damage * 100.0) / max_hp).min(25.0);
    helpers::send_sm_bare_to_player(world, attacker_oid, sm_ids::OVER_HIT);
    helpers::send_to_player(
        world,
        attacker_oid,
        crate::network::server_packets::ex_magic_attack_info(
            oh.attacker,
            npc_oid,
            crate::network::server_packets::magic_attack_info::OVERHIT,
        ),
    );
    (percentage / 100.0) * exp
}

/// The vitality half of the kill reward: `updateVitalityPoints(
/// getVitalityPoints(level, exp, isRaid), true, false)`, for the solo branch
/// of `Attackable.calculateRewards` and for `Party.distributeXpAndSp`.
///
/// An ordinary monster costs vitality. `RaidBoss` and `GrandBoss` override
/// `getVitalityPoints` to `-super.getVitalityPoints(…)`, so a boss kill
/// **restores** it, by the same amount worked out with
/// `VitalityConsumeByBoss`.
///
/// Whether the call happens at all is the caller's side of Java:
/// * the solo branch asks `useVitalityRate()` first, which is
///   `RaidbossUseVitality` (False on this dist) for a `RaidBoss` and a flat
///   `false` for a `GrandBoss`, so a solo boss kill leaves vitality alone;
/// * the party branch asks nothing but `exp > 0`, so every rewarded member of
///   a party that kills a boss gets the restore, whatever the key says.
///
/// `is_raid` is Java's `_isRaid` / `target.isRaid()`: a `RaidBoss`, a
/// `GrandBoss`, **or a raid minion** (`Monster.onSpawn`:
/// `setIsRaidMinion(_master.isRaid())` sets `_isRaid` too). It picks the
/// divisor only. The sign flip is the two boss *classes'* override, so a
/// minion — a plain `Monster` — is charged, at the boss divisor.
pub(crate) fn consume_kill_vitality(
    world: &mut World,
    player_oid: i32,
    player_level: i32,
    t: &NpcTemplate,
    exp: f64,
    is_raid: bool,
) {
    if !world.cfg.character.enable_vitality {
        return;
    }
    let delta = crate::game_loop::character::vitality::kill_vitality_delta(
        world,
        t.level,
        t.exp,
        player_level,
        exp,
        is_raid,
    );
    // `RaidBoss.getVitalityPoints` / `GrandBoss.getVitalityPoints`.
    let delta = if t.is_raid() { -delta } else { delta };
    crate::game_loop::character::vitality::update_vitality_points(
        world, player_oid, delta, true, false,
    );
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
/// While fishing, the bonus is the fishing rod's `xpMultiplier` /
/// `spMultiplier` in place of the vitality/skill one. Amounts stay `f64` until
/// the final `Math.round`, as in Java, so the bonus never compounds a rounding
/// error.
pub(crate) fn add_exp_and_sp(
    world: &mut World,
    player_oid: i32,
    exp: f64,
    sp: f64,
    use_bonuses: bool,
) {
    // "Allowed to gain exp/sp?"
    if !can_gain_exp(world, player_oid) {
        return;
    }
    let (bonus_exp, bonus_sp) =
        if use_bonuses && crate::game_loop::activities::fishing::is_fishing(world, player_oid) {
            crate::game_loop::activities::fishing::rod_exp_sp_multipliers(world, player_oid)
        } else if use_bonuses {
            (
                crate::game_loop::character::vitality::exp_bonus_multiplier(world, player_oid),
                crate::game_loop::character::vitality::sp_bonus_multiplier(world, player_oid),
            )
        } else {
            (1.0, 1.0)
        };
    let (base_exp, base_sp) = (exp, sp);
    let (mut add_exp, mut add_sp) = (exp * bonus_exp, sp * bonus_sp);

    // Java `PlayerStat.addExpAndSp`: a nearby pet takes its cut **out of the
    // owner's award**, not on top of it — hunting with a pet costs the player
    // exp. The split happens after the bonuses, so the pet shares them.
    let (owner_ratio, pet_exp, pet_sp) =
        crate::game_loop::servitor::split_exp_with_pet(world, player_oid, add_exp, add_sp);
    if pet_exp > 0.0 || pet_sp > 0.0 {
        crate::game_loop::servitor::add_pet_exp(world, player_oid, pet_exp, pet_sp);
    }
    add_exp *= owner_ratio;
    add_sp *= owner_ratio;

    let (exp, sp) = (add_exp.round() as i64, add_sp.round() as i64);

    // `PlayableStat.addExp`: `.expoff`'s listener terminates the gain before
    // anything else hears of it.
    let exp_added = !exp_gain_off(world, player_oid);
    if exp_added {
        // `ON_PLAYABLE_EXP_CHANGED`, with the full `finalExp` before any level
        // cap trims it — `SoulEating`'s hook.
        crate::game_loop::skills::effects::souls::on_exp_gained(world, player_oid, exp);
        crate::game_loop::skills::effects::support::on_exp_gained(world, player_oid, exp);
    }

    let max_level = world.data.experience.max_level as i32;
    let cap = exp_cap(world, player_oid);
    let sp_ceiling = world.cfg.character.sp_ceiling();
    let (old_level, new_exp, sp_added) = {
        let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) else {
            return;
        };
        if exp_added {
            p.exp = (p.exp + exp.max(0)).min(cap);
        }
        // `PlayableStat.addSp`: false for a negative amount or at `MAX_SP`;
        // a gain that would cross it is trimmed to land exactly on it. A
        // negative `MaxSp` is Java's "unlimited" sentinel, which
        // `sp_ceiling` has already turned into `i64::MAX`.
        let sp_added = sp >= 0 && p.sp < sp_ceiling;
        if sp_added {
            p.sp = p.sp.saturating_add(sp).min(sp_ceiling);
        }
        (p.level, p.exp, sp_added)
    };
    // The three-way message: SP only, XP only, or both with their bonuses.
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
            sm_ids::YOU_HAVE_EARNED_S1_XP,
            &[SmParam::Long(exp)],
        );
    } else if exp > 0 || sp > 0 {
        helpers::send_sm_to_player(
            world,
            player_oid,
            sm_ids::YOU_HAVE_ACQUIRED_S1_XP_BONUS_S2_AND_S3_SP_BONUS_S4,
            &[
                SmParam::Long(exp),
                SmParam::Long((add_exp - base_exp).round() as i64),
                SmParam::Long(sp),
                SmParam::Long((add_sp - base_sp).round() as i64),
            ],
        );
    }

    if !exp_added {
        return;
    }
    // `PlayerStat.addExp`'s "Set new karma" block, which runs on the **uncapped**
    // amount that was asked for, not on what the level cap let through.
    reduce_karma_for_exp(world, player_oid, exp);

    let new_level = level_for_exp(world, new_exp, max_level);
    apply_level_change(world, player_oid, old_level, new_level);
}

/// The `EXPOFF` variable `.expoff` sets (`voiced/ExperienceGain`). Java
/// arms a listener that terminates every exp change while the player is
/// alive; the dead still take the death penalty.
pub(crate) fn exp_gain_off(world: &World, player_oid: i32) -> bool {
    helpers::player_var(world, player_oid, "EXPOFF") == Some("true")
        && world
            .objects
            .get_component::<components::stats::Vitals>(&player_oid)
            .is_none_or(|v| !v.dead)
}

/// `AccessLevel.canGainExp()`: the Banned and the GM levels 20–50 earn none.
fn can_gain_exp(world: &World, player_oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&player_oid)
        .is_none_or(|p| p.access_level_def(&world.data).gain_exp)
}

/// The most exp the player may hold: one point short of the level above the
/// highest one they may reach.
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
    // `SubClassHolder.setExp`: a dual class is not held to the cap.
    let reachable = if world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.is_subclass_active() && !p.is_dual_class_active())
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

/// `PlayerStat.addExp(value)`, the exp-only gain (`restoreExp`): the
/// exp-changed listeners with the full amount, the cap, the karma it works
/// off, then the level or the exp bar.
pub(crate) fn add_exp(world: &mut World, player_oid: i32, value: i64) {
    if !can_gain_exp(world, player_oid) || exp_gain_off(world, player_oid) {
        return;
    }
    crate::game_loop::skills::effects::souls::on_exp_gained(world, player_oid, value);
    crate::game_loop::skills::effects::support::on_exp_gained(world, player_oid, value);
    let cap = exp_cap(world, player_oid);
    let (old_level, new_exp) = {
        let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) else {
            return;
        };
        // `(getExp() + amount) < 0` changes nothing.
        if p.exp + value < 0 {
            return;
        }
        p.exp = (p.exp + value).min(cap.max(p.exp));
        (p.level, p.exp)
    };
    reduce_karma_for_exp(world, player_oid, value);
    let max_level = world.data.experience.max_level as i32;
    let new_level = level_for_exp(world, new_exp, max_level);
    apply_level_change(world, player_oid, old_level, new_level);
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
    // `isInsideZone(ZoneId.PVP)`: an arena, or a siege zone while its siege
    // runs.
    if !crate::game_loop::helpers::is_gm(world, player_oid)
        && crate::game_loop::combat::pvp::inside_pvp_zone(world, player_oid)
    {
        return;
    }
    let karma_lost = calculate_karma_lost(world, level, exp as f64);
    if karma_lost <= 0 {
        return;
    }
    // `setReputation(Math.min(getReputation() + karmaLost, 0))` — a PK working
    // their karma off stops at clean rather than going positive. Through the
    // setter, as Java: its `MAX_REPUTATION` ceiling, "Your reputation has been
    // changed to $s1." and the relation broadcast.
    crate::game_loop::combat::pvp::set_reputation(
        world,
        player_oid,
        (reputation + karma_lost).min(0),
    );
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

/// Java `PlayerStat.removeExpAndSp(exp, sp, sendMessage)`: `removeExp` when
/// `exp > 0`, `removeSp` when `sp > 0`, and, when either ran and
/// `send_message`, "Your XP has decreased by $s1." and "Your SP has decreased
/// by $s1." with the amounts asked for (both lines, either may read 0). The
/// mirror of [`add_exp_and_sp`]; `//remove_exp_sp` sends the lines, the
/// recipe's exp cost (`removeExp`) and Theorn's SP price (`setSp`) do not.
///
/// `removeExp` keeps the level when delevelling is off (`Delevel`) or the
/// level is at or under `DelevelMinimum`: the loss stops at the current
/// level's threshold. It never takes the last point of exp.
pub(crate) fn remove_exp_and_sp(
    world: &mut World,
    player_oid: i32,
    exp: i64,
    sp: i64,
    send_message: bool,
) {
    let max_level = world.data.experience.max_level as i32;
    let can_delevel = world.cfg.character.player_delevel;
    let delevel_minimum = world.cfg.character.delevel_minimum;
    let (old_level, new_exp) = {
        let Some(level) = helpers::level_of(world, player_oid) else {
            return;
        };
        let level_floor = world.data.experience.exp_for_level(level);
        let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) else {
            return;
        };
        if exp > 0 {
            let mut value = exp;
            if p.exp - value < level_floor && (!can_delevel || level <= delevel_minimum) {
                value = p.exp - level_floor;
            }
            if p.exp - value < 0 {
                value = p.exp - 1;
            }
            p.exp -= value;
        }
        if sp > 0 {
            // `removeSp`: never below 0.
            p.sp = (p.sp - sp).max(0);
        }
        (p.level, p.exp)
    };
    if exp <= 0 && sp <= 0 {
        return;
    }
    if send_message {
        helpers::send_sm_to_player(
            world,
            player_oid,
            sm_ids::YOUR_XP_HAS_DECREASED_BY_S1,
            &[SmParam::Long(exp)],
        );
        helpers::send_sm_to_player(
            world,
            player_oid,
            sm_ids::YOUR_SP_HAS_DECREASED_BY_S1,
            &[SmParam::Long(sp)],
        );
    }
    let new_level = level_for_exp(world, new_exp, max_level);
    apply_level_change(world, player_oid, old_level, new_level);
}

/// Land an exp change: relevel if the threshold moved, otherwise just refresh
/// the exp bar (Java `player.updateUserInfo()`).
///
/// `set_level` already broadcasts, so the `UserInfo` send is only needed on the
/// no-level-change path.
fn apply_level_change(world: &mut World, player_oid: i32, old_level: i32, new_level: i32) {
    if new_level != old_level {
        add_level(world, player_oid, old_level, new_level);
        notify_new_skills(world, player_oid, old_level);
        return;
    }
    crate::game_loop::character::player_info::send_user_info(world, player_oid);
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
/// at Java's own funnel rather than at each caller. `//set_level` also asks for
/// it directly, to pick the exp that goes with the level it will actually get.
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
    apply_level(world, player_oid, new_level, true);
    // `transform.onLevelUp(player)`.
    crate::game_loop::admin::transforms::on_transform_level_up(world, player_oid);
    let level = helpers::level_of(world, player_oid).unwrap_or(new_level);
    crate::game_loop::quests::dispatch::notify_level_changed(world, player_oid, old_level, level);
    // `LevelDailyMissionHandler`'s `ON_PLAYER_LEVEL_CHANGED` listener.
    crate::game_loop::clans::mission::on_level_changed(world, player_oid);
    // MentorGuide's `ON_PLAYER_LEVEL_CHANGED` listener.
    crate::game_loop::social::mentoring::on_level_changed(world, player_oid);
}

pub(crate) fn set_level(world: &mut World, player_oid: i32, new_level: i32) {
    apply_level(world, player_oid, new_level, false);
}

/// `PlayableStat.addExp`'s tail: a player who gained a level and has a skill
/// to learn gets `ExNewSkillToLearnByLevelUp`.
pub(crate) fn notify_new_skills(world: &World, player_oid: i32, old_level: i32) {
    let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
        return;
    };
    if p.level <= old_level {
        return;
    }
    let has = world
        .objects
        .get_component::<components::skills::SkillBook>(&player_oid)
        .is_some_and(|book| {
            world
                .data
                .skill_trees
                .has_available_skills(p.class_id, p.level, &book.0)
        });
    if has {
        helpers::send_to_player(
            world,
            player_oid,
            server_packets::ex_new_skill_to_learn_by_level_up(),
        );
    }
}

/// `via_add_level` marks the `addLevel` route, which does more than a bare
/// `setLevel`: HP and MP go to their new maximum (`PlayableStat.addLevel`),
/// friends and the clan are told, the weight and grade penalties are
/// rechecked and the recommendation panel is resent (`PlayerStat.addLevel`).
fn apply_level(world: &mut World, player_oid: i32, new_level: i32, via_add_level: bool) {
    let new_level = cap_level(world, new_level);
    // `setCurrentHp` / `setCurrentMp` do nothing on a dead character.
    let refill_hp_mp = via_add_level && !helpers::is_dead(world, player_oid);
    let leveled_up = {
        let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) else {
            return;
        };
        let up = new_level > p.level;
        p.level = new_level;
        up
    };
    // Vitals follow the level tables (`getMaxHp` etc. read level).
    {
        let data = &world.data;
        let Some((p, mut vitals, mut pvitals, base, mods, inventory, mut speeds, mut combat)) =
            world.objects.get_many_mut::<(
                &mut Player,
                &mut components::stats::Vitals,
                &mut components::stats::PlayerVitals,
                &components::stats::BaseStats,
                &components::stats::StatModifiers,
                &crate::model::inventory::Inventory,
                &mut components::stats::Speeds,
                &mut crate::model::components::stats::CombatStats,
            )>(&player_oid)
        else {
            return;
        };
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
        if leveled_up && refill_hp_mp {
            vitals.cur_hp = vitals.max_hp as f64;
            vitals.cur_mp = vitals.max_mp as f64;
        } else {
            vitals.cur_hp = vitals.cur_hp.min(vitals.max_hp as f64);
            vitals.cur_mp = vitals.cur_mp.min(vitals.max_mp as f64);
        }
        // `PlayerStat.addLevel`: a level gained refills CP.
        pvitals.cur_cp = if leveled_up {
            pvitals.max_cp as f64
        } else {
            pvitals.cur_cp.min(pvitals.max_cp as f64)
        };
        p.recalculate_stats(data, base, mods, inventory, &mut speeds, &mut combat);
    }

    // `rewardSkills`: grant the skills now reachable (autoGet only, or — with
    // `AutoLearnSkills` — every reachable class skill).
    reward_skills(world, player_oid);

    // `Player.checkPlayerSkills` (`PlayableStat.addLevel` on a delevel, and
    // inside `rewardSkills`): downgrade/remove any skill that now outranks the
    // level. No-op on a level-up (nothing sits above the higher level).
    check_player_skills(world, player_oid);
    // `rewardSkills` re-adds the race tree through `addSkill`, which replaces
    // an existing entry and so ends in `recalculateStats` on every level
    // change, up or down: a passive gated on `CheckLevel` (the XP runes,
    // Santa's Blessed Weapon, Dual Dagger Mastery's 81+) is re-read here. The
    // `UserInfo` below carries the result.
    crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, player_oid);

    if leveled_up {
        broadcast::broadcast_including_self(
            world,
            player_oid,
            &server_packets::social_action(player_oid, server_packets::SOCIAL_ACTION_LEVEL_UP),
        );
        if via_add_level {
            crate::game_loop::social::friends::on_level_up(world, player_oid);
        }
    }
    if via_add_level {
        crate::game_loop::clans::on_member_level_changed(world, player_oid);
        crate::game_loop::servitor::sync_pet_level_with_owner(world, player_oid);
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
            true,
            0,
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
    // `PartySmallWindowUpdate(this, true)` to the other members. J, fixed:
    // Java's `PlayerStat.addLevel` only runs `broadcastStatusUpdate`, whose
    // party window carries CP/HP/MP and never `LEVEL`, so the others kept
    // the old level until their window was rebuilt.
    crate::game_loop::party::notify_party_all(world, player_oid);
    if via_add_level {
        // `refreshOverloaded(true)` + `refreshExpertisePenalty()`.
        crate::game_loop::stats::weight::refresh_weight_penalty(world, player_oid);
        crate::game_loop::skills::expertise::refresh_expertise_penalty(world, player_oid);
    }
    if let Some(client_id) = helpers::client_for_player(world, player_oid)
        && let Some(user_info) =
            crate::game_loop::character::player_info::user_info_packet(world, player_oid)
    {
        if leveled_up {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOUR_LEVEL_HAS_INCREASED);
        }
        helpers::send_to_client(world, client_id, user_info);
        refresh_skill_list(world, player_oid);
        if via_add_level {
            crate::game_loop::character::reco::send_ex_vote(world, player_oid);
        }
    }
}

/// Java `Player.rewardSkills` skill selection: with `AutoLearnSkills` on,
/// `getAllAvailableSkills` ([`SkillTreeData::auto_learn_skills`]); otherwise
/// autoGet skills only. Returns the `(id, level)` pairs that are new or an
/// upgrade over `known`, and the known ids a learned entry's `<removeSkill>`
/// takes away (auto-learn only).
///
/// [`SkillTreeData::auto_learn_skills`]: crate::data::skill_tree::SkillTreeData::auto_learn_skills
#[allow(clippy::too_many_arguments)]
pub(crate) fn reward_skill_grants(
    data: &crate::data::GameData,
    cfg: &crate::config::CharacterConfig,
    class_id: i32,
    // `player.getRace()`, which a subclass of another race does not change.
    race: i32,
    level: i32,
    known: &rustc_hash::FxHashMap<i32, i32>,
    is_gm: bool,
    // `isDualClassActive()`, for the awakened test's Ertheia exception.
    dual_class_active: bool,
    replaced: &dyn Fn(i32) -> bool,
) -> (Vec<(i32, i32)>, Vec<i32>) {
    if cfg.auto_learn_skills {
        let learner = crate::data::skill_tree::Learner {
            class_id,
            level,
            known,
            awakened: data.categories.contains("SIXTH_CLASS_GROUP", class_id)
                && (race != crate::enums::Race::Ertheia.ordinal() || dual_class_active),
        };
        let race_enum = crate::enums::Race::from_ordinal(race);
        return data.skill_trees.auto_learn_skills(
            &learner,
            cfg.auto_learn_fs_skills,
            cfg.auto_learn_skills_without_items,
            !cfg.auto_learn_divine_inspiration && !is_gm,
            |id, lvl| {
                data.skill_trees.is_skill_allowed(
                    class_id,
                    race_enum,
                    is_gm,
                    id,
                    lvl,
                    data.skill_data.max_level(id),
                )
            },
            replaced,
            |id| data.skill_data.max_level(id),
        );
    }
    let mut granted = Vec::new();
    let mut seen: rustc_hash::FxHashMap<i32, i32> = rustc_hash::FxHashMap::default();
    let learner = crate::data::skill_tree::Learner {
        class_id,
        level,
        known,
        awakened: data.categories.contains("SIXTH_CLASS_GROUP", class_id),
    };
    let auto_get = data
        .skill_trees
        .auto_get_skills(&learner, race, |id| data.skill_data.max_level(id));
    for learn in auto_get {
        let cur = seen
            .get(&learn.skill_id)
            .copied()
            .unwrap_or_else(|| known.get(&learn.skill_id).copied().unwrap_or(0));
        if learn.skill_level > cur {
            seen.insert(learn.skill_id, learn.skill_level);
            granted.push((learn.skill_id, learn.skill_level));
        }
    }
    (granted, Vec::new())
}

/// The race-tree loop of `Player.rewardSkills`: every `raceSkillTree` entry of
/// `race` whose `getLevel` the character has reached, awakened or not
/// (`addSkill(getSkill(id, level), true)`). Returns the `(id, level)` pairs
/// `known` does not already hold at that level.
pub(crate) fn race_skill_grants(
    data: &crate::data::GameData,
    race: i32,
    level: i32,
    known: &rustc_hash::FxHashMap<i32, i32>,
) -> Vec<(i32, i32)> {
    data.skill_trees
        .race_skill_tree(race)
        .iter()
        .filter(|s| level >= s.get_level && known.get(&s.skill_id) != Some(&s.skill_level))
        .map(|s| (s.skill_id, s.skill_level))
        .collect()
}

/// `giveAvailableSkills`' "fix when learning toggle skills": a running toggle
/// the grant replaces is stopped (`REMOVED`), unless it is a necessary one.
pub(crate) fn stop_replaced_toggles(world: &mut World, player_oid: i32, granted: &[(i32, i32)]) {
    for &(id, lvl) in granted {
        let replaces_running =
            world.data.skill_data.get(id, lvl).is_some_and(|s| {
                s.operate_type == crate::model::skill::target::OperateType::Toggle
                    && !s.necessary_toggle
            }) && crate::game_loop::skills::abnormal::has_buff(world, player_oid, id);
        if replaces_running {
            crate::game_loop::skills::effects::handle_buff_expire(world, player_oid, id);
        }
    }
}

/// `giveAvailableSkills`' `skillCounter`: the granted ids `known` did not
/// hold at all (upgrades left out).
pub(crate) fn new_skill_count(
    granted: &[(i32, i32)],
    known: &rustc_hash::FxHashMap<i32, i32>,
) -> usize {
    granted
        .iter()
        .map(|&(id, _)| id)
        .filter(|id| known.get(id).copied().unwrap_or(0) == 0)
        .collect::<rustc_hash::FxHashSet<_>>()
        .len()
}

/// `Player.rewardSkills` for a live in-world player: grant the reachable
/// skills, persist them, and roll any upgrades into panel shortcuts. With
/// `AutoLearnSkills` it mirrors Java's `ShortCutInit` + "learned N skills"
/// notice.
pub(crate) fn reward_skills(world: &mut World, player_oid: i32) {
    let (class_id, race, level, known, is_gm, dual) = {
        let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
            return;
        };
        let skills = world
            .objects
            .get_component::<components::skills::SkillBook>(&player_oid)
            .cloned()
            .unwrap_or_default();
        (
            p.class_id,
            p.race,
            p.level,
            skills.0,
            p.is_gm(&world.data),
            p.is_dual_class_active(),
        )
    };
    let replaced: rustc_hash::FxHashSet<i32> = world
        .objects
        .get_component::<components::skills::ReplacedSkills>(&player_oid)
        .map(|r| r.replaced.keys().copied().collect())
        .unwrap_or_default();
    let (mut granted, removed) = reward_skill_grants(
        &world.data,
        &world.cfg.character,
        class_id,
        race,
        level,
        &known,
        is_gm,
        dual,
        &|id| replaced.contains(&id),
    );
    // `getAvailableSkills` / `getAvailableAutoGetSkills` skip a skill a
    // `ReplaceSkillBySkill` has swapped out: it is not in the book, but it is
    // not lost either.
    granted.retain(|(id, _)| !replaced.contains(id));
    // `getAllAvailableSkills`' `player.removeSkill(skill)`: a `<removeSkill>`
    // of an auto-learned entry takes the known skill, its effects and its
    // shortcuts.
    for id in removed {
        crate::game_loop::skills::remove_player_skill(world, player_oid, id);
        crate::game_loop::client::shortcuts::remove_skill_shortcuts(world, player_oid, id);
    }
    // Java's `rewardSkills` ends with `checkItemRestriction()` — **before**
    // any early exit, since a level or class change can invalidate worn gear
    // whether or not it also granted a skill. It is placed here rather than at
    // the tail for exactly that reason: the port returns early when nothing
    // was granted, which is the common case on a class change.
    crate::game_loop::items::check_item_restriction(world, player_oid);
    // The race tree, after the grants above and outside their count: no
    // shortcut update and no notice.
    let race_skills = race_skill_grants(&world.data, race, level, &known);
    if !race_skills.is_empty() {
        if let Some(book) = world
            .objects
            .get_component_mut::<components::skills::SkillBook>(&player_oid)
        {
            book.0.extend(race_skills);
        }
        crate::game_loop::stats::passive_skills::recompute_conditioned_passives(world, player_oid);
    }
    if granted.is_empty() {
        return;
    }
    // Only the auto-learn branch is `giveAvailableSkills`;
    // `giveAvailableAutoGetSkills` stops nothing.
    if world.cfg.character.auto_learn_skills {
        stop_replaced_toggles(world, player_oid, &granted);
    }
    // A raise of an id a transform currently grants lands under the
    // transform's level (Java's `_skills` beneath `_transformSkills`), so it
    // survives the untransform.
    let shadowed: Vec<i32> = match world
        .objects
        .get_component_mut::<components::skills::TransformGrantedSkills>(&player_oid)
    {
        Some(t) => granted
            .iter()
            .filter(|&&(id, lvl)| t.learn_under(id, lvl))
            .map(|&(id, _)| id)
            .collect(),
        None => Vec::new(),
    };
    if let Some(book) = world
        .objects
        .get_component_mut::<components::skills::SkillBook>(&player_oid)
    {
        for &(id, lvl) in granted.iter().filter(|(id, _)| !shadowed.contains(id)) {
            book.0.insert(id, lvl);
        }
    }
    for &(id, lvl) in &granted {
        // Memory-first: the grant already landed in the `SkillBook`; it persists
        // on the next flush. `updateShortCuts` — panel slots holding the skill
        // pick up the level (also in-memory).
        let sub = enchant_sub_level(world, player_oid, id);
        crate::game_loop::client::shortcuts::update_skill_shortcuts(
            world, player_oid, id, lvl, sub,
        );
    }
    if world.cfg.character.auto_learn_skills
        && let Some(client_id) = helpers::client_for_player(world, player_oid)
    {
        // `skillCounter`: the skills not known before, upgrades left out; no
        // panel and no notice when there is none.
        let count = new_skill_count(&granted, &known);
        if count == 0 {
            return;
        }
        if let Some(shortcuts) = world
            .objects
            .get_component::<crate::model::components::player::Shortcuts>(&player_oid)
        {
            helpers::send_to_client(
                world,
                client_id,
                server_packets::shortcut_init(
                    shortcuts,
                    crate::game_loop::items::appearance::player_shortcut_item_tail(
                        world, player_oid,
                    ),
                ),
            );
        }
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_2,
            &[SmParam::Text(format!(
                "You have learned {count} new skills."
            ))],
        );
    }
}

/// Java `Player.checkPlayerSkills` + `deacreaseSkillLevel`, as a reusable
/// filter: downgrade or remove the entries in `skills` that the character's
/// `level` no longer supports (Java's 9-level grace),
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
    skills: &mut rustc_hash::FxHashMap<i32, i32>,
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
        // Every Java caller gates on `!isGM() && DecreaseSkillOnDelevel`: a GM
        // keeps the skills its level no longer reaches.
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
            Some(new_level) => {
                let sub = enchant_sub_level(world, player_oid, skill_id);
                crate::game_loop::client::shortcuts::update_skill_shortcuts(
                    world, player_oid, skill_id, new_level, sub,
                )
            }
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

/// The enchant sub-level `player` holds for `skill_id`, 0 for none (Java's
/// `skill.getSubLevel()` on the known skill).
fn enchant_sub_level(world: &World, player: i32, skill_id: i32) -> i32 {
    world
        .objects
        .get_component::<components::skills::SkillEnchants>(&player)
        .and_then(|e| e.0.get(&skill_id).copied())
        .unwrap_or(0)
}
