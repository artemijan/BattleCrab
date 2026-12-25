use crate::game_loop::helpers;

use crate::game_loop::net::broadcast;
use crate::game_loop::space::position;
use crate::model::Player;
use crate::model::components::stats::BaseStats;
use crate::model::components::stats::PlayerVitals;
use crate::model::components::stats::Vitals;
use crate::network::server_packets;
use crate::world::World;
use bevy_ecs::world::Mut;

/// `Player.reviveRequest` — propose a resurrection to a dead player.
///
/// Nothing is restored here: the corpse gets a `ConfirmDlg` and decides.
/// A second proposal while one is outstanding is refused with Java's
/// "Resurrection has already been proposed" notice, which is what stops two
/// clerics from racing.
///
/// A dead player lying in the zone of a running siege is not raised by a
/// single-target resurrection: `targethandlers/PcBody` refuses the target
/// with the battleground line (`isInsideZone(ZoneId.SIEGE)`, a flag set only
/// while the siege runs). A resurrection with an `affectRange` does not go
/// through that handler. Java refuses the Blessed Scroll of Resurrection
/// (Battleground) 2393 there too, which leaves the scroll with no use at
/// all; it is let through here.
/// Java `2393` — "Blessed Scroll of Resurrection (Battleground)".
const BATTLEGROUND_RESURRECTION_SKILL_ID: i32 = 2393;

#[allow(clippy::too_many_arguments)]
pub(crate) fn revive_request(
    world: &mut World,
    reviver_oid: i32,
    target_oid: i32,
    power: i32,
    hp_percent: i32,
    mp_percent: i32,
    cp_percent: i32,
    skill_id: i32,
    affect_range: i32,
) {
    use crate::network::server_packets::sm_ids;
    if affect_range <= 0
        && skill_id != BATTLEGROUND_RESURRECTION_SKILL_ID
        && world.objects.has_component::<Player>(&target_oid)
        && crate::game_loop::combat::pvp::active_siege_residence(world, target_oid).is_some()
    {
        helpers::send_sm_bare_to_player(
            world,
            reviver_oid,
            sm_ids::IT_IS_NOT_POSSIBLE_TO_RESURRECT_IN_BATTLEGROUNDS_WHERE_A_SIEGE_WAR_IS_TAKING_PLACE,
        );
        return;
    }
    // `isResurrectionBlocked()` — Java also ORs `isInvul()`, which is the half
    // this port does not model; the flag itself has a live source (No Clan
    // Resurrection 19114, a clan-level-3 pledge skill), so this gate fires.
    if crate::game_loop::skills::abnormal::flags_of(world, target_oid)
        & crate::model::skill::effect_flag::BLOCK_RESURRECTION
        != 0
    {
        return;
    }
    // Java `Resurrection` calls `effected.getActingPlayer().reviveRequest(…,
    // effected.isPet(), …)`: casting on a dead **pet** puts the dialog in front
    // of its **owner**, who is the one who answers. So resolve the corpse to
    // the player who will be asked, and remember which of the two is dying.
    let is_pet = world
        .objects
        .has_component::<crate::model::components::summons::PetOf>(&target_oid);
    let corpse_oid = target_oid;
    let target_oid = if is_pet {
        match crate::game_loop::servitor::owner_of(world, corpse_oid) {
            Some(owner) => owner,
            None => return,
        }
    } else {
        target_oid
    };

    let Some(target) = world.objects.get_component::<Player>(&target_oid) else {
        return;
    };
    if world
        .objects
        .get_component::<Vitals>(&corpse_oid)
        .is_none_or(|v| !v.dead)
    {
        return;
    }
    if target.revive_request.is_some() {
        helpers::send_sm_bare_to_player(
            world,
            reviver_oid,
            sm_ids::RESURRECTION_HAS_ALREADY_BEEN_PROPOSED,
        );
        return;
    }
    // `calculateSkillResurrectRestorePercent(power, reviver)`.
    let wit_bonus = world
        .objects
        .get_component::<BaseStats>(&reviver_oid)
        .map(|b| {
            world
                .data
                .stat_bonus
                .bonus(crate::model::stats::BaseStat::Wit, b.wit)
        })
        .unwrap_or(1.0);
    let restore_percent =
        crate::model::formulas::land_rate::calc_resurrect_restore_percent(power as f64, wit_bonus);

    let lost = if is_pet {
        // A pet's restorable exp is the gap the death penalty opened.
        world
            .objects
            .get_component::<crate::model::components::summons::PetOf>(&corpse_oid)
            .map(|p| (p.exp_before_death - p.exp).max(0))
            .unwrap_or(0)
    } else {
        world
            .objects
            .get_component::<Player>(&target_oid)
            .map(|p| p.lost_exp_on_death)
            .unwrap_or(0)
    };
    let restore_exp = ((lost as f64 * restore_percent) / 100.0).round() as i64;

    if let Some(p) = world.objects.get_component_mut::<Player>(&target_oid) {
        p.revive_request = Some(crate::model::ReviveRequest {
            reviver: reviver_oid,
            restore_percent,
            hp_percent,
            mp_percent,
            cp_percent,
            is_pet,
        });
    }
    // `ConfirmDlg(C1_IS_ATTEMPTING_TO_RESURRECT_YOU_AND_RESTORE_YOUR_XP_S2_S3_ACCEPT)`
    // with `addPcName(reviver)`, `addLong(restoreExp)`, `addInt(power)` — the
    // skill's own power, not the WIT-scaled percentage the exp was worked
    // out from. No auto-decline time and no requester id.
    let reviver_name = helpers::player_name_or_empty(world, reviver_oid);
    helpers::send_to_player(
        world,
        target_oid,
        server_packets::confirm_dlg_with(
            sm_ids::C1_IS_ATTEMPTING_TO_RESURRECT_YOU_AND_RESTORE_YOUR_XP_S2_S3_ACCEPT as i32,
            &[
                server_packets::SmParam::PlayerName(reviver_name),
                server_packets::SmParam::Long(restore_exp),
                server_packets::SmParam::Int(power),
            ],
            0,
            0,
        ),
    );
}

/// `Player.reviveAnswer` — the corpse's `ConfirmDlg` reply.
///
/// Returns `true` when a pending proposal was consumed, so the shared
/// `DlgAnswer` dispatch knows this reply was ours and not the admin flow's.
pub(crate) fn handle_revive_answer(world: &mut World, player_oid: i32, accepted: bool) -> bool {
    let Some(request) = world
        .objects
        .get_component_mut::<Player>(&player_oid)
        .and_then(|p| p.revive_request.take())
    else {
        return false;
    };
    // Java re-checks the corpse is still dead — it may have used "to village"
    // while the dialog sat on screen.
    // The corpse to revive: the pet when this was a pet proposal, else the
    // answering player themselves.
    let corpse_oid = if request.is_pet {
        match crate::game_loop::servitor::pet_of(world, player_oid) {
            Some(oid) => oid,
            None => return true, // the pet went away while the dialog sat open
        }
    } else {
        player_oid
    };
    if world
        .objects
        .get_component::<Vitals>(&corpse_oid)
        .is_none_or(|v| !v.dead)
    {
        return true;
    }
    if !accepted {
        return true;
    }
    if request.is_pet {
        revive_pet(
            world,
            player_oid,
            corpse_oid,
            request.restore_percent,
            request.hp_percent,
            request.mp_percent,
        );
        return true;
    }
    let crate::model::ReviveRequest {
        restore_percent,
        hp_percent,
        mp_percent,
        cp_percent,
        ..
    } = request;
    do_revive_with(
        world,
        player_oid,
        hp_percent,
        mp_percent,
        cp_percent,
        restore_percent,
    );
    true
}

/// The three components every player revive path writes together.
fn revive_target(
    world: &mut World,
    player_oid: i32,
) -> Option<(Mut<'_, Player>, Mut<'_, Vitals>, Mut<'_, PlayerVitals>)> {
    world
        .objects
        .get_many_mut::<(&mut Player, &mut Vitals, &mut PlayerVitals)>(&player_oid)
}

/// Refill each pool to `percent` of its maximum, clamped there. A percentage of
/// zero or less leaves that pool as it is — Java's `if (reviveHp > 0)` guards,
/// which is how a skill that names only some of the three keeps whatever the
/// config restore already gave the others.
fn restore_pools(vitals: &mut Vitals, pvitals: &mut PlayerVitals, hp: f64, mp: f64, cp: f64) {
    if hp > 0.0 {
        vitals.cur_hp = (vitals.max_hp as f64 * hp / 100.0).min(vitals.max_hp as f64);
    }
    if mp > 0.0 {
        vitals.cur_mp = (vitals.max_mp as f64 * mp / 100.0).min(vitals.max_mp as f64);
    }
    if cp > 0.0 {
        pvitals.cur_cp = (pvitals.max_cp as f64 * cp / 100.0).min(pvitals.max_cp as f64);
    }
}

/// `Player.doRevive(double revivePower)` — revive with the skill's own
/// percentages rather than the config respawn ones, and give back
/// `revivePower`% of the XP the death cost.
pub(crate) fn do_revive_with(
    world: &mut World,
    player_oid: i32,
    hp_percent: i32,
    mp_percent: i32,
    cp_percent: i32,
    restore_percent: f64,
) {
    if !do_revive(world, player_oid) {
        return;
    }
    let restored = {
        let Some((mut p, mut vitals, mut pvitals)) = revive_target(world, player_oid) else {
            return;
        };
        // The skill's percentages override `do_revive`'s config defaults.
        restore_pools(
            &mut vitals,
            &mut pvitals,
            hp_percent as f64,
            mp_percent as f64,
            cp_percent as f64,
        );
        take_lost_exp(&mut p, restore_percent)
    };
    // `restoreExp`: `getStat().addExp(…)` when there was a loss — the
    // exp-changed listeners, the karma it works off and any level regained.
    if let Some(restored) = restored {
        crate::game_loop::combat::death::progression::add_exp(world, player_oid, restored);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
}

/// `Player.doRevive(double revivePower)` with no skill behind it: the config
/// respawn shares of `doRevive()` and `revivePower`% of the lost XP back.
pub(crate) fn do_revive_power(world: &mut World, player_oid: i32, restore_percent: f64) {
    do_revive(world, player_oid);
    let restored = world
        .objects
        .get_component_mut::<Player>(&player_oid)
        .and_then(|p| take_lost_exp(p, restore_percent));
    if let Some(restored) = restored {
        crate::game_loop::combat::death::progression::add_exp(world, player_oid, restored);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
}

/// `restoreExp`'s amount: `percent` of what the death cost, consuming the
/// record. `None` when nothing was lost.
pub(crate) fn take_lost_exp(p: &mut Player, percent: f64) -> Option<i64> {
    if p.lost_exp_on_death <= 0 {
        return None;
    }
    let restored = ((p.lost_exp_on_death as f64 * percent) / 100.0).round() as i64;
    p.lost_exp_on_death = 0;
    Some(restored)
}

/// `Player.doRevive`: raise each pool to the configured percentage
/// (`RespawnRestoreHP` = 65% on the stock config) and broadcast `Revive`.
///
/// `Creature.doRevive` does nothing for the living, and on a creature that is
/// mid-teleport only marks the revive pending: `onTeleported` resolves it.
/// Returns whether the player got up.
pub(crate) fn do_revive(world: &mut World, player_oid: i32) -> bool {
    {
        let c = &world.cfg.character;
        let (hp, mp, cp) = (
            c.respawn_restore_hp,
            c.respawn_restore_mp,
            c.respawn_restore_cp,
        );
        let Some((mut p, mut vitals, mut pvitals)) = revive_target(world, player_oid) else {
            return false;
        };
        if !vitals.dead {
            return false;
        }
        if p.teleporting {
            p.pending_revive = true;
            return false;
        }
        vitals.dead = false;
        p.pending_revive = false;
        // `_reviveRequested = 0`: a proposal the corpse never answered does
        // not outlive the revive, whichever way it came (the village, a
        // feather), or every later resurrection would be "already proposed".
        p.revive_request = None;
        // `if (current < max * RESPAWN_RESTORE_x) setCurrent(max * …)`: a pool
        // the corpse kept above the share is left as it is.
        let raise = |cur: &mut f64, max: f64, pct: f64| {
            if pct > 0.0 {
                *cur = cur.max(max * pct / 100.0);
            }
        };
        let (max_hp, max_mp, max_cp) = (vitals.max_hp, vitals.max_mp, pvitals.max_cp);
        raise(&mut vitals.cur_hp, f64::from(max_hp), hp);
        raise(&mut vitals.cur_mp, f64::from(max_mp), mp);
        raise(&mut pvitals.cur_cp, f64::from(max_cp), cp);
    }
    // "Notify instance": `Instance.doRevive` cancels the eject-on-death task.
    crate::game_loop::space::instances::on_revive(world, player_oid);
    // "Teleport summons to player" — in a peace zone only.
    crate::game_loop::servitor::on_owner_revived(world, player_oid);
    // `if (isMounted()) startFeed(_mountNpcId)`: the clock `doDie` stopped.
    crate::game_loop::admin::mounts::on_revive(world, player_oid);
    broadcast::broadcast_including_self(world, player_oid, &server_packets::revive(player_oid));
    crate::game_loop::party::notify_party_vitals(world, player_oid);
    let Some((vitals, pvitals)) = helpers::vitals_pair(world, player_oid) else {
        return true;
    };
    broadcast::broadcast_including_self(
        world,
        player_oid,
        &server_packets::status_update(
            player_oid,
            true,
            0,
            &[
                (
                    server_packets::status_update_type::CUR_HP,
                    vitals.cur_hp as i32,
                ),
                (
                    server_packets::status_update_type::CUR_MP,
                    vitals.cur_mp as i32,
                ),
                (
                    server_packets::status_update_type::CUR_CP,
                    pvitals.cur_cp as i32,
                ),
            ],
        ),
    );
    // `Player.doRevive`: `sendPacket(new EtcStatusUpdate(this))` after
    // `Creature.doRevive` (round 23: not sent).
    if let Some(client_id) = helpers::client_for_player(world, player_oid) {
        helpers::send_etc_status_update(world, client_id, player_oid);
    }
    true
}

/// `Pet.doRevive(revivePower)` — restore a share of the exp the death penalty
/// took, then bring the pet back.
///
/// `Pet.doRevive` is `Creature.doRevive`: HP and MP are raised to the config
/// respawn shares (`RespawnRestoreHP` = 65%, `RespawnRestoreMP` = 0 on the
/// stock config). `reviveAnswer` then applies the skill's own percentages,
/// each only when it is above zero — a plain Resurrection names none and the
/// pet gets up with 65% HP. There is no CP on a pet.
fn revive_pet(
    world: &mut World,
    owner_oid: i32,
    pet_oid: i32,
    restore_percent: f64,
    hp_percent: i32,
    mp_percent: i32,
) {
    // `restoreExp` runs *before* `doRevive`, and consumes the record.
    crate::game_loop::servitor::pet_restore_exp(world, pet_oid, restore_percent);
    pet_do_revive(world, owner_oid, pet_oid, hp_percent, mp_percent);
}

/// `Pet.doRevive()` (no exp back) with `reviveAnswer`'s own percentages on
/// top (0: none): `//res` on a dead pet reaches it with none.
pub(crate) fn pet_do_revive(
    world: &mut World,
    owner_oid: i32,
    pet_oid: i32,
    hp_percent: i32,
    mp_percent: i32,
) {
    // `getOwner().removeReviving()`.
    if let Some(p) = world.objects.get_component_mut::<Player>(&owner_oid) {
        p.revive_request = None;
    }
    let (cfg_hp, cfg_mp) = (
        world.cfg.character.respawn_restore_hp,
        world.cfg.character.respawn_restore_mp,
    );
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&pet_oid) {
        v.dead = false;
        let (max_hp, max_mp) = (v.max_hp as f64, v.max_mp as f64);
        // `Creature.doRevive`: up to the config share, never down.
        if cfg_hp > 0.0 {
            v.cur_hp = v.cur_hp.max(max_hp * cfg_hp / 100.0).min(max_hp);
        }
        if cfg_mp > 0.0 {
            v.cur_mp = v.cur_mp.max(max_mp * cfg_mp / 100.0).min(max_mp);
        }
        // `reviveAnswer`: "Support for specific HP/MP/CP percentage restored."
        if hp_percent > 0 {
            v.cur_hp = (max_hp * hp_percent as f64 / 100.0).min(max_hp);
        }
        if mp_percent > 0 {
            v.cur_mp = (max_mp * mp_percent as f64 / 100.0).min(max_mp);
        }
    }
    // `Creature.doRevive`: `broadcastPacket(new Revive(this))` — without it
    // the onlookers' clients keep the pet lying on the ground.
    broadcast::broadcast_from(world, pet_oid, &server_packets::revive(pet_oid));
    // The food clock stopped when the pet died; start it again.
    crate::game_loop::servitor::start_feed(world, pet_oid);
    crate::game_loop::servitor::send_pet_info(
        world,
        owner_oid,
        pet_oid,
        crate::game_loop::servitor::PetInfoKind::Default,
    );
    crate::game_loop::servitor::broadcast_summon_info(world, pet_oid, false);
    // The revived state is what should persist if the owner logs out now.
    crate::game_loop::servitor::sync_pet_row(world, owner_oid);
}

/// `calculateDistance3D(this) < ALT_PARTY_RANGE` — measured from the corpse.
fn in_range_of(world: &World, from: i32, to: i32, range: f64) -> bool {
    crate::game_loop::space::distance::distance_3d(world, from, to).is_some_and(|d| d < range)
}

/// `Attackable.calculateRewards`' raid-point block.
///
/// Raid points are a separate currency from exp: they go to the **top damage
/// dealer** (or the last attacker if that player has gone), and when that
/// player is in a party they are **split among party members in range**, each
/// getting at least 1.
///
/// Two conditions that are easy to lose:
/// - `!_isRaidMinion` — a boss's adds award nothing, only the boss itself.
/// - the party split uses `ALT_PARTY_RANGE` from the **corpse**, so a member
///   who hung back out of range earns nothing.
pub(crate) fn award_raid_points(world: &mut World, npc_oid: i32, earner_oid: i32) {
    use crate::network::server_packets::{SmParam, sm_ids};

    let Some(npc) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_oid)
    else {
        return;
    };
    let npc_id = npc.npc_id;
    let Some(t) = world.data.npc_data.get(npc_id) else {
        return;
    };
    // Only a real raid boss, never its minions.
    if !matches!(t.type_name.as_str(), "RaidBoss" | "GrandBoss") || t.raid_points <= 0.0 {
        return;
    }
    if world
        .objects
        .has_component::<crate::game_loop::npc::minions::MinionOf>(&npc_oid)
    {
        return;
    }
    let total = (t.raid_points * world.cfg.rates.rate_raidboss_points) as i32;

    // `broadcastPacket(CONGRATULATIONS_YOUR_RAID_WAS_SUCCESSFUL)` — everyone
    // present hears it, not just the earner.
    if let Some(region) = position::region_cell_of(world, npc_oid) {
        broadcast::broadcast_near_region_in(
            world,
            region,
            helpers::instance_of(world, npc_oid),
            &server_packets::system_message_with(
                sm_ids::CONGRATULATIONS_YOUR_RAID_WAS_SUCCESSFUL,
                &[],
            ),
        );
    }

    // Party members within range of the corpse, else the earner alone. In a
    // command channel the split spans the whole channel (Java line 452).
    let range = world.cfg.character.alt_party_range as f64;
    let earner_party = world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&earner_oid)
        .map(|r| r.0);
    let group: Option<Vec<i32>> = earner_party
        .map(|pid| crate::game_loop::party::command_channel::cc_or_party_members(world, pid));
    let members: Vec<i32> = match group {
        Some(g) => g
            .into_iter()
            .filter(|m| in_range_of(world, npc_oid, *m, range))
            .collect(),
        None => vec![earner_oid],
    };
    if members.is_empty() {
        return;
    }
    // `Math.max(points / size, 1)` — a split never rounds anyone down to zero.
    let each = (total / members.len() as i32).max(1);
    for m in members {
        // `× getValue(BONUS_RAID_POINTS, 1)`, each member's own.
        let each = (f64::from(each)
            * helpers::stat_value(world, m, crate::model::stats::Stat::BonusRaidPoints, 1.0))
            as i32;
        // `increaseRaidbossPoints` → `setRaidbossPoints`: held to
        // 0..=2 000 000 000.
        if let Some(p) = world.objects.get_component_mut::<Player>(&m) {
            p.raidboss_points = p
                .raidboss_points
                .saturating_add(each)
                .clamp(0, 2_000_000_000);
        }
        helpers::send_sm_to_player(
            world,
            m,
            sm_ids::YOU_HAVE_EARNED_S1_RAID_POINT_S,
            &[SmParam::Int(each)],
        );
        let amount = world.cfg.feature.clan_contribution_reward_for_raid;
        crate::game_loop::clans::contribution::increase(world, m, amount);
        // `if (getNobleLevel() > 0) Hero.setRBkilled(objectId, getId())`.
        if world
            .objects
            .get_component::<Player>(&m)
            .is_some_and(|p| p.is_noble)
        {
            crate::game_loop::olympiad::record_hero_diary(
                world,
                m,
                HERO_ACTION_RAID_KILLED,
                npc_id,
            );
        }
    }
}

/// Java `Hero.ACTION_RAID_KILLED`.
const HERO_ACTION_RAID_KILLED: i32 = 1;
