use crate::game_loop::helpers;
use commons::number::ToNumber;

use crate::game_loop::net::broadcast;
use crate::game_loop::space::position;
use crate::game_loop::world::World;
use bevy_ecs::world::Mut;
use data::model::Player;
use data::model::components::stats::BaseStats;
use data::model::components::stats::PlayerVitals;
use data::model::components::stats::Vitals;
use network::server_packets;

/// Only proposes: the dead player decides, and a second proposal while one is
/// pending is refused. The battleground scroll (2393) is allowed in a running
/// siege zone, where other single-target resurrections are not.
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
    use network::server_packets::sm_ids;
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
    if crate::game_loop::skills::abnormal::flags_of(world, target_oid)
        & data::model::skill::effect_flag::BLOCK_RESURRECTION
        != 0
    {
        return;
    }
    // For a dead pet the owner is asked.
    let is_pet = world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&target_oid);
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
    let wit_bonus = world
        .objects
        .get_component::<BaseStats>(&reviver_oid)
        .map_or(1.0, |b| {
            world
                .data
                .stat_bonus
                .bonus(data::model::stats::BaseStat::Wit, b.wit)
        });
    let restore_percent = data::model::formulas::land_rate::calc_resurrect_restore_percent(
        f64::from(power),
        wit_bonus,
    );

    let lost = if is_pet {
        world
            .objects
            .get_component::<data::model::components::summons::PetOf>(&corpse_oid)
            .map_or(0, |p| (p.exp_before_death - p.exp).max(0))
    } else {
        world
            .objects
            .get_component::<Player>(&target_oid)
            .map_or(0, |p| p.lost_exp_on_death)
    };
    let restore_exp = ((lost.to_f64() * restore_percent) / 100.0).round().to_i64();

    if let Some(p) = world.objects.get_component_mut::<Player>(&target_oid) {
        p.revive_request = Some(data::model::ReviveRequest {
            reviver: reviver_oid,
            restore_percent,
            hp_percent,
            mp_percent,
            cp_percent,
            is_pet,
        });
    }
    // `addInt(power)` is the skill's own power, not the WIT-scaled percentage
    // the exp was worked out from. No auto-decline time and no requester id.
    let reviver_name = helpers::player_name_or_empty(world, reviver_oid);
    helpers::send_to_player(
        world,
        target_oid,
        server_packets::confirm_dlg_with(
            i32::from(sm_ids::C1_IS_ATTEMPTING_TO_RESURRECT_YOU_AND_RESTORE_YOUR_XP_S2_S3_ACCEPT),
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

/// Returns `true` when a pending proposal was consumed, so the shared
/// `DlgAnswer` dispatch knows the reply was ours.
pub(crate) fn handle_revive_answer(world: &mut World, player_oid: i32, accepted: bool) -> bool {
    let Some(request) = world
        .objects
        .get_component_mut::<Player>(&player_oid)
        .and_then(|p| p.revive_request.take())
    else {
        return false;
    };
    let corpse_oid = if request.is_pet {
        match crate::game_loop::servitor::pet_of(world, player_oid) {
            Some(oid) => oid,
            None => return true,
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
    let data::model::ReviveRequest {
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

fn revive_target(
    world: &mut World,
    player_oid: i32,
) -> Option<(Mut<'_, Player>, Mut<'_, Vitals>, Mut<'_, PlayerVitals>)> {
    world
        .objects
        .get_many_mut::<(&mut Player, &mut Vitals, &mut PlayerVitals)>(&player_oid)
}

/// A percentage of zero or less leaves that pool as it is.
fn restore_pools(vitals: &mut Vitals, pvitals: &mut PlayerVitals, hp: f64, mp: f64, cp: f64) {
    if hp > 0.0 {
        vitals.cur_hp = (f64::from(vitals.max_hp) * hp / 100.0).min(f64::from(vitals.max_hp));
    }
    if mp > 0.0 {
        vitals.cur_mp = (f64::from(vitals.max_mp) * mp / 100.0).min(f64::from(vitals.max_mp));
    }
    if cp > 0.0 {
        pvitals.cur_cp = (f64::from(pvitals.max_cp) * cp / 100.0).min(f64::from(pvitals.max_cp));
    }
}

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
        restore_pools(
            &mut vitals,
            &mut pvitals,
            f64::from(hp_percent),
            f64::from(mp_percent),
            f64::from(cp_percent),
        );
        take_lost_exp(&mut p, restore_percent)
    };
    if let Some(restored) = restored {
        crate::game_loop::combat::death::progression::add_exp(world, player_oid, restored);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
}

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

pub(crate) fn take_lost_exp(p: &mut Player, percent: f64) -> Option<i64> {
    if p.lost_exp_on_death <= 0 {
        return None;
    }
    let restored = ((p.lost_exp_on_death.to_f64() * percent) / 100.0)
        .round()
        .to_i64();
    p.lost_exp_on_death = 0;
    Some(restored)
}

/// Does nothing for the living; mid-teleport only marks the revive pending.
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
        // An unanswered proposal must not outlive the revive, or every later
        // resurrection is "already proposed".
        p.revive_request = None;
        // A pool the corpse kept above the respawn share is left as it is.
        let raise = |cur: &mut f64, max: f64, pct: f64| {
            if pct > 0.0 {
                *cur = cur.max(max * pct / 100.0);
            }
        };
        let (max_hp, max_mana, max_combat) = (vitals.max_hp, vitals.max_mp, pvitals.max_cp);
        raise(&mut vitals.cur_hp, f64::from(max_hp), hp);
        raise(&mut vitals.cur_mp, f64::from(max_mana), mp);
        raise(&mut pvitals.cur_cp, f64::from(max_combat), cp);
    }
    crate::game_loop::space::instances::on_revive(world, player_oid);
    crate::game_loop::servitor::on_owner_revived(world, player_oid);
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
                    vitals.cur_hp.to_i32(),
                ),
                (
                    server_packets::status_update_type::CUR_MP,
                    vitals.cur_mp.to_i32(),
                ),
                (
                    server_packets::status_update_type::CUR_CP,
                    pvitals.cur_cp.to_i32(),
                ),
            ],
        ),
    );
    helpers::send_etc_status_update(world, player_oid);
    true
}

fn revive_pet(
    world: &mut World,
    owner_oid: i32,
    pet_oid: i32,
    restore_percent: f64,
    hp_percent: i32,
    mp_percent: i32,
) {
    crate::game_loop::servitor::pet_restore_exp(world, pet_oid, restore_percent);
    pet_do_revive(world, owner_oid, pet_oid, hp_percent, mp_percent);
}

pub(crate) fn pet_do_revive(
    world: &mut World,
    owner_oid: i32,
    pet_oid: i32,
    hp_percent: i32,
    mp_percent: i32,
) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&owner_oid) {
        p.revive_request = None;
    }
    let (cfg_hp, cfg_mana) = (
        world.cfg.character.respawn_restore_hp,
        world.cfg.character.respawn_restore_mp,
    );
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&pet_oid) {
        v.dead = false;
        let (max_hp, max_mana) = (f64::from(v.max_hp), f64::from(v.max_mp));
        if cfg_hp > 0.0 {
            v.cur_hp = v.cur_hp.max(max_hp * cfg_hp / 100.0).min(max_hp);
        }
        if cfg_mana > 0.0 {
            v.cur_mp = v.cur_mp.max(max_mana * cfg_mana / 100.0).min(max_mana);
        }
        if hp_percent > 0 {
            v.cur_hp = (max_hp * f64::from(hp_percent) / 100.0).min(max_hp);
        }
        if mp_percent > 0 {
            v.cur_mp = (max_mana * f64::from(mp_percent) / 100.0).min(max_mana);
        }
    }
    broadcast::broadcast_from(world, pet_oid, &server_packets::revive(pet_oid));
    crate::game_loop::servitor::start_feed(world, pet_oid);
    crate::game_loop::servitor::show_summon(world, owner_oid, pet_oid);
    crate::game_loop::servitor::sync_pet_row(world, owner_oid);
}

fn in_range_of(world: &World, from: i32, to: i32, range: f64) -> bool {
    crate::game_loop::space::distance::distance_3d(world, from, to).is_some_and(|d| d < range)
}

/// Raid points go to the top damage dealer, split among party (or command
/// channel) members within `ALT_PARTY_RANGE` of the corpse, at least 1 each.
/// Raid minions award none.
pub(crate) fn award_raid_points(world: &mut World, npc_oid: i32, earner_oid: i32) {
    use network::server_packets::{SmParam, sm_ids};

    let Some(npc) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
    else {
        return;
    };
    let template_id = npc.npc_id;
    let Some(t) = world.data.npc_data.get(template_id) else {
        return;
    };
    if !matches!(t.type_name.as_str(), "RaidBoss" | "GrandBoss") || t.raid_points <= 0.0 {
        return;
    }
    if world
        .objects
        .has_component::<crate::game_loop::npc::minions::MinionOf>(&npc_oid)
    {
        return;
    }
    let total = (t.raid_points * world.cfg.rates.rate_raidboss_points).to_i32();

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

    let range = f64::from(world.cfg.character.alt_party_range);
    let earner_party = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&earner_oid)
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
    let each = (total / members.len().to_i32()).max(1);
    for m in members {
        let each = (f64::from(each)
            * helpers::stat_value(world, m, data::model::stats::Stat::BonusRaidPoints, 1.0))
        .to_i32();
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
        if world
            .objects
            .get_component::<Player>(&m)
            .is_some_and(|p| p.is_noble)
        {
            crate::game_loop::olympiad::record_hero_diary(
                world,
                m,
                HERO_ACTION_RAID_KILLED,
                template_id,
            );
        }
    }
}

const HERO_ACTION_RAID_KILLED: i32 = 1;
