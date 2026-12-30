use super::add_level;
use super::die_options;
use super::level_for_exp;
use super::on_die_drop_item;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers;
use crate::game_loop::helpers::send_sm_to_player;
use crate::game_loop::net::broadcast;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::combat::Intent;
use data::model::components::space::Movement;
use data::model::components::stats::StatModifiers;
use data::model::components::stats::Vitals;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

/// `Player.doDie`: mark dead, stop everything, apply the XP penalty,
/// broadcast `Die` with the to-village flag.
pub(crate) fn player_do_die(world: &mut World, player_oid: i32, killer_oid: i32) {
    // `PlayerStatus.reduceHp`: nobody dies in an Olympiad match.
    if crate::game_loop::olympiad::in_match(world, player_oid) {
        if !crate::game_loop::helpers::is_dead(world, player_oid) {
            crate::game_loop::olympiad::matches::fall(world, player_oid);
        }
        return;
    }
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
    // Java's `killer != null`: callers pass 0 for a death nobody caused, and
    // `Player.doDie` then skips the lost-exp reset, Shilen's Breath, the drop
    // and the exp penalty.
    let has_killer = raw_killer_oid != 0;
    // "It must happen right before death, because buffs aren't applied on
    // dead characters." Java asks it of the killer itself, a summon included.
    if !crate::game_loop::helpers::is_dead(world, player_oid) {
        super::shilens_breath::on_death(world, player_oid, raw_killer_oid);
    }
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
            .remove_component::<data::model::components::combat::MoveToIntent>(&player_oid);
        // `clientNotifyDead`: `_target = null; _castTarget = null`.
        world
            .objects
            .remove_component::<data::model::components::combat::AiTarget>(&player_oid);
        world
            .objects
            .remove_component::<data::model::components::combat::CastTargetLastSeen>(&player_oid);
        world
            .objects
            .remove_component::<data::model::components::combat::QueuedAction>(&player_oid);
        world
            .objects
            .remove_component::<data::model::components::combat::PendingEquip>(&player_oid);
        // `Creature.doDie`'s `setTarget(null)`: with `TargetUnselected`, or the
        // client keeps showing a target the server no longer has.
        crate::game_loop::combat::target::drop_target_notify(world, player_oid);
    }
    // `Player.doDie`: "Clear resurrect xp calculation" — `setExpBeforeDeath(0)`
    // at every death with a killer, so a death that costs no exp cannot have
    // an older death's loss restored by the resurrection that follows.
    if has_killer && let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.lost_exp_on_death = 0;
    }
    // `Creature.doDie`'s `ON_CREATURE_KILLED`, notified on the killer itself.
    crate::game_loop::skills::effects::fire_kill_triggers(world, raw_killer_oid, player_oid);
    // Any cast dies with the caster (`abortCast`; also stops pre-launch
    // packets via the seq mismatch).
    crate::game_loop::skills::cast::abort_cast(world, player_oid);

    // `Playable.doDie`'s buff block: death normally strips everything, unless
    // Noblesse Blessing is up — then only the blessing goes.
    stop_effects_on_death(world, player_oid);
    charm_of_courage_on_death(world, player_oid);
    battleground_death_syndrome(world, player_oid);

    // `Player.doDie`: "Unsummon Cubics" — every cubic deactivates.
    crate::game_loop::skills::cubic::stop_cubics(world, player_oid);

    // `Player.doDie`'s Doppelganger loop (F46: Java's list never holds them).
    crate::game_loop::npc::doppelganger::remove_all_of(world, player_oid);

    // `Player.doDie`: `if (_agathionId != 0) setAgathionId(0)`, with no packet.
    crate::game_loop::skills::cubic::clear_agathion(world, player_oid);

    // `Player.doDie`: every servitor `cancelAction()`s (a betrayed one says
    // it is not listening instead).
    crate::game_loop::servitor::on_owner_death(world, player_oid);

    // `Player.doDie`'s `stopWaterTask()`: a corpse doesn't drown. Without this
    // the breath gauge would keep ticking damage into a dead body, and the bar
    // would still be on screen at the death dialog.
    crate::game_loop::space::water::stop_water_task(world, player_oid);

    // `Player.doDie`'s `if (isMounted()) stopFeed()`: a dead rider's mount
    // stops eating (and so cannot run dry and throw the corpse off).
    crate::game_loop::admin::mounts::stop_feed(world, player_oid);

    // `Player.doDie`'s `fpcKill`: a fake player that kills a clean player
    // loses 150 reputation.
    crate::game_loop::npc::fake_player::on_player_killed(world, player_oid, raw_killer_oid);
    // `Player.doDie`'s "announce pvp/pk" (`AnnouncePkPvP`): a player killer
    // who is no GM, or a fake player; PK when this player died unflagged.
    // J, fixed: Java names `killer.getName()` in the PvP line — a summon's own
    // name for a summon's kill — but the player behind it in the PK line; both
    // lines name the player here.
    let pk_is_player = world.objects.has_component::<Player>(&killer_oid);
    if (pk_is_player && !crate::game_loop::helpers::is_gm(world, killer_oid))
        || crate::game_loop::npc::fake_player::is_fake(world, raw_killer_oid)
    {
        let victim_flagged = crate::game_loop::combat::pvp::flag_of(world, player_oid) != 0;
        let killer_name =
            crate::game_loop::npc::fake_player::object_name(world, killer_oid).unwrap_or_default();
        let target_name = crate::game_loop::helpers::player_name_or_empty(world, player_oid);
        crate::game_loop::combat::pvp::announce_pk_pvp(
            world,
            &killer_name,
            &target_name,
            !victim_flagged,
        );
    }
    // `Player.doDie`'s reputation block: a player killer takes the PvP/PK
    // consequences (counters, karma) for this death.
    if world.objects.has_component::<Player>(&killer_oid) {
        crate::game_loop::combat::pvp::on_kill_update_pvp_reputation(world, killer_oid, player_oid);
        // `Player.doDie`'s pvp/pk item reward (`Custom/PvpRewardItem.ini`),
        // paid to the killer and chosen by whether the victim was flagged. Its
        // own zone/instance guards live in the config, so it runs even where
        // the reputation block above bails out.
        crate::game_loop::combat::pvp::pay_kill_reward(world, killer_oid, player_oid);
        // `GainakSiege.onPlayerDeath`: a kill on Gainak's battlefield at war.
        (world.script_hooks.on_player_killed)(world, raw_killer_oid, player_oid);
    }

    // Java `Player.doDie`: losing a cursed weapon on death is an if/else-if
    // chain with the ordinary item drop and the exp penalty — a cursed wielder
    // drops *the weapon* (or it vanishes on the disappear roll), a combat-flag
    // carrier drops the flag, and neither scatters their bag nor loses exp.
    // The whole chain sits inside `if (killer != null)`.
    let was_cursed = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.cursed_weapon_equipped_id != 0);
    if !has_killer {
        // No killer: no drop, no clan-war credit, no exp penalty.
    } else if was_cursed {
        crate::game_loop::items::cursed_weapon::on_wielder_death(world, player_oid, killer_oid);
    } else if crate::game_loop::npc::teleporter::has_combat_flag(world, player_oid) {
        crate::game_loop::fort::flags::drop_flag(world, player_oid);
    } else if !world
        .objects
        .get_component::<Player>(&killer_oid)
        .is_some_and(|p| p.cursed_weapon_equipped_id != 0)
    {
        // `if ((pk == null) || !pk.isCursedWeaponEquipped())`: a death to a
        // cursed-weapon wielder drops nothing and costs no exp.
        //
        // `onDieDropItem` — a PK (or anyone a monster killed) can scatter part
        // of their inventory on the ground. Runs before the XP penalty.
        on_die_drop_item(world, player_oid, raw_killer_oid);

        // `insidePvpZone = isInsideZone(PVP) || isInsideZone(SIEGE)`. A siege
        // zone carries both flags only while its siege runs
        // (`SiegeZone.onEnter`), so a death beside a castle at peace is an
        // ordinary one.
        let inside_pvp_zone = crate::game_loop::combat::pvp::inside_pvp_zone(world, player_oid);
        // Clan-war kill bookkeeping (Java `Player.doDie` → `ClanWar.onKill`):
        // only outside PVP/siege zones, killer and victim both clanned players.
        // (`clan_war_on_kill` itself exempts academy members, as Java does; the
        // AntiFeed check stays unported.)
        if !inside_pvp_zone && world.objects.has_component::<Player>(&killer_oid) {
            crate::game_loop::clans::clan_war_on_kill(world, killer_oid, player_oid);
        }
        // "Should not penalize player when lucky, in a PvP zone or event."
        // (`is_lucky` is tested inside the penalty.)
        if !inside_pvp_zone && !crate::game_loop::events::tvt::is_on_event(world, player_oid) {
            // Java `calculateDeathExpPenalty(killer)` quarters the loss when
            // the killer is a clan-war enemy — `atWarWith`: any war state, and
            // never for an academy member on either side.
            let at_war = {
                let kc = clan_of_or_zero(world, killer_oid);
                let vc = clan_of_or_zero(world, player_oid);
                crate::game_loop::clans::at_war_between(world, kc, vc)
                    && !crate::game_loop::clans::academy::is_academy_member(world, killer_oid)
                    && !crate::game_loop::clans::academy::is_academy_member(world, player_oid)
            };
            apply_death_exp_penalty_ex(world, player_oid, at_war, Some(killer_oid));
        }
    }

    // `Player.doDie`'s "Karma reduction tempfix", run at every death, killer
    // or not: a quarter of the karma is worked off, and what is left above
    // -20 is forgiven.
    let reputation = world
        .objects
        .get_component::<Player>(&player_oid)
        .map_or(0, |p| p.reputation);
    if reputation < 0 {
        let new_rep = reputation - reputation / 4;
        crate::game_loop::combat::pvp::set_reputation(
            world,
            player_oid,
            if new_rep < -20 { new_rep } else { 0 },
        );
    }

    let opts = die_options(world, player_oid);
    broadcast::broadcast_including_self(world, player_oid, &server_packets::die(player_oid, opts));
    broadcast::broadcast_including_self(
        world,
        player_oid,
        &server_packets::status_update(
            player_oid,
            true,
            0,
            &[(server_packets::status_update_type::CUR_HP, 0)],
        ),
    );

    // TvT scoring + respawn (Java's `onPlayerDeath` `ON_CREATURE_DEATH`
    // listener): a kill on the enemy team scores, and the victim is queued for
    // a timed arena respawn. `killer_oid` is already the acting player. The
    // other arenas count the same way.
    crate::game_loop::events::on_player_death(world, player_oid, killer_oid);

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

/// `SiegeZone.onDieInside`, from `ZoneRegion.onDeath`: one who falls in a
/// running siege they take part in (`isRegisteredOnThisSiegeField`) gets
/// Battleground Death Syndrome (5660), a level more each time, up to 5. It
/// stays after death.
fn battleground_death_syndrome(world: &mut World, player_oid: i32) {
    const SYNDROME: i32 = 5660;
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, player_oid) else {
        return;
    };
    let side = world
        .objects
        .get_component::<Player>(&player_oid)
        .map_or(0, |p| p.siege_side);
    let fields: Vec<i32> = world
        .data
        .zone_data
        .siege_residences_at(pos.x, pos.y, pos.z)
        .filter(|id| world.sieges.get(id).is_some_and(|s| s.in_progress))
        .filter(|&id| side == id || (81..=89).contains(&side))
        .collect();
    for _ in fields {
        let level = world
            .objects
            .get_component::<data::model::components::skills::Buffs>(&player_oid)
            .and_then(|b| b.0.iter().find(|e| e.skill_id == SYNDROME))
            .map_or(1, |e| (1 + e.skill_level).min(5));
        if let Some(skill) = world.data.skill_data.get(SYNDROME, level).cloned() {
            crate::game_loop::skills::effects::apply_skill_effects(
                world, player_oid, player_oid, &skill,
            );
        }
    }
}

fn stop_effects_on_death(world: &mut World, player_oid: i32) {
    use data::model::skill::effect_flag;

    // Java tests the two flags separately but does the same thing for each:
    // stop that one effect, keep the rest.
    crate::game_loop::skills::effects::stop_effects_on_death(
        world,
        player_oid,
        effect_flag::NOBLESS_BLESSING | effect_flag::RESURRECTION_SPECIAL,
    );
}

/// `Playable.doDie`'s Charm of Courage block: the charm is spent by any
/// death, and a death in a siege first offers the on-the-spot resurrection.
///
/// Java routes the offer through `reviveRequest(self, false, 0, 0, 0, 0)`,
/// which sees the charm still set and sends the charm's own dialog with a
/// 60 s timer. Power 0 restores no XP; the answer takes the plain revive.
fn charm_of_courage_on_death(world: &mut World, player_oid: i32) {
    use data::model::components::player::CharmOfCourage;
    if world
        .objects
        .remove_component::<CharmOfCourage>(&player_oid)
        .is_none()
    {
        return;
    }
    let offer = crate::game_loop::combat::pvp::is_in_siege(world, player_oid)
        // `isResurrectionBlocked()`.
        && crate::game_loop::skills::abnormal::flags_of(world, player_oid)
            & data::model::skill::effect_flag::BLOCK_RESURRECTION
            == 0;
    if offer
        && let Some(p) = world.objects.get_component_mut::<Player>(&player_oid)
        && p.revive_request.is_none()
    {
        p.revive_request = Some(data::model::ReviveRequest {
            reviver: player_oid,
            restore_percent: 0.0,
            hp_percent: 0,
            mp_percent: 0,
            cp_percent: 0,
            is_pet: false,
        });
        helpers::send_to_player(
            world,
            player_oid,
            server_packets::confirm_dlg_with(
                sm_ids::YOUR_CHARM_OF_COURAGE_IS_TRYING_TO_RESURRECT_YOU_WOULD_YOU_LIKE_TO_RESURRECT_NOW
                    as i32,
                &[],
                60_000,
                0,
            ),
        );
    }
    if let Some(client_id) = helpers::client_for_player(world, player_oid) {
        helpers::send_etc_status_update(world, client_id, player_oid);
    }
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
    use data::model::stats::Stat;
    let Some(killer) = killer_oid else {
        return 1.0;
    };
    let template = world
        .objects
        .get_component::<data::model::npc::Npc>(&killer)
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
        .map(|m| data::model::stat_finalize::finalize(m, stat, 1.0))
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
    let mut lost = (((hi - lo) as f64) * percent / 100.0).round() as i64;
    // "Capping loss to 10% of current level experience", ahead of the war
    // quarter as in Java.
    lost = lost.min((hi - lo) / 10);
    if at_war_with_killer {
        lost /= 4;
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
        // Java still runs `setExpBeforeDeath(getExp())`: nothing was lost, so
        // there is nothing for a resurrection to restore.
        if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
            p.lost_exp_on_death = 0;
        }
        return;
    }

    let new_exp = exp - lost;
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.exp = new_exp;
        // Java keeps `_expBeforeDeath` and subtracts; the difference is the
        // only thing a resurrection reads, so record that directly.
        p.lost_exp_on_death = lost;
    }
    send_sm_to_player(
        world,
        player_oid,
        sm_ids::YOUR_XP_HAS_DECREASED_BY_S1,
        &[SmParam::Long(lost)],
    );
    let new_level = level_for_exp(world, new_exp, max_level);
    if new_level != level {
        add_level(world, player_oid, level, new_level);
    }
}
