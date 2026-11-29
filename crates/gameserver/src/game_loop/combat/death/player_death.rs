use super::add_level;
use super::die_options;
use super::level_for_exp;
use super::on_die_drop_item;
use crate::game_loop::abnormal::has_buff;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::net::broadcast;
use crate::model::Player;
use crate::model::components::combat::Intent;
use crate::model::components::space::Movement;
use crate::model::components::stats::StatModifiers;
use crate::model::components::stats::Vitals;
use crate::network::server_packets;
use crate::world::World;

/// `Player.doDie`: mark dead, stop everything, apply the XP penalty,
/// broadcast `Die` with the to-village flag.
pub(crate) fn player_do_die(world: &mut World, player_oid: i32, killer_oid: i32) {
    // `Player.doDie`: "Stop auto peel."
    crate::game_loop::items::auto_peel::stop(world, player_oid);
    // Every consequence of this death is Java's `killer.getActingPlayer()`, not
    // "the killer object": a kill landed by someone's **summon** carries the
    // same PK counter, karma, clan-war credit and exp-penalty relief as one
    // they landed themselves.
    //
    // Resolved once at the top rather than at each site. It was previously
    // shadowed part-way down, which happened to cover everything below it —
    // but any code added *above* that point would silently have used the raw
    // id, and there is no signal when that goes wrong.
    let raw_killer_oid = killer_oid;
    let killer_oid = crate::game_loop::combat::pvp::acting_player(world, killer_oid);
    {
        // The `Player` half is the "is this actually a player?" test —
        // `get_many_mut` yields `None` unless every component is present — so
        // it is fetched and not read.
        let Some((_player, mut vitals)) = world
            .objects
            .get_many_mut::<(&mut Player, &mut Vitals)>(&player_oid)
        else {
            return;
        };
        if vitals.dead {
            return;
        }
        vitals.dead = true;
        vitals.cur_hp = 0.0;
        world.objects.remove_component::<Movement>(&player_oid);
        world.objects.remove_component::<Intent>(&player_oid);
        world
            .objects
            .remove_component::<crate::model::components::combat::QueuedAction>(&player_oid);
        crate::game_loop::combat::target::set_ref(world, player_oid, None);
    }
    // `Creature.doDie`'s `ON_CREATURE_KILLED`, notified on the killer itself.
    crate::game_loop::skills::effects::fire_kill_triggers(world, raw_killer_oid, player_oid);
    // `Creature.doDie`'s player-killer block: the kill effect style first.
    crate::game_loop::character::character_style::on_kill(world, raw_killer_oid, player_oid);
    // `Creature.doDie`'s `killer.isPlayer()` block (Brutality): the killer
    // itself, so a summon's kill does not count.
    crate::game_loop::character::class_points::on_kill(world, raw_killer_oid);
    // Any cast dies with the caster (`abortCast`; also stops pre-launch
    // packets via the seq mismatch).
    crate::game_loop::skills::cast::abort_cast(world, player_oid);

    // `Playable.doDie`'s buff block: death normally strips everything, unless
    // Noblesse Blessing is up — then only the blessing goes.
    stop_effects_on_death(world, player_oid);

    // `Player.doDie`'s `stopWaterTask()`: a corpse doesn't drown. Without this
    // the breath gauge would keep ticking damage into a dead body, and the bar
    // would still be on screen at the death dialog.
    crate::game_loop::space::water::stop_water_task(world, player_oid);

    // `Player.doDie`: `if (_agathionId != 0) setAgathionId(0);` — the field
    // only, with no packet; the client catches up on the next `CharInfo`.
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.agathion_id = 0;
    }

    // `Player.doDie`'s reputation block: a player killer takes the PvP/PK
    // consequences (counters, karma) for this death.
    if world.objects.has_component::<Player>(&killer_oid) {
        // `setTotalDeaths`: any player's kill, a self-kill too, wherever.
        if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
            p.total_deaths += 1;
        }
        if killer_oid != player_oid {
            crate::game_loop::character::revenge::add_new_kill(world, player_oid, killer_oid);
        }
        crate::game_loop::combat::pvp::on_kill_update_pvp_reputation(world, killer_oid, player_oid);
        // `Player.doDie`'s pvp/pk item reward (`Custom/PvpRewardItem.ini`),
        // paid to the killer and chosen by whether the victim was flagged. Its
        // own zone/instance guards live in the config, so it runs even where
        // the reputation block above bails out.
        crate::game_loop::combat::pvp::pay_kill_reward(world, killer_oid, player_oid);
    }
    // `Player.doDie`'s announce (`Custom/PvpAnnounce.ini`): a non-GM player
    // killer, or a fake player. The PK line names the acting player, the PvP
    // line the raw killer (a summon's own name), as Java does.
    let fpc_kill = crate::game_loop::npc::fake_player::is_fake_player(world, raw_killer_oid);
    let pk = world.objects.has_component::<Player>(&killer_oid);
    if world.cfg.pvp_announce.enabled
        && ((pk && !crate::game_loop::helpers::is_gm(world, killer_oid)) || fpc_kill)
    {
        let victim_name = crate::game_loop::helpers::object_name(world, player_oid);
        let flagged = world
            .objects
            .get_component::<crate::model::components::combat::PvpState>(&player_oid)
            .is_some_and(|f| f.flag != 0);
        let killer_name = if flagged {
            crate::game_loop::helpers::object_name(world, raw_killer_oid)
        } else {
            crate::game_loop::helpers::object_name(
                world,
                if pk { killer_oid } else { raw_killer_oid },
            )
        };
        crate::game_loop::combat::pvp::announce_kill(world, !flagged, &killer_name, &victim_name);
    }
    // `fpcKill && FAKE_PLAYER_KILL_KARMA && _pvpFlag == 0 && getReputation() >= 0`:
    // the fake player that killed a lawful, unflagged player turns red.
    if fpc_kill && world.cfg.fake_players.kill_karma {
        let lawful_unflagged = world
            .objects
            .get_component::<crate::model::components::combat::PvpState>(&player_oid)
            .is_none_or(|f| f.flag == 0)
            && world
                .objects
                .get_component::<Player>(&player_oid)
                .is_some_and(|p| p.reputation >= 0);
        if lawful_unflagged
            && let Some(npc) = world
                .objects
                .get_component_mut::<crate::model::npc::Npc>(&raw_killer_oid)
        {
            npc.reputation -= 150;
        }
    }

    // Java `Player.doDie`: losing a cursed weapon on death is an if/else-if
    // chain with the ordinary item drop — a cursed wielder drops *the weapon*
    // (or it vanishes on the disappear roll) and never scatters their bag.
    let was_cursed = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.cursed_weapon_equipped_id != 0);
    // Java's `droppedItems`, for `ExDieInfo`.
    let mut dropped_items = Vec::new();
    if was_cursed {
        crate::game_loop::items::cursed_weapon::on_wielder_death(world, player_oid, killer_oid);
    } else if crate::game_loop::siege::combat_flag::on_holder_death(world, player_oid) {
        // A Combat Flag holder loses the flag instead.
    } else {
        // Java's final `else`: with no cursed weapon and no flag, and a
        // killer who does not wield a cursed weapon, the victim loses items,
        // the clan war counts the kill, and the exp penalty runs.
        let killer_cursed = world
            .objects
            .get_component::<Player>(&killer_oid)
            .is_some_and(|p| p.cursed_weapon_equipped_id != 0);
        if !killer_cursed {
            // `onDieDropItem` — a PK (or anyone a monster killed) can lose
            // part of their inventory to the penalty bag.
            dropped_items = on_die_drop_item(world, player_oid, killer_oid);

            // Clan-war kill bookkeeping (`ClanWar.onKill`): only outside
            // PVP/siege zones, killer and victim both clanned players.
            // (`clan_war_on_kill` itself exempts academy members; the AntiFeed
            // check stays unported.)
            let in_free_death_zone = crate::game_loop::space::zones::has_zone_flag(
                world,
                player_oid,
                crate::data::zone_data::ZoneKind::Pvp,
            ) || crate::game_loop::space::zones::has_zone_flag(
                world,
                player_oid,
                crate::data::zone_data::ZoneKind::Siege,
            );
            if !in_free_death_zone && world.objects.has_component::<Player>(&killer_oid) {
                crate::game_loop::clans::clan_war_on_kill(world, killer_oid, player_oid);
            }
            // `!isLucky() && !insidePvpZone && !isOnEvent()`: arena, siege and
            // event deaths are free. `calculateDeathExpPenalty(killer)`
            // quarters the loss when the killer is a clan-war enemy.
            if !in_free_death_zone
                && !crate::game_loop::events::arena::is_on_event(world, player_oid)
            {
                let at_war = {
                    let kc = clan_of_or_zero(world, killer_oid);
                    let vc = clan_of_or_zero(world, player_oid);
                    crate::game_loop::clans::at_war_between(world, kc, vc)
                };
                apply_death_exp_penalty_ex(world, player_oid, at_war, Some(killer_oid));
            }
        }
    }

    // `Player.doDie`'s "Karma reduction tempfix": a negative reputation loses a
    // quarter on each death, and snaps to 0 when that leaves it above -20.
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid)
        && p.reputation < 0
    {
        let new_rep = p.reputation - p.reputation / 4;
        p.reputation = if new_rep < -20 { new_rep } else { 0 };
    }

    // `sendPacket(new ExDieInfo(droppedItems, lastDamageTaken))`: the log is
    // copied, not cleared — only a revive or a stance end empties it.
    let log: Vec<_> = world
        .objects
        .get_component::<crate::model::components::combat::LastDamageTaken>(&player_oid)
        .map(|l| l.0.iter().cloned().collect())
        .unwrap_or_default();
    crate::game_loop::helpers::send_to_player(
        world,
        player_oid,
        server_packets::ex_die_info(&dropped_items, &log),
    );

    let opts = die_options(world, player_oid);
    broadcast::broadcast_including_self(world, player_oid, &server_packets::die(player_oid, opts));
    broadcast::broadcast_including_self(
        world,
        player_oid,
        &server_packets::status_update(
            player_oid,
            &[(server_packets::status_update_type::CUR_HP, 0)],
        ),
    );

    // TvT scoring + respawn (Java's `onPlayerDeath` `ON_CREATURE_DEATH`
    // listener): a kill on the enemy team scores, and the victim is queued for
    // a timed arena respawn. `killer_oid` is already the acting player.
    {
        use crate::game_loop::events::{ctf, tvt};
        tvt::on_player_death(world, &ctf::CTF, player_oid, killer_oid);
        tvt::on_player_death(world, &tvt::TVT, player_oid, killer_oid);
    }
    crate::game_loop::events::deathmatch::on_player_death(world, player_oid, killer_oid);

    // `Player.doDie`'s tail: the corpse clock of a timed hunting zone, or of
    // `DisconnectAfterDeath`.
    super::decay::on_player_death(world, player_oid);

    // `Instance.onDeath`: a corpse in an instance is expelled after
    // `EjectDeadPlayerTime` minutes unless it is resurrected first.
    crate::game_loop::space::instances::arm_eject_on_death(world, player_oid);
}

/// `Playable.doDie`'s effect block.
///
/// Java: a `NOBLESS_BLESSING` (or `RESURRECTION_SPECIAL`) holder stops *only*
/// that effect and keeps the rest of its buffs through death and the following
/// resurrection; everyone else runs
/// `stopAllEffectsExceptThoseThatLastThroughDeath`, which strips every active
/// buff whose skill isn't `<stayAfterDeath>`.
///
/// Both flags spare the buff list as of G34 S4: `ResurrectionSpecial`
/// (Salvation 1410, Soul of the Phoenix 438) landed the second source, and
/// being stripped here is exactly what fires its revive proposal.
///
/// Passive entries are skipped: Java's sweep runs over `EffectList._actives`
/// only, while this port parks the grade-penalty passives in the same `Buffs`
/// vec — dropping those would silently unwind a passive's stat pump on death.
#[cfg(test)]
pub(crate) fn stop_effects_on_death_for_test(world: &mut World, player_oid: i32) {
    stop_effects_on_death(world, player_oid);
}

fn stop_effects_on_death(world: &mut World, player_oid: i32) {
    use crate::model::skill::effect_flag;

    // Java tests the two flags separately but does the same thing for each:
    // stop that one effect, keep the rest.
    let sparing = effect_flag::NOBLESS_BLESSING | effect_flag::RESURRECTION_SPECIAL;
    let blessed = crate::game_loop::abnormal::flags_of(world, player_oid) & sparing != 0;
    if !blessed {
        stop_all_effects_except_those_that_last_through_death(world, player_oid);
        return;
    }
    // `stopEffects(EffectFlag.NOBLESS_BLESSING)` /
    // `stopEffects(EffectFlag.RESURRECTION_SPECIAL)` — that effect and nothing
    // else.
    crate::game_loop::skills::effects::expire_buffs_where(world, player_oid, |_, buff| {
        !buff.passive && buff.effect_flags & sparing != 0
    });
}

/// `Creature.stopAllEffectsExceptThoseThatLastThroughDeath`: every active
/// effect whose skill isn't `<stayAfterDeath>` (passives are skipped, as
/// above).
pub(crate) fn stop_all_effects_except_those_that_last_through_death(world: &mut World, oid: i32) {
    crate::game_loop::skills::effects::expire_buffs_where(world, oid, |world, buff| {
        !buff.passive
            && !world
                .data
                .skill_data
                .get(buff.skill_id, buff.skill_level)
                .is_some_and(|s| s.stay_after_death)
    });
}

/// Java `Player.isLucky()` — `getLevel() <= 9 && isAffectedBySkill(194)`.
///
/// The `Lucky` effect itself is empty in Java (its handler carries only a
/// `canStart` guard), so the buff's **presence** is the whole mechanic: it
/// exempts a newbie from the death exp penalty. Java's other reader is
/// `PlayerStat.updateVitalityPoints`, where being lucky skips vitality
/// consumption outright; `vitality::update_vitality_points` calls this for
/// exactly that.
pub(crate) fn is_lucky(world: &World, player_oid: i32) -> bool {
    /// `CommonSkill.LUCKY`.
    const LUCKY_SKILL_ID: i32 = 194;
    world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.level <= 9)
        && has_buff(world, player_oid, LUCKY_SKILL_ID)
}

/// `Player.calculateDeathExpPenalty` + `PlayableStat.removeExp` (with the
/// `Delevel`/`DelevelMinimum` clamping) + the SM 539 notice.
/// `calculateDeathExpPenalty`'s killer branch — which of the three
/// `REDUCE_EXP_LOST_BY_*` stats scales the loss. Java's `if/else if` order is
/// raid → monster → playable, and a `null` killer skips all three.
fn reduce_exp_lost_mul(world: &World, player_oid: i32, killer_oid: Option<i32>) -> f64 {
    use crate::model::stats::Stat;
    let Some(killer) = killer_oid else {
        return 1.0;
    };
    let template = world
        .objects
        .get_component::<crate::model::npc::Npc>(&killer)
        .and_then(|n| world.data.npc_data.get(n.npc_id));
    let stat = if template.is_some_and(|t| t.is_raid()) {
        Stat::ReduceExpLostByRaid
    } else if template.is_some_and(|t| t.is_monster()) {
        Stat::ReduceExpLostByMob
    } else if crate::game_loop::helpers::is_playable(world, killer) {
        Stat::ReduceExpLostByPvp
    } else {
        return 1.0;
    };
    world
        .objects
        .get_component::<StatModifiers>(&player_oid)
        .map(|m| crate::model::stat_finalize::finalize(m, stat, 1.0))
        .unwrap_or(1.0)
}

pub(crate) fn apply_death_exp_penalty(world: &mut World, player_oid: i32) {
    apply_death_exp_penalty_ex(world, player_oid, false, None);
}

/// The killer-aware variant: `at_war_with_killer` quarters the loss (Java's
/// `lostExp /= 4` for a clan-war death).
pub(crate) fn apply_death_exp_penalty_ex(
    world: &mut World,
    player_oid: i32,
    at_war_with_killer: bool,
    // Java `calculateDeathExpPenalty(killer)` — the killer picks which of the
    // three `REDUCE_EXP_LOST_BY_*` stats applies. `None` is Java's
    // `killer == null`, which skips the whole branch.
    killer_oid: Option<i32>,
) {
    // `Player.doDie`: "Should not penalize player when lucky, in a PvP zone or
    // event" — `isLucky()` is `getLevel() <= 9 && isAffectedBySkill(LUCKY)`,
    // i.e. the newbie Lucky (194) buff. Ported here rather than at the call
    // site because every caller of this function is a death penalty (G34 S4).
    if is_lucky(world, player_oid) {
        return;
    }
    let (level, exp) = {
        let Some(p) = world.objects.get_component::<Player>(&player_oid) else {
            return;
        };
        (p.level, p.exp)
    };
    let max_level = world.data.experience.max_level as i32;
    let percent = world.data.experience_loss.percent_lost(level);
    let (lo, hi) = if level < max_level {
        (
            world.data.experience.exp_for_level(level),
            world.data.experience.exp_for_level(level + 1),
        )
    } else {
        (
            world.data.experience.exp_for_level(max_level - 1),
            world.data.experience.exp_for_level(max_level),
        )
    };
    // `calculateDeathExpPenalty`'s killer branch: a raid, an ordinary monster
    // or a playable each scale the lost *percentage* by their own stat
    // (`Residence Death Fortune` 610 grants the mob one at ×0.88).
    let mut percent = percent * reduce_exp_lost_mul(world, player_oid, killer_oid);
    // `if (getReputation() < 0) percentLost *= Config.RATE_KARMA_EXP_LOST;` —
    // a PK can be made to lose more (or less) than everyone else. 1 here.
    if world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.reputation < 0)
    {
        percent *= world.cfg.rates.rate_karma_exp_lost;
    }
    // `currentLevelExp` is 0 for an event player, so nothing is lost.
    let current_level_exp = if crate::game_loop::events::arena::is_on_event(world, player_oid) {
        0
    } else {
        hi - lo
    };
    let mut lost = 0;
    if current_level_exp > 0 {
        lost = ((current_level_exp as f64) * percent / 100.0).round() as i64;
        // "Capping loss to 10% of current level experience."
        lost = lost.min(current_level_exp / 10);
        if at_war_with_killer {
            lost /= 4;
        }
    }

    // `removeExp`'s delevel clamp: without delevel (or at/below the floor)
    // exp can't drop below the current level's threshold.
    let can_delevel =
        world.cfg.character.player_delevel && level > world.cfg.character.delevel_minimum;
    if !can_delevel {
        lost = lost.min(exp - world.data.experience.exp_for_level(level));
    }
    lost = lost.min(exp - 1).max(0);
    if lost == 0 {
        return;
    }

    let new_exp = exp - lost;
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.exp = new_exp;
        // Java keeps `_expBeforeDeath` and subtracts; the difference is the
        // only thing a resurrection reads, so record that directly.
        p.lost_exp_on_death = lost;
    }
    // `getStat().removeExp(lostExp)` sends no message.
    let new_level = level_for_exp(world, new_exp, max_level);
    if new_level != level {
        add_level(world, player_oid, level, new_level);
    }
}
